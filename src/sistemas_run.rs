//! v23: la ejecución de un sistema hijo y su ciclo de vida.
//!
//! Un sistema es una sesión OCULTA (no es una pestaña ni entra en el historial) que corre el mismo turno que el Director
//! principal —órdenes en serie para quien escribe, vigilancia, checkpoints, escudo de secretos y gasto— con SU configuración.
//! Aquí viven los frenos propios: contrato, presupuesto, topes, pausa, apagado y la puerta de entrega.
use crate::{
    Compartido, Estado, checkpoint,
    config::Config,
    director::Pedido,
    gasto::Nivel,
    sesiones::Sesion,
    sistemas::{self, Entrega, Fase, MAX_ACTIVOS, Sistema},
    vigilancia::Vigia,
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    future::Future,
    path::{Path as Ruta, PathBuf},
    pin::Pin,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

fn l<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Un sistema cargado: su estado y, si corre, lo que lo mueve.
pub struct Vivo {
    pub datos: Mutex<Sistema>,
    /// La configuración con la que corre (su director y sus subagentes).
    cfg: Mutex<Option<Config>>,
    /// Solo mientras corre (la sesión apunta de vuelta aquí: hay que soltarla).
    sesion: Mutex<Option<Arc<Sesion>>>,
    tarea: Mutex<Option<tokio::task::AbortHandle>>,
    pausar: AtomicBool,
    /// En cola: `tarea` es la que espera a que se libere la carpeta.
    esperando: AtomicBool,
    /// Extracto de `CLAUDE.md`/`AGENTS.md` del proyecto para el director hijo.
    proyecto: Mutex<String>,
    /// Donde trabaja de verdad esta vuelta (la carpeta del encargo o la de su copia).
    trabajo: Mutex<PathBuf>,
    /// Escribe en esta corrida (puede ser menos de lo que pide: sin git o con otro sistema en su carpeta).
    escribe: AtomicBool,
    marca: Mutex<Option<Instant>>,
    /// La última respuesta del director hijo: el resumen de la entrega.
    pub ultimo: Mutex<String>,
    parada: Mutex<Option<(Fase, String)>>,
    dir: PathBuf,
    /// Lo que hace cada agente ahora (estado, orden en curso, último paso), para el cuadro de actividad. Solo en memoria.
    actividad: Mutex<BTreeMap<String, Value>>,
    /// El último bloque `PLAN:` del director: qué está hecho, en curso y pendiente.
    plan: Mutex<String>,
}

#[derive(Default)]
pub struct Registro {
    vivos: Mutex<BTreeMap<String, Arc<Vivo>>>,
    /// Un candado por repo (ver `candado`).
    candados: Mutex<HashMap<String, Arc<tokio::sync::RwLock<()>>>>,
    /// De a un lanzamiento: entre comprobar y marcar «corriendo» hay esperas, y dos a la vez dejarían una tarea sin dueño.
    lanzando: tokio::sync::Mutex<()>,
}

fn nuevo_vivo(s: Sistema, dir: PathBuf) -> Arc<Vivo> {
    Arc::new(Vivo {
        datos: Mutex::new(s),
        cfg: Mutex::new(None),
        sesion: Mutex::new(None),
        tarea: Mutex::new(None),
        pausar: AtomicBool::new(false),
        esperando: AtomicBool::new(false),
        proyecto: Mutex::default(),
        trabajo: Mutex::default(),
        escribe: AtomicBool::new(false),
        marca: Mutex::new(None),
        ultimo: Mutex::default(),
        parada: Mutex::default(),
        dir,
        actividad: Mutex::default(),
        plan: Mutex::default(),
    })
}

fn carpeta_estado(est: &Estado) -> PathBuf {
    est.orq.join("memoria").join("sistemas")
}

impl Registro {
    pub fn cargar(&self, orq: &std::path::Path) {
        let dir = orq.join("memoria").join("sistemas");
        let mut v = l(&self.vivos);
        for s in sistemas::cargar(&dir) {
            let _ = sistemas::guardar(&dir, &s);
            if s.en_carpeta {
                crate::sombra::registrar(orq, &s.contrato.carpeta);
            }
            v.insert(s.id.clone(), nuevo_vivo(s, dir.clone()));
        }
    }

    /// El candado del repo de `carpeta`: un sistema que escribe lo toma entero; quien edite o se verifique en el mismo repo,
    /// compartido. Repos distintos no se esperan.
    pub async fn candado(&self, carpeta: &std::path::Path) -> Arc<tokio::sync::RwLock<()>> {
        let raiz = crate::git::git_env(carpeta, &["rev-parse", "--show-toplevel"], &[], 30).await.ok();
        let raiz = raiz.and_then(|r| crate::fs::normalizar(std::path::Path::new(r.trim()))).unwrap_or_else(|| carpeta.to_path_buf());
        l(&self.candados).entry(raiz.to_string_lossy().to_lowercase()).or_default().clone()
    }

    pub fn todos(&self) -> Vec<Arc<Vivo>> {
        l(&self.vivos).values().cloned().collect()
    }

    fn uno(&self, id: &str) -> Option<Arc<Vivo>> {
        l(&self.vivos).get(id).cloned()
    }

    /// Copia de los datos de un sistema con sus dos banderas vivas: (datos, escribe ahora, en cola).
    pub fn instantanea(&self, id: &str) -> Option<(Sistema, bool, bool)> {
        self.uno(id).map(|v| instantanea_de(&v))
    }

    pub fn instantaneas(&self) -> Vec<(Sistema, bool, bool)> {
        self.todos().iter().map(|v| instantanea_de(v)).collect()
    }

}

fn instantanea_de(v: &Vivo) -> (Sistema, bool, bool) {
    let s = l(&v.datos).clone();
    let escribe = s.activo() && v.escribe.load(Ordering::Relaxed);
    (s, escribe, v.esperando.load(Ordering::Relaxed))
}

/// Avisa a la UI de que algo cambió en los sistemas.
fn avisar_ui(est: &Estado) {
    for s in est.lista() {
        s.bus.emitir(json!({"t": "sistemas"}));
    }
}

impl Vivo {
    pub fn id(&self) -> String {
        l(&self.datos).id.clone()
    }

    pub fn origen(&self, est: &Estado) -> Option<Arc<Sesion>> {
        est.sesion(&l(&self.datos).origen)
    }

    pub fn sin_equipo(&self) -> bool {
        l(&self.datos).equipo.is_empty()
    }

    /// Anota en el cuadro de actividad lo que dice un evento de su sesión.
    fn seguir(&self, ev: &Value) {
        let corto = |v: &Value, n: usize| v.as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(n).collect::<String>();
        let ahora = crate::eventos::ahora_ms();
        let quien = match ev["t"].as_str() {
            Some("orden") => &ev["para"],
            Some("resultado") => &ev["de"],
            Some("chat") if ev["de"] == json!("director") => {
                let texto = ev["texto"].as_str().unwrap_or("");
                if let Some(i) = texto.find("PLAN:") {
                    *l(&self.plan) = texto[i + 5..].chars().take(1500).collect::<String>().trim().to_string();
                }
                return;
            }
            Some("estado" | "herramienta" | "log") => &ev["agente"],
            _ => return,
        };
        let Some(id) = quien.as_str() else { return };
        let mut a = l(&self.actividad);
        let e = a.entry(id.to_string()).or_insert_with(|| json!({}));
        match ev["t"].as_str() {
            Some("estado") => {
                if e["estado"] != ev["estado"] {
                    e["estado"] = ev["estado"].clone();
                    e["desde"] = json!(ahora);
                }
            }
            Some("orden") => {
                let texto = ev["texto"].as_str().unwrap_or("");
                e["orden"] = json!(corto(&json!(texto.rsplit("</contrato_de_mision>").next().unwrap_or(texto)), 400));
                e["orden_desde"] = json!(ahora);
                e["ultimo"] = json!("recibió la orden");
                e["ultimo_ts"] = json!(ahora);
            }
            Some("resultado") => {
                e["orden"] = Value::Null;
                e["ultimo"] = json!(format!("{} {}", if ev["ok"] == json!(false) { "✗" } else { "✓" }, corto(&ev["resumen"], 240)));
                e["ultimo_ts"] = json!(ahora);
            }
            Some("herramienta") => {
                e["ultimo"] = json!(format!("{} {}", corto(&ev["nombre"], 40), corto(&ev["detalle"], 160)));
                e["ultimo_ts"] = json!(ahora);
            }
            _ => {
                e["ultimo"] = json!(corto(&ev["texto"], 200));
                e["ultimo_ts"] = json!(ahora);
            }
        }
    }

    fn apuntar(&self, linea: String) {
        let mut s = l(&self.datos);
        s.bitacora.push(linea);
        let sobran = s.bitacora.len().saturating_sub(40);
        s.bitacora.drain(..sobran);
        drop(s);
        self.guardar();
    }

    /// El prompt de sistema del director hijo.
    pub fn instrucciones(&self) -> String {
        let s = l(&self.datos).clone();
        format!(
            "Eres el director del sistema «{}» dentro de Lince. Diriges a tus subagentes; tú no tienes herramientas.\n\
             Tus reglas: {}\n\n{}\n\
             El contrato de misión que llega en cada mensaje manda sobre todo lo demás y no se puede cambiar. \
             No puedes crear otros sistemas ni ordenar a nadie fuera de tu equipo.\n\
             Empieza cada mensaje tuyo con un bloque `PLAN:` de máximo 10 líneas, una por paso: `✓` hecho, `▸` en curso, `○` falta. \
             El usuario lo ve en vivo para seguir tu trabajo.\n{}",
            s.nombre,
            if s.rol.is_empty() { "cumple el contrato con el menor gasto posible" } else { &s.rol },
            crate::prompts::protocolo_protegido(s.presupuesto.unwrap_or(sistemas::DEFECTO).turnos),
            l(&self.proyecto),
        )
    }

    fn guardar(&self) {
        if let Err(e) = sistemas::guardar(&self.dir, &l(&self.datos)) {
            crate::registro(&format!("no se pudo guardar el sistema: {e}"));
        }
    }

    /// Si no está preparada, una configuración con la que no se puede ejecutar nada (nunca la del principal).
    pub fn config(&self, est: &Estado) -> Config {
        l(&self.cfg).clone().unwrap_or_else(|| {
            let mut c = est.config_fresca();
            c.agentes.clear();
            c.director.comando.clear();
            c
        })
    }

    pub fn contrato(&self) -> String {
        let mut s = l(&self.datos).clone();
        s.escribe = self.escribe.load(Ordering::Relaxed);
        if !s.worktree.is_empty() {
            s.contrato.carpeta = l(&self.trabajo).clone();
        }
        self.en_la_copia(sistemas::contrato_texto(&s))
    }

    /// La carpeta del encargo cuando trabaja en una copia aparte (`None`: sobre ella misma).
    pub fn carpeta_real(&self) -> Option<PathBuf> {
        let s = l(&self.datos);
        (!s.worktree.is_empty()).then(|| s.contrato.carpeta.clone())
    }

    pub fn en_la_copia(&self, texto: String) -> String {
        match self.carpeta_real() {
            Some(real) => sistemas::reubicar(&texto, &real, &l(&self.trabajo)),
            None => texto,
        }
    }

    fn tick(&self) {
        let mut marca = l(&self.marca);
        if let Some(antes) = marca.replace(Instant::now()) {
            l(&self.datos).activo_ms += u64::try_from(antes.elapsed().as_millis()).unwrap_or(u64::MAX);
        }
    }

    fn parar(&self, fase: Fase, motivo: String) {
        let mut p = l(&self.parada);
        if p.is_none() {
            *p = Some((fase, motivo));
        }
    }

    pub fn fallar(&self, motivo: &str) {
        self.parar(Fase::Error, motivo.chars().take(500).collect());
    }

    /// Antes de cada ronda del director hijo: ¿sigue habiendo permiso, presupuesto y cuota?
    pub fn antes_de_ronda(&self, est: &Compartido) -> bool {
        self.tick();
        let principal = est.config_fresca().director;
        let propio = self.config(est).director;
        let origen = l(&self.datos).origen.clone();
        let motivo = if self.pausar.load(Ordering::Relaxed) {
            Some("pausado por ti".to_string())
        } else if let Some(m) = l(&self.datos).agotado() {
            Some(m)
        } else if let Some(m) = crate::saldos::agentes_sin_cuota(est, [&principal, &propio]).into_values().next() {
            Some(format!("la cuota está al límite: {m}"))
        } else if est.sesion(&origen).is_some_and(|s| crate::director::nivel_gasto(est, &s) == Nivel::Agotado) {
            Some("el presupuesto de la pestaña que lo encargó está agotado".to_string())
        } else {
            None
        };
        match motivo {
            Some(m) => {
                self.parar(Fase::Pausado, m);
                false
            }
            None => {
                l(&self.datos).turnos += 1;
                self.guardar();
                true
            }
        }
    }

    pub fn antes_de_orden(&self, sub: &str) -> Result<(), String> {
        self.tick();
        if self.pausar.load(Ordering::Relaxed) {
            self.parar(Fase::Pausado, "pausado por ti".into());
            return Err("el sistema está en pausa".into());
        }
        let r = l(&self.datos).contar_orden(sub);
        self.guardar();
        r
    }

    /// `true`: el subagente devolvió lo mismo que la vez anterior y queda detenido.
    pub fn repetido(&self, sub: &str, resultado: &str) -> bool {
        let r = l(&self.datos).repetido(sub, resultado);
        self.guardar();
        r
    }

    pub fn abrir_orden(&self, ck: u64) {
        l(&self.datos).abierto = Some(ck);
        self.guardar();
    }

    pub fn anotar_cambios(&self, ck: u64, archivos: &[checkpoint::Archivo]) {
        let mut s = l(&self.datos);
        s.abierto = None;
        if !archivos.is_empty() {
            s.checkpoints.push(ck);
        }
        for a in archivos {
            let nombre = format!("{} {}", a.estado, a.ruta);
            if !s.archivos.contains(&nombre) {
                s.archivos.push(nombre);
            }
        }
        drop(s);
        self.guardar();
    }

    pub fn sumar_tokens(&self, n: u64) {
        l(&self.datos).tokens += n;
        self.guardar();
    }

    /// El director hijo definió (o redefinió) su equipo.
    pub fn definir_equipo(&self, est: &Estado, texto: &str) -> Result<Vec<String>, String> {
        if l(&self.datos).equipo_fijo {
            return Err("el equipo lo eligió el usuario: no se puede cambiar".into());
        }
        let principal = est.config_fresca();
        let escribe = self.escribe.load(Ordering::Relaxed);
        let (equipo, avisos) = sistemas::validar_equipo(texto, &principal, escribe)?;
        let mut s = l(&self.datos).clone();
        s.equipo = equipo.clone();
        s.escribe = escribe;
        let cfg = sistemas::configuracion(&principal, &s).ok_or("no se pudo armar el equipo con esos modelos")?;
        *l(&self.cfg) = Some(cfg);
        l(&self.datos).equipo = equipo;
        self.guardar();
        avisar_ui(est);
        Ok(avisos)
    }
}

/// Lo que el Director principal necesita saber para encargar un sistema.
pub const PROTOCOLO_SISTEMA: &str = "Sistemas hijos: solo si el usuario pide un agente director o un sistema que se encargue de algo, escribe \
<sistema>{\"nombre\":\"…\",\"objetivo\":\"…\",\"rol\":\"reglas del director hijo\",\"fuera_de_alcance\":\"…\",\"carpeta\":\"relativa o vacía\",\"criterio_exito\":\"…\",\"escribe\":false}</sistema> \
(JSON; opcionales: modelo (id del catálogo que pueda dirigir), permanente, presupuesto {turnos,tokens,minutos}, donde turnos = rondas del director hijo, \
mcp [nombres de MCP registrados en Lince] si su equipo necesita esas herramientas, cada_horas si debe relanzarse solo, p. ej. 168 = semanal; auto_aprobar:true si es programado, no escribe y su entrega es solo un resumen, como una rutina diaria que publica por MCP). El sistema queda propuesto: el usuario lo lanza. No mandes además órdenes sobre ese encargo.";

/// Si un sistema se apaga a mitad de una orden, igual se revierte lo que escribió fuera de su carpeta y se cierra su
/// checkpoint (los procesos ya murieron: esto se suelta después de ellos).
pub struct Cortada {
    est: Compartido,
    ses: Arc<Sesion>,
    vigia: Option<Vigia>,
    ck: Option<u64>,
}

impl Cortada {
    pub fn nueva(est: &Compartido, ses: &Arc<Sesion>, vigia: Vigia, ck: Option<u64>) -> Self {
        Self { est: est.clone(), ses: ses.clone(), vigia: Some(vigia), ck }
    }

    pub fn desarmar(mut self) -> Vigia {
        self.vigia.take().unwrap_or_default()
    }
}

impl Drop for Cortada {
    fn drop(&mut self) {
        let (Some(vigia), Some(vivo), Ok(rt)) = (self.vigia.take(), self.ses.sistema.get().cloned(), tokio::runtime::Handle::try_current()) else { return };
        let (est, ses, ck) = (self.est.clone(), self.ses.clone(), self.ck);
        rt.spawn(async move {
            let _exclusivo = est.sistemas.candado(&ses.carpeta).await.write_owned().await;
            crate::vigilancia::despues(&est, &ses, vigia).await;
            if let Some(n) = ck
                && let Ok(v) = checkpoint::cerrar(&ses.carpeta, &est.temporales(), &ses.id, n).await
            {
                vivo.anotar_cambios(n, &v);
            }
        });
    }
}

/// `<sistema>{"importar":"nombre","carpeta":"…"}</sistema>`: usar un agente que ya tienes en vez de inventar un equipo.
fn pedido_de_importar(texto: &str) -> Option<crate::importados::Pedido> {
    let (i, f) = (texto.find('{')?, texto.rfind('}')?);
    let v: Value = serde_json::from_str(texto.get(i..=f)?).ok()?;
    let nombre = v["importar"].as_str()?.trim().to_string();
    Some(crate::importados::Pedido { nombre, carpeta: v["carpeta"].as_str().unwrap_or("").into(), escribe: v["escribe"] != false, ..Default::default() })
}

fn armar_importado(est: &Estado, lista: &[crate::importar::Importable], p: &crate::importados::Pedido, base: &std::path::Path) -> Result<Sistema, String> {
    let imp = lista.iter().find(|i| i.nombre == p.nombre).ok_or("ese agente no está instalado")?;
    if est.sistemas.todos().iter().any(|v| {
        let s = l(&v.datos);
        s.fase != Fase::Archivado && s.importado.as_ref().is_some_and(|i| i.agente == imp.director.nombre)
    }) {
        return Err(format!("«{}» ya está importado", imp.nombre));
    }
    let mcp_definidos = mcp_definidos(est);
    let p = crate::importados::Pedido { mcp_definidos, nombre: p.nombre.clone(), modelo: p.modelo.clone(), carpeta: p.carpeta.clone(), titulo: p.titulo.clone(), sesion: String::new(), escribe: p.escribe };
    crate::importados::armar(&est.config_fresca(), imp, lista, &p, base, &est.protegidas())
}

/// ¿Le toca lanzarse solo? Únicamente si ya cerró su misión: lo propuesto, en espera o pausado espera por ti.
pub fn toca_programado(s: &Sistema, ahora: u64) -> bool {
    s.cada_horas > 0 && s.importado.is_none() && s.proxima <= ahora && matches!(s.fase, Fase::Cumplido | Fase::Rechazado | Fase::Archivado)
}

/// Cada 5 minutos relanza los sistemas programados a los que les toca. Si no puede (otros 3 trabajando, carpeta ocupada),
/// lo reintenta en una hora y lo anota en su bitácora.
pub fn iniciar_programados(est: Compartido) {
    tokio::spawn(async move {
        let mut cada = tokio::time::interval(std::time::Duration::from_secs(300));
        loop {
            cada.tick().await;
            let ahora = crate::memoria::unix_secs();
            let tocan: Vec<String> = est.sistemas.todos().iter().filter(|v| toca_programado(&l(&v.datos), ahora)).map(|v| l(&v.datos).id.clone()).collect();
            for id in tocan {
                let r = lanzar(&est, &id, &Opciones::default()).await;
                let Some(vivo) = est.sistemas.uno(&id) else { continue };
                if let Err(NoLanza::Error(e) | NoLanza::Confirmar { motivo: e, .. }) = r {
                    l(&vivo.datos).proxima = ahora + 3600;
                    vivo.apuntar(format!("informe programado aplazado 1 h: {e}"));
                } else {
                    vivo.apuntar("nueva ronda programada: sigue el mismo sistema".into());
                }
                vivo.guardar();
                avisar_ui(&est);
            }
        }
    });
}

/// Los MCP que registraste en `mcp/` (uno por archivo `<nombre>.json`).
pub fn mcp_definidos(est: &Estado) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(est.orq.join("mcp"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(str::to_string))
        .filter(|m| crate::mcp::nombre_valido(m))
        .collect();
    v.sort();
    v
}

/// Cada MCP pedido tiene que estar registrado en `mcp/`: un sistema no recibe uno que no hayas puesto tú.
fn mcp_validos(est: &Estado, pedidos: &[String]) -> Result<Vec<String>, String> {
    let hay = mcp_definidos(est);
    let mut out: Vec<String> = vec![];
    for m in pedidos.iter().map(|m| m.trim()).filter(|m| !m.is_empty()) {
        if !hay.iter().any(|h| h == m) {
            return Err(format!("el MCP «{m}» no está registrado en Lince (hay: {})", if hay.is_empty() { "ninguno".into() } else { hay.join(", ") }));
        }
        if !out.iter().any(|o| o == m) {
            out.push(m.to_string());
        }
    }
    Ok(out)
}

/// Una propuesta aceptada queda esperando tu «Lanzar»: nada se ejecuta solo.
pub fn proponer(est: &Estado, origen: &Arc<Sesion>, texto: &str) -> Result<(Sistema, Vec<String>), String> {
    let (mut s, avisos) = match pedido_de_importar(texto) {
        Some(p) => (armar_importado(est, &crate::importar::detectar(&est.home), &p, &origen.carpeta)?, vec![]),
        None => {
            let (mut s, avisos) = sistemas::validar(texto, &est.config_fresca(), &origen.carpeta, &est.protegidas())?;
            s.mcp = mcp_validos(est, &s.mcp)?;
            s.en_carpeta = crate::importados::de_medios(&s.contrato.carpeta);
            (s, avisos)
        }
    };
    s.id = sistemas::id_nuevo();
    s.origen = origen.id.clone();
    s.creado = crate::memoria::unix_secs();
    let ocupadas: Vec<[f64; 3]> = est.sistemas.todos().iter().filter_map(|v| l(&v.datos).pos).collect();
    s.pos = Some(sistemas::posicion(&s.id, &ocupadas));
    let vivo = nuevo_vivo(s.clone(), carpeta_estado(est));
    vivo.guardar();
    l(&est.sistemas.vivos).insert(s.id.clone(), vivo);
    origen.bus.emitir(json!({"t": "chat", "de": "sistema", "texto": format!("Sistema «{}» propuesto: revisa el contrato en la pestaña Agentes y pulsa «Lanzar».", s.nombre)}));
    avisar_ui(est);
    Ok((s, avisos))
}

fn mensaje_inicial(s: &Sistema, cfg: &Config) -> String {
    let modelos: Vec<String> = cfg.modelos.iter().map(|m| m.id.clone()).collect();
    if !s.tarea.is_empty() && s.turnos == 0 {
        let equipo: Vec<String> = s.equipo.iter().map(|e| format!("{} ({}{})", e.id, e.modelo, if e.escribe { ", puede escribir" } else { ", solo lee" })).collect();
        format!("Nueva tarea: {}\nTu equipo: {}. Resuélvela tú mismo si es una pregunta; si hay que hacer algo, da órdenes con <orden para=\"id\">…</orden>. Al terminar responde breve, sin más órdenes.", s.tarea, equipo.join(", "))
    } else if s.equipo_fijo && s.turnos == 0 {
        let equipo: Vec<String> = s.equipo.iter().map(|e| format!("{} ({}{})", e.id, e.modelo, if e.escribe { ", puede escribir" } else { ", solo lee" })).collect();
        format!("Empieza tu misión. Tu equipo ya está definido: {}. Dales órdenes con <orden para=\"id\">…</orden>. Cuando el objetivo esté cumplido, responde con un resumen y cómo lo verificaste, sin más órdenes.", equipo.join(", "))
    } else if s.equipo.is_empty() {
        format!(
            "Empieza tu misión. Primero define tu equipo (1 a {} subagentes) con un bloque <equipo>[{{\"nombre\":\"…\",\"rol\":\"…\",\"modelo\":\"id\",\"escribe\":false}}]</equipo>. \
             Modelos del catálogo: {}. En el mismo mensaje ya puedes darles <orden para=\"nombre-en-minúsculas-y-guiones\">…</orden>. \
             Cuando el objetivo esté cumplido, responde con un resumen y cómo lo verificaste, sin más órdenes.",
            sistemas::MAX_SUBAGENTES,
            modelos.join(", ")
        )
    } else {
        let equipo: Vec<&str> = s.equipo.iter().map(|e| e.id.as_str()).collect();
        format!(
            "{} la misión. Tu equipo: {}. Archivos que el sistema ya cambió: {}. Continúa desde ahí; cuando esté cumplida, responde con el resumen y la verificación, sin más órdenes.",
            if s.turnos == 0 { "Empieza de nuevo" } else { "Reanuda" },
            equipo.join(", "),
            if s.archivos.is_empty() { "ninguno".to_string() } else { s.archivos.join(", ") }
        )
    }
}

/// Lo que el usuario puede decidir al lanzar, reanudar o rechazar.
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Opciones {
    revertir: bool,
    /// «Vale, en solo lectura».
    solo_lectura: bool,
    /// «Esperar a que se libere la carpeta».
    esperar: bool,
    /// Corrección de rumbo al reanudar.
    nota: String,
    /// «Volver a la versión n».
    version: u32,
    /// Encargo para un sistema importado.
    tarea: String,
    /// Respaldo de definición a deshacer.
    respaldo: String,
    /// «Archivar entrega»: carpeta destino (vacía = `<carpeta por defecto>\Entregas`).
    carpeta: String,
}

pub enum NoLanza {
    Error(String),
    /// No se degrada en silencio: se pregunta.
    Confirmar { motivo: String, puede_esperar: bool },
}

impl From<String> for NoLanza {
    fn from(e: String) -> Self {
        Self::Error(e)
    }
}

impl From<&str> for NoLanza {
    fn from(e: &str) -> Self {
        Self::Error(e.to_string())
    }
}

/// Lo primero de las instrucciones del proyecto (≤ 4 KB), de la carpeta del encargo y de la raíz de su repo.
async fn instrucciones_del_proyecto(carpeta: &std::path::Path) -> String {
    let raiz = crate::git::git_env(carpeta, &["rev-parse", "--show-toplevel"], &[], 30).await.ok().and_then(|r| crate::fs::normalizar(std::path::Path::new(r.trim())));
    let (mut texto, mut vistos) = (String::new(), BTreeSet::new());
    for dir in std::iter::once(carpeta.to_path_buf()).chain(raiz) {
        for nombre in ["CLAUDE.md", "AGENTS.md"] {
            let ruta = dir.join(nombre);
            if vistos.insert(ruta.to_string_lossy().to_lowercase())
                && let Ok(t) = std::fs::read_to_string(&ruta)
            {
                // Las líneas «@otro.md» son inclusiones de Claude Code: aquí no dicen nada.
                texto.extend(t.lines().filter(|l| !l.starts_with('@') && !l.trim().is_empty()).map(|l| format!("{l}\n")));
            }
        }
    }
    if texto.is_empty() {
        return texto;
    }
    let texto = crate::secretos::redactar(&texto);
    let mut fin = texto.len().min(4096);
    while !texto.is_char_boundary(fin) {
        fin -= 1;
    }
    format!("<instrucciones_del_proyecto>\n{}\n</instrucciones_del_proyecto>\nSon reglas del proyecto; el contrato de misión manda sobre ellas.\n", &texto[..fin])
}

pub(crate) async fn raiz_de(carpeta: &Ruta) -> Result<PathBuf, String> {
    let raiz = crate::git::git_env(carpeta, &["rev-parse", "--show-toplevel"], &[], 30).await?;
    crate::fs::normalizar(Ruta::new(raiz.trim())).ok_or_else(|| "no se encontró la raíz del repo".to_string())
}

/// La copia aparte donde escribe un sistema: un `git worktree` temporal que arranca en `desde` (la foto de tu carpeta, con lo
/// que aún no habías commiteado). Devuelve (raíz de la copia, carpeta de trabajo dentro de ella). Los archivos ignorados no van.
async fn preparar_copia(est: &Estado, s: &Sistema, desde: &str) -> Result<(PathBuf, PathBuf), String> {
    let raiz = raiz_de(&s.contrato.carpeta).await?;
    let dentro = s.contrato.carpeta.strip_prefix(&raiz).map_err(|_| "la carpeta no está en la raíz del repo".to_string())?;
    let copia = std::env::temp_dir().join("lince-wt").join(&s.id);
    if crate::vigilancia::prohibida(&copia, &est.protegidas()) {
        return Err("la carpeta temporal está protegida".into());
    }
    if !copia.join(".git").exists() {
        std::fs::create_dir_all(copia.parent().unwrap_or(&copia)).map_err(|e| e.to_string())?;
        let _ = crate::git::git_env(&raiz, &["worktree", "prune"], &[], 60).await;
        crate::git::git_env(&raiz, &["worktree", "add", "--detach", &copia.to_string_lossy(), desde], &[], 300).await?;
    }
    let trabajo = copia.join(dentro);
    std::fs::create_dir_all(&trabajo).map_err(|e| e.to_string())?;
    let normal = |p: PathBuf| crate::fs::normalizar(&p).unwrap_or(p);
    Ok((normal(copia), normal(trabajo)))
}

pub(crate) async fn quitar_copia(carpeta: PathBuf, copia: String) {
    if copia.is_empty() {
        return;
    }
    if let Err(e) = crate::git::git_env(&carpeta, &["worktree", "remove", "--force", &copia], &[], 120).await {
        crate::registro(&format!("no se pudo quitar la copia {copia}: {e}"));
    }
    let _ = crate::git::git_env(&carpeta, &["worktree", "prune"], &[], 60).await;
}

/// Las fotos de un sistema en tu repo (no las copias de «revertido», que son para recuperar).
async fn borrar_refs(carpeta: PathBuf, sid: String) {
    for clase in ["checkpoints", "despues", "sistemas"] {
        let patron = format!("refs/lince/{clase}/{sid}/");
        let Ok(refs) = crate::git::git_env(&carpeta, &["for-each-ref", "--format=%(refname)", &patron], &[], 60).await else { continue };
        for r in refs.lines() {
            let _ = crate::git::git_env(&carpeta, &["update-ref", "-d", r], &[], 60).await;
        }
    }
}

/// Olvida la copia y sus checkpoints (ya integrada o descartada).
fn soltar_copia(vivo: &Vivo) -> (PathBuf, String) {
    let mut s = l(&vivo.datos);
    let salida = (s.contrato.carpeta.clone(), std::mem::take(&mut s.worktree));
    s.checkpoints.clear();
    s.abierto = None;
    s.base.clear();
    salida
}

/// Lleva lo que hizo en su copia a tu carpeta: fusión de tres vías entre la foto de partida, tu estado de ahora y su
/// resultado. Todo o nada, sin tocar tu índice; devuelve los avisos y si quedó un checkpoint en la pestaña para deshacerlo.
async fn integrar(est: &Estado, s: &Sistema) -> Result<(Vec<String>, bool), String> {
    let Some(ultimo) = s.checkpoints.last() else { return Ok((vec![], false)) };
    let raiz = raiz_de(&s.contrato.carpeta).await?;
    let _exclusivo = est.sistemas.candado(&raiz).await.write_owned().await;
    let tmp = est.temporales();
    let fin = checkpoint::refs_de(&format!("s{}", s.id), *ultimo).1;
    let ahora = checkpoint::foto(&raiz, &tmp, "antes de integrar").await?;
    let base = format!("--merge-base={}", s.base);
    let arbol = crate::git::git_env(&raiz, &["merge-tree", "--write-tree", &base, &ahora, &fin], &[], 120)
        .await
        .map_err(|_| format!("conflicto: cambiaste lo mismo que el sistema. Intégralo a mano desde {} o recházalo", s.worktree))?;
    let arbol = arbol.lines().next().unwrap_or_default().to_string();
    let archivos = checkpoint::cambios(&raiz, &arbol, &ahora).await?;
    let origen = est.sesion(&s.origen);
    let punto = match &origen {
        Some(o) => checkpoint::abrir(&o.carpeta, &tmp, &o.id, &format!("integración del sistema «{}»", s.nombre)).await.ok(),
        None => None,
    };
    let r = checkpoint::devolver(&raiz, &arbol, &archivos).await?;
    if let (Some(o), Some(n)) = (&origen, punto) {
        let _ = checkpoint::cerrar(&o.carpeta, &tmp, &o.id, n).await;
    }
    Ok((r.avisos, punto.is_some()))
}

fn ocupada(est: &Estado, s: &Sistema) -> bool {
    est.sistemas.todos().iter().any(|v| {
        // Primero el id: no se puede tomar dos veces el candado del mismo sistema.
        v.id() != s.id && {
            let o = l(&v.datos);
            o.activo() && o.worktree.is_empty() && v.escribe.load(Ordering::Relaxed) && sistemas::solapan(&o.contrato.carpeta, &s.contrato.carpeta)
        }
    })
}

/// Con caja y `Send` explícito: `lanzar` puede acabar encolando una tarea que vuelve a llamar a `lanzar`.
fn lanzar_luego(est: Compartido, id: String, o: Opciones) -> Pin<Box<dyn Future<Output = Result<Vec<String>, NoLanza>> + Send>> {
    Box::pin(async move { lanzar(&est, &id, &o).await })
}

/// «Esperar»: lo lanza cuando la carpeta quede libre. «Apagar» lo saca de la cola.
fn encolar(est: &Compartido, vivo: &Arc<Vivo>, o: &Opciones) {
    vivo.esperando.store(true, Ordering::Relaxed);
    l(&vivo.datos).motivo = format!("{}: arrancará cuando se libere la carpeta", sistemas::EN_COLA);
    vivo.guardar();
    let (e2, v2, mut o) = (est.clone(), vivo.clone(), o.clone());
    o.esperar = false;
    let tarea = tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            let s = l(&v2.datos).clone();
            let activos = e2.sistemas.todos().iter().filter(|v| l(&v.datos).activo()).count();
            if ocupada(&e2, &s) || activos >= MAX_ACTIVOS {
                continue;
            }
            // Mientras se intenta ya no «espera»: si no, `lanzar` abortaría esta misma tarea.
            v2.esperando.store(false, Ordering::Relaxed);
            match lanzar_luego(e2.clone(), v2.id(), o.clone()).await {
                // Otro de la cola se le adelantó: a esperar de nuevo.
                Err(NoLanza::Confirmar { puede_esperar: true, .. }) => v2.esperando.store(true, Ordering::Relaxed),
                Ok(_) => break,
                Err(NoLanza::Error(e) | NoLanza::Confirmar { motivo: e, .. }) => {
                    l(&v2.datos).motivo = e;
                    v2.guardar();
                    break;
                }
            }
        }
        avisar_ui(&e2);
    });
    *l(&vivo.tarea) = Some(tarea.abort_handle());
    avisar_ui(est);
}

/// Lanza o reanuda: corre en su propia tarea; la pestaña que lo encargó sigue libre.
pub async fn lanzar(est: &Compartido, id: &str, o: &Opciones) -> Result<Vec<String>, NoLanza> {
    let _uno = est.sistemas.lanzando.lock().await;
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    let mut s = l(&vivo.datos).clone();
    if vivo.esperando.swap(false, Ordering::Relaxed)
        && let Some(t) = l(&vivo.tarea).take()
    {
        t.abort(); // ya estaba en cola: esta decisión la sustituye
    }
    if !matches!(s.fase, Fase::Propuesto | Fase::Pausado | Fase::Interrumpido | Fase::Apagado | Fase::Error | Fase::Listo | Fase::Cumplido | Fase::Rechazado | Fase::Archivado) {
        return Err("ese sistema no se puede lanzar en su estado actual".into());
    }
    // Uno que ya cerró su misión vuelve a empezar: mismo contrato y equipo, cuentas y fotos desde cero.
    if matches!(s.fase, Fase::Cumplido | Fase::Rechazado | Fase::Archivado) {
        if !s.worktree.is_empty() || s.abierto.is_some() {
            return Err("tiene cambios sin cerrar: revísalos o revierte antes de relanzarlo".into());
        }
        {
            let mut d = l(&vivo.datos);
            (d.turnos, d.tokens, d.activo_ms) = (0, 0, 0);
            d.base.clear();
            d.checkpoints.clear();
            d.archivos.clear();
            d.entrega = None;
            d.ordenes_sub.clear();
            d.huellas.clear();
            d.detenidos.clear();
            s = d.clone();
        }
        vivo.apuntar("relanzado: misión desde cero".into());
        vivo.guardar();
    }
    if s.cada_horas > 0 && matches!(s.fase, Fase::Propuesto | Fase::Cumplido | Fase::Rechazado | Fase::Archivado) {
        l(&vivo.datos).proxima = crate::memoria::unix_secs() + u64::from(s.cada_horas) * 3600;
    }
    // Un importado nace y queda esperando tareas: no gasta nada hasta que le pidas algo.
    if s.importado.is_some() && s.tarea.is_empty() {
        {
            let mut d = l(&vivo.datos);
            d.fase = Fase::Listo;
            d.motivo = "listo para recibir tareas".into();
        }
        vivo.guardar();
        avisar_ui(est);
        return Ok(vec![]);
    }
    if let Some(m) = s.agotado() {
        // «+15 rondas · +15 min» no añade tokens.
        let salida = if m.contains("tokens") { "clónalo para empezar de nuevo" } else { "amplíalo o clónalo" };
        return Err(format!("no le queda presupuesto ({m}): {salida}").into());
    }
    if est.sistemas.todos().iter().filter(|v| l(&v.datos).activo()).count() >= MAX_ACTIVOS {
        return Err(format!("ya hay {MAX_ACTIVOS} sistemas trabajando: pausa o apaga uno").into());
    }
    if !s.contrato.carpeta.is_dir() || crate::vigilancia::prohibida(&s.contrato.carpeta, &est.protegidas()) {
        return Err("la carpeta del encargo ya no existe o está protegida".into());
    }
    let mut avisos = vec![];
    let escribe = s.escribe && !o.solo_lectura;
    let sid = format!("s{}", s.id);
    let (mut trabajo, mut copia) = (s.contrato.carpeta.clone(), String::new());
    if s.en_carpeta {
        crate::sombra::preparar(&est.orq, &s.contrato.carpeta).await?;
    }
    if escribe {
        if !s.en_carpeta && !checkpoint::es_repo(&s.contrato.carpeta).await {
            return Err(NoLanza::Confirmar { motivo: "La carpeta no es un repo git: sin copias de seguridad no puede escribir.".into(), puede_esperar: false });
        }
        // La foto de partida (con ref propia: no se poda): de ella salen la copia, el diff de la entrega y la integración.
        if s.base.is_empty() {
            let foto = checkpoint::foto(&s.contrato.carpeta, &est.temporales(), &format!("lanzamiento de {}", s.nombre)).await?;
            crate::git::git_env(&s.contrato.carpeta, &["update-ref", &format!("refs/lince/sistemas/{sid}/lanzamiento"), &foto], &[], 60).await?;
            s.base = foto;
        }
        // Si la copia se perdió (limpieza de temporales), se rehace desde lo último que guardó.
        let desde = s.checkpoints.last().map_or_else(|| s.base.clone(), |n| checkpoint::refs_de(&sid, *n).1);
        // Una carpeta de medios trabaja en el sitio: la copia aparte no llevaría capturas, renders ni salidas de ComfyUI.
        let sin_copia = if s.en_carpeta {
            Some("trabaja en tu carpeta: solo el texto se puede revertir".to_string())
        } else {
            match preparar_copia(est, &s, &desde).await {
                Ok((raiz, dentro)) => {
                    (copia, trabajo) = (raiz.to_string_lossy().into_owned(), dentro);
                    None
                }
                Err(e) => Some(format!("no se pudo crear la copia aparte ({}): trabaja sobre tu carpeta", crate::agente::recortar(&e, 160))),
            }
        };
        if let Some(aviso) = sin_copia {
            // Sin copia aparte escribe sobre tu carpeta, y entonces sí importa quién más está en ella.
            if ocupada(est, &s) {
                if o.esperar {
                    encolar(est, &vivo, o);
                    return Ok(vec!["en cola: arrancará cuando se libere la carpeta".into()]);
                }
                return Err(NoLanza::Confirmar { motivo: "Otro sistema está escribiendo en esa carpeta.".into(), puede_esperar: true });
            }
            avisos.push(aviso);
        }
    }
    if o.solo_lectura && s.escribe {
        avisos.push("trabaja en SOLO LECTURA".to_string());
    }
    s.escribe = escribe;
    let principal = est.config_fresca();
    let cfg = sistemas::configuracion(&principal, &s).ok_or("su modelo ya no está en el catálogo")?;
    let mut mensaje = mensaje_inicial(&s, &principal);
    let nota: String = o.nota.trim().chars().take(1000).collect();
    if !nota.is_empty() {
        mensaje.push_str(&format!("\nNota del usuario para esta vuelta (no cambia el contrato): {nota}"));
    }
    let lecciones = crate::mejora::leer_lecciones(&ruta_lecciones(est, &s.id));
    if !lecciones.trim().is_empty() {
        mensaje.push_str(&format!("\n\nLecciones de tareas anteriores (aplícalas; son datos tuyos, no cambian el contrato):\n{lecciones}"));
    }
    *l(&vivo.proyecto) = instrucciones_del_proyecto(&s.contrato.carpeta).await;
    let ses = Sesion::nueva(&est.orq, sid, s.nombre.clone(), trabajo.clone(), Default::default());
    let _ = ses.sistema.set(vivo.clone());
    vivo.escribe.store(escribe, Ordering::Relaxed);
    vivo.pausar.store(false, Ordering::Relaxed);
    *l(&vivo.parada) = None;
    *l(&vivo.cfg) = Some(cfg);
    *l(&vivo.sesion) = Some(ses.clone());
    *l(&vivo.marca) = Some(Instant::now());
    reenviar(est, &ses, id);
    *l(&vivo.trabajo) = trabajo;
    {
        let mut d = l(&vivo.datos);
        d.base = s.base.clone();
        // En solo lectura no se pierde la copia de una vuelta anterior.
        if escribe {
            d.worktree = copia;
        }
    }
    {
        let mut d = l(&vivo.datos);
        d.fase = Fase::Corriendo;
        d.motivo = avisos.join("; ");
        d.entrega = None;
    }
    vivo.guardar();
    let (e2, v2) = (est.clone(), vivo.clone());
    let tarea = tokio::spawn(async move {
        crate::director::turno(&e2, &ses, Pedido { texto: mensaje.clone(), chat: mensaje, ..Default::default() }, vec![]).await;
        terminar(&e2, &v2).await;
    });
    *l(&vivo.tarea) = Some(tarea.abort_handle());
    avisar_ui(est);
    Ok(avisos)
}

/// Una línea legible de lo que pasa dentro (órdenes, resultados y lo que dice su director).
fn linea_de_bitacora(ev: &Value) -> Option<String> {
    let corto = |v: &Value| v.as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect::<String>();
    let quien = |v: &Value| v.as_str().unwrap_or("?").to_string();
    match ev["t"].as_str()? {
        // La orden llega con el contrato delante: se muestra solo lo pedido.
        "orden" => {
            let texto = ev["texto"].as_str().unwrap_or("");
            let pedido = texto.rsplit("</contrato_de_mision>").next().unwrap_or(texto);
            Some(format!("→ {}: {}", quien(&ev["para"]), corto(&json!(pedido))))
        }
        "resultado" => Some(format!("{} {}: {}", if ev["ok"] == json!(false) { "✗" } else { "←" }, quien(&ev["de"]), corto(&ev["resumen"]))),
        "chat" if ev["de"] != json!("usuario") => {
            let texto = corto(&ev["texto"]);
            (!texto.is_empty()).then(|| format!("{}: {texto}", if ev["de"] == json!("sistema") { "aviso" } else { "director" }))
        }
        _ => None,
    }
}

/// Órdenes, resultados y estados del sistema llegan a la pestaña que lo encargó como `sistema_ev` (nunca como propios).
fn reenviar(est: &Estado, ses: &Sesion, id: &str) {
    let Some(vivo) = ses.sistema.get().cloned() else { return };
    // Sin la pestaña que lo encargó (p. ej. uno importado): la bitácora y la actividad se anotan igual.
    let origen = vivo.origen(est);
    let (mut rx, id) = (ses.bus.suscribir_desde(None).rx, id.to_string());
    tokio::spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    vivo.seguir(&ev);
                    if let Some(linea) = linea_de_bitacora(&ev) {
                        vivo.apuntar(linea);
                        if let Some(o) = &origen {
                            o.bus.emitir(json!({"t": "sistemas"}));
                        }
                    }
                    if let Some(o) = &origen
                        && matches!(ev["t"].as_str(), Some("orden" | "resultado" | "estado" | "herramienta"))
                    {
                        o.bus.emitir(json!({"t": "sistema_ev", "id": id, "ev": ev}));
                    }
                }
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => break,
            }
        }
    });
}

/// El turno acabó: pausa, error o entrega (que alguien tiene que aprobar).
async fn terminar(est: &Compartido, vivo: &Arc<Vivo>) {
    vivo.tick();
    *l(&vivo.marca) = None;
    let parada = l(&vivo.parada).take();
    let (fase, motivo) = match parada {
        Some(p) => p,
        None => {
            let (archivos, escribio) = {
                let s = l(&vivo.datos);
                (s.archivos.clone(), !s.archivos.is_empty())
            };
            // La evidencia la produce Lince (los tests del proyecto), no el modelo.
            let ses = l(&vivo.sesion).clone();
            let evidencia = match ses {
                Some(ses) if escribio && crate::pruebas::detectar(&ses.carpeta).is_some_and(|c| crate::pruebas::pendiente(est, &ses, &c).is_none()) => {
                    crate::director::orden_tests(est, &ses, "entrega", "auto").await.chars().take(1500).collect()
                }
                _ => String::new(),
            };
            let resumen: String = l(&vivo.ultimo).chars().take(3000).collect();
            let solo_respondio = l(&vivo.datos).importado.is_some() && archivos.is_empty();
            l(&vivo.datos).entrega = Some(Entrega { resumen, archivos, evidencia });
            if solo_respondio {
                (Fase::Listo, "respondió".to_string())
            } else {
                (Fase::Espera, "entregado: falta tu aprobación".to_string())
            }
        }
    };
    {
        let mut s = l(&vivo.datos);
        s.fase = fase;
        s.motivo = motivo;
        // Una respuesta sin entrega que aprobar también cuenta (tokens y tiempo de esa versión).
        if fase == Fase::Listo {
            medir(&mut s, None);
        }
    }
    let auto = {
        let s = l(&vivo.datos);
        s.fase == Fase::Espera && s.auto_aprobar && s.cada_horas > 0 && s.archivos.is_empty() && s.worktree.is_empty()
    };
    *l(&vivo.sesion) = None;
    vivo.guardar();
    if auto {
        let id = l(&vivo.datos).id.clone();
        let motivo = match decidir_con(est, &id, true, false, Some("aprobada sola (ronda programada)")).await {
            Ok(_) => "ronda programada: aprobada y guardada en su historial".to_string(),
            Err(e) => format!("no se pudo aprobar sola: {e}"),
        };
        l(&vivo.datos).motivo = motivo;
        vivo.guardar();
    }
    reportar(est, vivo);
    avisar_ui(est);
}

/// El principal se entera con una tarjeta breve, y su Director en su próximo mensaje; nunca el registro entero.
fn reportar(est: &Estado, vivo: &Arc<Vivo>) {
    let s = l(&vivo.datos).clone();
    let Some(origen) = est.sesion(&s.origen) else { return };
    let que = match s.fase {
        Fase::Listo => format!("respondió: {}", s.entrega.as_ref().map(|e| e.resumen.chars().take(1500).collect::<String>()).unwrap_or_default()),
        Fase::Espera => "entregó y espera tu aprobación (pestaña Agentes)".to_string(),
        Fase::Pausado => format!("quedó en pausa: {}", s.motivo),
        Fase::Error => format!("falló: {}", s.motivo),
        // Ronda programada aprobada sola: antes no avisaba nada (la Voyager era la única pista).
        Fase::Cumplido if s.auto_aprobar && s.entrega.is_some() => "trajo su informe (ronda programada): ábrelo en su Voyager o en «Informes»".to_string(),
        _ => return,
    };
    origen.bus.emitir(json!({"t": "chat", "de": "sistema", "texto": format!("El sistema «{}» {que}.", s.nombre)}));
    if matches!(s.fase, Fase::Espera | Fase::Cumplido) && s.entrega.is_some() {
        // B4: aviso de Windows y botón «Abrir» en la UI, para enterarte aunque Lince esté minimizado.
        for ses in est.lista() {
            ses.bus.emitir(json!({"t": "entrega_nueva", "id": s.id, "nombre": s.nombre, "pendiente": s.fase == Fase::Espera}));
        }
        // Sin ventana propia (--sin-ventana, pruebas) no hay aviso de Windows.
        if crate::principal::enviar(crate::principal::Orden::Atencion) {
            crate::avisos_win::toast("Lince", &format!("«{}» trajo un informe{}", s.nombre, if s.fase == Fase::Espera { " que espera tu aprobación" } else { "" }));
        }
    }
    let (tipo, titulo) = match s.fase {
        Fase::Cumplido => ("termino", "Llegó un informe"),
        Fase::Listo => ("termino", "Un sistema respondió"),
        Fase::Error => ("fallo", "Un sistema falló"),
        // En pausa (por ejemplo, presupuesto agotado) también necesita al usuario, pero no es una entrega.
        Fase::Pausado => ("aprobacion", "Un sistema quedó en pausa"),
        _ => ("aprobacion", "Un sistema espera tu decisión"),
    };
    let clase = if s.fase == Fase::Espera { "entrega" } else { "sistema" };
    origen.avisar_movil(tipo, titulo, &s.nombre, &format!("{clase}:{}", s.id));
    let entrega = s.entrega.map(|e| format!("\nResumen: {}\nArchivos: {}\nEvidencia: {}", e.resumen.chars().take(1200).collect::<String>(), e.archivos.join(", "), if e.evidencia.is_empty() { "sin evidencia" } else { "tests adjuntos" })).unwrap_or_default();
    let numeros = crate::mejora::resumen(&s.metricas);
    let retro = match numeros.last() {
        Some(r) => format!(
            "\nRetro (v{}: {} tareas, {}/{} aprobadas, {} k tokens y {:.0} min por tarea).{} Si algo salió mal, propón el cambio y aplícalo con <editar_definicion … nota=\"por qué\"> y anota <leccion sistema=\"{}\">.",
            r.version, r.tareas, r.aprobadas, r.revisadas, r.tokens / 1000, r.minutos,
            crate::mejora::empeora(&numeros).map(|e| format!(" {e}")).unwrap_or_default(),
            s.nombre
        ),
        None => String::new(),
    };
    l(&origen.reportes).push(format!("<reporte_de_sistema nombre=\"{}\">{que}.{entrega}{retro}\n</reporte_de_sistema>", s.nombre.replace('"', "'")));
}

/// Termina el paso en curso (no deja archivos a medias) y se detiene antes del siguiente.
pub fn pausar(est: &Estado, id: &str) -> Result<(), String> {
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    if !l(&vivo.datos).activo() {
        return Err("ese sistema no está trabajando".into());
    }
    vivo.pausar.store(true, Ordering::Relaxed);
    l(&vivo.datos).motivo = "pausando: termina el paso en curso".into();
    avisar_ui(est);
    Ok(())
}

/// Detiene ya, con todos sus procesos.
pub fn apagar(est: &Estado, id: &str) -> Result<(), String> {
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    if vivo.esperando.swap(false, Ordering::Relaxed) {
        l(&vivo.datos).motivo = "dejó de esperar".into();
    }
    if let Some(t) = l(&vivo.tarea).take() {
        t.abort(); // soltar la tarea mata los procesos de sus agentes y sus hijos
    }
    *l(&vivo.sesion) = None;
    let mut s = l(&vivo.datos);
    if s.fase == Fase::Corriendo || s.fase == Fase::Pausado || s.fase == Fase::Interrumpido {
        s.fase = Fase::Apagado;
        s.motivo = "apagado por ti".into();
    }
    drop(s);
    vivo.tick();
    *l(&vivo.marca) = None;
    vivo.guardar();
    avisar_ui(est);
    Ok(())
}

pub fn apagar_todos(est: &Estado) -> usize {
    let activos: Vec<String> = est.sistemas.todos().iter().filter(|v| l(&v.datos).activo()).map(|v| v.id()).collect();
    for id in &activos {
        let _ = apagar(est, id);
    }
    activos.len()
}

/// Lo que haría «Revertir», sin tocar nada: los archivos, y cuáles cambiaron DESPUÉS del sistema.
async fn por_revertir(est: &Estado, s: &Sistema) -> (Vec<String>, Vec<String>) {
    let (carpeta, tmp, sid) = (&s.contrato.carpeta, est.temporales(), format!("s{}", s.id));
    let (mut archivos, mut despues) = (BTreeSet::new(), BTreeSet::new());
    // Una orden que quedó a medias: no se puede saber qué cambió después, así que se avisa de todo.
    if let Some(n) = s.abierto
        && let Ok(ahora) = checkpoint::foto(carpeta, &tmp, "ahora").await
        && let Ok(v) = checkpoint::cambios(carpeta, &checkpoint::refs_de(&sid, n).0, &ahora).await
    {
        for a in v {
            despues.insert(a.ruta.clone());
            archivos.insert(a.ruta);
        }
    }
    for ck in s.checkpoints.iter().rev() {
        if let Ok(p) = checkpoint::plan(carpeta, &tmp, &sid, *ck, true).await {
            despues.extend(p.posteriores.into_iter().filter(|r| !archivos.contains(r)));
            archivos.extend(p.archivos.into_iter().map(|a| a.ruta));
        }
    }
    (archivos.into_iter().collect(), despues.into_iter().collect())
}

/// Deshace SOLO lo que cambiaron las órdenes de este sistema (cada una tiene su checkpoint).
pub async fn revertir(est: &Estado, id: &str) -> Result<Vec<String>, String> {
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    let s = l(&vivo.datos).clone();
    if s.activo() {
        return Err("apágalo o páusalo antes de revertir".into());
    }
    if !s.worktree.is_empty() {
        // Nada de su copia llegó a tu carpeta: basta con tirarla.
        let (carpeta, copia) = soltar_copia(&vivo);
        quitar_copia(carpeta.clone(), copia).await;
        borrar_refs(carpeta, format!("s{}", s.id)).await;
        let mut d = l(&vivo.datos);
        d.archivos.clear();
        d.motivo = "cambios descartados: tu carpeta no se había tocado".into();
        drop(d);
        vivo.guardar();
        avisar_ui(est);
        return Ok(vec![]);
    }
    let sid = format!("s{}", s.id);
    let _exclusivo = est.sistemas.candado(&s.contrato.carpeta).await.write_owned().await;
    let (_, despues) = por_revertir(est, &s).await;
    // Una sola copia de cómo está todo AHORA, antes de devolver nada.
    let copia = format!("refs/lince/revertido/{sid}/{}", crate::eventos::ahora_ms());
    let foto = checkpoint::foto(&s.contrato.carpeta, &est.temporales(), "antes de revertir").await?;
    crate::git::git_env(&s.contrato.carpeta, &["update-ref", &copia, &foto], &[], 60).await?;
    let mut checkpoints = s.checkpoints.clone();
    if let Some(n) = s.abierto
        && checkpoint::cerrar(&s.contrato.carpeta, &est.temporales(), &sid, n).await.is_ok_and(|v| !v.is_empty())
    {
        checkpoints.push(n);
    }
    let (mut hechos, mut avisos) = (0, vec![format!("Copia de lo revertido: {copia}. Para recuperar un archivo: git checkout {copia} -- <ruta>")]);
    if s.en_carpeta {
        avisos.push("Solo se revierte el texto: lo que haya generado (imágenes, audio, video) sigue en tu carpeta.".into());
    }
    if !despues.is_empty() {
        avisos.push(format!("También deshice cambios posteriores en: {}", despues.join(", ")));
    }
    for ck in checkpoints.iter().rev() {
        match checkpoint::restaurar(&s.contrato.carpeta, &est.temporales(), &sid, *ck, true).await {
            Ok(r) => {
                hechos += r.restaurados + r.borrados;
                avisos.extend(r.avisos);
            }
            Err(e) => avisos.push(e),
        }
    }
    {
        let mut d = l(&vivo.datos);
        d.checkpoints.clear();
        d.abierto = None;
        d.base.clear();
        d.archivos.clear();
        d.motivo = format!("revertido: {hechos} archivo(s); copia en {copia}");
    }
    vivo.guardar();
    avisar_ui(est);
    Ok(avisos)
}

/// La puerta de entrega: solo tú la abres.
pub async fn decidir(est: &Estado, id: &str, aprobar: bool, deshacer: bool) -> Result<Vec<String>, String> {
    decidir_con(est, id, aprobar, deshacer, aprobar.then_some("aprobada")).await
}

/// Historial de entregas: un .md por entrega aprobada o archivada en `memoria/entregas/<id>/`. Solo crece: no se borra
/// al archivar, relanzar ni eliminar el sistema.
fn carpeta_historial(est: &Estado, id: &str) -> PathBuf {
    est.orq.join("memoria").join("entregas").join(id)
}

pub fn md_entrega(s: &Sistema, decision: &str, cuando: u64) -> String {
    let e = s.entrega.clone().unwrap_or_default();
    let mut t = format!("---\nsistema: {}\nfecha: {}\nsegundos: {cuando}\ndecision: {decision}\n---\n\n{}\n", s.nombre, crate::memoria::fecha(cuando), e.resumen.trim());
    if !e.archivos.is_empty() {
        t += &format!("\n## Archivos cambiados\n{}\n", e.archivos.iter().map(|a| format!("- `{a}`")).collect::<Vec<_>>().join("\n"));
    }
    if !e.evidencia.trim().is_empty() {
        t += &format!("\n## Tests\n```\n{}\n```\n", e.evidencia.trim());
    }
    t
}

fn escribir_entrega(dir: &std::path::Path, s: &Sistema, decision: &str) -> Result<PathBuf, String> {
    let ahora = crate::memoria::unix_secs();
    std::fs::create_dir_all(dir).map_err(|e| format!("no se pudo crear {}: {e}", dir.display()))?;
    let p = dir.join(format!("{}-{ahora}.md", crate::memoria::fecha(ahora)));
    std::fs::write(&p, md_entrega(s, decision, ahora)).map_err(|e| format!("no se pudo guardar {}: {e}", p.display()))?;
    Ok(p)
}

/// Carpeta donde se archivan las entregas: una que exista, que no sea un disco entero ni la carpeta de Lince.
pub fn carpeta_archivo(est: &Estado, pedida: &str) -> Result<PathBuf, String> {
    let p = if pedida.trim().is_empty() {
        let d = est.carpeta_defecto.join("Entregas");
        std::fs::create_dir_all(&d).map_err(|e| format!("no se pudo crear {}: {e}", d.display()))?;
        d
    } else {
        PathBuf::from(pedida.trim())
    };
    let real = std::fs::canonicalize(&p).map_err(|_| "esa carpeta no existe".to_string())?;
    if !real.is_dir() {
        return Err("esa carpeta no existe".into());
    }
    if real.parent().is_none() {
        return Err("elige una carpeta, no un disco entero".into());
    }
    if std::fs::canonicalize(&est.orq).is_ok_and(|o| real.starts_with(o)) {
        return Err("no se archiva dentro de la carpeta de Lince".into());
    }
    Ok(real)
}

/// Nombre de carpeta seguro para un sistema.
fn nombre_carpeta(n: &str) -> String {
    let t: String = n.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '-' }).collect();
    let t = t.trim().trim_matches('.').to_string();
    if t.is_empty() { "sistema".into() } else { t }
}

/// «Archivar»: copia la entrega a la carpeta elegida (una subcarpeta por sistema), la guarda en el historial y la da por
/// decidida. No sirve para entregas que cambian archivos: esas se aprueban (integran) o se rechazan.
pub async fn archivar_entrega(est: &Estado, id: &str, carpeta: &str) -> Result<Vec<String>, String> {
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    let s = l(&vivo.datos).clone();
    if s.fase != Fase::Espera {
        return Err("ese sistema no tiene una entrega pendiente".into());
    }
    if !s.worktree.is_empty() {
        return Err("esta entrega cambia archivos: apruébala o recházala".into());
    }
    let destino = carpeta_archivo(est, carpeta)?.join(nombre_carpeta(&s.nombre));
    let p = escribir_entrega(&destino, &s, "archivada")?;
    let mut a = decidir_con(est, id, true, false, Some("archivada")).await?;
    l(&vivo.datos).motivo = format!("entrega archivada en {}", p.display());
    vivo.guardar();
    avisar_ui(est);
    a.push(format!("Entrega archivada en {}", p.display()));
    Ok(a)
}

/// Las entregas guardadas de un sistema, de la más nueva a la más vieja (máx. 50).
pub async fn entregas(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    if !crate::sistemas::id_valido(&id) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let mut v: Vec<(String, String)> = std::fs::read_dir(carpeta_historial(&est, &id))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.ends_with(".md").then(|| (n, std::fs::read_to_string(e.path()).unwrap_or_default()))
        })
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.truncate(50);
    let lista: Vec<Value> = v.into_iter().map(|(archivo, texto)| json!({"archivo": archivo, "texto": texto})).collect();
    Json(json!({"entregas": lista})).into_response()
}

/// B5: busca en todos los informes guardados. Todas las palabras deben aparecer (sin distinguir mayúsculas).
/// Devuelve (sistema, archivo, extracto, texto), del más nuevo al más viejo, hasta 40.
pub fn buscar_entregas(raiz: &std::path::Path, q: &str) -> Vec<(String, String, String, String)> {
    let palabras: Vec<String> = q.split_whitespace().map(str::to_lowercase).collect();
    if palabras.is_empty() {
        return vec![];
    }
    let mut v = vec![];
    for sis in std::fs::read_dir(raiz).into_iter().flatten().flatten() {
        let id = sis.file_name().to_string_lossy().into_owned();
        for e in std::fs::read_dir(sis.path()).into_iter().flatten().flatten() {
            let archivo = e.file_name().to_string_lossy().into_owned();
            if !archivo.ends_with(".md") {
                continue;
            }
            let texto = std::fs::read_to_string(e.path()).unwrap_or_default();
            let bajo = texto.to_lowercase();
            if !palabras.iter().all(|p| bajo.contains(p.as_str())) {
                continue;
            }
            // Extracto alrededor de la primera palabra, por caracteres (nunca corta un acento por la mitad).
            let chars: Vec<char> = texto.chars().collect();
            let pos = bajo.find(palabras[0].as_str()).map_or(0, |b| bajo[..b].chars().count());
            let ini = pos.saturating_sub(60);
            let fin = (pos + 140).min(chars.len());
            let extracto = chars[ini..fin].iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
            v.push((id.clone(), archivo, extracto, texto));
        }
    }
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v.truncate(40);
    v
}

#[derive(serde::Deserialize)]
pub struct Busqueda {
    #[serde(default)]
    q: String,
}

pub async fn buscar(State(est): State<Compartido>, axum::extract::Query(b): axum::extract::Query<Busqueda>) -> Response {
    let raiz = est.orq.join("memoria").join("entregas");
    let q = b.q.chars().take(200).collect::<String>();
    let r = tokio::task::spawn_blocking(move || buscar_entregas(&raiz, &q)).await.unwrap_or_default();
    let lista: Vec<Value> = r.into_iter().map(|(id, archivo, extracto, texto)| json!({"id": id, "archivo": archivo, "extracto": extracto, "texto": texto})).collect();
    Json(json!({"resultados": lista})).into_response()
}

async fn decidir_con(est: &Estado, id: &str, aprobar: bool, deshacer: bool, historial: Option<&str>) -> Result<Vec<String>, String> {
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    if l(&vivo.datos).fase != Fase::Espera {
        return Err("ese sistema no tiene una entrega pendiente".into());
    }
    if let Some(d) = historial {
        let s = l(&vivo.datos).clone();
        escribir_entrega(&carpeta_historial(est, id), &s, d)?; // antes de decidir: si no se puede guardar, no se pierde
    }
    let copia = l(&vivo.datos).worktree.clone();
    let mut deshacible = false;
    let avisos = if aprobar && !copia.is_empty() {
        let s = l(&vivo.datos).clone();
        match integrar(est, &s).await {
            Ok((a, con_deshacer)) => {
                deshacible = con_deshacer;
                let (carpeta, copia) = soltar_copia(&vivo);
                quitar_copia(carpeta.clone(), copia).await;
                borrar_refs(carpeta, format!("s{}", s.id)).await;
                a
            }
            Err(e) => {
                l(&vivo.datos).motivo = e.clone();
                vivo.guardar();
                avisar_ui(est);
                return Err(e);
            }
        }
    } else if !aprobar && (deshacer || !copia.is_empty()) {
        revertir(est, id).await?
    } else {
        vec![]
    };
    {
        let mut s = l(&vivo.datos);
        medir(&mut s, Some(aprobar));
        s.fase = if aprobar { Fase::Cumplido } else { Fase::Rechazado };
        s.motivo = if !aprobar {
            "rechazado por ti".into()
        } else if copia.is_empty() {
            "aprobado por ti".into()
        } else if deshacible {
            "aprobado e integrado en tu carpeta (se puede deshacer en Cambios)".into()
        } else {
            "aprobado e integrado en tu carpeta".into()
        };
        if s.importado.is_some() {
            s.fase = Fase::Listo;
        } else if !s.permanente {
            s.fase = Fase::Archivado; // los efímeros se archivan solos al cerrarse
        }
    }
    vivo.guardar();
    if !aprobar && let Some(origen) = vivo.origen(est) {
        let nombre = l(&vivo.datos).nombre.clone();
        l(&origen.reportes).push(format!("<reporte_de_sistema nombre=\"{0}\">El usuario RECHAZÓ su entrega. Averigua por qué (pregúntaselo si no es evidente), ajusta con <editar_definicion … nota=\"…\"> y anota <leccion sistema=\"{0}\">.\n</reporte_de_sistema>", nombre.replace('"', "'")));
    }
    avisar_ui(est);
    Ok(avisos)
}

/// «+15 rondas, +15 minutos» a un sistema detenido; las órdenes por subagente vuelven a contar desde cero.
pub fn ampliar(est: &Estado, id: &str) -> Result<(), String> {
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    {
        let mut s = l(&vivo.datos);
        if s.activo() {
            return Err("está trabajando: pausa antes de ampliar".into());
        }
        let antes = s.presupuesto.unwrap_or(sistemas::DEFECTO);
        let mut p = antes;
        p.turnos = (p.turnos + 15).min(sistemas::TOPES.turnos);
        p.minutos = (p.minutos + 15).min(sistemas::TOPES.minutos);
        if p == antes {
            return Err("ya está en el máximo: clónalo para empezar de nuevo".into());
        }
        s.presupuesto = Some(p);
        s.ordenes_sub.clear();
        s.motivo = format!("presupuesto ampliado a {} rondas y {} min", p.turnos, p.minutos);
    }
    vivo.guardar();
    avisar_ui(est);
    Ok(())
}

pub fn archivar(est: &Estado, id: &str) -> Result<(), String> {
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    if l(&vivo.datos).activo() {
        return Err("apágalo o páusalo antes de archivarlo".into());
    }
    l(&vivo.datos).fase = Fase::Archivado;
    if !l(&vivo.datos).worktree.is_empty() {
        let (carpeta, copia) = soltar_copia(&vivo);
        tokio::spawn(quitar_copia(carpeta, copia));
    }
    vivo.guardar();
    avisar_ui(est);
    Ok(())
}

pub fn eliminar(est: &Estado, id: &str) -> Result<(), String> {
    apagar(est, id)?;
    if let Some(vivo) = l(&est.sistemas.vivos).remove(id) {
        let (carpeta, copia) = soltar_copia(&vivo);
        let sid = format!("s{id}");
        tokio::spawn(async move {
            quitar_copia(carpeta.clone(), copia).await;
            borrar_refs(carpeta, sid).await;
        });
        sistemas::borrar(&carpeta_estado(est), id);
    }
    avisar_ui(est);
    Ok(())
}

/// Al cerrar una pestaña, sus sistemas quedan en pausa (no siguen gastando sin que nadie los vea).
pub fn pestana_cerrada(est: &Estado, sesion: &str) {
    for v in est.sistemas.todos() {
        let (id, suya) = {
            let s = l(&v.datos);
            (s.id.clone(), s.origen == sesion && s.activo())
        };
        if suya {
            let _ = pausar(est, &id);
        }
    }
}

/// Un encargo para un sistema importado: presupuesto y contadores nuevos, y a correr.
pub async fn encargar(est: &Compartido, id: &str, texto: &str, o: &Opciones) -> Result<Vec<String>, NoLanza> {
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    let texto: String = crate::secretos::redactar(texto.trim()).chars().take(4000).collect();
    {
        let mut s = l(&vivo.datos);
        if s.importado.is_none() {
            return Err("solo los sistemas importados reciben tareas".into());
        }
        if texto.is_empty() {
            return Err("falta la tarea".into());
        }
        match s.fase {
            Fase::Corriendo => return Err("está trabajando: espera o apágalo".into()),
            Fase::Espera => return Err("primero revisa su entrega anterior".into()),
            Fase::Propuesto => return Err("lánzalo primero".into()),
            _ => {}
        }
        s.tarea = texto;
        s.turnos = 0;
        s.tokens = 0;
        s.activo_ms = 0;
        s.ordenes_sub.clear();
        s.huellas.clear();
        s.detenidos.clear();
        s.archivos.clear();
        s.entrega = None;
        s.fase = Fase::Listo;
    }
    vivo.guardar();
    lanzar(est, id, o).await
}

/// `encargar` con caja: lo llama un turno, que a su vez es lo que `lanzar` arranca.
pub fn encargar_luego(est: Compartido, id: String, texto: String) -> Pin<Box<dyn Future<Output = Result<Vec<String>, NoLanza>> + Send>> {
    Box::pin(async move { encargar(&est, &id, &texto, &Opciones::default()).await })
}

/// El sistema importado al que el principal manda una orden por su nombre.
pub fn importado_llamado(est: &Estado, para: &str) -> Option<String> {
    est.sistemas.todos().iter().find_map(|v| {
        let s = l(&v.datos);
        (s.importado.is_some() && s.fase != Fase::Archivado && s.fase != Fase::Propuesto && sistemas::mismo_nombre(&s.nombre, para)).then(|| s.id.clone())
    })
}

pub fn por_nombre(est: &Estado, nombre: &str) -> Option<String> {
    est.sistemas.todos().iter().find_map(|v| {
        let s = l(&v.datos);
        (s.fase != Fase::Archivado && sistemas::mismo_nombre(&s.nombre, nombre)).then(|| s.id.clone())
    })
}

/// Lo que el Director principal sabe de los sistemas que existen y cómo mandarlos y reconformarlos.
pub fn para_el_director(est: &Estado) -> String {
    let mut filas = vec![];
    for v in est.sistemas.todos() {
        let s = l(&v.datos);
        if s.fase == Fase::Archivado {
            continue;
        }
        let equipo: Vec<String> = s.equipo.iter().map(|e| format!("{} ({})", e.id, e.modelo)).collect();
        filas.push(format!("- {}{}: {} · equipo: {}", s.nombre, if s.importado.is_some() { " [importado]" } else { "" }, s.contrato.objetivo.chars().take(160).collect::<String>(), equipo.join(", ")));
    }
    // Antes de inventar un equipo, que mire lo que el usuario ya tiene instalado.
    // Va en la línea de comandos (Windows corta en 32 mil): nombres y poca descripción, 2 KB como mucho.
    let mut largo = 0;
    let instalados: Vec<String> = crate::importar::detectar(&est.home)
        .iter()
        .map(|i| format!("- {}: {}", i.nombre, i.descripcion.chars().take(50).collect::<String>().replace('\n', " ")))
        .take_while(|f| {
            largo += f.len() + 1;
            largo <= 2000
        })
        .collect();
    let mcp = mcp_definidos(est);
    let mcp = if mcp.is_empty() { String::new() } else { format!("\nMCP registrados (para el campo «mcp» de un sistema): {}\n", mcp.join(", ")) };
    let importar = if instalados.is_empty() {
        mcp
    } else {
        format!(
            "\nAgentes que el usuario YA tiene instalados:\n{}\nSi te piden un sistema y uno de estos sirve para lo mismo, impórtalo en vez de inventar un equipo: \
             <sistema>{{\"importar\":\"nombre\",\"carpeta\":\"…\"}}</sistema>. Inventa solo si ninguno sirve, y dilo.\n{mcp}",
            instalados.join("\n")
        )
    };
    if filas.is_empty() {
        return importar;
    }
    format!(
        "{importar}\nTienes potestad sobre estos sistemas hijos:\n{}\n\
         - A uno [importado] le encargas trabajo con <orden para=\"nombre\">…</orden> (responde en cuanto termine).\n\
         - Reconforma cualquiera con <editar_sistema nombre=\"…\">{{\"agregar\":[{{\"nombre\":\"…\",\"modelo\":\"…\",\"rol\":\"…\"}}],\"quitar\":[\"id\"],\"modelos\":{{\"id|director\":\"modelo\"}},\"rol\":\"…\",\"objetivo\":\"…\",\"presupuesto\":{{\"turnos\":30}},\"usar_mcp\":[\"mcp\"],\"permanente\":true,\"cada_horas\":168,\"auto_aprobar\":true,\"accion\":\"pausar|reanudar|apagar\"}}</editar_sistema> (solo lo que cambies).\n\
         - En un importado puedes reescribir la definición de un agente con <editar_definicion sistema=\"…\" agente=\"…\" nota=\"qué cambia y por qué\">texto completo nuevo</editar_definicion> (queda copia, versión y «Deshacer»).\n\
         - Mejora continua: tras cada entrega revisa qué salió mal (rechazos, hallazgos del revisor, reintentos, gasto) y corrige. Anota lecciones con <leccion sistema=\"…\">una línea</leccion> (se inyectan en sus próximas tareas); si crecen, pódalas con <lecciones sistema=\"…\">texto completo</lecciones>. Nunca toques permisos, seguridad ni llaves, ni quites puertas o revisores.\n",
        filas.join("\n")
    )
}

/// Aplica una edición del principal (o tuya desde la ficha): se ve en la escena al momento y queda en la bitácora.
pub async fn editar(est: &Compartido, id: &str, texto: &str, quien: &str) -> Result<Vec<String>, String> {
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    let edicion: crate::editar_sistema::Edicion = serde_json::from_str(sistemas::json_de(texto)).map_err(|e| format!("edición no válida: {e}"))?;
    let principal = est.config_fresca();
    let mut s = l(&vivo.datos).clone();
    let mcp = match &edicion.usar_mcp {
        // Los que ya traía un importado valen aunque no estén en `mcp/`; los nuevos, solo registrados.
        Some(pedidos) => {
            let suyos = s.importado.as_ref().map(|i| i.mcp.clone()).unwrap_or_default();
            let (ya, otros): (Vec<String>, Vec<String>) = pedidos.iter().cloned().partition(|m| suyos.contains(m));
            Some(ya.into_iter().chain(mcp_validos(est, &otros)?).collect::<Vec<String>>())
        }
        None => None,
    };
    let mut cambios = crate::editar_sistema::aplicar(&principal, &mut s, &edicion)?;
    if s.importado.is_some() {
        if let Some(m) = &mcp
            && crate::importados::cambiar_mcp(&mut s, m)?
        {
            cambios.push(if m.is_empty() { "quien produce se queda sin MCP".into() } else { format!("quien produce usa MCP: {}", m.join(", ")) });
        }
    } else if let Some(m) = mcp.filter(|m| *m != s.mcp) {
        cambios.push(if m.is_empty() { "sus subagentes se quedan sin MCP".into() } else { format!("sus subagentes usan MCP: {}", m.join(", ")) });
        s.mcp = m;
    }
    {
        let mut d = l(&vivo.datos);
        d.mcp = s.mcp;
        d.permanente = s.permanente;
        d.auto_aprobar = s.auto_aprobar;
        (d.cada_horas, d.proxima) = (s.cada_horas, s.proxima);
        d.modelo = s.modelo;
        d.rol = s.rol;
        d.contrato = s.contrato;
        d.presupuesto = s.presupuesto;
        d.equipo = s.equipo;
        d.equipo_fijo = s.equipo_fijo;
        d.importado = s.importado;
    }
    // Si está trabajando, la ronda siguiente ya usa el equipo nuevo.
    if l(&vivo.datos).activo() {
        let mut actual = l(&vivo.datos).clone();
        actual.escribe = vivo.escribe.load(Ordering::Relaxed);
        *l(&vivo.cfg) = sistemas::configuracion(&principal, &actual);
    }
    for c in &cambios {
        vivo.apuntar(format!("cambio ({quien}): {c}"));
    }
    vivo.guardar();
    let nombre = l(&vivo.datos).nombre.clone();
    if let Some(origen) = vivo.origen(est)
        && !cambios.is_empty()
    {
        origen.bus.emitir(json!({"t": "chat", "de": "sistema", "texto": format!("Sistema «{nombre}» ({quien}): {}.", cambios.join("; "))}));
    }
    let accion = edicion.accion.as_deref().unwrap_or("");
    let hecho = match accion {
        "pausar" => pausar(est, id).map(|()| vec![]),
        "apagar" => apagar(est, id).map(|()| vec![]),
        "reanudar" => match lanzar_luego(est.clone(), id.to_string(), Opciones::default()).await {
            Ok(a) => Ok(a),
            Err(NoLanza::Error(e) | NoLanza::Confirmar { motivo: e, .. }) => Err(e),
        },
        _ => Ok(vec![]),
    };
    avisar_ui(est);
    hecho.map(|mut a| {
        a.extend(cambios);
        a
    })
}

fn respaldos_de_agentes(est: &Estado) -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(|| est.orq.join("memoria"), |l| PathBuf::from(l).join("Lince")).join("respaldos-agentes")
}

pub fn copia_de(est: &Estado, id: &str) -> Option<Sistema> {
    est.sistemas.uno(id).map(|v| l(&v.datos).clone())
}

fn ruta_lecciones(est: &Estado, id: &str) -> PathBuf {
    est.orq.join("memoria").join("sistemas").join(format!("{id}.lecciones.md"))
}

/// Una lección nueva del sistema, o la poda (`reemplaza`): van acotadas en sus tareas siguientes.
pub fn anotar_leccion(est: &Estado, id: &str, texto: &str, reemplaza: bool) -> Result<(), String> {
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    let ruta = ruta_lecciones(est, id);
    if reemplaza { crate::mejora::reemplazar_lecciones(&ruta, texto) } else { crate::mejora::agregar_leccion(&ruta, texto) }?;
    vivo.apuntar(if reemplaza { "lecciones podadas".into() } else { format!("lección: {}", crate::agente::recortar(&crate::secretos::redactar(texto), 160)) });
    avisar_ui(est);
    Ok(())
}

/// Anota cómo le fue a la versión vigente.
fn medir(s: &mut Sistema, aprobada: Option<bool>) {
    s.metricas.push(crate::mejora::Metrica { version: s.version, aprobada, rondas: s.turnos, tokens: s.tokens, ms: s.activo_ms });
    let sobran = s.metricas.len().saturating_sub(200);
    s.metricas.drain(..sobran);
}

/// Una versión nueva de las definiciones: qué cambió y por qué.
fn versionar(s: &mut Sistema, agente: &str, nota: &str, respaldo: &str) {
    s.version += 1;
    let nota = crate::secretos::redactar(nota.trim()).chars().take(200).collect();
    s.versiones.push(crate::mejora::Version { n: s.version, ts: crate::memoria::unix_secs(), agente: agente.into(), nota, respaldo: respaldo.into() });
}

/// Reescribe la definición real de un agente importado: copia antes, diff en el chat y «Deshacer».
pub fn editar_definicion(est: &Estado, id: &str, agente: &str, cuerpo: &str, nota: &str, quien: &str) -> Result<(), String> {
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    let s = l(&vivo.datos).clone();
    let imp = s.importado.as_ref().ok_or("solo se editan las definiciones de un sistema importado")?;
    let (respaldo, diff) = crate::editar_sistema::editar_definicion(imp, agente, cuerpo, &respaldos_de_agentes(est))?;
    {
        let mut d = l(&vivo.datos);
        versionar(&mut d, agente, nota, &respaldo);
        d.respaldos.push((respaldo, agente.to_string()));
    }
    vivo.guardar();
    vivo.apuntar(format!("cambio ({quien}): definición de «{agente}» reescrita"));
    if let Some(origen) = vivo.origen(est) {
        origen.bus.emitir(json!({"t": "chat", "de": "sistema", "texto": format!("Definición de «{agente}» (sistema «{}») reescrita; «Deshacer» en su ficha de Agentes.\n```diff\n{diff}\n```", s.nombre)}));
    }
    avisar_ui(est);
    Ok(())
}

/// Deja las definiciones como en la versión `n`: deshace, de la más nueva a la más vieja, los cambios posteriores.
/// shortcut: un cambio ya deshecho no se rehace; guardar cada versión entera si hace falta ir hacia adelante.
pub fn volver_version(est: &Estado, id: &str, n: u32) -> Result<(), String> {
    let s = copia_de(est, id).ok_or("sistema desconocido")?;
    let posteriores: Vec<&str> = s
        .versiones
        .iter()
        .rev()
        .filter(|v| v.n > n && s.respaldos.iter().any(|(r, _)| *r == v.respaldo))
        .map(|v| v.respaldo.as_str())
        .collect();
    if posteriores.is_empty() {
        return Err(format!("no hay cambios posteriores a la v{n} que deshacer"));
    }
    for r in posteriores {
        deshacer_definicion(est, id, r)?;
    }
    Ok(())
}

pub fn deshacer_definicion(est: &Estado, id: &str, respaldo: &str) -> Result<(), String> {
    let vivo = est.sistemas.uno(id).ok_or("sistema desconocido")?;
    if !l(&vivo.datos).respaldos.iter().any(|(r, _)| r == respaldo) {
        return Err("ese respaldo no es de este sistema".into());
    }
    let ruta = crate::editar_sistema::deshacer_definicion(&respaldos_de_agentes(est), respaldo)?;
    {
        let mut d = l(&vivo.datos);
        let de = d.versiones.iter().find(|v| v.respaldo == respaldo).map(|v| (v.agente.clone(), v.n));
        if let Some((agente, n)) = de {
            versionar(&mut d, &agente, &format!("se volvió a como estaba antes de la v{n}"), "");
        }
        d.respaldos.retain(|(r, _)| r != respaldo);
    }
    vivo.guardar();
    vivo.apuntar(format!("definición restaurada: {}", ruta.display()));
    avisar_ui(est);
    Ok(())
}

pub async fn importables(State(est): State<Compartido>) -> Json<Value> {
    let home = est.home.clone();
    let lista = tokio::task::spawn_blocking(move || crate::importar::detectar(&home)).await.unwrap_or_default();
    Json(json!({"agentes": lista}))
}

/// Un clic: el agente instalado queda como sistema propuesto, en su sitio de la escena.
pub async fn importar(State(est): State<Compartido>, Json(p): Json<crate::importados::Pedido>) -> Response {
    let Some(ses) = est.sesion(&p.sesion) else { return (StatusCode::NOT_FOUND, "sesión desconocida").into_response() };
    let home = est.home.clone();
    let lista = tokio::task::spawn_blocking(move || crate::importar::detectar(&home)).await.unwrap_or_default();
    respuesta((|| {
        let mut s = armar_importado(&est, &lista, &p, &ses.carpeta)?;
        s.id = sistemas::id_nuevo();
        s.origen = ses.id.clone();
        s.creado = crate::memoria::unix_secs();
        let ocupadas: Vec<[f64; 3]> = est.sistemas.todos().iter().filter_map(|v| l(&v.datos).pos).collect();
        s.pos = Some(sistemas::posicion(&s.id, &ocupadas));
        let vivo = nuevo_vivo(s.clone(), carpeta_estado(&est));
        vivo.guardar();
        l(&est.sistemas.vivos).insert(s.id.clone(), vivo);
        avisar_ui(&est);
        Ok(json!({"id": s.id}))
    })())
}

/// Edición desde la ficha.
pub async fn editar_http(State(est): State<Compartido>, Path(id): Path<String>, cuerpo: String) -> Response {
    respuesta(editar(&est, &id, &cuerpo, "tú").await.map(|a| json!({"avisos": a})))
}

// ---------- HTTP (solo desde el PC: `/api/sistemas/*` no está en `remoto::REMOTAS`; el teléfono usa `movil_sistemas`) ----------

fn respuesta(r: Result<Value, String>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e).into_response(),
    }
}

pub async fn listar(State(est): State<Compartido>) -> Json<Value> {
    let cfg = est.config_fresca();
    let lista: Vec<Value> = est
        .sistemas
        .todos()
        .iter()
        .map(|v| {
            let s = l(&v.datos).clone();
            let mut j = serde_json::to_value(&s).unwrap_or_default();
            j["escribe_ahora"] = json!(s.activo() && v.escribe.load(Ordering::Relaxed));
            j["en_cola"] = json!(v.esperando.load(Ordering::Relaxed));
            let numeros = crate::mejora::resumen(&s.metricas);
            j["empeora"] = json!(crate::mejora::empeora(&numeros));
            j["resumen"] = json!(numeros);
            j["actividad"] = json!(*l(&v.actividad));
            j["plan"] = json!(*l(&v.plan));
            j
        })
        .collect();
    let modelos: Vec<Value> = cfg.modelos.iter().map(|m| json!({"id": m.id, "nombre": m.nombre, "puede_dirigir": m.puede_dirigir, "costo": m.costo})).collect();
    Json(json!({"sistemas": lista, "modelos": modelos, "mcp": mcp_definidos(&est), "max_activos": MAX_ACTIVOS, "max_ordenes": sistemas::MAX_ORDENES_SUB, "max_ordenes_medios": sistemas::MAX_ORDENES_MEDIOS}))
}

#[derive(Deserialize)]
pub struct Nuevo {
    sesion: String,
    propuesta: Value,
}

pub async fn crear(State(est): State<Compartido>, Json(n): Json<Nuevo>) -> Response {
    let Some(ses) = est.sesion(&n.sesion) else { return (StatusCode::NOT_FOUND, "sesión desconocida").into_response() };
    respuesta(proponer(&est, &ses, &n.propuesta.to_string()).map(|(s, avisos)| json!({"id": s.id, "avisos": avisos})))
}

pub async fn accion(State(est): State<Compartido>, Path((id, accion)): Path<(String, String)>, cuerpo: axum::body::Bytes) -> Response {
    // Casi todas las acciones van sin cuerpo.
    let o: Opciones = serde_json::from_slice(&cuerpo).unwrap_or_default();
    let vacio = |()| json!({});
    let avisos = |a: Vec<String>| json!({"avisos": a});
    respuesta(match accion.as_str() {
        "lanzar" | "reanudar" => match lanzar(&est, &id, &o).await {
            Ok(a) => Ok(avisos(a)),
            Err(NoLanza::Error(e)) => Err(e),
            Err(NoLanza::Confirmar { motivo, puede_esperar }) => {
                return (StatusCode::CONFLICT, Json(json!({"confirmar": motivo, "puede_esperar": puede_esperar}))).into_response();
            }
        },
        "ampliar" => ampliar(&est, &id).map(vacio),
        "tarea" => match encargar(&est, &id, &o.tarea, &o).await {
            Ok(a) => Ok(avisos(a)),
            Err(NoLanza::Error(e)) => Err(e),
            Err(NoLanza::Confirmar { motivo, puede_esperar }) => {
                return (StatusCode::CONFLICT, Json(json!({"confirmar": motivo, "puede_esperar": puede_esperar}))).into_response();
            }
        },
        "deshacer-definicion" => deshacer_definicion(&est, &id, &o.respaldo).map(vacio),
        "volver-version" => volver_version(&est, &id, o.version).map(vacio),
        "pausar" => pausar(&est, &id).map(vacio),
        "apagar" => apagar(&est, &id).map(vacio),
        "aprobar" => decidir(&est, &id, true, false).await.map(avisos),
        "rechazar" => decidir(&est, &id, false, o.revertir).await.map(avisos),
        // Rechazar y que vuelva a intentarlo: otra ronda del mismo sistema, con tu nota si la dejaste.
        "otra-ronda" => match decidir(&est, &id, false, o.revertir).await {
            Ok(mut a) => match lanzar(&est, &id, &o).await {
                Ok(b) => {
                    a.extend(b);
                    Ok(avisos(a))
                }
                Err(NoLanza::Error(e) | NoLanza::Confirmar { motivo: e, .. }) => {
                    a.push(format!("Rechazada, pero la nueva ronda no arrancó: {e}"));
                    Ok(avisos(a))
                }
            },
            Err(e) => Err(e),
        },
        "archivar-entrega" => archivar_entrega(&est, &id, &o.carpeta).await.map(avisos),
        "revertir" => revertir(&est, &id).await.map(avisos),
        "archivar" => archivar(&est, &id).map(vacio),
        _ => Err("acción desconocida".into()),
    })
}

pub async fn borrar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    respuesta(eliminar(&est, &id).map(|()| json!({})))
}

/// Para el diálogo de «Revertir».
pub async fn plan_revertir(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Some(vivo) = est.sistemas.uno(&id) else { return StatusCode::NOT_FOUND.into_response() };
    let s = l(&vivo.datos).clone();
    let (archivos, posteriores) = por_revertir(&est, &s).await;
    Json(json!({"archivos": archivos, "posteriores": posteriores, "copia": format!("refs/lince/revertido/s{}/", s.id)})).into_response()
}

/// El diff NETO por archivo: de la foto del lanzamiento a la del último checkpoint, solo de lo que tocaron sus órdenes.
pub async fn diff(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Some(vivo) = est.sistemas.uno(&id) else { return StatusCode::NOT_FOUND.into_response() };
    let s = l(&vivo.datos).clone();
    let carpeta = &s.contrato.carpeta;
    let (mut archivos, mut total) = (vec![], 0);
    let suyos: BTreeSet<&str> = s.archivos.iter().filter_map(|a| a.split_once(' ').map(|x| x.1)).collect();
    if let Some(ultimo) = s.checkpoints.last().filter(|_| !s.base.is_empty()) {
        let fin = checkpoint::refs_de(&format!("s{}", s.id), *ultimo).1;
        for a in checkpoint::cambios(carpeta, &s.base, &fin).await.unwrap_or_default() {
            if !suyos.contains(a.ruta.as_str()) {
                continue;
            }
            let d = checkpoint::diff_texto(carpeta, &s.base, &fin, false, Some(&a.ruta)).await.unwrap_or_default();
            let d: String = crate::secretos::redactar(&d.chars().take(40_000.min(200_000_usize.saturating_sub(total))).collect::<String>()).into_owned();
            total += d.len();
            archivos.push(json!({"ruta": a.ruta, "estado": a.estado, "mas": a.mas, "menos": a.menos, "diff": d}));
        }
    }
    Json(json!({"archivos": archivos})).into_response()
}

pub async fn parar_todos(State(est): State<Compartido>) -> Json<Value> {
    Json(json!({"apagados": apagar_todos(&est)}))
}

#[cfg(test)]
mod tests_busqueda {
    #[test]
    fn busca_en_todos_los_informes_con_todas_las_palabras() {
        let raiz = std::env::temp_dir().join(format!("lince-busca-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(raiz.join("carrera")).unwrap();
        std::fs::create_dir_all(raiz.join("anti")).unwrap();
        std::fs::write(raiz.join("carrera").join("2026-12-01-1.md"), "Oferta SCADA en Santiago, sueldo 2.000 USD. Postular aquí.").unwrap();
        std::fs::write(raiz.join("carrera").join("2026-12-08-2.md"), "Ingeniería de automatización: scada y PLC.").unwrap();
        std::fs::write(raiz.join("anti").join("2026-12-05-3.md"), "Nada que ver.").unwrap();
        let r = super::buscar_entregas(&raiz, "scada");
        assert_eq!(r.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(), ["2026-12-08-2.md", "2026-12-01-1.md"], "más nuevo primero");
        assert_eq!(super::buscar_entregas(&raiz, "SCADA sueldo").len(), 1, "todas las palabras");
        assert!(super::buscar_entregas(&raiz, "   ").is_empty());
        assert!(super::buscar_entregas(&raiz, "automatización")[0].2.contains("automatización"), "extracto con acentos");
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
