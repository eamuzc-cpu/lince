//! Rutas de v10: checkpoints (y, más abajo, tests, gasto y memoria).
use crate::{Compartido, checkpoint, gasto, git, memoria::{self, unix_secs}, permisos, pruebas, remoto::ClienteRemoto, sesiones::Sesion};
use axum::{
    Extension, Json,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{Arc, PoisonError},
};

fn err(c: StatusCode, m: impl Into<String>) -> Response {
    (c, m.into()).into_response()
}

fn buscar(est: &Compartido, id: &str) -> Result<Arc<Sesion>, Response> {
    est.sesion(id).ok_or_else(|| err(StatusCode::NOT_FOUND, "sesión desconocida"))
}

fn ok<T: serde::Serialize>(r: Result<T, String>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

// ---------- archivos tocados ----------

pub async fn tocados(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    match buscar(&est, &id) {
        Ok(s) => Json(s.tocados.lock().unwrap_or_else(PoisonError::into_inner).clone()).into_response(),
        Err(r) => r,
    }
}

// ---------- memoria ----------

#[derive(Deserialize)]
pub struct HechoIn {
    texto: String,
    #[serde(flatten)]
    cambio: memoria::Cambio,
}

pub async fn memoria_hecho(State(est): State<Compartido>, Path(id): Path<String>, Json(h): Json<HechoIn>) -> Response {
    let s = match buscar(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    match s.memoria.cambiar(&h.texto, &h.cambio).await {
        Ok(true) => StatusCode::OK.into_response(),
        Ok(false) => err(StatusCode::CONFLICT, "ese hecho cambió o ya no existe (o el texto quedó vacío): recarga la memoria"),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

// ---------- gasto y presupuesto ----------

pub async fn gasto_informe(State(est): State<Compartido>) -> Response {
    let db = est.db.clone();
    let informe = tokio::task::spawn_blocking(move || gasto::informe(&db, unix_secs(), crate::cuentas::offset_local_s())).await;
    let informe = match informe {
        Ok(Ok(i)) => i,
        Ok(Err(e)) => return err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
        Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let nombres: BTreeMap<String, String> = est.lista().iter().map(|s| (s.id.clone(), s.nombre())).collect();
    Json(json!({"hoy": informe.hoy, "semana": informe.semana, "mes": informe.mes, "total": informe.total, "sesiones": nombres})).into_response()
}

pub async fn gasto_sesion(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    match buscar(&est, &id) {
        Ok(s) => Json(gasto::resumen(&est, &s)).into_response(),
        Err(r) => r,
    }
}

#[derive(Deserialize)]
pub struct PresupuestoIn {
    /// `null`: volver al de Configuración.
    propio: Option<gasto::Presupuesto>,
    /// Tope de cada tarea; sin él no se toca.
    #[serde(default)]
    tarea: Option<gasto::TopeTarea>,
}

pub async fn presupuesto(State(est): State<Compartido>, Path(id): Path<String>, Json(p): Json<PresupuestoIn>) -> Response {
    let s = match buscar(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    if p.propio.is_some_and(|x| !x.usd.is_finite() || x.usd < 0.0) {
        return err(StatusCode::BAD_REQUEST, "el presupuesto en USD no puede ser negativo");
    }
    {
        let mut c = s.gasto.lock().unwrap_or_else(PoisonError::into_inner);
        (c.propio, c.ampliado) = (p.propio, 0);
        c.tarea = p.tarea.unwrap_or(c.tarea);
    }
    est.persistir_sesiones().await;
    s.bus.emitir(json!({"t":"gasto","gasto":gasto::resumen(&est, &s)}));
    Json(gasto::resumen(&est, &s)).into_response()
}

#[derive(Deserialize)]
pub struct Decision {
    seguir: bool,
}

pub async fn presupuesto_decidir(State(est): State<Compartido>, Path(id): Path<String>, Json(d): Json<Decision>) -> Response {
    let s = match buscar(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let espera = s.pausa.lock().unwrap_or_else(PoisonError::into_inner).take();
    match espera.map(|tx| tx.send(d.seguir)) {
        Some(Ok(())) => StatusCode::OK.into_response(),
        _ => err(StatusCode::CONFLICT, "ya no hay órdenes esperando una decisión"),
    }
}

// ---------- tests ----------

#[derive(Deserialize, Default)]
pub struct IniciarTests {
    /// Clave del comando que el usuario acaba de aprobar en la UI.
    aprobar: Option<String>,
}

/// Botón ▶ Tests. Un comando nuevo o cambiado responde 428 con lo que se va a ejecutar (como la vista previa).
pub async fn tests_iniciar(State(est): State<Compartido>, Path(id): Path<String>, remoto: Option<Extension<ClienteRemoto>>, cuerpo: Option<Json<IniciarTests>>) -> Response {
    if remoto.is_some() && cuerpo.as_ref().is_some_and(|c| c.aprobar.is_some()) {
        return err(StatusCode::FORBIDDEN, "los comandos nuevos se aprueban en el PC");
    }
    let s = match buscar(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let Some(c) = pruebas::detectar(&s.carpeta) else {
        // 422 con sugerencias: la UI ofrece guardarlas (botón) en vez de mandar a editar un archivo a mano.
        let msg = "no se detectó cómo correr los tests: define tests = \"...\" en .lince/proyecto.toml";
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({"error": msg, "sugerencias": pruebas::sugerencias(&s.carpeta)}))).into_response();
    };
    if let Some((clave, pregunta)) = pruebas::pendiente(&est, &s, &c) {
        if cuerpo.and_then(|j| j.0.aprobar).as_deref() != Some(clave.as_str()) {
            return (StatusCode::PRECONDITION_REQUIRED, Json(pregunta)).into_response();
        }
        if let Err(e) = permisos::aprobar(&est.orq, &clave) {
            return err(StatusCode::INTERNAL_SERVER_ERROR, format!("no se pudo guardar la aprobación: {e}"));
        }
    }
    if s.tests.try_lock().is_err() {
        return err(StatusCode::CONFLICT, "ya hay una corrida de tests en esta sesión");
    }
    tokio::spawn(async move {
        pruebas::correr(&s, &c, &format!("t{}", unix_secs()), "usuario").await;
    });
    StatusCode::ACCEPTED.into_response()
}

#[derive(Deserialize)]
pub struct ComandoTests {
    tests: String,
}

/// Botón «Guardar» del aviso de tests sin configurar: escribe `tests = "…"` en `.lince/proyecto.toml` de la carpeta de la sesión.
pub async fn tests_comando(State(est): State<Compartido>, Path(id): Path<String>, Json(c): Json<ComandoTests>) -> Response {
    let s = match buscar(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    match pruebas::guardar_comando(&s.carpeta, &c.tests) {
        Ok(t) => Json(serde_json::json!({"tests": t})).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

pub async fn tests_cancelar(State(est): State<Compartido>, Path(id): Path<String>) -> StatusCode {
    let Ok(s) = buscar(&est, &id) else { return StatusCode::NOT_FOUND };
    s.tests_cancelar.notify_waiters();
    StatusCode::OK
}

// ---------- checkpoints ----------

pub async fn checkpoints(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let s = match buscar(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let repo = checkpoint::es_repo(&s.carpeta).await;
    let puntos = if repo { checkpoint::listar(&s.carpeta, &s.id).await } else { vec![] };
    Json(json!({"repo": repo, "puntos": puntos})).into_response()
}

/// «Activar checkpoints (git init)»: solo cuando el usuario lo pide y la carpeta no es ya un repo.
pub async fn checkpoints_activar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let s = match buscar(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    if checkpoint::es_repo(&s.carpeta).await {
        return Json(json!({})).into_response();
    }
    ok(git::git_env(&s.carpeta, &["init"], &[], 30).await.map(|_| json!({})))
}

#[derive(Deserialize)]
pub struct ModoQ {
    /// "deshacer" (lo de esa orden) o "hasta" (todo lo posterior).
    modo: String,
}

impl ModoQ {
    fn solo_orden(&self) -> bool {
        self.modo != "hasta"
    }
}

pub async fn checkpoint_plan(State(est): State<Compartido>, Path((id, n)): Path<(String, u64)>, Query(m): Query<ModoQ>) -> Response {
    let s = match buscar(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    ok(checkpoint::plan(&s.carpeta, &est.temporales(), &s.id, n, m.solo_orden()).await)
}

#[derive(Deserialize)]
pub struct ArchivoQ {
    ruta: Option<String>,
}

/// Diff de la orden `n` (lo que cambió mientras corría), entero o de un solo archivo.
pub async fn checkpoint_diff(State(est): State<Compartido>, Path((id, n)): Path<(String, u64)>, Query(q): Query<ArchivoQ>, remoto: Option<axum::Extension<crate::remoto::ClienteRemoto>>) -> Response {
    let s = match buscar(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let (antes, despues) = checkpoint::refs_de(&s.id, n);
    match checkpoint::diff_texto(&s.carpeta, &antes, &despues, false, q.ruta.as_deref()).await {
        Ok(d) => {
            let d = if remoto.is_some() { crate::movil_codigo::sin_claves(&d) } else { d };
            ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], crate::agente::recortar(&d, 400_000)).into_response()
        }
        Err(e) => err(StatusCode::BAD_REQUEST, e),
    }
}

pub async fn checkpoint_restaurar(State(est): State<Compartido>, Path((id, n)): Path<(String, u64)>, Json(m): Json<ModoQ>) -> Response {
    let s = match buscar(&est, &id) {
        Ok(s) => s,
        Err(r) => return r,
    };
    // Con un agente escribiendo, restaurar mezclaría su trabajo con el checkpoint.
    let Ok(_turno) = s.escritura.try_write() else { return err(StatusCode::CONFLICT, "hay un agente editando: espera a que termine o cancela la tarea") };
    let r = checkpoint::restaurar(&s.carpeta, &est.temporales(), &s.id, n, m.solo_orden()).await;
    if let Ok(x) = &r {
        s.bus.emitir(json!({"t":"restaurado","n":n,"restaurados":x.restaurados,"borrados":x.borrados}));
    }
    ok::<Value>(r.map(|x| json!(x)))
}
