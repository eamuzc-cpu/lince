//! Handlers HTTP. Todo lo de una sesión cuelga de `/api/sesiones/{id}/…`.
use crate::{
    Compartido, apicfg, config, dev, director,
    eventos::{Cursor, escribir_cursor, leer_cursor},
    fs, git, mcp, memclaude, memoria, permisos,
    remoto::ClienteRemoto,
    seleccion,
    sesiones::{self, Sesion},
    vista,
};
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{
        Html, IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{convert::Infallible, path::PathBuf, process::Stdio, sync::Arc, sync::PoisonError, sync::atomic::Ordering};
use tokio_stream::{StreamExt, wrappers::BroadcastStream};

const INDEX: &str = include_str!("../ui/index.html");
const CSS: &str = include_str!("../ui/lince.css");
const JS: &str = include_str!("../ui/lince.js");

pub async fn indice() -> Html<&'static str> {
    Html(INDEX)
}

fn estatico(tipo: &'static str, cuerpo: &'static str) -> Response {
    ([(header::CONTENT_TYPE, HeaderValue::from_static(tipo))], cuerpo).into_response()
}
pub async fn css() -> Response {
    estatico("text/css; charset=utf-8", CSS)
}
pub async fn js() -> Response {
    estatico("text/javascript; charset=utf-8", JS)
}
const TIPO_JS: &str = "text/javascript; charset=utf-8";
pub async fn constelacion_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/constelacion3d.js"))
}
pub async fn historial3d_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/historial3d.js"))
}
pub async fn impulsos_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/impulsos3d.js"))
}
pub async fn asistente_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/asistente.js"))
}
pub async fn mcp3d_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/mcp3d.js"))
}
pub async fn lista3d_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/lista3d.js"))
}
pub async fn lanzamiento_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/lanzamiento.js"))
}

pub async fn duelo_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/duelo.js"))
}

pub async fn notas_chat_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/notas-chat.js"))
}

pub async fn sistema_solar_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/sistema-solar.js"))
}

pub async fn sonda_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/sonda.js"))
}

pub async fn motas3d_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/motas3d.js"))
}

pub async fn asteroides_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/asteroides.js"))
}


pub async fn visuales_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/visuales.js"))
}

pub async fn hijos_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/hijos.js"))
}

pub async fn sesiones3d_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/sesiones3d.js"))
}

pub async fn hub_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/hub.js"))
}

pub async fn monitor_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/monitor.js"))
}

pub async fn cuotas_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/cuotas.js"))
}

/// «Borrador gratis, revisión pro» de una pestaña: si está encendido, con qué modelo y cuánto lleva ahorrado.
pub async fn borrador_estado(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    let cfg = est.config_fresca();
    let modelo = crate::borrador::candidatos(&cfg, "").first().map(|m| if m.etiqueta.is_empty() { m.nombre.clone() } else { m.etiqueta.clone() });
    let g = s.gasto.lock().unwrap_or_else(PoisonError::into_inner).clone();
    Json(json!({"activo": s.borrador.load(std::sync::atomic::Ordering::Relaxed), "modelo": modelo, "ordenes": g.borradores,
        "gratis_tokens": g.gratis_tokens, "ahorro_usd": g.ahorro_usd}))
    .into_response()
}

#[derive(Deserialize)]
pub struct Encendido {
    activo: bool,
}

pub async fn borrador_fijar(State(est): State<Compartido>, Path(id): Path<String>, Json(q): Json<Encendido>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    s.borrador.store(q.activo, std::sync::atomic::Ordering::Relaxed);
    est.persistir_sesiones().await;
    StatusCode::NO_CONTENT.into_response()
}

pub async fn agentes_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/agentes.js"))
}

pub async fn editor_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/editor.js"))
}

pub async fn ide_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/ide.js"))
}

pub async fn md_js() -> Response {
    estatico(TIPO_JS, include_str!("../ui/md.js"))
}
// Copias locales (sin CDN) con su licencia al lado, en ui/vendor/.
macro_rules! vendor {
    ($($ruta:literal => $tipo:expr),+ $(,)?) => {
        fn archivo_vendor(ruta: &str) -> Option<(&'static str, &'static [u8])> {
            match ruta {
                $($ruta => Some(($tipo, include_bytes!(concat!("../ui/vendor/", $ruta)))),)+
                _ => None,
            }
        }
    };
}
const WOFF2: &str = "font/woff2";
vendor! {
    "marked.js" => TIPO_JS,
    "purify.js" => TIPO_JS,
    "three.module.js" => TIPO_JS,
    "addons/controls/OrbitControls.js" => TIPO_JS,
    "addons/renderers/CSS2DRenderer.js" => TIPO_JS,
    "fonts/ibm-plex-sans-latin-400-normal.woff2" => WOFF2,
    "fonts/ibm-plex-sans-latin-500-normal.woff2" => WOFF2,
    "fonts/jetbrains-mono-latin-400-normal.woff2" => WOFF2,
    "fonts/jetbrains-mono-latin-500-normal.woff2" => WOFF2,
    "fonts/space-grotesk-latin-500-normal.woff2" => WOFF2,
    "fonts/space-grotesk-latin-600-normal.woff2" => WOFF2,
    // v35: formato, abreviaturas, revisión de Python y terminal del editor.
    "prettier/standalone.mjs" => TIPO_JS,
    "prettier/babel.mjs" => TIPO_JS,
    "prettier/estree.mjs" => TIPO_JS,
    "prettier/typescript.mjs" => TIPO_JS,
    "prettier/postcss.mjs" => TIPO_JS,
    "prettier/html.mjs" => TIPO_JS,
    "prettier/markdown.mjs" => TIPO_JS,
    "prettier/yaml.mjs" => TIPO_JS,
    "emmet/emmet-monaco.esm.min.js" => TIPO_JS,
    "ruff/ruff_wasm.js" => TIPO_JS,
    "xterm/xterm.mjs" => TIPO_JS,
    "xterm/addon-fit.mjs" => TIPO_JS,
    "ruff/ruff_wasm_bg.wasm" => "application/wasm",
    "xterm/xterm.css" => TIPO_CSS,
    "codemirror/codemirror.mjs" => TIPO_JS, // el editor del teléfono
}

const TIPO_CSS: &str = "text/css; charset=utf-8";
// Editor de código (Monaco, el de VS Code): ~115 archivos, la lista va aparte.
include!("vendor_monaco.rs");

pub async fn vendor_archivo(Path(ruta): Path<String>) -> Response {
    match ruta.strip_prefix("monaco/vs/").map_or_else(|| archivo_vendor(&ruta), archivo_monaco) {
        Some((tipo, cuerpo)) => ([(header::CONTENT_TYPE, HeaderValue::from_static(tipo))], cuerpo).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn buscar(est: &Compartido, id: &str) -> Result<Arc<Sesion>, (StatusCode, &'static str)> {
    est.sesion(id).ok_or((StatusCode::NOT_FOUND, "sesión desconocida"))
}

fn texto(codigo: StatusCode, t: impl Into<String>) -> Response {
    (codigo, t.into()).into_response()
}

// ---------- agentes ----------

pub async fn agentes(State(est): State<Compartido>) -> Json<Value> {
    let cfg = est.config_fresca();
    let todos: Vec<_> = std::iter::once(&cfg.director).chain(&cfg.agentes).map(|a| a.vista()).collect();
    // Por qué un modelo no se puede usar ahora (sin cuota o sin llave), con el mismo cálculo que usa el Director.
    let como_puesto: Vec<_> = cfg.modelos.iter().map(|m| {
        let mut a = config::AgenteCfg { id: m.id.clone(), nombre: m.nombre.clone(), ..Default::default() };
        a.aplicar_modelo(m, false);
        a
    }).collect();
    let sin_cuota = crate::saldos::agentes_sin_cuota(&est, &como_puesto);
    let modelos: Vec<_> = cfg.modelos.iter().map(|m| {
        let mut v = json!(m.vista());
        v["sin_cuota"] = json!(sin_cuota.get(&m.id));
        v
    }).collect();
    Json(json!({
        "director": cfg.director.id,
        "director_modelo": cfg.director.modelo_id,
        "orquestador": est.orq.to_string_lossy(),
        "director_respaldo": cfg.respaldo_del_director(&cfg.director).map(|r| json!({"modelo_id": r.modelo_id, "modelo": r.modelo})),
        "agentes": todos,
        "modelos": modelos,
        "carpeta_defecto": est.carpeta_defecto.to_string_lossy(),
        "estudio": lanzador_estudio(&est).is_file()
    }))
}

/// Puerto fijo del Estudio (`PUERTO` en estudio-video/servidor.py).
const ESTUDIO: &str = "127.0.0.1:48780";

/// El acceso directo y no Estudio.pyw: hay equipos sin programa asociado a .pyw, y Windows preguntaría con qué abrirlo.
/// Este arranca solo el servidor, sin ventana: Lince lo muestra en una pestaña.
fn lanzador_estudio(est: &crate::Estado) -> PathBuf {
    est.carpeta_defecto.join("estudio-video").join("Estudio en Lince.lnk")
}

/// Arranca el Estudio de video si hace falta y devuelve su dirección. Por el Explorador de Windows, así sigue vivo al cerrar Lince.
/// Solo desde el PC: no está en `remoto::REMOTAS`.
pub async fn estudio_abrir(State(est): State<Compartido>) -> Response {
    let responde = || async { tokio::net::TcpStream::connect(ESTUDIO).await.is_ok() };
    if !responde().await {
        let ruta = lanzador_estudio(&est);
        if !ruta.is_file() {
            return (StatusCode::NOT_FOUND, "no encuentro el Estudio de video").into_response();
        }
        if let Err(e) = crate::obsidian::abrir(&format!("\"{}\"", ruta.display())) {
            return (StatusCode::INTERNAL_SERVER_ERROR, format!("no se pudo abrir el Estudio: {e}")).into_response();
        }
        let limite = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while !responde().await {
            if std::time::Instant::now() > limite {
                return (StatusCode::GATEWAY_TIMEOUT, "el Estudio no respondió en 15 segundos").into_response();
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    }
    Json(json!({"url": format!("http://{ESTUDIO}/")})).into_response()
}

// ---------- sesiones ----------

pub async fn sesiones_lista(State(est): State<Compartido>) -> Json<Value> {
    Json(json!(est.lista().iter().map(|s| s.vista()).collect::<Vec<_>>()))
}

#[derive(Deserialize)]
pub struct NuevaSesion {
    carpeta: String,
    nombre: Option<String>,
}

pub async fn sesion_crear(State(est): State<Compartido>, Json(n): Json<NuevaSesion>) -> Response {
    let Some(carpeta) = fs::normalizar(std::path::Path::new(&n.carpeta)).filter(|c| c.is_dir()) else {
        return texto(StatusCode::BAD_REQUEST, "esa carpeta no existe");
    };
    // Una carpeta ya abierta no se duplica: se devuelve su sesión para que la UI cambie a esa pestaña.
    if let Some(s) = est.lista().into_iter().find(|s| s.carpeta == carpeta) {
        return Json(s.vista()).into_response();
    }
    let nombre = n.nombre.map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).unwrap_or_else(|| sesiones::nombre_de(&carpeta));
    let s = Sesion::nueva(&est.orq, sesiones::id_nuevo(), nombre, carpeta, Default::default());
    if let Err(e) = s.memoria.iniciar().await {
        return texto(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }
    s.conectar(&est.db);
    s.reposo(&est.config_fresca());
    est.sesiones.lock().unwrap_or_else(PoisonError::into_inner).push(s.clone());
    est.persistir_sesiones().await;
    Json(s.vista()).into_response()
}

pub async fn sesion_borrar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    director::cancelar(&est, &s);
    crate::sistemas_run::pestana_cerrada(&est, &s.id);
    dev::detener(&s).await;
    vista::cerrar(&s).await;
    est.sesiones.lock().unwrap_or_else(PoisonError::into_inner).retain(|x| x.id != id);
    est.persistir_sesiones().await;
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
pub struct Renombrar {
    nombre: String,
}

pub async fn sesion_renombrar(State(est): State<Compartido>, Path(id): Path<String>, Json(r): Json<Renombrar>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    let nombre = r.nombre.trim();
    if nombre.is_empty() || nombre.chars().count() > 60 {
        return texto(StatusCode::BAD_REQUEST, "nombre vacío o de más de 60 caracteres");
    }
    *s.nombre.lock().unwrap_or_else(PoisonError::into_inner) = nombre.to_string();
    est.persistir_sesiones().await;
    Json(s.vista()).into_response()
}

#[derive(Deserialize)]
pub struct Mensaje {
    texto: String,
    /// Rutas que el usuario arrastró al chat y siguen en el texto.
    #[serde(default)]
    rutas: Vec<String>,
    /// Con un turno en curso: "encolar" (por defecto) o "guiar".
    #[serde(default)]
    modo: String,
}

pub async fn mensaje(State(est): State<Compartido>, Path(id): Path<String>, remoto: Option<Extension<ClienteRemoto>>, Json(mut m): Json<Mensaje>) -> StatusCode {
    if remoto.is_some() {
        m.rutas.clear(); // desde el móvil no se comparten carpetas del PC con `--add-dir`
    }
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND };
    let t = m.texto.trim().to_string();
    if t.is_empty() {
        StatusCode::BAD_REQUEST
    } else {
        let pedido = director::Pedido { texto: t.clone(), chat: t, rutas: m.rutas, ..Default::default() };
        director::recibir(&est, &s, pedido, m.modo == "guiar");
        StatusCode::ACCEPTED
    }
}

pub async fn cancelar(State(est): State<Compartido>, Path(id): Path<String>) -> StatusCode {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND };
    if director::cancelar(&est, &s) { StatusCode::OK } else { StatusCode::CONFLICT }
}

// ---------- cola ----------

#[derive(Deserialize)]
pub struct TextoCola {
    texto: String,
}

/// Edita (`Some`) o quita (`None`) un mensaje encolado. `NOT_FOUND`: ya salió.
fn cambiar_cola(est: &Compartido, id: &str, n: u64, texto: Option<String>) -> StatusCode {
    let Some(s) = est.sesion(id) else { return StatusCode::NOT_FOUND };
    {
        let mut cola = s.cola.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(i) = cola.iter().position(|e| e.id == n) else { return StatusCode::NOT_FOUND };
        match texto {
            Some(t) => (cola[i].pedido.texto, cola[i].pedido.chat) = (t.clone(), t),
            None => {
                cola.remove(i);
            }
        }
    }
    director::publicar_cola(&s);
    StatusCode::NO_CONTENT
}

pub async fn cola_editar(State(est): State<Compartido>, Path((id, n)): Path<(String, u64)>, Json(t): Json<TextoCola>) -> StatusCode {
    let texto = t.texto.trim().to_string();
    if texto.is_empty() {
        return StatusCode::BAD_REQUEST;
    }
    cambiar_cola(&est, &id, n, Some(texto))
}

pub async fn cola_quitar(State(est): State<Compartido>, Path((id, n)): Path<(String, u64)>) -> StatusCode {
    cambiar_cola(&est, &id, n, None)
}

pub async fn cola_enviar(State(est): State<Compartido>, Path(id): Path<String>) -> StatusCode {
    let Some(s) = est.sesion(&id) else { return StatusCode::NOT_FOUND };
    if director::enviar_cola(&est, &s) { StatusCode::ACCEPTED } else { StatusCode::CONFLICT }
}

// ---------- SSE ----------

/// Cuenta conexiones SSE abiertas; se resta al soltarse el flujo.
struct Cliente(Compartido);
impl Cliente {
    fn nuevo(est: &Compartido) -> Self {
        est.clientes.fetch_add(1, Ordering::Relaxed);
        Self(est.clone())
    }
}
impl Drop for Cliente {
    fn drop(&mut self) {
        self.0.clientes.fetch_sub(1, Ordering::Relaxed);
    }
}

#[derive(Deserialize, Default)]
pub struct EventosQ {
    /// Ids separados por comas; sin el parámetro, todas las sesiones abiertas.
    sesiones: Option<String>,
    /// Cursor de la conexión anterior cuando es el cliente quien reabre (el navegador usa `Last-Event-ID`).
    desde: Option<String>,
    /// `vuelta:aid` del último `aviso_movil` que el teléfono recibió: se le reenvía lo que se perdió desconectado.
    aviso_desde: Option<String>,
}

/// De una sesión: (sesión, vuelta, evento); None = se atrasó.
type FlujoSesion = std::pin::Pin<Box<dyn tokio_stream::Stream<Item = Option<(String, u64, Value)>> + Send>>;

/// Un solo SSE para todas las pestañas (el navegador solo da 6 conexiones HTTP/1.1 por origen).
pub async fn eventos(State(est): State<Compartido>, Query(q): Query<EventosQ>, remoto: Option<Extension<ClienteRemoto>>, cabeceras: HeaderMap) -> Response {
    let pedidas: Option<Vec<&str>> = q.sesiones.as_deref().map(|s| s.split(',').collect());
    // Al reconectar solo, el navegador repite la URL original: su `Last-Event-ID` es más nuevo que `desde`.
    let desde = cabeceras.get("last-event-id").and_then(|h| h.to_str().ok()).or(q.desde.as_deref()).map(leer_cursor).unwrap_or_default();
    let mut cursor = Cursor::new();
    let mut flujos = vec![];
    for s in est.lista().into_iter().filter(|s| pedidas.as_ref().is_none_or(|p| p.contains(&s.id.as_str()))) {
        let sub = s.bus.suscribir_desde(desde.get(&s.id).copied());
        let mut inicio = vec![];
        if sub.completo {
            // Lo primero que sabe la UI: que parta de cero y si quedan mensajes anteriores en la base.
            let mas = s.bus.primero().is_some_and(|n| est.db.hay_antes(&s.conversacion(), n));
            inicio.push(json!({"t":"historial","sesion":s.id,"completo":true,"mas":mas,"conversacion":s.conversacion(),"ts":0}));
        } else if let Some(c) = desde.get(&s.id) {
            cursor.insert(s.id.clone(), *c);
        }
        inicio.extend(sub.foto);
        let (id, vuelta) = (s.id.clone(), sub.vuelta);
        // Un receptor atrasado (`Err`) corta el flujo: al reconectar con el cursor recupera lo perdido.
        let vivo = BroadcastStream::new(sub.rx).map(Result::ok);
        flujos.push(Box::pin(tokio_stream::iter(inicio).map(Some).chain(vivo).map(move |ev| ev.map(|ev| (id.clone(), vuelta, ev)))) as FlujoSesion);
    }
    // Después de suscribirse a las sesiones: un aviso que cae justo ahora llega dos veces, y la app descarta el repetido por `aid`.
    let perdidos = crate::eventos::avisos_desde(q.aviso_desde.as_deref().and_then(crate::eventos::leer_cursor_avisos));
    if !perdidos.is_empty() {
        flujos.push(Box::pin(tokio_stream::iter(perdidos).map(|ev| Some((String::new(), 0_u64, ev)))) as FlujoSesion);
    }
    flujos.push(Box::pin(tokio_stream::pending())); // sin sesiones no se cierra (el navegador reintentaría en bucle)
    // Un teléfono conectado no cuenta como «la ventana sigue abierta».
    let cliente = remoto.is_none().then(|| Cliente::nuevo(&est));
    let flujo = futures_util::stream::select_all(flujos).map_while(move |item| {
        let _vivo = &cliente; // el guardia vive tanto como el flujo
        if remoto.as_ref().is_some_and(|r| !est.remoto.vigente(&r.0.0)) {
            return None; // revocado o acceso apagado: no sale ni un evento más
        }
        let (sesion, vuelta, ev) = item?;
        let mut e = Event::default().data(ev.to_string());
        if let Some(n) = ev["n"].as_u64() {
            cursor.insert(sesion, (vuelta, n));
            e = e.id(escribir_cursor(&cursor));
        }
        Some(Ok::<_, Infallible>(e))
    });
    Sse::new(flujo).keep_alive(KeepAlive::default()).into_response()
}
// ---------- memoria de la sesión ----------

pub async fn memoria(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    let (home, carpeta) = (est.home.clone(), s.carpeta.clone());
    let claude = tokio::task::spawn_blocking(move || memclaude::listar(&home, &carpeta)).await.unwrap_or_default();
    let limite = est.prefs().memoria.limite_proyecto;
    let (propios, globales) = s.memoria.hechos().await;
    let marcar = |v: Vec<memoria::Hecho>, global: bool| v.into_iter().map(move |h| { let mut j = json!(h); j["global"] = json!(global); j });
    let hechos: Vec<Value> = marcar(globales, true).chain(marcar(propios, false)).collect();
    // Lo que cuesta la memoria cada vez que el director la recibe: 4 caracteres ≈ 1 token.
    let inyectado = s.memoria.proyecto_max(limite).await.chars().count();
    let entero = s.memoria.proyecto_max(usize::MAX).await.chars().count();
    Json(json!({
        "hechos": hechos,
        "costo": {"caracteres": inyectado, "tokens": inyectado.div_ceil(4), "limite": limite, "recortada": entero > limite},
        "tareas": s.memoria.listar_tareas().await,
        "claude": claude,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct RutaQ {
    ruta: Option<String>,
}

pub async fn memoria_archivo(State(est): State<Compartido>, Path(id): Path<String>, Query(q): Query<RutaQ>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    let (home, carpeta, orq) = (est.home.clone(), s.carpeta.clone(), est.orq.clone());
    let ruta = PathBuf::from(q.ruta.unwrap_or_default());
    match tokio::task::spawn_blocking(move || memclaude::leer(&ruta, &home, &carpeta, &orq)).await.ok().flatten() {
        Some(t) => ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], t).into_response(),
        None => texto(StatusCode::FORBIDDEN, "archivo no permitido o inexistente"),
    }
}

// ---------- explorador de archivos y cambios ----------

pub async fn archivos(State(est): State<Compartido>, Path(id): Path<String>, Query(q): Query<RutaQ>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    let ruta = q.ruta.filter(|r| !r.is_empty()).map(PathBuf::from).unwrap_or_else(|| s.carpeta.clone());
    let base = s.carpeta.clone();
    match tokio::task::spawn_blocking(move || fs::listar_archivos(&base, &ruta)).await.ok().flatten() {
        Some(v) => Json(json!({"entradas": v})).into_response(),
        None => texto(StatusCode::FORBIDDEN, "carpeta fuera de la sesión o inexistente"),
    }
}

pub async fn archivo(State(est): State<Compartido>, Path(id): Path<String>, Query(q): Query<RutaQ>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    let ruta = PathBuf::from(q.ruta.unwrap_or_default());
    let base = s.carpeta.clone();
    match tokio::task::spawn_blocking(move || fs::leer_texto(&base, &ruta, 500_000)).await {
        Ok(Ok(t)) => ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], t).into_response(),
        Ok(Err(fs::ErrLectura::Binario)) => texto(StatusCode::UNSUPPORTED_MEDIA_TYPE, "archivo binario"),
        Ok(Err(fs::ErrLectura::Grande)) => texto(StatusCode::PAYLOAD_TOO_LARGE, "archivo de más de 500 KB"),
        _ => texto(StatusCode::FORBIDDEN, "archivo fuera de la sesión o inexistente"),
    }
}

/// Explorador: crear, mover/renombrar o mandar a la papelera. `fs` valida que todo quede dentro de la carpeta de la sesión.
#[derive(Deserialize)]
pub struct OpArchivo {
    accion: String,
    #[serde(default)]
    ruta: String,
    #[serde(default)]
    destino: String,
    #[serde(default)]
    nombre: Option<String>,
    #[serde(default)]
    contenido: Option<String>,
}

pub async fn archivos_op(State(est): State<Compartido>, Path(id): Path<String>, Json(o): Json<OpArchivo>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    let base = s.carpeta.clone();
    let r = tokio::task::spawn_blocking(move || {
        let (ruta, destino, nombre) = (PathBuf::from(&o.ruta), PathBuf::from(&o.destino), o.nombre.as_deref().map(str::trim));
        // Lo que haces tú no lo revierte la vigilancia de órdenes (origen ya validado o no, marcarlo no da permisos).
        if let Some(r) = fs::ruta_dentro(&base, &ruta) {
            crate::vigilancia::marcar_del_usuario(&r);
        }
        let marcar = |p: &PathBuf| crate::vigilancia::marcar_del_usuario(p);
        match o.accion.as_str() {
            "crear-archivo" | "crear-carpeta" => fs::crear_en(&base, &destino, nombre.unwrap_or_default(), o.accion == "crear-carpeta").inspect(marcar).map(|p| p.to_string_lossy().into_owned()),
            "mover" => fs::mover(&base, &ruta, &destino, nombre).inspect(marcar).map(|p| p.to_string_lossy().into_owned()),
            "renombrar" => {
                let padre = fs::ruta_dentro(&base, &ruta).and_then(|p| p.parent().map(std::path::Path::to_path_buf)).unwrap_or_default();
                fs::mover(&base, &ruta, &padre, nombre).inspect(marcar).map(|p| p.to_string_lossy().into_owned())
            }
            "papelera" => fs::a_papelera(&base, &ruta).map(|()| String::new()),
            "guardar" => fs::guardar(&base, &ruta, o.contenido.as_deref().unwrap_or_default()).map(|p| p.to_string_lossy().into_owned()),
            // `ruta` es lo soltado desde Windows (fuera de la sesión por definición); el destino sí debe estar dentro.
            "copiar" => fs::copiar_dentro(&base, &ruta, &destino).inspect(marcar).map(|p| p.to_string_lossy().into_owned()),
            _ => Err("acción desconocida".into()),
        }
    })
    .await;
    match r {
        Ok(Ok(ruta)) => Json(json!({"ruta": ruta})).into_response(),
        Ok(Err(e)) => texto(StatusCode::BAD_REQUEST, e),
        Err(_) => texto(StatusCode::INTERNAL_SERVER_ERROR, "falló la operación"),
    }
}

pub async fn cambios(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    match git::cambios(&s.carpeta).await {
        Some(c) => Json(json!({"repo": true, "cambios": c})).into_response(),
        None => Json(json!({"repo": false, "cambios": []})).into_response(),
    }
}

pub async fn diff(State(est): State<Compartido>, Path(id): Path<String>, Query(q): Query<RutaQ>, remoto: Option<Extension<ClienteRemoto>>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    if remoto.is_some() && !vista::filtro(&s.carpeta, &est.orq)(q.ruta.as_deref().unwrap_or_default()) {
        return texto(StatusCode::FORBIDDEN, "ese archivo no se abre desde el teléfono");
    }
    match git::diff(&s.carpeta, &q.ruta.unwrap_or_default()).await {
        Ok(d) => ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], d).into_response(),
        Err(e) => texto(StatusCode::BAD_REQUEST, e),
    }
}

// ---------- navegador de carpetas y proyectos nuevos ----------

pub async fn fs_listar(State(est): State<Compartido>, Query(q): Query<RutaQ>) -> Response {
    let ruta = q.ruta.unwrap_or_default();
    if ruta.trim().is_empty() {
        let mut atajos: Vec<Value> = vec![];
        let mut poner = |n: &str, p: PathBuf| {
            if p.is_dir() {
                atajos.push(json!({"nombre": n, "ruta": fs::limpiar(&p).to_string_lossy()}));
            }
        };
        poner("Escritorio", est.home.join("Desktop"));
        poner(&crate::sesiones::nombre_de(&est.carpeta_defecto), est.carpeta_defecto.clone());
        poner("Documentos", est.home.join("Documents"));
        let recientes: Vec<Value> = est.lista().iter().map(|s| json!({"nombre": s.nombre(), "ruta": s.carpeta.to_string_lossy()})).collect();
        let unidades: Vec<Value> = fs::unidades().iter().map(|u| json!({"nombre": u.to_string_lossy(), "ruta": u.to_string_lossy(), "dir": true})).collect();
        return Json(json!({"ruta": "", "padre": null, "carpetas": unidades, "atajos": atajos, "recientes": recientes})).into_response();
    }
    let Some(dir) = fs::normalizar(std::path::Path::new(&ruta)).filter(|p| p.is_dir()) else {
        return texto(StatusCode::BAD_REQUEST, "esa carpeta no existe");
    };
    let padre = match dir.parent() {
        Some(p) => json!(p.to_string_lossy()),
        None => json!(""), // la raíz de una unidad vuelve a la lista de unidades
    };
    let d2 = dir.clone();
    match tokio::task::spawn_blocking(move || fs::subcarpetas(&d2)).await {
        Ok(Ok(v)) => Json(json!({"ruta": dir.to_string_lossy(), "padre": padre, "carpetas": v})).into_response(),
        _ => texto(StatusCode::FORBIDDEN, "no se pudo leer esa carpeta"),
    }
}

#[derive(Deserialize)]
pub struct NuevoProyecto {
    nombre: String,
    padre: String,
    #[serde(default)]
    git: bool,
}

pub async fn fs_crear(State(_est): State<Compartido>, Json(n): Json<NuevoProyecto>) -> Response {
    let nombre = n.nombre.trim().to_string();
    let padre = PathBuf::from(&n.padre);
    let creada = match tokio::task::spawn_blocking(move || fs::crear_proyecto(&padre, &nombre, true)).await {
        Ok(Ok(c)) => c,
        Ok(Err(e)) => return texto(StatusCode::BAD_REQUEST, e),
        Err(e) => return texto(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let mut aviso = Value::Null;
    if n.git {
        let mut cmd = tokio::process::Command::new("git");
        cmd.arg("init").current_dir(&creada).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        match cmd.output().await {
            Ok(o) if o.status.success() => {}
            Ok(o) => aviso = json!(format!("git init falló: {}", String::from_utf8_lossy(&o.stderr).trim())),
            Err(e) => aviso = json!(format!("no se pudo ejecutar git: {e}")),
        }
    }
    Json(json!({"carpeta": creada.to_string_lossy(), "aviso": aviso})).into_response()
}

// ---------- MCP ----------

pub fn refrescar_mcp(est: &Compartido) {
    {
        let mut m = est.mcp.lock().unwrap_or_else(PoisonError::into_inner);
        if m.cargando {
            return;
        }
        m.cargando = true;
    }
    let est = est.clone();
    tokio::spawn(async move {
        let cwd = est.carpeta_defecto.clone();
        let r = mcp::listar_claude(&cwd).await;
        let mut m = est.mcp.lock().unwrap_or_else(PoisonError::into_inner);
        match r {
            Ok(l) => (m.lista, m.error) = (l, None),
            Err(e) => m.error = Some(format!("{e:#}")),
        }
        (m.cargando, m.ts) = (false, memoria::unix_secs());
    });
}

pub async fn mcp_api(State(est): State<Compartido>) -> Json<Value> {
    let cfg = est.config_fresca();
    let defs = mcp::definiciones_usuario(&est.home, &est.carpeta_defecto);
    let (mut lista, cargando, error, ts) = {
        let m = est.mcp.lock().unwrap_or_else(PoisonError::into_inner);
        (m.lista.clone(), m.cargando, m.error.clone(), m.ts)
    };
    // Los de usuario que `claude mcp list` aún no devolvió (o no pudo comprobar) también se muestran.
    for nombre in defs.keys() {
        if !lista.iter().any(|i| &i.nombre == nombre) {
            lista.push(mcp::McpInfo {
                nombre: nombre.clone(),
                origen: "usuario".into(),
                destino: String::new(),
                estado: "desconocido".into(),
                detalle: "sin comprobar".into(),
            });
        }
    }
    let items: Vec<Value> = lista
        .iter()
        .map(|i| {
            let asignable = i.origen == "usuario" && defs.contains_key(&i.nombre) && mcp::nombre_valido(&i.nombre);
            let usan: Vec<&str> = cfg.agentes.iter().filter(|a| a.mcp.contains(&i.nombre)).map(|a| a.id.as_str()).collect();
            json!({"nombre": i.nombre, "origen": i.origen, "destino": i.destino, "estado": i.estado, "detalle": i.detalle,
                   "asignable": asignable, "agentes": usan})
        })
        .collect();
    let destinos: Vec<&str> = cfg.activos().filter(|a| a.formato == config::Formato::ClaudeStream).map(|a| a.id.as_str()).collect();
    Json(json!({"cargando": cargando, "error": error, "ts": ts, "destinos": destinos, "mcp": items}))
}

pub async fn mcp_refrescar(State(est): State<Compartido>) -> StatusCode {
    refrescar_mcp(&est);
    StatusCode::ACCEPTED
}

#[derive(Deserialize)]
pub struct Asignar {
    agente: String,
    mcp: String,
    activo: bool,
}

pub async fn mcp_asignar(State(est): State<Compartido>, Json(a): Json<Asignar>) -> (StatusCode, String) {
    let cfg = est.config_fresca();
    let Some(ag) = cfg.agentes.iter().find(|x| x.id == a.agente) else { return (StatusCode::NOT_FOUND, "agente desconocido".into()) };
    if ag.formato != config::Formato::ClaudeStream {
        return (StatusCode::BAD_REQUEST, "solo los agentes claude aceptan MCP".into());
    }
    let defs = mcp::definiciones_usuario(&est.home, &est.carpeta_defecto);
    let Some(def) = defs.get(&a.mcp).filter(|_| mcp::nombre_valido(&a.mcp)) else {
        return (StatusCode::BAD_REQUEST, "ese MCP no es asignable (solo MCP de usuario de ~/.claude.json)".into());
    };
    if a.activo
        && let Err(e) = mcp::escribir_archivo(&est.orq, &a.mcp, def).await
    {
        return (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}"));
    }
    match apicfg::editar_toml(&est, |t| mcp::asignar_en_texto(t, &a.agente, &a.mcp, a.activo).map_err(|e| format!("{e:#}"))).await {
        Ok(()) => (StatusCode::OK, "ok".into()),
        Err(r) => {
            let estado = r.status();
            let cuerpo = axum::body::to_bytes(r.into_body(), 4096).await.unwrap_or_default();
            (estado, String::from_utf8_lossy(&cuerpo).into_owned())
        }
    }
}

// ---------- vista previa de archivos ----------

/// Valida la ruta y devuelve cómo mostrarla: `{ruta, tipo, url (origen aislado), nombre}`. Sin efectos en las demás pestañas.
pub async fn vista_info(State(est): State<Compartido>, Path(id): Path<String>, Query(q): Query<RutaQ>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    match vista::preparar(&est, &s, &q.ruta.unwrap_or_default()).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => texto(e.codigo(), e.mensaje()),
    }
}

#[derive(Deserialize)]
pub struct AbrirVista {
    ruta: String,
    dispositivo: Option<String>,
}

/// Abre algo en la vista previa de TODAS las vistas de la sesión (evento `vista`), como cuando lo pide el director.
pub async fn vista_abrir(State(est): State<Compartido>, Path(id): Path<String>, Json(c): Json<AbrirVista>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    match vista::abrir(&est, &s, &c.ruta, c.dispositivo.as_deref().unwrap_or("")).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => texto(e.codigo(), e.mensaje()),
    }
}

// ---------- vista previa: dev server y selección ----------

fn partir_comando(c: &str) -> Vec<String> {
    c.split_whitespace().map(str::to_string).collect()
}

pub async fn dev_estado(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    let cfg = est.config_fresca();
    let (carpeta, vp) = (s.carpeta.clone(), cfg.vista_previa.clone());
    let det = tokio::task::spawn_blocking(move || dev::detectar(&carpeta, &vp)).await.ok().flatten();
    let d = s.dev.lock().await;
    Json(json!({"deteccion": det, "estado": d.estado, "url": d.url, "proxy": d.proxy.as_ref().map(|(p, _)| format!("http://127.0.0.1:{}", p.puerto))})).into_response()
}

#[derive(Deserialize, Default)]
pub struct IniciarDev {
    comando: Option<String>,
    url: Option<String>,
    /// Clave del comando que el usuario acaba de aprobar en la UI.
    aprobar: Option<String>,
}

async fn arrancar(est: &Compartido, s: &Arc<Sesion>, cuerpo: IniciarDev) -> Response {
    let cfg = est.config_fresca();
    let (carpeta, vp) = (s.carpeta.clone(), cfg.vista_previa.clone());
    let det = tokio::task::spawn_blocking(move || dev::detectar(&carpeta, &vp)).await.ok().flatten();
    // Lo que el usuario escribió manda; lo que falta se completa con la detección. Comando vacío = solo proxy (servidor ya en marcha).
    let url = cuerpo.url.filter(|u| !u.trim().is_empty()).or_else(|| det.as_ref().map(|d| d.url.clone()));
    let comando = match cuerpo.comando {
        Some(c) => partir_comando(&c),
        None => det.map(|d| d.comando).unwrap_or_default(),
    };
    let Some(url) = url else { return texto(StatusCode::BAD_REQUEST, "indica la URL del dev server (no se pudo detectar)") };
    // Un comando nuevo o cambiado no se ejecuta sin que el usuario lo vea (viene de archivos del proyecto).
    if !comando.is_empty() {
        let clave = permisos::clave_comando(&s.carpeta, &comando);
        if !permisos::aprobado(&est.orq, &clave) {
            if cuerpo.aprobar.as_deref() != Some(clave.as_str()) {
                let pregunta = json!({"clave": clave, "comando": comando.join(" "), "carpeta": s.carpeta.to_string_lossy(),
                    "scripts": permisos::detalle_scripts(&s.carpeta, &comando)});
                return (StatusCode::PRECONDITION_REQUIRED, Json(pregunta)).into_response();
            }
            if let Err(e) = permisos::aprobar(&est.orq, &clave) {
                return texto(StatusCode::INTERNAL_SERVER_ERROR, format!("no se pudo guardar la aprobación: {e}"));
            }
        }
    }
    match dev::iniciar(est, s, comando, &url).await {
        Ok(()) => StatusCode::ACCEPTED.into_response(),
        Err(e) => texto(StatusCode::BAD_REQUEST, format!("{e:#}")),
    }
}

/// «Iniciar» y «Reiniciar» hacen lo mismo: `dev::iniciar` cierra el proceso anterior.
pub async fn dev_iniciar(State(est): State<Compartido>, Path(id): Path<String>, cuerpo: Option<Json<IniciarDev>>) -> Response {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    arrancar(&est, &s, cuerpo.map(|j| j.0).unwrap_or_default()).await
}

pub async fn dev_detener(State(est): State<Compartido>, Path(id): Path<String>) -> StatusCode {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND };
    dev::detener(&s).await;
    StatusCode::OK
}

pub async fn seleccion(State(est): State<Compartido>, Path(id): Path<String>, Json(p): Json<seleccion::Peticion>) -> StatusCode {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND };
    if p.selecciones.is_empty() {
        return StatusCode::BAD_REQUEST;
    }
    let (mensaje, chat, chips) = seleccion::construir(&s.id, &p);
    let pedido = director::Pedido { texto: mensaje, chat, seleccion: Some(json!(chips)), ..Default::default() };
    director::recibir(&est, &s, pedido, false);
    StatusCode::ACCEPTED
}
// ---------- Capturas (v31): la imagen de la larga exposición va a Imágenes\Lince ----------

#[derive(Deserialize)]
pub struct CapturaQ {
    nombre: String,
}

/// Solo `lince-turno-AAAA-MM-DD-HHMM.png` (lo arma la página): nada de rutas ni nombres ajenos.
fn nombre_captura_valido(n: &str) -> bool {
    n.strip_prefix("lince-turno-").and_then(|r| r.strip_suffix(".png")).is_some_and(|f| !f.is_empty() && f.len() <= 20 && f.chars().all(|c| c.is_ascii_digit() || c == '-'))
}

/// Guarda el PNG en `~\Pictures\Lince` sin pisar uno anterior; devuelve la ruta final.
pub fn guardar_captura_en(dir: &std::path::Path, nombre: &str, png: &[u8]) -> Result<PathBuf, String> {
    if !nombre_captura_valido(nombre) {
        return Err("nombre de captura no válido".into());
    }
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("no es un PNG".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("no se pudo crear {}: {e}", dir.display()))?;
    let base = nombre.trim_end_matches(".png");
    let ruta = (1..1000).map(|i| dir.join(if i == 1 { nombre.to_string() } else { format!("{base}-{i}.png") })).find(|p| !p.exists()).ok_or("demasiadas capturas con ese nombre")?;
    std::fs::write(&ruta, png).map_err(|e| format!("no se pudo escribir {}: {e}", ruta.display()))?;
    Ok(ruta)
}

pub async fn guardar_captura(State(est): State<Compartido>, Query(q): Query<CapturaQ>, cuerpo: axum::body::Bytes) -> Response {
    let dir = est.home.join("Pictures").join("Lince");
    match tokio::task::spawn_blocking(move || guardar_captura_en(&dir, &q.nombre, &cuerpo)).await {
        Ok(Ok(ruta)) => Json(json!({"ruta": ruta.to_string_lossy()})).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, e).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[cfg(test)]
mod captura_tests {
    use super::*;
    #[test]
    fn la_captura_solo_acepta_png_con_nombre_propio_y_no_pisa() {
        let dir = std::env::temp_dir().join(format!("lince-cap-{}", std::process::id()));
        let png = b"\x89PNG\r\n\x1a\nresto";
        assert!(guardar_captura_en(&dir, "..\\x.png", png).is_err());
        assert!(guardar_captura_en(&dir, "lince-turno-2026-12-10-0707.png", b"GIF89a").is_err());
        let a = guardar_captura_en(&dir, "lince-turno-2026-12-10-0707.png", png).unwrap();
        let b = guardar_captura_en(&dir, "lince-turno-2026-12-10-0707.png", png).unwrap();
        assert_ne!(a, b);
        assert!(b.ends_with("lince-turno-2026-12-10-0707-2.png"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
