//! Lo que el editor le pide al PC: lista de archivos (Ctrl+P), búsqueda en el proyecto, versiones para comparar, autoría por
//! línea y la terminal. Nada de esto está en la lista del acceso móvil: desde fuera responde 403.
use crate::{checkpoint, fs, git::git_env, remoto::ClienteRemoto, sesiones::Sesion, terminal};
use axum::{
    Extension, Json,
    extract::{
        Path as Ruta, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

type Est = State<crate::Compartido>;
const TOPE_ARCHIVOS: usize = 20_000;
const TOPE_HALLAZGOS: usize = 500;
const TOPE_BYTES: u64 = 1024 * 1024;

fn error(c: StatusCode, t: impl Into<String>) -> Response {
    (c, t.into()).into_response()
}

fn sesion(est: &crate::Compartido, id: &str) -> Result<Arc<Sesion>, Response> {
    est.sesion(id).ok_or_else(|| error(StatusCode::NOT_FOUND, "sesión desconocida"))
}

/// Ruta relativa a la carpeta de la sesión, con `/`. No exige que exista (un archivo borrado también se compara),
/// pero nunca sale de la carpeta ni puede pasar por opción o revisión de git.
pub fn relativa(base: &Path, ruta: &str) -> Option<String> {
    let (b, r) = (fs::limpiar(base).to_string_lossy().replace('\\', "/"), ruta.replace('\\', "/"));
    let b = b.trim_end_matches('/');
    let rel = match r.get(..b.len()) {
        Some(p) if p.eq_ignore_ascii_case(b) && r[b.len()..].starts_with('/') => &r[b.len() + 1..],
        _ => r.trim_start_matches("./"),
    };
    let malo = |p: &str| p.is_empty() || p == "." || p == ".." || p.contains(|c: char| c == ':' || c.is_control());
    (!rel.split('/').any(malo)).then(|| rel.to_string())
}

/// Archivos de la carpeta (relativos, con `/`): lo que git conoce o seguiría; sin git, un recorrido que salta lo pesado.
async fn lista(carpeta: &Path) -> Vec<String> {
    if let Ok(s) = git_env(carpeta, &["ls-files", "-co", "--exclude-standard", "-z", "--", "."], &[], 30).await {
        let mut v: Vec<String> = s.split('\0').filter(|r| !r.is_empty() && !r.ends_with('/')).take(TOPE_ARCHIVOS).map(str::to_string).collect();
        v.sort_unstable();
        v.dedup(); // con un conflicto a medias git repite la ruta
        return v;
    }
    let base = carpeta.to_path_buf();
    tokio::task::spawn_blocking(move || recorrer(&base)).await.unwrap_or_default()
}

fn recorrer(base: &Path) -> Vec<String> {
    let (mut v, mut pila) = (vec![], vec![base.to_path_buf()]);
    while let Some(dir) = pila.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let (Ok(t), nombre) = (e.file_type(), e.file_name().to_string_lossy().into_owned()) else { continue };
            if t.is_dir() {
                // Los enlaces no son `is_dir`: no se siguen.
                let pesada = ["target", "node_modules", ".git", ".venv", "venv", "__pycache__", ".cache", ".lince"].contains(&nombre.as_str());
                if !pesada && !std::fs::canonicalize(e.path()).is_ok_and(|p| fs::es_protegida(&p)) {
                    pila.push(e.path());
                }
            } else if t.is_file()
                && let Ok(r) = e.path().strip_prefix(base)
            {
                v.push(r.to_string_lossy().replace('\\', "/"));
                if v.len() >= TOPE_ARCHIVOS {
                    return v;
                }
            }
        }
    }
    v.sort_unstable();
    v
}

pub async fn archivos(State(est): Est, Ruta(id): Ruta<String>) -> Response {
    let s = match sesion(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    Json(json!({"archivos": lista(&s.carpeta).await})).into_response()
}

#[derive(Deserialize)]
pub struct UnaRuta {
    ruta: String,
}

/// Un archivo de fuera de la sesión que se puede mirar: existe, no está en la carpeta protegida ni pasa por nada sensible.
fn externa(ruta: &Path) -> Option<PathBuf> {
    // Una carpeta compartida de red ni se toca: solo mirarla ya manda las credenciales de Windows.
    let de_red = |p: &Path| p.to_string_lossy().replace('/', r"\").starts_with(r"\\");
    if !ruta.is_absolute() || de_red(ruta) {
        return None;
    }
    let canon = std::fs::canonicalize(ruta).ok().filter(|p| p.is_file() && !fs::es_protegida(p))?;
    let real = fs::limpiar(&canon);
    let sensible = real.components().any(|c| {
        let n = c.as_os_str().to_string_lossy().to_lowercase();
        n == ".ssh" || n == ".aws" || n == ".gnupg" || n.starts_with(".credentials") || crate::vista::es_sensible(&n)
    });
    (!sensible).then_some(real)
}
/// Los que terminan en `rel` (el agente escribió solo el nombre o una ruta desde otra carpeta).
fn terminan_en(archivos: &[String], rel: &str) -> Vec<String> {
    let cola = format!("/{}", rel.to_lowercase());
    archivos.iter().filter(|a| format!("/{}", a.to_lowercase()).ends_with(&cola)).take(20).cloned().collect()
}

/// Dónde está el archivo que nombró un agente: en la sesión, en otra pestaña o en la carpeta de trabajo por defecto.
pub async fn localizar(State(est): Est, Ruta(id): Ruta<String>, Query(q): Query<UnaRuta>) -> Response {
    let s = match sesion(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let dar = |dentro: Vec<String>, fuera: Vec<PathBuf>| Json(json!({"dentro": dentro, "fuera": fuera})).into_response();
    let pedida = PathBuf::from(&q.ruta);
    if pedida.is_absolute() {
        return dar(vec![], externa(&pedida).into_iter().collect());
    }
    let Some(rel) = relativa(&s.carpeta, &q.ruta) else { return dar(vec![], vec![]) };
    let dentro = terminan_en(&lista(&s.carpeta).await, &rel);
    if !dentro.is_empty() {
        return dar(dentro, vec![]);
    }
    let mut bases: Vec<PathBuf> = est.lista().iter().map(|x| x.carpeta.clone()).chain([est.carpeta_defecto.clone(), est.orq.clone()]).filter(|b| *b != s.carpeta).collect();
    bases.sort();
    bases.dedup();
    let mut fuera: Vec<PathBuf> = bases.iter().filter_map(|b| externa(&b.join(&rel))).collect();
    if fuera.is_empty() {
        for b in &bases {
            fuera.extend(terminan_en(&lista(b).await, &rel).iter().filter_map(|r| externa(&b.join(r))));
        }
    }
    fuera.sort();
    fuera.dedup();
    fuera.truncate(20);
    dar(vec![], fuera)
}

/// Solo lectura: lo que está fuera de la carpeta de la sesión se mira, no se guarda.
pub async fn externo(Query(q): Query<UnaRuta>) -> Response {
    let Some(real) = externa(Path::new(&q.ruta)) else {
        return error(StatusCode::FORBIDDEN, "archivo inexistente o protegido");
    };
    let base = real.parent().map(Path::to_path_buf).unwrap_or_default();
    match tokio::task::spawn_blocking(move || fs::leer_texto(&base, &real, TOPE_BYTES)).await {
        Ok(Ok(t)) => ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], t).into_response(),
        Ok(Err(fs::ErrLectura::Binario)) => error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "archivo binario"),
        Ok(Err(fs::ErrLectura::Grande)) => error(StatusCode::PAYLOAD_TOO_LARGE, "archivo de más de 1 MB"),
        _ => error(StatusCode::FORBIDDEN, "no se pudo leer"),
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Hallazgo {
    ruta: String,
    linea: usize,
    /// En unidades UTF-16 desde 1, como cuenta el editor.
    col: usize,
    texto: String,
}

/// Busca `q` tal cual en cada archivo de texto. Devuelve si se cortó por el tope o el plazo.
fn buscar_en(base: &Path, archivos: &[String], q: &str, mayus: bool, plazo: Duration) -> (Vec<Hallazgo>, bool) {
    let aguja = if mayus { q.to_string() } else { q.to_lowercase() };
    let (mut v, inicio) = (vec![], Instant::now());
    for ruta in archivos {
        if inicio.elapsed() > plazo {
            return (v, true);
        }
        let binario = Path::new(ruta).extension().and_then(|e| e.to_str()).is_some_and(|e| checkpoint::BINARIOS.iter().any(|b| e.eq_ignore_ascii_case(b)));
        if binario {
            continue;
        }
        let Ok(t) = fs::leer_texto(base, Path::new(ruta), TOPE_BYTES) else { continue };
        for (i, l) in t.lines().enumerate() {
            let heno = if mayus { std::borrow::Cow::Borrowed(l) } else { l.to_lowercase().into() };
            let Some(p) = heno.find(&aguja) else { continue };
            if v.len() >= TOPE_HALLAZGOS {
                return (v, true);
            }
            let col = heno[..p].encode_utf16().count() + 1;
            // En una línea larguísima (código minificado) se muestra el trozo donde está.
            let desde = heno[..p].chars().count().saturating_sub(60);
            let texto = if l.chars().count() > 240 { l.chars().skip(desde).take(240).collect() } else { l.to_string() };
            v.push(Hallazgo { ruta: ruta.clone(), linea: i + 1, col, texto });
        }
    }
    (v, false)
}

#[derive(Deserialize)]
pub struct BuscarQ {
    q: String,
    #[serde(default)]
    mayus: bool,
}

pub async fn buscar(State(est): Est, Ruta(id): Ruta<String>, Query(b): Query<BuscarQ>) -> Response {
    let s = match sesion(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    if b.q.trim().chars().count() < 2 {
        return Json(json!({"hallazgos": [], "cortado": false})).into_response();
    }
    let (archivos, base) = (lista(&s.carpeta).await, s.carpeta.clone());
    match tokio::task::spawn_blocking(move || buscar_en(&base, &archivos, &b.q, b.mayus, Duration::from_secs(8))).await {
        Ok((v, cortado)) => Json(json!({"hallazgos": v, "cortado": cortado})).into_response(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "falló la búsqueda"),
    }
}

#[derive(Deserialize)]
pub struct VersionQ {
    ruta: String,
    /// Número de checkpoint; sin él, el último commit (HEAD).
    ck: Option<u64>,
    /// Con `ck`: el estado después de la orden en vez del de antes.
    #[serde(default)]
    despues: bool,
}

/// El archivo como estaba en `rev`; vacío si ahí no existía.
async fn contenido_en(carpeta: &Path, rev: &str, rel: &str) -> Result<String, String> {
    let aca = format!("./{rel}");
    if git_env(carpeta, &["rev-parse", "-q", "--verify", rev], &[], 15).await.is_err() {
        // Un repo sin commits aún no tiene HEAD: todo es nuevo. Un checkpoint que falta sí es un error.
        return if rev != "HEAD" {
            Err("ese checkpoint ya no existe".into())
        } else if checkpoint::es_repo(carpeta).await {
            Ok(String::new())
        } else {
            Err("esta carpeta no usa Git: no hay versión anterior con qué comparar".into())
        };
    }
    if git_env(carpeta, &["--literal-pathspecs", "ls-tree", "--name-only", rev, "--", &aca], &[], 15).await?.trim().is_empty() {
        return Ok(String::new());
    }
    let t = git_env(carpeta, &["show", &format!("{rev}:{aca}")], &[], 15).await?;
    if t.contains('\0') {
        return Err("es un archivo binario: no se puede comparar como texto".into());
    }
    if t.len() as u64 > 2 * TOPE_BYTES {
        return Err("archivo de más de 2 MB".into());
    }
    Ok(t)
}

pub async fn version(State(est): Est, Ruta(id): Ruta<String>, Query(v): Query<VersionQ>) -> Response {
    let s = match sesion(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let Some(rel) = relativa(&s.carpeta, &v.ruta) else { return error(StatusCode::FORBIDDEN, "archivo fuera de la sesión") };
    let rev = match v.ck {
        Some(n) => {
            let (antes, despues) = checkpoint::refs_de(&s.id, n);
            if v.despues { despues } else { antes }
        }
        None => "HEAD".into(),
    };
    match contenido_en(&s.carpeta, &rev, &rel).await {
        Ok(t) => ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], t).into_response(),
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

/// `git blame --porcelain` → los commits (una vez cada uno) y, por línea, a cuál pertenece. Sin correos.
pub fn parsear_blame(salida: &str) -> Value {
    let mut commits = serde_json::Map::new();
    let (mut lineas, mut actual) = (vec![], String::new());
    for l in salida.lines() {
        if l.starts_with('\t') {
            lineas.push(json!(actual));
        } else if let Some((k, v)) = l.split_once(' ') {
            match k {
                "author" | "summary" => commits[&actual][k] = json!(v),
                "author-time" => commits[&actual]["ts"] = json!(v.parse::<u64>().unwrap_or(0)),
                _ if k.len() >= 40 && k.bytes().all(|b| b.is_ascii_hexdigit()) => {
                    actual = k[..8].to_string();
                    commits.entry(actual.clone()).or_insert_with(|| json!({}));
                }
                _ => {}
            }
        }
    }
    json!({"commits": commits, "lineas": lineas})
}

pub async fn culpa(State(est): Est, Ruta(id): Ruta<String>, Query(q): Query<UnaRuta>) -> Response {
    let s = match sesion(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let Some(rel) = relativa(&s.carpeta, &q.ruta) else { return error(StatusCode::FORBIDDEN, "archivo fuera de la sesión") };
    match git_env(&s.carpeta, &["blame", "--porcelain", "--", &rel], &[], 30).await {
        Ok(t) => Json(parsear_blame(&t)).into_response(),
        Err(_) => error(StatusCode::NOT_FOUND, "este archivo aún no tiene historial en Git"),
    }
}

// ---------- terminal ----------

/// Un WebSocket no pasa por CORS: sin esta comprobación, cualquier página abierta en el PC (incluida la app de la vista previa)
/// tendría una consola. Solo vale el origen exacto de Lince, y tiene que venir.
pub fn origen_propio(h: &HeaderMap, puerto: u16) -> bool {
    h.get(header::ORIGIN).and_then(|o| o.to_str().ok()).is_some_and(|o| o == format!("http://127.0.0.1:{puerto}") || o == format!("http://localhost:{puerto}"))
}

#[derive(Deserialize)]
pub struct Medida {
    cols: u16,
    filas: u16,
}

pub async fn terminal(State(est): Est, Ruta(id): Ruta<String>, Query(m): Query<Medida>, remoto: Option<Extension<ClienteRemoto>>, cab: HeaderMap, ws: WebSocketUpgrade) -> Response {
    if remoto.is_some() || !origen_propio(&cab, est.cfg.servidor.puerto) {
        return error(StatusCode::FORBIDDEN, "la terminal solo se abre desde Lince en este PC");
    }
    let s = match sesion(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let carpeta: PathBuf = s.carpeta.clone();
    ws.on_upgrade(move |w| atender(w, carpeta, m))
}

async fn atender(mut ws: WebSocket, carpeta: PathBuf, m: Medida) {
    let (pty, mut sale, mut entra) = match terminal::Pty::abrir(&terminal::consola(), &carpeta, m.cols, m.filas) {
        Ok(x) => x,
        Err(e) => {
            let _ = ws.send(Message::Text(format!("No se pudo abrir la terminal: {e}").into())).await;
            return;
        }
    };
    let pty = Arc::new(pty);
    // Lectura y espera bloquean: cada una en su hilo. El canal corto frena una salida enorme en vez de acumularla.
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(64);
    std::thread::spawn(move || {
        let mut b = vec![0u8; 16 * 1024];
        while let Ok(n) = std::io::Read::read(&mut sale, &mut b) {
            if n == 0 || tx.blocking_send(b[..n].to_vec()).is_err() {
                break;
            }
        }
        // Se sigue vaciando: cerrar la consola espera a que alguien lea lo último.
        let _ = std::io::copy(&mut sale, &mut std::io::sink());
    });
    let (fin_tx, mut fin) = tokio::sync::oneshot::channel::<()>();
    let p = pty.clone();
    std::thread::spawn(move || {
        p.esperar();
        let _ = fin_tx.send(());
    });
    let (tecla_tx, tecla_rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for t in tecla_rx {
            if std::io::Write::write_all(&mut entra, t.as_bytes()).is_err() {
                break;
            }
        }
    });
    loop {
        tokio::select! {
            Some(b) = rx.recv() => {
                if ws.send(Message::Binary(b.into())).await.is_err() { break; }
            }
            msg = ws.recv() => match msg {
                Some(Ok(Message::Text(t))) => {
                    let v: Value = serde_json::from_str(&t).unwrap_or_default();
                    if let Some(e) = v["e"].as_str() {
                        let _ = tecla_tx.send(e.to_string());
                    } else if let (Some(c), Some(f)) = (v["c"].as_u64(), v["f"].as_u64()) {
                        pty.medir(c as u16, f as u16);
                    }
                }
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            _ = &mut fin => {
                // Lo último que escribió antes de salir.
                while let Ok(Some(b)) = tokio::time::timeout(Duration::from_millis(150), rx.recv()).await {
                    if ws.send(Message::Binary(b.into())).await.is_err() { break; }
                }
                break;
            }
        }
    }
    let _ = ws.send(Message::Close(None)).await;
    drop(rx);
    // `taskkill` y el cierre de la consola bloquean un momento.
    let _ = tokio::task::spawn_blocking(move || pty.cerrar()).await;
}

#[cfg(test)]
#[path = "ide_tests.rs"]
mod tests;
