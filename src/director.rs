//! Bucle del director: pedir -> parsear órdenes -> ejecutar en paralelo -> devolver resultados.
use crate::{
    Estado,
    agente::{self, Salida, recortar},
    checkpoint,
    config::{AgenteCfg, Formato},
    cuentas::{Cuenta, Ronda},
    gasto::{self, Nivel},
    memoria::unix_secs,
    pruebas,
    saldos::{self, Proveedor},
    sesiones::Sesion,
    tocados,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
};
use tokio::task::JoinSet;

// ---------- parser del protocolo ----------

#[derive(Debug, Default, PartialEq)]
pub struct Parseo {
    /// Texto sin los bloques `<orden>`/`<recordar>`.
    pub limpio: String,
    /// (agente destino, texto de la orden).
    pub ordenes: Vec<(String, String)>,
    /// Índices de las órdenes con `modo="borrador"`.
    pub con_borrador: Vec<usize>,
    /// `<sistema>{…}</sistema>`: encargos para un sistema hijo (solo del Director principal).
    pub sistemas: Vec<String>,
    /// `<equipo>[…]</equipo>`: los subagentes que define un director hijo.
    pub equipo: Option<String>,
    /// `<editar_sistema nombre="…">{…}</editar_sistema>` del principal: (sistema, json).
    pub ediciones: Vec<(String, String)>,
    /// `<editar_definicion sistema="…" agente="…">texto</editar_definicion>`: (sistema, agente, texto).
    pub definiciones: Vec<(String, String, String, String)>,
    /// <leccion sistema="…"> (agrega) y <lecciones sistema="…"> (poda: reemplaza todas): (sistema, es poda, texto).
    pub lecciones: Vec<(String, bool, String)>,
    pub recordar: Vec<String>,
    /// `<vista ruta="…" dispositivo="…"/>`: (ruta o `dev`, dispositivo). No llevan cuerpo y no salen en el texto.
    pub vistas: Vec<(String, String)>,
    /// Lo que no se ejecutó por estar mal escrito (se avisa al usuario y al director).
    pub avisos: Vec<String>,
}

/// Marca los bytes que son código (cercos ``` y `en línea`): ahí las etiquetas del protocolo no cuentan.
/// Devuelve además dónde empieza un cerco sin cerrar.
fn mascara_codigo(texto: &str) -> (Vec<bool>, Option<usize>) {
    let mut m = vec![false; texto.len()];
    let (mut abierto, mut pos): (Option<usize>, usize) = (None, 0);
    for linea in texto.split_inclusive('\n') {
        let (a, b) = (pos, pos + linea.len());
        pos = b;
        if linea.trim_start().starts_with("```") {
            m[a..b].fill(true);
            abierto = if abierto.is_some() { None } else { Some(a) };
        } else if abierto.is_some() {
            m[a..b].fill(true);
        } else {
            marcar_en_linea(linea, &mut m[a..b]);
        }
    }
    (m, abierto)
}

/// `código` en línea: una tanda de N comillas invertidas se cierra con otra de N en la misma línea.
fn marcar_en_linea(linea: &str, m: &mut [bool]) {
    let b = linea.as_bytes();
    let mut tandas: Vec<(usize, usize)> = vec![];
    for i in (0..b.len()).filter(|&i| b[i] == b'`') {
        match tandas.last_mut() {
            Some((ini, n)) if *ini + *n == i => *n += 1,
            _ => tandas.push((i, 1)),
        }
    }
    let mut k = 0;
    while k < tandas.len() {
        let (ini, n) = tandas[k];
        match tandas[k + 1..].iter().position(|t| t.1 == n) {
            Some(j) => {
                m[ini..tandas[k + 1 + j].0 + n].fill(true);
                k += j + 2;
            }
            None => k += 1,
        }
    }
}

/// Primera aparición de `pat` desde `desde` que no sea código.
fn fuera_de_codigo(texto: &str, m: &[bool], pat: &str, mut desde: usize) -> Option<usize> {
    while let Some(i) = texto[desde..].find(pat).map(|i| i + desde) {
        if !m[i] {
            return Some(i);
        }
        desde = i + pat.len();
    }
    None
}

/// Primera apertura `<tag>` o `<tag …>` (`<ordenes>` no es `<orden>`).
fn apertura(texto: &str, m: &[bool], tag: &str, mut desde: usize) -> Option<usize> {
    let abre = format!("<{tag}");
    while let Some(i) = fuera_de_codigo(texto, m, &abre, desde) {
        desde = i + abre.len();
        if texto[desde..].starts_with(|c: char| c == '>' || c.is_whitespace()) {
            return Some(i);
        }
    }
    None
}

struct Etiqueta {
    ini: usize,
    fin: usize,
    atributos: String,
    cuerpo: String,
}

/// Todos los `<tag …>cuerpo</tag>` fuera de código. Sin cierre, uno termina donde empieza el siguiente; si no hay
/// siguiente se ignora y se cuenta en el segundo valor.
fn etiquetas(texto: &str, m: &[bool], tag: &str) -> (Vec<Etiqueta>, usize) {
    let cierra = format!("</{tag}>");
    let (mut out, mut sin_cierre, mut desde) = (vec![], 0, 0);
    while let Some(ini) = apertura(texto, m, tag, desde) {
        let Some(gt) = texto[ini..].find('>') else {
            sin_cierre += 1;
            break;
        };
        let cuerpo_ini = ini + gt + 1;
        let cierre = fuera_de_codigo(texto, m, &cierra, cuerpo_ini);
        let siguiente = apertura(texto, m, tag, cuerpo_ini);
        let (cuerpo_fin, fin) = match (cierre, siguiente) {
            (Some(c), s) if s.is_none_or(|s| c < s) => (c, c + cierra.len()),
            (_, Some(s)) => (s, s),
            _ => {
                sin_cierre += 1;
                desde = cuerpo_ini;
                continue;
            }
        };
        out.push(Etiqueta {
            ini,
            fin,
            atributos: texto[ini + tag.len() + 1..cuerpo_ini - 1].trim().to_string(),
            cuerpo: texto[cuerpo_ini..cuerpo_fin].trim().to_string(),
        });
        desde = fin;
    }
    (out, sin_cierre)
}

/// `<vista …/>` (o `<vista …></vista>`): una etiqueta sin cuerpo. Fuera de código.
fn etiquetas_vista(texto: &str, m: &[bool]) -> Vec<Etiqueta> {
    let (mut out, mut desde) = (vec![], 0);
    while let Some(ini) = apertura(texto, m, "vista", desde) {
        let Some(gt) = texto[ini..].find('>') else { break };
        let mut fin = ini + gt + 1;
        let atributos = texto[ini + 6..ini + gt].trim().trim_end_matches('/').trim().to_string();
        let resto = texto[fin..].trim_start();
        if resto.starts_with("</vista>") {
            fin = texto.len() - resto.len() + "</vista>".len();
        }
        out.push(Etiqueta { ini, fin, atributos, cuerpo: String::new() });
        desde = fin;
    }
    out
}

fn atributo(attrs: &str, nombre: &str) -> Option<String> {
    let desde = attrs.find(&format!("{nombre}="))? + nombre.len() + 1;
    let r = &attrs[desde..];
    let comilla = r.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    let r = &r[1..];
    Some(r[..r.find(comilla)?].to_string())
}

/// Algunos modelos (Gemini) envuelven TODA la respuesta en un único bloque ``` (a veces ```xml): ahí las etiquetas son del
/// protocolo y no un ejemplo. Con más de un cerco, o con texto fuera del cerco, no se toca.
fn desenvolver_cerco(texto: &str) -> std::borrow::Cow<'_, str> {
    let t = texto.trim();
    if t.starts_with("```") && t.ends_with("```") && t.matches("```").count() == 2 && let Some((_, resto)) = t.split_once('\n') {
        return std::borrow::Cow::Owned(resto[..resto.len() - 3].to_string());
    }
    std::borrow::Cow::Borrowed(texto)
}

pub fn parsear(texto: &str) -> Parseo {
    let texto = &*desenvolver_cerco(texto);
    let mut p = Parseo::default();
    let (mut m, cerco_abierto) = mascara_codigo(texto);
    let (ordenes, sin_cierre) = etiquetas(texto, &m, "orden");
    for e in &ordenes {
        m[e.ini..e.fin].fill(true); // lo de dentro de una orden es suyo
    }
    let (recordar, _) = etiquetas(texto, &m, "recordar");
    let vistas = etiquetas_vista(texto, &m);
    let (sistemas, _) = etiquetas(texto, &m, "sistema");
    let (equipos, _) = etiquetas(texto, &m, "equipo");
    let (ediciones, _) = etiquetas(texto, &m, "editar_sistema");
    let (definiciones, _) = etiquetas(texto, &m, "editar_definicion");
    let (lecciones, _) = etiquetas(texto, &m, "leccion");
    let (podas, _) = etiquetas(texto, &m, "lecciones");
    if let Some(i) = cerco_abierto {
        let sin_mascara = vec![false; texto.len()];
        let n = std::iter::successors(apertura(texto, &sin_mascara, "orden", i), |&j| apertura(texto, &sin_mascara, "orden", j + 1)).count();
        if n > 0 {
            p.avisos.push(format!("había un bloque de código sin cerrar; {n} órdenes ignoradas"));
        }
    }
    if sin_cierre > 0 {
        p.avisos.push("una <orden> sin cierre no se ejecutó".into());
    }
    let mut rangos: Vec<(usize, usize)> = ordenes.iter().chain(&recordar).chain(&vistas).chain(&sistemas).chain(&equipos).chain(&ediciones).chain(&definiciones).chain(&lecciones).chain(&podas).map(|e| (e.ini, e.fin)).collect();
    rangos.sort_unstable();
    let mut desde = 0;
    for (a, b) in rangos {
        if a >= desde {
            p.limpio.push_str(&texto[desde..a]);
        }
        desde = desde.max(b);
    }
    p.limpio.push_str(&texto[desde..]);
    p.limpio = p.limpio.trim().to_string();
    p.con_borrador = ordenes.iter().enumerate().filter(|(_, e)| atributo(&e.atributos, "modo").as_deref() == Some("borrador")).map(|(i, _)| i).collect();
    p.ordenes = ordenes.into_iter().map(|e| (atributo(&e.atributos, "para").unwrap_or_default(), e.cuerpo)).collect();
    p.recordar = recordar.into_iter().map(|e| e.cuerpo).filter(|c| !c.is_empty()).collect();
    p.sistemas = sistemas.into_iter().map(|e| e.cuerpo).filter(|c| !c.is_empty()).collect();
    p.equipo = equipos.into_iter().map(|e| e.cuerpo).rfind(|c| !c.is_empty());
    p.ediciones = ediciones.into_iter().map(|e| (atributo(&e.atributos, "nombre").unwrap_or_default(), e.cuerpo)).collect();
    let de = |e: &Etiqueta, a: &str| atributo(&e.atributos, a).unwrap_or_default();
    p.definiciones = definiciones.into_iter().map(|e| (de(&e, "sistema"), de(&e, "agente"), de(&e, "nota"), e.cuerpo)).collect();
    p.lecciones = lecciones.into_iter().map(|e| (de(&e, "sistema"), false, e.cuerpo)).chain(podas.into_iter().map(|e| (de(&e, "sistema"), true, e.cuerpo))).collect();
    p.vistas = vistas.into_iter().map(|e| (atributo(&e.atributos, "ruta").unwrap_or_default(), atributo(&e.atributos, "dispositivo").unwrap_or_default())).collect();
    p
}

/// Lo que se puede enseñar de una respuesta a medio llegar: sin `<orden>`/`<recordar>` (salen como tarjetas), cortando en
/// la que aún no cierra o en la que apenas asoma.
pub fn visible(texto: &str) -> String {
    let (m, _) = mascara_codigo(texto);
    let (mut out, mut desde) = (String::new(), 0);
    loop {
        let siguiente = ["orden", "recordar", "vista", "sistema", "equipo", "editar_sistema", "editar_definicion", "leccion", "lecciones"].into_iter().filter_map(|t| apertura(texto, &m, t, desde).map(|i| (i, t))).min();
        let Some((i, tag)) = siguiente else {
            out.push_str(&texto[desde..]);
            break;
        };
        out.push_str(&texto[desde..i]);
        if tag == "vista" { // sin cuerpo: se salta hasta su > (y un </vista> pegado); si aún no llega, se corta aquí
            let Some(gt) = texto[i..].find('>') else { break };
            desde = i + gt + 1;
            let resto = texto[desde..].trim_start();
            if resto.starts_with("</vista>") {
                desde = texto.len() - resto.len() + "</vista>".len();
            }
            continue;
        }
        let cierra = format!("</{tag}>");
        match fuera_de_codigo(texto, &m, &cierra, i) {
            Some(c) => desde = c + cierra.len(),
            None => break,
        }
    }
    if let Some(i) = out.rfind('<') {
        let cola = &out[i..];
        if ["<orden", "<recordar", "<vista", "<sistema", "<equipo", "<editar_sistema", "<editar_definicion", "<leccion", "<lecciones"].iter().any(|t| t.starts_with(cola)) {
            out.truncate(i);
        }
    }
    crate::secretos::sin_llave_a_medias(&out).trim().to_string()
}

// ---------- prompts ----------

/// La regla sobre a quién pasarle qué, según la config: solo nombra agentes activos. `None` si no hay ninguno marcado.
pub fn regla_equipo<'a>(activos: impl Iterator<Item = &'a AgenteCfg>) -> Option<String> {
    let (mut economicos, mut criticos) = (vec![], vec![]);
    for a in activos {
        if a.critico {
            criticos.push(a.id.as_str());
        }
        if a.economico {
            economicos.push(a.id.as_str());
        }
    }
    let mut frases = vec![];
    if !economicos.is_empty() {
        frases.push(format!(
            "Delega en {} todo lo que no requiera tu juicio (resumir, redactar, ordenar ideas, convertir formatos, dudas generales): así ahorras tus tokens.",
            economicos.join(" o ")
        ));
    }
    match criticos.as_slice() {
        [] => {}
        [uno] => frases.push(format!("{uno} es el único crítico: úsalo para una segunda opinión rápida.")),
        varios => frases.push(format!("Los críticos son {}: úsalos para una segunda opinión rápida.", varios.join(" y "))),
    }
    (!frases.is_empty()).then(|| frases.join(" "))
}

/// La configuración con la que corre esta sesión: la global, o la propia si es un sistema hijo.
fn cfg_de(est: &Estado, ses: &Sesion) -> crate::config::Config {
    ses.sistema.get().map_or_else(|| est.config_fresca(), |v| v.config(est))
}

async fn prompt_sistema(est: &Estado, ses: &Sesion, dir_cfg: &AgenteCfg) -> String {
    // Un sistema hijo recibe solo su contrato y su protocolo: ni la memoria ni las reglas del principal.
    if let Some(v) = ses.sistema.get() {
        return crate::secretos::redactar(&v.instrucciones()).into_owned();
    }
    let cfg = est.config_fresca(); // lo guardado desde Configuración vale en la siguiente llamada, sin reiniciar
    let prefs = est.prefs();
    let mem = ses.memoria.proyecto_max(prefs.memoria.limite_proyecto).await;
    let (home, carpeta) = (est.home.clone(), ses.carpeta.clone());
    let indice = tokio::task::spawn_blocking(move || crate::memclaude::indice_memoria(&home, &carpeta, 3000)).await.unwrap_or_else(|e| {
        crate::registro(&format!("no se pudo cargar el índice de memoria de Claude: {e}"));
        String::new()
    });
    let huella = crate::prompts::huella_equipo(&cfg, &prefs.prompts);
    *ses.huella_equipo.lock().unwrap_or_else(PoisonError::into_inner) = Some(huella);
    // Va por argumento (`--append-system-prompt`), no por la entrada: se pasa aquí por el escudo.
    let base = crate::prompts::ensamblar_director(&cfg, dir_cfg, &prefs.prompts, &ses.carpeta, &mem, &indice);
    let borrador = if crate::borrador::candidatos(&cfg, "").is_empty() { "" } else { "\nEn cambios rutinarios puedes marcar <orden para=\"id\" modo=\"borrador\">: un modelo gratis hace el primer borrador y ese puesto solo lo revisa y corrige." };
    crate::secretos::redactar(&format!("{base}\n{}{}{borrador}", crate::sistemas_run::PROTOCOLO_SISTEMA, crate::sistemas_run::para_el_director(est))).into_owned()
}

/// Si el usuario editó equipo, modelos o reglas mientras esta pestaña ya tenía una sesión reanudada,
/// devuelve el bloque `<actualizacion_de_equipo>` para anteponer al mensaje y actualiza la huella.
fn actualizacion_en_vivo(est: &Estado, ses: &Sesion, dir_cfg: &AgenteCfg) -> Option<String> {
    if ses.sistema.get().is_some() {
        return None;
    }
    let cfg = est.config_fresca();
    let prompts = est.prefs().prompts;
    let nueva = crate::prompts::huella_equipo(&cfg, &prompts);
    let mut guard = ses.huella_equipo.lock().unwrap_or_else(PoisonError::into_inner);
    if guard.as_deref() == Some(nueva.as_str()) {
        return None;
    }
    let habia = guard.is_some();
    *guard = Some(nueva);
    habia.then(|| crate::prompts::resumen_actualizacion(&cfg, dir_cfg, &prompts))
}

fn prompt_agente(prompts: &crate::prompts::PromptsCfg, cfg: &AgenteCfg, orden: &str) -> String {
    crate::prompts::render_trabajador(prompts, cfg, orden)
}

/// Las carpetas pegadas en el mensaje se abren a los agentes Claude solo durante ese turno.
fn con_dirs(ses: &Sesion, cfg: &AgenteCfg, mut args: Vec<String>) -> Vec<String> {
    if cfg.formato == Formato::ClaudeStream {
        for d in ses.dirs_extra.lock().unwrap_or_else(PoisonError::into_inner).iter() {
            args.extend(["--add-dir".to_string(), d.to_string_lossy().into_owned()]);
        }
    }
    args
}

// ---------- llamada al director ----------

/// Prueba las cuentas de Claude por turno (cada una una sola vez) hasta que una responda: si una se agota o no tiene
/// sesión, la MISMA orden sigue con la siguiente. Es macro porque un closure async genérico no resulta `Send`.
macro_rules! rotando {
    ($est:expr, $ses:expr, $agente:expr, $orden:expr, |$c:ident| $llamada:expr) => {{
        let emitir = |v| emitir_cuenta($est, $ses, v);
        let mut ronda = Ronda::nueva(&$est.cuentas, &emitir, $agente, $orden);
        loop {
            let $c = match ronda.siguiente() {
                Ok(c) => c,
                Err(r) => break r,
            };
            let r = $llamada;
            $est.saldos.tocar(Proveedor::Claude, Some(&$c.id));
            if let Some(r) = ronda.terminar(&$c, r) {
                break r;
            }
        }
    }};
}

/// Clave de sesión del director: distingue el modelo/CLI y (en Claude) la cuenta para nunca cruzar `--resume`.
/// Usa solo caracteres seguros para nombres de archivo en Windows (`__` en vez de `:`).
pub fn clave_director(cfg: &AgenteCfg, cuenta: &str) -> String {
    if cfg.formato == Formato::ClaudeStream {
        match cfg.modelo_id.as_deref().filter(|s| !s.is_empty()) {
            Some(m) => format!("{m}__{cuenta}"),
            None => cuenta.to_string(),
        }
    } else {
        let m = cfg.modelo_id.as_deref().filter(|s| !s.is_empty()).unwrap_or(&cfg.id);
        format!("{m}__{}", cfg.proveedor_clave())
    }
}

/// Una llamada al director (soporta Claude, `agy-stream` y CLI de texto; hace failover al `respaldo_id` si se agota la cuota).
async fn llamar(est: &Arc<Estado>, ses: &Sesion, mensaje: &str) -> Salida {
    let cfg_total = cfg_de(est, ses);
    let dir_principal = cfg_total.director_para(ses.director_modelo().as_deref());
    // Va en el mensaje y no en el prompt de sistema: una sesión reanudada no vuelve a leer este.
    let sin_cuota = saldos::agentes_sin_cuota(est, cfg_total.activos());
    let mut mensaje = mensaje.to_string();
    if !sin_cuota.is_empty() {
        let lista: Vec<String> = sin_cuota.iter().map(|(a, m)| format!("{a} ({m})")).collect();
        mensaje.push_str(&format!("\n\n(Agentes no disponibles ahora, no les delegues: {})", lista.join("; ")));
    }
    let mut candidatos = vec![dir_principal.clone()];
    candidatos.extend(cfg_total.respaldos_del_director(&dir_principal).into_iter().map(|mut a| {
        if ses.sistema.get().is_some() {
            crate::sistemas::acotar(&est.config_fresca(), &mut a);
        }
        a
    }));
    let n = candidatos.len();
    let mut ultimo = Salida::default();
    for (idx, cfg) in candidatos.iter().enumerate() {
        // El principal sin cuota ni llave según lo ya sabido (todas las cuentas de Claude agotadas…): ni se lanza, directo al respaldo.
        if idx == 0 && n > 1 && let Some(m) = saldos::agentes_sin_cuota(est, [cfg]).remove(&cfg.id) {
            ultimo = Salida { motivo: m, limite: Some(crate::cuentas::Limite { hasta: None }), ..Salida::default() };
            continue;
        }
        let mut r = llamar_uno(est, ses, cfg, &mensaje).await;
        contabilizar(est, ses, cfg, &mut r, mensaje.chars().count()).await;
        if r.ok || idx + 1 == n || !es_cuota(&r) {
            marcar_respaldo(ses, &dir_principal, cfg, idx > 0, if idx > 0 { &ultimo.motivo } else { "" });
            return r;
        }
        ultimo = r;
    }
    ultimo
}

/// Un fallo que significa «sin cuota / sin sesión / sin llave»: se reintenta el MISMO turno con el Director de respaldo.
pub fn es_cuota(r: &Salida) -> bool {
    let m = r.motivo.to_lowercase();
    r.limite.is_some()
        || r.sin_sesion
        || ["sin cuota", "falta la llave", "ninguna cuenta", "quota", "resource_exhausted", "insufficient balance"].iter().any(|k| m.contains(k))
        || !matches!(crate::cuentas::clasificar(&r.motivo, 0, 0), crate::cuentas::Fallo::Otro)
}

/// Avisa (chat + evento para el chip) solo cuando cambia quién dirige: pasa al respaldo o vuelve al principal.
fn marcar_respaldo(ses: &Sesion, principal: &AgenteCfg, usado: &AgenteCfg, en_respaldo: bool, motivo: &str) {
    *ses.director_usado.lock().unwrap_or_else(PoisonError::into_inner) = Some(usado.modelo.clone());
    if ses.respaldo_activo.swap(en_respaldo, Ordering::Relaxed) == en_respaldo {
        return;
    }
    ses.bus.emitir(json!({
        "t": "director_respaldo", "activo": en_respaldo, "principal": principal.modelo, "modelo": usado.modelo,
        "modelo_id": usado.modelo_id, "color": usado.color, "motivo": recortar(motivo, 180),
    }));
    avisar(
        ses,
        &if en_respaldo {
            format!("Director: {} (respaldo, cuota de {} agotada). Volveré a {} en cuanto se reponga.", usado.modelo, principal.modelo, principal.modelo)
        } else {
            format!("Director: {} (la cuota volvió).", principal.modelo)
        },
    );
}
async fn llamar_uno(est: &Arc<Estado>, ses: &Sesion, cfg: &AgenteCfg, mensaje: &str) -> Salida {
    if cfg.formato == Formato::ClaudeStream {
        return rotando!(est, ses, &cfg.id, None, |c| llamar_con(est, ses, cfg, &c, mensaje).await);
    }
    // Director no-Claude (`agy-stream` o `texto`): no pasa por la rotación de cuentas Claude.
    if let Some(motivo) = saldos::agentes_sin_cuota(est, [cfg]).remove(&cfg.id) {
        return Salida {
            motivo: format!("{motivo}. Puedes cambiar de Director desde el selector superior."),
            limite: Some(crate::cuentas::Limite { hasta: None }),
            ..Salida::default()
        };
    }
    let r = llamar_director_externo(est, ses, cfg, mensaje).await;
    if let Some(p) = cfg.proveedor() {
        est.saldos.tocar(p, None);
    }
    r
}

/// Ejecuta una llamada del director no-Claude (`agy-stream` por stdin NDJSON o CLI de texto por archivo/stdin), con reintento transitorio.
async fn ejecutar_externo(est: &Estado, ses: &Sesion, cfg: &AgenteCfg, reanudar: Option<&str>, prompt: &str) -> Salida {
    let pedido = if agente::por_archivo(cfg) {
        match ses.memoria.guardar_tarea("director", &format!("director-{}.md", unix_secs()), prompt).await {
            Ok(p) => Some(p),
            Err(e) => return Salida { motivo: format!("no se pudo guardar pedido del director: {e:#}"), ..Salida::default() },
        }
    } else {
        None
    };
    let args = agente::armar(cfg, &est.orq, reanudar, pedido.as_deref());
    let stdin = pedido.is_none().then(|| prompt.to_string());
    let mut r = agente::correr(ses, cfg, args.clone(), stdin.clone()).await;
    if crate::robustez::es_transitorio(&r) {
        ses.log(&cfg.id, "fallo pasajero del director: reintento una vez en 5 s");
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        r = agente::correr(ses, cfg, args.clone(), stdin.clone()).await;
    }
    // Gemini a veces termina «bien» sin una sola palabra (visto tras recibir el resultado de una orden): una vez más.
    if r.ok && r.texto.trim().is_empty() {
        ses.log(&cfg.id, "el director respondió vacío: reintento una vez");
        r = agente::correr(ses, cfg, args, stdin).await;
    }
    r
}

/// Llamada a un Director no-Claude (p. ej. Gemini 4 Neon High vía `agy-stream`). Reanuda su propia sesión
/// si fue el último en hablar; al cambiar desde otro Director arranca sesión nueva con `TRASPASO`.
async fn llamar_director_externo(est: &Estado, ses: &Sesion, cfg: &AgenteCfg, mensaje: &str) -> Salida {
    let clave = clave_director(cfg, "");
    if !cfg.reanudar.is_empty()
        && let Some(s) = sesion_reanudable(ses, &clave)
    {
        let envio = match actualizacion_en_vivo(est, ses, cfg) {
            Some(act) => format!("{act}\n\n{mensaje}"),
            None => mensaje.to_string(),
        };
        let r = ejecutar_externo(est, ses, cfg, Some(&s), &envio).await;
        if r.ok {
            guardar_sesion(est, ses, &clave, r.sesion.as_deref()).await;
            return r;
        }
        if r.limite.is_some() || r.sin_sesion {
            return r;
        }
        ses.log(&cfg.id, "falló --resume del director: reintento una vez con sesión nueva");
        ses.director.lock().unwrap_or_else(PoisonError::into_inner).remove(&clave);
        ses.memoria.borrar_sesion_de(&clave).await;
    }
    let mut sistema = prompt_sistema(est, ses, cfg).await;
    let hubo_antes = ses.ultima_cuenta.lock().unwrap_or_else(PoisonError::into_inner).is_some()
        || !ses.director.lock().unwrap_or_else(PoisonError::into_inner).is_empty()
        || !ses.bus.ultimos_chat(2).is_empty();
    if hubo_antes {
        sistema.push_str(&traspaso(ses).await);
    }
    let completo = format!("{sistema}\n\n---\n\nMENSAJE PARA EL DIRECTOR:\n{mensaje}");
    let r = ejecutar_externo(est, ses, cfg, None, &completo).await;
    if r.ok {
        guardar_sesion(est, ses, &clave, r.sesion.as_deref()).await;
    }
    r
}

/// Apunta el costo de una llamada. `agy-stream` trae tokens reales; `texto` los estima («≈»).
pub(crate) async fn contabilizar(est: &Estado, ses: &Sesion, cfg: &AgenteCfg, r: &mut Salida, caracteres_pedido: usize) {
    if cfg.formato != Formato::ClaudeStream && (r.ok || r.codigo.is_some()) {
        let precio = est.prefs().equipo.precios.get(&cfg.modelo).copied().unwrap_or_default();
        if let Some(u) = &mut r.uso {
            u.costo_usd = gasto::uso_desde_tokens(u.tokens_in, u.tokens_out, precio).costo_usd;
        } else {
            r.uso = Some(gasto::uso_estimado(caracteres_pedido, r.texto.chars().count(), precio));
        }
    }
    // Lo que gasta un sistema cuenta en su presupuesto y en el de la pestaña que lo encargó.
    if let Some(v) = ses.sistema.get() {
        if let Some(u) = &r.uso {
            v.sumar_tokens(u.tokens_in + u.tokens_out);
        }
        if let Some(origen) = v.origen(est) {
            return gasto::registrar(est, &origen, cfg, r).await;
        }
    }
    gasto::registrar(est, ses, cfg, r).await;
}

pub(crate) fn nivel_gasto(est: &Estado, ses: &Sesion) -> Nivel {
    ses.gasto.lock().unwrap_or_else(PoisonError::into_inner).nivel(gasto::presupuesto_defecto(est))
}

/// Con el presupuesto agotado las órdenes esperan a que el usuario decida. `false`: detener.
async fn permiso_presupuesto(est: &Estado, ses: &Sesion, dir_id: &str) -> bool {
    loop {
        let pestana = nivel_gasto(est, ses) == Nivel::Agotado;
        let tarea = gasto::fraccion_tarea(ses).is_some_and(|f| f >= 1.0);
        if !pestana && !tarea {
            return true;
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        *ses.pausa.lock().unwrap_or_else(PoisonError::into_inner) = Some(tx);
        // Sin `ses.estado`: avisaría «un agente te necesita», y lo que hace falta es decidir el presupuesto.
        ses.bus.emitir(json!({"t":"estado","agente":dir_id,"estado":"necesita_ayuda"}));
        ses.avisar_movil("aprobacion", "Se agotó el presupuesto", "¿Ampliar y seguir, o detener?", "presupuesto");
        ses.bus.emitir(json!({"t":"presupuesto_pausa","gasto":gasto::resumen(est, ses),"tarea":tarea && !pestana}));
        let seguir = rx.await.unwrap_or(false);
        ses.bus.emitir(json!({"t":"presupuesto_decidido","seguir":seguir}));
        if !seguir {
            ses.estado(dir_id, "listo");
            return false;
        }
        if pestana {
            ses.gasto.lock().unwrap_or_else(PoisonError::into_inner).ampliado += 1;
        }
        if tarea {
            gasto::abrir_tramo(ses);
        }
        ses.bus.emitir(json!({"t":"gasto","gasto":gasto::resumen(est, ses)}));
        est.persistir_sesiones().await;
        ses.estado(dir_id, "listo");
    }
}

/// La sesión del director que se puede reanudar con `cuenta`: solo si fue la última que usó esta pestaña.
fn sesion_reanudable(ses: &Sesion, cuenta: &str) -> Option<String> {
    let ultima = ses.ultima_cuenta.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if ultima.as_deref() != Some(cuenta) {
        return None;
    }
    ses.director.lock().unwrap_or_else(PoisonError::into_inner).get(cuenta).cloned()
}

/// Llamada al director con UNA cuenta Claude. Reanuda su sesión; si `--resume` falla (y no es por límite), la borra y
/// reintenta una vez como nueva en la misma cuenta.
async fn llamar_con(est: &Estado, ses: &Sesion, cfg: &AgenteCfg, c: &Cuenta, mensaje: &str) -> Salida {
    let clave = clave_director(cfg, &c.id);
    if let Some(s) = sesion_reanudable(ses, &clave) {
        let envio = match actualizacion_en_vivo(est, ses, cfg) {
            Some(act) => format!("{act}\n\n{mensaje}"),
            None => mensaje.to_string(),
        };
        let args = agente::armar(cfg, &est.orq, Some(&s), None);
        let r = correr_director(ses, cfg, args, &envio, c).await;
        if r.ok {
            guardar_sesion(est, ses, &clave, r.sesion.as_deref()).await;
        }
        if r.ok || r.limite.is_some() || r.sin_sesion {
            return r; // un límite no es culpa de la sesión: se conserva y rota la cuenta
        }
        ses.log(&cfg.id, "falló --resume: reintento una vez con sesión nueva");
        ses.director.lock().unwrap_or_else(PoisonError::into_inner).remove(&clave);
        ses.memoria.borrar_sesion_de(&clave).await;
    }
    let mut sistema = prompt_sistema(est, ses, cfg).await;
    // Hubo una sesión antes (otra cuenta, otro Director o una que no se pudo reanudar): el director nuevo necesita el hilo.
    let hubo_antes = ses.ultima_cuenta.lock().unwrap_or_else(PoisonError::into_inner).is_some()
        || !ses.director.lock().unwrap_or_else(PoisonError::into_inner).is_empty();
    if hubo_antes {
        sistema.push_str(&traspaso(ses).await);
    }
    let mut args = agente::armar(cfg, &est.orq, None, None);
    args.push("--append-system-prompt".into());
    args.push(sistema);
    let r = correr_director(ses, cfg, args, mensaje, c).await;
    if r.ok {
        guardar_sesion(est, ses, &clave, r.sesion.as_deref()).await;
    }
    r
}

/// Pide los trozos parciales para mostrar la respuesta mientras se escribe; si esta CLI no conoce la opción, sin ellos.
async fn correr_director(ses: &Sesion, cfg: &AgenteCfg, mut args: Vec<String>, mensaje: &str, c: &Cuenta) -> Salida {
    static SIN_PARCIALES: AtomicBool = AtomicBool::new(false);
    const PARCIALES: &str = "--include-partial-messages";
    if cfg.formato == Formato::ClaudeStream && !SIN_PARCIALES.load(Ordering::Relaxed) {
        args.push(PARCIALES.into());
    }
    let r = agente::correr_con(ses, cfg, args.clone(), Some(mensaje.to_string()), Some(c)).await;
    if !r.ok && r.motivo.contains(PARCIALES) {
        SIN_PARCIALES.store(true, Ordering::Relaxed);
        args.retain(|a| a != PARCIALES);
        return agente::correr_con(ses, cfg, args, Some(mensaje.to_string()), Some(c)).await;
    }
    r
}

/// Contexto para un director que arranca de cero en mitad de una conversación: lo último que se habló y dónde
/// están los resultados de las tareas (los hechos duraderos ya van en la memoria del prompt de sistema).
async fn traspaso(ses: &Sesion) -> String {
    let mut s = String::from(
        "\n\nTRASPASO: esta conversación ya venía en marcha con otra cuenta (o con una sesión que no se pudo reanudar). \
         Continúa donde quedó, sin presentarte de nuevo.\n",
    );
    let chat = ses.bus.ultimos_chat(12);
    if !chat.is_empty() {
        s.push_str("Últimos mensajes del chat:\n");
        for (de, t) in chat {
            s.push_str(&format!("- {de}: {}\n", recortar(&t, 600)));
        }
    }
    let tareas = ses.memoria.listar_tareas().await;
    let rutas: Vec<String> = tareas
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .take(3)
        .flat_map(|t| t["archivos"].as_array().into_iter().flatten().filter_map(|a| a["ruta"].as_str().map(str::to_string)))
        .collect();
    if !rutas.is_empty() {
        s.push_str("Resultados de tareas recientes (en disco para el usuario; los agentes Claude no pueden leerlos: vuelve a pedir lo que necesites):\n");
        for r in rutas {
            s.push_str(&format!("- {r}\n"));
        }
    }
    s
}

/// Guarda la sesión del director de `cuenta` y la marca como la última usada por esta pestaña.
async fn guardar_sesion(est: &Estado, ses: &Sesion, cuenta: &str, sesion: Option<&str>) {
    if let Some(s) = sesion {
        ses.director.lock().unwrap_or_else(PoisonError::into_inner).insert(cuenta.to_string(), s.to_string());
        *ses.ultima_cuenta.lock().unwrap_or_else(PoisonError::into_inner) = Some(cuenta.to_string());
        ses.memoria.guardar_sesion(cuenta, s).await;
        est.persistir_sesiones().await;
    }
}

/// El cambio de estado de una cuenta interesa a todas las pestañas; quién la usa y la rotación, solo a la suya.
fn emitir_cuenta(est: &Estado, ses: &Sesion, ev: Value) {
    if ev["t"] == "cuenta" { est.emitir_todas(ev) } else { ses.bus.emitir(ev) }
}

/// Corre un agente. Los de Claude pasan por la rotación de cuentas; los demás (agy, opencode…) corren tal cual.
pub async fn correr_rotando(est: &Estado, ses: &Sesion, cfg: &AgenteCfg, args: Vec<String>, stdin: Option<String>, orden: Option<u64>) -> Salida {
    if cfg.formato != Formato::ClaudeStream {
        let mut r = agente::correr(ses, cfg, args.clone(), stdin.clone()).await;
        if crate::robustez::es_transitorio(&r) {
            ses.log(&cfg.id, "fallo pasajero: reintento una vez en 5 s");
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            r = agente::correr(ses, cfg, args, stdin).await;
        }
        if let Some(p) = cfg.proveedor() {
            est.saldos.tocar(p, None);
        }
        return r;
    }
    rotando!(est, ses, &cfg.id, orden, |c| agente::correr_con(ses, cfg, args.clone(), stdin.clone(), Some(&c)).await)
}

// ---------- ejecución de órdenes ----------

/// Lo que escribe un agente es dato: sin `<` no puede cerrar `</resultado>` ni abrir otra etiqueta del protocolo.
fn sin_etiquetas(s: &str) -> String {
    s.replace('<', "&lt;")
}

pub(crate) fn bloque_resultado(de: &str, archivo: &str, cuerpo: &str) -> String {
    format!("<resultado de=\"{de}\" archivo=\"{archivo}\">{}</resultado>", sin_etiquetas(cuerpo))
}

fn bloque_fallo(de: &str, motivo: &str) -> String {
    format!("<resultado de=\"{de}\" estado=\"fallo\">{}</resultado>", sin_etiquetas(motivo))
}

/// Foto antes de una orden que puede editar. Sin repo o si git falla, la orden sigue sin checkpoint.
async fn abrir_checkpoint(est: &Estado, ses: &Sesion, texto: &str) -> Option<u64> {
    let error = if checkpoint::es_repo(&ses.carpeta).await {
        match checkpoint::abrir(&ses.carpeta, &est.temporales(), &ses.id, texto).await {
            Ok(n) => return Some(n),
            Err(e) => format!("No se pudo crear el checkpoint ({}): esta orden no tendrá «Deshacer».", recortar(&e, 300)),
        }
    } else {
        "Esta carpeta no es un repo git: sin checkpoints ni «Deshacer». Actívalos en la pestaña Cambios.".to_string()
    };
    if !ses.sin_checkpoint_avisado.swap(true, Ordering::Relaxed) {
        avisar(ses, &error);
    }
    None
}

/// Foto después. `None` si la orden no cambió ningún archivo.
async fn cerrar_checkpoint(est: &Estado, ses: &Sesion, ck: u64) -> Option<Vec<checkpoint::Archivo>> {
    match checkpoint::cerrar(&ses.carpeta, &est.temporales(), &ses.id, ck).await {
        Ok(v) => (!v.is_empty()).then_some(v),
        Err(e) => {
            avisar(ses, &format!("No se pudo comparar con el checkpoint {ck}: {}", recortar(&e, 300)));
            None
        }
    }
}

// ---------- revisión automática ----------

const MAX_DIFF_REVISION: usize = 30_000;

/// El diff entero si cabe; si no, el `--stat` y los primeros archivos que quepan.
fn armar_diff(entero: &str, stat: &str, por_archivo: &[String], max: usize) -> String {
    if entero.len() <= max {
        return entero.to_string();
    }
    let mut s = format!("(diff de más de {max} bytes: resumen y los primeros archivos)\n{stat}\n");
    for d in por_archivo {
        if s.len() + d.len() > max {
            break;
        }
        s.push_str(d);
    }
    // Un `--stat` enorme puede pasarse solo: el tope es en bytes.
    while s.len() > max {
        s.pop();
    }
    s
}

async fn diff_para_revision(ses: &Sesion, ck: u64, archivos: &[checkpoint::Archivo]) -> Result<String, String> {
    let (a, b) = checkpoint::refs_de(&ses.id, ck);
    let entero = checkpoint::diff_texto(&ses.carpeta, &a, &b, false, None).await?;
    if entero.len() <= MAX_DIFF_REVISION {
        return Ok(entero);
    }
    let stat = checkpoint::diff_texto(&ses.carpeta, &a, &b, true, None).await?;
    let mut partes = vec![];
    for x in archivos.iter().take(40) {
        partes.push(checkpoint::diff_texto(&ses.carpeta, &a, &b, false, Some(&x.ruta)).await?);
    }
    Ok(armar_diff(&entero, &stat, &partes, MAX_DIFF_REVISION))
}

#[cfg(test)]
fn pedido_revision(rev: &AgenteCfg, autor: &str, orden: &str, diff: &str) -> String {
    crate::prompts::render_revisor(&crate::prompts::PromptsCfg::default(), rev, autor, orden, diff)
}

fn pedido_revision_con(prompts: &crate::prompts::PromptsCfg, rev: &AgenteCfg, autor: &str, orden: &str, diff: &str) -> String {
    crate::prompts::render_revisor(prompts, rev, autor, orden, diff)
}

/// Mete la revisión dentro del `<resultado>` que recibe el director; el texto del revisor va escapado.
fn con_revision(bloque: String, de: &str, texto: &str) -> String {
    let base = bloque.strip_suffix("</resultado>").unwrap_or(&bloque);
    format!("{base}\n<revision de=\"{de}\">{}</revision></resultado>", sin_etiquetas(texto))
}

/// Una revisión por orden: el revisor corre en solo lectura y por aquí no vuelve a pasar. `None` si se omitió.
async fn revisar(est: &Arc<Estado>, ses: &Sesion, autor: &AgenteCfg, orden: &str, tarea: &str, n: u64, cambios: &(u64, Vec<checkpoint::Archivo>)) -> Option<(String, String)> {
    let equipo = est.prefs().equipo;
    if !equipo.revision_auto || equipo.revisor == autor.id {
        return None;
    }
    let omitir = |motivo: &str| {
        avisar(ses, &format!("Revisión omitida: {motivo}"));
        None
    };
    let cfg = est.config_fresca();
    let Some(mut rev) = cfg
        .activos()
        .find(|a| a.id == equipo.revisor)
        .or_else(|| cfg.activos().find(|a| a.critico && a.id != autor.id))
        .cloned()
    else {
        return omitir(&format!("no hay un agente activo «{}»", equipo.revisor));
    };
    rev.solo_lectura = true;
    rev.timeout_s = rev.timeout_s.min(300);
    if rev.proveedor() != Some(Proveedor::Claude)
        && let Some(motivo) = saldos::agentes_sin_cuota(est, [&rev]).remove(&rev.id)
    {
        return omitir(&motivo);
    }
    if nivel_gasto(est, ses) == Nivel::Agotado {
        return omitir("presupuesto de la sesión agotado");
    }
    let diff = match diff_para_revision(ses, cambios.0, &cambios.1).await {
        Ok(d) => d,
        Err(e) => return omitir(&recortar(&e, 300)),
    };
    let m = ses.orden_n.fetch_add(1, Ordering::Relaxed) + 1;
    let titulo = format!("Revisa el diff de la orden #{n}");
    ses.bus.emitir(json!({"t":"orden","de":cfg.director.id,"para":rev.id,"texto":titulo,"orden_id":m,"revisa":n}));
    let prompt = pedido_revision_con(&est.prefs().prompts, &rev, &autor.nombre, orden, &diff);
    let pedido = if agente::por_archivo(&rev) {
        match ses.memoria.guardar_tarea(tarea, &format!("{}-{m}-pedido.md", rev.id), &prompt).await {
            Ok(p) => Some(p),
            Err(e) => return omitir(&format!("{e:#}")),
        }
    } else {
        None
    };
    ses.estado(&rev.id, "trabajando");
    let args = con_dirs(ses, &rev, agente::armar(&rev, &est.orq, None, pedido.as_deref()));
    let largo = prompt.chars().count();
    let stdin = pedido.is_none().then_some(prompt);
    let quieto = if crate::vigilancia::verificable(&rev) { Some(ses.escritura.read().await) } else { None };
    let candado = est.sistemas.candado(&ses.carpeta).await;
    let _compartido = if crate::vigilancia::verificable(&rev) { Some(candado.read_owned().await) } else { None };
    let vigia = crate::vigilancia::antes(est, ses, &rev).await;
    let mut r = crate::sesiones::ORDEN.scope(m, correr_rotando(est, ses, &rev, args, stdin, Some(m))).await;
    let revertidas = crate::vigilancia::despues(est, ses, vigia).await;
    if !revertidas.is_empty() {
        avisar(ses, &revertidas.aviso(&rev.nombre));
    }
    drop(quieto);
    contabilizar(est, ses, &rev, &mut r, largo).await;
    let ok = r.ok && !r.texto.trim().is_empty();
    let texto = if ok { r.texto.clone() } else if r.ok { "el revisor no devolvió texto".into() } else { r.motivo.clone() };
    ses.estado(&rev.id, if ok { "listo" } else { "fallo" });
    let uso_ev = r.uso.as_ref().map(|u| gasto::uso_json(&rev, u));
    ses.bus.emitir(json!({"t":"resultado","de":rev.id,"para":"director","orden_id":m,"resumen":recortar(&texto,200),"texto":recortar(&texto,8000),"ok":ok,"uso":uso_ev}));
    if !ok {
        return omitir(&format!("{} falló: {}", rev.nombre, recortar(&texto, 300)));
    }
    // La revisión también queda en la memoria episódica; si no se puede escribir, ya está en el chat.
    let _ = ses.memoria.guardar_tarea(tarea, &format!("{}-{m}.md", rev.id), &texto).await;
    Some((rev.id, recortar(&texto, 3000)))
}

fn cambios_json(ck: u64, v: &[checkpoint::Archivo]) -> Value {
    let (mas, menos) = v.iter().fold((0, 0), |(a, b), x| (a + x.mas, b + x.menos));
    json!({"n": ck, "archivos": v, "mas": mas, "menos": menos})
}

/// `<orden para="tests">` es del propio Lince, salvo que exista un agente con ese id.
fn es_tests(est: &Estado, para: &str) -> bool {
    para == "tests" && est.config_fresca().activos().all(|a| a.id != "tests")
}

/// Corre los tests y devuelve el bloque para el director. Un comando sin aprobar nunca se ejecuta desde aquí.
pub(crate) async fn orden_tests(est: &Estado, ses: &Arc<Sesion>, tarea: &str, pide: &str) -> String {
    let Some(c) = pruebas::detectar(&ses.carpeta) else {
        // Se le dice al usuario UNA vez por pestaña, con sugerencias y un botón para guardar el comando.
        let sugerencias = pruebas::sugerencias(&ses.carpeta);
        if !ses.tests_sin_config_avisado.swap(true, Ordering::Relaxed) {
            let tip = sugerencias.first().map(|s| format!(" Sugerencia: «{s}».")).unwrap_or_default();
            avisar(ses, &format!("No hay un comando de tests configurado para esta carpeta.{tip} Pulsa «Guardar» en el aviso para fijarlo en .lince/proyecto.toml."));
            ses.bus.emitir(json!({"t": "tests_sin_configurar", "sugerencias": sugerencias}));
        }
        return bloque_fallo("tests", "no se detectó cómo correr los tests en este proyecto (falta tests = \"...\" en .lince/proyecto.toml). Lince ya se lo dijo al usuario con una sugerencia: no los pidas de nuevo hasta que lo configure");
    };
    if pruebas::pendiente(est, ses, &c).is_some() {
        let cmd = c.comando.join(" ");
        avisar(ses, &format!("Los tests no se corrieron: aprueba el comando «{cmd}» pulsando ▶ Tests."));
        return bloque_fallo("tests", &format!("el usuario todavía no aprobó el comando «{cmd}»: pídele que pulse ▶ Tests"));
    }
    // Con un agente editando a la vez, el resultado no significaría nada. Los tests pueden escribir: mismo trato que quien edita.
    let _turno = ses.escritura.write().await;
    let candado = est.sistemas.candado(&ses.carpeta).await;
    let _repo = if ses.sistema.get().is_some() { (Some(candado.write_owned().await), None) } else { (None, Some(candado.read_owned().await)) };
    match pruebas::correr(ses, &c, tarea, pide).await {
        Some(r) => bloque_resultado("tests", "", &r),
        None => bloque_fallo("tests", "ya había una corrida de tests en curso"),
    }
}

/// Tras «Reanudar», un agente Claude que quedó a medias sigue su propia sesión (con la misma cuenta, donde está
/// guardada). `None`: no había nada que retomar o no se pudo; se corre desde cero.
async fn retomar(est: &Estado, ses: &Sesion, cfg: &AgenteCfg, args: &[String], stdin: &Option<String>) -> Option<Salida> {
    let (sesion, cuenta) = ses.reanudables.lock().unwrap_or_else(PoisonError::into_inner).remove(&cfg.id)?;
    if cfg.formato != Formato::ClaudeStream {
        return None;
    }
    let c = est.cuentas.datos().por_id(&cuenta).cloned()?;
    let mut args = args.to_vec();
    args.extend(["--resume".to_string(), sesion]);
    let mut r = agente::correr_con(ses, cfg, args, stdin.clone(), Some(&c)).await;
    if !r.ok {
        ses.log(&cfg.id, "no se pudo retomar su sesión anterior: empieza de cero");
        return None;
    }
    r.cuenta = Some(c.id);
    Some(r)
}

/// Corre una orden y devuelve el bloque `<resultado …>` para el director.
/// El primer borrador con un modelo gratis, en el mismo puesto (mismos permisos). Devuelve (modelo, pedido de revisión para
/// el puesto pro, tokens de entrada, tokens de salida); `None` si no hubo borrador que revisar (y el pro hace la orden entera).
#[allow(clippy::too_many_arguments)]
async fn hacer_borrador(est: &Arc<Estado>, ses: &Arc<Sesion>, cfg_total: &crate::config::Config, pro: &AgenteCfg, texto: &str, tarea: &str, n: u64, ck: u64) -> Option<(String, String, u64, u64)> {
    let candidato = crate::borrador::candidatos(cfg_total, texto).into_iter().find_map(|m| {
        let mut a = cfg_total.resolver_con_modelo(pro, &m.id, false)?;
        a.respaldo_id = None;
        saldos::agentes_sin_cuota(est, [&a]).is_empty().then_some(a)
    });
    let Some(gratis) = candidato else {
        avisar(ses, "Borrador gratis: ningún modelo gratis disponible; lo hace el puesto de siempre.");
        return None;
    };
    ses.log(&pro.id, &format!("✎ borrador gratis con {}", gratis.modelo));
    let prompts = est.prefs().prompts;
    let prompt = prompt_agente(&prompts, &gratis, texto);
    let pedido = if agente::por_archivo(&gratis) { Some(ses.memoria.guardar_tarea(tarea, &format!("{}-{n}-borrador-pedido.md", pro.id), &prompt).await.ok()?) } else { None };
    let args = con_dirs(ses, &gratis, agente::armar(&gratis, &est.orq, None, pedido.as_deref()));
    let largo = prompt.chars().count();
    let mut r = correr_rotando(est, ses, &gratis, args, pedido.is_none().then_some(prompt), Some(n)).await;
    contabilizar(est, ses, &gratis, &mut r, largo).await;
    if !r.ok {
        avisar(ses, &format!("El borrador de {} falló ({}); lo hace el puesto de siempre.", gratis.modelo, recortar(&r.motivo, 160)));
        return None;
    }
    let (antes, _) = checkpoint::refs_de(&ses.id, ck);
    let ahora = checkpoint::foto(&ses.carpeta, &est.temporales(), "borrador").await.ok()?;
    let diff = checkpoint::diff_texto(&ses.carpeta, &antes, &ahora, false, None).await.ok()?;
    if diff.trim().is_empty() {
        avisar(ses, &format!("El borrador de {} no cambió ningún archivo; lo hace el puesto de siempre.", gratis.modelo));
        return None;
    }
    let diff: String = diff.chars().take(MAX_DIFF_REVISION).collect();
    let (entrada, salida) = r.uso.as_ref().map_or((0, 0), |u| (u.tokens_in, u.tokens_out));
    Some((gratis.modelo.clone(), crate::borrador::pedido_de_revision(texto, &gratis.modelo, &diff), entrada, salida))
}

/// Anota lo que hizo gratis y el ahorro estimado frente a pedírselo todo al pro.
fn contar_ahorro(est: &Estado, ses: &Sesion, pro: &AgenteCfg, modelo: &str, entrada: u64, salida: u64, usd_revision: f64) {
    let precio = est.prefs().equipo.precios.get(&pro.modelo).copied().unwrap_or_default();
    let ahorro = crate::borrador::ahorro_usd(precio.entrada, precio.salida, entrada, salida, usd_revision);
    let total = {
        let mut c = ses.gasto.lock().unwrap_or_else(PoisonError::into_inner);
        c.borradores += 1;
        c.gratis_tokens += entrada + salida;
        c.ahorro_usd += ahorro.unwrap_or(0.0);
        (c.borradores, c.gratis_tokens, c.ahorro_usd)
    };
    ses.bus.emitir(json!({"t":"borrador","modelo":modelo,"tokens":entrada + salida,"ahorro_usd":ahorro,"ordenes":total.0,"gratis_tokens":total.1,"ahorro_total_usd":total.2}));
}

async fn ejecutar_orden(est: Arc<Estado>, ses: Arc<Sesion>, para: String, texto: String, tarea: String, n: u64, borrador: bool) -> String {
    if es_tests(&est, &para) {
        return orden_tests(&est, &ses, &tarea, "director").await;
    }
    let max = est.config_fresca().servidor.max_chars_resultado;
    let fallo = |motivo: &str| {
        ses.bus.emitir(json!({"t":"resultado","de":para,"para":"director","orden_id":n,"resumen":recortar(motivo,200),"texto":recortar(motivo,2000),"ok":false}));
        bloque_fallo(&para, &recortar(motivo, 1000))
    };
    let cfg_total = cfg_de(&est, &ses);
    // Una orden del principal a un sistema importado viaja por su luna-enlace: corre aparte y reporta al terminar.
    if ses.sistema.get().is_none()
        && cfg_total.activos().all(|a| a.id != para)
        && let Some(id) = crate::sistemas_run::importado_llamado(&est, &para)
    {
        return match crate::sistemas_run::encargar_luego(est.clone(), id, texto).await {
            Ok(_) => bloque_resultado(&para, "", "Encargo enviado al sistema; responderá cuando termine (lo verás como reporte)."),
            Err(crate::sistemas_run::NoLanza::Error(e) | crate::sistemas_run::NoLanza::Confirmar { motivo: e, .. }) => fallo(&e),
        };
    }
    let Some(mut cfg) = cfg_total.activos().find(|a| a.id == para).cloned() else {
        return fallo("agente desconocido");
    };
    if let Some(v) = ses.sistema.get()
        && let Err(m) = v.antes_de_orden(&cfg.id)
    {
        return fallo(&m);
    }
    // La cadena de respaldos (`respaldo_id = "a, b"`), en orden.
    let respaldos: Vec<AgenteCfg> = cfg
        .respaldos()
        .into_iter()
        .filter(|r| cfg.modelo_id.as_deref() != Some(*r))
        .filter_map(|r| cfg_total.resolver_con_modelo(&cfg, r, false))
        .map(|mut a| {
            if ses.sistema.get().is_some() {
                crate::sistemas::acotar(&est.config_fresca(), &mut a);
            }
            a
        })
        .collect();
    // Claude pasa por la rotación (que ya sabe decirlo); a los demás sin cuota/llave se prueba su respaldo antes de fallar.
    if cfg.proveedor() != Some(Proveedor::Claude)
        && let Some(motivo) = saldos::agentes_sin_cuota(&est, [&cfg]).remove(&cfg.id)
    {
        if let Some(alt) = respaldos.iter().find(|a| saldos::agentes_sin_cuota(&est, [*a]).is_empty()) {
            ses.log(&cfg.id, &format!("↻ {} no disponible ({motivo}): usando respaldo {}", cfg.modelo, alt.modelo));
            cfg = alt.clone();
        } else {
            ses.log(&cfg.id, &format!("✗ {motivo}"));
            ses.estado(&cfg.id, "necesita_ayuda");
            return fallo(&motivo);
        }
    }
    let prompts_cfg = est.prefs().prompts;
    // Cada subagente de un sistema recibe también el contrato.
    let texto = match ses.sistema.get() {
        Some(v) => format!("{}\n\n{}", v.contrato(), v.en_la_copia(texto)),
        None => texto,
    };
    let prompt = prompt_agente(&prompts_cfg, &cfg, &texto);
    let pedido: Option<PathBuf> = if agente::por_archivo(&cfg) {
        match ses.memoria.guardar_tarea(&tarea, &format!("{}-{n}-pedido.md", cfg.id), &prompt).await {
            Ok(p) => Some(p),
            Err(e) => return fallo(&format!("{e:#}")),
        }
    } else {
        None
    };
    // Los que editan archivos van en serie (por sesión); mientras esperan turno se ven "esperando".
    // Sistemas de medios (video, imágenes): sus subagentes escriben piezas distintas en la carpeta del encargo,
    // así que comparten el turno y trabajan a la vez. El resto sigue en serie.
    let medios = ses.sistema.get().is_some_and(|v| v.datos.lock().unwrap_or_else(|e| e.into_inner()).en_carpeta);
    let _turno = if cfg.solo_lectura {
        None
    } else if medios {
        Some(Turno::Compartido(ses.escritura.read().await))
    } else {
        match ses.escritura.try_write() {
            Ok(g) => Some(Turno::Solo(g)),
            Err(_) => {
                ses.estado(&cfg.id, "esperando");
                Some(Turno::Solo(ses.escritura.write().await))
            }
        }
    };
    // Un sistema que escribe no coincide en su repo con nadie que escriba ni con quien se verifica: su vigilancia revierte
    // todo lo que cambie fuera de su carpeta, y la de un lector revertiría lo que él escribe.
    // SIEMPRE primero el candado de la sesión y después el del repo: al revés, un escritor y un lector se esperarían entre sí.
    // En un sistema de medios los que escriben comparten el turno: el lector vigilado lo toma solo, o su vigilancia revertiría lo de ellos.
    let _quieto = if !crate::vigilancia::verificable(&cfg) {
        None
    } else if medios {
        Some(Turno::Solo(ses.escritura.write().await))
    } else {
        Some(Turno::Compartido(ses.escritura.read().await))
    };
    let candado = est.sistemas.candado(&ses.carpeta).await;
    let es_sistema = ses.sistema.get().is_some();
    let verificado = crate::vigilancia::verificable(&cfg);
    let _exclusivo = if es_sistema && !cfg.solo_lectura {
        Some(if medios { Candado::Compartido(candado.clone().read_owned().await) } else { Candado::Solo(candado.clone().write_owned().await) })
    } else {
        None
    };
    let _compartido = if verificado || (!es_sistema && !cfg.solo_lectura) {
        if candado.try_read().is_err() {
            avisar(&ses, "Esperando a que un sistema termine de escribir en este repo.");
        }
        Some(if medios && verificado { Candado::Solo(candado.clone().write_owned().await) } else { Candado::Compartido(candado.clone().read_owned().await) })
    } else {
        None
    };
    ses.estado(&cfg.id, "trabajando");
    let vigia = crate::vigilancia::antes(&est, &ses, &cfg).await;
    // Un sistema escribe sin que mires: sin foto para vigilarlo, la orden no se ejecuta.
    if let Some(m) = vigia.fallo.clone()
        && es_sistema
        && !cfg.solo_lectura
    {
        ses.log(&cfg.id, &format!("✗ {m}"));
        ses.estado(&cfg.id, "necesita_ayuda");
        return fallo(&m);
    }
    let ck = if cfg.solo_lectura { None } else { abrir_checkpoint(&est, &ses, &texto).await };
    if let (Some(s), Some(ck)) = (ses.sistema.get(), ck) {
        s.abrir_orden(ck);
    }
    let cortada = crate::sistemas_run::Cortada::nueva(&est, &ses, vigia, ck);
    let inicio = crate::preview::ahora_ms();
    // «Borrador gratis, revisión pro»: el mismo candado y el mismo checkpoint cubren los dos pasos («Deshacer» los deshace juntos).
    let quiere = (borrador || ses.borrador.load(Ordering::Relaxed)) && !cfg.gratis && ses.sistema.get().is_none();
    let hecho = match ck {
        Some(ck) if quiere && !cfg.solo_lectura => hacer_borrador(&est, &ses, &cfg_total, &cfg, &texto, &tarea, n, ck).await,
        _ => None,
    };
    let (prompt, pedido) = match &hecho {
        Some((_, revision, ..)) => {
            let prompt = prompt_agente(&prompts_cfg, &cfg, revision);
            let pedido = if agente::por_archivo(&cfg) { ses.memoria.guardar_tarea(&tarea, &format!("{}-{n}-revision-pedido.md", cfg.id), &prompt).await.ok() } else { None };
            (prompt, pedido)
        }
        None => (prompt, pedido),
    };
    let args = con_dirs(&ses, &cfg, agente::armar(&cfg, &est.orq, None, pedido.as_deref()));
    let largo = prompt.chars().count();
    let stdin = pedido.is_none().then_some(prompt);
    let mut r = match retomar(&est, &ses, &cfg, &args, &stdin).await {
        Some(r) => r,
        None => correr_rotando(&est, &ses, &cfg, args, stdin, Some(n)).await,
    };
    contabilizar(&est, &ses, &cfg, &mut r, largo).await;
    // Si falló (y no fue por permisos denegados), prueba la cadena de respaldos en orden hasta que uno funcione.
    for alt in respaldos {
        if r.ok || r.ayuda {
            break;
        }
        if alt.modelo_id == cfg.modelo_id || !saldos::agentes_sin_cuota(&est, [&alt]).is_empty() {
            continue;
        }
        ses.log(&cfg.id, &format!("↻ {} falló ({}): probando respaldo {}", cfg.modelo, recortar(&r.motivo, 160), alt.modelo));
        cfg = alt;
        let prompt2 = prompt_agente(&prompts_cfg, &cfg, &texto);
        let pedido2 = if agente::por_archivo(&cfg) {
            ses.memoria.guardar_tarea(&tarea, &format!("{}-{n}-respaldo-pedido.md", cfg.id), &prompt2).await.ok()
        } else {
            None
        };
        let args2 = con_dirs(&ses, &cfg, agente::armar(&cfg, &est.orq, None, pedido2.as_deref()));
        let largo2 = prompt2.chars().count();
        let stdin2 = pedido2.is_none().then_some(prompt2);
        r = correr_rotando(&est, &ses, &cfg, args2, stdin2, Some(n)).await;
        contabilizar(&est, &ses, &cfg, &mut r, largo2).await;
    }
    let uso_ev = r.uso.as_ref().map(|u| gasto::uso_json(&cfg, u));
    if let Some((modelo, _, entrada, salida)) = &hecho
        && r.ok
    {
        contar_ahorro(&est, &ses, &cfg, modelo, *entrada, *salida, r.uso.as_ref().map_or(0.0, |u| u.costo_usd));
    }
    // También si falló: lo que alcanzó a tocar se puede deshacer.
    let cambios = match ck {
        Some(ck) => cerrar_checkpoint(&est, &ses, ck).await.map(|v| (ck, v)),
        None => None,
    };
    if let (Some(s), Some(ck)) = (ses.sistema.get(), ck) {
        s.anotar_cambios(ck, cambios.as_ref().map_or(&[][..], |c| &c.1));
    }
    let revertidas = crate::vigilancia::despues(&est, &ses, cortada.desarmar()).await;
    let violacion = (!revertidas.is_empty()).then(|| revertidas.aviso(&cfg.nombre));
    if let Some(v) = &violacion {
        avisar(&ses, v);
    }
    for aviso in &revertidas.ajenas {
        let texto = format!("Sistema «{}»: {aviso}", ses.nombre.lock().unwrap_or_else(PoisonError::into_inner));
        avisar(&ses, &texto);
        // Y en la pestaña que lo encargó, que es la que estás mirando.
        if let Some(origen) = ses.sistema.get().and_then(|v| v.origen(&est)) {
            avisar(&origen, &texto);
        }
    }
    drop((_turno, _quieto, _exclusivo, _compartido)); // antes de la revisión y los tests, que toman los suyos
    let cambios_ev = cambios.as_ref().map(|(ck, v)| cambios_json(*ck, v));
    if let Some((ck, v)) = &cambios {
        tocados::del_diff(&ses, &cfg.id, inicio, *ck, v);
    }
    if !r.ok {
        ses.estado(&cfg.id, if r.ayuda { "necesita_ayuda" } else { "fallo" });
        ses.bus.emitir(json!({"t":"resultado","de":cfg.id,"para":"director","orden_id":n,"resumen":recortar(&r.motivo,200),
            "texto":recortar(&r.motivo,2000),"ok":false,"cambios":cambios_ev,"uso":uso_ev,"revertido":violacion}));
        let motivo = format!("{}{}", recortar(&r.motivo, 1000), violacion.map(|v| format!("\n[{v}]")).unwrap_or_default());
        return bloque_fallo(&cfg.id, &motivo);
    }
    ses.estado(&cfg.id, if r.ayuda { "necesita_ayuda" } else { "listo" });
    let archivo = match ses.memoria.guardar_tarea(&tarea, &format!("{}-{n}.md", cfg.id), &r.texto).await {
        Ok(p) => p.display().to_string(),
        Err(e) => format!("(no se pudo guardar: {e:#})"),
    };
    ses.bus.emitir(json!({"t":"resultado","de":cfg.id,"para":"director","orden_id":n,"resumen":recortar(&r.texto,200),
        "texto":recortar(&r.texto,20_000),"ok":true,"escribe":!cfg.solo_lectura,"cambios":cambios_ev,"uso":uso_ev,"revertido":violacion}));
    if !cfg.solo_lectura && ses.sistema.get().is_none() {
        crate::dev::tras_edicion(est.clone(), ses.clone());
    }
    let total = r.texto.chars().count();
    let mut cuerpo: String = r.texto.chars().take(max).collect();
    if total > max {
        cuerpo.push_str(&format!("\n[recortado: {max} de {total} caracteres; completo en el archivo]"));
    }
    if !r.denegados.is_empty() {
        cuerpo.push_str(&format!("\n[aviso: se denegaron permisos a este agente para: {}]", r.denegados.join(", ")));
    }
    if let Some(v) = &violacion {
        cuerpo.push_str(&format!("\n[aviso: {v}]"));
    }
    if ses.sistema.get().is_some_and(|v| v.repetido(&cfg.id, &r.texto)) {
        cuerpo.push_str("\n[aviso: repitió el mismo resultado; este subagente queda detenido. Cambia de enfoque o termina.]");
    }
    let bloque = bloque_resultado(&cfg.id, &archivo, &cuerpo);
    let revision = match &cambios {
        // Con borrador ya hubo revisión: otra sería pagar dos veces.
        Some(c) if ses.sistema.get().is_none() && hecho.is_none() => revisar(&est, &ses, &cfg, &texto, &tarea, n, c).await,
        _ => None,
    };
    let mut bloque = match revision {
        Some((de, t)) => con_revision(bloque, &de, &t),
        None => bloque,
    };
    if cambios.is_some() && est.prefs().equipo.tests_tras_cambios {
        bloque.push_str("\n\n");
        bloque.push_str(&orden_tests(&est, &ses, &tarea, "auto").await);
    }
    bloque
}

// ---------- turno completo ----------

fn aviso_rondas(n: usize) -> String {
    format!("límite de rondas: {n} órdenes no se ejecutaron")
}

/// Una tarea abortada (JoinError) no devuelve bloque: el director tiene que enterarse igual.
fn completar_fallidos(para: &[String], bloques: &mut Vec<(usize, String)>) {
    for (i, agente) in para.iter().enumerate() {
        if !bloques.iter().any(|(j, _)| *j == i) {
            bloques.push((i, bloque_fallo(agente, "la tarea del agente se abortó antes de terminar")));
        }
    }
    bloques.sort_by_key(|(i, _)| *i);
}

fn avisar(ses: &Sesion, texto: &str) {
    ses.bus.emitir(json!({"t":"chat","de":"sistema","texto":texto}));
}

/// Un pedido del usuario. `chat` es lo que se muestra como su mensaje (puede diferir de lo que recibe el director,
/// p. ej. con una selección de la vista previa); `seleccion` son los chips del chat.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pedido {
    pub texto: String,
    pub chat: String,
    pub seleccion: Option<Value>,
    /// Rutas que el usuario arrastró al chat y siguen en el texto.
    pub rutas: Vec<String>,
    /// Es «Reanudar»: no es un pedido nuevo.
    pub reanuda: bool,
}

/// Lo que se enseña en el chat de una respuesta del director. Una respuesta que es solo `<vista …/>` no es un error: dice qué se abrió.
pub fn texto_del_chat(p: &Parseo) -> String {
    match (p.limpio.is_empty(), p.ordenes.is_empty()) {
        (true, true) if !p.vistas.is_empty() => {
            format!("Abierto en la vista previa: {}", p.vistas.iter().map(|(r, _)| r.as_str()).collect::<Vec<_>>().join(", "))
        }
        (true, true) => "(el director no devolvió texto)".to_string(),
        _ => p.limpio.clone(),
    }
}
/// Las `<vista …/>` del mensaje del director: la ruta se valida (dentro de la sesión) y se avisa a la UI; si no se puede, se le dice al usuario.
async fn abrir_vistas(est: &Arc<Estado>, ses: &Arc<Sesion>, vistas: &[(String, String)]) {
    for (ruta, dispositivo) in vistas {
        if let Err(e) = crate::vista::abrir(est, ses, ruta, dispositivo).await {
            avisar(ses, &format!("Vista previa: {}", e.mensaje()));
        }
    }
}

const EXT_VISTA: [&str; 15] = ["html", "htm", "png", "jpg", "jpeg", "gif", "webp", "svg", "pdf", "md", "mp4", "webm", "mp3", "wav", "txt"];

/// Respaldo de la regla 10: si el usuario pide ver/abrir un archivo que existe en la carpeta, Lince lo abre sin esperar al director
/// (en conversaciones largas el modelo a veces repite «no puedo abrir la vista previa»). Devuelve (ruta relativa, dispositivo).
pub fn vista_pedida(texto: &str, carpeta: &Path) -> Option<(String, String)> {
    let bajo = texto.to_lowercase();
    if !["vista previa", "abre", "abrir", "ábre", "muestra", "muéstra", "mostrar", "ver "].iter().any(|p| bajo.contains(p)) {
        return None;
    }
    let dispositivo = if ["celular", "móvil", "movil", "teléfono", "telefono"].iter().any(|p| bajo.contains(p)) {
        "celular"
    } else if bajo.contains("tablet") {
        "tablet"
    } else {
        "escritorio"
    };
    let palabras: Vec<&str> = texto.split_whitespace().collect();
    let limpiar = |s: &str| s.trim_matches(|c: char| "\"'`«»“”()[],;:".contains(c)).trim_end_matches('.').replace('\\', "/");
    for (fin, p) in palabras.iter().enumerate() {
        let p = limpiar(p);
        if !EXT_VISTA.iter().any(|e| p.to_lowercase().ends_with(&format!(".{e}"))) {
            continue;
        }
        // la ruta puede tener espacios («Mi Tienda/web/x.html»): se prueba desde 0 hasta 6 palabras antes, la más larga que exista
        for ini in fin.saturating_sub(6)..=fin {
            let cand = limpiar(&palabras[ini..=fin].join(" "));
            if !cand.is_empty() && !cand.contains("..") && carpeta.join(&cand).is_file() {
                return Some((cand, dispositivo.to_string()));
            }
        }
    }
    None
}

pub(crate) async fn turno(est: &Arc<Estado>, ses: &Arc<Sesion>, pedido: Pedido, adjuntos: Vec<crate::adjuntos::Adjunto>) {
    let tarea = format!("t{}", unix_secs());
    let Pedido { texto, chat, seleccion, reanuda, .. } = pedido;
    let sistema = ses.sistema.get().cloned();
    let mut reintento = true; // un director hijo que no acierta el formato tiene una segunda oportunidad
    let cfg_turno = cfg_de(est, ses);
    let dir_id = cfg_turno.director.id.clone();
    let max_rondas = cfg_turno.servidor.max_rondas;
    let mut ev = json!({"t":"chat","de":"usuario","texto":chat});
    if let Some(s) = seleccion {
        ev["seleccion"] = s;
    }
    if !adjuntos.is_empty() {
        ev["adjuntos"] = json!(adjuntos);
    }
    if reanuda {
        ev["reanuda"] = json!(true);
    }
    ses.bus.emitir(ev);
    for a in adjuntos.iter().filter(|a| a.protegida) {
        avisar(ses, &format!("Ruta protegida: «{}» está dentro de Lince y no se comparte con los agentes.", a.nombre));
    }
    gasto::abrir_tramo(ses);
    let (mut mensaje, mut ronda) = (texto, 0u32);
    // Lo que entregaron los sistemas desde el último mensaje.
    let reportes = std::mem::take(&mut *ses.reportes.lock().unwrap_or_else(PoisonError::into_inner));
    if !reportes.is_empty() {
        mensaje = format!("{}\n\n{mensaje}", reportes.join("\n"));
    }
    if sistema.is_none() && !reanuda && let Some((ruta, disp)) = vista_pedida(&chat, &ses.carpeta) {
        // crate::vista::abrir vuelve a validar la ruta (frontera de seguridad)
        match crate::vista::abrir(est, ses, &ruta, &disp).await {
            Ok(_) => mensaje = format!("<nota_de_lince>Lince ya abrió «{ruta}» en la vista previa ({disp}). No digas que no puedes abrirla; atiende el resto del pedido.</nota_de_lince>\n\n{mensaje}"),
            Err(e) => avisar(ses, &format!("Vista previa: {}", e.mensaje())),
        }
    }
    if sistema.is_none() && !reanuda {
        let (notas, faltan) = crate::notas_chat::para_el_director(est, &chat).await;
        if !faltan.is_empty() {
            avisar(ses, &format!("No encontré en tu bóveda: {}.", faltan.join(", ")));
        }
        if !notas.is_empty() {
            mensaje = format!("{mensaje}\n\n{notas}");
        }
    }
    loop {
        ses.estado(&dir_id, "pensando");
        let notas = std::mem::take(&mut *ses.notas.lock().unwrap_or_else(PoisonError::into_inner));
        if !notas.is_empty() {
            mensaje = format!("<nota_usuario_en_vivo>\n{}\n</nota_usuario_en_vivo>\n\n{mensaje}", notas.join("\n"));
        }
        if let Some(v) = &sistema {
            if !v.antes_de_ronda(est) {
                return;
            }
            mensaje = format!("{}\n\n{mensaje}", v.contrato());
        }
        let r = llamar(est, ses, &mensaje).await;
        if !r.ok {
            if let Some(v) = &sistema {
                v.fallar(&r.motivo);
            }
            ses.estado(&dir_id, if r.ayuda { "necesita_ayuda" } else { "fallo" });
            avisar(ses, &format!("El director falló: {}", recortar(&r.motivo, 600)));
            return;
        }
        ses.estado(&dir_id, "listo");
        let mut p = parsear(&r.texto);
        if let Some(v) = &sistema {
            for (para, _) in &mut p.ordenes {
                *para = crate::sistemas::slug(para);
            }
            // Profundidad 1: un hijo no crea sistemas, ni escribe la memoria, ni abre vistas.
            p.sistemas.clear();
            p.recordar.clear();
            p.vistas.clear();
            let mut mal = "no traía <equipo>".to_string();
            if let Some(equipo) = p.equipo.take() {
                match v.definir_equipo(est, &equipo) {
                    Ok(avisos) => p.avisos.extend(avisos),
                    Err(e) => {
                        mal = e.clone();
                        p.avisos.push(e);
                    }
                }
            }
            if v.sin_equipo() && std::mem::take(&mut reintento) {
                mensaje = format!(
                    "Tu respuesta anterior no definió un equipo válido ({mal}). Responde con <equipo>[{{\"nombre\":\"…\",\"rol\":\"…\",\"modelo\":\"id\",\"escribe\":false}}]</equipo> (JSON puro, sin Markdown) y tus <orden>."
                );
                continue;
            }
            *v.ultimo.lock().unwrap_or_else(PoisonError::into_inner) = p.limpio.clone();
        } else {
            for (nombre, edicion) in std::mem::take(&mut p.ediciones) {
                let r = match crate::sistemas_run::por_nombre(est, &nombre) {
                    Some(id) => crate::sistemas_run::editar(est, &id, &edicion, "Director").await.map(drop),
                    None => Err(format!("no hay un sistema «{nombre}»")),
                };
                if let Err(e) = r {
                    p.avisos.push(format!("edición de «{nombre}» rechazada: {e}"));
                }
            }
            for (nombre, poda, texto) in std::mem::take(&mut p.lecciones) {
                let r = match crate::sistemas_run::por_nombre(est, &nombre) {
                    Some(id) => crate::sistemas_run::anotar_leccion(est, &id, &texto, poda),
                    None => Err(format!("no hay un sistema «{nombre}»")),
                };
                if let Err(e) = r {
                    p.avisos.push(format!("lección de «{nombre}» no guardada: {e}"));
                }
            }
            for (nombre, agente, nota, texto) in std::mem::take(&mut p.definiciones) {
                let r = match crate::sistemas_run::por_nombre(est, &nombre) {
                    Some(id) => crate::sistemas_run::editar_definicion(est, &id, &agente, &texto, &nota, "Director"),
                    None => Err(format!("no hay un sistema «{nombre}»")),
                };
                if let Err(e) = r {
                    p.avisos.push(format!("definición de «{agente}» no cambiada: {e}"));
                }
            }
            for propuesta in std::mem::take(&mut p.sistemas) {
                match crate::sistemas_run::proponer(est, ses, &propuesta) {
                    Ok((_, avisos)) => avisos.iter().for_each(|a| avisar(ses, a)),
                    Err(e) => p.avisos.push(format!("sistema rechazado: {e}")),
                }
            }
        }
        let mut guardados = vec![];
        for h in &p.recordar {
            let h = sin_etiquetas(h); // la memoria vuelve al prompt: se guarda sin etiquetas
            match ses.memoria.agregar_de(&h, &dir_id, &ses.id, &tarea).await {
                Ok(true) => {
                    ses.bus.emitir(json!({"t":"memoria","texto":h}));
                    guardados.push(h);
                }
                Ok(false) => {}
                Err(e) => {
                    // El turno sigue: perder un hecho no justifica perder las órdenes.
                    crate::registro(&format!("no se pudo guardar en memoria: {e:#}"));
                    avisar(ses, &format!("No se pudo guardar en memoria: {e:#}"));
                }
            }
        }
        let sintesis = ronda > max_rondas; // este mensaje respondía a "sintetiza", no se delega más
        let ejecuta = !p.ordenes.is_empty() && !sintesis && ronda < max_rondas;
        let ordenes_json: Vec<Value> = if ejecuta {
            p.ordenes.iter().map(|(a, t)| json!({"para":a,"texto":t})).collect()
        } else {
            vec![]
        };
        let dir_actual = cfg_de(est, ses).director_para(ses.director_modelo().as_deref());
        let texto_chat = texto_del_chat(&p);
        ses.bus.emitir(json!({"t":"chat","de":"director","texto":texto_chat,"ordenes":ordenes_json,"modelo":ses.director_usado.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or(dir_actual.modelo)}));
        for a in &p.avisos {
            avisar(ses, a);
        }
        if !ejecuta {
            abrir_vistas(est, ses, &p.vistas).await; // si delegó, se abren al terminar las órdenes: el archivo aún no existe
        }
        let avisos = p.avisos.join("; ");
        if sintesis {
            if !p.ordenes.is_empty() {
                avisar(ses, &aviso_rondas(p.ordenes.len()));
            }
            return;
        }
        if p.ordenes.is_empty() {
            if avisos.is_empty() || ronda >= max_rondas {
                if sistema.is_none() {
                    ses.avisar_movil("termino", "Lince terminó", &recortar(&r.texto, 160), "turno");
                }
                return;
            }
            // Quiso delegar y no se pudo: se le dice, dentro del mismo límite de rondas.
            ronda += 1;
            mensaje = format!("Aviso de Lince: {avisos}. Si querías delegar, escribe de nuevo las órdenes bien cerradas; si no, da tu respuesta final.");
            continue;
        }
        ronda += 1;
        if !ejecuta {
            let limite = aviso_rondas(p.ordenes.len());
            avisar(ses, &limite);
            mensaje = format!("Aviso de Lince: {limite}. Sintetiza la respuesta final sin delegar.");
            continue;
        }

        // Un sistema tiene su propio presupuesto; la pausa de la pestaña dejaría esperando a una sesión que nadie ve.
        if sistema.is_none() && !permiso_presupuesto(est, ses, &dir_id).await {
            avisar(ses, "Presupuesto agotado: las órdenes pendientes no se ejecutaron.");
            return;
        }
        let mut set = JoinSet::new();
        let (mut destinos, mut numeros) = (vec![], vec![]);
        let con_borrador = std::mem::take(&mut p.con_borrador);
        for (i, (para, texto)) in p.ordenes.into_iter().enumerate() {
            let borrador = con_borrador.contains(&i);
            let n = ses.orden_n.fetch_add(1, Ordering::Relaxed) + 1;
            destinos.push(para.clone());
            numeros.push(n);
            // Los tests tienen su propia tarjeta (eventos `tests*`).
            if !es_tests(est, &para) {
                ses.bus.emitir(json!({"t":"orden","de":dir_id,"para":para,"texto":texto,"orden_id":n}));
            }
            let (est2, ses2, tarea2) = (est.clone(), ses.clone(), tarea.clone());
            set.spawn(async move { (i, crate::sesiones::ORDEN.scope(n, ejecutar_orden(est2, ses2, para, texto, tarea2, n, borrador)).await) });
        }
        let mut bloques = vec![];
        while let Some(r) = set.join_next().await {
            match r {
                Ok(b) => bloques.push(b),
                Err(e) => {
                    crate::registro(&format!("tarea de agente abortada: {e}"));
                    avisar(ses, &format!("tarea de agente abortada: {e}"));
                }
            }
        }
        abrir_vistas(est, ses, &p.vistas).await;
        for (i, para) in destinos.iter().enumerate().filter(|(i, _)| !bloques.iter().any(|(j, _)| j == i)) {
            ses.estado(para, "fallo");
            ses.bus.emitir(json!({"t":"resultado","de":para,"para":"director","orden_id":numeros[i],"resumen":"tarea abortada","texto":"tarea abortada","ok":false}));
        }
        completar_fallidos(&destinos, &mut bloques);
        mensaje = bloques.into_iter().map(|(_, b)| b).collect::<Vec<_>>().join("\n\n");
        if !avisos.is_empty() {
            mensaje.push_str(&format!("\n\n(Aviso de Lince: {avisos})"));
        }
        if !guardados.is_empty() {
            mensaje.push_str(&format!("\n\n(Guardado en memoria de largo plazo: {})", guardados.join("; ")));
        }
    }
}

/// Un mensaje que espera a que termine el turno en curso.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Encolado {
    pub id: u64,
    pub pedido: Pedido,
}

/// Guarda la cola con su conversación (sobrevive al cierre) y la enseña.
pub fn publicar_cola(ses: &Sesion) {
    let cola: Vec<Encolado> = ses.cola.lock().unwrap_or_else(PoisonError::into_inner).iter().cloned().collect();
    if let Some(db) = ses.db.get() {
        db.guardar_cola(&ses.destino(), serde_json::to_string(&cola).unwrap_or_default(), ahora());
    }
    let vista: Vec<Value> = cola.iter().map(|e| json!({"id": e.id, "texto": e.pedido.chat})).collect();
    ses.bus.emitir(json!({"t":"cola","cola":vista}));
}

fn encolar(ses: &Sesion, pedido: Pedido, delante: bool) {
    {
        let mut cola = ses.cola.lock().unwrap_or_else(PoisonError::into_inner);
        let id = cola.iter().map(|e| e.id).max().unwrap_or(0) + 1;
        let nuevo = Encolado { id, pedido };
        if delante { cola.push_front(nuevo) } else { cola.push_back(nuevo) }
    }
    publicar_cola(ses);
}

/// Las notas que ninguna llamada al director llegó a recibir pasan a la cola: no se pierden.
fn notas_a_la_cola(ses: &Sesion) {
    let notas = std::mem::take(&mut *ses.notas.lock().unwrap_or_else(PoisonError::into_inner));
    if !notas.is_empty() {
        let texto = notas.join("\n");
        encolar(ses, Pedido { texto: texto.clone(), chat: texto, ..Pedido::default() }, true);
    }
}

fn ahora() -> i64 {
    i64::try_from(crate::eventos::ahora_ms()).unwrap_or(0)
}

fn marcar(ses: &Sesion, estado: &'static str) {
    if let Some(db) = ses.db.get() {
        db.marcar_estado(&ses.destino(), estado, ahora());
    }
}

/// Qué se hizo con un mensaje.
#[derive(Debug, PartialEq, Eq)]
pub enum Recibido {
    Arranca,
    Encolado,
    /// Se le entrega al director en su próxima llamada de este turno.
    Guia,
}

/// Un mensaje del usuario: arranca un turno; con uno en curso se encola o, con `guiar`, orienta al que está en marcha.
pub fn recibir(est: &Arc<Estado>, ses: &Arc<Sesion>, pedido: Pedido, guiar: bool) -> Recibido {
    // El candado del turno se mantiene: el turno no puede terminar entre mirar y encolar.
    let mut guardia = ses.turno.lock().unwrap_or_else(PoisonError::into_inner);
    if guardia.is_none() {
        arrancar(est, ses, &mut guardia, pedido);
        return Recibido::Arranca;
    }
    if guiar {
        ses.bus.emitir(json!({"t":"chat","de":"usuario","texto":pedido.chat,"guia":true}));
        ses.notas.lock().unwrap_or_else(PoisonError::into_inner).push(pedido.texto);
        Recibido::Guia
    } else {
        encolar(ses, pedido, false);
        Recibido::Encolado
    }
}

/// Lanza un turno en segundo plano. `false` si esta sesión ya tiene uno en curso.
pub fn lanzar(est: &Arc<Estado>, ses: &Arc<Sesion>, pedido: Pedido) -> bool {
    let mut guardia = ses.turno.lock().unwrap_or_else(PoisonError::into_inner);
    if guardia.is_some() {
        return false;
    }
    arrancar(est, ses, &mut guardia, pedido);
    true
}

/// El primero de la cola, si no hay turno (tras «Cancelar tarea» la cola espera a que el usuario la mande).
pub fn enviar_cola(est: &Arc<Estado>, ses: &Arc<Sesion>) -> bool {
    let mut guardia = ses.turno.lock().unwrap_or_else(PoisonError::into_inner);
    if guardia.is_some() {
        return false;
    }
    let Some(e) = ses.cola.lock().unwrap_or_else(PoisonError::into_inner).pop_front() else { return false };
    publicar_cola(ses);
    arrancar(est, ses, &mut guardia, e.pedido);
    true
}

fn arrancar(est: &Arc<Estado>, ses: &Arc<Sesion>, guardia: &mut Option<tokio::task::AbortHandle>, primero: Pedido) {
    // Un pedido nuevo deja atrás lo que había quedado interrumpido.
    if !primero.reanuda && ses.db.get().and_then(|db| db.estado_de(&ses.conversacion())).as_deref() == Some("interrumpida") {
        ses.reanudables.lock().unwrap_or_else(PoisonError::into_inner).clear();
        ses.bus.emitir(json!({"t":"interrupcion_resuelta","accion":"nuevo"}));
    }
    // Antes de arrancar: si Lince muere a mitad, al volver se sabe que había un turno.
    marcar(ses, "en_turno");
    let (est2, ses2) = (est.clone(), ses.clone());
    let tarea = tokio::spawn(async move {
        let mut pedido = primero;
        let desde = i64::try_from(crate::eventos::ahora_ms()).unwrap_or(0);
        loop {
            let adjuntos = crate::adjuntos::analizar(&ses2.carpeta, &est2.protegidas(), &pedido.rutas);
            *ses2.dirs_extra.lock().unwrap_or_else(PoisonError::into_inner) = adjuntos.dirs;
            turno(&est2, &ses2, pedido, adjuntos.vista).await;
            ses2.dirs_extra.lock().unwrap_or_else(PoisonError::into_inner).clear();
            ses2.reanudables.lock().unwrap_or_else(PoisonError::into_inner).clear();
            ses2.reposo(&est2.config_fresca());
            // Mirar la cola y soltar el turno bajo el mismo candado: un mensaje no puede quedar olvidado en medio.
            let siguiente = {
                let mut g = ses2.turno.lock().unwrap_or_else(PoisonError::into_inner);
                notas_a_la_cola(&ses2);
                let siguiente = ses2.cola.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
                if siguiente.is_none() {
                    marcar(&ses2, "ok");
                    g.take();
                }
                siguiente
            };
            let Some(e) = siguiente else { break };
            publicar_cola(&ses2);
            pedido = e.pedido;
        }
        crate::apinotas::al_terminar(est2, ses2, desde);
    });
    *guardia = Some(tarea.abort_handle());
}

pub fn lanzar_reanudacion(est: &Arc<Estado>, ses: &Arc<Sesion>, mensaje: String) -> bool {
    lanzar(est, ses, Pedido { texto: mensaje, chat: "▶ Reanudar lo que se interrumpió".into(), reanuda: true, ..Pedido::default() })
}

/// Aborta el turno en curso de la sesión (los procesos mueren por kill_on_drop). `false` si no había ninguno.
pub fn cancelar(est: &Estado, ses: &Sesion) -> bool {
    let Some(h) = ses.turno.lock().unwrap_or_else(PoisonError::into_inner).take() else { return false };
    h.abort();
    crate::conversaciones::cerrar_cancelado(ses); // antes del reposo, que las daría por canceladas sin texto
    ses.reposo(&est.config_fresca());
    ses.bus.emitir(json!({"t":"chat","de":"sistema","texto":"Tarea cancelada."}));
    notas_a_la_cola(ses);
    marcar(ses, "ok");
    true
}
#[cfg(test)]
#[path = "parser_tests.rs"]
mod tests_parser;

#[cfg(test)]
#[path = "director_tests.rs"]
mod tests_inyeccion;

#[cfg(test)]
#[path = "revision_tests.rs"]
mod tests_revision;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vista_pedida_por_el_usuario() {
        let d = std::env::temp_dir().join(format!("lince-vista-pedida-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Mi Tienda/web")).unwrap();
        std::fs::write(d.join("Mi Tienda/web/resumen-ventas.html"), "<p>x</p>").unwrap();
        let r = vista_pedida("abre Mi Tienda/web/resumen-ventas.html en la vista previa, en celular", &d);
        assert_eq!(r, Some(("Mi Tienda/web/resumen-ventas.html".into(), "celular".into())));
        assert_eq!(vista_pedida("muéstrame `web/resumen-ventas.html`", &d.join("Mi Tienda")).map(|v| v.1), Some("escritorio".into()));
        assert_eq!(vista_pedida("arregla Mi Tienda/web/resumen-ventas.html", &d), None, "sin pedido de ver");
        assert_eq!(vista_pedida("abre web/no-existe.html", &d), None, "archivo inexistente");
        assert_eq!(vista_pedida("abre ../secreto.html", &d), None, "sin salir de la carpeta");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sin_ordenes() {
        let p = parsear("Hola, todo bien.");
        assert_eq!(p.limpio, "Hola, todo bien.");
        assert!(p.ordenes.is_empty() && p.recordar.is_empty());
    }

    #[test]
    fn una_orden() {
        let p = parsear("Voy a mirar.\n<orden para=\"explorador\">lista los archivos</orden>");
        assert_eq!(p.ordenes, vec![("explorador".to_string(), "lista los archivos".to_string())]);
        assert_eq!(p.limpio, "Voy a mirar.");
    }

    #[test]
    fn dos_ordenes_y_recordar() {
        let p = parsear(
            "<orden para='a'>uno</orden>\n<orden para=\"b\">\n dos \n</orden>\n<recordar>usa axum 0.8</recordar>",
        );
        assert_eq!(p.ordenes, vec![("a".into(), "uno".into()), ("b".into(), "dos".into())]);
        assert_eq!(p.recordar, vec!["usa axum 0.8".to_string()]);
        assert_eq!(p.limpio, "");
    }

    #[test]
    fn ignora_cercos_de_codigo() {
        let t = "Ejemplo:\n```\n<orden para=\"a\">no</orden>\n```\n<orden para=\"b\">sí</orden>";
        let p = parsear(t);
        assert_eq!(p.ordenes, vec![("b".into(), "sí".into())]);
        assert!(p.limpio.contains("<orden para=\"a\">no</orden>"));
    }

    #[test]
    fn orden_sin_cerrar_y_sin_para() {
        assert!(parsear("<orden para=\"a\">sin cierre").ordenes.is_empty());
        assert_eq!(parsear("<orden>x</orden>").ordenes, vec![(String::new(), "x".into())]);
        assert!(parsear("<ordenes>x</ordenes>").ordenes.is_empty());
    }
}

/// Turno de escritura de la sesión: en serie, o compartido entre los subagentes de un sistema de medios.
#[allow(dead_code)] // solo se guarda para soltarlo al final de la orden
enum Turno<'a> {
    Solo(tokio::sync::RwLockWriteGuard<'a, ()>),
    Compartido(tokio::sync::RwLockReadGuard<'a, ()>),
}

/// Candado del repo para quien escribe dentro de un sistema (exclusivo, o compartido en uno de medios).
#[allow(dead_code)]
enum Candado {
    Solo(tokio::sync::OwnedRwLockWriteGuard<()>),
    Compartido(tokio::sync::OwnedRwLockReadGuard<()>),
}
