use super::*;
use constelacion_memoria::Item;

fn temporal(nombre: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lince-movil-cerebros-{nombre}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Bóveda con una nota normal, una de 100 KB con tildes y una con una llave de mentira.
fn boveda(nombre: &str) -> (PathBuf, PathBuf, constelacion::Resultado) {
    let raiz = temporal(nombre);
    let (b, orq) = (raiz.join("boveda"), raiz.join("lince"));
    std::fs::create_dir_all(b.join("proy")).unwrap();
    std::fs::create_dir_all(&orq).unwrap();
    std::fs::write(b.join("proy").join("a.md"), "# Alfa\n\nEXTRACTO-QUE-NO-VIAJA [[grande]]\n").unwrap();
    std::fs::write(b.join("proy").join("grande.md"), format!("# Grande\n\n{}", "ñandú ".repeat(20_000))).unwrap();
    std::fs::write(b.join("proy").join("llave.md"), "# Llave\n\nnvapi-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH\n").unwrap();
    std::fs::write(raiz.join("fuera.md"), "# Fuera\n").unwrap();
    let db = raiz.join("i.db");
    let _ = crate::db::Db::abrir(&db).unwrap();
    let r = constelacion::indexar(&db, &constelacion::Opciones::nueva(b.clone(), vec![])).unwrap();
    (b, orq, r)
}

#[test]
fn archivos_manda_titulos_sin_extractos_ni_rutas_absolutas() {
    let (b, _, r) = boveda("campos");
    let v = archivos(&r, 3, true);
    let texto = v.to_string();
    assert_eq!((v["total"].as_u64(), v["mostrando"].as_u64()), (Some(3), Some(3)));
    assert!(texto.contains("proy/a.md") && texto.contains("Alfa"));
    assert!(!texto.contains("EXTRACTO-QUE-NO-VIAJA"), "sin extractos");
    assert!(!texto.contains(&b.file_name().unwrap().to_string_lossy().into_owned()) && !texto.contains("\\\\"), "sin rutas del PC");
    for clave in ["raiz", "abs", "obsidian", "x"] {
        assert!(v.get(clave).is_none(), "{clave}");
    }
    let n = v["nodos"].as_array().unwrap().len();
    for k in ["t", "id", "d", "m"] {
        assert_eq!(v[k].as_array().unwrap().len(), n, "{k} va en paralelo con nodos");
    }
    assert!(v["aristas"].as_array().unwrap().iter().all(|a| (a[0].as_u64().unwrap() as usize) < n && (a[1].as_u64().unwrap() as usize) < n));
}

#[test]
fn la_nota_sale_redactada_con_tope_de_64_kb_y_solo_si_esta_en_el_indice() {
    let (b, orq, r) = boveda("nota");
    let (_, grande) = nota_archivos(&r, &b, &orq, "proy/grande.md").unwrap();
    assert!(grande.len() <= MAX_BYTES_NOTA && grande.len() > MAX_BYTES_NOTA - 4, "{}", grande.len());
    let (_, llave) = nota_archivos(&r, &b, &orq, "proy/llave.md").unwrap();
    assert!(llave.contains("[SECRETO-OCULTO]") && !llave.contains("abcdefghijklmnop"));
    for id in ["../fuera.md", "no-esta.md", "proy\\a.md", &b.join("proy").join("a.md").to_string_lossy()] {
        assert_eq!(nota_archivos(&r, &b, &orq, id).unwrap_err().0, 404, "{id}");
    }
}

#[test]
fn con_tope_las_no_dibujadas_viajan_solo_con_titulo_e_id() {
    let (_, _, mut r) = boveda("tope");
    let molde = r.archivos[0].clone();
    r.archivos = (0..700).map(|i| constelacion::Archivo { nombre: format!("n{i}.md"), titulo: format!("N{i}"), ..molde.clone() }).collect();
    let v = archivos(&r, 1, true);
    assert_eq!((v["mostrando"].as_u64(), v["ocultas"].as_array().map(Vec::len)), (Some(600), Some(100)));
    assert_eq!(v["ocultas"][0].as_array().map(Vec::len), Some(2));
}

#[test]
fn memoria_solo_deja_leer_hechos_y_archivos_limpios_de_la_boveda() {
    let (b, orq, _) = boveda("memoria");
    let archivo = |ruta: PathBuf, texto: &str, ambito: &str| Item { ambito: ambito.into(), clase: "memoria", ruta: ruta.to_string_lossy().into_owned(), texto: texto.into(), ..Default::default() };
    let items = vec![
        archivo(b.join("proy").join("a.md"), "# Alfa", "Proyecto"),
        archivo(b.join("proy").join("llave.md"), "# Llave\n\nnvapi-[SECRETO-OCULTO]", "Proyecto"),
        archivo(b.parent().unwrap().join("fuera.md"), "# Fuera", "Claude: C--Users-alguien"),
        Item { ambito: "Global".into(), clase: "hecho", texto: "usa axum para el servidor".into(), cuando: "2026-12-01".into(), ..Default::default() },
    ];
    let v = memoria(items.clone(), &b, 3, true);
    let texto = v.to_string();
    assert!(!texto.contains("C--Users") && !texto.contains("fuera.md") && !texto.contains("abs"), "sin rutas: {texto}");
    assert!(texto.contains("Claude: alguien"), "el slug se vuelve un nombre legible");
    let legible = memoria(vec![archivo(b.join("proy").join("a.md"), "# Alfa", "Claude: mi-proyecto")], &b, 3, true);
    assert!(legible.to_string().contains("Claude: mi-proyecto"), "un nombre con guiones no se recorta");
    let ids: Vec<&str> = v["id"].as_array().unwrap().iter().filter_map(|x| x.as_str()).filter(|x| !x.is_empty()).collect();
    assert_eq!(ids.len(), 3, "el de fuera de la bóveda no se puede leer");
    assert_eq!(nota_memoria(&items, &b, &orq, &id_memoria(&items[0])).unwrap().0, "a.md");
    assert_eq!(nota_memoria(&items, &b, &orq, &id_memoria(&items[1])).unwrap_err().0, 403, "con credenciales");
    assert_eq!(nota_memoria(&items, &b, &orq, &id_memoria(&items[2])).unwrap_err().0, 403, "fuera de la bóveda");
    assert_eq!(nota_memoria(&items, &b, &orq, &id_memoria(&items[3])).unwrap().1, "usa axum para el servidor");
    assert_eq!(nota_memoria(&items, &b, &orq, "m:0000").unwrap_err().0, 404);
    // La llave está más allá de lo que se recorta al recolectar: el archivo tampoco sale.
    let largo = b.join("proy").join("largo.md");
    std::fs::write(&largo, format!("# Largo\n\n{}\nnvapi-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH\n", "x ".repeat(40_000))).unwrap();
    let recortado = [archivo(largo, "# Largo\n\nsin nada raro al principio", "Proyecto")];
    assert_eq!(nota_memoria(&recortado, &b, &orq, &id_memoria(&recortado[0])).unwrap_err().0, 403, "llave más allá de los 64 KB que se sirven");
    // Con la lectura apagada el hecho no viaja ni como título.
    assert!(!memoria(items, &b, 3, false).to_string().contains("usa axum"));
}

#[test]
fn historial_sin_rutas_con_tope_y_sin_el_texto_de_los_hechos_si_esta_apagado() {
    let convs: Vec<constelacion_historial::Conversacion> = (0..700)
        .map(|i| constelacion_historial::Conversacion { id: format!("c{i}"), carpeta: r"C:\secreta\proy".into(), titulo: format!("t{i}"), creada: i64::from(i) * 1000, actualizada: i64::from(i) * 1000, archivos: vec![r"C:\secreta\x.rs".into()], ..Default::default() })
        .collect();
    let hechos = vec![constelacion_historial::Hecho { texto: "dato reservado".into(), fecha: "2026-12-01".into(), carpeta: r"C:\secreta\proy".into(), ..Default::default() }];
    let v = historial(convs, &hechos, 1, false);
    let texto = v.to_string();
    assert_eq!((v["total"].as_u64(), v["mostrando"].as_u64()), (Some(700), Some(600)));
    assert!(texto.contains("c:c699") && !texto.contains("c:c0\""), "quedan las más recientes");
    assert!(!texto.contains("secreta") && !texto.contains("dato reservado"), "sin rutas ni texto de hechos");
}

#[test]
fn mcp_solo_nombres_y_estado() {
    let panel = json!({"destinos": ["a"], "error": "x", "mcp": [{"nombre": "claude.ai Gmail", "estado": "ok", "origen": "usuario", "destino": "cmd --token SECRETO", "detalle": "SECRETO", "asignable": true, "agentes": ["implementador"]}]});
    let usos = std::collections::BTreeMap::from([("claude_ai_Gmail".to_string(), vec![json!({"nombre": "search", "usos": 2})])]);
    let v = herramientas(&panel, &usos, true);
    assert!(!v.to_string().contains("SECRETO"));
    assert_eq!(v["servidores"][0], json!({"nombre": "claude.ai Gmail", "estado": "ok", "agentes": ["implementador"], "herramientas": [{"nombre": "search", "usos": 2}]}));
}
