//! Lo único de la constelación que ESCRIBE en la bóveda (v20), y solo con permiso: notas de conversación (interruptor apagado
//! de fábrica) y «Convertir en enlaces» (a petición, con respaldo y deshacer). Nunca mientras un agente está trabajando: la
//! vigilancia podría tomar el cambio por suyo y revertirlo. Nada de esto está en `remoto::REMOTAS`.
use crate::{Compartido, constelacion, enlazar, notas_conversacion, sesiones::Sesion};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path as Ruta, PathBuf},
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

/// Cambios como mucho por vez (vista previa y aplicar).
const LOTE: usize = 50;

fn err(c: StatusCode, m: impl Into<String>) -> Response {
    (c, m.into()).into_response()
}

fn alguien_trabaja(est: &Compartido) -> bool {
    est.lista().iter().any(|s| s.ocupado())
}

/// El índice de la bóveda por defecto (lo calcula si aún no está).
async fn indice(est: &Compartido) -> Result<Arc<constelacion::Resultado>, String> {
    match est.constelacion.indice(&est.carpeta_defecto) {
        Some((_, r)) => Ok(r),
        None => constelacion::refrescar(est, &est.carpeta_defecto).await,
    }
}

fn relativa(a: &constelacion::Archivo) -> String {
    if a.carpeta.is_empty() { a.nombre.clone() } else { format!("{}/{}", a.carpeta, a.nombre) }
}

/// Lo que va dentro de `[[ ]]` para llegar a esa nota: su nombre de archivo si es único, o su ruta (así lo resuelve Obsidian).
fn destino_de(archivos: &[constelacion::Archivo], i: usize) -> String {
    let stem = |a: &constelacion::Archivo| a.nombre.trim_end_matches(".md").to_lowercase();
    let mio = stem(&archivos[i]);
    if archivos.iter().filter(|a| stem(a) == mio).count() == 1 {
        archivos[i].nombre.trim_end_matches(".md").to_string()
    } else {
        relativa(&archivos[i]).trim_end_matches(".md").to_string()
    }
}

fn nombres(a: &constelacion::Archivo) -> Vec<String> {
    std::iter::once(a.titulo.clone()).chain(a.aliases.iter().cloned()).collect()
}

fn sello(m: &std::fs::Metadata) -> (i64, u64) {
    (m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX)), m.len())
}

/// La ruta se puede escribir: un `.md` normal, dentro de la bóveda, fuera de Lince y sin uniones por el medio.
fn escribible(ruta: &Ruta, boveda: &Ruta, excluidas: &[PathBuf]) -> Option<std::fs::Metadata> {
    let m = std::fs::symlink_metadata(ruta).ok()?;
    if !m.is_file() || constelacion::es_enlace(&m) || m.len() > constelacion::MAX_LECTURA {
        return None;
    }
    let (real, base) = (crate::fs::normalizar(ruta)?, crate::fs::normalizar(boveda)?);
    let k = |p: &Ruta| p.to_string_lossy().replace('\\', "/").to_lowercase();
    let dentro = |c: &Ruta| k(&real).starts_with(&format!("{}/", k(c).trim_end_matches('/')));
    let nombre = real.file_name()?.to_string_lossy().into_owned();
    (dentro(&base) && !excluidas.iter().any(|x| dentro(x)) && nombre.to_lowercase().ends_with(".md") && !crate::vista::es_sensible(&nombre)).then_some(m)
}

#[derive(Serialize)]
struct Propuesta {
    ruta: String,
    titulo: String,
    destino: String,
    destino_titulo: String,
    linea: usize,
    antes: String,
    despues: String,
    mtime_ns: String,
    size: u64,
    /// SHA-256 del contenido: la vista previa lo devuelve y «aplicar» lo compara.
    hash: String,
}

/// Texto de una nota, su sello (mtime, tamaño) y el SHA-256 del contenido al leerla.
type Leido = (String, (i64, u64), String);

fn propuestas(idx: &constelacion::Resultado, boveda: &Ruta, excluidas: &[PathBuf]) -> Vec<Propuesta> {
    let a = &idx.archivos;
    let mut textos: HashMap<u32, Option<Leido>> = HashMap::new();
    let mut out = vec![];
    for &(i, j) in &idx.menciones {
        if out.len() >= LOTE {
            break;
        }
        let (de, hacia) = (&a[i as usize], &a[j as usize]);
        let leido = textos.entry(i).or_insert_with(|| {
            let ruta = PathBuf::from(&de.ruta);
            let m = escribible(&ruta, boveda, excluidas)?;
            let texto = std::fs::read_to_string(&ruta).ok()?;
            let h = huella(texto.as_bytes());
            Some((texto, sello(&m), h))
        });
        let Some((texto, (mtime, size), hash)) = leido else { continue };
        if let Some(c) = enlazar::enlazar(texto, &nombres(hacia), &destino_de(a, j as usize)) {
            let ver = |s: &str| crate::secretos::redactar(&s.chars().take(220).collect::<String>()).into_owned();
            out.push(Propuesta {
                ruta: relativa(de),
                titulo: de.titulo.clone(),
                destino: relativa(hacia),
                destino_titulo: hacia.titulo.clone(),
                linea: c.linea,
                antes: ver(&c.antes),
                despues: ver(&c.despues),
                mtime_ns: mtime.to_string(),
                size: *size,
                hash: hash.clone(),
            });
        }
    }
    out
}

/// Menciones que se pueden convertir en enlaces, con su vista previa (no escribe nada).
pub async fn menciones(State(est): State<Compartido>) -> Response {
    let idx = match indice(&est).await {
        Ok(i) => i,
        Err(e) => return err(StatusCode::SERVICE_UNAVAILABLE, e),
    };
    let (boveda, excluidas) = (est.carpeta_defecto.clone(), constelacion::excluidas(&est, &est.carpeta_defecto));
    let total = idx.menciones.len();
    let p = tokio::task::spawn_blocking(move || propuestas(&idx, &boveda, &excluidas)).await.unwrap_or_default();
    Json(json!({"total": total, "cambios": p})).into_response()
}

#[derive(Deserialize, Clone)]
pub struct Pedido {
    ruta: String,
    destino: String,
    /// El archivo tal como estaba en la vista previa.
    mtime_ns: String,
    size: u64,
    /// SHA-256 del contenido visto en la vista previa (vacío en pedidos antiguos: solo se miran mtime y tamaño).
    #[serde(default)]
    hash: String,
}

#[derive(Deserialize)]
pub struct Aplicar {
    cambios: Vec<Pedido>,
}

#[derive(Serialize, Deserialize)]
struct Respaldado {
    ruta: String,
    copia: String,
    /// SHA-256 de como lo dejó Lince: «Deshacer» solo restaura si nadie lo tocó después.
    despues: String,
    /// La nota no se llegó a escribir (los manifiestos antiguos no lo traen: se dan por escritos).
    #[serde(default)]
    no_escrita: bool,
}

fn huella(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn dir_respaldos(est: &Compartido) -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(|| est.orq.join("memoria"), |l| PathBuf::from(l).join("Lince")).join("respaldos-enlazar")
}

/// Un lote nuevo: milisegundo más bytes al azar, y su carpeta creada en exclusiva (si ya existiera, se reintenta).
fn nuevo_lote(respaldos: &Ruta) -> Result<(String, PathBuf), String> {
    std::fs::create_dir_all(respaldos).map_err(|e| format!("no se pudo crear el respaldo: {e}"))?;
    for _ in 0..8 {
        let ms = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let azar = crate::remoto::aleatorio(4).map_err(|e| format!("no se pudo crear el respaldo: {e}"))?;
        let id = format!("{ms}-{azar}");
        let dir = respaldos.join(&id);
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok((id, dir)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("no se pudo crear el respaldo: {e}")),
        }
    }
    Err("no se pudo crear un lote único: inténtalo otra vez".into())
}

/// Id de lote: los nuevos llevan letras (`ms-azar`); los antiguos eran solo el milisegundo y siguen valiendo.
fn id_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// Aplica los cambios (agrupados por nota) respaldando cada original antes. Devuelve (id, aplicados, omitidos).
fn aplicar_cambios(idx: &constelacion::Resultado, boveda: &Ruta, excluidas: &[PathBuf], respaldos: &Ruta, cambios: &[Pedido]) -> Result<(String, usize, Vec<Value>), String> {
    let a = &idx.archivos;
    let por_rel: HashMap<String, usize> = a.iter().enumerate().map(|(i, x)| (relativa(x).to_lowercase(), i)).collect();
    let mut por_nota: BTreeMap<String, Vec<&Pedido>> = BTreeMap::new();
    for c in cambios.iter().take(LOTE) {
        por_nota.entry(c.ruta.to_lowercase()).or_default().push(c);
    }
    let (id, dir) = nuevo_lote(respaldos)?;
    let (mut hechos, mut omitidos, mut aplicados) = (vec![], vec![], 0);
    for (n, (rel, pedidos)) in por_nota.iter().enumerate() {
        let omitir = |m: &str| json!({"ruta": pedidos[0].ruta, "motivo": m});
        let Some(&i) = por_rel.get(rel).filter(|&&i| !a[i].vendored) else {
            omitidos.push(omitir("no está en el índice o es de terceros"));
            continue;
        };
        let ruta = PathBuf::from(&a[i].ruta);
        let Some(m) = escribible(&ruta, boveda, excluidas) else {
            omitidos.push(omitir("no se puede escribir ahí"));
            continue;
        };
        let (mtime, size) = sello(&m);
        let Ok(original) = std::fs::read(&ruta) else {
            omitidos.push(omitir("no se pudo leer"));
            continue;
        };
        let h = huella(&original);
        // Mismo mtime y tamaño no bastan: también tiene que coincidir el contenido que se previsualizó.
        if pedidos.iter().any(|p| p.mtime_ns != mtime.to_string() || p.size != size || (!p.hash.is_empty() && p.hash != h)) {
            omitidos.push(omitir("cambió desde la vista previa"));
            continue;
        }
        let Ok(mut texto) = String::from_utf8(original.clone()) else {
            omitidos.push(omitir("no es texto UTF-8"));
            continue;
        };
        let mut puestos = 0;
        for p in pedidos {
            let Some(&j) = por_rel.get(&p.destino.to_lowercase()) else { continue };
            if let Some(c) = enlazar::enlazar(&texto, &nombres(&a[j]), &destino_de(a, j)) {
                texto = c.nuevo;
                puestos += 1;
            }
        }
        if puestos == 0 {
            omitidos.push(omitir("la mención ya no está"));
            continue;
        }
        let copia = dir.join(format!("{n}.md"));
        std::fs::write(&copia, &original).map_err(|e| format!("no se pudo respaldar: {e}"))?;
        // El manifiesto se escribe ANTES de tocar la nota: si algo falla a medias, se puede deshacer.
        hechos.push(Respaldado { ruta: a[i].ruta.clone(), copia: format!("{n}.md"), despues: huella(texto.as_bytes()), no_escrita: false });
        std::fs::write(dir.join("manifiesto.json"), serde_json::to_vec(&hechos).unwrap_or_default()).map_err(|e| format!("no se pudo respaldar: {e}"))?;
        if let Err(e) = std::fs::write(&ruta, texto.as_bytes()) {
            omitidos.push(omitir(&format!("no se pudo escribir: {e}")));
            // Queda anotado que esta nota no se escribió: «Deshacer» lo informa en vez de decir que cambió.
            if let Some(u) = hechos.last_mut() {
                u.no_escrita = true;
            }
            if let Err(e) = std::fs::write(dir.join("manifiesto.json"), serde_json::to_vec(&hechos).unwrap_or_default()) {
                crate::registro(&format!("no se pudo anotar la escritura fallida en el respaldo: {e}"));
            }
            continue;
        }
        aplicados += puestos;
    }
    Ok((id, aplicados, omitidos))
}

pub async fn enlazar_aplicar(State(est): State<Compartido>, Json(q): Json<Aplicar>) -> Response {
    if alguien_trabaja(&est) {
        return err(StatusCode::CONFLICT, "hay un turno en curso: espera a que termine para escribir en la bóveda");
    }
    if q.cambios.is_empty() || q.cambios.len() > LOTE {
        return err(StatusCode::BAD_REQUEST, format!("entre 1 y {LOTE} cambios por vez"));
    }
    let idx = match indice(&est).await {
        Ok(i) => i,
        Err(e) => return err(StatusCode::SERVICE_UNAVAILABLE, e),
    };
    let (boveda, excluidas, respaldos) = (est.carpeta_defecto.clone(), constelacion::excluidas(&est, &est.carpeta_defecto), dir_respaldos(&est));
    let r = tokio::task::spawn_blocking(move || aplicar_cambios(&idx, &boveda, &excluidas, &respaldos, &q.cambios)).await;
    match r {
        Ok(Ok((id, aplicados, omitidos))) => {
            let _ = constelacion::refrescar(&est, &est.carpeta_defecto).await;
            Json(json!({"id": id, "aplicados": aplicados, "omitidos": omitidos})).into_response()
        }
        Ok(Err(e)) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// Devuelve los originales de un lote, solo en las notas que nadie editó desde entonces.
/// Devuelve (restauradas, sin tocar porque se editaron después, no escritas porque la escritura falló).
fn deshacer_lote(dir: &Ruta, boveda: &Ruta, excluidas: &[PathBuf]) -> Result<(usize, Vec<String>, Vec<String>), String> {
    let manifiesto: Vec<Respaldado> = serde_json::from_slice(&std::fs::read(dir.join("manifiesto.json")).map_err(|_| "no hay nada que deshacer".to_string())?).map_err(|e| e.to_string())?;
    let (mut restaurados, mut intactos, mut no_escritas) = (0, vec![], vec![]);
    for r in &manifiesto {
        if r.no_escrita {
            // La nota no se llegó a escribir: no hay cambio que deshacer en ella.
            no_escritas.push(r.ruta.clone());
            continue;
        }
        let ruta = PathBuf::from(&r.ruta);
        let igual = escribible(&ruta, boveda, excluidas).is_some() && std::fs::read(&ruta).is_ok_and(|b| huella(&b) == r.despues);
        if igual && std::fs::read(dir.join(&r.copia)).is_ok_and(|original| std::fs::write(&ruta, original).is_ok()) {
            restaurados += 1;
        } else {
            intactos.push(r.ruta.clone());
        }
    }
    Ok((restaurados, intactos, no_escritas))
}

#[derive(Deserialize)]
pub struct Deshacer {
    id: String,
}

pub async fn enlazar_deshacer(State(est): State<Compartido>, Json(q): Json<Deshacer>) -> Response {
    if alguien_trabaja(&est) {
        return err(StatusCode::CONFLICT, "hay un turno en curso: espera a que termine");
    }
    if !id_valido(&q.id) {
        return err(StatusCode::BAD_REQUEST, "identificador no válido");
    }
    let (dir, boveda, excluidas) = (dir_respaldos(&est).join(&q.id), est.carpeta_defecto.clone(), constelacion::excluidas(&est, &est.carpeta_defecto));
    match tokio::task::spawn_blocking(move || deshacer_lote(&dir, &boveda, &excluidas)).await {
        Ok(Ok((restaurados, intactos, no_escritas))) => {
            let _ = constelacion::refrescar(&est, &est.carpeta_defecto).await;
            Json(json!({"restaurados": restaurados, "sin_tocar": intactos, "no_escritas": no_escritas})).into_response()
        }
        Ok(Err(e)) => err(StatusCode::NOT_FOUND, e),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

// ---------- notas de conversación ----------

#[derive(Default)]
struct Leida {
    titulo: String,
    agentes: Vec<String>,
    /// Rutas que se modificaron o crearon (relativas a la pestaña).
    tocadas: Vec<String>,
    /// El último texto del Director, recortado.
    resumen: String,
    hechos: Vec<String>,
}

/// Lo que dice la base de una conversación desde `desde` (ms).
fn leer_conversacion(db: &Ruta, id: &str, desde: i64) -> rusqlite::Result<Leida> {
    let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    c.busy_timeout(Duration::from_secs(5))?;
    let titulo: String = c.query_row("SELECT titulo FROM conversaciones WHERE id = ?1", params![id], |r| r.get(0))?;
    let mut st = c.prepare("SELECT tipo, de, texto, payload_json FROM eventos WHERE conversacion_id = ?1 AND ts >= ?2 AND tipo IN ('chat', 'orden', 'tocado', 'memoria') ORDER BY seq")?;
    let filas = st.query_map(params![id, desde], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, String>(3)?)))?;
    let (mut agentes, mut archivos, mut resumen, mut hechos) = (vec![], vec![], String::new(), vec![]);
    let agregar = |v: &mut Vec<String>, x: &str| {
        if !x.is_empty() && !v.iter().any(|y| y == x) {
            v.push(x.to_string());
        }
    };
    for (tipo, de, texto, payload) in filas.flatten() {
        let p: Value = serde_json::from_str(&payload).unwrap_or_default();
        match tipo.as_str() {
            "chat" if de.as_deref() == Some("director") => {
                let t = texto.unwrap_or_default();
                if !t.trim().is_empty() {
                    resumen = t.trim().to_string();
                }
            }
            "orden" => agregar(&mut agentes, p["para"].as_str().unwrap_or("")),
            "tocado" if p["accion"].as_str().or(p["toque"]["tipo"].as_str()) != Some("consultado") => agregar(&mut archivos, p["ruta"].as_str().unwrap_or("")),
            "memoria" => agregar(&mut hechos, p["texto"].as_str().unwrap_or("")),
            _ => {}
        }
    }
    Ok(Leida { titulo, agentes, tocadas: archivos, resumen: resumen.chars().take(700).collect(), hechos })
}

/// Escribe (o amplía) la nota de la conversación de esta pestaña. `solo_con_cambios`: no hace nada si no se modificó nada.
async fn guardar(est: &Compartido, ses: &Arc<Sesion>, desde: i64, solo_con_cambios: bool) -> Result<Option<PathBuf>, String> {
    let prefs = est.prefs().apariencia;
    if !prefs.constelacion_guardar_notas {
        return Err("Activa «Guardar conversaciones como notas» en Configuración › Apariencia.".into());
    }
    let idx = indice(est).await?;
    let (est2, ses2) = (est.clone(), ses.clone());
    let excluidas = constelacion::excluidas(est, &est.carpeta_defecto);
    tokio::task::spawn_blocking(move || {
        est2.db.vaciar();
        let id = ses2.conversacion();
        let Leida { titulo, agentes, tocadas, resumen, hechos } = leer_conversacion(&est2.orq.join("memoria").join("lince.db"), &id, desde).map_err(|e| format!("no se pudo leer la conversación: {e}"))?;
        if solo_con_cambios && tocadas.is_empty() {
            return Ok(None);
        }
        let boveda = &est2.carpeta_defecto;
        // Las rutas que tocaron los agentes son relativas a la pestaña: se pasan a relativas a la bóveda.
        let abs = |r: &str| if PathBuf::from(r).is_absolute() { PathBuf::from(r) } else { ses2.carpeta.join(r) };
        let en_boveda = |r: &str| abs(r).strip_prefix(boveda).map_or_else(|_| r.replace('\\', "/"), |x| x.to_string_lossy().replace('\\', "/"));
        let archivos: Vec<String> = tocadas.iter().map(|r| en_boveda(r)).collect();
        // Enlaces: las notas que tocó y las que nombra el resumen.
        let clave = |s: &str| s.replace('\\', "/").to_lowercase();
        let tocadas_abs: std::collections::HashSet<String> = tocadas.iter().map(|r| clave(&abs(r).to_string_lossy())).collect();
        let propia = format!("{}/", prefs.constelacion_carpeta_notas.replace('\\', "/").to_lowercase());
        let mut notas: Vec<usize> = (0..idx.archivos.len()).filter(|&i| tocadas_abs.contains(&clave(&idx.archivos[i].ruta))).collect();
        notas.extend(crate::menciones::en_texto(&idx.archivos, &format!("{resumen}\n{}", hechos.join("\n"))));
        notas.sort_unstable();
        notas.dedup();
        let enlaces: Vec<String> = notas.iter().filter(|&&i| !relativa(&idx.archivos[i]).to_lowercase().starts_with(&propia)).take(20).map(|&i| destino_de(&idx.archivos, i)).collect();
        let ahora = crate::memoria::ahora_local();
        let (fecha, hora) = ahora.split_once(' ').unwrap_or((&ahora, ""));
        let proyecto = ses2.carpeta.strip_prefix(boveda).ok().and_then(|r| r.components().next()).map_or_else(|| ses2.nombre(), |c| c.as_os_str().to_string_lossy().into_owned());
        let d = notas_conversacion::Datos {
            id,
            titulo: if titulo.trim().is_empty() { "Conversación".into() } else { titulo },
            pestana: ses2.nombre(),
            proyecto,
            fecha: fecha.to_string(),
            hora: hora.to_string(),
            agentes,
            archivos,
            resumen,
            hechos,
            enlaces,
        };
        notas_conversacion::escribir(boveda, &prefs.constelacion_carpeta_notas, &excluidas, &d).map(Some)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Botón «Guardar en la bóveda».
pub async fn nota(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Some(ses) = est.sesion(&id) else { return err(StatusCode::NOT_FOUND, "sesión desconocida") };
    if alguien_trabaja(&est) {
        return err(StatusCode::CONFLICT, "hay un turno en curso: se guarda al terminar");
    }
    match guardar(&est, &ses, 0, false).await {
        Ok(Some(p)) => {
            let _ = constelacion::refrescar(&est, &est.carpeta_defecto).await;
            Json(json!({"ruta": p.to_string_lossy()})).into_response()
        }
        Ok(None) => err(StatusCode::CONFLICT, "no hay nada que guardar"),
        Err(e) => err(StatusCode::CONFLICT, e),
    }
}

/// Al terminar los turnos de una pestaña (si el interruptor está encendido y algo se modificó): espera a que nadie trabaje.
pub fn al_terminar(est: Compartido, ses: Arc<Sesion>, desde: i64) {
    if !est.prefs().apariencia.constelacion_guardar_notas {
        return;
    }
    tokio::spawn(async move {
        for _ in 0..300 {
            if !alguien_trabaja(&est) {
                match guardar(&est, &ses, desde, true).await {
                    Ok(Some(_)) => {
                        let _ = constelacion::refrescar(&est, &est.carpeta_defecto).await;
                    }
                    Ok(None) => {}
                    Err(e) => crate::registro(&format!("no se pudo guardar la nota de la conversación: {e}")),
                }
                return;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    });
}

#[cfg(test)]
#[path = "apinotas_tests.rs"]
mod tests;
