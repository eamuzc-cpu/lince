//! Rutas del acceso móvil (Configuración → App móvil), emparejamiento y vigilancia de Tailscale.
use crate::{
    Compartido,
    remoto::{ClienteRemoto, Remoto, cookie_de},
    tailscale::{Diagnostico, Serve},
};
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::Digest;
use std::{
    sync::{Arc, OnceLock, PoisonError},
    time::{Duration, Instant},
};

const EMPAREJAR_HTML: &str = include_str!("../ui/movil/emparejar.html");

/// Para «quitar serve al cerrar» (`process::exit` no corre destructores).
static AL_SALIR: OnceLock<(Arc<Remoto>, u16)> = OnceLock::new();

fn err(c: StatusCode, m: impl Into<String>) -> Response {
    (c, m.into()).into_response()
}

/// Revisa Tailscale (y con `actuar`, lo enciende y publica Lince en la tailnet), prueba el HTTPS y guarda el resultado.
pub async fn revisar(remoto: &Remoto, puerto: u16, actuar: bool) -> Diagnostico {
    let mut d = remoto.cli.revisar(puerto, actuar).await;
    if d.serve == Serve::Activo && d.certificados && remoto.activo() {
        // El Host de la puerta se compara con este nombre: hay que publicarlo antes de probarlo.
        remoto.diag.lock().unwrap_or_else(PoisonError::into_inner).dns = d.dns.clone();
        let t = Instant::now();
        let r = match reqwest::Client::builder().timeout(Duration::from_secs(6)).build() {
            Ok(c) => c.get(format!("https://{}/movil/ping", d.dns)).send().await.and_then(|r| r.error_for_status()),
            Err(e) => Err(e),
        };
        match r {
            Ok(_) => (d.https_ok, d.latencia_ms) = (true, Some(t.elapsed().as_millis() as u64)),
            Err(e) => d.error = format!("HTTPS no respondió (el certificado puede tardar un minuto la primera vez): {e}"),
        }
    }
    *remoto.diag.lock().unwrap_or_else(PoisonError::into_inner) = d.clone();
    d
}

/// Al arrancar Lince: con el acceso móvil activado, Tailscale arriba y serve puesto. Después solo se observa
/// (si el usuario apaga Tailscale a mano, Lince no se lo vuelve a encender).
pub fn iniciar(est: Compartido) {
    let puerto = est.cfg.servidor.puerto;
    let _ = AL_SALIR.set((est.remoto.clone(), puerto));
    tokio::spawn(async move {
        let d = revisar(&est.remoto, puerto, est.remoto.activo()).await;
        if est.remoto.activo() {
            crate::registro(&format!("acceso móvil: tailscale {} · serve {:?} · {}", d.backend, d.serve, d.error));
        }
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            if est.remoto.activo() {
                revisar(&est.remoto, puerto, false).await;
            }
        }
    });
}

/// Cerrar Lince no apaga Tailscale ni quita el serve, salvo que el usuario lo haya pedido.
pub fn al_salir() {
    let Some((remoto, puerto)) = AL_SALIR.get() else { return };
    if !remoto.datos().quitar_serve_al_cerrar || !remoto.activo() {
        return;
    }
    let (remoto, puerto) = (remoto.clone(), *puerto);
    // En un hilo con su propio runtime: `salir` puede llamarse desde dentro de tokio.
    let h = std::thread::spawn(move || {
        if let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build()
            && let Err(e) = rt.block_on(remoto.cli.quitar_serve(puerto))
        {
            crate::registro(&format!("no se pudo quitar el serve al cerrar: {e}"));
        }
    });
    let _ = h.join();
}

fn vista(est: &Compartido) -> Value {
    let d = est.remoto.datos();
    let diag = est.remoto.diag.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let dispositivos: Vec<Value> = d.dispositivos.iter().map(|x| json!({"id": x.id, "nombre": x.nombre, "modelo": x.modelo, "creado": x.creado, "visto": x.visto, "editar": x.editar})).collect();
    json!({"activo": d.activo, "quitar_serve_al_cerrar": d.quitar_serve_al_cerrar, "leer_notas": !d.bloquear_notas, "tailscale": diag, "dispositivos": dispositivos})
}

pub async fn estado(State(est): State<Compartido>) -> Json<Value> {
    Json(vista(&est))
}

#[derive(Deserialize)]
pub struct Ajustes {
    activo: Option<bool>,
    quitar_serve_al_cerrar: Option<bool>,
    leer_notas: Option<bool>,
}

pub async fn ajustes(State(est): State<Compartido>, Json(a): Json<Ajustes>) -> Response {
    let antes = est.remoto.datos();
    let activo = a.activo.unwrap_or(antes.activo);
    if let Err(e) = est.remoto.ajustar(activo, a.quitar_serve_al_cerrar.unwrap_or(antes.quitar_serve_al_cerrar)) {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    if let Some(permitir) = a.leer_notas
        && let Err(e) = est.remoto.permitir_notas(permitir)
    {
        return err(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    if activo != antes.activo {
        let puerto = est.cfg.servidor.puerto;
        if !activo && let Err(e) = est.remoto.cli.quitar_serve(puerto).await {
            crate::registro(&format!("no se pudo quitar el serve: {e}"));
        }
        revisar(&est.remoto, puerto, activo).await;
    }
    Json(vista(&est)).into_response()
}

pub async fn diagnostico(State(est): State<Compartido>) -> Json<Value> {
    revisar(&est.remoto, est.cfg.servidor.puerto, est.remoto.activo()).await;
    Json(vista(&est))
}

fn svg_qr(texto: &str) -> Result<String, String> {
    use qrcode::{QrCode, render::svg};
    let qr = QrCode::new(texto).map_err(|e| e.to_string())?;
    Ok(qr.render::<svg::Color>().min_dimensions(240, 240).build())
}

/// «Vincular dispositivo»: un código de un solo uso (2 min) dentro de un QR hecho aquí mismo.
pub async fn vincular(State(est): State<Compartido>) -> Response {
    if !est.remoto.activo() {
        return err(StatusCode::CONFLICT, "activa primero el acceso móvil");
    }
    let diag = est.remoto.diag.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if diag.dns.is_empty() {
        return err(StatusCode::CONFLICT, "no sé el nombre de este PC en Tailscale: inicia sesión y pulsa «Diagnosticar»");
    }
    let codigo = match est.remoto.nuevo_codigo() {
        Ok(c) => c,
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, e),
    };
    let url = format!("https://{}/movil/emparejar?c={codigo}", diag.dns);
    match svg_qr(&url) {
        Ok(svg) => {
            let aviso = if diag.https_ok { "" } else { "El HTTPS de este PC aún no responde: revisa el diagnóstico antes de escanear." };
            Json(json!({"url": url, "svg": svg, "expira_s": 120, "aviso": aviso})).into_response()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[derive(Deserialize)]
pub struct Permitir {
    permitir: bool,
}

pub async fn permitir_edicion(State(est): State<Compartido>, Path(id): Path<String>, Json(p): Json<Permitir>) -> Response {
    match est.remoto.permitir_edicion(&id, p.permitir) {
        Ok(true) => Json(vista(&est)).into_response(),
        Ok(false) => err(StatusCode::NOT_FOUND, "dispositivo desconocido"),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

pub async fn revocar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    match est.remoto.revocar(&id) {
        Ok(true) => Json(vista(&est)).into_response(),
        Ok(false) => err(StatusCode::NOT_FOUND, "dispositivo desconocido"),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// Abre el navegador en la página de inicio de sesión de Tailscale (solo al pulsar).
pub async fn tailscale_login(State(est): State<Compartido>) -> Response {
    match est.remoto.cli.url_de_inicio().await {
        Ok(url) => match std::process::Command::new("explorer.exe").arg(&url).spawn() {
            Ok(_) => Json(json!({"url": url})).into_response(),
            Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("no se pudo abrir el navegador: {e}")),
        },
        Err(e) => err(StatusCode::BAD_GATEWAY, e),
    }
}

// ---------- lo que se ve desde el teléfono ----------

/// El dispositivo que pregunta. En local no hay ninguno: 404.
pub async fn yo(State(est): State<Compartido>, remoto: Option<Extension<ClienteRemoto>>) -> Response {
    let Some(Extension(c)) = remoto else { return StatusCode::NOT_FOUND.into_response() };
    match est.remoto.datos().dispositivos.into_iter().find(|d| d.id == c.0) {
        Some(d) => Json(json!({"nombre": d.nombre, "modelo": d.modelo, "creado": d.creado, "editar": d.editar})).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// «Desvincular» desde el teléfono: solo puede borrarse a sí mismo.
pub async fn desvincularme(State(est): State<Compartido>, remoto: Option<Extension<ClienteRemoto>>) -> Response {
    let Some(Extension(c)) = remoto else { return StatusCode::NOT_FOUND.into_response() };
    match est.remoto.revocar(&c.0) {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

pub async fn ping() -> Json<Value> {
    Json(json!({"lince": true}))
}

const PAQUETE_APP: &str = "cl.lince.movil";

/// «AA:BB:…» (32 bytes) en mayúsculas, o `None` si el texto no es una huella SHA-256 de certificado.
pub fn huella_valida(texto: &str) -> Option<String> {
    let t = texto.trim().to_ascii_uppercase();
    let partes: Vec<&str> = t.split(':').collect();
    (partes.len() == 32 && partes.iter().all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()))).then_some(t)
}

/// `assetlinks.json` de Android App Links: dice que la app `cl.lince.movil` firmada con `huella` puede abrir los enlaces de
/// este dominio. Sin huella (aún no se construyó el APK) la lista va vacía: no verifica nada.
pub fn assetlinks(huella: Option<&str>) -> Value {
    match huella.and_then(huella_valida) {
        Some(h) => json!([{"relation": ["delegate_permission/common.handle_all_urls"], "target": {"namespace": "android_app", "package_name": PAQUETE_APP, "sha256_cert_fingerprints": [h]}}]),
        None => json!([]),
    }
}

/// Pública y sin datos del usuario: solo la huella PÚBLICA del certificado, que `construir-apk.ps1` deja en `movil-app/dist/huella.txt`.
pub async fn assetlinks_json(State(est): State<Compartido>) -> Json<Value> {
    let texto = std::fs::read_to_string(est.orq.join("movil-app").join("dist").join("huella.txt")).ok();
    Json(assetlinks(texto.as_deref()))
}

pub async fn emparejar_pagina() -> Html<&'static str> {
    Html(EMPAREJAR_HTML)
}

#[derive(Deserialize)]
pub struct Canje {
    codigo: String,
    #[serde(default)]
    nombre: String,
    #[serde(default)]
    modelo: String,
}

/// Canjea el código del QR. El token solo viaja en la cookie `HttpOnly`: la página no lo ve.
pub async fn canjear(remoto: &Remoto, c: Canje) -> Response {
    if remoto.bloqueado() {
        return err(StatusCode::TOO_MANY_REQUESTS, "demasiados intentos: espera un minuto y genera otro QR en el PC");
    }
    match remoto.canjear(&c.codigo, &c.nombre, &c.modelo) {
        Some(token) => (StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie_de(&token))]).into_response(),
        None => err(StatusCode::GONE, "el código ya se usó o venció: genera otro QR en el PC"),
    }
}

pub async fn emparejar(State(est): State<Compartido>, Json(c): Json<Canje>) -> Response {
    canjear(&est.remoto, c).await
}

// ---------- la interfaz (embebida: nunca se lee un archivo pedido por la URL) ----------

fn fijo(tipo: &'static str, cuerpo: &'static [u8]) -> Response {
    ([(header::CONTENT_TYPE, tipo)], cuerpo).into_response()
}
const JS: &str = "text/javascript; charset=utf-8";

const INDEX_HTML: &str = include_str!("../ui/movil/index.html");

fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = c.iter().fold(0u32, |a, &x| a << 8 | u32::from(x)) << (8 * (3 - c.len()));
        for i in 0..=c.len() {
            s.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
        s.extend(std::iter::repeat_n('=', 3 - c.len()));
    }
    s
}

/// Política de `/movil`: solo lo propio. El único script en línea es el mapa de importaciones, que entra por su hash;
/// los estilos van en `movil.css` y el JS los pone con `element.style` (permitido), nunca con `style=""`.
pub fn csp_movil(html: &str) -> String {
    let hash = html
        .split_once("<script type=\"importmap\">")
        .and_then(|(_, resto)| resto.split_once("</script>"))
        .map(|(cuerpo, _)| format!(" 'sha256-{}'", base64(&sha2::Sha256::digest(cuerpo.as_bytes()))))
        .unwrap_or_default();
    format!(
        "default-src 'none'; script-src 'self'{hash}; style-src 'self'; img-src 'self' data: blob:; font-src 'self'; connect-src 'self'; frame-src 'self'; \
         manifest-src 'self'; worker-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    )
}

pub async fn pagina() -> Response {
    ([(header::CONTENT_SECURITY_POLICY, csp_movil(INDEX_HTML)), (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string())], Html(INDEX_HTML)).into_response()
}

pub async fn archivo(Path(archivo): Path<String>) -> Response {
    match archivo.as_str() {
        "movil.js" => fijo(JS, include_bytes!("../ui/movil/movil.js")),
        "escena.js" => fijo(JS, include_bytes!("../ui/movil/escena.js")),
        "cerebros.js" => fijo(JS, include_bytes!("../ui/movil/cerebros.js")),
        "ajustes.js" => fijo(JS, include_bytes!("../ui/movil/ajustes.js")),
        "codigo.js" => fijo(JS, include_bytes!("../ui/movil/codigo.js")),
        "agentes.js" => fijo(JS, include_bytes!("../ui/movil/agentes.js")),
        "hub.js" => fijo(JS, include_bytes!("../ui/hub.js")),
        "movil.css" => fijo("text/css; charset=utf-8", include_bytes!("../ui/movil/movil.css")),
        // El alcance incluye `/movil` sin barra final.
        "sw.js" => ([(header::CONTENT_TYPE, JS), (header::HeaderName::from_static("service-worker-allowed"), "/movil")], include_str!("../ui/movil/sw.js")).into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn manifest() -> Response {
    fijo("application/manifest+json", include_bytes!("../ui/movil/manifest.webmanifest"))
}
pub async fn icono_192() -> Response {
    fijo("image/png", include_bytes!("../assets/icon-192.png"))
}
pub async fn icono_512() -> Response {
    fijo("image/png", include_bytes!("../assets/icon-512.png"))
}
#[cfg(test)]
#[path = "apimovil_tests.rs"]
mod tests;
