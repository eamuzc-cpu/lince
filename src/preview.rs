//! Proxy de la vista previa. Cada sesión con vista previa abre un listener propio en `127.0.0.1:{puerto efímero}`
//! que reenvía TODO (HTTP y WebSocket del HMR) al dev server, sin reescribir rutas. Al ser otro origen que
//! Lince (:7878), el JS del proyecto no puede leer el storage de Lince ni llamar a su API.
use axum::{
    Router,
    body::Body,
    extract::{
        FromRequestParts, Request, State,
        ws::{Message as MsgAxum, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use futures_util::{SinkExt, StreamExt};
use reqwest::Url;
use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tokio_tungstenite::tungstenite::{self, client::IntoClientRequest};

const PICKER_JS: &str = include_str!("../ui/picker.js");
const MAX_CUERPO: usize = 64 << 20;
const RUTA_PICKER: &str = "/__lince/picker.js";

pub fn ahora_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub struct ProxyEstado {
    pub puerto: u16,
    /// Dev server al que se reenvía (solo loopback).
    pub destino: Mutex<Url>,
    /// Origen exacto de Lince: único destino de los `postMessage` del picker.
    pub lince_origen: String,
    /// Último mensaje WebSocket recibido del dev server (HMR), en ms Unix.
    pub ws_ts: AtomicU64,
    cliente: reqwest::Client,
}

impl ProxyEstado {
    pub fn nuevo(puerto: u16, destino: Url, lince_origen: String) -> Result<Self, reqwest::Error> {
        let cliente = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).no_proxy().connect_timeout(std::time::Duration::from_secs(5)).build()?;
        Ok(Self { puerto, destino: Mutex::new(destino), lince_origen, ws_ts: AtomicU64::new(0), cliente })
    }

    pub fn destino(&self) -> Url {
        self.destino.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

// ---------- funciones puras ----------

/// Valida el destino de la vista previa: `http://` y SOLO loopback (`localhost`, `127.x`, `::1`), sin credenciales,
/// y nunca uno de los `prohibidos` (Lince y el propio proxy). Evita un proxy abierto / SSRF.
pub fn destino_valido(texto: &str, prohibidos: &[u16]) -> Result<Url, String> {
    let t = texto.trim();
    let u = Url::parse(t).map_err(|_| "URL no válida (ejemplo: http://localhost:5173)".to_string())?;
    if u.scheme() != "http" {
        return Err("solo se admite http:// (el dev server local sin TLS)".into());
    }
    if !u.username().is_empty() || u.password().is_some() {
        return Err("la URL no puede llevar usuario ni contraseña".into());
    }
    let loopback = match u.host() {
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    };
    if !loopback {
        return Err("el destino debe ser loopback (localhost, 127.0.0.1 o ::1)".into());
    }
    let puerto = u.port_or_known_default().unwrap_or(80);
    if prohibidos.contains(&puerto) {
        return Err(format!("el puerto {puerto} es de Lince, no de la app"));
    }
    Ok(u)
}

/// ¿El `Host` de la petición es el de este proxy? (anti DNS-rebinding)
pub fn host_permitido(host: &str, puerto: u16) -> bool {
    host == format!("127.0.0.1:{puerto}") || host == format!("localhost:{puerto}")
}

fn mismo_origen(a: &Url, b: &Url) -> bool {
    let norm = |u: &Url| match u.host_str() {
        Some("localhost") | Some("127.0.0.1") | Some("[::1]") => "loopback".to_string(),
        Some(h) => h.to_string(),
        None => String::new(),
    };
    a.scheme() == b.scheme() && norm(a) == norm(b) && a.port_or_known_default() == b.port_or_known_default()
}

/// Reescribe un `Location` que apunta al dev server para que siga pasando por el proxy.
/// Relativos y destinos externos se dejan como están.
pub fn reescribir_location(loc: &str, upstream: &Url, proxy_origen: &str) -> String {
    match Url::parse(loc) {
        Ok(u) if mismo_origen(&u, upstream) => {
            let mut r = format!("{proxy_origen}{}", u.path());
            if let Some(q) = u.query() {
                r.push('?');
                r.push_str(q);
            }
            if let Some(f) = u.fragment() {
                r.push('#');
                r.push_str(f);
            }
            r
        }
        _ => loc.to_string(),
    }
}

/// Inserta `etiqueta` en un HTML: tras la apertura de `<head>`; si no hay, antes del primer `<script`;
/// si tampoco, al inicio (después de un `<!doctype>` si lo hay). Va antes de cualquier script de la página.
pub fn inyectar_picker(html: &str, etiqueta: &str) -> String {
    let bajo = html.to_ascii_lowercase(); // mismos offsets que `html`
    let mut desde = 0;
    while let Some(i) = bajo[desde..].find("<head") {
        let ini = desde + i;
        let sig = bajo.as_bytes().get(ini + 5).copied();
        if matches!(sig, Some(b'>') | Some(b' ') | Some(b'\t') | Some(b'\n') | Some(b'\r') | Some(b'/'))
            && let Some(f) = bajo[ini..].find('>') {
                let pos = ini + f + 1;
                return format!("{}{etiqueta}{}", &html[..pos], &html[pos..]);
            }
        desde = ini + 5;
    }
    if let Some(i) = bajo.find("<script") {
        return format!("{}{etiqueta}{}", &html[..i], &html[i..]);
    }
    let pos = if bajo.trim_start().starts_with("<!doctype") { bajo.find('>').map_or(0, |f| f + 1) } else { 0 };
    format!("{}{etiqueta}{}", &html[..pos], &html[pos..])
}

const SALTO_A_SALTO: [&str; 8] = ["connection", "keep-alive", "proxy-authenticate", "proxy-authorization", "te", "trailer", "transfer-encoding", "upgrade"];

/// Cabeceras de la petición hacia el dev server: sin hop-by-hop, `Accept-Encoding: identity` (para poder inyectar
/// sin descomprimir) y `Host`/`Origin`/`Referer` apuntando al dev server real.
pub fn cabeceras_peticion(h: &HeaderMap, upstream: &Url, proxy_origen: &str) -> HeaderMap {
    let up_origen = upstream.origin().ascii_serialization();
    let mut out = HeaderMap::new();
    for (k, v) in h {
        let n = k.as_str();
        if SALTO_A_SALTO.contains(&n) || matches!(n, "host" | "accept-encoding" | "content-length") || n.starts_with("sec-websocket-") {
            continue;
        }
        if matches!(n, "origin" | "referer") {
            if let Ok(s) = v.to_str()
                && let Ok(nv) = HeaderValue::from_str(&s.replace(proxy_origen, &up_origen)) {
                    out.append(k.clone(), nv);
                }
            continue;
        }
        out.append(k.clone(), v.clone());
    }
    out.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("identity"));
    out
}

/// Limpia la respuesta del dev server para poder enmarcarla: sin hop-by-hop, sin `X-Frame-Options` y sin CSP
/// (SOLO en la vista previa). Reescribe `Location`.
pub fn limpiar_respuesta(h: &mut HeaderMap, upstream: &Url, proxy_origen: &str) {
    for n in SALTO_A_SALTO {
        h.remove(n);
    }
    for n in ["x-frame-options", "content-security-policy", "content-security-policy-report-only"] {
        h.remove(n);
    }
    if let Some(l) = h.get(header::LOCATION).and_then(|v| v.to_str().ok()).map(|l| reescribir_location(l, upstream, proxy_origen))
        && let Ok(v) = HeaderValue::from_str(&l) {
            h.insert(header::LOCATION, v);
        }
}

/// Script del picker con el origen de Lince fijado en una variable de cierre (la página no puede cambiarlo).
pub fn script_picker(lince_origen: &str) -> String {
    let origen = serde_json::to_string(lince_origen).unwrap_or_else(|_| "\"\"".into());
    format!("(function(PADRE){{\n{PICKER_JS}\n}})({origen});\n")
}

// ---------- servidor del proxy ----------

pub fn router(p: Arc<ProxyEstado>) -> Router {
    Router::new().fallback(manejar).with_state(p)
}

fn texto(codigo: StatusCode, t: impl Into<String>) -> Response {
    (codigo, t.into()).into_response()
}

fn pagina_espera(motivo: &str) -> Response {
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta http-equiv=refresh content=2><title>Lince</title>\
         <body style=\"font:14px system-ui;background:#0B0D0E;color:#8E999C;padding:24px\">\
         <p>Esperando al servidor de desarrollo…</p><p style=\"font:12px monospace\">{}</p>",
        motivo.replace('<', "&lt;")
    );
    let mut r = (StatusCode::BAD_GATEWAY, html).into_response();
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    r
}

async fn manejar(State(p): State<Arc<ProxyEstado>>, req: Request) -> Response {
    let host = req.headers().get(header::HOST).and_then(|h| h.to_str().ok()).unwrap_or("");
    if !host_permitido(host, p.puerto) {
        return texto(StatusCode::FORBIDDEN, "host no permitido");
    }
    if req.uri().path() == RUTA_PICKER {
        let mut r = script_picker(&p.lince_origen).into_response();
        r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/javascript; charset=utf-8"));
        r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        return r;
    }
    let es_ws = req.headers().get(header::UPGRADE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    if es_ws { websocket(p, req).await } else { http(p, req).await }
}

async fn http(p: Arc<ProxyEstado>, req: Request) -> Response {
    let (partes, cuerpo) = req.into_parts();
    let Ok(bytes) = axum::body::to_bytes(cuerpo, MAX_CUERPO).await else { return texto(StatusCode::PAYLOAD_TOO_LARGE, "cuerpo demasiado grande") };
    let destino = p.destino();
    let proxy_origen = format!("http://127.0.0.1:{}", p.puerto);
    let mut url = destino.clone();
    url.set_path(partes.uri.path());
    url.set_query(partes.uri.query());
    let resp = match p.cliente.request(partes.method.clone(), url).headers(cabeceras_peticion(&partes.headers, &destino, &proxy_origen)).body(bytes).send().await {
        Ok(r) => r,
        Err(e) => return pagina_espera(&e.to_string()),
    };
    let estado = resp.status();
    let mut cab = resp.headers().clone();
    limpiar_respuesta(&mut cab, &destino, &proxy_origen);
    let es_html = cab.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.to_ascii_lowercase().starts_with("text/html"));
    let comprimida = cab.get(header::CONTENT_ENCODING).is_some_and(|v| v != "identity");
    let cuerpo = if es_html && !comprimida {
        let Ok(b) = resp.bytes().await else { return pagina_espera("el dev server cortó la respuesta") };
        cab.remove(header::CONTENT_LENGTH);
        match String::from_utf8(b.to_vec()) {
            Ok(h) => Body::from(inyectar_picker(&h, &format!("<script src=\"{RUTA_PICKER}\"></script>"))),
            Err(_) => Body::from(b), // no es UTF-8: se deja pasar sin tocar
        }
    } else {
        Body::from_stream(resp.bytes_stream())
    };
    let mut r = Response::new(cuerpo);
    *r.status_mut() = estado;
    *r.headers_mut() = cab;
    r
}

async fn websocket(p: Arc<ProxyEstado>, req: Request) -> Response {
    let (mut partes, _) = req.into_parts();
    let ofrecidos = partes.headers.get(header::SEC_WEBSOCKET_PROTOCOL).and_then(|v| v.to_str().ok()).map(str::to_string);
    let ruta = partes.uri.path_and_query().map_or("/".to_string(), |x| x.to_string());
    let destino = p.destino();
    let host = destino.host_str().unwrap_or("127.0.0.1");
    let host = if host.contains(':') { format!("[{host}]") } else { host.to_string() };
    let url_ws = format!("ws://{host}:{}{ruta}", destino.port_or_known_default().unwrap_or(80));
    let mut pet = match url_ws.into_client_request() {
        Ok(r) => r,
        Err(e) => return texto(StatusCode::BAD_GATEWAY, e.to_string()),
    };
    let up_origen = destino.origin().ascii_serialization();
    if let Ok(v) = HeaderValue::from_str(&up_origen) {
        pet.headers_mut().insert(header::ORIGIN, v);
    }
    if let Some(v) = ofrecidos.as_deref().and_then(|s| HeaderValue::from_str(s).ok()) {
        pet.headers_mut().insert(header::SEC_WEBSOCKET_PROTOCOL, v);
    }
    if let Some(v) = partes.headers.get(header::COOKIE) {
        pet.headers_mut().insert(header::COOKIE, v.clone());
    }
    // Se conecta al dev server ANTES de aceptar al navegador: así se copia el subprotocolo que el servidor eligió.
    let (up, resp_up) = match tokio_tungstenite::connect_async(pet).await {
        Ok(x) => x,
        Err(e) => return texto(StatusCode::BAD_GATEWAY, format!("el dev server rechazó el WebSocket: {e}")),
    };
    let elegido = resp_up.headers().get(HeaderName::from_static("sec-websocket-protocol")).and_then(|v| v.to_str().ok()).map(str::to_string);
    let up_ws = match WebSocketUpgrade::from_request_parts(&mut partes, &()).await {
        Ok(u) => u,
        Err(e) => return e.into_response(),
    };
    let up_ws = match elegido {
        Some(pr) => up_ws.protocols([pr]),
        None => up_ws,
    };
    up_ws.on_upgrade(move |socket| puente(socket, up, p))
}

type Upstream = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn puente(cliente: WebSocket, up: Upstream, p: Arc<ProxyEstado>) {
    let (mut c_tx, mut c_rx) = cliente.split();
    let (mut u_tx, mut u_rx) = up.split();
    let hacia_up = async {
        while let Some(Ok(m)) = c_rx.next().await {
            let t = match m {
                MsgAxum::Text(t) => tungstenite::Message::text(t.as_str()),
                MsgAxum::Binary(b) => tungstenite::Message::binary(b.to_vec()),
                MsgAxum::Close(_) => break,
                MsgAxum::Ping(_) | MsgAxum::Pong(_) => continue,
            };
            if u_tx.send(t).await.is_err() {
                break;
            }
        }
    };
    let hacia_cliente = async {
        while let Some(Ok(m)) = u_rx.next().await {
            p.ws_ts.store(ahora_ms(), Ordering::Relaxed);
            let t = match m {
                tungstenite::Message::Text(t) => MsgAxum::Text(t.as_str().into()),
                tungstenite::Message::Binary(b) => MsgAxum::Binary(b.to_vec().into()),
                tungstenite::Message::Close(_) => break,
                _ => continue,
            };
            if c_tx.send(t).await.is_err() {
                break;
            }
        }
    };
    tokio::select! { _ = hacia_up => {}, _ = hacia_cliente => {} }
}

#[cfg(test)]
#[path = "preview_tests.rs"]
mod tests;
