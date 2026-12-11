//! Rutas del lector RSVP, del monitor del sistema y de las páginas estáticas nuevas.
use crate::{Compartido, remoto::ClienteRemoto, rsvp};
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{
        Html, IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
};
use serde::Deserialize;
use serde_json::Value;
use std::{convert::Infallible, sync::atomic::Ordering};
use tokio_stream::{StreamExt, wrappers::BroadcastStream};

const RSVP_HTML: &str = include_str!("../ui/rsvp.html");
const CONFIG_JS: &str = include_str!("../ui/config.js");

pub async fn pagina_rsvp() -> Html<&'static str> {
    Html(RSVP_HTML)
}

pub async fn config_js() -> Response {
    ([(header::CONTENT_TYPE, HeaderValue::from_static("text/javascript; charset=utf-8"))], CONFIG_JS).into_response()
}

// ---------- ícono (rutas fijas, embebidas: nunca se lee un archivo pedido por la URL) ----------

fn fijo(tipo: &'static str, cuerpo: &'static [u8]) -> Response {
    ([(header::CONTENT_TYPE, HeaderValue::from_static(tipo))], cuerpo).into_response()
}

pub async fn cielo() -> Response {
    fijo("image/webp", include_bytes!("../assets/espacio/cielo.webp"))
}

pub async fn cielo_8k() -> Response {
    fijo("image/webp", include_bytes!("../assets/espacio/cielo-8k.webp"))
}

pub async fn favicon_svg() -> Response {
    fijo("image/svg+xml", include_bytes!("../assets/favicon.svg"))
}

pub async fn favicon_png() -> Response {
    fijo("image/png", include_bytes!("../assets/favicon-32x32.png"))
}

pub async fn favicon_ico() -> Response {
    fijo("image/x-icon", include_bytes!("../assets/favicon.ico"))
}

pub async fn logo_svg() -> Response {
    fijo("image/svg+xml", include_bytes!("../assets/logo.svg"))
}

// ---------- ventana ----------

/// Lo llama una segunda instancia. 404 si esta no tiene ventana propia.
pub async fn ventana_enfocar() -> StatusCode {
    if crate::principal::enviar(crate::principal::Orden::Enfocar) { StatusCode::OK } else { StatusCode::NOT_FOUND }
}

// ---------- RSVP ----------

pub async fn rsvp_eventos(State(est): State<Compartido>) -> Response {
    let atajo = est.prefs().rsvp.atajo;
    let rx = est.rsvp.tx.subscribe(); // primero se suscribe, luego se toma la foto: no se pierde nada
    let inicial = est.rsvp.repetir(&atajo);
    let flujo = tokio_stream::iter(inicial).chain(BroadcastStream::new(rx).filter_map(|r| r.ok())).map(|ev| Ok::<_, Infallible>(Event::default().data(ev.to_string())));
    Sse::new(flujo).keep_alive(KeepAlive::default()).into_response()
}

pub async fn rsvp_payload(State(est): State<Compartido>, Path(id): Path<u64>) -> Response {
    match est.rsvp.payload(id) {
        Some(p) => Json(p).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
pub struct AbrirRsvp {
    texto: Option<String>,
}

/// Abre el lector con un texto dado (la UI de Lince: «Probar» o su propio atajo si el global está ocupado).
pub async fn rsvp_abrir(State(est): State<Compartido>, Json(a): Json<AbrirRsvp>) -> StatusCode {
    rsvp::abrir(est, a.texto, None).await;
    StatusCode::ACCEPTED
}

pub async fn rsvp_cerrar(State(est): State<Compartido>) -> StatusCode {
    rsvp::cerrar_ventana(&est);
    StatusCode::OK
}

// ---------- Sistema ----------

struct Suscripcion {
    est: Compartido,
    detalle: bool,
}

impl Suscripcion {
    fn nueva(est: &Compartido, detalle: bool) -> Self {
        est.sistema.suscriptores.fetch_add(1, Ordering::Relaxed);
        if detalle {
            est.sistema.detalle.fetch_add(1, Ordering::Relaxed);
        }
        Self { est: est.clone(), detalle }
    }
}

impl Drop for Suscripcion {
    fn drop(&mut self) {
        self.est.sistema.suscriptores.fetch_sub(1, Ordering::Relaxed);
        if self.detalle {
            self.est.sistema.detalle.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

#[derive(Deserialize)]
pub struct SistemaQ {
    detalle: Option<u8>,
    /// Segundos mínimos entre muestras (el móvil en datos pide 5).
    cada: Option<u64>,
}

pub async fn sistema_eventos(State(est): State<Compartido>, Query(q): Query<SistemaQ>, remoto: Option<Extension<ClienteRemoto>>) -> Response {
    let sus = Suscripcion::nueva(&est, q.detalle == Some(1));
    let rx = est.sistema.tx.subscribe();
    let mut inicial: Vec<Value> = est.sistema.repetir();
    inicial.push(crate::saldos::vista(&est)); // los saldos viajan por este mismo SSE
    let (cada, mut ultima) = (std::time::Duration::from_secs(q.cada.unwrap_or(0).min(60)), None::<std::time::Instant>);
    let en_vivo = BroadcastStream::new(rx).filter_map(move |r| {
        let ev: Value = r.ok()?;
        if ev["t"] == "sistema" {
            // Con margen: el PC mide cada 2 s justos y no debe saltarse una de cada dos.
            if ultima.is_some_and(|u| u.elapsed() + std::time::Duration::from_millis(400) < cada) {
                return None;
            }
            ultima = Some(std::time::Instant::now());
        }
        Some(ev)
    });
    let flujo = tokio_stream::iter(inicial).chain(en_vivo).map_while(move |ev| {
        let _vivo = &sus; // la suscripción vive tanto como el flujo
        if remoto.as_ref().is_some_and(|r| !est.remoto.vigente(&r.0.0)) {
            return None; // revocado o acceso apagado
        }
        Some(Ok::<_, Infallible>(Event::default().data(ev.to_string())))
    });
    Sse::new(flujo).keep_alive(KeepAlive::default()).into_response()
}

/// Lo que midió la pantalla de carga (ms desde que empezó a cargar la página).
#[derive(serde::Deserialize)]
pub struct Medida {
    pintado: i64,
    listo: i64,
    motivo: String,
}

pub async fn ventana_medida(axum::Json(m): axum::Json<Medida>) -> StatusCode {
    crate::registro(&format!(
        "carga: primer pintado {} ms, listo {} ms ({}); {} ms desde que arrancó Lince",
        m.pintado,
        m.listo,
        crate::agente::recortar(&m.motivo, 60),
        crate::desde_el_arranque().as_millis()
    ));
    StatusCode::NO_CONTENT
}
