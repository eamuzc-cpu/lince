//! Graphify en la constelación (v19): condensa `graphify-out/graph.json` (hasta decenas de MB) en dos niveles.
//! Nivel 0: las 12 comunidades de más peso de cada grafo y cuánto se enlazan (se guarda en `const_graphify` por mtime y tamaño).
//! Nivel 1 (al pedirlo): hasta 80 comunidades y 120 nodos de documentos, conceptos y razones. Solo se leen los campos que se usan.
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

/// Un grafo más grande que esto no se abre.
pub const MAX_GRAFO: u64 = 64 * 1024 * 1024;
pub const TOP: usize = 12;
pub const TOP_DETALLE: usize = 80;
pub const NODOS_DETALLE: usize = 120;
/// Archivos distintos que se listan por comunidad en el detalle.
pub const MAX_FUENTES: usize = 60;

#[derive(Deserialize)]
struct Grafo {
    #[serde(default)]
    nodes: Vec<Nodo>,
    #[serde(default, alias = "edges")]
    links: Vec<Enlace>,
    #[serde(default)]
    built_at_commit: Option<String>,
}
#[derive(Deserialize)]
struct Nodo {
    id: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    community: Option<i64>,
    #[serde(default)]
    community_name: Option<String>,
    #[serde(default)]
    file_type: Option<String>,
    #[serde(default)]
    source_file: Option<String>,
}
#[derive(Deserialize)]
struct Enlace {
    source: String,
    target: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comunidad {
    pub nombre: String,
    /// Nodos que tiene.
    pub n: u32,
    /// Enlaces hacia otras comunidades.
    pub grado: u32,
    /// Los 3 nodos más conectados.
    pub dioses: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Resumen {
    pub nodos: u32,
    pub aristas: u32,
    pub comunidades: u32,
    pub top: Vec<Comunidad>,
    /// (comunidad a, comunidad b, enlaces) entre las de `top`.
    pub enlaces: Vec<(u16, u16, u32)>,
    pub commit: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NodoDetalle {
    pub nombre: String,
    pub comunidad: u16,
    pub tipo: String,
    /// Archivo de origen, relativo a la carpeta del grafo.
    pub fuente: Option<String>,
    pub grado: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ComunidadDetalle {
    #[serde(flatten)]
    pub comunidad: Comunidad,
    /// Rutas relativas de los archivos de sus nodos: sin repetir, ordenadas y como mucho `MAX_FUENTES`.
    pub fuentes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Detalle {
    pub comunidades: Vec<ComunidadDetalle>,
    pub nodos: Vec<NodoDetalle>,
    /// Enlaces entre los nodos de `nodos`.
    pub enlaces: Vec<(u16, u16)>,
}

fn limpio(s: &str) -> String {
    let corto: String = s.chars().filter(|c| !c.is_control()).take(80).collect();
    crate::secretos::redactar(&corto).into_owned()
}

struct Analisis {
    /// Grado de cada nodo (por índice).
    grado: Vec<u32>,
    /// Comunidad (posición en `orden`) de cada nodo.
    com: Vec<Option<usize>>,
    /// Comunidades de mayor a menor peso: nodos + enlaces hacia fuera.
    orden: Vec<Comunidad>,
    /// Enlaces como pares de índices de nodo.
    pares: Vec<(usize, usize)>,
}

fn analizar(g: &Grafo) -> Analisis {
    let indice: HashMap<&str, usize> = g.nodes.iter().enumerate().map(|(i, n)| (n.id.as_str(), i)).collect();
    let pares: Vec<(usize, usize)> = g.links.iter().filter_map(|l| Some((*indice.get(l.source.as_str())?, *indice.get(l.target.as_str())?))).filter(|(a, b)| a != b).collect();
    let mut grado = vec![0u32; g.nodes.len()];
    let mut externo: HashMap<i64, u32> = HashMap::new();
    for &(a, b) in &pares {
        grado[a] += 1;
        grado[b] += 1;
        if let (Some(ca), Some(cb)) = (g.nodes[a].community, g.nodes[b].community)
            && ca != cb
        {
            *externo.entry(ca).or_default() += 1;
            *externo.entry(cb).or_default() += 1;
        }
    }
    let mut miembros: HashMap<i64, Vec<usize>> = HashMap::new();
    for (i, n) in g.nodes.iter().enumerate() {
        if let Some(c) = n.community {
            miembros.entry(c).or_default().push(i);
        }
    }
    let mut ids: Vec<i64> = miembros.keys().copied().collect();
    let peso = |c: &i64| miembros[c].len() as u64 + u64::from(externo.get(c).copied().unwrap_or(0));
    ids.sort_by(|a, b| peso(b).cmp(&peso(a)).then(a.cmp(b)));
    let mut com = vec![None; g.nodes.len()];
    let orden = ids
        .iter()
        .enumerate()
        .map(|(pos, c)| {
            let m = &miembros[c];
            for &i in m {
                com[i] = Some(pos);
            }
            let mut dioses = m.clone();
            dioses.sort_by(|a, b| grado[*b].cmp(&grado[*a]).then(a.cmp(b)));
            let nombre = m.iter().find_map(|&i| g.nodes[i].community_name.as_deref().filter(|s| !s.trim().is_empty())).map_or_else(|| format!("Comunidad {c}"), limpio);
            Comunidad {
                nombre,
                n: u32::try_from(m.len()).unwrap_or(u32::MAX),
                grado: externo.get(c).copied().unwrap_or(0),
                dioses: dioses.iter().take(3).map(|&i| limpio(&g.nodes[i].label)).collect(),
            }
        })
        .collect();
    Analisis { grado, com, orden, pares }
}

fn leer_grafo(json: &[u8]) -> Result<Grafo, String> {
    let sin_bom = json.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(json);
    serde_json::from_slice(sin_bom).map_err(|e| format!("graph.json no válido: {e}"))
}

pub fn resumir(json: &[u8]) -> Result<Resumen, String> {
    let g = leer_grafo(json)?;
    let a = analizar(&g);
    let mut entre: HashMap<(u16, u16), u32> = HashMap::new();
    for &(x, y) in &a.pares {
        if let (Some(cx), Some(cy)) = (a.com[x], a.com[y])
            && cx != cy
            && cx < TOP
            && cy < TOP
        {
            *entre.entry((cx.min(cy) as u16, cx.max(cy) as u16)).or_default() += 1;
        }
    }
    let mut enlaces: Vec<(u16, u16, u32)> = entre.into_iter().map(|((x, y), n)| (x, y, n)).collect();
    enlaces.sort_unstable();
    Ok(Resumen {
        nodos: u32::try_from(g.nodes.len()).unwrap_or(u32::MAX),
        aristas: u32::try_from(g.links.len()).unwrap_or(u32::MAX),
        comunidades: u32::try_from(a.orden.len()).unwrap_or(u32::MAX),
        top: a.orden.into_iter().take(TOP).collect(),
        enlaces,
        commit: g.built_at_commit.clone(),
    })
}

pub fn detallar(json: &[u8]) -> Result<Detalle, String> {
    let g = leer_grafo(json)?;
    let a = analizar(&g);
    // La fuente tal como se publica: relativa a la carpeta del grafo, con `/` y nunca saliendo de ella.
    let fuente = |i: usize| g.nodes[i].source_file.as_deref().filter(|s| !s.is_empty() && !s.contains("..")).map(|s| s.replace('\\', "/"));
    let mut cands: Vec<usize> = (0..g.nodes.len())
        .filter(|&i| matches!(g.nodes[i].file_type.as_deref(), Some("document" | "concept" | "rationale")) && a.com[i].is_some_and(|c| c < TOP_DETALLE))
        .collect();
    // Los documentos primero (se pueden abrir), después por conexiones.
    cands.sort_by_key(|&i| (g.nodes[i].file_type.as_deref() != Some("document"), std::cmp::Reverse(a.grado[i]), i));
    cands.truncate(NODOS_DETALLE);
    let posicion: HashMap<usize, u16> = cands.iter().enumerate().map(|(k, &i)| (i, k as u16)).collect();
    let mut enlaces: Vec<(u16, u16)> = a.pares.iter().filter_map(|(x, y)| Some((*posicion.get(x)?, *posicion.get(y)?))).map(|(x, y)| (x.min(y), x.max(y))).collect();
    enlaces.sort_unstable();
    enlaces.dedup();
    let nodos = cands
        .iter()
        .map(|&i| NodoDetalle {
            nombre: limpio(&g.nodes[i].label),
            comunidad: a.com[i].unwrap_or(0) as u16,
            tipo: g.nodes[i].file_type.clone().unwrap_or_default(),
            fuente: fuente(i),
            grado: a.grado[i],
        })
        .collect();
    // Los archivos de cada comunidad salen de todos sus nodos, no solo de los que entran en `nodos`.
    let mut por_comunidad: Vec<Vec<String>> = vec![Vec::new(); a.orden.len()];
    for (i, c) in a.com.iter().enumerate() {
        if let Some(c) = *c
            && let Some(f) = fuente(i)
        {
            por_comunidad[c].push(f);
        }
    }
    let comunidades: Vec<ComunidadDetalle> = a
        .orden
        .into_iter()
        .take(TOP_DETALLE)
        .enumerate()
        .map(|(pos, comunidad)| {
            let mut fuentes = por_comunidad.get_mut(pos).map(std::mem::take).unwrap_or_default();
            fuentes.sort_unstable();
            fuentes.dedup();
            fuentes.truncate(MAX_FUENTES);
            ComunidadDetalle { comunidad, fuentes }
        })
        .collect();
    Ok(Detalle { comunidades, nodos, enlaces })
}

// ---------- dónde están los grafos ----------

#[derive(Debug, Clone, PartialEq)]
pub struct Encontrado {
    /// Proyecto de la constelación (primera carpeta bajo la raíz).
    pub proyecto: String,
    /// Carpeta que contiene `graphify-out`, relativa a la raíz con `/` (vacía = la raíz).
    pub carpeta: String,
    pub grafo: PathBuf,
}

/// Busca `graphify-out/graph.json` en la raíz, en cada proyecto y en sus subcarpetas directas.
/// Nunca sigue uniones ni enlaces simbólicos: ni al recorrer las carpetas ni al dar con el grafo (si `graphify-out`,
/// `graph.json` o `GRAPH_REPORT.md` son enlaces, se ignoran).
pub fn buscar(raiz: &Path, excluidas: &[PathBuf]) -> Vec<Encontrado> {
    let clave = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    let excl: Vec<String> = excluidas.iter().map(|p| clave(p)).collect();
    /// El `graph.json` de `dir/graphify-out`, si de verdad es un archivo (los enlaces no valen).
    fn grafo_de(dir: &Path) -> Option<PathBuf> {
        for e in std::fs::read_dir(dir).ok()?.flatten() {
            // `graphify-out` está entre las carpetas ignoradas del índice: aquí es justo lo que se busca, así que se
            // mira antes de aplicar la regla.
            if !e.file_name().to_string_lossy().eq_ignore_ascii_case("graphify-out") {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            if !m.is_dir() || crate::constelacion::es_enlace(&m) {
                continue;
            }
            let grafo = e.path().join("graph.json");
            let Ok(g) = std::fs::symlink_metadata(&grafo) else { continue };
            if g.is_file() && !crate::constelacion::es_enlace(&g) {
                return Some(grafo);
            }
        }
        None
    }
    let subcarpetas = |d: &Path| -> Vec<(String, PathBuf)> {
        let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.metadata().is_ok_and(|m| m.is_dir() && !crate::constelacion::es_enlace(&m)))
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            // La misma regla que el índice de notas (y las mismas excluidas).
            .filter(|(n, p)| !crate::constelacion::ignorada(p, n) && !excl.contains(&clave(p)))
            .collect();
        v.sort();
        v
    };
    let mut out = vec![];
    let mut mirar = |dir: &Path, proyecto: &str, carpeta: String| {
        if let Some(grafo) = grafo_de(dir) {
            out.push(Encontrado { proyecto: proyecto.to_string(), carpeta, grafo });
        }
    };
    mirar(raiz, "(raíz)", String::new());
    for (p, dir) in subcarpetas(raiz) {
        mirar(&dir, &p, p.clone());
        for (s, sub) in subcarpetas(&dir) {
            mirar(&sub, &p, format!("{p}/{s}"));
        }
    }
    out
}

/// El `GRAPH_REPORT.md` que acompaña al grafo, si existe y no es un enlace (nunca se sigue).
#[allow(dead_code)] // lo usa la API (`?grafo=`) al publicar cada grafo
pub fn informe(e: &Encontrado) -> Option<PathBuf> {
    let r = e.grafo.with_file_name("GRAPH_REPORT.md");
    let m = std::fs::symlink_metadata(&r).ok()?;
    (m.is_file() && !crate::constelacion::es_enlace(&m)).then_some(r)
}

// ---------- caché en SQLite ----------

fn nanos(m: &std::fs::Metadata) -> i64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX))
}

/// El resumen de un grafo: de la caché si no cambió `(mtime_ns, size)`; si no, se parsea y se guarda. `bool`: hubo que parsear.
/// Un `graph.json` que sea un enlace no se lee.
pub fn resumen_cacheado(db: &Path, e: &Encontrado) -> Result<(Resumen, bool), String> {
    let meta = std::fs::symlink_metadata(&e.grafo).map_err(|x| x.to_string())?;
    if crate::constelacion::es_enlace(&meta) {
        return Err("graph.json es un enlace: no se sigue".into());
    }
    if meta.len() > MAX_GRAFO {
        return Err("graph.json de más de 64 MB".into());
    }
    let (mtime, size, ruta) = (nanos(&meta), i64::try_from(meta.len()).unwrap_or(i64::MAX), e.grafo.to_string_lossy().into_owned());
    let c = Connection::open(db).map_err(|x| x.to_string())?;
    c.busy_timeout(Duration::from_secs(5)).map_err(|x| x.to_string())?;
    let previo: Option<String> = c
        .query_row("SELECT resumen_json FROM const_graphify WHERE ruta = ?1 AND mtime_ns = ?2 AND size = ?3", params![ruta, mtime, size], |r| r.get(0))
        .optional()
        .map_err(|x| x.to_string())?;
    if let Some(r) = previo.and_then(|j| serde_json::from_str(&j).ok()) {
        return Ok((r, false));
    }
    let r = resumir(&std::fs::read(&e.grafo).map_err(|x| x.to_string())?)?;
    c.execute(
        "INSERT OR REPLACE INTO const_graphify (ruta, proyecto, mtime_ns, size, resumen_json) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![ruta, e.proyecto, mtime, size, serde_json::to_string(&r).map_err(|x| x.to_string())?],
    )
    .map_err(|x| x.to_string())?;
    Ok((r, true))
}

#[cfg(test)]
#[path = "constelacion_graphify_tests.rs"]
mod tests;
