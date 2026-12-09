use super::*;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU32, Ordering};

fn temp_dir(test: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-graphify-{test}-{}-{nanos}-{n}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn escribir(base: &Path, rel: &str, contenido: &str) -> PathBuf {
    let p = base.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, contenido).unwrap();
    p
}

/// Grafo de juguete: 6 nodos, 4 comunidades con pesos distintos.
/// orden: comunidad 2 (nodos + 3 enlaces hacia fuera = 5), 1 (4), 3 (2), 4 (1).
fn pequeno() -> Value {
    json!({
        "built_at_commit": "abc123",
        "nodes": [
            {"id": "a", "label": "A1", "community": 1, "community_name": "Alfa"},
            {"id": "b", "label": "B1", "community": 1},
            {"id": "c", "label": "C1", "community": 2},
            {"id": "d", "label": "D1", "community": 2},
            {"id": "e", "label": "E1", "community": 3, "community_name": "   "},
            {"id": "f", "label": "F1", "community": 4}
        ],
        "links": [
            {"source": "a", "target": "b"},
            {"source": "a", "target": "c"},
            {"source": "b", "target": "c"},
            {"source": "c", "target": "d"},
            {"source": "d", "target": "e"}
        ]
    })
}

fn un_nodo() -> Value {
    json!({
        "nodes": [{"id": "solo", "label": "Solo", "community": 1, "community_name": "Única"}],
        "links": []
    })
}

// ---------- resumir ----------

#[test]
fn resumir_ordena_comunidades_por_peso_y_nombra_con_community_name_o_comunidad_n() {
    let r = resumir(pequeno().to_string().as_bytes()).unwrap();
    assert_eq!((r.nodos, r.aristas, r.comunidades), (6, 5, 4));
    assert_eq!(r.commit.as_deref(), Some("abc123"));
    let nombres: Vec<&str> = r.top.iter().map(|c| c.nombre.as_str()).collect();
    assert_eq!(nombres, ["Comunidad 2", "Alfa", "Comunidad 3", "Comunidad 4"]);
    // Peso y grado hacia fuera.
    assert_eq!((r.top[0].n, r.top[0].grado), (2, 3));
    assert_eq!((r.top[1].n, r.top[1].grado), (2, 2));
    assert_eq!((r.top[2].n, r.top[2].grado), (1, 1));
    assert_eq!((r.top[3].n, r.top[3].grado), (1, 0));
}

#[test]
fn resumir_dioses_son_los_tres_nodos_mas_conectados() {
    let r = resumir(pequeno().to_string().as_bytes()).unwrap();
    // Comunidad 2: C1 (grado 3) y D1 (grado 2), solo hay dos miembros.
    assert_eq!(r.top[0].dioses, ["C1", "D1"]);
    // Comunidad 1: A1 y B1 empatan a 2; el desempate es por orden del nodo.
    assert_eq!(r.top[1].dioses, ["A1", "B1"]);
    assert_eq!(r.top[2].dioses, ["E1"]);
    assert_eq!(r.top[3].dioses, ["F1"]);

    // Con más de tres, solo salen los tres primeros.
    let g = json!({
        "nodes": [
            {"id": "x", "label": "X", "community": 1},
            {"id": "y", "label": "Y", "community": 1},
            {"id": "z", "label": "Z", "community": 1},
            {"id": "w", "label": "W", "community": 1}
        ],
        "links": [
            {"source": "x", "target": "y"},
            {"source": "x", "target": "z"},
            {"source": "x", "target": "w"}
        ]
    });
    let r = resumir(g.to_string().as_bytes()).unwrap();
    assert_eq!(r.top[0].dioses, ["X", "Y", "Z"], "{:?}", r.top[0].dioses);
}

#[test]
fn resumir_enlaces_entre_comunidades_del_top_con_indices_canonicos() {
    let r = resumir(pequeno().to_string().as_bytes()).unwrap();
    // posiciones: comunidad 2 -> 0, 1 -> 1, 3 -> 2, 4 -> 3.
    // a-c y b-c enlazan 1 con 2 (2 enlaces); d-e enlazan 2 con 3 (1 enlace).
    assert_eq!(r.enlaces, [(0, 1, 2), (0, 2, 1)]);
}

#[test]
fn resumir_acepta_edges_como_alias_de_links() {
    let mut g = pequeno();
    let links = g["links"].take();
    g.as_object_mut().unwrap().remove("links");
    g["edges"] = links;
    let r = resumir(g.to_string().as_bytes()).unwrap();
    assert_eq!((r.nodos, r.aristas), (6, 5));
    assert_eq!(r.enlaces, [(0, 1, 2), (0, 2, 1)]);
}

#[test]
fn resumir_ignora_un_bom_al_principio() {
    let texto = pequeno().to_string();
    let mut con_bom = vec![0xEF, 0xBB, 0xBF];
    con_bom.extend_from_slice(texto.as_bytes());
    let r = resumir(&con_bom).unwrap();
    assert_eq!((r.nodos, r.aristas, r.comunidades), (6, 5, 4));
    assert_eq!(r.top[0].nombre, "Comunidad 2");
}

#[test]
fn resumir_json_invalido_es_error_con_mensaje() {
    let e = resumir(b"esto no es json").unwrap_err();
    assert!(e.contains("graph.json no válido"), "{e}");
    let e = resumir(b"").unwrap_err();
    assert!(e.contains("graph.json no válido"), "{e}");
}

#[test]
fn resumir_limita_el_top_a_doce_comunidades() {
    // 15 comunidades de un nodo, encadenadas: las de en medio pesan 3 y los extremos 2.
    let nodos: Vec<Value> = (0..15).map(|i| json!({"id": format!("n{i}"), "label": format!("N{i}"), "community": i})).collect();
    let enlaces: Vec<Value> = (0..14).map(|i| json!({"source": format!("n{i}"), "target": format!("n{}", i + 1)})).collect();
    let r = resumir(json!({"nodes": nodos, "links": enlaces}).to_string().as_bytes()).unwrap();
    assert_eq!(r.comunidades, 15);
    assert_eq!(r.top.len(), TOP);
    let nombres: Vec<String> = r.top.iter().map(|c| c.nombre.clone()).collect();
    assert_eq!(nombres[0], "Comunidad 1");
    assert_eq!(nombres[11], "Comunidad 12");
    assert!(r.top.iter().all(|c| c.n == 1 && c.grado == 2));
    // Solo los enlaces entre comunidades del top (ids 1..12, posiciones 0..11): 11.
    assert_eq!(r.enlaces.len(), 11);
    assert!(r.enlaces.iter().all(|&(a, b, n)| a < TOP as u16 && b < TOP as u16 && n == 1));
    assert_eq!(r.enlaces[0], (0, 1, 1));
}

// ---------- detallar ----------

#[test]
fn detallar_solo_documentos_conceptos_y_razones_con_documentos_primero() {
    let g = json!({
        "nodes": [
            {"id": "da", "label": "Doc A", "community": 1, "community_name": "Sola", "file_type": "document", "source_file": "src\\a.rs"},
            {"id": "db", "label": "Doc B", "community": 1, "file_type": "document", "source_file": "../x.md"},
            {"id": "c1", "label": "Concepto", "community": 1, "file_type": "concept"},
            {"id": "r1", "label": "Razón", "community": 1, "file_type": "rationale", "source_file": ""},
            {"id": "cod", "label": "Código", "community": 1, "file_type": "code"},
            {"id": "x1", "label": "Sin tipo", "community": 1}
        ],
        "links": [
            {"source": "da", "target": "db"},
            {"source": "db", "target": "da"},
            {"source": "da", "target": "db"},
            {"source": "da", "target": "c1"},
            {"source": "db", "target": "cod"},
            {"source": "c1", "target": "r1"}
        ]
    });
    let d = detallar(g.to_string().as_bytes()).unwrap();
    let tipos: Vec<&str> = d.nodos.iter().map(|n| n.tipo.as_str()).collect();
    assert_eq!(tipos, ["document", "document", "concept", "rationale"]);
    let nombres: Vec<&str> = d.nodos.iter().map(|n| n.nombre.as_str()).collect();
    // Documentos primero (por grado) y después el resto por conexiones.
    assert_eq!(nombres, ["Doc A", "Doc B", "Concepto", "Razón"]);
    // Doc B también suma su enlace hacia `cod` (que no entra en la lista).
    assert_eq!(d.nodos.iter().map(|n| n.grado).collect::<Vec<_>>(), [4, 4, 2, 1]);
    assert_eq!(d.comunidades.len(), 1);
    assert_eq!(d.comunidades[0].comunidad.nombre, "Sola");
    assert!(d.nodos.iter().all(|n| n.comunidad == 0));
}

#[test]
fn detallar_normaliza_la_fuente_y_descarta_las_que_salen_de_la_carpeta() {
    let d = detallar(
        json!({
            "nodes": [
                {"id": "a", "label": "A", "community": 1, "file_type": "document", "source_file": "src\\sub\\a.rs"},
                {"id": "b", "label": "B", "community": 1, "file_type": "document", "source_file": "..\\fuera.md"},
                {"id": "c", "label": "C", "community": 1, "file_type": "concept", "source_file": ""},
                {"id": "d", "label": "D", "community": 1, "file_type": "concept"}
            ],
            "links": []
        })
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(d.nodos[0].fuente.as_deref(), Some("src/sub/a.rs"));
    assert_eq!(d.nodos[1].fuente, None);
    assert_eq!(d.nodos[2].fuente, None);
    assert_eq!(d.nodos[3].fuente, None);
}

#[test]
fn detallar_enlaces_solo_entre_los_nodos_elegidos_y_sin_duplicados() {
    let g = json!({
        "nodes": [
            {"id": "da", "label": "Doc A", "community": 1, "file_type": "document"},
            {"id": "db", "label": "Doc B", "community": 1, "file_type": "document"},
            {"id": "c1", "label": "Concepto", "community": 1, "file_type": "concept"},
            {"id": "cod", "label": "Código", "community": 1, "file_type": "code"}
        ],
        "links": [
            {"source": "da", "target": "db"},
            {"source": "db", "target": "da"},
            {"source": "da", "target": "db"},
            {"source": "da", "target": "c1"},
            {"source": "da", "target": "cod"}
        ]
    });
    let d = detallar(g.to_string().as_bytes()).unwrap();
    assert_eq!(d.nodos.len(), 3);
    // (0,1) se repite tres veces y (da, cod) no entra: cod no está en `nodos`.
    assert_eq!(d.enlaces, [(0, 1), (0, 2)]);
}

#[test]
fn detallar_no_pasa_de_nodos_detalle() {
    let mut nodos: Vec<Value> = (0..5)
        .map(|i| json!({"id": format!("doc{i}"), "label": format!("Doc {i}"), "community": 1, "file_type": "document"}))
        .collect();
    nodos.extend((0..130).map(|i| json!({"id": format!("con{i}"), "label": format!("Con {i}"), "community": 1, "file_type": "concept"})));
    let g = json!({"nodes": nodos, "links": [{"source": "doc0", "target": "con0"}]});
    let d = detallar(g.to_string().as_bytes()).unwrap();
    assert_eq!(d.nodos.len(), NODOS_DETALLE);
    assert!(d.nodos[..5].iter().all(|n| n.tipo == "document"));
    assert_eq!(d.nodos[5].nombre, "Con 0");
    assert_eq!(d.nodos[119].nombre, "Con 114");
    assert_eq!(d.nodos.iter().filter(|n| n.tipo == "document").count(), 5);
    assert_eq!(d.enlaces, [(0, 5)]);
}

// ---------- detallar: fuentes por comunidad ----------

#[test]
fn detallar_da_las_fuentes_de_cada_comunidad_sin_repetir_y_ordenadas() {
    let g = json!({
        "nodes": [
            {"id": "a", "label": "A", "community": 1, "file_type": "document", "source_file": "src\\z.rs"},
            {"id": "b", "label": "B", "community": 1, "file_type": "document", "source_file": "src/z.rs"},
            {"id": "c", "label": "C", "community": 1, "file_type": "concept", "source_file": "src\\a.rs"},
            {"id": "d", "label": "D", "community": 1, "file_type": "code", "source_file": "..\\fuera.rs"},
            {"id": "e", "label": "E", "community": 1, "file_type": "code"},
            {"id": "f", "label": "F", "community": 2, "file_type": "document", "source_file": "b.md"}
        ],
        "links": [{"source": "a", "target": "f"}]
    });
    let d = detallar(g.to_string().as_bytes()).unwrap();
    // La comunidad 1 pesa más (5 nodos) que la 2 (1).
    assert_eq!(d.comunidades[0].comunidad.nombre, "Comunidad 1");
    // `src\z.rs` y `src/z.rs` son el mismo archivo; los que salen de la carpeta o no tienen fuente no entran.
    assert_eq!(d.comunidades[0].fuentes, ["src/a.rs", "src/z.rs"]);
    assert_eq!(d.comunidades[1].fuentes, ["b.md"]);

    // El resto del JSON no cambia: `fuentes` se suma a los campos de siempre y el resumen (nivel 0) no lo trae.
    let v = serde_json::to_value(&d).unwrap();
    let c = &v["comunidades"][0];
    assert_eq!((c["nombre"].as_str(), c["n"].as_u64(), c["grado"].as_u64()), (Some("Comunidad 1"), Some(5), Some(1)));
    assert_eq!(c["dioses"], json!(["A", "B", "C"]));
    assert_eq!(v["comunidades"][1]["fuentes"], json!(["b.md"]));
    let r = serde_json::to_value(resumir(g.to_string().as_bytes()).unwrap()).unwrap();
    assert!(r["top"][0].get("fuentes").is_none(), "el resumen no cambia: {r}");
}

#[test]
fn detallar_no_pasa_de_sesenta_fuentes_por_comunidad() {
    let nodos: Vec<Value> = (0..70).map(|i| json!({"id": format!("n{i}"), "label": format!("N{i}"), "community": 1, "file_type": "document", "source_file": format!("f{i:02}.md")})).collect();
    let d = detallar(json!({"nodes": nodos, "links": []}).to_string().as_bytes()).unwrap();
    let fuentes = &d.comunidades[0].fuentes;
    assert_eq!(fuentes.len(), MAX_FUENTES);
    assert_eq!(fuentes.first().map(String::as_str), Some("f00.md"));
    assert_eq!(fuentes.last().map(String::as_str), Some("f59.md"));
}

// ---------- buscar ----------

#[test]
fn buscar_encuentra_grafos_en_raiz_proyecto_y_subcarpeta() {
    let raiz = temp_dir("buscar");
    escribir(&raiz, "graphify-out/graph.json", &pequeno().to_string());
    escribir(&raiz, "proj/graphify-out/graph.json", &pequeno().to_string());
    escribir(&raiz, "proj/sub/graphify-out/graph.json", &pequeno().to_string());
    // Ruido que no debe salir.
    escribir(&raiz, "proj/node_modules/graphify-out/graph.json", "{}");
    escribir(&raiz, "proj/.oculto/graphify-out/graph.json", "{}");
    escribir(&raiz, ".oculto/graphify-out/graph.json", "{}");
    escribir(&raiz, "$raro/graphify-out/graph.json", "{}");
    escribir(&raiz, "excluida/graphify-out/graph.json", "{}");
    escribir(&raiz, "proj/sub/mas/fondo/graphify-out/graph.json", "{}");
    // Un graph.json suelto sin su carpeta graphify-out no cuenta.
    escribir(&raiz, "proj/graph.json", &pequeno().to_string());

    let todos = buscar(&raiz, &[]);
    let ubicaciones: Vec<(String, String)> = todos.iter().map(|e| (e.proyecto.clone(), e.carpeta.clone())).collect();
    assert_eq!(
        ubicaciones,
        [
            ("(raíz)".to_string(), String::new()),
            ("excluida".to_string(), "excluida".to_string()),
            ("proj".to_string(), "proj".to_string()),
            ("proj".to_string(), "proj/sub".to_string()),
        ],
        "{ubicaciones:?}"
    );
    assert!(todos.iter().all(|e| e.grafo.is_file()));
    assert!(todos.iter().all(|e| e.grafo.ends_with("graphify-out/graph.json") || e.grafo.ends_with("graphify-out\\graph.json")));
    assert!(!ubicaciones.iter().any(|(_, c)| c.contains("node_modules") || c.contains(".oculto") || c.starts_with('$')));

    let filtrado = buscar(&raiz, &[raiz.join("excluida")]);
    assert_eq!(filtrado.len(), 3, "{filtrado:?}");
    assert!(filtrado.iter().all(|e| e.carpeta != "excluida"));
    assert_eq!(filtrado[0].proyecto, "(raíz)");
    assert_eq!(filtrado[2].carpeta, "proj/sub");
}

#[test]
fn buscar_sin_grafos_devuelve_vacio() {
    let raiz = temp_dir("vacio");
    std::fs::create_dir_all(raiz.join("proj")).unwrap();
    assert!(buscar(&raiz, &[]).is_empty());
}

#[test]
fn buscar_usa_la_regla_de_carpetas_ignoradas_del_indice() {
    let raiz = temp_dir("ignoradas");
    // `graphify-out` está en la lista de ignoradas del índice y aquí es justo lo que se busca.
    escribir(&raiz, "graphify-out/graph.json", &pequeno().to_string());
    // Carpetas que el índice de notas no recorre: tampoco se buscan (varias no estaban en la lista propia del módulo).
    for c in ["venv", "__pycache__", "appdata", "site-packages", "node_modules", "target"] {
        escribir(&raiz, &format!("{c}/graphify-out/graph.json"), "{}");
    }
    escribir(&raiz, "dist/chulo.exe", "x");
    escribir(&raiz, "dist/graphify-out/graph.json", "{}");
    // `build` con notas propias sí se recorre.
    escribir(&raiz, "build/notas.md", "# Notas");
    escribir(&raiz, "build/graphify-out/graph.json", &pequeno().to_string());
    escribir(&raiz, ".oculto/graphify-out/graph.json", "{}");
    escribir(&raiz, "proj/graphify-out/graph.json", &pequeno().to_string());
    escribir(&raiz, "proj/venv/graphify-out/graph.json", "{}");
    escribir(&raiz, "proj/sub/graphify-out/graph.json", &pequeno().to_string());

    let carpetas: Vec<String> = buscar(&raiz, &[]).iter().map(|e| e.carpeta.clone()).collect();
    assert_eq!(carpetas, ["", "build", "proj", "proj/sub"], "{carpetas:?}");
}

#[cfg(windows)]
fn unir(enlace: &Path, destino: &Path) -> bool {
    std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(enlace).arg(destino).output().map(|o| o.status.success()).unwrap_or(false)
}

/// Ni al buscar ni al leer: las uniones (`mklink /J`) hacia lo que hay fuera no se siguen.
#[cfg(windows)]
#[test]
fn no_sigue_uniones_ni_al_buscar_ni_al_leer_el_grafo_ni_el_informe() {
    let raiz = temp_dir("union-buscar");
    let fuera = temp_dir("union-fuera");
    escribir(&raiz, "real/graphify-out/graph.json", &pequeno().to_string());
    escribir(&raiz, "real/graphify-out/GRAPH_REPORT.md", "# Informe");
    escribir(&fuera, "otro/graphify-out/graph.json", &pequeno().to_string());
    escribir(&fuera, "otro/graphify-out/GRAPH_REPORT.md", "# Informe de fuera");
    // Un proyecto entero, una subcarpeta y la propia `graphify-out` de la raíz, todas enlazadas a lo de fuera.
    let (proyecto, subcarpeta, gy) = (raiz.join("proyecto-enlazado"), raiz.join("real/enlazada"), raiz.join("graphify-out"));
    let ok = unir(&proyecto, &fuera.join("otro")) && unir(&subcarpeta, &fuera.join("otro")) && unir(&gy, &fuera.join("otro/graphify-out"));
    if !ok {
        eprintln!("sin permiso para crear uniones: se omite");
        return;
    }
    let todos = buscar(&raiz, &[]);
    let carpetas: Vec<&str> = todos.iter().map(|e| e.carpeta.as_str()).collect();
    assert_eq!(carpetas, ["real"], "las uniones no se siguen: {todos:?}");

    // Un `graph.json` que sea un enlace tampoco cuenta al buscar, y no se lee.
    let enlazado = raiz.join("raro/graphify-out");
    std::fs::create_dir_all(&enlazado).unwrap();
    assert!(unir(&enlazado.join("graph.json"), &fuera.join("otro/graphify-out")));
    assert!(!buscar(&raiz, &[]).iter().any(|e| e.carpeta == "raro"), "un graph.json enlazado no cuenta");
    let e = Encontrado { proyecto: "raro".into(), carpeta: "raro".into(), grafo: enlazado.join("graph.json") };
    assert!(resumen_cacheado(&raiz.join("lince.db"), &e).is_err(), "no se lee un graph.json enlazado");

    // `GRAPH_REPORT.md`: se publica el de verdad; si es un enlace, se ignora.
    let con_informe = Encontrado { proyecto: "real".into(), carpeta: "real".into(), grafo: raiz.join("real/graphify-out/graph.json") };
    assert_eq!(informe(&con_informe), Some(raiz.join("real/graphify-out/GRAPH_REPORT.md")));
    let informe_enlazado = raiz.join("informe/graphify-out");
    escribir(&raiz, "informe/graphify-out/graph.json", &pequeno().to_string());
    assert!(unir(&informe_enlazado.join("GRAPH_REPORT.md"), &fuera.join("otro/graphify-out")));
    let e = Encontrado { proyecto: "informe".into(), carpeta: "informe".into(), grafo: informe_enlazado.join("graph.json") };
    assert_eq!(informe(&e), None, "un GRAPH_REPORT.md enlazado se ignora");
}

// ---------- caché en SQLite ----------

fn tabla_cache(db: &Path) {
    Connection::open(db)
        .unwrap()
        .execute_batch(
            "CREATE TABLE const_graphify (ruta TEXT PRIMARY KEY, proyecto TEXT NOT NULL, mtime_ns INTEGER NOT NULL, size INTEGER NOT NULL, resumen_json TEXT NOT NULL)",
        )
        .unwrap();
}

#[test]
fn resumen_cacheado_parsea_una_vez_y_reutiliza_mientras_no_cambie() {
    let dir = temp_dir("cache");
    let raiz = dir.join("repo");
    let grafo = escribir(&raiz, "graphify-out/graph.json", &pequeno().to_string());
    let db = dir.join("lince.db");
    tabla_cache(&db);
    let e = Encontrado { proyecto: "repo".to_string(), carpeta: "repo".to_string(), grafo: grafo.clone() };

    let (r1, parseado1) = resumen_cacheado(&db, &e).unwrap();
    assert!(parseado1, "la primera vez hay que parsear");
    assert_eq!((r1.nodos, r1.aristas, r1.comunidades), (6, 5, 4));

    let (r2, parseado2) = resumen_cacheado(&db, &e).unwrap();
    assert!(!parseado2, "la segunda vez sale de la caché");
    assert_eq!(r2, r1);

    let filas: i64 = Connection::open(&db)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM const_graphify", [], |r| r.get(0))
        .unwrap();
    assert_eq!(filas, 1);

    // Cambia el archivo (otro contenido y otro tamaño): se vuelve a parsear.
    std::fs::write(&grafo, un_nodo().to_string()).unwrap();
    let (r3, parseado3) = resumen_cacheado(&db, &e).unwrap();
    assert!(parseado3, "si cambia el grafo hay que volver a parsear");
    assert_eq!((r3.nodos, r3.comunidades, r3.top[0].nombre.as_str()), (1, 1, "Única"));

    // La misma ruta se reemplaza: no se acumulan filas.
    let filas: i64 = Connection::open(&db)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM const_graphify", [], |r| r.get(0))
        .unwrap();
    assert_eq!(filas, 1);
    let (r4, parseado4) = resumen_cacheado(&db, &e).unwrap();
    assert!(!parseado4);
    assert_eq!(r4, r3);
}

#[test]
fn resumen_cacheado_falla_si_el_grafo_no_existe_o_no_es_json() {
    let dir = temp_dir("cache-malo");
    let db = dir.join("lince.db");
    tabla_cache(&db);

    let e = Encontrado { proyecto: "p".to_string(), carpeta: "p".to_string(), grafo: dir.join("nada/graphify-out/graph.json") };
    assert!(resumen_cacheado(&db, &e).is_err(), "sin archivo no hay nada que leer");

    let grafo = escribir(&dir, "p/graphify-out/graph.json", "no es json");
    let e = Encontrado { proyecto: "p".to_string(), carpeta: "p".to_string(), grafo };
    let err = resumen_cacheado(&db, &e).unwrap_err();
    assert!(err.contains("graph.json no válido"), "{err}");
    let filas: i64 = Connection::open(&db)
        .unwrap()
        .query_row("SELECT COUNT(*) FROM const_graphify", [], |r| r.get(0))
        .unwrap();
    assert_eq!(filas, 0, "un grafo inválido no se cachea");
}
