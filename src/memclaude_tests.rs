use super::*;
use std::path::{Path, PathBuf};

/// Carpeta temporal única por test, vacía al empezar.
fn temporal(nombre: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(nombre);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("crear carpeta temporal");
    dir
}

#[test]
fn slug_proyecto_normaliza_la_ruta() {
    assert_eq!(slug_proyecto(Path::new("C:\\Users\\usuario\\Desktop\\carpeta")), "C--Users-usuario-Desktop-carpeta");
}

#[test]
fn ruta_permitida_solo_texto_dentro_de_lo_permitido() {
    let raiz = temporal("memclaude_tests_ruta_permitida");
    let permitida = raiz.join("permitida");
    let fuera = raiz.join("fuera");
    std::fs::create_dir_all(&permitida).expect("carpeta permitida");
    std::fs::create_dir_all(&fuera).expect("carpeta fuera");

    let dentro_md = permitida.join("dentro.md");
    std::fs::write(&dentro_md, "hola").expect("escribir dentro.md");
    let fuera_md = fuera.join("fuera.md");
    std::fs::write(&fuera_md, "no").expect("escribir fuera.md");
    let exacto = raiz.join("exacto.txt");
    std::fs::write(&exacto, "exacto").expect("escribir exacto.txt");
    let exe = permitida.join("binario.exe");
    std::fs::write(&exe, "x").expect("escribir exe");
    let json = permitida.join("datos.json");
    std::fs::write(&json, "{}").expect("escribir json");
    // Un archivo hermano de la carpeta permitida, alcanzable con `..`.
    let hermano = raiz.join("hermano.md");
    std::fs::write(&hermano, "hermano").expect("escribir hermano.md");

    let carpetas = vec![permitida.clone()];
    let archivos = vec![exacto.clone()];
    let permitida_ = |p: PathBuf| ruta_permitida(&p, &archivos, &carpetas).is_some();

    assert!(permitida_(dentro_md.clone()), ".md dentro de la carpeta permitida");
    assert!(!permitida_(fuera_md.clone()), "archivo fuera de las carpetas");
    assert!(!permitida_(permitida.join("..").join("hermano.md")), "`..` que escapa de la carpeta");
    assert!(permitida_(exacto.clone()), "archivo exacto de la lista, aunque no esté en carpetas");
    assert!(!permitida_(exe), ".exe dentro de la carpeta");
    assert!(!permitida_(json), ".json dentro de la carpeta");
    assert!(!permitida_(raiz.join("no-existe.md")), "ruta inexistente");
    assert!(!permitida_(permitida.clone()), "una carpeta no es un archivo");

    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn listar_agrupa_y_pone_primero_la_memoria_del_proyecto() {
    let raiz = temporal("memclaude_tests_listar");
    let home = raiz.join("home");
    let proyecto = raiz.join("proyecto");
    std::fs::create_dir_all(home.join(".claude")).expect("crear .claude");
    std::fs::create_dir_all(&proyecto).expect("crear proyecto");
    std::fs::write(home.join(".claude").join("CLAUDE.md"), "global").expect("CLAUDE.md global");
    std::fs::write(proyecto.join("CLAUDE.md"), "del proyecto").expect("CLAUDE.md del proyecto");

    let slug = slug_proyecto(&proyecto);
    let memoria_propia = home.join(".claude").join("projects").join(&slug).join("memory");
    std::fs::create_dir_all(&memoria_propia).expect("crear memoria propia");
    std::fs::write(memoria_propia.join("MEMORY.md"), "memoria").expect("escribir MEMORY.md");

    let memoria_otro = home.join(".claude").join("projects").join("otro").join("memory");
    std::fs::create_dir_all(&memoria_otro).expect("crear memoria de otro");
    std::fs::write(memoria_otro.join("x.md"), "x").expect("escribir x.md");

    // Proyecto sin archivos de memoria: su grupo no debe aparecer.
    std::fs::create_dir_all(home.join(".claude").join("projects").join("vacio")).expect("crear proyecto vacío");

    let grupos = listar(&home, &proyecto);
    let nombres: Vec<&str> = grupos.iter().filter_map(|g| g["grupo"].as_str()).collect();

    assert!(nombres.contains(&"Global"), "falta el grupo Global: {nombres:?}");
    let i_propio = nombres
        .iter()
        .position(|n| n.starts_with("Memoria de este proyecto"))
        .unwrap_or_else(|| panic!("falta el grupo de este proyecto: {nombres:?}"));
    let i_otro = nombres
        .iter()
        .position(|n| *n == "otro")
        .unwrap_or_else(|| panic!("falta el grupo 'otro': {nombres:?}"));
    assert!(i_propio < i_otro, "la memoria de este proyecto debe ir antes: {nombres:?}");
    assert!(!nombres.contains(&"vacio"), "un grupo sin archivos no debe aparecer: {nombres:?}");

    // Y cada grupo trae sus archivos.
    let global = grupos.iter().find(|g| g["grupo"] == "Global").expect("grupo Global");
    assert_eq!(global["archivos"][0]["nombre"], "CLAUDE.md");
    let propio = &grupos[i_propio];
    assert_eq!(propio["archivos"][0]["nombre"], "MEMORY.md");

    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn indice_memoria_recorta_por_la_cola() {
    let raiz = temporal("memclaude_tests_indice_memoria");
    let home = raiz.join("home");
    let proyecto = raiz.join("proyecto");
    let memoria = home.join(".claude").join("projects").join(slug_proyecto(&proyecto)).join("memory");
    std::fs::create_dir_all(&memoria).expect("crear memoria");
    std::fs::write(memoria.join("MEMORY.md"), "0123456789").expect("escribir MEMORY.md");

    assert_eq!(indice_memoria(&home, &proyecto, 4), "6789", "recorta a los últimos `max` caracteres");
    assert_eq!(indice_memoria(&home, &proyecto, 40), "0123456789", "si cabe entero, no recorta");
    assert_eq!(indice_memoria(&home, &proyecto, 0), "", "max=0 deja la cadena vacía");
    let sin_memoria = raiz.join("sin-memoria");
    assert_eq!(indice_memoria(&home, &sin_memoria, 10), "", "archivo inexistente -> \"\"");

    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn leer_solo_archivos_permitidos() {
    let raiz = temporal("memclaude_tests_leer");
    let home = raiz.join("home");
    let proyecto = raiz.join("proyecto");
    let orq = raiz.join("orq");
    std::fs::create_dir_all(home.join(".claude")).expect("crear .claude");
    std::fs::create_dir_all(&proyecto).expect("crear proyecto");
    std::fs::create_dir_all(orq.join("memoria")).expect("crear memoria del orquestador");

    let dentro = orq.join("memoria").join("proyecto.md");
    std::fs::write(&dentro, "contenido permitido").expect("escribir proyecto.md");
    let fuera = raiz.join("secreto.md");
    std::fs::write(&fuera, "no permitido").expect("escribir secreto.md");

    assert_eq!(
        leer(&dentro, &home, &proyecto, &orq).as_deref(),
        Some("contenido permitido"),
        "orq\\memoria\\proyecto.md es legible"
    );
    assert_eq!(leer(&fuera, &home, &proyecto, &orq), None, "un archivo fuera de las carpetas no se lee");

    let _ = std::fs::remove_dir_all(&raiz);
}
