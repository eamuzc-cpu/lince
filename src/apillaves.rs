//! API de «Llaves de API» (Configuración). La llave entra (PUT) pero nunca sale: las respuestas solo traen su origen y los
//! últimos 4 caracteres. Ninguna de estas rutas está en la lista del acceso remoto: desde el móvil responden 403.
use crate::{Compartido, llaves, saldos::Llave};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;

fn err(c: StatusCode, m: impl Into<String>) -> Response {
    (c, m.into()).into_response()
}

fn lista(est: &Compartido) -> Response {
    let cfg = est.config_fresca();
    let mut todos: Vec<crate::config::AgenteCfg> = std::iter::once(cfg.director.clone()).chain(cfg.agentes.iter().cloned()).collect();
    for m in &cfg.modelos {
        if !m.env_permitidas.is_empty() {
            todos.push(crate::config::AgenteCfg {
                id: format!("modelo:{}", m.id),
                nombre: m.nombre.clone(),
                env_permitidas: m.env_permitidas.clone(),
                ..Default::default()
            });
        }
    }
    Json(json!({"llaves": llaves::filas(llaves::dir().as_deref(), &todos), "cifrado": cfg!(windows)})).into_response()
}

pub async fn leer(State(est): State<Compartido>) -> Response {
    lista(&est)
}

// Sin `Debug`: lleva la llave tal como llegó.
#[derive(Deserialize)]
pub struct Nueva {
    valor: String,
}

/// Pega o cambia la llave de `nombre` (se crea la variable si no estaba en la lista).
pub async fn guardar(State(est): State<Compartido>, Path(nombre): Path<String>, Json(n): Json<Nueva>) -> Response {
    let Some(dir) = llaves::dir() else { return err(StatusCode::INTERNAL_SERVER_ERROR, "no hay carpeta de datos (LOCALAPPDATA): no se puede guardar") };
    match llaves::guardar(&dir, &nombre, &n.valor) {
        Ok(()) => lista(&est),
        Err(m) => err(StatusCode::BAD_REQUEST, m),
    }
}

/// Borra la llave guardada en Lince (la variable de Windows, si existe, no se toca y pasa a valer).
pub async fn borrar(State(est): State<Compartido>, Path(nombre): Path<String>) -> Response {
    let Some(dir) = llaves::dir() else { return err(StatusCode::INTERNAL_SERVER_ERROR, "no hay carpeta de datos (LOCALAPPDATA)") };
    match llaves::borrar(&dir, &nombre) {
        Ok(_) => lista(&est),
        Err(m) => err(StatusCode::INTERNAL_SERVER_ERROR, m),
    }
}

/// Prueba la llave que vale hoy (la de Lince o, si no, la de Windows) contra su proveedor.
pub async fn probar(Path(nombre): Path<String>) -> Response {
    let nombre = llaves::nombre_normal(&nombre);
    if !llaves::nombre_valido(&nombre) {
        return err(StatusCode::BAD_REQUEST, "nombre de variable no válido");
    }
    let llave: Llave = match llaves::valor(&nombre) {
        Some(l) => l,
        None => return err(StatusCode::NOT_FOUND, "no hay llave para esta variable: pégala primero"),
    };
    match llaves::probar(&nombre, &llave).await {
        Ok(p) => Json(p).into_response(),
        Err(m) => err(StatusCode::BAD_REQUEST, m),
    }
}
