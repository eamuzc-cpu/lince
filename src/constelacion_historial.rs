//! Constelación de Historial (v19): las conversaciones de `lince.db` y los hechos `<recordar>` de cada proyecto como una
//! galaxia espiral: un brazo por carpeta, la conversación más antigua junto al núcleo y la más reciente en el borde, los hechos
//! orbitando su conversación, hilos cronológicos y arcos entre conversaciones que tocaron los mismos archivos. Solo lectura,
//! con textos redactados.
use crate::constelacion_layout as capa;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
    time::Duration,
};

const MAX_ARCHIVOS: usize = 20;
const VECINOS: usize = 5;
const MAX_HECHOS: usize = 600;
/// Tope de lectura de cada archivo de hechos: 512 KB bastan para cientos de líneas y evitan cargar un archivo enorme.
const MAX_BYTES_HECHOS: u64 = 512 * 1024;

/// Radio del hub del proyecto: el arranque interior de su brazo.
const R_HUB: f32 = 28.0;
/// El disco de conversaciones va de este radio interior…
const R_MIN: f32 = 40.0;
/// …a este borde exterior (la más reciente).
const R_MAX: f32 = 260.0;
const R_MEDIO: f32 = (R_MIN + R_MAX) / 2.0;
/// Paso mínimo a lo largo del brazo entre dos conversaciones (deja sitio al zigzag lateral).
const PASO: f32 = 12.0;
/// Medio zigzag lateral: separa vecinas sin sacarlas del brazo.
const LATERAL: f32 = 1.2;
const AUREO: f32 = 2.399_963;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Conversacion {
    pub id: String,
    pub sesion: String,
    pub titulo: String,
    pub carpeta: String,
    pub creada: i64,
    pub actualizada: i64,
    pub estado: String,
    pub mensajes: u32,
    /// Rutas absolutas de lo que tocó (primero los `.md`), como mucho 20.
    pub archivos: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Hecho {
    pub texto: String,
    pub fecha: String,
    /// Carpeta del proyecto; vacía = memoria global.
    pub carpeta: String,
    pub sesion: String,
}

fn absoluta(carpeta: &str, ruta: &str) -> String {
    let r = ruta.replace('/', "\\");
    if r.get(1..2) == Some(":") || r.starts_with("\\\\") { r } else { format!("{}\\{r}", carpeta.trim_end_matches('\\')) }
}

/// Conversaciones vivas con su número de mensajes y los archivos que tocaron. Usa el índice parcial `eventos_tipo_conv`
/// (la condición `tipo IN (…)` repite la del índice para que SQLite lo elija).
pub fn conversaciones(db: &Path) -> rusqlite::Result<Vec<Conversacion>> {
    let c = Connection::open(db)?;
    c.busy_timeout(Duration::from_secs(5))?;
    let mut st = c.prepare("SELECT id, sesion_id, titulo, carpeta, creada, actualizada, estado FROM conversaciones WHERE borrada IS NULL ORDER BY creada")?;
    let mut v: Vec<Conversacion> = st
        .query_map([], |r| {
            Ok(Conversacion { id: r.get(0)?, sesion: r.get(1)?, titulo: r.get(2)?, carpeta: r.get(3)?, creada: r.get(4)?, actualizada: r.get(5)?, estado: r.get(6)?, ..Default::default() })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let indice: HashMap<String, usize> = v.iter().enumerate().map(|(i, x)| (x.id.clone(), i)).collect();
    let mut st = c.prepare("SELECT conversacion_id, COUNT(*) FROM eventos WHERE tipo IN ('tocado', 'memoria', 'chat') AND tipo = 'chat' GROUP BY conversacion_id")?;
    for fila in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))?.flatten() {
        if let Some(&i) = indice.get(&fila.0) {
            v[i].mensajes = fila.1;
        }
    }
    let mut st = c.prepare("SELECT conversacion_id, payload_json FROM eventos WHERE tipo IN ('tocado', 'memoria', 'chat') AND tipo = 'tocado'")?;
    let mut vistos: HashSet<(usize, String)> = HashSet::new();
    for (id, payload) in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.flatten() {
        let Some(&i) = indice.get(&id) else { continue };
        let Some(ruta) = serde_json::from_str::<Value>(&payload).ok().and_then(|p| p["ruta"].as_str().map(str::to_string)) else { continue };
        let abs = absoluta(&v[i].carpeta, &ruta);
        if vistos.insert((i, abs.to_lowercase())) {
            v[i].archivos.push(abs);
        }
    }
    for x in &mut v {
        x.archivos.sort_by_key(|a| !a.to_lowercase().ends_with(".md"));
        x.archivos.truncate(MAX_ARCHIVOS);
    }
    Ok(v)
}

/// Herramientas MCP que algún agente usó: servidor → `[{nombre, usos}]`, la más usada primero. Solo lee el nombre.
pub fn usos_mcp(db: &Path) -> rusqlite::Result<BTreeMap<String, Vec<Value>>> {
    let c = Connection::open(db)?;
    c.busy_timeout(Duration::from_secs(5))?;
    let mut st = c.prepare(
        "SELECT json_extract(payload_json, '$.nombre') AS n, COUNT(*) AS u FROM eventos \
         WHERE tipo = 'herramienta' AND payload_json LIKE '%\"mcp\\_\\_%' ESCAPE '\\' AND json_valid(payload_json) GROUP BY n ORDER BY u DESC, n",
    )?;
    let mut out: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (nombre, usos) in st.query_map([], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, u32>(1)?)))?.flatten() {
        let Some((servidor, herramienta)) = nombre.as_deref().and_then(|n| n.strip_prefix("mcp__")).and_then(|n| n.split_once("__")) else { continue };
        out.entry(servidor.to_string()).or_default().push(json!({"nombre": herramienta, "usos": usos}));
    }
    Ok(out)
}

/// ¿Es una carpeta utilizable como base de `<carpeta>/.lince/proyecto.md`? Vacía, solo espacios o relativa (que se
/// resolvería contra el directorio de trabajo) no sirven.
fn carpeta_absoluta(carpeta: &str) -> bool {
    let c = carpeta.trim();
    !c.is_empty() && (c.get(1..2) == Some(":") || c.starts_with("\\\\") || c.starts_with('/'))
}

/// Texto del archivo, como mucho `MAX_BYTES_HECHOS` (los primeros bytes, aunque corten un carácter UTF-8).
fn leer_tope(ruta: &Path) -> String {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(ruta) else {
        return String::new();
    };
    let mut buf = Vec::new();
    if f.by_ref().take(MAX_BYTES_HECHOS).read_to_end(&mut buf).is_err() {
        return String::new();
    }
    String::from_utf8_lossy(&buf).into_owned()
}

/// Hechos vigentes de `<carpeta>/.lince/proyecto.md` de cada carpeta con conversaciones y de la memoria global (los más nuevos).
pub fn hechos(carpetas: &[String], global: &Path) -> Vec<Hecho> {
    let leer = |ruta: &Path, carpeta: &str| -> Vec<Hecho> {
        leer_tope(ruta)
            .lines()
            .filter_map(crate::memoria::de_linea)
            .filter(|h| !h.caducado)
            .map(|h| Hecho { texto: h.texto, fecha: if h.cuando.is_empty() { h.fecha } else { h.cuando }, carpeta: carpeta.to_string(), sesion: h.sesion })
            .collect()
    };
    let mut v = leer(global, "");
    for c in carpetas {
        if !carpeta_absoluta(c) {
            continue;
        }
        v.extend(leer(&Path::new(c).join(".lince").join("proyecto.md"), c));
    }
    v.sort_by(|a, b| b.fecha.cmp(&a.fecha));
    v.truncate(MAX_HECHOS);
    v
}

fn nombre_de(carpeta: &str) -> String {
    if carpeta.is_empty() {
        return "Memoria global".into();
    }
    carpeta.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(carpeta).to_string()
}

/// Curvatura de la espiral (radianes por unidad de radio). Una vuelta entera ya lee como galaxia; si un brazo lleva muchas
/// conversaciones se enrosca más para que quepan sin encimarse, pero nunca tanto que dos espiras queden a menos de 9 u.
fn curvatura(conversaciones: usize) -> f32 {
    let vuelta = std::f32::consts::TAU / R_MAX;
    let necesaria = if conversaciones > 1 {
        // El arco entre vecinas vale ≈ k·(R²max − R²min)/(2(m−1)); con `PASO` de holgura caben todas.
        2.0 * PASO * (conversaciones - 1) as f32 / (R_MAX * R_MAX - R_MIN * R_MIN)
    } else {
        0.0
    };
    vuelta.max(necesaria).min(std::f32::consts::TAU / 9.0)
}

/// Punto de un brazo: radio `r` y un pequeño `lateral` (zigzag) sobre la perpendicular, en el plano XZ.
fn espiral(inicio: f32, k: f32, r: f32, lateral: f32) -> (f32, f32) {
    let (s, c) = (inicio + k * r).sin_cos();
    (r * c - lateral * s, r * s + lateral * c)
}

/// Alabeo del disco: ondulación suave y determinista en Y (|y| ≤ 14,5, muy por debajo del tope de 25).
fn alabeo(x: f32, z: f32) -> f32 {
    (x * 0.0121).sin() * 7.0 + (z * 0.0097).cos() * 5.0 + ((x + z) * 0.021).sin() * 2.5
}

/// Disposición y JSON para la UI. `abiertas`: ids de las conversaciones que están en una pestaña.
pub fn disponer(convs: &[Conversacion], hechos: &[Hecho], abiertas: &[String]) -> Value {
    let clave = |c: &str| c.to_lowercase();
    let mut grupos: BTreeMap<String, (String, Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for (i, c) in convs.iter().enumerate() {
        grupos.entry(clave(&c.carpeta)).or_insert_with(|| (c.carpeta.clone(), vec![], vec![])).1.push(i);
    }
    for (i, h) in hechos.iter().enumerate() {
        grupos.entry(clave(&h.carpeta)).or_insert_with(|| (h.carpeta.clone(), vec![], vec![])).2.push(i);
    }
    let claves: Vec<&String> = grupos.keys().collect();
    let brazos = claves.len().max(1) as f32;
    // Un brazo por proyecto, repartidos por igual: el brazo i arranca en 2πi/n y gira siempre en el mismo sentido
    // (ángulo = inicio + k·radio). La curvatura se ajusta al brazo más cargado para que no se encimen sus conversaciones.
    let k = curvatura(grupos.values().map(|g| g.1.len()).max().unwrap_or(0));
    // nodos: x, y, z, tipo (0 hub · 1 conversación · 2 hecho), proyecto, índice en su lista
    let mut nodos: Vec<[f32; 6]> = vec![];
    let mut pos_conv: Vec<(f32, f32)> = vec![(0.0, 0.0); convs.len()];
    let mut nodo_conv = vec![u32::MAX; convs.len()];
    let mut hilos: Vec<[u32; 2]> = vec![];
    let mut anclas: Vec<[u32; 2]> = vec![];
    for (pi, kk) in claves.iter().enumerate() {
        let (_, cs, hs) = &grupos[*kk];
        let inicio = std::f32::consts::TAU * pi as f32 / brazos;
        let mut poner = |x: f32, z: f32, tipo: f32, idx: f32| -> u32 {
            nodos.push([x, alabeo(x, z), z, tipo, pi as f32, idx]);
            u32::try_from(nodos.len() - 1).unwrap_or(u32::MAX)
        };
        let (hx, hz) = espiral(inicio, k, R_HUB, 0.0);
        let hub = poner(hx, hz, 0.0, -1.0);
        // Del centro al borde: la conversación más antigua queda junto al núcleo y la más reciente en el borde exterior.
        let mut orden = cs.clone();
        orden.sort_by_key(|&i| (convs[i].creada, convs[i].id.clone()));
        let m = orden.len();
        let mut previo = hub;
        for (j, &i) in orden.iter().enumerate() {
            let r = if m == 1 {
                R_MEDIO
            } else {
                // Radios con paso de arco constante: así ninguna vecina queda a menos de `PASO` a lo largo del brazo.
                let t = j as f32 / (m - 1) as f32;
                (R_MIN * R_MIN + t * (R_MAX * R_MAX - R_MIN * R_MIN)).sqrt()
            };
            let lateral = if j % 2 == 0 { LATERAL } else { -LATERAL };
            let (x, z) = espiral(inicio, k, r, lateral);
            let id = poner(x, z, 1.0, i as f32);
            pos_conv[i] = (x, z);
            nodo_conv[i] = id;
            hilos.push([previo, id]);
            previo = id;
        }
        for (j, &h) in hs.iter().enumerate() {
            // Satélite: orbita (9–14 u) su conversación (la más reciente de su sesión) o, si no la hay, el hub del proyecto.
            let conv = cs.iter().copied().filter(|&i| !hechos[h].sesion.is_empty() && convs[i].sesion == hechos[h].sesion).max_by_key(|&i| (convs[i].actualizada, convs[i].creada));
            let (ax, az) = conv.map_or((hx, hz), |i| pos_conv[i]);
            let hsh = capa::fnv(&hechos[h].texto);
            let u = (hsh % 1_000_003) as f32 / 1_000_003.0;
            let v = ((hsh >> 21) % 1_009) as f32 / 1_009.0;
            let orbita = 9.0 + 5.0 * v;
            let ang = std::f32::consts::TAU * u + j as f32 * AUREO;
            let id = poner(ax + orbita * ang.cos(), az + orbita * ang.sin(), 2.0, h as f32);
            anclas.push([id, conv.map_or(hub, |i| nodo_conv[i])]);
        }
    }
    // Arcos entre conversaciones que tocaron los mismos archivos: los 5 vecinos más afines de cada una.
    let mut por_archivo: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, c) in convs.iter().enumerate() {
        for a in &c.archivos {
            por_archivo.entry(a.to_lowercase()).or_default().push(i);
        }
    }
    let mut comun: HashMap<(usize, usize), u32> = HashMap::new();
    for v in por_archivo.values().filter(|v| v.len() <= 40) {
        for (k, &a) in v.iter().enumerate() {
            for &b in &v[k + 1..] {
                *comun.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    let mut de: HashMap<usize, Vec<(u32, usize)>> = HashMap::new();
    for (&(a, b), &n) in &comun {
        de.entry(a).or_default().push((n, b));
        de.entry(b).or_default().push((n, a));
    }
    let mut compartidos: HashSet<(u32, u32, u32)> = HashSet::new();
    for (i, mut v) in de {
        v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for (n, j) in v.into_iter().take(VECINOS) {
            let (a, b) = (nodo_conv[i], nodo_conv[j]);
            compartidos.insert((a.min(b), a.max(b), n));
        }
    }
    let mut compartidos: Vec<(u32, u32, u32)> = compartidos.into_iter().collect();
    compartidos.sort_unstable();
    let red = |s: &str| crate::secretos::redactar(s).into_owned();
    json!({
        "proyectos": claves.iter().map(|k| {
            let carpeta = &grupos[*k].0;
            json!({"n": nombre_de(carpeta), "carpeta": carpeta, "c": grupos[*k].1.len(), "h": grupos[*k].2.len(), "lado": 0.0, "hue": (capa::fnv(&nombre_de(carpeta)) % 360) as u32})
        }).collect::<Vec<_>>(),
        "nodos": nodos,
        "conversaciones": convs.iter().map(|c| json!({"id": c.id, "t": red(&c.titulo), "creada": c.creada, "actualizada": c.actualizada, "estado": c.estado,
            "mensajes": c.mensajes, "abierta": abiertas.contains(&c.id), "archivos": c.archivos})).collect::<Vec<_>>(),
        "hechos": hechos.iter().map(|h| json!({"t": red(&h.texto), "fecha": h.fecha})).collect::<Vec<_>>(),
        "hilos": hilos, "anclas": anclas, "compartidos": compartidos,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(n: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("lince-hist-{n}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn base_con_datos(d: &Path) -> std::path::PathBuf {
        let ruta = d.join("lince.db");
        let _ = crate::db::Db::abrir(&ruta).unwrap();
        let c = Connection::open(&ruta).unwrap();
        for (id, ses, carpeta, creada, borrada) in [("c1", "s1", r"C:\p\uno", 100, None), ("c2", "s1", r"C:\p\uno", 200, None), ("c3", "s2", r"C:\p\dos", 300, None), ("c4", "s2", r"C:\p\dos", 400, Some(5))] {
            c.execute("INSERT INTO conversaciones (id, sesion_id, titulo, carpeta, creada, actualizada, borrada) VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6)", rusqlite::params![id, ses, format!("titulo {id}"), carpeta, creada, borrada]).unwrap();
        }
        let ev = |conv: &str, seq: i64, tipo: &str, payload: &str| {
            c.execute("INSERT INTO eventos (conversacion_id, seq, ts, tipo, payload_json) VALUES (?1, ?2, 0, ?3, ?4)", rusqlite::params![conv, seq, tipo, payload]).unwrap();
        };
        ev("c1", 1, "chat", "{}");
        ev("c1", 2, "chat", "{}");
        ev("c1", 3, "log", "{}");
        ev("c1", 4, "tocado", r#"{"ruta":"src/a.rs"}"#);
        ev("c1", 5, "tocado", r#"{"ruta":"README.md"}"#);
        ev("c1", 6, "tocado", r#"{"ruta":"README.md"}"#);
        ev("c2", 1, "tocado", r#"{"ruta":"readme.md"}"#);
        ev("c3", 1, "tocado", r#"{"ruta":"C:\\otro\\b.md"}"#);
        ev("c4", 1, "tocado", r#"{"ruta":"README.md"}"#);
        ruta
    }

    #[test]
    fn los_usos_mcp_salen_por_servidor_y_solo_con_nombres() {
        let d = temp_dir("mcp");
        let ruta = base_con_datos(&d);
        let c = Connection::open(&ruta).unwrap();
        for (seq, p) in [
            r#"{"nombre":"mcp__obsidian__leer","detalle":"secreto"}"#,
            r#"{"nombre":"mcp__obsidian__leer"}"#,
            r#"{"nombre":"mcp__claude_ai_Gmail__search_threads"}"#,
            r#"{"nombre":"Read","detalle":"mcp__falso__x"}"#,
        ]
        .iter()
        .enumerate()
        {
            c.execute("INSERT INTO eventos (conversacion_id, seq, ts, tipo, payload_json) VALUES ('c1', ?1, 0, 'herramienta', ?2)", rusqlite::params![20 + seq as i64, p]).unwrap();
        }
        let u = usos_mcp(&ruta).unwrap();
        assert_eq!(u.keys().collect::<Vec<_>>(), ["claude_ai_Gmail", "obsidian"]);
        assert_eq!(u["obsidian"], [json!({"nombre": "leer", "usos": 2})]);
    }

    #[test]
    fn las_conversaciones_traen_mensajes_y_archivos_sin_las_borradas() {
        let d = temp_dir("convs");
        let v = conversaciones(&base_con_datos(&d)).unwrap();
        assert_eq!(v.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["c1", "c2", "c3"], "la borrada no sale");
        assert_eq!(v[0].mensajes, 2);
        assert_eq!(v[0].archivos, [r"C:\p\uno\README.md", r"C:\p\uno\src\a.rs"], "sin repetidos, los .md primero");
        assert_eq!(v[2].archivos, [r"C:\otro\b.md"], "una ruta absoluta se respeta");
    }

    #[test]
    fn la_consulta_de_eventos_usa_el_indice_parcial() {
        let d = temp_dir("indice");
        let c = Connection::open(base_con_datos(&d)).unwrap();
        for sql in [
            "SELECT conversacion_id, COUNT(*) FROM eventos WHERE tipo IN ('tocado', 'memoria', 'chat') AND tipo = 'chat' GROUP BY conversacion_id",
            "SELECT conversacion_id, payload_json FROM eventos WHERE tipo IN ('tocado', 'memoria', 'chat') AND tipo = 'tocado'",
        ] {
            let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let plan: Vec<String> = st.query_map([], |r| r.get::<_, String>(3)).unwrap().flatten().collect();
            assert!(plan.iter().any(|p| p.contains("eventos_tipo_conv")), "{plan:?}");
        }
    }

    #[test]
    fn los_hechos_vienen_de_todos_los_proyectos_y_de_la_global_sin_los_caducados() {
        let d = temp_dir("hechos");
        let uno = d.join("uno");
        std::fs::create_dir_all(uno.join(".lince")).unwrap();
        std::fs::write(uno.join(".lince").join("proyecto.md"), "# Hechos\n- [2026-12-01] usa axum <!-- lince: Director 2026-12-01 10:00 s=s1 -->\n- [2026-11-01] viejo <!-- lince: caducado -->\n").unwrap();
        let global = d.join("global.md");
        std::fs::write(&global, "- [2026-12-05] del usuario\n").unwrap();
        let h = hechos(&[uno.to_string_lossy().into_owned(), d.join("no-existe").to_string_lossy().into_owned()], &global);
        assert_eq!(h.iter().map(|x| x.texto.as_str()).collect::<Vec<_>>(), ["del usuario", "usa axum"], "los más nuevos primero");
        assert_eq!(h[1].sesion, "s1");
        assert!(h[0].carpeta.is_empty());
    }

    #[test]
    fn la_disposicion_enlaza_hilos_archivos_comunes_y_hechos_a_su_conversacion() {
        let c = |id: &str, ses: &str, carpeta: &str, t: i64, arch: &[&str]| Conversacion { id: id.into(), sesion: ses.into(), carpeta: carpeta.into(), creada: t, actualizada: t, titulo: "nvapi-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH".into(), archivos: arch.iter().map(|s| s.to_string()).collect(), ..Default::default() };
        let convs = vec![c("a", "s1", r"C:\uno", 1, &["x.md", "y.md"]), c("b", "s1", r"C:\uno", 2, &["X.MD", "y.md"]), c("c", "s2", r"C:\dos", 3, &["y.md"])];
        let hechos = vec![Hecho { texto: "h".into(), carpeta: r"C:\uno".into(), sesion: "s1".into(), ..Default::default() }, Hecho { texto: "g".into(), ..Default::default() }];
        let j = disponer(&convs, &hechos, &["c".to_string()]);
        assert_eq!(j["proyectos"].as_array().unwrap().len(), 3, "uno, dos y la memoria global");
        let nodos = j["nodos"].as_array().unwrap();
        assert_eq!(nodos.len(), 3 + 3 + 2, "3 hubs, 3 conversaciones y 2 hechos");
        let nodo = |tipo: f64, idx: f64| nodos.iter().position(|n| n[3] == tipo && n[5] == idx).unwrap() as u64;
        let compartidos = j["compartidos"].as_array().unwrap();
        let par = |a: u64, b: u64| compartidos.iter().find(|e| (e[0] == a && e[1] == b) || (e[0] == b && e[1] == a)).map(|e| e[2].as_u64().unwrap());
        assert_eq!(par(nodo(1.0, 0.0), nodo(1.0, 1.0)), Some(2), "a y b comparten x e y (sin importar mayúsculas)");
        assert_eq!(par(nodo(1.0, 0.0), nodo(1.0, 2.0)), Some(1));
        let ancla = j["anclas"].as_array().unwrap().iter().find(|a| a[0] == nodo(2.0, 0.0)).unwrap();
        assert_eq!(ancla[1].as_u64().unwrap(), nodo(1.0, 1.0), "el hecho de s1 cuelga de la conversación más reciente de s1");
        assert_eq!(j["conversaciones"][2]["abierta"], true);
        assert!(!j.to_string().contains("abcdefghijklmnop"), "títulos redactados");
        for n in nodos {
            assert!(n.as_array().unwrap().iter().all(|x| x.as_f64().unwrap().is_finite()));
        }
    }

    fn conv(id: &str, carpeta: &str, t: i64) -> Conversacion {
        Conversacion { id: id.into(), sesion: format!("s{id}"), carpeta: carpeta.into(), creada: t, actualizada: t, ..Default::default() }
    }

    fn xyz(n: &Value) -> [f32; 3] {
        [n[0].as_f64().unwrap() as f32, n[1].as_f64().unwrap() as f32, n[2].as_f64().unwrap() as f32]
    }

    /// Radio en el plano del disco (XZ), que es el que marca la edad de la conversación.
    fn disco(n: &Value) -> f32 {
        let [x, _, z] = xyz(n);
        x.hypot(z)
    }

    fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
        (0..3).map(|e| (a[e] - b[e]).powi(2)).sum::<f32>().sqrt()
    }

    fn nodo_de(j: &Value, tipo: f64, idx: f64) -> u64 {
        j["nodos"].as_array().unwrap().iter().position(|n| n[3] == tipo && n[5] == idx).unwrap() as u64
    }

    #[test]
    fn los_hechos_leen_como_mucho_512_kb() {
        let d = temp_dir("tope");
        let global = d.join("global.md");
        let mut s = String::from("- [2026-12-01] primera\n");
        while s.len() < 512 * 1024 + 8192 {
            s.push_str("- [2026-11-01] relleno de relleno de relleno de relleno\n");
        }
        s.push_str("- [2026-12-06] cola que queda tras el tope\n");
        std::fs::write(&global, &s).unwrap();
        let h = hechos(&[], &global);
        assert_eq!(h.first().map(|x| x.texto.as_str()), Some("primera"), "lo leído se conserva");
        assert!(h.iter().all(|x| !x.texto.contains("cola")), "no se pasa de 512 KB");
    }

    struct DirActual(std::path::PathBuf);
    impl DirActual {
        fn ir(p: &Path) -> Self {
            let antes = std::env::current_dir().unwrap();
            std::env::set_current_dir(p).unwrap();
            Self(antes)
        }
    }
    impl Drop for DirActual {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.0);
        }
    }

    #[test]
    fn no_lee_el_proyecto_md_de_carpetas_vacias_o_relativas() {
        let d = temp_dir("relativa");
        std::fs::create_dir_all(d.join(".lince")).unwrap();
        std::fs::write(d.join(".lince").join("proyecto.md"), "- [2026-12-01] relativo al directorio de trabajo\n").unwrap();
        let global = d.join("global.md");
        std::fs::write(&global, "- [2026-12-05] del usuario\n").unwrap();
        let _volver = DirActual::ir(&d);
        // "." y ".." resolverían contra el directorio de trabajo, donde sí está `.lince\proyecto.md`.
        let h = hechos(&[String::new(), "   ".into(), ".".into(), "..".into(), "relativa".into()], &global);
        assert_eq!(h.iter().map(|x| x.texto.as_str()).collect::<Vec<_>>(), ["del usuario"]);
    }

    #[test]
    fn el_orden_cronologico_va_del_centro_al_borde_en_cada_brazo() {
        let mut convs = vec![];
        let mut t = 500;
        for p in 0..3 {
            for j in 0..6 {
                t -= 7; // llegan en orden inverso al cronológico
                convs.push(conv(&format!("c{p}-{j}"), &format!("C:\\p{p}"), t));
            }
        }
        let j = disponer(&convs, &[], &[]);
        let nodos = j["nodos"].as_array().unwrap();
        for p in 0..3 {
            let mut radios: Vec<(i64, f32)> = nodos
                .iter()
                .filter(|n| n[3] == 1.0 && n[4] == p as f64)
                .map(|n| (j["conversaciones"][n[5].as_f64().unwrap() as usize]["creada"].as_i64().unwrap(), disco(n)))
                .collect();
            assert_eq!(radios.len(), 6);
            radios.sort_by_key(|x| x.0);
            for w in radios.windows(2) {
                assert!(w[1].1 > w[0].1, "el radio debe crecer con la fecha: {radios:?}");
            }
            assert!((R_MIN - 1.0..=R_MIN + 5.0).contains(&radios[0].1), "la más antigua arranca en el interior: {}", radios[0].1);
            assert!((R_MAX - 1.0..=R_MAX + 1.0).contains(&radios[5].1), "la más reciente queda en el borde: {}", radios[5].1);
        }
    }

    #[test]
    fn una_sola_conversacion_va_a_media_distancia() {
        let j = disponer(&[conv("a", r"C:\uno", 1)], &[], &[]);
        let n = j["nodos"].as_array().unwrap().iter().find(|n| n[3] == 1.0).unwrap();
        assert!((disco(n) - R_MEDIO).abs() < 2.0, "a {} del centro", disco(n));
    }

    #[test]
    fn cada_proyecto_ocupa_un_brazo_aparte() {
        let n = 4usize;
        let convs: Vec<Conversacion> = (0..n).map(|i| conv(&format!("c{i}"), &format!("C:\\p{i}"), 100 + i as i64)).collect();
        let j = disponer(&convs, &[], &[]);
        let nodos = j["nodos"].as_array().unwrap();
        let mut ang = vec![];
        for p in 0..n {
            let h = nodos.iter().find(|x| x[3] == 0.0 && x[4] == p as f64).unwrap();
            let [x, _, z] = xyz(h);
            assert!((x.hypot(z) - R_HUB).abs() < 1.0, "el hub arranca el brazo por dentro");
            ang.push(z.atan2(x));
        }
        let sep = std::f32::consts::TAU / n as f32;
        for i in 0..n {
            let d = (ang[(i + 1) % n] - ang[i] + std::f32::consts::TAU) % std::f32::consts::TAU;
            assert!((d - sep).abs() < 0.1, "brazos a {d} rad (esperado {sep})");
        }
    }

    #[test]
    fn los_hechos_orbitan_su_conversacion_o_su_hub() {
        let mut convs = vec![conv("a", r"C:\uno", 10), conv("b", r"C:\uno", 20), conv("c", r"C:\dos", 30)];
        convs[0].sesion = "sa".into();
        convs[1].sesion = "sa".into();
        let hechos = vec![
            Hecho { texto: "con sesión".into(), carpeta: r"C:\uno".into(), sesion: "sa".into(), ..Default::default() },
            Hecho { texto: "sin sesión".into(), carpeta: r"C:\uno".into(), ..Default::default() },
            Hecho { texto: "de dos".into(), carpeta: r"C:\dos".into(), sesion: "sc".into(), ..Default::default() },
            Hecho { texto: "global".into(), ..Default::default() },
        ];
        let j = disponer(&convs, &hechos, &[]);
        let nodos = j["nodos"].as_array().unwrap();
        let hub = |p: f64| nodos.iter().position(|n| n[3] == 0.0 && n[4] == p).unwrap() as u64;
        // "" (memoria global) < r"C:\dos" < r"C:\uno" en el mapa ordenado.
        let ancla = |h: f64| -> u64 {
            let id = nodo_de(&j, 2.0, h);
            j["anclas"].as_array().unwrap().iter().find(|a| a[0].as_u64() == Some(id)).unwrap()[1].as_u64().unwrap()
        };
        assert_eq!(ancla(0.0), nodo_de(&j, 1.0, 1.0), "cuelga de la conversación más reciente de su sesión");
        assert_eq!(ancla(1.0), hub(2.0), "sin sesión, del hub del proyecto");
        assert_eq!(ancla(2.0), nodo_de(&j, 1.0, 2.0));
        assert_eq!(ancla(3.0), hub(0.0), "la global cuelga del hub de la memoria global");
        for h in 0..hechos.len() {
            let d = dist(xyz(&nodos[ancla(h as f64) as usize]), xyz(&nodos[nodo_de(&j, 2.0, h as f64) as usize]));
            assert!((9.0..=15.0).contains(&d), "el satélite {h} está a {d} de su ancla");
        }
    }

    #[test]
    fn la_galaxia_es_finita_plana_y_centrada() {
        let mut convs = vec![];
        let mut t = 0;
        for (p, n) in [1usize, 3, 6, 10].into_iter().enumerate() {
            for j in 0..n {
                t += 3;
                convs.push(conv(&format!("c{p}-{j}"), &format!("C:\\p{p}"), t));
            }
        }
        let j = disponer(&convs, &[], &[]);
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for n in j["nodos"].as_array().unwrap() {
            let p = xyz(n);
            for (e, x) in p.iter().enumerate() {
                assert!(x.is_finite());
                lo[e] = lo[e].min(*x);
                hi[e] = hi[e].max(*x);
            }
        }
        assert!(lo[1] >= -25.0 && hi[1] <= 25.0, "disco fino: y de {} a {}", lo[1], hi[1]);
        for e in 0..3 {
            let c = (lo[e] + hi[e]) / 2.0;
            assert!(c.abs() < 40.0, "centro {c} en el eje {e} (caja {lo:?}..{hi:?})");
        }
    }

    #[test]
    fn doscientas_conversaciones_en_tres_proyectos_no_se_encimen() {
        let mut convs = vec![];
        let mut t = 0;
        for (p, n) in [100usize, 60, 40].into_iter().enumerate() {
            for j in 0..n {
                t += 1;
                convs.push(conv(&format!("c{p}-{j}"), &format!("C:\\p{p}"), t));
            }
        }
        let j = disponer(&convs, &[], &[]);
        let ps: Vec<[f32; 3]> = j["nodos"].as_array().unwrap().iter().filter(|n| n[3] == 1.0).map(xyz).collect();
        assert_eq!(ps.len(), 200);
        let mut minimo = f32::MAX;
        for a in 0..ps.len() {
            for b in a + 1..ps.len() {
                minimo = minimo.min(dist(ps[a], ps[b]));
            }
        }
        assert!(minimo >= 8.0, "dos conversaciones a {minimo}");
    }
}
