//! Los sistemas hijos vistos y dirigidos desde el teléfono: lista, ficha con su entrega y las pocas acciones permitidas.
//! Rutas propias (no `/api/sistemas`): devuelven solo lo que la app muestra, sin rutas absolutas ni definiciones, y la
//! acción pasa por la lista corta de `remoto::ACCIONES_SISTEMA`.
use crate::{
    Compartido, checkpoint,
    remoto::accion_sistema_permitida,
    secretos,
    sistemas::{Fase, Sistema},
    sistemas_run,
};
use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[cfg(test)]
#[path = "movil_sistemas_tests.rs"]
mod tests;

/// El estado corto que pinta la tarjeta (la fase completa tiene once valores).
pub fn estado(s: &Sistema) -> &'static str {
    match s.fase {
        Fase::Corriendo => "trabajando",
        Fase::Espera => "aprobacion",
        Fase::Pausado | Fase::Interrumpido => "pausado",
        Fase::Error => "error",
        Fase::Listo | Fase::Propuesto => "listo",
        Fase::Cumplido | Fase::Rechazado | Fase::Apagado | Fase::Archivado => "inactivo",
    }
}

fn limpio(t: &str, n: usize) -> String {
    secretos::redactar(&t.chars().take(n).collect::<String>()).into_owned()
}

/// Lo que ve la tarjeta de un sistema. Sin carpeta absoluta, definiciones ni rutas del PC.
pub fn resumen(s: &Sistema, escribe_ahora: bool, en_cola: bool) -> Value {
    json!({
        "id": s.id, "nombre": s.nombre, "rol": s.rol, "estado": estado(s), "fase": s.fase, "modelo": s.modelo, "motivo": limpio(&s.motivo, 200),
        "turnos": s.turnos, "tokens": s.tokens, "activo_ms": s.activo_ms,
        "presupuesto": s.presupuesto.as_ref().map(|p| json!({"turnos": p.turnos, "tokens": p.tokens, "minutos": p.minutos})),
        "escribe_ahora": escribe_ahora, "en_cola": en_cola, "permanente": s.permanente, "pos": s.pos, "importado": s.importado.is_some(),
        "equipo": s.equipo.iter().map(|x| json!({"id": x.id, "nombre": x.nombre, "rol": x.rol, "modelo": x.modelo, "detenido": s.detenidos.contains(&x.id)})).collect::<Vec<_>>(),
        "ultimo": s.bitacora.last().map(|b| limpio(b, 200)),
    })
}

pub async fn listar(State(est): State<Compartido>) -> Json<Value> {
    let v: Vec<Value> = est.sistemas.instantaneas().iter().filter(|(s, ..)| s.fase != Fase::Archivado).map(|(s, e, c)| resumen(s, *e, *c)).collect();
    Json(json!({"sistemas": v}))
}

/// La ficha: el resumen más la bitácora y, si entregó, qué cambió (por archivo, sin el diff) y la evidencia.
pub async fn ficha(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Some((s, escribe, cola)) = est.sistemas.instantanea(&id) else { return StatusCode::NOT_FOUND.into_response() };
    let mut j = resumen(&s, escribe, cola);
    j["bitacora"] = json!(s.bitacora.iter().rev().take(40).rev().map(|b| limpio(b, 300)).collect::<Vec<_>>());
    if let Some(e) = &s.entrega {
        let suyos: BTreeSet<&str> = s.archivos.iter().filter_map(|a| a.split_once(' ').map(|x| x.1)).collect();
        let mut archivos = vec![];
        if let Some(ultimo) = s.checkpoints.last().filter(|_| !s.base.is_empty()) {
            let fin = checkpoint::refs_de(&format!("s{}", s.id), *ultimo).1;
            for a in checkpoint::cambios(&s.contrato.carpeta, &s.base, &fin).await.unwrap_or_default() {
                if suyos.contains(a.ruta.as_str()) {
                    archivos.push(json!({"ruta": a.ruta, "estado": a.estado, "mas": a.mas, "menos": a.menos}));
                }
            }
        }
        j["entrega"] = json!({"resumen": limpio(&e.resumen, 1500), "archivos": archivos, "evidencia": limpio(&e.evidencia, 600), "con_evidencia": !e.evidencia.is_empty()});
    }
    // B6: los informes guardados, como en el PC (dentro de la ficha: no abre una ruta remota nueva). Los 15 más nuevos.
    let mut informes: Vec<(String, String)> = std::fs::read_dir(est.orq.join("memoria").join("entregas").join(&s.id))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            n.ends_with(".md").then(|| (n, std::fs::read_to_string(e.path()).unwrap_or_default()))
        })
        .collect();
    informes.sort_by(|a, b| b.0.cmp(&a.0));
    j["informes"] = json!(informes.into_iter().take(15).map(|(archivo, texto)| json!({"archivo": archivo, "texto": limpio(&texto, 12000)})).collect::<Vec<_>>());
    Json(j).into_response()
}

#[derive(Deserialize, Default)]
struct Cuerpo {
    #[serde(default)]
    confirmar: bool,
    #[serde(default)]
    tarea: String,
    /// Corrección de rumbo al reanudar.
    #[serde(default)]
    nota: String,
}

/// Pausar, reanudar, apagar, aprobar, rechazar o encargar una tarea. Aprobar y rechazar piden `{"confirmar": true}` (el segundo
/// toque de la app). De lo que el teléfono manda solo llegan a `sistemas_run` la tarea y la nota de rumbo: no puede pedir «revertir» al rechazar.
pub async fn accion(State(est): State<Compartido>, Path((id, accion)): Path<(String, String)>, cuerpo: Bytes) -> Response {
    if !accion_sistema_permitida(&accion) {
        return (StatusCode::FORBIDDEN, "no disponible desde el móvil").into_response();
    }
    let c: Cuerpo = serde_json::from_slice(&cuerpo).unwrap_or_default();
    if matches!(accion.as_str(), "aprobar" | "rechazar") && !c.confirmar {
        return (StatusCode::PRECONDITION_REQUIRED, "confirma la decisión").into_response();
    }
    if accion == "tarea" && c.tarea.trim().is_empty() {
        return (StatusCode::BAD_REQUEST, "escribe la tarea").into_response();
    }
    let limpio = match accion.as_str() {
        "tarea" => json!({"tarea": c.tarea.chars().take(4000).collect::<String>()}),
        "reanudar" => json!({"nota": c.nota.chars().take(1000).collect::<String>()}),
        _ => json!({}),
    };
    sistemas_run::accion(State(est), Path((id, accion)), Bytes::from(limpio.to_string())).await
}
