//! Visor del teléfono: ver cómo va quedando una página (HTML, imagen o video) de la sesión.
//! El teléfono pide un permiso (`POST /api/movil/vista/{id}`, con su token de dispositivo) y carga
//! `/movil/vista/<permiso>/<ruta>` en un iframe. Esa ruta es pública (sin cookie: la página vive en un origen opaco),
//! así que el permiso la protege: aleatorio, de un dispositivo vigente, de UNA sesión y con vencimiento.
//! La respuesta lleva `CSP: sandbox` sin `allow-same-origin`: el JS del proyecto no puede leer la página de Lince,
//! ni su puente nativo, ni llamar a la API con la cookie del teléfono.
use crate::{
    Compartido,
    remoto::{ClienteRemoto, aleatorio},
    vista::{self, ErrRuta},
};
use axum::{
    Extension, Json,
    extract::{Path, Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// Una hora de vida: alcanza para revisar una página y se renueva sola al volver a abrirla.
const VIDA: Duration = Duration::from_secs(3600);
/// HTML y CSS se reescriben en memoria (rutas absolutas): más grande que esto se sirve tal cual.
const MAX_REESCRIBIR: u64 = 4 << 20;
pub const POLITICA: &str = "sandbox allow-scripts allow-forms allow-modals; frame-ancestors 'self'";

struct Permiso {
    carpeta: PathBuf,
    orq: PathBuf,
    /// Carpeta (relativa, con `/`) del HTML abierto: la raíz de sus enlaces absolutos (`/estilos.css`).
    sitio: String,
    dispositivo: String,
    vence: Instant,
}

static PERMISOS: Mutex<Option<HashMap<String, Permiso>>> = Mutex::new(None);

#[derive(Deserialize)]
pub struct Pedido {
    ruta: String,
}

/// El teléfono pide ver algo de la sesión: se valida igual que en el PC y se entrega una URL con permiso.
pub async fn pedir(State(est): State<Compartido>, Path(id): Path<String>, remoto: Option<Extension<ClienteRemoto>>, Json(p): Json<Pedido>) -> Response {
    let Some(ses) = est.sesion(&id) else { return (StatusCode::NOT_FOUND, "sesión desconocida").into_response() };
    let (real, rel) = match vista::validar(&est, &ses, &p.ruta) {
        Ok(v) => v,
        Err(e) => return (e.codigo(), e.mensaje().to_string()).into_response(),
    };
    let tipo = vista::tipo_de(&real);
    if !matches!(tipo, "html" | "imagen" | "video") {
        return (StatusCode::UNSUPPORTED_MEDIA_TYPE, "El visor muestra páginas HTML, imágenes y videos.").into_response();
    }
    let Ok(clave) = aleatorio(24) else { return (StatusCode::INTERNAL_SERVER_ERROR, "sin azar").into_response() };
    let sitio = rel.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
    let dispositivo = remoto.map(|Extension(c)| c.0).unwrap_or_default(); // vacío: desde el propio PC
    let ahora = Instant::now();
    {
        let mut g = PERMISOS.lock().unwrap_or_else(PoisonError::into_inner);
        let m = g.get_or_insert_with(HashMap::new);
        m.retain(|_, x| x.vence > ahora);
        m.insert(clave.clone(), Permiso { carpeta: ses.carpeta.clone(), orq: est.orq.clone(), sitio, dispositivo, vence: ahora + VIDA });
    }
    let url = format!("/movil/vista/{clave}/{}", rel.split('/').map(|s| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20")).collect::<Vec<_>>().join("/"));
    Json(json!({"url": url, "tipo": tipo, "ruta": rel})).into_response()
}

fn no(c: StatusCode, t: &'static str) -> Response {
    (c, [(header::CONTENT_SECURITY_POLICY, POLITICA)], t).into_response()
}

/// `/movil/vista/{permiso}/{*ruta}`: sirve el archivo con el permiso; las rutas absolutas del HTML ya vienen reescritas.
pub async fn servir(State(est): State<Compartido>, Path((permiso, ruta)): Path<(String, String)>, req: Request) -> Response {
    if !matches!(*req.method(), Method::GET | Method::HEAD) {
        return no(StatusCode::METHOD_NOT_ALLOWED, "solo GET");
    }
    let (carpeta, orq, dispositivo) = {
        let g = PERMISOS.lock().unwrap_or_else(PoisonError::into_inner);
        match g.as_ref().and_then(|m| m.get(&permiso)).filter(|x| x.vence > Instant::now()) {
            Some(x) => (x.carpeta.clone(), x.orq.clone(), x.dispositivo.clone()),
            None => return no(StatusCode::NOT_FOUND, "Este visor venció: vuelve a abrir la página desde Lince."),
        }
    };
    if !dispositivo.is_empty() && !est.remoto.vigente(&dispositivo) {
        return no(StatusCode::NOT_FOUND, "Este teléfono ya no está vinculado.");
    }
    // axum ya decodificó `%XX` en `ruta`.
    let Ok(mut segs) = vista::segmentos(&ruta) else { return no(StatusCode::FORBIDDEN, "ruta no válida") };
    let mut real = match vista::resolver(&carpeta, &orq, &segs) {
        Ok(r) => r,
        // URLs limpias de los sitios (`/precios` → `precios.html`).
        Err(ErrRuta::NoExiste) if segs.last().is_some_and(|s| !s.contains('.')) => {
            if let Some(u) = segs.last_mut() {
                u.push_str(".html");
            }
            match vista::resolver(&carpeta, &orq, &segs) {
                Ok(r) => r,
                Err(_) => return no(StatusCode::NOT_FOUND, "no existe"),
            }
        }
        Err(ErrRuta::NoExiste) => return no(StatusCode::NOT_FOUND, "no existe"),
        Err(_) => return no(StatusCode::FORBIDDEN, "fuera de la sesión"),
    };
    if real.is_dir() {
        segs.push("index.html".into());
        real = match vista::resolver(&carpeta, &orq, &segs) {
            Ok(r) if r.is_file() => r,
            _ => return no(StatusCode::NOT_FOUND, "carpeta sin index.html"),
        };
    }
    let ct = vista::content_type(&real);
    let mut r = if (ct.starts_with("text/html") || ct.starts_with("text/css")) && std::fs::metadata(&real).is_ok_and(|m| m.len() <= MAX_REESCRIBIR) {
        let sitio = PERMISOS.lock().unwrap_or_else(PoisonError::into_inner).as_ref().and_then(|m| m.get(&permiso)).map(|x| x.sitio.clone()).unwrap_or_default();
        let base = if sitio.is_empty() { format!("/movil/vista/{permiso}/") } else { format!("/movil/vista/{permiso}/{sitio}/") };
        match tokio::fs::read_to_string(&real).await {
            Ok(t) => ([(header::CONTENT_TYPE, ct)], absolutas(&t, &base)).into_response(),
            Err(_) => vista::servir(&real, ct, None).await,
        }
    } else {
        vista::servir(&real, ct, req.headers().get(header::RANGE).and_then(|v| v.to_str().ok())).await
    };
    let h = r.headers_mut();
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(POLITICA));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    r
}

/// `href="/x"`, `src="/x"`, `action="/x"` y `url(/x)` apuntan a la raíz del sitio (`base`), no a la de Lince.
/// shortcut: solo HTML y CSS; un `fetch('/x')` del JS del proyecto sigue yendo a la raíz de Lince (falla). Para apps
/// con rutas en el JS, un origen propio para la vista (otro puerto de `tailscale serve`).
pub fn absolutas(texto: &str, base: &str) -> String {
    let mut s = texto.to_string();
    for a in ["href=\"/", "src=\"/", "action=\"/", "href='/", "src='/", "action='/", "url(/", "url(\"/", "url('/", "srcset=\"/"] {
        let nuevo = format!("{}{}", &a[..a.len() - 1], base);
        let mut out = String::with_capacity(s.len());
        let mut resto = s.as_str();
        while let Some(i) = resto.find(a) {
            let tras = &resto[i + a.len()..];
            out.push_str(&resto[..i]);
            // `//cdn…` es otro sitio: se deja.
            if tras.starts_with('/') { out.push_str(a) } else { out.push_str(&nuevo) }
            resto = tras;
        }
        out.push_str(resto);
        s = out;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reescribe_solo_las_rutas_absolutas_del_sitio() {
        let b = "/movil/vista/k/web/";
        assert_eq!(absolutas(r#"<link href="/estilos.css"><a href="/precios">"#, b), r#"<link href="/movil/vista/k/web/estilos.css"><a href="/movil/vista/k/web/precios">"#);
        assert_eq!(absolutas(r#"<script src="//cdn.x/a.js"></script><img src="logo.png">"#, b), r#"<script src="//cdn.x/a.js"></script><img src="logo.png">"#);
        assert_eq!(absolutas("a{background:url(/img/f.webp)}", b), "a{background:url(/movil/vista/k/web/img/f.webp)}");
        assert_eq!(absolutas("<a href='/'>", b), "<a href='/movil/vista/k/web/'>");
    }

    #[test]
    fn la_pagina_queda_en_un_origen_opaco() {
        assert!(POLITICA.starts_with("sandbox "));
        for prohibido in ["allow-same-origin", "allow-top-navigation", "allow-popups"] {
            assert!(!POLITICA.contains(prohibido), "{prohibido}");
        }
    }
}
