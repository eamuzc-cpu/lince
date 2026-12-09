//! API de saldos: leer, refrescar, ajustes y cuentas de DeepSeek. Las llaves entran pero nunca salen:
//! la respuesta solo dice de dónde se toman.
use crate::{
    Compartido,
    cuentas::{self, AjustesSaldos, CuentaApi, DEEPSEEK},
    saldos::{self, Llave, Proveedor},
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};

const MAX_CUENTAS: usize = 8;

fn err(c: StatusCode, m: impl Into<String>) -> Response {
    (c, m.into()).into_response()
}

fn completo(est: &Compartido) -> Value {
    let d = est.cuentas.datos();
    let mut v = saldos::vista(est);
    v["ajustes"] = json!(d.saldos);
    v["deepseek"] = d.cuentas_deepseek().iter().map(|c| json!({"id": c.id, "nombre": c.nombre, "fuente": c.fuente, "referencia": c.referencia, "base": c.id == DEEPSEEK})).collect();
    v
}

pub async fn leer(State(est): State<Compartido>) -> Response {
    Json(completo(&est)).into_response()
}

pub async fn refrescar(State(est): State<Compartido>) -> Response {
    est.saldos.refrescar_todo();
    StatusCode::ACCEPTED.into_response()
}

/// Tras un cambio del usuario: consultar de nuevo y devolver cómo quedó.
fn cambiado(est: &Compartido) -> Response {
    est.saldos.refrescar_todo();
    saldos::publicar(est);
    Json(completo(est)).into_response()
}

pub async fn ajustes(State(est): State<Compartido>, Json(a): Json<AjustesSaldos>) -> Response {
    if let Err(m) = a.validar() {
        return err(StatusCode::BAD_REQUEST, m);
    }
    est.cuentas.mutar(|d| d.saldos = a);
    cambiado(&est)
}

// Sin `Debug`: lleva la llave tal como llegó.
#[derive(Deserialize)]
pub struct Nueva {
    nombre: String,
    /// La llave (se cifra con DPAPI) o, si va vacía, `variable`.
    #[serde(default)]
    llave: String,
    #[serde(default)]
    variable: String,
}

fn nombre_valido(n: &str) -> bool {
    !n.is_empty() && n.chars().count() <= 40
}

/// Nombre de variable de entorno aceptable.
fn variable_valida(v: &str) -> bool {
    !v.is_empty() && v.len() <= 64 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub async fn crear(State(est): State<Compartido>, Json(n): Json<Nueva>) -> Response {
    let nombre = n.nombre.trim().to_string();
    if !nombre_valido(&nombre) {
        return err(StatusCode::BAD_REQUEST, "nombre vacío o de más de 40 caracteres");
    }
    let variable = n.variable.trim();
    let llave = if n.llave.trim().is_empty() {
        if !variable_valida(variable) {
            return err(StatusCode::BAD_REQUEST, "falta la llave o el nombre de la variable de entorno");
        }
        None
    } else {
        match Llave::nueva(&n.llave) {
            Some(l) => Some(l),
            None => return err(StatusCode::BAD_REQUEST, "la llave tiene espacios o caracteres no válidos"),
        }
    };
    let cifrada = match &llave {
        Some(l) => match crate::dpapi::cifrar(l.secreto().as_bytes()) {
            Some(c) => Some(c),
            None => return err(StatusCode::INTERNAL_SERVER_ERROR, "Windows no pudo cifrar la llave: no se guardó"),
        },
        None => None,
    };
    let raiz = est.cuentas.raiz.clone();
    let r = est.cuentas.mutar(|d| {
        if d.cuentas_deepseek().len() >= MAX_CUENTAS {
            return Err(format!("máximo {MAX_CUENTAS} cuentas"));
        }
        let id = cuentas::id_desde_nombre(&nombre, &d.con_ids_ocupados());
        let fuente = match &cifrada {
            Some(c) => {
                let dir = raiz.join(&id);
                std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join("llave.bin"), c)).map_err(|e| format!("no se pudo guardar la llave cifrada: {e}"))?;
                "dpapi".to_string()
            }
            None => format!("env:{variable}"),
        };
        d.apis.push(CuentaApi { id, nombre, proveedor: Proveedor::Deepseek, fuente, referencia: None, max_visto: 0.0 });
        Ok(())
    });
    match r {
        Ok(()) => cambiado(&est),
        Err(m) => err(StatusCode::BAD_REQUEST, m),
    }
}

#[derive(Deserialize)]
pub struct Cambios {
    nombre: Option<String>,
    /// Monto de la última recarga; 0 = usar el mayor saldo visto.
    referencia: Option<f64>,
}

pub async fn actualizar(State(est): State<Compartido>, Path(id): Path<String>, Json(c): Json<Cambios>) -> Response {
    if c.nombre.as_deref().is_some_and(|n| !nombre_valido(n.trim())) {
        return err(StatusCode::BAD_REQUEST, "nombre vacío o de más de 40 caracteres");
    }
    if c.referencia.is_some_and(|r| !(0.0..=1_000_000.0).contains(&r)) {
        return err(StatusCode::BAD_REQUEST, "referencia: entre 0 y 1000000");
    }
    let r = est.cuentas.mutar(|d| {
        let x = d.cuenta_deepseek_mut(&id)?;
        if let Some(n) = &c.nombre {
            x.nombre = n.trim().to_string();
        }
        if let Some(r) = c.referencia {
            x.referencia = (r > 0.0).then_some(r);
        }
        Some(())
    });
    match r {
        Some(()) => cambiado(&est),
        None => err(StatusCode::NOT_FOUND, "cuenta desconocida"),
    }
}

pub async fn borrar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    if id == DEEPSEEK {
        return err(StatusCode::BAD_REQUEST, "la cuenta de opencode no se quita");
    }
    let quitada = est.cuentas.mutar(|d| d.apis.iter().position(|c| c.id == id).map(|i| d.apis.remove(i)));
    let Some(c) = quitada else { return err(StatusCode::NOT_FOUND, "cuenta desconocida") };
    if c.fuente == "dpapi" && cuentas::id_valido(&c.id) {
        let dir = est.cuentas.raiz.join(&c.id);
        if let Err(e) = tokio::fs::remove_file(dir.join("llave.bin")).await {
            crate::registro(&format!("no se pudo borrar la llave cifrada de {}: {e}", c.id));
        }
        // Solo si quedó vacía.
        let _ = tokio::fs::remove_dir(dir).await;
    }
    cambiado(&est)
}
