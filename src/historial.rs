//! Historial navegable: consultas sobre `lince.db`, exportación a Markdown y sus rutas HTTP.
use crate::{Compartido, conversaciones, db::Db, sesiones::TURNOS_A_LA_VISTA};
use anyhow::Result;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const MAX_FILAS: u32 = 500;
const MENSAJES_VISTA: u32 = 8;

#[derive(Debug, Serialize)]
pub struct Fila {
    pub id: String,
    pub titulo: String,
    pub carpeta: String,
    pub creada: i64,
    pub actualizada: i64,
    pub estado: String,
    pub costo_usd: f64,
    pub mensajes: i64,
    /// Está en una pestaña ahora mismo.
    pub abierta: bool,
}

/// `texto` como patrón de `LIKE` literal (con `\` de escape).
fn patron(texto: &str) -> String {
    if texto.is_empty() {
        return String::new();
    }
    format!("%{}%", texto.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

/// Las conversaciones con algún mensaje, la más reciente primero. `busca` mira título y texto de los mensajes.
pub fn listar(db: &Db, busca: &str, carpeta: &str) -> Result<Vec<Fila>> {
    let busca = patron(busca.trim());
    db.leer(|c| {
        let mut q = c.prepare(
            "SELECT c.id, c.titulo, c.carpeta, c.creada, c.actualizada, c.estado, c.costo_usd, COUNT(e.id) \
             FROM conversaciones c JOIN eventos e ON e.conversacion_id = c.id AND e.tipo = 'chat' AND e.de IN ('usuario', 'director') \
             WHERE c.borrada IS NULL AND (?1 = '' OR c.carpeta = ?1) AND (?2 = '' OR c.titulo LIKE ?2 ESCAPE '\\' OR EXISTS \
               (SELECT 1 FROM eventos m WHERE m.conversacion_id = c.id AND m.tipo = 'chat' AND m.texto LIKE ?2 ESCAPE '\\')) \
             GROUP BY c.id ORDER BY c.actualizada DESC LIMIT ?3",
        )?;
        let filas = q.query_map(params![carpeta, busca, MAX_FILAS], |r| {
            Ok(Fila {
                id: r.get(0)?,
                titulo: r.get(1)?,
                carpeta: r.get(2)?,
                creada: r.get(3)?,
                actualizada: r.get(4)?,
                estado: r.get(5)?,
                costo_usd: r.get(6)?,
                mensajes: r.get(7)?,
                abierta: false,
            })
        })?;
        filas.collect()
    })
}

pub fn carpetas(db: &Db) -> Result<Vec<String>> {
    db.leer(|c| {
        let mut q = c.prepare("SELECT DISTINCT carpeta FROM conversaciones WHERE borrada IS NULL ORDER BY carpeta")?;
        let filas = q.query_map([], |r| r.get(0))?;
        filas.collect()
    })
}

fn titulo(db: &Db, id: &str) -> Result<Option<(String, String)>> {
    db.leer(|c| c.query_row("SELECT titulo, carpeta FROM conversaciones WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional())
}

/// Título y primeros mensajes, para el panel de vista previa.
pub fn vista_previa(db: &Db, id: &str) -> Result<Value> {
    let (titulo, carpeta) = titulo(db, id)?.unwrap_or_default();
    let mensajes: Vec<Value> = db.leer(|c| {
        let mut q = c.prepare(
            "SELECT de, texto FROM eventos WHERE conversacion_id = ?1 AND tipo = 'chat' AND de IN ('usuario', 'director') AND texto != '' \
             ORDER BY seq LIMIT ?2",
        )?;
        let filas = q.query_map(params![id, MENSAJES_VISTA], |r| {
            Ok(json!({"de": r.get::<_, String>(0)?, "texto": crate::agente::recortar(&r.get::<_, String>(1)?, 400)}))
        })?;
        filas.collect()
    })?;
    Ok(json!({"id": id, "titulo": titulo, "carpeta": carpeta, "mensajes": mensajes}))
}

pub fn renombrar(db: &Db, id: &str, nuevo: &str) {
    let (id, nuevo) = (id.to_string(), nuevo.to_string());
    db.escribir(true, move |t| {
        t.execute("UPDATE conversaciones SET titulo = ?2 WHERE id = ?1", params![id, nuevo])?;
        Ok(())
    });
}

/// Borrado recuperable: se purga en el próximo arranque.
pub fn borrar(db: &Db, id: &str, borrada: bool) {
    let id = id.to_string();
    let cuando = borrada.then(|| i64::try_from(crate::memoria::unix_secs()).unwrap_or(0));
    db.escribir(true, move |t| {
        t.execute("UPDATE conversaciones SET borrada = ?2 WHERE id = ?1", params![id, cuando])?;
        Ok(())
    });
}

pub fn purgar_borradas(db: &Db) {
    db.escribir(true, |t| {
        t.execute("DELETE FROM eventos WHERE conversacion_id IN (SELECT id FROM conversaciones WHERE borrada IS NOT NULL)", [])?;
        t.execute("DELETE FROM conversaciones WHERE borrada IS NOT NULL", [])?;
        Ok(())
    });
}

/// La conversación entera en Markdown (lo guardado ya va sin secretos).
pub fn markdown(titulo: &str, carpeta: &str, eventos: &[Value]) -> String {
    let t = |e: &Value, k: &str| e[k].as_str().unwrap_or("").to_string();
    let mut s = format!("# {}\n\nCarpeta: `{carpeta}`\n", if titulo.is_empty() { "Conversación" } else { titulo });
    let (mut usd, mut tokens) = (0.0, 0);
    for e in eventos {
        match e["t"].as_str() {
            Some("chat") if !t(e, "texto").is_empty() => {
                let quien = match e["de"].as_str() {
                    Some("usuario") => "Tú",
                    Some("director") => "Director",
                    _ => "Sistema",
                };
                s.push_str(&format!("\n## {quien}\n\n{}\n", t(e, "texto")));
            }
            Some("orden") => s.push_str(&format!("\n### Orden #{} → {}\n\n{}\n", e["orden_id"], t(e, "para"), t(e, "texto"))),
            Some("resultado") => {
                let marca = if e["ok"] == true { "✓" } else { "✕" };
                s.push_str(&format!("\n### {marca} Resultado de {} (orden #{})\n\n{}\n", t(e, "de"), e["orden_id"], t(e, "texto")));
                if let Some(c) = e["cambios"]["archivos"].as_array() {
                    s.push_str(&format!("\nArchivos (+{} −{}):\n", e["cambios"]["mas"], e["cambios"]["menos"]));
                    c.iter().for_each(|a| s.push_str(&format!("- {} `{}`\n", t(a, "estado"), t(a, "ruta"))));
                }
            }
            Some("tests_fin") => s.push_str(&format!("\n### Tests: {}\n", if e["ok"] == true { "pasan" } else { "fallan" })),
            Some("gasto") => {
                usd = e["gasto"]["usd"].as_f64().unwrap_or(usd);
                tokens = e["gasto"]["tokens_in"].as_u64().unwrap_or(0) + e["gasto"]["tokens_out"].as_u64().unwrap_or(0);
            }
            _ => {}
        }
    }
    s.push_str(&format!("\n---\n\nGasto: US$ {usd:.4} · {tokens} tokens\n"));
    s
}

// ---------- rutas ----------

fn err(c: StatusCode, m: impl Into<String>) -> Response {
    (c, m.into()).into_response()
}

fn json_o_error<T: Serialize>(r: Result<T>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

#[derive(Deserialize)]
pub struct Filtro {
    #[serde(default)]
    q: String,
    #[serde(default)]
    carpeta: String,
}

pub async fn lista(State(est): State<Compartido>, Query(f): Query<Filtro>) -> Response {
    let abiertas: Vec<String> = est.lista().iter().map(|s| s.conversacion()).collect();
    json_o_error(listar(&est.db, &f.q, &f.carpeta).and_then(|mut filas| {
        filas.iter_mut().for_each(|x| x.abierta = abiertas.contains(&x.id));
        Ok(json!({"conversaciones": filas, "carpetas": carpetas(&est.db)?}))
    }))
}

pub async fn ver(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    json_o_error(vista_previa(&est.db, &id))
}

#[derive(Deserialize)]
pub struct Titulo {
    titulo: String,
}

pub async fn titular(State(est): State<Compartido>, Path(id): Path<String>, Json(t): Json<Titulo>) -> Response {
    let nuevo = t.titulo.trim();
    if nuevo.is_empty() || nuevo.chars().count() > 100 {
        return err(StatusCode::BAD_REQUEST, "título vacío o de más de 100 caracteres");
    }
    renombrar(&est.db, &id, nuevo);
    StatusCode::NO_CONTENT.into_response()
}

pub async fn quitar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    if est.lista().iter().any(|s| s.conversacion() == id) {
        return err(StatusCode::CONFLICT, "está abierta en una pestaña: ciérrala o empieza una conversación nueva antes de borrarla");
    }
    borrar(&est.db, &id, true);
    StatusCode::NO_CONTENT.into_response()
}

pub async fn recuperar(State(est): State<Compartido>, Path(id): Path<String>) -> StatusCode {
    borrar(&est.db, &id, false);
    StatusCode::NO_CONTENT
}

pub async fn abrir(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    match conversaciones::abrir(&est, &id).await {
        Ok(conversaciones::Abierta::Ya(s)) => Json(json!({"sesion": s.vista(), "ya": true})).into_response(),
        Ok(conversaciones::Abierta::Puesta { ses, quita }) => Json(json!({"sesion": ses.vista(), "ya": false, "quita": quita})).into_response(),
        Err(e) => err(StatusCode::CONFLICT, format!("{e:#}")),
    }
}

pub async fn exportar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let r = titulo(&est.db, &id).and_then(|t| {
        let (titulo, carpeta) = t.unwrap_or_default();
        let (eventos, _) = est.db.cargar(&id, u32::MAX, None)?;
        Ok(markdown(&titulo, &carpeta, &eventos))
    });
    match r {
        Ok(md) => ([(header::CONTENT_TYPE, "text/markdown; charset=utf-8")], md).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
    }
}

// ---------- la pestaña ----------

#[derive(Deserialize)]
pub struct Antes {
    antes: u64,
}

/// «Cargar mensajes anteriores».
pub async fn anteriores(State(est): State<Compartido>, Path(id): Path<String>, Query(q): Query<Antes>) -> Response {
    let Some(s) = est.sesion(&id) else { return StatusCode::NOT_FOUND.into_response() };
    json_o_error(est.db.cargar(&s.conversacion(), TURNOS_A_LA_VISTA, Some(q.antes)).map(|(eventos, mas)| json!({"eventos": eventos, "mas": mas})))
}

pub async fn nueva(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Some(s) = est.sesion(&id) else { return StatusCode::NOT_FOUND.into_response() };
    if conversaciones::nueva(&est, &s).await { Json(s.vista()).into_response() } else { err(StatusCode::CONFLICT, "hay un turno en curso: cancélalo antes") }
}

pub async fn reanudar(State(est): State<Compartido>, Path(id): Path<String>) -> StatusCode {
    let Some(s) = est.sesion(&id) else { return StatusCode::NOT_FOUND };
    if conversaciones::reanudar(&est, &s) { StatusCode::ACCEPTED } else { StatusCode::CONFLICT }
}

pub async fn descartar(State(est): State<Compartido>, Path(id): Path<String>) -> StatusCode {
    let Some(s) = est.sesion(&id) else { return StatusCode::NOT_FOUND };
    if conversaciones::descartar(&s) { StatusCode::NO_CONTENT } else { StatusCode::CONFLICT }
}

#[cfg(test)]
#[path = "historial_tests.rs"]
mod tests;
