//! Vista previa de archivos de la sesión (imágenes, PDF, HTML suelto, video, audio, Markdown, texto).
//! Se sirven desde un listener propio en `127.0.0.1:{puerto efímero}` (otro origen que Lince): el JS de un HTML del proyecto
//! no puede leer el storage de Lince ni llamar a su API. Todo lo que llega por la URL es dato hostil y se valida aquí.
use crate::{Compartido, fs, preview::host_permitido, sesiones::Sesion};
use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};
use tokio::{
    io::{AsyncReadExt, AsyncSeekExt},
    task::AbortHandle,
};

const PREFIJO: &str = "/__archivo/";
/// Sin `Range` se lee el archivo entero hasta aquí; con `Range`, de a trozos de `MAX_TROZO`.
const MAX_COMPLETO: u64 = 256 << 20;
const MAX_TROZO: u64 = 16 << 20;

pub struct Archivos {
    pub puerto: u16,
    carpeta: PathBuf,
    orq: PathBuf,
    /// Carpeta (relativa, con `/`) del último HTML abierto: allí se buscan los enlaces absolutos (`/estilo.css`) de los sitios.
    sitio: Mutex<String>,
}

pub type Servidor = Option<(Arc<Archivos>, AbortHandle)>;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum ErrRuta {
    /// Ruta mal formada o con `..`: no se llega a mirar el disco.
    Invalida,
    /// Existe pero cae fuera de la sesión, o es algo que nunca se sirve.
    Fuera,
    NoExiste,
}

// ---------- funciones puras ----------

/// Decodifica `%XX` de una ruta de URL. `None` si queda un `%` roto o no es UTF-8.
pub fn decodificar(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if b[i] == b'%' {
            let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Trozos de una ruta relativa a la sesión. `\` vale como `/`; se rechazan `..`, `:` (unidades y flujos de Windows),
/// caracteres de control y nombres que terminan en punto o espacio.
pub fn segmentos(texto: &str) -> Result<Vec<String>, ErrRuta> {
    let t = texto.replace('\\', "/");
    if t.chars().any(|c| c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
        return Err(ErrRuta::Invalida);
    }
    let mut v = vec![];
    for s in t.split('/') {
        match s {
            "" | "." => {}
            ".." => return Err(ErrRuta::Invalida),
            s if s.ends_with('.') || s.ends_with(' ') => return Err(ErrRuta::Invalida),
            s => v.push(s.to_string()),
        }
    }
    Ok(v)
}

/// Archivos que nunca se sirven aunque estén en la carpeta: claves, tokens y ajustes de Lince.
pub fn es_sensible(nombre: &str) -> bool {
    let n = nombre.to_lowercase();
    n == ".env" || n.starts_with(".env.") || n == ".npmrc" || n == ".netrc" || n == ".htpasswd" || n == "lince.toml" || n == "claude-aislado.json"
        || n.starts_with("id_rsa") || n.starts_with("id_ed25519") || n.starts_with("id_ecdsa")
        || [".pem", ".key", ".pfx", ".p12", ".kdbx", ".ppk"].iter().any(|e| n.ends_with(e))
}

/// Qué visor le toca a un archivo según su extensión.
pub fn tipo_de(ruta: &Path) -> &'static str {
    let e = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match e.as_str() {
        "html" | "htm" | "xhtml" => "html",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "bmp" | "ico" => "imagen",
        "pdf" => "pdf",
        "mp4" | "webm" | "ogv" | "mov" | "m4v" => "video",
        "mp3" | "wav" | "ogg" | "oga" | "m4a" | "flac" | "aac" | "opus" => "audio",
        "md" | "markdown" => "md",
        "txt" | "log" | "json" | "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "css" | "scss" | "rs" | "py" | "toml" | "yaml" | "yml" | "xml" | "csv"
        | "ini" | "sh" | "ps1" | "bat" | "cfg" | "conf" | "sql" | "java" | "c" | "h" | "cpp" | "go" | "rb" | "php" | "vue" | "svelte" | "lock" => "texto",
        _ => "otro",
    }
}

pub fn content_type(ruta: &Path) -> &'static str {
    let e = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match e.as_str() {
        "html" | "htm" | "xhtml" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" | "cjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        "pdf" => "application/pdf",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "m4a" | "aac" => "audio/mp4",
        "flac" => "audio/flac",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "txt" | "md" | "markdown" | "log" | "csv" | "toml" | "yaml" | "yml" | "rs" | "py" | "ts" | "tsx" | "jsx" | "sh" | "ps1" | "bat" | "ini" | "cfg" | "sql" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// `Range: bytes=a-b` (un solo rango): `Some(Ok((ini, fin)))` inclusivo; `Some(Err(()))` si no cabe; `None` si no hay rango válido.
pub fn rango(cabecera: &str, len: u64) -> Option<Result<(u64, u64), ()>> {
    let r = cabecera.trim().strip_prefix("bytes=")?;
    if r.contains(',') {
        return None;
    }
    let (a, b) = r.split_once('-')?;
    let (ini, fin) = match (a.trim(), b.trim()) {
        ("", "") => return None,
        ("", n) => {
            let n: u64 = n.parse().ok()?;
            (len.saturating_sub(n), len.saturating_sub(1))
        }
        (a, "") => (a.parse().ok()?, len.saturating_sub(1)),
        (a, b) => (a.parse().ok()?, b.parse::<u64>().ok()?.min(len.saturating_sub(1))),
    };
    Some(if len == 0 || ini >= len || ini > fin { Err(()) } else { Ok((ini, fin)) })
}

/// Valida `segs` (relativos a `carpeta`) y devuelve la ruta real. Nunca sale de la carpeta de la sesión (tras resolver
/// `..` y enlaces), ni entra en la carpeta de cuentas, `.git`, `.lince`, los datos de Lince ni archivos de claves.
pub fn resolver(carpeta: &Path, orq: &Path, segs: &[String]) -> Result<PathBuf, ErrRuta> {
    let base = fs::normalizar(carpeta).ok_or(ErrRuta::NoExiste)?;
    let mut candidata = base.clone();
    candidata.extend(segs);
    let real = std::fs::canonicalize(&candidata).map(|r| fs::limpiar(&r)).map_err(|_| ErrRuta::NoExiste)?;
    if !real.starts_with(&base) || fs::es_protegida(&real) {
        return Err(ErrRuta::Fuera);
    }
    let dentro = real.strip_prefix(&base).map_err(|_| ErrRuta::Fuera)?;
    let o = fs::normalizar(orq);
    if vedado(dentro) || de_lince(&base, o.as_deref(), &real) { Err(ErrRuta::Fuera) } else { Ok(real) }
}

fn vedado(dentro: &Path) -> bool {
    dentro.components().any(|c| {
        let n = c.as_os_str().to_string_lossy();
        n.eq_ignore_ascii_case(".git") || n.eq_ignore_ascii_case(".lince") || es_sensible(&n)
    })
}

/// Si la sesión contiene a Lince (o es Lince), su carpeta no se sirve; y sus datos nunca.
fn de_lince(base: &Path, orq: Option<&Path>, real: &Path) -> bool {
    orq.is_some_and(|o| (real.starts_with(o) && !base.starts_with(o)) || real.starts_with(o.join("memoria")))
}

/// Lo mismo que veda `resolver`, mirando solo el nombre: para listar sin tocar el disco por cada archivo. Al abrir manda `resolver`.
pub fn filtro(carpeta: &Path, orq: &Path) -> impl Fn(&str) -> bool + use<> {
    let (base, o) = (fs::normalizar(carpeta).unwrap_or_default(), fs::normalizar(orq).unwrap_or_else(|| orq.to_path_buf()));
    move |rel| segmentos(rel).is_ok_and(|s| { let r: PathBuf = s.iter().collect(); !vedado(&r) && !de_lince(&base, Some(&o), &base.join(&r)) })
}

/// Codifica una ruta relativa para ponerla en una URL (cada trozo por separado).
pub fn url_de(puerto: u16, rel: &str) -> String {
    let mut u = url::Url::parse(&format!("http://127.0.0.1:{puerto}{PREFIJO}")).expect("URL fija válida");
    if let Ok(mut p) = u.path_segments_mut() {
        p.pop_if_empty().extend(rel.split('/').filter(|s| !s.is_empty()));
    }
    u.to_string()
}

pub fn dispositivo_valido(d: &str) -> &'static str {
    match d.trim().to_lowercase().as_str() {
        "celular" | "móvil" | "movil" | "telefono" | "teléfono" | "phone" | "mobile" => "celular",
        "tablet" | "tableta" => "tablet",
        _ => "escritorio",
    }
}

// ---------- servidor ----------

fn texto(c: StatusCode, t: &str) -> Response {
    (c, t.to_string()).into_response()
}

pub fn router(a: Arc<Archivos>) -> Router {
    Router::new().fallback(manejar).with_state(a)
}

async fn manejar(State(a): State<Arc<Archivos>>, req: Request) -> Response {
    let host = req.headers().get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    if !host_permitido(host, a.puerto) {
        return texto(StatusCode::FORBIDDEN, "host no permitido");
    }
    if !matches!(*req.method(), Method::GET | Method::HEAD) {
        return texto(StatusCode::METHOD_NOT_ALLOWED, "solo GET");
    }
    let ruta_url = req.uri().path().to_string();
    let explicita = ruta_url.starts_with(PREFIJO);
    let Some(decod) = decodificar(ruta_url.strip_prefix(PREFIJO).unwrap_or(ruta_url.trim_start_matches('/'))) else {
        return texto(StatusCode::FORBIDDEN, "ruta no válida");
    };
    // Un HTML suelto enlaza con rutas absolutas («/estilo.css»): se buscan desde la carpeta del HTML abierto.
    let unida = if explicita { decod.clone() } else { format!("{}/{decod}", a.sitio.lock().unwrap_or_else(PoisonError::into_inner)) };
    let segs = match segmentos(&unida) {
        Ok(s) => s,
        Err(_) => return texto(StatusCode::FORBIDDEN, "ruta no válida"),
    };
    let mut real = match resolver(&a.carpeta, &a.orq, &segs) {
        Ok(r) => r,
        Err(ErrRuta::NoExiste) => return texto(StatusCode::NOT_FOUND, "no existe"),
        Err(_) => return texto(StatusCode::FORBIDDEN, "fuera de la sesión"),
    };
    if real.is_dir() {
        if !ruta_url.ends_with('/') {
            let q = req.uri().query().map(|q| format!("?{q}")).unwrap_or_default();
            let mut r = Response::new(axum::body::Body::empty());
            *r.status_mut() = StatusCode::PERMANENT_REDIRECT;
            if let Ok(v) = HeaderValue::from_str(&format!("{ruta_url}/{q}")) {
                r.headers_mut().insert(header::LOCATION, v);
            }
            return r;
        }
        let mut con_index = segs.clone();
        con_index.push("index.html".into());
        real = match resolver(&a.carpeta, &a.orq, &con_index) {
            Ok(r) if r.is_file() => r,
            _ => return texto(StatusCode::NOT_FOUND, "carpeta sin index.html"),
        };
    }
    let ct = content_type(&real);
    if explicita && ct.starts_with("text/html") {
        let padre = real.parent().and_then(|p| p.strip_prefix(fs::normalizar(&a.carpeta)?).ok().map(|r| r.to_string_lossy().replace('\\', "/")));
        if let Some(p) = padre {
            *a.sitio.lock().unwrap_or_else(PoisonError::into_inner) = p;
        }
    }
    servir(&real, ct, req.headers().get(header::RANGE).and_then(|v| v.to_str().ok())).await
}

pub(crate) async fn servir(real: &Path, ct: &'static str, rango_cab: Option<&str>) -> Response {
    let Ok(mut f) = tokio::fs::File::open(real).await else { return texto(StatusCode::NOT_FOUND, "no se pudo abrir") };
    let Ok(len) = f.metadata().await.map(|m| m.len()) else { return texto(StatusCode::NOT_FOUND, "no se pudo leer") };
    let pedido = rango_cab.and_then(|c| rango(c, len));
    let (ini, fin, parcial) = match pedido {
        Some(Ok((a, b))) => (a, b.min(a + MAX_TROZO - 1), true),
        Some(Err(())) => {
            let mut r = texto(StatusCode::RANGE_NOT_SATISFIABLE, "rango no válido");
            if let Ok(v) = HeaderValue::from_str(&format!("bytes */{len}")) {
                r.headers_mut().insert(header::CONTENT_RANGE, v);
            }
            return r;
        }
        None if len > MAX_COMPLETO => return texto(StatusCode::PAYLOAD_TOO_LARGE, "archivo demasiado grande"),
        None => (0, len.saturating_sub(1), false),
    };
    let mut buf = Vec::new();
    if len > 0 && (f.seek(std::io::SeekFrom::Start(ini)).await.is_err() || f.take(fin - ini + 1).read_to_end(&mut buf).await.is_err()) {
        return texto(StatusCode::INTERNAL_SERVER_ERROR, "error leyendo el archivo");
    }
    let mut r = buf.into_response();
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ct));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    if parcial {
        *r.status_mut() = StatusCode::PARTIAL_CONTENT;
        if let Ok(v) = HeaderValue::from_str(&format!("bytes {ini}-{fin}/{len}")) {
            r.headers_mut().insert(header::CONTENT_RANGE, v);
        }
    }
    r
}

/// El servidor de archivos de la sesión; se abre la primera vez que hace falta y vive hasta cerrar la pestaña.
pub async fn asegurar(est: &Compartido, ses: &Arc<Sesion>) -> anyhow::Result<Arc<Archivos>> {
    let mut g = ses.vista.lock().await;
    if let Some((a, _)) = g.as_ref() {
        return Ok(a.clone());
    }
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let puerto = listener.local_addr()?.port();
    let a = Arc::new(Archivos { puerto, carpeta: ses.carpeta.clone(), orq: est.orq.clone(), sitio: Mutex::new(String::new()) });
    let app = router(a.clone());
    let h = tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, app).await {
            crate::registro(&format!("servidor de archivos de la vista previa: {e}"));
        }
    });
    *g = Some((a.clone(), h.abort_handle()));
    Ok(a)
}

pub async fn cerrar(ses: &Arc<Sesion>) {
    if let Some((_, h)) = ses.vista.lock().await.take() {
        h.abort();
    }
}

// ---------- abrir una vista ----------

#[derive(Debug, Serialize, PartialEq)]
pub struct Vista {
    /// Relativa a la carpeta de la sesión, con `/`.
    pub ruta: String,
    pub tipo: &'static str,
    pub url: String,
    pub nombre: String,
}

#[derive(Debug, PartialEq)]
pub enum ErrVista {
    /// 403: fuera de la sesión, mal formada o vedada.
    Fuera(String),
    /// 404.
    NoExiste(String),
    Otro(String),
}

impl ErrVista {
    pub fn mensaje(&self) -> &str {
        match self {
            Self::Fuera(m) | Self::NoExiste(m) | Self::Otro(m) => m,
        }
    }
    pub fn codigo(&self) -> StatusCode {
        match self {
            Self::Fuera(_) => StatusCode::FORBIDDEN,
            Self::NoExiste(_) => StatusCode::NOT_FOUND,
            Self::Otro(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

/// Ruta relativa a la sesión (con `/`) de lo que pidió el usuario o el director: relativa o absoluta, pero dentro de la carpeta.
fn relativa(ses: &Sesion, texto: &str) -> Result<String, ErrVista> {
    let t = texto.trim().trim_matches(['"', '\'']);
    let mala = || ErrVista::Fuera(format!("«{t}» no es una ruta válida dentro de la carpeta de la sesión"));
    if t.is_empty() {
        return Err(mala());
    }
    let p = Path::new(t);
    if p.is_absolute() || t.as_bytes().get(1) == Some(&b':') {
        let real = fs::ruta_dentro(&ses.carpeta, p).ok_or_else(mala)?;
        let base = fs::normalizar(&ses.carpeta).ok_or_else(mala)?;
        return real.strip_prefix(&base).map(|r| r.to_string_lossy().replace('\\', "/")).map_err(|_| mala());
    }
    segmentos(t).map(|s| s.join("/")).map_err(|_| mala())
}

/// Comprueba la ruta y deja listo su servidor: devuelve la URL aislada que cargará el visor.
pub async fn preparar(est: &Compartido, ses: &Arc<Sesion>, ruta: &str) -> Result<Vista, ErrVista> {
    let (real, rel) = validar(est, ses, ruta)?;
    let a = asegurar(est, ses).await.map_err(|e| ErrVista::Otro(format!("no se pudo abrir el servidor de la vista previa: {e}")))?;
    let nombre = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(Vista { url: url_de(a.puerto, &rel), tipo: tipo_de(&real), nombre, ruta: rel })
}

/// La ruta pedida, ya dentro de la sesión y sin nada vedado: (archivo real, relativa con `/`). Una carpeta pasa a su index.html.
pub fn validar(est: &Compartido, ses: &Sesion, ruta: &str) -> Result<(PathBuf, String), ErrVista> {
    let rel = relativa(ses, ruta)?;
    let segs = segmentos(&rel).map_err(|_| ErrVista::Fuera("ruta no válida".into()))?;
    let real = resolver(&ses.carpeta, &est.orq, &segs).map_err(|e| match e {
        ErrRuta::NoExiste => ErrVista::NoExiste(format!("«{rel}» no existe en la carpeta de la sesión")),
        _ => ErrVista::Fuera(format!("«{rel}» está fuera de lo que se puede mostrar")),
    })?;
    let (real, rel) = if real.is_dir() {
        let idx = real.join("index.html");
        if !idx.is_file() {
            return Err(ErrVista::NoExiste(format!("«{rel}» es una carpeta sin index.html")));
        }
        (idx, if rel.is_empty() { "index.html".to_string() } else { format!("{rel}/index.html") })
    } else {
        (real, rel)
    };
    Ok((real, rel))
}

/// El director (o la UI) abre algo en la vista previa: se valida y se avisa a las pestañas con el evento `vista`.
/// `ruta == "dev"` es el dev server de la sesión (la UI lo arranca como siempre, con su aprobación de comandos).
pub async fn abrir(est: &Compartido, ses: &Arc<Sesion>, ruta: &str, dispositivo: &str) -> Result<(), ErrVista> {
    let disp = dispositivo_valido(dispositivo);
    if ruta.trim().eq_ignore_ascii_case("dev") {
        ses.bus.emitir(json!({"t":"vista","ruta":"dev","tipo":"dev","dispositivo":disp}));
        return Ok(());
    }
    let v = preparar(est, ses, ruta).await?;
    ses.bus.emitir(json!({"t":"vista","ruta":v.ruta,"tipo":v.tipo,"url":v.url,"nombre":v.nombre,"dispositivo":disp}));
    Ok(())
}

#[cfg(test)]
#[path = "vista_tests.rs"]
mod tests;
