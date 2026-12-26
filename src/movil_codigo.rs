//! El código de la sesión visto y editado desde el teléfono: lista, búsqueda, lectura, comparación y guardado.
//! Rutas propias (no `/api/sesiones/{id}/archivos`, que además borra y mueve). Todo pasa por `vista::resolver`: solo rutas
//! relativas dentro de la sesión, sin claves, `.git`, `.lince` ni los datos de Lince. El permiso de escritura lo mira la puerta.
use crate::{Compartido, fs, ide, remoto::ClienteRemoto, sesiones::Sesion, vista};
use axum::{
    Extension, Json,
    extract::{Path as Ruta, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

#[cfg(test)]
#[path = "movil_codigo_tests.rs"]
mod tests;

const TOPE: usize = 500_000;

type Fallo = (StatusCode, String);

fn fallo<T>(c: StatusCode, t: &str) -> Result<T, Fallo> {
    Err((c, t.to_string()))
}

fn sesion(est: &Compartido, id: &str) -> Result<Arc<Sesion>, Fallo> {
    est.sesion(id).ok_or((StatusCode::NOT_FOUND, "sesión desconocida".into()))
}

/// Ruta real de un archivo que el teléfono puede ver, o por qué no.
fn ubicar(carpeta: &Path, orq: &Path, ruta: &str) -> Result<PathBuf, Fallo> {
    match vista::segmentos(ruta).and_then(|s| vista::resolver(carpeta, orq, &s)) {
        Ok(p) if p.is_file() => Ok(p),
        Ok(_) | Err(vista::ErrRuta::NoExiste) => fallo(StatusCode::NOT_FOUND, "ese archivo ya no existe"),
        Err(_) => fallo(StatusCode::FORBIDDEN, "ese archivo no se abre desde el teléfono"),
    }
}

#[derive(Debug)]
struct Leido {
    texto: String,
    /// SHA-256 de lo que hay en el disco: guardar exige que siga siendo el mismo.
    version: String,
    /// Por qué no se puede editar sin estropearlo (guardar lo reescribiría entero).
    motivo: Option<&'static str>,
}

fn abrir(real: &Path) -> Result<Leido, Fallo> {
    let no_lee = |_| (StatusCode::NOT_FOUND, "no se pudo leer ese archivo".to_string());
    if std::fs::metadata(real).map_err(no_lee)?.len() > TOPE as u64 {
        return fallo(StatusCode::PAYLOAD_TOO_LARGE, "archivo de más de 500 KB: ábrelo en el PC");
    }
    let bytes = std::fs::read(real).map_err(no_lee)?;
    if bytes.contains(&0) {
        return fallo(StatusCode::UNSUPPORTED_MEDIA_TYPE, "es un archivo binario");
    }
    let version = crate::remoto::hex(&Sha256::digest(&bytes));
    Ok(match String::from_utf8(bytes) {
        Ok(texto) => {
            let cuenta = |p: &str| texto.matches(p).count();
            let (dos, n, r) = (cuenta("\r\n"), cuenta("\n"), cuenta("\r"));
            let mezcla = r != dos || (dos > 0 && dos != n);
            Leido { version, motivo: mezcla.then_some("mezcla finales de línea de Windows y de Linux"), texto }
        }
        Err(e) => Leido { texto: String::from_utf8_lossy(e.as_bytes()).into_owned(), version, motivo: Some("no está en UTF-8") },
    })
}

enum Guardado {
    Hecho(String),
    /// Cambió en el PC desde que el teléfono lo abrió: no se escribió nada.
    Conflicto(Leido),
}

fn escribir(carpeta: &Path, orq: &Path, ruta: &str, version: &str, contenido: &str) -> Result<Guardado, Fallo> {
    if contenido.len() > TOPE {
        return fallo(StatusCode::PAYLOAD_TOO_LARGE, "más de 500 KB: guárdalo desde el PC");
    }
    let real = ubicar(carpeta, orq, ruta)?;
    let actual = abrir(&real)?;
    if actual.version != version {
        return Ok(Guardado::Conflicto(actual));
    }
    if let Some(m) = actual.motivo {
        return fallo(StatusCode::UNSUPPORTED_MEDIA_TYPE, &format!("solo lectura: {m}"));
    }
    // Lo que guardas tú no lo revierte la vigilancia de una orden en curso.
    crate::vigilancia::marcar_del_usuario(&real);
    // shortcut: entre comprobar la versión y reemplazar hay unos milisegundos sin candado; si se llegara a pisar algo, usar un bloqueo del archivo.
    fs::guardar(carpeta, &real, contenido).map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Guardado::Hecho(crate::remoto::hex(&Sha256::digest(contenido.as_bytes()))))
}

/// Archivos de la sesión sin lo que el teléfono no puede abrir (ni siquiera se nombra).
async fn lista(s: &Sesion, orq: &Path) -> Vec<String> {
    let visible = vista::filtro(&s.carpeta, orq);
    ide::lista(&s.carpeta).await.into_iter().filter(|r| visible(r)).collect()
}

/// Quita de un diff los archivos de claves.
pub fn sin_claves(diff: &str) -> String {
    let mut oculta = false;
    diff.split_inclusive('\n')
        .filter(|l| {
            if let Some(c) = l.strip_prefix("diff --git ") {
                oculta = c.split(|c: char| c == '/' || c == '"' || c.is_whitespace()).any(vista::es_sensible);
            }
            !oculta
        })
        .collect()
}

#[derive(Deserialize)]
pub struct ArchivoQ {
    ruta: String,
    /// La versión que ya tiene el teléfono: si es la misma, 204 sin cuerpo.
    version: Option<String>,
    /// `anterior`: el archivo antes de esta orden en vez del último commit (la copia que se guardó al editar).
    orden: Option<u64>,
    /// El checkpoint de esa orden, si la carpeta usa Git. Lleva su propia numeración.
    ck: Option<u64>,
}

pub async fn listar(State(est): State<Compartido>, Ruta(id): Ruta<String>, remoto: Option<Extension<ClienteRemoto>>) -> Result<Response, Fallo> {
    let s = sesion(&est, &id)?;
    let editar = remoto.is_none_or(|Extension(c)| est.remoto.puede_editar(&c.0));
    Ok(Json(json!({"archivos": lista(&s, &est.orq).await, "editar": editar})).into_response())
}

#[derive(Deserialize)]
pub struct BuscarQ {
    q: String,
}

pub async fn buscar(State(est): State<Compartido>, Ruta(id): Ruta<String>, Query(b): Query<BuscarQ>) -> Result<Response, Fallo> {
    let s = sesion(&est, &id)?;
    if b.q.trim().chars().count() < 2 {
        return Ok(Json(json!({"hallazgos": [], "cortado": false})).into_response());
    }
    let (archivos, base, orq) = (lista(&s, &est.orq).await, s.carpeta.clone(), est.orq.clone());
    tokio::task::spawn_blocking(move || {
        let (mut v, cortado) = ide::buscar_en(&base, &archivos, &b.q, false, Duration::from_secs(8));
        // Un enlace con nombre inocente puede apuntar a una clave: se comprueba el destino de lo encontrado.
        let mut ultimo = (String::new(), false);
        v.retain(|x| {
            if x.ruta != ultimo.0 {
                ultimo = (x.ruta.clone(), ubicar(&base, &orq, &x.ruta).is_ok());
            }
            ultimo.1
        });
        Json(json!({"hallazgos": v, "cortado": cortado})).into_response()
    })
    .await
    .or_else(|_| fallo(StatusCode::INTERNAL_SERVER_ERROR, "falló la búsqueda"))
}

pub async fn leer(State(est): State<Compartido>, Ruta(id): Ruta<String>, Query(q): Query<ArchivoQ>) -> Result<Response, Fallo> {
    let l = abrir(&ubicar(&sesion(&est, &id)?.carpeta, &est.orq, &q.ruta)?)?;
    if q.version.is_some_and(|v| v == l.version) {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    Ok(Json(json!({"texto": l.texto, "version": l.version, "motivo": l.motivo})).into_response())
}

/// El archivo como estaba en el último commit, o antes de la orden `orden` (para ver lo que cambió desde el chat).
pub async fn anterior(State(est): State<Compartido>, Ruta(id): Ruta<String>, Query(q): Query<ArchivoQ>) -> Result<Response, Fallo> {
    let s = sesion(&est, &id)?;
    let real = ubicar(&s.carpeta, &est.orq, &q.ruta)?;
    let rel = ide::relativa(&fs::normalizar(&s.carpeta).unwrap_or_default(), &real.to_string_lossy()).ok_or((StatusCode::FORBIDDEN, "archivo fuera de la sesión".to_string()))?;
    let texto = match q.orden {
        None => ide::contenido_en(&s.carpeta, "HEAD", &rel).await.map_err(|e| (StatusCode::BAD_REQUEST, e))?,
        Some(n) => {
            let git = match q.ck {
                Some(ck) => ide::contenido_en(&s.carpeta, &crate::checkpoint::refs_de(&s.id, ck).0, &rel).await.ok(),
                None => None,
            };
            git.or_else(|| crate::tocados::antes_de(&s, n, &rel))
                .ok_or((StatusCode::NOT_FOUND, "De esa orden no quedó copia de cómo estaba antes: ves el archivo como está hoy.".to_string()))?
        }
    };
    Ok(Json(json!({"texto": texto})).into_response())
}

#[derive(Deserialize)]
pub struct Guardar {
    ruta: String,
    version: String,
    contenido: String,
}

pub async fn guardar(State(est): State<Compartido>, Ruta(id): Ruta<String>, Json(g): Json<Guardar>) -> Result<Response, Fallo> {
    let (carpeta, orq) = (sesion(&est, &id)?.carpeta.clone(), est.orq.clone());
    let r = tokio::task::spawn_blocking(move || escribir(&carpeta, &orq, &g.ruta, &g.version, &g.contenido)).await;
    match r.or_else(|_| fallo(StatusCode::INTERNAL_SERVER_ERROR, "falló el guardado"))?? {
        Guardado::Hecho(version) => Ok(Json(json!({"version": version})).into_response()),
        Guardado::Conflicto(l) => Ok((StatusCode::CONFLICT, Json(json!({"texto": l.texto, "version": l.version, "motivo": l.motivo}))).into_response()),
    }
}