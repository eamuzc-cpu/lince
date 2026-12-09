//! Los cerebros en el teléfono (v21): SOLO LECTURA, detrás de la puerta móvil. Cada respuesta se arma campo por campo (lista
//! blanca): posiciones, títulos, carpetas y enlaces. Nunca rutas absolutas, extractos, comandos de servidores ni reindexados.
//! El texto de una nota va aparte (`nota`), redactado, con tope de 64 KB y un interruptor del PC.
use crate::{Compartido, constelacion, db::Db, constelacion_historial, constelacion_layout as capa, constelacion_memoria};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    path::{Path as Ruta, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

pub const MAX_BYTES_NOTA: usize = 64 * 1024;

/// Notas (o conversaciones) como mucho según la calidad 1–5 del teléfono.
fn tope(calidad: u8) -> usize {
    match calidad {
        0..=2 => 600,
        3 => 1200,
        _ => 2400,
    }
}

/// De cada cuántos puntos de la «piel» del cerebro viaja uno: pesa más que las notas.
fn salto_piel(calidad: u8) -> usize {
    match calidad {
        0..=2 => 8,
        3 => 5,
        _ => 3,
    }
}

fn decima(x: f32) -> f64 {
    (f64::from(x) * 10.0).round() / 10.0
}

fn recortar_bytes(mut texto: String) -> String {
    if texto.len() > MAX_BYTES_NOTA {
        let fin = (0..=MAX_BYTES_NOTA).rev().find(|&i| texto.is_char_boundary(i)).unwrap_or(0);
        texto.truncate(fin);
    }
    texto
}

fn rojo(s: &str) -> String {
    crate::secretos::redactar(s).into_owned()
}

fn relativa(a: &constelacion::Archivo) -> String {
    if a.carpeta.is_empty() { a.nombre.clone() } else { format!("{}/{}", a.carpeta, a.nombre) }
}

/// Lo que se manda de un mapa. Todos los vectores `t`, `id`, `d` y `m` van en paralelo con `nodos`.
#[derive(Default)]
struct Mapa {
    grupos: Vec<Value>,
    /// `[x, y, z, tipo (0 hub · 1 elemento · 2 hecho), grupo]`
    nodos: Vec<Value>,
    t: Vec<String>,
    id: Vec<String>,
    d: Vec<String>,
    m: Vec<i64>,
    aristas: Vec<[u32; 2]>,
    piel: Vec<f64>,
}

impl Mapa {
    fn nodo(&mut self, p: [f64; 3], grupo: usize, n: Nodo) {
        self.nodos.push(json!([p[0], p[1], p[2], n.tipo, grupo]));
        self.t.push(n.titulo);
        self.id.push(n.id);
        self.d.push(n.detalle);
        self.m.push(n.m);
    }

    fn json(self, sector: &str, leer: bool, total: usize, mostrando: usize) -> Value {
        json!({"sector": sector, "leer": leer, "total": total, "mostrando": mostrando, "grupos": self.grupos, "nodos": self.nodos,
               "t": self.t, "id": self.id, "d": self.d, "m": self.m, "aristas": self.aristas, "piel": self.piel})
    }

    /// El diseño cerebral del PC, nodo a nodo (así los índices de las aristas siguen valiendo). `de(i)` describe la nota `i`.
    fn cerebro(d: &capa::Disposicion, escala: f32, salto: usize, mut de: impl FnMut(usize) -> Nodo) -> Self {
        let mut mapa = Mapa {
            grupos: d.proyectos.iter().map(|p| json!({"n": rojo(&p.nombre), "hue": capa::fnv(&p.nombre) % 360})).collect(),
            aristas: d.arbol.iter().chain(&d.enlaces).copied().collect(),
            piel: capa::piel().as_chunks::<3>().0.iter().step_by(salto).flatten().map(|&x| decima(x * escala)).collect(),
            ..Default::default()
        };
        for n in &d.nodos {
            let p = [decima(n[0] * escala), decima(n[1] * escala), decima(n[2] * escala)];
            let grupo = n[4] as usize;
            match n[3] as u8 {
                2 if n[6] >= 0.0 => mapa.nodo(p, grupo, de(d.archivos[n[6] as usize])),
                // Hubs: el del proyecto lleva su nombre; los de carpeta son solo puntos.
                nivel => {
                    let titulo = if nivel == 0 { d.proyectos.get(grupo).map(|x| rojo(&x.nombre)).unwrap_or_default() } else { String::new() };
                    mapa.nodo(p, grupo, Nodo { titulo, ..Default::default() });
                }
            }
        }
        mapa
    }
}

/// Lo que se cuenta de un nodo. `tipo`: 0 hub · 1 elemento · 2 hecho.
#[derive(Default)]
struct Nodo {
    tipo: u8,
    titulo: String,
    /// Para «Leer»; vacío si no se puede.
    id: String,
    detalle: String,
    /// Fecha en segundos (0: sin fecha).
    m: i64,
}

// ---------- Archivos ----------

pub fn archivos(entrada: &constelacion::Resultado, calidad: u8, leer: bool) -> Value {
    let recorte = capa::Recorte { max: tope(calidad), ..Default::default() };
    let (visibles, ocultas) = capa::recortar(&entrada.archivos, false, &recorte);
    let d = capa::disponer_de(&entrada.archivos, &visibles, &entrada.menciones);
    let mapa = Mapa::cerebro(&d, 1.0, salto_piel(calidad), |i| {
        let a = &entrada.archivos[i];
        Nodo { tipo: 1, titulo: rojo(&a.titulo), id: relativa(a), detalle: a.carpeta.clone(), m: a.mtime_ns / 1_000_000_000 }
    });
    let mut v = mapa.json("archivos", leer, visibles.len() + ocultas.len(), visibles.len());
    // Las que no se dibujan también se buscan y se leen: `[título, id]`.
    v["ocultas"] = ocultas.iter().map(|&i| json!([rojo(&entrada.archivos[i].titulo), relativa(&entrada.archivos[i])])).collect();
    v
}

// ---------- Memoria ----------

/// Identificador de una pieza de memoria: nunca su ruta.
fn id_memoria(it: &constelacion_memoria::Item) -> String {
    format!("m:{:016x}", capa::fnv(if it.ruta.is_empty() { &it.texto } else { &it.ruta }))
}

/// ¿El archivo está dentro de la bóveda? Lo de fuera (p. ej. `~/.claude`) se ve en el mapa pero no se lee desde el teléfono.
fn en_boveda(ruta: &str, boveda: &Ruta) -> bool {
    let clave = |p: &str| capa::clave_abs(p).trim_start_matches("//?/").trim_end_matches('/').to_string();
    clave(ruta).starts_with(&format!("{}/", clave(&boveda.to_string_lossy())))
}

pub fn memoria(mut items: Vec<constelacion_memoria::Item>, boveda: &Ruta, calidad: u8, leer: bool) -> Value {
    let total = items.len();
    items.truncate(tope(calidad));
    for it in &mut items {
        // El ámbito «Claude: <nombre>» ya viene legible; si acaso llegara un slug con la ruta del PC, no se manda.
        if let Some(nombre) = it.ambito.strip_prefix("Claude: ")
            && constelacion_memoria::parece_slug_ruta(nombre) {
                let limpio = constelacion_memoria::nombre_del_slug(nombre);
                it.ambito = if limpio.is_empty() { "Claude".into() } else { format!("Claude: {limpio}") };
            }
    }
    let notas = constelacion_memoria::como_notas(&items);
    let todas: Vec<usize> = (0..notas.len()).collect();
    let d = capa::disponer_de(&notas, &todas, &[]);
    let mapa = Mapa::cerebro(&d, constelacion_memoria::COMPACTO as f32, salto_piel(calidad), |i| {
        let (it, nota) = (&items[i], &notas[i]);
        let hecho = it.clase == "hecho";
        let titulo = if hecho && !leer { format!("Hecho · {}", it.cuando) } else { rojo(&nota.titulo) };
        let id = if hecho || en_boveda(&it.ruta, boveda) { id_memoria(it) } else { String::new() };
        Nodo { tipo: if hecho { 2 } else { 1 }, titulo, id, detalle: format!("{} · {}", it.ambito, it.clase), m: nota.mtime_ns / 1_000_000_000 }
    });
    mapa.json("memoria", leer, total, items.len())
}

// ---------- Historial ----------

fn id_hecho(texto: &str) -> String {
    format!("h:{:016x}", capa::fnv(texto))
}

pub fn historial(mut convs: Vec<constelacion_historial::Conversacion>, hechos: &[constelacion_historial::Hecho], calidad: u8, leer: bool) -> Value {
    let total = convs.len();
    convs.sort_by_key(|c| std::cmp::Reverse(c.actualizada));
    convs.truncate(tope(calidad));
    let v = constelacion_historial::disponer(&convs, hechos, &[]);
    let texto = |x: &Value| x.as_str().unwrap_or("").to_string();
    let lista = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    let mut mapa = Mapa {
        grupos: lista("proyectos").iter().map(|p| json!({"n": rojo(&texto(&p["n"])), "hue": p["hue"]})).collect(),
        aristas: ["hilos", "anclas", "compartidos"].iter().flat_map(|k| lista(k)).filter_map(|a| Some([u32::try_from(a[0].as_u64()?).ok()?, u32::try_from(a[1].as_u64()?).ok()?])).collect(),
        ..Default::default()
    };
    for n in lista("nodos") {
        let num = |k: usize| n[k].as_f64().unwrap_or(0.0);
        let (p, tipo, grupo, k) = ([decima(num(0) as f32), decima(num(1) as f32), decima(num(2) as f32)], num(3) as u8, num(4) as usize, num(5));
        match tipo {
            1 => {
                let c = &v["conversaciones"][k as usize];
                let titulo = Some(texto(&c["t"])).filter(|t| !t.is_empty()).unwrap_or_else(|| "(sin título)".into());
                let detalle = format!("{} mensajes", c["mensajes"].as_u64().unwrap_or(0));
                mapa.nodo(p, grupo, Nodo { tipo: 1, titulo, id: format!("c:{}", texto(&c["id"])), detalle, m: c["creada"].as_i64().unwrap_or(0) / 1000 });
            }
            2 => {
                let h = &hechos[k as usize];
                let titulo = if leer { rojo(&h.texto).chars().take(60).collect() } else { format!("Hecho · {}", h.fecha) };
                mapa.nodo(p, grupo, Nodo { tipo: 2, titulo, id: id_hecho(&h.texto), detalle: "hecho".into(), m: 0 });
            }
            _ => {
                let titulo = mapa.grupos.get(grupo).map(|g| texto(&g["n"])).unwrap_or_default();
                mapa.nodo(p, grupo, Nodo { titulo, ..Default::default() });
            }
        }
    }
    mapa.json("historial", leer, total, convs.len())
}

/// Conversaciones y hechos tal como los junta la constelación del PC.
fn datos_historial(db: &Ruta, global: &Ruta, abiertas: Vec<String>) -> (Vec<constelacion_historial::Conversacion>, Vec<constelacion_historial::Hecho>) {
    let convs = constelacion_historial::conversaciones(db).unwrap_or_default();
    let mut carpetas: Vec<String> = convs.iter().map(|c| c.carpeta.clone()).chain(abiertas).collect();
    carpetas.sort_by_key(|c| c.to_lowercase());
    carpetas.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    let hechos = constelacion_historial::hechos(&carpetas, global);
    (convs, hechos)
}

// ---------- MCP ----------

/// De lo que ve el panel MCP del PC, solo nombre, estado, quién lo tiene y los nombres de las herramientas usadas.
pub fn herramientas(panel: &Value, usos: &std::collections::BTreeMap<String, Vec<Value>>, leer: bool) -> Value {
    let norm = |n: &str| n.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect::<String>();
    let servidores: Vec<Value> = panel["mcp"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| {
            let nombre = s["nombre"].as_str().unwrap_or("");
            let herramientas: Vec<&Value> = usos.get(&norm(nombre)).into_iter().flatten().take(40).collect();
            json!({"nombre": nombre, "estado": s["estado"], "agentes": s["agentes"], "herramientas": herramientas})
        })
        .collect();
    json!({"sector": "mcp", "leer": leer, "servidores": servidores})
}

// ---------- HTTP ----------

#[derive(Deserialize, Default)]
pub struct CerebroQ {
    sesion: Option<String>,
    calidad: Option<u8>,
}

fn err(c: StatusCode, m: &'static str) -> Response {
    (c, m).into_response()
}

fn json_texto(s: &str) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], s.to_owned()).into_response()
}

fn entrada_memoria(est: &Compartido, ses: &crate::sesiones::Sesion, propios: Vec<crate::memoria::Hecho>, globales: Vec<crate::memoria::Hecho>, tareas: Value) -> constelacion_memoria::Entrada {
    constelacion_memoria::Entrada { home: est.home.clone(), carpeta: ses.carpeta.clone(), orq: est.orq.clone(), proyecto: propios, globales, tareas }
}

async fn items_memoria(est: &Compartido, sesion: Option<&str>) -> Option<Vec<constelacion_memoria::Item>> {
    let ses = est.sesion(sesion?)?;
    let (propios, globales) = ses.memoria.hechos().await;
    let entrada = entrada_memoria(est, &ses, propios, globales, ses.memoria.listar_tareas().await);
    tokio::task::spawn_blocking(move || constelacion_memoria::recolectar(&entrada)).await.ok()
}

// El diseño de Archivos del teléfono ya serializado. Caché propia: la del PC guarda un solo diseño y se pisarían.
/// (raíz, versión del índice, tope, lectura permitida)
type Llave = (String, u64, usize, bool);
static ULTIMO: Mutex<Option<(Llave, Arc<String>)>> = Mutex::new(None);

/// Marca de un archivo (fecha y tamaño); `None` si no está.
type Sello = Option<(std::time::SystemTime, u64)>;

fn sello(ruta: &Ruta) -> Sello {
    let m = std::fs::metadata(ruta).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// El Historial ya serializado: vale mientras la base no haya escrito nada, no cambien las pestañas y sus notas sigan igual.
struct Historial {
    /// (versión de la base, carpetas abiertas, tope, lectura permitida)
    llave: (u64, Vec<String>, usize, bool),
    sellos: Vec<(std::path::PathBuf, Sello)>,
    json: Arc<String>,
}
static HISTORIAL: Mutex<Option<Historial>> = Mutex::new(None);

/// Sin `db.vaciar()`: no se frena al PC por cada refresco; lo que aún no está en disco llega en el siguiente.
fn historial_cacheado(db: &Db, memoria: &Ruta, abiertas: Vec<String>, calidad: u8, leer: bool) -> Arc<String> {
    let llave = (db.version(), abiertas.clone(), tope(calidad), leer);
    let mut cache = HISTORIAL.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(h) = cache.as_ref()
        && h.llave == llave
        && h.sellos.iter().all(|(r, s)| sello(r) == *s)
    {
        return h.json.clone();
    }
    let global = memoria.join("global.md");
    let (convs, hechos) = datos_historial(&memoria.join("lince.db"), &global, abiertas.clone());
    let sellos = std::iter::once(global)
        .chain(convs.iter().map(|c| c.carpeta.clone()).chain(abiertas).map(|c| Ruta::new(&c).join(".lince").join("proyecto.md")))
        .map(|r| (r.clone(), sello(&r)))
        .collect();
    let json = Arc::new(historial(convs, &hechos, calidad, leer).to_string());
    *cache = Some(Historial { llave, sellos, json: json.clone() });
    json
}

pub async fn cerebro(State(est): State<Compartido>, Path(sector): Path<String>, Query(q): Query<CerebroQ>) -> Response {
    let (calidad, leer) = (q.calidad.unwrap_or(3), est.remoto.leer_notas());
    let r = match sector.as_str() {
        "archivos" => {
            // Solo el índice que ya hay en memoria: el teléfono nunca manda a reindexar.
            let Some((_, entrada)) = est.constelacion.indice(&est.carpeta_defecto) else { return Json(json!({"sector": "archivos", "calentando": true})).into_response() };
            let llave = (est.carpeta_defecto.to_string_lossy().to_lowercase(), entrada.version, tope(calidad), leer);
            if let Some((l, s)) = ULTIMO.lock().unwrap_or_else(PoisonError::into_inner).as_ref()
                && *l == llave
            {
                return json_texto(s);
            }
            let Ok(s) = tokio::task::spawn_blocking(move || Arc::new(archivos(&entrada, calidad, leer).to_string())).await else { return err(StatusCode::INTERNAL_SERVER_ERROR, "no se pudo armar") };
            *ULTIMO.lock().unwrap_or_else(PoisonError::into_inner) = Some((llave, s.clone()));
            return json_texto(&s);
        }
        "memoria" => {
            let Some(items) = items_memoria(&est, q.sesion.as_deref()).await else { return err(StatusCode::NOT_FOUND, "sesión desconocida") };
            let boveda = est.carpeta_defecto.clone();
            tokio::task::spawn_blocking(move || memoria(items, &boveda, calidad, leer)).await
        }
        "historial" => {
            let e2 = est.clone();
            let abiertas: Vec<String> = est.lista().iter().map(|s| s.carpeta.to_string_lossy().into_owned()).collect();
            let Ok(s) = tokio::task::spawn_blocking(move || historial_cacheado(&e2.db, &e2.orq.join("memoria"), abiertas, calidad, leer)).await else {
                return err(StatusCode::INTERNAL_SERVER_ERROR, "no se pudo armar");
            };
            return json_texto(&s);
        }
        "mcp" => {
            let Json(panel) = crate::api::mcp_api(State(est.clone())).await;
            let db = est.orq.join("memoria").join("lince.db");
            tokio::task::spawn_blocking(move || herramientas(&panel, &constelacion_historial::usos_mcp(&db).unwrap_or_default(), leer)).await
        }
        _ => return err(StatusCode::NOT_FOUND, "sector desconocido"),
    };
    match r {
        Ok(v) => Json(v).into_response(),
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "no se pudo armar"),
    }
}

#[derive(Deserialize)]
pub struct NotaQ {
    sector: String,
    /// De `id` en el mapa: la ruta relativa (Archivos) o un identificador. Nunca una ruta del PC.
    id: String,
    sesion: Option<String>,
}

type Fallo = (u16, &'static str);

/// Un `.md` de la bóveda con todas las barreras del lector del PC, sin la excepción de la carpeta de Lince. Entero y
/// redactado: quien lo sirve lo recorta.
fn documento(boveda: &Ruta, orq: &Ruta, ruta: &str) -> Result<(String, String), Fallo> {
    let datos = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Lince")).unwrap_or_default();
    let d = constelacion::leer_documento(&[boveda.to_path_buf()], orq, &datos, false, ruta)?;
    Ok((d.nombre, d.texto))
}

/// Archivos: el identificador tiene que ser una nota del índice actual.
pub fn nota_archivos(entrada: &constelacion::Resultado, boveda: &Ruta, orq: &Ruta, id: &str) -> Result<(String, String), Fallo> {
    let a = entrada.archivos.iter().find(|a| relativa(a) == id).ok_or((404, "esa nota no está en el cerebro"))?;
    documento(boveda, orq, &a.ruta).map(|(titulo, texto)| (titulo, recortar_bytes(texto)))
}

pub fn nota_memoria(items: &[constelacion_memoria::Item], boveda: &Ruta, orq: &Ruta, id: &str) -> Result<(String, String), Fallo> {
    let it = items.iter().find(|i| id_memoria(i) == id).ok_or((404, "esa memoria ya no existe"))?;
    if it.clase == "hecho" {
        return Ok(("Hecho".into(), recortar_bytes(it.texto.clone())));
    }
    if !en_boveda(&it.ruta, boveda) {
        return Err((403, "está fuera de la bóveda: léela en el PC"));
    }
    // Un archivo de memoria con credenciales no sale, ni siquiera redactado. Se mira el archivo ENTERO: `it.texto` viene
    // recortado a 40.000 caracteres y lo que se sirve a 64 KB, y una llave más abajo se escaparía.
    let (titulo, texto) = documento(boveda, orq, &it.ruta)?;
    if it.texto.contains(crate::secretos::MARCA) || texto.contains(crate::secretos::MARCA) {
        return Err((403, "tiene credenciales: léela en el PC"));
    }
    Ok((titulo, recortar_bytes(texto)))
}

pub async fn nota(State(est): State<Compartido>, Query(q): Query<NotaQ>) -> Response {
    if !est.remoto.leer_notas() {
        return err(StatusCode::FORBIDDEN, "la lectura desde el teléfono está apagada en el PC");
    }
    let (boveda, orq) = (est.carpeta_defecto.clone(), crate::fs::normalizar(&est.orq).unwrap_or_else(|| est.orq.clone()));
    let id = q.id;
    let r = match q.sector.as_str() {
        "archivos" => {
            let Some((_, entrada)) = est.constelacion.indice(&boveda) else { return err(StatusCode::NOT_FOUND, "el índice aún no está listo") };
            tokio::task::spawn_blocking(move || nota_archivos(&entrada, &boveda, &orq, &id)).await
        }
        "memoria" => {
            let Some(items) = items_memoria(&est, q.sesion.as_deref()).await else { return err(StatusCode::NOT_FOUND, "sesión desconocida") };
            tokio::task::spawn_blocking(move || nota_memoria(&items, &boveda, &orq, &id)).await
        }
        "historial" => {
            let e2 = est.clone();
            let abiertas: Vec<String> = est.lista().iter().map(|s| s.carpeta.to_string_lossy().into_owned()).collect();
            tokio::task::spawn_blocking(move || {
                let (_, hechos) = datos_historial(&e2.orq.join("memoria").join("lince.db"), &e2.orq.join("memoria").join("global.md"), abiertas);
                let h = hechos.iter().find(|h| id_hecho(&h.texto) == id).ok_or((404, "ese hecho ya no existe"))?;
                Ok(("Hecho".to_string(), recortar_bytes(rojo(&h.texto))))
            })
            .await
        }
        _ => return err(StatusCode::NOT_FOUND, "sector desconocido"),
    };
    match r {
        Ok(Ok((titulo, texto))) => Json(json!({"titulo": titulo, "texto": texto})).into_response(),
        Ok(Err((c, m))) => err(StatusCode::from_u16(c).unwrap_or(StatusCode::BAD_REQUEST), m),
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "error leyendo"),
    }
}

#[cfg(test)]
#[path = "movil_cerebros_tests.rs"]
mod tests;
