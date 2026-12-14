//! v24: editar un sistema hijo ya creado, sin volver a proponerlo. Todo lo que se puede cambiar pasa por aquí: el
//! director solo elige modelos del catálogo, nadie recibe más permisos que el equipo principal y el equipo no crece
//! más allá de `MAX_SUBAGENTES`. Es todo o nada: si una sola pieza no encaja, el sistema queda como estaba.
//!
//! También vive aquí la edición del CUERPO de una definición importada (la cabecera frontmatter no se toca), con copia
//! del original antes de escribir y un deshacer que se niega si otro cambió el archivo entretanto.
use crate::config::{Config, ModeloCfg, NivelCosto};
use crate::sistemas::{slug, Importado, Presupuesto, PresupuestoPedido, Sistema, Sub, DEFECTO, MAX_SUBAGENTES, TOPES};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const TEXTO_MAX: usize = 12_000;
const DIFF_MAX: usize = 200;

/// Lo que pide el director principal (o el panel) para retocar un sistema: subagentes que entran o salen, modelos,
/// MCP, a quién reportan, skills, textos del contrato, presupuesto y una acción de fase (que solo se valida aquí).
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Edicion {
    pub agregar: Vec<Nuevo>,
    pub quitar: Vec<String>,
    /// id de subagente (o «director») → id exacto del catálogo, o texto único que lo identifique.
    pub modelos: BTreeMap<String, String>,
    /// id de subagente (o «director») → MCP elegidos entre los del agente importado.
    pub mcp: BTreeMap<String, Vec<String>>,
    /// id de subagente → id de otro subagente o «director».
    pub reporta: BTreeMap<String, String>,
    /// Subconjunto de las skills del agente importado.
    pub skills: Option<Vec<String>>,
    pub rol: String,
    pub objetivo: String,
    pub fuera_de_alcance: String,
    pub criterio_exito: Option<String>,
    pub presupuesto: Option<PresupuestoPedido>,
    /// `pausar`, `reanudar` o `apagar`. No se aplica aquí: solo se valida.
    pub accion: Option<String>,
    /// No se archiva al cerrar su misión: queda para volver a lanzarlo.
    pub permanente: Option<bool>,
    /// Relanzarlo solo cada tantas horas (0: nunca). Programarlo lo deja permanente.
    pub cada_horas: Option<u32>,
    /// MCP de `mcp/` para todos sus subagentes (sistemas no importados). Lo valida y aplica `sistemas_run::editar`.
    pub usar_mcp: Option<Vec<String>>,
    /// Aprobar solo sus rondas programadas que no tocan archivos.
    pub auto_aprobar: Option<bool>,
}

/// Un subagente nuevo tal como lo pide la edición.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Nuevo {
    pub nombre: String,
    pub rol: String,
    pub modelo: Option<String>,
    pub escribe: bool,
    pub reporta_a: Option<String>,
    pub mcp: Vec<String>,
}

fn recorte(t: &str) -> String {
    t.trim().chars().take(TEXTO_MAX).collect()
}

fn nombre_de(m: &ModeloCfg) -> String {
    if m.nombre.is_empty() {
        m.id.clone()
    } else {
        m.nombre.clone()
    }
}

/// «7 días», «12 h».
pub fn cada_texto(h: u32) -> String {
    if h.is_multiple_of(24) { format!("{} día(s)", h / 24) } else { format!("{h} h") }
}

fn lista_o_ninguna(v: &[String]) -> String {
    if v.is_empty() {
        "ninguna".into()
    } else {
        v.join(", ")
    }
}

fn opciones(cfg: &Config) -> String {
    let v: Vec<String> = cfg.modelos.iter().map(|m| if m.nombre.is_empty() { m.id.clone() } else { format!("{} ({})", m.id, m.nombre) }).collect();
    if v.is_empty() {
        "no hay modelos en el catálogo".into()
    } else {
        v.join(", ")
    }
}

/// El modelo pedido: el id exacto; si no, el ÚNICO cuyo id o nombre contenga el texto (sin mayúsculas).
pub fn modelo_de<'a>(cfg: &'a Config, texto: &str) -> Result<&'a ModeloCfg, String> {
    let t = texto.trim();
    if t.is_empty() {
        return Err(format!("falta el modelo; opciones: {}", opciones(cfg)));
    }
    if let Some(m) = cfg.modelo(t) {
        return Ok(m);
    }
    let bajo = t.to_lowercase();
    let aguja = bajo.as_str();
    let hallados: Vec<&ModeloCfg> =
        cfg.modelos.iter().filter(|m| m.id.to_lowercase().contains(aguja) || m.nombre.to_lowercase().contains(aguja)).collect();
    match hallados.len() {
        1 => Ok(hallados[0]),
        0 => Err(format!("«{t}» no está en el catálogo; opciones: {}", opciones(cfg))),
        _ => {
            let ids: Vec<String> = hallados.iter().map(|m| format!("{} ({})", m.id, nombre_de(m))).collect();
            Err(format!("«{t}» coincide con varios modelos: {}; opciones: {}; sé más preciso", ids.join(", "), opciones(cfg)))
        }
    }
}

/// ¿El equipo principal puede cambiar archivos? Un sistema hijo nunca puede más que él.
fn escribe_principal(cfg: &Config) -> bool {
    cfg.activos().any(|a| !a.solo_lectura)
}

/// El modelo por defecto de un subagente: uno gratis; sin ninguno, uno que no dirija (el barato).
fn modelo_barato(cfg: &Config) -> Option<&ModeloCfg> {
    cfg.modelos.iter().find(|m| m.costo == NivelCosto::Gratis).or_else(|| cfg.modelos.iter().find(|m| !m.puede_dirigir)).or_else(|| cfg.modelos.first())
}

/// El relevo por defecto: otro modelo barato distinto que sirva para lo mismo.
fn relevo(cfg: &Config, de: &str, escribe: bool) -> Option<String> {
    cfg.modelos
        .iter()
        .find(|m| m.id != de && (m.costo == NivelCosto::Gratis || !m.puede_dirigir) && (!escribe || m.puede_editar))
        .map(|m| m.id.clone())
}

/// Los MCP pedidos, solo si están entre los del agente importado. Sin importado no hay MCP que dar.
fn mcp_aceptados(s: &Sistema, pedidos: &[String]) -> Result<Vec<String>, String> {
    let pedidos: Vec<&str> = pedidos.iter().map(|x| x.trim()).filter(|x| !x.is_empty()).collect();
    let Some(imp) = s.importado.as_ref() else {
        return if pedidos.is_empty() {
            Ok(vec![])
        } else {
            Err("este sistema no viene de un agente importado: no admite MCP".into())
        };
    };
    let mut out: Vec<String> = vec![];
    for x in pedidos {
        if !imp.mcp.iter().any(|m| m == x) {
            return Err(format!("el MCP «{x}» no está entre los del agente importado ({})", lista_o_ninguna(&imp.mcp)));
        }
        if !out.iter().any(|o| o == x) {
            out.push(x.to_string());
        }
    }
    Ok(out)
}

/// Fija a quién reporta un subagente. «director» (o vacío) = al director. `true` si de verdad cambió.
fn fijar_reporta(n: &mut Sistema, id: &str, destino: &str) -> Result<bool, String> {
    let i = n.equipo.iter().position(|x| x.id == id).ok_or_else(|| format!("no hay ningún subagente «{id}»"))?;
    let nuevo = if destino.is_empty() || destino.eq_ignore_ascii_case("director") {
        None
    } else {
        if destino == id {
            return Err(format!("«{id}» no puede reportarse a sí mismo"));
        }
        if !n.equipo.iter().any(|x| x.id == destino) {
            return Err(format!("no hay ningún subagente «{destino}» al que reportar"));
        }
        Some(destino.to_string())
    };
    let cambio = n.equipo[i].reporta_a != nuevo;
    n.equipo[i].reporta_a = nuevo;
    Ok(cambio)
}

/// Aplica la edición al sistema. Devuelve los cambios en frases cortas. Si algo no encaja, `Err` y `s` intacto.
pub fn aplicar(cfg: &Config, s: &mut Sistema, e: &Edicion) -> Result<Vec<String>, String> {
    // Se trabaja sobre una copia: así cualquier error deja el sistema como estaba.
    let mut n = s.clone();
    let mut cambios: Vec<String> = vec![];
    let puede = escribe_principal(cfg) && n.escribe;
    let mut equipo_tocado = false;

    // La acción de fase solo se valida: la ejecuta el panel.
    if let Some(a) = e.accion.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
        let a = a.to_lowercase();
        if !matches!(a.as_str(), "pausar" | "reanudar" | "apagar") {
            return Err(format!("acción «{a}» no válida: solo pausar, reanudar o apagar"));
        }
        cambios.push(format!("acción «{a}» validada (la aplica el panel)"));
    }

    if let Some(p) = e.permanente.filter(|p| *p != n.permanente) {
        n.permanente = p;
        cambios.push(if p { "permanente: no se archiva al terminar".into() } else { "deja de ser permanente".into() });
    }
    if let Some(a) = e.auto_aprobar.filter(|a| *a != n.auto_aprobar) {
        n.auto_aprobar = a;
        cambios.push(if a { "sus rondas programadas sin archivos se aprueban solas".into() } else { "sus entregas vuelven a esperar tu aprobación".into() });
    }
    if let Some(h) = e.cada_horas.map(|h| h.min(crate::sistemas::MAX_CADA_HORAS)).filter(|h| *h != n.cada_horas) {
        n.cada_horas = h;
        if h == 0 {
            n.proxima = 0;
            cambios.push("ya no se lanza solo".into());
        } else {
            n.proxima = crate::memoria::unix_secs() + u64::from(h) * 3600;
            n.permanente = true; // uno programado no puede archivarse y morir
            cambios.push(format!("se lanza solo cada {}", cada_texto(h)));
        }
    }

    // Textos.
    if !e.rol.trim().is_empty() {
        let rol = recorte(&e.rol);
        if rol != n.rol {
            n.rol = rol;
            cambios.push("nuevo rol del sistema".into());
        }
    }
    if !e.objetivo.trim().is_empty() {
        let objetivo = recorte(&e.objetivo);
        if objetivo != n.contrato.objetivo {
            n.contrato.objetivo = objetivo;
            cambios.push("objetivo actualizado".into());
        }
    }
    if !e.fuera_de_alcance.trim().is_empty() {
        let fuera = recorte(&e.fuera_de_alcance);
        if fuera != n.contrato.fuera_de_alcance {
            n.contrato.fuera_de_alcance = fuera;
            cambios.push("fuera de alcance actualizado".into());
        }
    }
    if let Some(t) = &e.criterio_exito {
        let criterio = recorte(t);
        if criterio != n.contrato.criterio_exito {
            n.contrato.criterio_exito = criterio;
            cambios.push("criterio de éxito actualizado".into());
        }
    }

    // Presupuesto, siempre dentro de los topes.
    if let Some(p) = &e.presupuesto {
        let actual = n.presupuesto.unwrap_or(DEFECTO);
        let nuevo = Presupuesto {
            turnos: p.turnos.unwrap_or(actual.turnos).clamp(1, TOPES.turnos),
            tokens: p.tokens.unwrap_or(actual.tokens).clamp(1000, TOPES.tokens),
            minutos: p.minutos.unwrap_or(actual.minutos).clamp(1, TOPES.minutos),
        };
        if nuevo != actual || n.presupuesto.is_none() {
            let recortado = p.turnos.is_some_and(|t| t > TOPES.turnos)
                || p.tokens.is_some_and(|t| t > TOPES.tokens)
                || p.minutos.is_some_and(|t| t > TOPES.minutos);
            n.presupuesto = Some(nuevo);
            cambios.push(format!("presupuesto: {} rondas, {} tokens, {} min", nuevo.turnos, nuevo.tokens, nuevo.minutos));
            if recortado {
                cambios.push("el presupuesto pedido se recortó al máximo".into());
            }
        }
    }

    // Skills: solo un subconjunto de las que traía el agente importado.
    if let Some(pedidas) = &e.skills {
        let disponibles = match &n.importado {
            Some(imp) => imp.skills.clone(),
            None => return Err("solo un sistema importado tiene skills que elegir".into()),
        };
        let mut limpias: Vec<String> = vec![];
        for k in pedidas.iter().map(|x| x.trim()).filter(|x| !x.is_empty()) {
            if !disponibles.iter().any(|d| d == k) {
                return Err(format!("la skill «{k}» no está entre las del agente importado ({})", lista_o_ninguna(&disponibles)));
            }
            if !limpias.iter().any(|d| d == k) {
                limpias.push(k.to_string());
            }
        }
        if limpias != disponibles {
            if let Some(imp) = n.importado.as_mut() {
                imp.skills = limpias.clone();
            }
            cambios.push(if limpias.is_empty() { "el sistema se queda sin skills".into() } else { format!("skills: {}", limpias.join(", ")) });
        }
    }

    // Salidas primero, para liberar huecos e ids.
    for id in &e.quitar {
        let id = id.trim();
        if id.is_empty() {
            continue;
        }
        let i = n.equipo.iter().position(|x| x.id == id).ok_or_else(|| format!("no hay ningún subagente «{id}» en el sistema"))?;
        // La mejora continua nunca quita una puerta: quien revisa se queda.
        let quien = format!("{id} {}", n.equipo[i].nombre).to_lowercase();
        if quien.contains("revisor") || quien.contains("reviewer") {
            return Err(format!("«{id}» es el revisor del flujo: no se puede quitar"));
        }
        let fuera = n.equipo.remove(i);
        equipo_tocado = true;
        cambios.push(format!("quitado «{}» ({})", fuera.nombre, fuera.id));
    }

    // Entradas: ids con `slug`, sin repetir y nunca «director» ni «tests».
    let mut pendientes: Vec<(String, String)> = vec![];
    if !e.agregar.is_empty() {
        let total = n.equipo.len() + e.agregar.len();
        if total > MAX_SUBAGENTES {
            return Err(format!("un sistema lleva como mucho {MAX_SUBAGENTES} subagentes (quedarían {total})"));
        }
        let mut ids: HashSet<String> = n.equipo.iter().map(|x| x.id.clone()).collect();
        for nuevo in &e.agregar {
            let nombre: String = nuevo.nombre.trim().chars().take(32).collect();
            let id = slug(&nombre);
            if id.is_empty() || id == "director" || id == "tests" {
                return Err(format!("nombre de subagente no válido: «{nombre}»"));
            }
            if !ids.insert(id.clone()) {
                return Err(format!("id de subagente repetido: «{id}»"));
            }
            let m = match nuevo.modelo.as_deref().map(str::trim).filter(|x| !x.is_empty()) {
                Some(t) => modelo_de(cfg, t)?,
                None => modelo_barato(cfg).ok_or("el catálogo de modelos está vacío")?,
            };
            let escribe = nuevo.escribe && puede && m.puede_editar;
            if nuevo.escribe && !escribe {
                cambios.push(format!("«{nombre}» queda en solo lectura"));
            }
            let mcp = mcp_aceptados(&n, &nuevo.mcp)?;
            let respaldo = relevo(cfg, &m.id, escribe);
            n.equipo.push(Sub {
                id: id.clone(),
                nombre,
                rol: recorte(&nuevo.rol),
                modelo: m.id.clone(),
                respaldo,
                escribe,
                reporta_a: None,
                mcp,
                definicion: None,
            });
            equipo_tocado = true;
            cambios.push(format!("añadido «{}» ({id}) con modelo «{}»", n.equipo.last().map(|x| x.nombre.clone()).unwrap_or_default(), nombre_de(m)));
            if let Some(destino) = nuevo.reporta_a.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
                pendientes.push((id, destino.to_string()));
            }
        }
    }

    // Modelos: el director solo entre los que dirigen.
    for (clave, texto) in &e.modelos {
        let clave = clave.trim();
        let m = modelo_de(cfg, texto)?;
        if clave.eq_ignore_ascii_case("director") {
            if !m.puede_dirigir {
                return Err(format!("el modelo «{}» no puede dirigir", m.id));
            }
            if n.modelo != m.id {
                n.modelo = m.id.clone();
                cambios.push(format!("el director pasa a «{}»", nombre_de(m)));
            }
            continue;
        }
        let i = n.equipo.iter().position(|x| x.id == clave).ok_or_else(|| format!("no hay ningún subagente «{clave}» al que cambiar el modelo"))?;
        let etiqueta = nombre_de(m);
        let mid = m.id.clone();
        let puede_editar = m.puede_editar;
        let nombre = n.equipo[i].nombre.clone();
        if n.equipo[i].modelo != mid {
            n.equipo[i].modelo = mid.clone();
            equipo_tocado = true;
            cambios.push(format!("«{nombre}» pasa a «{etiqueta}»"));
        }
        if n.equipo[i].respaldo.as_deref() == Some(mid.as_str()) {
            let escribe = n.equipo[i].escribe;
            n.equipo[i].respaldo = relevo(cfg, &mid, escribe);
        }
        // El modelo nuevo nunca añade escritura; si no puede editar, la quita.
        if n.equipo[i].escribe && !(puede && puede_editar) {
            n.equipo[i].escribe = false;
            cambios.push(format!("«{nombre}» queda en solo lectura con ese modelo"));
        }
    }

    // MCP por subagente (y el del director, que solo se comprueba: viaja en la definición importada).
    for (clave, lista) in &e.mcp {
        let clave = clave.trim();
        let aceptados = mcp_aceptados(&n, lista)?;
        if clave.eq_ignore_ascii_case("director") {
            cambios.push(if aceptados.is_empty() { "el director se queda sin MCP".into() } else { format!("mcp del director: {}", aceptados.join(", ")) });
            continue;
        }
        let i = n.equipo.iter().position(|x| x.id == clave).ok_or_else(|| format!("no hay ningún subagente «{clave}» al que dar MCP"))?;
        if n.equipo[i].mcp != aceptados {
            n.equipo[i].mcp = aceptados.clone();
            equipo_tocado = true;
            cambios.push(if aceptados.is_empty() {
                format!("«{clave}» se queda sin MCP")
            } else {
                format!("«{clave}» usa MCP: {}", aceptados.join(", "))
            });
        }
    }

    // A quién reporta cada uno (también los recién añadidos, ya con todo el equipo en su sitio).
    for (id, destino) in pendientes {
        if fijar_reporta(&mut n, &id, &destino)? {
            equipo_tocado = true;
            cambios.push(format!("«{id}» reporta a «{destino}»"));
        }
    }
    for (clave, destino) in &e.reporta {
        let id = clave.trim();
        if fijar_reporta(&mut n, id, destino.trim())? {
            equipo_tocado = true;
            cambios.push(if destino.trim().is_empty() || destino.trim().eq_ignore_ascii_case("director") {
                format!("«{id}» reporta al director")
            } else {
                format!("«{id}» reporta a «{}»", destino.trim())
            });
        }
    }

    if equipo_tocado {
        n.equipo_fijo = true;
    }
    *s = n;
    Ok(cambios)
}

// ---------- Definiciones importadas ----------

/// Fin de la cabecera frontmatter (índice justo después de la línea `---` de cierre), si la hay.
fn fin_cabecera(texto: &str) -> Option<usize> {
    let mut pos = 0usize;
    let mut primera = true;
    for linea in texto.split_inclusive('\n') {
        let fin = pos + linea.len();
        let limpia = linea.trim_end_matches(['\r', '\n']).trim_start_matches('\u{feff}').trim();
        if primera {
            if limpia != "---" {
                return None;
            }
            primera = false;
        } else if limpia == "---" {
            return Some(fin);
        }
        pos = fin;
    }
    None
}

fn huella(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn id_respaldo() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    format!("d{}-{}-{}", crate::memoria::unix_secs(), std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}

/// Diff de líneas, solo con `-` (fuera) y `+` (entra), como mucho `DIFF_MAX` líneas.
fn diff_lineas(viejo: &str, nuevo: &str) -> String {
    let a: Vec<&str> = viejo.lines().collect();
    let b: Vec<&str> = nuevo.lines().collect();
    let mut ops: Vec<(u8, &str)> = vec![]; // 0 = igual, 1 = fuera, 2 = entra
    if a.len().saturating_mul(b.len()) <= 1_000_000 {
        let (n, m) = (a.len(), b.len());
        let mut t = vec![vec![0u32; m + 1]; n + 1];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                t[i][j] = if a[i] == b[j] { t[i + 1][j + 1] + 1 } else { t[i + 1][j].max(t[i][j + 1]) };
            }
        }
        let (mut i, mut j) = (0usize, 0usize);
        while i < n && j < m {
            if a[i] == b[j] {
                ops.push((0, a[i]));
                i += 1;
                j += 1;
            } else if t[i + 1][j] >= t[i][j + 1] {
                ops.push((1, a[i]));
                i += 1;
            } else {
                ops.push((2, b[j]));
                j += 1;
            }
        }
        while i < n {
            ops.push((1, a[i]));
            i += 1;
        }
        while j < m {
            ops.push((2, b[j]));
            j += 1;
        }
    } else {
        // Archivo enorme: prefijo y sufijo comunes, y el resto cae entero.
        let pre = a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count();
        let mut suf = 0;
        while suf < a.len() - pre && suf < b.len() - pre && a[a.len() - 1 - suf] == b[b.len() - 1 - suf] {
            suf += 1;
        }
        for &l in &a[pre..a.len() - suf] {
            ops.push((1, l));
        }
        for &l in &b[pre..b.len() - suf] {
            ops.push((2, l));
        }
    }
    let mut lineas: Vec<String> =
        ops.iter().filter(|(k, _)| *k != 0).map(|(k, l)| format!("{}{l}", if *k == 1 { "-" } else { "+" })).collect();
    if lineas.len() > DIFF_MAX {
        let resto = lineas.len() - (DIFF_MAX - 1);
        lineas.truncate(DIFF_MAX - 1);
        lineas.push(format!("… {resto} líneas más"));
    }
    lineas.join("\n")
}

/// Cambia el CUERPO de la definición de `agente` (nombre de archivo sin `.md` o su clave), deja la cabecera como estaba,
/// guarda copia en `respaldos/<id>/` y devuelve `(id de respaldo, diff)`.
pub fn editar_definicion(imp: &Importado, agente: &str, cuerpo: &str, respaldos: &Path) -> Result<(String, String), String> {
    let agente = agente.trim();
    let (clave, ruta) = imp
        .definiciones
        .iter()
        .find(|(k, p)| k.trim() == agente || p.file_stem().is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(agente)))
        .map(|(k, p)| (k.to_string(), p.to_path_buf()))
        .ok_or_else(|| format!("«{agente}» no tiene definición importada; hay: {}", lista_o_ninguna(&imp.definiciones.keys().cloned().collect::<Vec<_>>())))?;

    let original = std::fs::read_to_string(&ruta).map_err(|e| format!("no se pudo leer {}: {e}", ruta.display()))?;

    let (_, secretos) = crate::secretos::ocultar(cuerpo);
    if secretos > 0 {
        return Err(format!("la definición parece llevar {secretos} secreto(s); quítalos antes de guardarla"));
    }

    let corte = fin_cabecera(&original).unwrap_or(0);
    let mut texto = String::with_capacity(corte + cuerpo.len() + 1);
    texto.push_str(&original[..corte]);
    texto.push_str(cuerpo);
    if !texto.ends_with('\n') {
        texto.push('\n');
    }

    // Respaldo ANTES de escribir.
    let id = id_respaldo();
    let dir = respaldos.join(&id);
    std::fs::create_dir_all(&dir).map_err(|e| format!("no se pudo crear el respaldo {}: {e}", dir.display()))?;
    std::fs::write(dir.join("original.md"), original.as_bytes()).map_err(|e| format!("no se pudo guardar el original: {e}"))?;
    std::fs::write(dir.join("ruta.txt"), ruta.to_string_lossy().as_bytes()).map_err(|e| format!("no se pudo guardar la ruta: {e}"))?;
    std::fs::write(dir.join("agente.txt"), clave.as_bytes()).map_err(|e| format!("no se pudo guardar el agente: {e}"))?;
    std::fs::write(dir.join("huella.txt"), huella(texto.as_bytes())).map_err(|e| format!("no se pudo guardar la huella: {e}"))?;

    std::fs::write(&ruta, texto.as_bytes()).map_err(|e| format!("no se pudo escribir {}: {e}", ruta.display()))?;
    Ok((id, diff_lineas(&original, &texto)))
}

/// Deshace `editar_definicion`: restaura el original si nadie tocó el archivo después.
pub fn deshacer_definicion(respaldos: &Path, id: &str) -> Result<PathBuf, String> {
    let id = id.trim();
    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(format!("id de respaldo no válido: «{id}»"));
    }
    let dir = respaldos.join(id);
    let ruta_txt = std::fs::read_to_string(dir.join("ruta.txt")).map_err(|e| format!("el respaldo «{id}» no tiene ruta.txt: {e}"))?;
    let ruta = PathBuf::from(ruta_txt.trim());
    if ruta.as_os_str().is_empty() {
        return Err(format!("el respaldo «{id}» no dice qué archivo restaurar"));
    }
    let original = std::fs::read(dir.join("original.md")).map_err(|e| format!("el respaldo «{id}» no tiene original.md: {e}"))?;
    if let Ok(guardada) = std::fs::read_to_string(dir.join("huella.txt")) {
        let guardada = guardada.trim();
        if !guardada.is_empty()
            && let Ok(actual) = std::fs::read(&ruta)
            && huella(&actual) != guardada
        {
            return Err("la definición cambió después del respaldo: no se deshace".into());
        }
    }
    if let Some(padre) = ruta.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(padre).map_err(|e| format!("no se pudo preparar {}: {e}", padre.display()))?;
    }
    std::fs::write(&ruta, &original).map_err(|e| format!("no se pudo restaurar {}: {e}", ruta.display()))?;
    Ok(ruta)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sistemas::Fase;
    use serde_json::json;
    use std::sync::atomic::AtomicU32;

    /// Catálogo de prueba: uno que dirige y edita, dos gratis, un lector que no edita, un Nemotron para el texto único.
    const LINCE: &str = r##"
[[modelos]]
id = "claude-dir"
nombre = "Claude Dir"
etiqueta = "Claude Dir"
comando = ["claude", "-p"]
formato = "claude-stream"
entrada = "stdin"
costo = "pago"
puede_dirigir = true
puede_editar = true

[[modelos]]
id = "gratis"
nombre = "Gratis Flash"
comando = ["gratis-bin"]
costo = "gratis"
puede_editar = true

[[modelos]]
id = "lector"
nombre = "Lector"
comando = ["lector-bin"]
costo = "pago"
puede_editar = false

[[modelos]]
id = "nemotron-3"
nombre = "Nemotron 3 Ultra"
comando = ["nv", "-p"]
costo = "cuota"
puede_dirigir = true
puede_editar = true

[[modelos]]
id = "flash-pago"
nombre = "Flash Pago"
comando = ["fp", "-p"]
costo = "pago"
puede_editar = true

[director]
id = "director"
nombre = "Director"
modelo_id = "claude-dir"

[[agentes]]
id = "escritor"
nombre = "Escritor"
modelo_id = "claude-dir"
solo_lectura = false
"##;

    fn config() -> Config {
        Config::desde_texto(LINCE).expect("la config de prueba debe ser válida")
    }

    /// El mismo equipo con el único `[[agentes]]` en solo lectura: el principal no puede escribir.
    fn config_sin_escritores() -> Config {
        Config::desde_texto(&LINCE.replace("solo_lectura = false", "solo_lectura = true")).expect("la config de prueba debe ser válida")
    }

    fn temp_dir(test: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("lince-editar-{test}-{}-{nanos}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn sub(id: &str, nombre: &str, modelo: &str, escribe: bool) -> Sub {
        Sub { id: id.into(), nombre: nombre.into(), modelo: modelo.into(), escribe, ..Sub::default() }
    }

    fn sistema() -> Sistema {
        Sistema {
            id: "x1700000000-1".into(),
            nombre: "Auditoría".into(),
            rol: "Revisar".into(),
            modelo: "claude-dir".into(),
            escribe: true,
            presupuesto: Some(DEFECTO),
            equipo: vec![sub("disenador", "Diseñador", "gratis", false)],
            ..Sistema::default()
        }
    }

    fn edicion(v: serde_json::Value) -> Edicion {
        serde_json::from_value(v).expect("la edición de prueba debe ser válida")
    }

    /// El sistema tal como está, para comprobar que un fallo no lo tocó.
    fn foto(s: &Sistema) -> String {
        serde_json::to_string(s).unwrap()
    }

    // ---------- modelo_de ----------

    #[test]
    fn edicion_rechaza_campos_desconocidos() {
        assert!(serde_json::from_value::<Edicion>(json!({"comando": ["rm"]})).is_err());
        assert!(serde_json::from_value::<Edicion>(json!({"agregar": [{"nombre": "X", "prompt": "y"}]})).is_err());
        // Y lo bueno sí entra, con los valores de serie.
        let e = edicion(json!({"rol": "nuevo"}));
        assert!(e.agregar.is_empty() && e.quitar.is_empty() && e.modelos.is_empty() && e.accion.is_none());
    }

    #[test]
    fn modelo_de_exacto_parcial_y_ambiguo() {
        let cfg = config();
        assert_eq!(modelo_de(&cfg, "gratis").unwrap().id, "gratis");
        assert_eq!(modelo_de(&cfg, "Ultra").unwrap().id, "nemotron-3");
        assert_eq!(modelo_de(&cfg, "NEMOTRON").unwrap().id, "nemotron-3");
        let err = modelo_de(&cfg, "inexistente").unwrap_err();
        assert!(err.contains("opciones"), "{err}");
        assert!(err.contains("nemotron-3"), "las opciones van en el error: {err}");
        let err = modelo_de(&cfg, "flash").unwrap_err();
        assert!(err.contains("varios"), "{err}");
        // Vacío: error con las opciones.
        assert!(modelo_de(&cfg, "  ").unwrap_err().contains("opciones"));
    }

    // ---------- aplicar ----------

    #[test]
    fn aplicar_agrega_con_slug_y_marca_el_equipo_fijo() {
        let cfg = config();
        let mut s = sistema();
        let e = edicion(json!({
            "agregar": [{"nombre": "Backend Dev", "rol": "Escribe APIs"}],
            "quitar": ["disenador"]
        }));
        let cambios = aplicar(&cfg, &mut s, &e).unwrap();
        assert_eq!(s.equipo.len(), 1);
        assert_eq!(s.equipo[0].id, "backend-dev");
        assert_eq!(s.equipo[0].modelo, "gratis");
        assert!(s.equipo_fijo);
        assert!(cambios.iter().any(|c| c.contains("backend-dev")), "{cambios:?}");
        assert!(cambios.iter().any(|c| c.contains("quitado")), "{cambios:?}");
    }

    #[test]
    fn aplicar_nunca_da_mas_permisos_que_el_principal() {
        // Principal de solo lectura: nadie escribe.
        let cfg = config_sin_escritores();
        let mut s = sistema();
        let e = edicion(json!({"agregar": [{"nombre": "Intruso", "escribe": true}]}));
        let cambios = aplicar(&cfg, &mut s, &e).unwrap();
        assert!(!s.equipo.iter().find(|x| x.id == "intruso").unwrap().escribe);
        assert!(cambios.iter().any(|c| c.contains("solo lectura")), "{cambios:?}");
        // Sistema de solo lectura: tampoco.
        let cfg = config();
        let mut s = sistema();
        s.escribe = false;
        let e = edicion(json!({"agregar": [{"nombre": "Otro", "escribe": true}]}));
        aplicar(&cfg, &mut s, &e).unwrap();
        assert!(!s.equipo.iter().find(|x| x.id == "otro").unwrap().escribe);
        // Modelo que no edita: tampoco.
        let mut s = sistema();
        let e = edicion(json!({"agregar": [{"nombre": "Tercero", "escribe": true, "modelo": "lector"}]}));
        aplicar(&cfg, &mut s, &e).unwrap();
        assert!(!s.equipo.iter().find(|x| x.id == "tercero").unwrap().escribe);
    }

    #[test]
    fn aplicar_el_director_solo_puede_ser_uno_que_dirija() {
        let cfg = config();
        let mut s = sistema();
        let antes = foto(&s);
        let e = edicion(json!({"modelos": {"director": "gratis"}}));
        let err = aplicar(&cfg, &mut s, &e).unwrap_err();
        assert!(err.contains("dirigir"), "{err}");
        assert_eq!(foto(&s), antes);
        let e = edicion(json!({"modelos": {"director": "Nemotron"}}));
        aplicar(&cfg, &mut s, &e).unwrap();
        assert_eq!(s.modelo, "nemotron-3");
        assert!(!s.equipo_fijo, "cambiar el director no fija el equipo");
    }

    #[test]
    fn aplicar_es_todo_o_nada() {
        let cfg = config();
        let mut s = sistema();
        let antes = foto(&s);
        let e = edicion(json!({
            "rol": "Otro rol",
            "agregar": [{"nombre": "Nuevo"}],
            "quitar": ["fantasma"]
        }));
        assert!(aplicar(&cfg, &mut s, &e).is_err());
        assert_eq!(foto(&s), antes);
    }

    #[test]
    fn aplicar_rechaza_ids_repetidos_o_reservados() {
        let cfg = config();
        let mut s = sistema();
        for v in [
            json!({"agregar": [{"nombre": "Director"}]}),
            json!({"agregar": [{"nombre": "Tests"}]}),
            json!({"agregar": [{"nombre": "Diseñador"}]}),
            json!({"agregar": [{"nombre": "Repetido"}, {"nombre": "repetido"}]}),
        ] {
            assert!(aplicar(&cfg, &mut s, &edicion(v.clone())).is_err(), "debía fallar: {v}");
        }
        assert_eq!(s.equipo.len(), 1);
        assert!(!s.equipo_fijo);
    }

    #[test]
    fn aplicar_respeta_el_tope_de_subagentes() {
        let cfg = config();
        let mut s = sistema();
        s.equipo = (0..MAX_SUBAGENTES).map(|i| sub(&format!("s{i}"), &format!("S{i}"), "gratis", false)).collect();
        let e = edicion(json!({"agregar": [{"nombre": "Uno más"}]}));
        let err = aplicar(&cfg, &mut s, &e).unwrap_err();
        assert!(err.contains(MAX_SUBAGENTES.to_string().as_str()), "{err}");
        let e = edicion(json!({"quitar": ["s0"], "agregar": [{"nombre": "Uno más"}]}));
        aplicar(&cfg, &mut s, &e).unwrap();
        assert_eq!(s.equipo.len(), MAX_SUBAGENTES);
    }

    #[test]
    fn aplicar_mcp_solo_entre_los_del_importado() {
        let cfg = config();
        let mut s = sistema();
        let e = edicion(json!({"agregar": [{"nombre": "Redactor", "mcp": ["memoria"]}]}));
        let err = aplicar(&cfg, &mut s, &e).unwrap_err();
        assert!(err.contains("importado"), "{err}");

        s.importado = Some(Importado { agente: "auditor".into(), mcp: vec!["memoria".into(), "docs".into()], ..Importado::default() });
        let e = edicion(json!({"agregar": [{"nombre": "Redactor", "mcp": ["memoria"]}]}));
        aplicar(&cfg, &mut s, &e).unwrap();
        assert_eq!(s.equipo.iter().find(|x| x.id == "redactor").unwrap().mcp, vec!["memoria".to_string()]);

        let e = edicion(json!({"mcp": {"redactor": ["shell"]}}));
        assert!(aplicar(&cfg, &mut s, &e).is_err());
        let e = edicion(json!({"mcp": {"redactor": ["docs"]}}));
        aplicar(&cfg, &mut s, &e).unwrap();
        assert_eq!(s.equipo.iter().find(|x| x.id == "redactor").unwrap().mcp, vec!["docs".to_string()]);
    }

    #[test]
    fn aplicar_skills_solo_subconjunto_de_las_del_importado() {
        let cfg = config();
        let mut s = sistema();
        let e = edicion(json!({"skills": ["revisar"]}));
        assert!(aplicar(&cfg, &mut s, &e).is_err(), "sin importado no hay skills que elegir");

        s.importado = Some(Importado { skills: vec!["revisar".into(), "probar".into()], ..Importado::default() });
        let e = edicion(json!({"skills": ["revisar"]}));
        let cambios = aplicar(&cfg, &mut s, &e).unwrap();
        assert_eq!(s.importado.as_ref().unwrap().skills, vec!["revisar".to_string()]);
        assert!(cambios.iter().any(|c| c.contains("skills")), "{cambios:?}");

        let e = edicion(json!({"skills": ["inventada"]}));
        assert!(aplicar(&cfg, &mut s, &e).is_err());
    }

    #[test]
    fn aplicar_presupuesto_se_recorta_a_los_topes() {
        let cfg = config();
        let mut s = sistema();
        let e = edicion(json!({"presupuesto": {"turnos": 500, "tokens": 99000000, "minutos": 9999}}));
        let cambios = aplicar(&cfg, &mut s, &e).unwrap();
        assert_eq!(s.presupuesto, Some(TOPES));
        assert!(cambios.iter().any(|c| c.contains("recort")), "{cambios:?}");
    }

    #[test]
    fn aplicar_cambia_los_textos_del_contrato() {
        let cfg = config();
        let mut s = sistema();
        let e = edicion(json!({
            "rol": "  Nuevo rol  ",
            "objetivo": "Migrar la base",
            "fuera_de_alcance": "Nada de producción",
            "criterio_exito": "Tests en verde"
        }));
        aplicar(&cfg, &mut s, &e).unwrap();
        assert_eq!(s.rol, "Nuevo rol");
        assert_eq!(s.contrato.objetivo, "Migrar la base");
        assert_eq!(s.contrato.fuera_de_alcance, "Nada de producción");
        assert_eq!(s.contrato.criterio_exito, "Tests en verde");
        // Un texto vacío no borra lo que había.
        aplicar(&cfg, &mut s, &edicion(json!({"rol": "", "objetivo": ""}))).unwrap();
        assert_eq!(s.rol, "Nuevo rol");
        assert_eq!(s.contrato.objetivo, "Migrar la base");
    }

    #[test]
    fn aplicar_cambiar_modelo_no_regala_escritura() {
        let cfg = config();
        // No escribe: pasar a un modelo que sí podría no le da escritura.
        let mut s = sistema();
        aplicar(&cfg, &mut s, &edicion(json!({"modelos": {"disenador": "lector"}}))).unwrap();
        assert_eq!(s.equipo[0].modelo, "lector");
        assert!(!s.equipo[0].escribe);
        // Escribía: pasar a un lector se la quita.
        let mut s = sistema();
        s.equipo[0].escribe = true;
        let cambios = aplicar(&cfg, &mut s, &edicion(json!({"modelos": {"disenador": "Lector"}}))).unwrap();
        assert!(!s.equipo[0].escribe);
        assert!(cambios.iter().any(|c| c.contains("solo lectura")), "{cambios:?}");
        assert!(s.equipo_fijo);
    }

    #[test]
    fn aplicar_valida_la_accion_pero_no_la_ejecuta() {
        let cfg = config();
        let mut s = sistema();
        let cambios = aplicar(&cfg, &mut s, &edicion(json!({"accion": "pausar"}))).unwrap();
        assert_eq!(s.fase, Fase::Propuesto);
        assert!(cambios.iter().any(|c| c.contains("acción")), "{cambios:?}");
        let err = aplicar(&cfg, &mut s, &edicion(json!({"accion": "borrar"}))).unwrap_err();
        assert!(err.contains("pausar"), "{err}");
    }

    #[test]
    fn aplicar_reporta_entre_subs_y_al_director() {
        let cfg = config();
        let mut s = sistema();
        s.equipo.push(sub("redactor", "Redactor", "gratis", false));
        aplicar(&cfg, &mut s, &edicion(json!({"reporta": {"redactor": "disenador"}}))).unwrap();
        assert_eq!(s.equipo.iter().find(|x| x.id == "redactor").unwrap().reporta_a.as_deref(), Some("disenador"));
        aplicar(&cfg, &mut s, &edicion(json!({"reporta": {"redactor": "director"}}))).unwrap();
        assert_eq!(s.equipo.iter().find(|x| x.id == "redactor").unwrap().reporta_a, None);
        assert!(aplicar(&cfg, &mut s, &edicion(json!({"reporta": {"redactor": "nadie"}}))).is_err());
        assert!(aplicar(&cfg, &mut s, &edicion(json!({"reporta": {"redactor": "redactor"}}))).is_err());
    }

    #[test]
    fn aplicar_agregar_puede_reportar_a_otro_recien_llegado() {
        let cfg = config();
        let mut s = sistema();
        let e = edicion(json!({
            "agregar": [
                {"nombre": "Jefe"},
                {"nombre": "Peón", "reporta_a": "jefe"}
            ]
        }));
        aplicar(&cfg, &mut s, &e).unwrap();
        assert_eq!(s.equipo.iter().find(|x| x.id == "peon").unwrap().reporta_a.as_deref(), Some("jefe"));
    }

    // ---------- definiciones importadas ----------

    fn importado(dir: &Path) -> Importado {
        let ruta = dir.join("auditor.md");
        std::fs::write(&ruta, "---\nname: auditor\n---\nCuerpo original\n").unwrap();
        let mut definiciones = BTreeMap::new();
        definiciones.insert("auditor".to_string(), ruta);
        Importado {
            agente: "auditor".into(),
            mcp: vec!["memoria".into()],
            skills: vec!["revisar".into()],
            definiciones,
            ..Importado::default()
        }
    }

    #[test]
    fn editar_definicion_conserva_la_cabecera_y_respalda_antes() {
        let tmp = temp_dir("editar");
        let imp = importado(&tmp);
        let ruta = imp.definiciones.get("auditor").unwrap().clone();
        let respaldos = tmp.join("respaldos");
        let (id, diff) = editar_definicion(&imp, "auditor", "Cuerpo nuevo\n", &respaldos).unwrap();

        let texto = std::fs::read_to_string(&ruta).unwrap();
        assert!(texto.starts_with("---\nname: auditor\n---\n"), "{texto:?}");
        assert!(texto.contains("Cuerpo nuevo"));
        assert!(!texto.contains("Cuerpo original"));

        let dir = respaldos.join(&id);
        assert_eq!(std::fs::read_to_string(dir.join("original.md")).unwrap(), "---\nname: auditor\n---\nCuerpo original\n");
        assert_eq!(std::fs::read_to_string(dir.join("ruta.txt")).unwrap().trim().to_string(), ruta.to_string_lossy().to_string());
        assert!(dir.join("huella.txt").exists());
        assert!(diff.contains("+Cuerpo nuevo"), "{diff}");
        assert!(diff.contains("-Cuerpo original"), "{diff}");
    }

    #[test]
    fn editar_definicion_por_clave_o_por_nombre_de_archivo() {
        let tmp = temp_dir("por-clave");
        let ruta = tmp.join("escritor.md");
        std::fs::write(&ruta, "Sin cabecera\n").unwrap();
        let mut imp = Importado::default();
        imp.definiciones.insert("redactor".to_string(), ruta.clone());
        let respaldos = tmp.join("res");

        editar_definicion(&imp, "escritor", "Otra cosa\n", &respaldos).unwrap();
        assert_eq!(std::fs::read_to_string(&ruta).unwrap(), "Otra cosa\n");
        editar_definicion(&imp, "redactor", "Tercera\n", &respaldos).unwrap();
        assert_eq!(std::fs::read_to_string(&ruta).unwrap(), "Tercera\n");
    }

    #[test]
    fn editar_definicion_rechaza_secretos_y_agentes_desconocidos() {
        let tmp = temp_dir("secreto");
        let imp = importado(&tmp);
        let ruta = imp.definiciones.get("auditor").unwrap().clone();
        let antes = std::fs::read_to_string(&ruta).unwrap();
        let respaldos = tmp.join("res");

        // Armada a trozos: en el código no hay nada con forma de llave.
        let falsa = format!("usa sk-{}\n", "abcdefghijkl".repeat(2));
        let err = editar_definicion(&imp, "auditor", &falsa, &respaldos).unwrap_err();
        assert!(err.contains("secreto"), "{err}");
        assert_eq!(std::fs::read_to_string(&ruta).unwrap(), antes, "no se escribe nada");
        assert!(!respaldos.exists(), "lo que se rechaza no se respalda");

        assert!(editar_definicion(&imp, "fantasma", "x", &respaldos).is_err());
    }

    #[test]
    fn deshacer_definicion_restaura_si_nadie_la_toco() {
        let tmp = temp_dir("deshacer");
        let imp = importado(&tmp);
        let ruta = imp.definiciones.get("auditor").unwrap().clone();
        let original = std::fs::read_to_string(&ruta).unwrap();
        let respaldos = tmp.join("respaldos");

        let (id, _) = editar_definicion(&imp, "auditor", "Cambiado\n", &respaldos).unwrap();
        assert_eq!(deshacer_definicion(&respaldos, &id).unwrap(), ruta);
        assert_eq!(std::fs::read_to_string(&ruta).unwrap(), original);
    }

    #[test]
    fn deshacer_definicion_se_niega_si_cambio_despues() {
        let tmp = temp_dir("deshacer-tarde");
        let imp = importado(&tmp);
        let ruta = imp.definiciones.get("auditor").unwrap().clone();
        let respaldos = tmp.join("respaldos");

        let (id, _) = editar_definicion(&imp, "auditor", "Cambiado\n", &respaldos).unwrap();
        std::fs::write(&ruta, "otra cosa\n").unwrap();
        let err = deshacer_definicion(&respaldos, &id).unwrap_err();
        assert!(err.contains("cambió"), "{err}");
        assert_eq!(std::fs::read_to_string(&ruta).unwrap(), "otra cosa\n");
    }

    #[test]
    fn deshacer_definicion_valida_el_id_y_que_haya_respaldo() {
        let tmp = temp_dir("deshacer-id");
        let respaldos = tmp.join("respaldos");
        std::fs::create_dir_all(&respaldos).unwrap();
        assert!(deshacer_definicion(&respaldos, "../fuera").is_err());
        assert!(deshacer_definicion(&respaldos, "").is_err());
        assert!(deshacer_definicion(&respaldos, "d1-2-3").is_err());
    }

    #[test]
    fn el_diff_se_corta_a_doscientas_lineas() {
        let tmp = temp_dir("diff");
        let ruta = tmp.join("largo.md");
        std::fs::write(&ruta, "---\nx: 1\n---\nviejo\n").unwrap();
        let mut imp = Importado::default();
        imp.definiciones.insert("largo".to_string(), ruta.clone());
        let cuerpo: String = (0..600).map(|i| format!("linea {i}\n")).collect();
        let (_, diff) = editar_definicion(&imp, "largo", &cuerpo, &tmp.join("res")).unwrap();
        assert!(diff.lines().count() <= 200, "{}", diff.lines().count());
        assert!(diff.contains("líneas más"), "{diff}");
    }
}
