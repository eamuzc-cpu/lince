use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

fn temp_dir(test: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-const-{test}-{}-{nanos}-{n}", std::process::id()));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn escribir(base: &Path, rel: &str, contenido: &str) {
    let p = base.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, contenido).unwrap();
}

/// Una base con las tablas de la migración 2 (las de `db.rs`, tal cual).
fn base_de_prueba(dir: &Path) -> PathBuf {
    let ruta = dir.join("lince.db");
    let _ = crate::db::Db::abrir(&ruta).unwrap();
    ruta
}

// ---------- parser ----------

#[test]
fn el_titulo_sale_del_frontmatter_o_del_primer_h1_o_del_nombre() {
    let p = parsear("---\ntitle: \"Plan maestro\"\ntags: [a, B]\n---\n# Otro\ntexto", "x.md");
    assert_eq!(p.titulo, "Plan maestro");
    let p = parsear("Intro\n# Mi título con `código`\nmás", "x.md");
    assert_eq!(p.titulo, "Mi título con código");
    assert_eq!(parsear("solo texto", "notas-de-hoy.md").titulo, "notas-de-hoy");
}

#[test]
fn las_etiquetas_validas_no_incluyen_headings_colores_numeros_ni_codigo() {
    let t = "# Título\n## Subtítulo\ncolor #E59A38 y #fff y #12345 y #123\nUna #idea y (#proyecto/uno) y #año-2026.\nEn código `#nada` y\n```\n#tampoco\n```\nVer https://x.com/a#ancla y a#b";
    let p = parsear(t, "x.md");
    assert_eq!(p.tags, ["año-2026", "idea", "proyecto/uno"], "{:?}", p.tags);
}

#[test]
fn las_etiquetas_del_frontmatter_se_unen_en_lista_inline_y_multilinea() {
    let p = parsear("---\ntags:\n  - uno\n  - \"#Dos\"\naliases: [alias a]\n---\ncuerpo #tres", "x.md");
    assert_eq!(p.tags, ["dos", "tres", "uno"]);
    assert_eq!(p.aliases, ["alias a"]);
}

#[test]
fn los_wikilinks_y_enlaces_md_se_extraen_y_el_codigo_no_cuenta() {
    let t = "Ver [[Nota uno]] y [[otra|con alias]] y [[tercera#ancla]] y ![[foto.png]] y ![[incrustada]].\n\
             Y [texto](docs/guia%20rápida.md) o [web](https://x.com/a.md) o [mail](mailto:a@b.md) o [doc](nada.pdf).\n\
             En código `[[no]]` y\n```\n[[tampoco]]\n```\ny\n~~~\n[[ni así]]\n~~~\nfin [[Nota uno]] repetida";
    let p = parsear(t, "x.md");
    assert_eq!(p.wikilinks, ["Nota uno", "otra", "tercera", "incrustada", "docs/guia rápida"], "{:?}", p.wikilinks);
}

#[test]
fn el_extracto_salta_cabecera_titulos_y_codigo_y_se_limita() {
    let t = "---\ntitle: T\n---\n# Título\n\n```\ncódigo\n```\n\nPrimera línea con **negrita** y [[enlace]] y [texto](x.md).\n---\nSegunda línea. ".to_string() + &"palabra ".repeat(80);
    let p = parsear(&t, "x.md");
    assert!(p.extracto.starts_with("Primera línea con negrita y enlace y texto."), "{}", p.extracto);
    assert!(!p.extracto.contains("código") && !p.extracto.contains("Título"));
    assert!(p.extracto.chars().count() <= 220);
    assert_eq!(parsear("a b c\nd", "x.md").palabras, 4);
}

#[test]
fn un_archivo_grande_solo_analiza_los_primeros_64_kb_y_no_se_cae_con_unicode() {
    let relleno = "é".repeat(40_000); // 80 KB, cada carácter de 2 bytes: el corte tiene que caer en un límite
    let p = parsear(&format!("[[inicio]] {relleno} [[final]]"), "x.md");
    assert_eq!(p.wikilinks, ["inicio"]);
    assert!(p.palabras >= 2);
}

// ---------- recorrido ----------

#[test]
fn el_recorrido_ignora_carpetas_de_ruido_y_marca_los_de_terceros() {
    let d = temp_dir("recorrido");
    for r in ["a/nota.md", "a/sub/otra.MD", "raiz.md", "externos/lib/CHANGELOG.md", "b/npm/package/README.md"] {
        escribir(&d, r, "# x");
    }
    for r in [".git/x.md", "node_modules/p/x.md", "target/x.md", ".obsidian/x.md", "venv/x.md", "__pycache__/x.md", "graphify-out/x.md", ".next/x.md", "AppData/x.md", "a/.env.md", "a/sin.txt"] {
        escribir(&d, r, "# x");
    }
    // `build/`, `dist/`, `bin/`…: fuera si tienen pinta de compilación o no tienen notas propias; dentro si son notas.
    for r in ["dist/app.js.map", "dist/x.md", "build/lib.DLL", "build/x.md", "bin/sub/x.md", "Out/notas.md", "obj/CMakeCache.txt", "obj/x.md"] {
        escribir(&d, r, "# x");
    }
    let r = recorrer(&Opciones::nueva(d.clone(), vec![]));
    let rels: Vec<String> = r.archivos.iter().map(|(p, _, _)| p.strip_prefix(&d).unwrap().to_string_lossy().replace('\\', "/")).collect();
    assert_eq!(rels, ["a/nota.md", "a/sub/otra.MD", "b/npm/package/README.md", "externos/lib/CHANGELOG.md", "Out/notas.md", "raiz.md"], "{rels:?}");
    assert!(!r.recortada && r.ilegibles.is_empty());
    assert!(es_de_terceros(Path::new("externos/lib/CHANGELOG.md")) && es_de_terceros(Path::new("b/npm/package/README.md")) && !es_de_terceros(Path::new("a/nota.md")));
}

#[test]
fn el_recorrido_respeta_exclusiones_tope_y_profundidad() {
    let d = temp_dir("topes");
    for i in 0..5 {
        escribir(&d, &format!("p/n{i}.md"), "x");
    }
    escribir(&d, "orquestador/doc.md", "x");
    escribir(&d, "a/b/c/d/profundo.md", "x");
    let mut op = Opciones::nueva(d.clone(), vec![d.join("orquestador")]);
    let r = recorrer(&op);
    assert_eq!(r.archivos.len(), 6, "5 + el profundo; sin orquestador");
    assert!(!r.recortada);
    op.max_md = 3;
    let r = recorrer(&op);
    assert_eq!((r.archivos.len(), r.recortada), (3, true), "tope duro y aviso «bóveda recortada»");
    assert_eq!(r.recortados, [("p".to_string(), 2, 5)], "el proyecto «a» no desaparece");
    op.max_md = 100;
    op.profundidad = 2;
    let r = recorrer(&op);
    assert_eq!(r.archivos.len(), 5, "a/b/c/d queda más hondo que 2");
    assert!(r.recortada);
}

#[test]
fn el_tope_se_reparte_por_proyecto_y_cae_lo_mas_hondo() {
    let d = temp_dir("cuotas");
    for i in 0..400 {
        escribir(&d, &format!("grande/n{i}.md"), "x");
    }
    for p in ["chico", "otro", "zeta"] {
        for i in 0..5 {
            escribir(&d, &format!("{p}/n{i}.md"), "x");
        }
    }
    escribir(&d, "grande/hondo/abajo.md", "x");
    let mut op = Opciones::nueva(d.clone(), vec![]);
    op.max_md = 100;
    let r = recorrer(&op);
    assert_eq!(r.archivos.len(), 100);
    let de = |p: &str| r.archivos.iter().filter(|a| a.0.starts_with(d.join(p))).count();
    assert_eq!((de("chico"), de("otro"), de("zeta"), de("grande")), (5, 5, 5, 85), "los chicos enteros y el grande con el resto");
    assert_eq!(r.recortados, [("grande".to_string(), 85, 401)]);
    assert!(!r.archivos.iter().any(|a| a.0.ends_with("abajo.md")), "cae primero lo más hondo");
}

#[test]
fn lo_que_no_se_puede_leer_conserva_sus_notas_guardadas() {
    let d = temp_dir("sin-acceso");
    let db = base_de_prueba(&d);
    let boveda = d.join("boveda");
    escribir(&boveda, "a/uno.md", "# Uno");
    escribir(&boveda, "b/dos.md", "# Dos");
    let op = Opciones::nueva(boveda.clone(), vec![]);
    assert_eq!(indexar(&db, &op).unwrap().archivos.len(), 2);
    // La raíz «desaparece» (unidad desconectada, carpeta renombrada, permisos): no se borra nada y se dice.
    std::fs::rename(&boveda, d.join("movida")).unwrap();
    let r = indexar(&db, &op).unwrap();
    assert_eq!((r.archivos.len(), r.borrados), (2, 0));
    assert_eq!(r.sin_acceso, [""]);
    std::fs::rename(d.join("movida"), &boveda).unwrap();
    std::fs::remove_file(boveda.join("b").join("dos.md")).unwrap();
    let r = indexar(&db, &op).unwrap();
    assert_eq!((r.archivos.len(), r.borrados, r.sin_acceso.len()), (1, 1, 0), "con acceso, lo borrado sí se borra");
}

#[test]
fn la_cache_no_guarda_llaves_ni_cortadas_por_el_borde_del_extracto() {
    let d = temp_dir("redaccion");
    let db = base_de_prueba(&d);
    let boveda = d.join("boveda");
    let llave = format!("nvapi-{}", "Zq9".repeat(18));
    // La llave empieza justo antes del carácter 220 del extracto.
    escribir(&boveda, "n.md", &format!("# Título {llave}\n\n{} {llave} fin\n", "palabra ".repeat(26)));
    indexar(&db, &Opciones::nueva(boveda, vec![])).unwrap();
    let c = Connection::open(&db).unwrap();
    c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
    drop(c);
    let bytes = std::fs::read(&db).unwrap();
    assert!(!bytes.windows(12).any(|w| w == b"nvapi-Zq9Zq9"), "la llave (o su principio) quedó en la base");
}

#[test]
fn el_estado_desaloja_indices_viejos_pero_nunca_la_boveda_por_defecto() {
    let est = Estado::default();
    let defecto = Path::new("C:\\boveda");
    let entrada = || (Instant::now(), Arc::new(Resultado::default()));
    est.guardar(defecto, entrada(), defecto);
    for i in 0..10 {
        est.guardar(&PathBuf::from(format!("C:\\pestana{i}")), entrada(), defecto);
    }
    assert!(est.indice(defecto).is_some());
    assert_eq!(est.indices.lock().unwrap().len(), MAX_INDICES + 1);
    assert!(est.indice(Path::new("C:\\pestana9")).is_some() && est.indice(Path::new("C:\\pestana0")).is_none());
}

/// Una unión (`mklink /J`) hacia fuera de la bóveda no se sigue: ni sus archivos ni los bucles.
#[cfg(windows)]
#[test]
fn las_uniones_no_se_siguen() {
    let (d, fuera) = (temp_dir("union"), temp_dir("union-fuera"));
    escribir(&d, "dentro.md", "x");
    escribir(&fuera, "secreto.md", "x");
    let union = d.join("enlace");
    let ok = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&union).arg(&fuera).output().map(|o| o.status.success()).unwrap_or(false);
    if !ok {
        eprintln!("sin permiso para crear uniones: se omite");
        return;
    }
    let v = recorrer(&Opciones::nueva(d.clone(), vec![])).archivos;
    let nombres: Vec<String> = v.iter().map(|(p, _, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(nombres, ["dentro.md"], "la unión no se sigue");
    let _ = std::process::Command::new("cmd").args(["/C", "rmdir"]).arg(&union).output();
}

// ---------- índice incremental ----------

#[test]
fn el_indice_es_incremental_y_borra_lo_que_ya_no_existe() {
    let d = temp_dir("incremental");
    let db = base_de_prueba(&d);
    let boveda = d.join("b");
    escribir(&boveda, "p/uno.md", "# Uno\nver [[dos]] #tag");
    escribir(&boveda, "p/dos.md", "# Dos");
    escribir(&boveda, "q/tres.md", "# Tres");
    let op = Opciones::nueva(boveda.clone(), vec![]);
    let r = indexar(&db, &op).unwrap();
    assert_eq!((r.archivos.len(), r.leidos, r.borrados), (3, 3, 0));
    let uno = r.archivos.iter().find(|a| a.nombre == "uno.md").unwrap();
    assert_eq!((uno.proyecto.as_str(), uno.carpeta.as_str(), uno.titulo.as_str()), ("p", "p", "Uno"));
    assert_eq!((uno.wikilinks.clone(), uno.tags.clone()), (vec!["dos".to_string()], vec!["tag".to_string()]));
    // Sin cambios: no se lee nada.
    let r = indexar(&db, &op).unwrap();
    assert_eq!((r.archivos.len(), r.leidos, r.borrados), (3, 0, 0), "todo sale de la caché");
    // Un cambio de contenido (distinto tamaño) y uno borrado.
    escribir(&boveda, "p/dos.md", "# Dos cambiado\nmás texto");
    std::fs::remove_file(boveda.join("q/tres.md")).unwrap();
    let r = indexar(&db, &op).unwrap();
    assert_eq!((r.archivos.len(), r.leidos, r.borrados), (2, 1, 1));
    assert_eq!(r.archivos.iter().find(|a| a.nombre == "dos.md").unwrap().titulo, "Dos cambiado");
    // Una exclusión nueva borra de la caché lo que ahora queda fuera.
    let op2 = Opciones::nueva(boveda.clone(), vec![boveda.join("p")]);
    let r = indexar(&db, &op2).unwrap();
    assert_eq!((r.archivos.len(), r.borrados), (0, 2));
}

#[test]
fn un_archivo_enorme_o_binario_se_anota_sin_leerlo() {
    let d = temp_dir("grande");
    let db = base_de_prueba(&d);
    let b = d.join("b");
    escribir(&b, "grande.md", &"palabra ".repeat(80_000)); // ~640 KB
    std::fs::write(b.join("binario.md"), [b'#', 0, 1, 2]).unwrap();
    let r = indexar(&db, &Opciones::nueva(b, vec![])).unwrap();
    assert_eq!(r.archivos.len(), 2);
    for a in &r.archivos {
        assert!(a.extracto.is_empty() && a.wikilinks.is_empty(), "{a:?}");
    }
    assert!(r.archivos.iter().find(|a| a.nombre == "grande.md").unwrap().palabras > 50_000, "estima las palabras por el tamaño");
}

// ---------- seguridad ----------

#[test]
fn la_triple_barrera_bloquea_memoria_datos_y_archivos_sensibles() {
    let d = temp_dir("barrera");
    let (orq, datos) = (d.join("orq"), d.join("datos"));
    for r in ["orq/memoria/lince.db", "orq/memoria/sesiones/x/tarea.md", "orq/doc.md", "datos/cuentas/a/.credentials.json", "datos/otra.md", "b/.env", "b/llave.pem", "b/lince.toml", "b/nota.md"] {
        escribir(&d, r, "x");
    }
    let real = |r: &str| std::fs::canonicalize(d.join(r)).unwrap();
    for r in ["orq/memoria/lince.db", "orq/memoria/sesiones/x/tarea.md", "datos/cuentas/a/.credentials.json", "datos/otra.md", "b/.env", "b/llave.pem", "b/lince.toml"] {
        assert!(bloqueada(&real(r), &orq, &datos), "debe estar bloqueada: {r}");
    }
    assert!(!bloqueada(&real("b/nota.md"), &orq, &datos));
    assert!(!bloqueada(&real("orq/doc.md"), &orq, &datos), "los docs de orquestador no son `memoria/`: los excluye el alcance, no esta barrera");
}

// ---------- migración 2 ----------

#[test]
fn la_migracion_2_crea_las_tablas_y_el_indice_parcial_y_no_toca_lo_anterior() {
    let d = temp_dir("migracion");
    let ruta = base_de_prueba(&d);
    let c = Connection::open(&ruta).unwrap();
    assert_eq!(c.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0)).unwrap(), 4);
    let existe = |tipo: &str, n: &str| c.query_row("SELECT count(*) FROM sqlite_master WHERE type = ?1 AND name = ?2", params![tipo, n], |r| r.get::<_, u32>(0)).unwrap() == 1;
    for (t, n) in [("table", "conversaciones"), ("table", "eventos"), ("table", "const_archivos"), ("table", "const_graphify"), ("index", "eventos_conv"), ("index", "eventos_tipo_conv"), ("index", "const_archivos_raiz")] {
        assert!(existe(t, n), "{t} {n}");
    }
    let sql: String = c.query_row("SELECT sql FROM sqlite_master WHERE name = 'eventos_tipo_conv'", [], |r| r.get(0)).unwrap();
    assert!(sql.contains("WHERE tipo IN"), "índice parcial: {sql}");
}

/// Sobre una COPIA de la `lince.db` real del usuario (nunca la real): migra de la versión 1 a la 2 sin perder datos.
#[test]
fn la_migracion_2_sobre_una_copia_de_la_db_real_conserva_los_datos() {
    let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("memoria").join("lince.db");
    if !real.is_file() {
        return;
    }
    let d = temp_dir("copia-real");
    let copia = d.join("lince.db");
    // Un respaldo coherente aunque Lince la tenga abierta (WAL): VACUUM INTO.
    {
        let Ok(c) = Connection::open_with_flags(&real, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else { return };
        if c.execute_batch(&format!("VACUUM INTO '{}'", copia.to_string_lossy().replace('\'', "''"))).is_err() {
            return;
        }
    }
    let antes = Connection::open(&copia).unwrap();
    let (convs, evs): (i64, i64) = (
        antes.query_row("SELECT count(*) FROM conversaciones", [], |r| r.get(0)).unwrap(),
        antes.query_row("SELECT count(*) FROM eventos", [], |r| r.get(0)).unwrap(),
    );
    drop(antes);
    let _ = crate::db::Db::abrir(&copia).unwrap();
    let c = Connection::open(&copia).unwrap();
    assert_eq!(c.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0)).unwrap(), 4);
    assert_eq!(c.query_row("SELECT count(*) FROM conversaciones", [], |r| r.get::<_, i64>(0)).unwrap(), convs);
    assert_eq!(c.query_row("SELECT count(*) FROM eventos", [], |r| r.get::<_, i64>(0)).unwrap(), evs);
    eprintln!("copia de la db real: {convs} conversaciones, {evs} eventos, migrada a la versión 4");
}

// ---------- medida real (a mano) ----------

/// `LINCE_BOVEDA=C:\ruta cargo test medir_la_boveda -- --ignored --nocapture`: escaneo frío y en caliente sobre una bóveda real.
#[test]
#[ignore = "mide una bóveda real; se corre a mano"]
fn medir_la_boveda() {
    let Some(b) = std::env::var_os("LINCE_BOVEDA").map(PathBuf::from) else { return };
    let d = temp_dir("medida");
    let db = base_de_prueba(&d);
    let excluir = std::env::var_os("LINCE_EXCLUIR").map(|e| std::env::split_paths(&e).collect()).unwrap_or_default();
    let op = Opciones::nueva(b, excluir);
    let t = Instant::now();
    let r = recorrer(&op);
    eprintln!("recorrido solo (sin leer): {} .md en {} ms (recortada: {}, {:?})", r.archivos.len(), t.elapsed().as_millis(), r.recortada, r.recortados);
    let frio = indexar(&db, &op).unwrap();
    eprintln!("FRÍO  : {} .md, {} leídos, {} ms", frio.archivos.len(), frio.leidos, frio.ms);
    let caliente = indexar(&db, &op).unwrap();
    Connection::open(&db).unwrap().execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
    eprintln!("tamaño de la base: {} KB", std::fs::metadata(&db).unwrap().len() / 1024);
    eprintln!("CALIENTE (caché SQLite + recorrido): {} leídos, {} ms", caliente.leidos, caliente.ms);
    let t = Instant::now();
    let c = Connection::open(&db).unwrap();
    let n = leer_archivos(&c, &op.raiz.to_string_lossy()).unwrap().len();
    eprintln!("lectura de la caché SQLite sola: {n} filas en {} ms", t.elapsed().as_millis());
    let t = Instant::now();
    let m = crate::menciones::detectar(&frio.archivos);
    eprintln!("menciones sin enlazar: {} (de {} notas distintas) en {} ms", m.len(), m.iter().map(|x| x.0).collect::<std::collections::HashSet<_>>().len(), t.elapsed().as_millis());
    let mut cuenta: std::collections::HashMap<u32, usize> = Default::default();
    m.iter().for_each(|x| *cuenta.entry(x.1).or_default() += 1);
    let mut top: Vec<_> = cuenta.into_iter().collect();
    top.sort_by_key(|x| std::cmp::Reverse(x.1));
    eprintln!("más mencionadas: {:?}", top.iter().take(14).map(|(i, n)| (frio.archivos[*i as usize].titulo.clone(), *n)).collect::<Vec<_>>());
    let enlaces: usize = frio.archivos.iter().map(|a| a.wikilinks.len()).sum();
    let tags: usize = frio.archivos.iter().map(|a| a.tags.len()).sum();
    eprintln!("wikilinks+md: {enlaces}, tags: {tags}, de terceros: {}", frio.archivos.iter().filter(|a| a.vendored).count());
}

// ---------- lectura de documentos (API) ----------

fn entorno_de_lectura(nombre: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let d = temp_dir(nombre);
    let (b, orq, datos) = (d.join("b"), d.join("b").join("orq"), d.join("datos"));
    for r in [
        "b/nota.md", "b/sub/otra.md", "b/.env", "b/lince.toml", "b/llave.pem", "b/foto.png", "b/orq/doc.md", "b/orq/memoria/sesiones/x/tarea.md",
        "datos/cuentas/a/notas.md", "fuera/secreto.md",
    ] {
        escribir(&d, r, "contenido");
    }
    escribir(&d, "b/nota.md", "Mi llave es nvapi-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH y listo.");
    (b, orq, datos, d)
}

fn leer(bases: &[PathBuf], orq: &Path, datos: &Path, pestana: bool, ruta: &Path) -> Result<Documento, (u16, &'static str)> {
    leer_documento(bases, orq, datos, pestana, &ruta.to_string_lossy())
}

#[test]
fn leer_un_documento_normal_lo_devuelve_con_las_llaves_redactadas() {
    let (b, orq, datos, _d) = entorno_de_lectura("lectura-ok");
    let doc = leer(std::slice::from_ref(&b), &orq, &datos, false, &b.join("nota.md")).unwrap();
    assert_eq!(doc.nombre, "nota.md");
    assert!(doc.texto.contains("listo") && !doc.texto.contains("abcdefghijklmnop"), "{}", doc.texto);
    assert!(leer(std::slice::from_ref(&b), &orq, &datos, false, &b.join("sub").join("otra.md")).is_ok());
}

#[test]
fn leer_rechaza_traversal_afuera_sensibles_memoria_cuentas_y_tipos() {
    let (b, orq, datos, d) = entorno_de_lectura("lectura-no");
    let bases = [b.clone()];
    let codigo = |r: Result<Documento, (u16, &'static str)>| r.map(|_| 0).unwrap_or_else(|e| e.0);
    // `..` que sale de la bóveda y rutas absolutas de fuera.
    assert_eq!(codigo(leer(&bases, &orq, &datos, false, &b.join("..").join("fuera").join("secreto.md"))), 403);
    assert_eq!(codigo(leer(&bases, &orq, &datos, false, &d.join("fuera").join("secreto.md"))), 403);
    assert_eq!(codigo(leer(&bases, &orq, &datos, false, Path::new(if cfg!(windows) { r"C:\Windows\win.ini" } else { "/etc/passwd" }))), 403);
    // Archivos sensibles aunque estén dentro.
    for s in [".env", "lince.toml", "llave.pem"] {
        assert_eq!(codigo(leer(&bases, &orq, &datos, false, &b.join(s))), 403, "{s}");
    }
    // `memoria/` de Lince y las cuentas, JAMÁS (ni siquiera con una pestaña en la carpeta de Lince).
    assert_eq!(codigo(leer(&bases, &orq, &datos, true, &orq.join("memoria").join("sesiones").join("x").join("tarea.md"))), 403);
    let con_datos = [b.clone(), datos.clone()];
    assert_eq!(codigo(leer(&con_datos, &orq, &datos, true, &datos.join("cuentas").join("a").join("notas.md"))), 403);
    // Tipo, tamaño, binario, inexistente.
    assert_eq!(codigo(leer(&bases, &orq, &datos, false, &b.join("foto.png"))), 415);
    assert_eq!(codigo(leer(&bases, &orq, &datos, false, &b.join("nada.md"))), 404);
    std::fs::write(b.join("grande.md"), vec![b'a'; 500 * 1024 + 1]).unwrap();
    assert_eq!(codigo(leer(&bases, &orq, &datos, false, &b.join("grande.md"))), 413);
    std::fs::write(b.join("bin.md"), [b'#', 0, 1]).unwrap();
    assert_eq!(codigo(leer(&bases, &orq, &datos, false, &b.join("bin.md"))), 415);
    assert_eq!(codigo(leer_documento(&bases, &orq, &datos, false, "")), 400);
    assert_eq!(codigo(leer_documento(&bases, &orq, &datos, false, "a\0b")), 400);
}

#[test]
fn la_carpeta_de_lince_solo_se_lee_si_una_pestana_esta_en_ella() {
    let (b, orq, datos, _d) = entorno_de_lectura("lectura-orq");
    let doc = orq.join("doc.md");
    assert_eq!(leer(std::slice::from_ref(&b), &orq, &datos, false, &doc).map(|_| 0).unwrap_or_else(|e| e.0), 403, "oculta en «toda la bóveda»");
    assert!(leer(std::slice::from_ref(&b), &orq, &datos, true, &doc).is_ok(), "visible con una pestaña en esa carpeta");
}

#[cfg(windows)]
#[test]
fn leer_no_sigue_uniones_hacia_fuera_de_la_boveda() {
    let (b, orq, datos, d) = entorno_de_lectura("lectura-union");
    let union = b.join("enlace");
    let ok = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&union).arg(d.join("fuera")).output().map(|o| o.status.success()).unwrap_or(false);
    if !ok {
        return;
    }
    let r = leer(std::slice::from_ref(&b), &orq, &datos, false, &union.join("secreto.md"));
    assert_eq!(r.map(|_| 0).unwrap_or_else(|e| e.0), 403, "la ruta canónica queda fuera de la bóveda");
    let _ = std::process::Command::new("cmd").args(["/C", "rmdir"]).arg(&union).output();
}

#[test]
fn la_constelacion_no_esta_disponible_desde_el_movil() {
    use axum::http::Method;
    for ruta in [
        "/api/constelacion/archivo", "/api/sesiones/{id}/constelacion/archivos", "/api/sesiones/{id}/constelacion/graphify",
        "/api/constelacion/historial", "/api/constelacion/obsidian", "/api/constelacion/graphify",
        "/api/constelacion/menciones", "/api/constelacion/enlazar", "/api/constelacion/enlazar/deshacer", "/api/sesiones/{id}/nota",
    ] {
        for m in [Method::GET, Method::POST] {
            assert!(!crate::remoto::permitida_remota(&m, ruta), "{m} {ruta} no debe estar en REMOTAS");
        }
    }
}