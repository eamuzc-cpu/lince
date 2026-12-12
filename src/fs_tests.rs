use super::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Carpeta temporal única por test, bajo `std::env::temp_dir()`.
fn temp_dir(test: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-fs-{test}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn nombre_carpeta_valido_acepta_y_rechaza() {
    for n in ["prueba-lince", "mi proyecto 2", "a.b", "Ñandú"] {
        assert!(nombre_carpeta_valido(n), "debería aceptar {n:?}");
    }

    let largo = "a".repeat(101);
    let mut malos: Vec<String> = [
        "", " x", "x ", "x.", "..", "a..b", "a/b", "a\\b", "a:b", "a*b", "a?b", "a<b", "a>b", "a|b", "a\"b", "CON", "con", "nul.txt",
        "COM1", "LPT9", "a\u{7}b",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    malos.push(largo);
    for n in &malos {
        assert!(!nombre_carpeta_valido(n), "debería rechazar {n:?}");
    }
}

#[test]
fn ruta_dentro_solo_acepta_dentro_de_la_base() {
    let tmp = temp_dir("ruta-dentro");
    let base = tmp.join("proy");
    std::fs::create_dir_all(base.join("sub")).unwrap();
    let archivo = base.join("raiz.txt");
    std::fs::write(&archivo, "hola").unwrap();
    std::fs::write(base.join("sub").join("x.txt"), "hola").unwrap();

    // Carpeta hermana con prefijo parecido: no basta con comparar el texto del prefijo.
    let hermana = tmp.join("proy-otro");
    std::fs::create_dir_all(&hermana).unwrap();
    std::fs::write(hermana.join("otro.txt"), "hola").unwrap();

    // Archivo fuera de la base, para que `..` de verdad escape.
    std::fs::write(tmp.join("fuera.txt"), "hola").unwrap();

    // Sin el prefijo `\\?\` de `canonicalize`, como `normalizar` y `listar_archivos`.
    let dentro = ruta_dentro(&base, &archivo).expect("un archivo dentro de la base debe ser Some");
    assert!(dentro.ends_with(Path::new("raiz.txt")), "ruta inesperada: {dentro:?}");
    assert!(!dentro.to_string_lossy().starts_with(r"\\?\"), "con prefijo: {dentro:?}");

    let relativa = ruta_dentro(&base, Path::new("sub/x.txt")).expect("una ruta relativa dentro de la base debe ser Some");
    assert!(relativa.ends_with(Path::new("sub").join("x.txt")), "ruta inesperada: {relativa:?}");

    assert!(ruta_dentro(&base, &base).is_some(), "la propia base está dentro de la base");

    assert_eq!(ruta_dentro(&base, &hermana.join("otro.txt")), None);
    assert_eq!(ruta_dentro(&base, &hermana), None, "una hermana con prefijo parecido no está dentro");
    assert_eq!(ruta_dentro(&base, &base.join("..").join("fuera.txt")), None);
    assert_eq!(ruta_dentro(&base, &base.join("no-existe.txt")), None);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn listar_archivos_ignora_carpetas_pesadas_y_ordena() {
    let tmp = temp_dir("listar-archivos");
    let base = tmp.join("base");
    for d in ["src", "target", "node_modules", ".git"] {
        std::fs::create_dir_all(base.join(d)).unwrap();
    }
    std::fs::write(base.join("b.txt"), "b").unwrap();
    std::fs::write(base.join("A.txt"), "a").unwrap();

    let v = listar_archivos(&base, &base).unwrap();
    let nombres: Vec<&str> = v.iter().map(|e| e.nombre.as_str()).collect();
    assert_eq!(nombres, ["src", "A.txt", "b.txt"]);
    assert!(!nombres.contains(&"target"));
    assert!(!nombres.contains(&"node_modules"));
    assert!(!nombres.contains(&".git"));
    assert!(v[0].dir, "las carpetas van antes que los archivos");
    assert!(!v[1].dir && !v[2].dir);

    // Ruta fuera de la base y ruta que es un archivo.
    assert_eq!(listar_archivos(&base, &tmp), None);
    assert_eq!(listar_archivos(&base, &base.join("A.txt")), None);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn leer_texto_valida_tamano_binario_y_limites() {
    let tmp = temp_dir("leer-texto");
    let base = tmp.join("base");
    std::fs::create_dir_all(&base).unwrap();

    std::fs::write(base.join("normal.txt"), "texto normal").unwrap();
    std::fs::write(base.join("binario.txt"), [b'h', 0, b'x']).unwrap();
    std::fs::write(base.join("grande.txt"), "0123456789X").unwrap(); // 11 bytes > 10
    std::fs::write(tmp.join("fuera.txt"), "secreto").unwrap();

    assert_eq!(leer_texto(&base, Path::new("normal.txt"), 1000), Ok("texto normal".to_string()));
    assert_eq!(leer_texto(&base, &base.join("binario.txt"), 10), Err(ErrLectura::Binario));
    assert_eq!(leer_texto(&base, &base.join("grande.txt"), 10), Err(ErrLectura::Grande));
    assert_eq!(leer_texto(&base, &tmp.join("fuera.txt"), 1000), Err(ErrLectura::Fuera));
    assert_eq!(leer_texto(&base, &base.join("no-existe.txt"), 1000), Err(ErrLectura::Fuera));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn crear_proyecto_crea_readme_y_rechaza_invalidos() {
    let tmp = temp_dir("crear-proyecto");
    let padre = tmp.join("padre");
    std::fs::create_dir_all(&padre).unwrap();

    let ruta = crear_proyecto(&padre, "nuevo", true).unwrap();
    assert!(ruta.is_dir());
    let readme = ruta.join("README.md");
    assert!(readme.is_file());
    assert!(std::fs::read(&readme).unwrap().is_empty(), "README.md debe estar vacío");

    let sin_readme = crear_proyecto(&padre, "sin-readme", false).unwrap();
    assert!(sin_readme.is_dir());
    assert!(!sin_readme.join("README.md").exists());

    let err = crear_proyecto(&padre, "nuevo", true).unwrap_err();
    assert!(err.contains("ya existe"), "el error debe mencionar que ya existe: {err}");

    let antes = std::fs::read_dir(&padre).unwrap().count();
    for malo in ["a/b", ".."] {
        assert!(crear_proyecto(&padre, malo, true).is_err(), "{malo:?} debe ser rechazado");
    }
    assert_eq!(std::fs::read_dir(&padre).unwrap().count(), antes, "un nombre inválido no crea nada");
    assert!(!padre.join("a").exists());

    assert!(crear_proyecto(&tmp.join("no-existe"), "x", false).is_err());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn subcarpetas_solo_carpetas_visibles_y_ordenadas() {
    let tmp = temp_dir("subcarpetas");
    for d in ["zeta", "Alfa", ".oculta", "$RECYCLE.BIN"] {
        std::fs::create_dir_all(tmp.join(d)).unwrap();
    }
    std::fs::write(tmp.join("archivo.txt"), "x").unwrap();

    let v = subcarpetas(&tmp).unwrap();
    let nombres: Vec<&str> = v.iter().map(|e| e.nombre.as_str()).collect();
    assert_eq!(nombres, ["Alfa", "zeta"]);
    assert!(v.iter().all(|e| e.dir), "solo devuelve carpetas");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn limpiar_quita_el_prefijo_universal() {
    assert_eq!(limpiar(Path::new(r"\\?\C:\x")), PathBuf::from(r"C:\x"));
    let normal = Path::new(r"C:\carpeta\archivo.txt");
    assert_eq!(limpiar(normal), normal.to_path_buf());
}

#[test]
fn la_carpeta_de_cuentas_no_se_lista_ni_se_lee() {
    let base = std::env::temp_dir().join(format!("lince-protegida-{}", std::process::id()));
    let cuentas = base.join("memoria").join("cuentas");
    std::fs::create_dir_all(cuentas.join("ana")).unwrap();
    let secreto = cuentas.join("ana").join("notas.md");
    std::fs::write(&secreto, "x").unwrap();
    proteger(&cuentas);

    assert!(ruta_dentro(&base, &secreto).is_none());
    assert!(leer_texto(&base, &secreto, 1000).is_err());
    assert!(listar_archivos(&base, &cuentas).is_none());
    assert!(listar_archivos(&base, &base.join("memoria")).unwrap().is_empty());
    assert!(subcarpetas(&base.join("memoria")).unwrap().is_empty());
    assert!(crate::memclaude::ruta_permitida(&secreto, &[], &[base.join("memoria")]).is_none());
    let _ = std::fs::remove_dir_all(base);
}
#[test]
fn explorador_crea_mueve_renombra_y_manda_a_la_papelera_solo_dentro() {
    let base = temp_dir("explorador");
    let fuera = temp_dir("explorador-fuera");
    std::fs::create_dir_all(base.join("a")).unwrap();
    let f = crear_en(&base, &base, "nota.md", false).unwrap();
    assert!(f.is_file());
    assert!(crear_en(&base, &base, "nota.md", false).is_err(), "no pisa lo que existe");
    assert!(crear_en(&base, &base, "..\\x", true).is_err() && crear_en(&base, &fuera, "x", true).is_err(), "ni nombres raros ni fuera");
    let movido = mover(&base, &f, &base.join("a"), None).unwrap();
    assert!(movido.ends_with("a\\nota.md") || movido.ends_with("a/nota.md"));
    let ren = mover(&base, &movido, &base.join("a"), Some("otra.md")).unwrap();
    assert!(ren.is_file() && !movido.exists());
    assert!(mover(&base, &base.join("a"), &base.join("a"), None).is_err(), "no dentro de sí misma");
    assert!(mover(&base, &base, &base.join("a"), None).is_err(), "nunca la raíz");
    assert!(mover(&base, &ren, &fuera, None).is_err(), "nunca fuera de la sesión");
    assert!(a_papelera(&base, &base).is_err(), "nunca la raíz");
    a_papelera(&base, &ren).unwrap();
    assert!(!ren.exists());
}

#[test]
fn copia_lo_soltado_dentro_sin_pisar_ni_salir() {
    let raiz = std::env::temp_dir().join(format!("lince-copia-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    let (base, fuera) = (raiz.join("ses"), raiz.join("fuera"));
    std::fs::create_dir_all(base.join("docs")).unwrap();
    std::fs::create_dir_all(fuera.join("carpeta").join("sub")).unwrap();
    std::fs::write(fuera.join("a.txt"), "hola").unwrap();
    std::fs::write(fuera.join("carpeta").join("sub").join("b.txt"), "b").unwrap();
    let p = copiar_dentro(&base, &fuera.join("a.txt"), &base.join("docs")).unwrap();
    assert_eq!(std::fs::read_to_string(p).unwrap(), "hola");
    assert!(copiar_dentro(&base, &fuera.join("a.txt"), &base.join("docs")).is_err(), "no pisa");
    copiar_dentro(&base, &fuera.join("carpeta"), &base).unwrap();
    assert!(base.join("carpeta").join("sub").join("b.txt").is_file(), "carpetas con todo adentro");
    assert!(copiar_dentro(&base, &fuera.join("a.txt"), &fuera).is_err(), "el destino debe estar en la sesión");
    assert!(copiar_dentro(&base, &base, &base.join("docs")).is_err(), "no dentro de sí misma");
    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn el_editor_guarda_solo_archivos_que_existen_dentro_de_la_sesion() {
    let base = temp_dir("editor");
    let fuera = temp_dir("editor-fuera");
    std::fs::write(base.join("app.py"), "print(1)\n").unwrap();
    std::fs::write(fuera.join("x.py"), "no\n").unwrap();
    guardar(&base, &base.join("app.py"), "print(2)\n").unwrap();
    assert_eq!(std::fs::read_to_string(base.join("app.py")).unwrap(), "print(2)\n");
    assert!(!base.join("app.py.lince-tmp").exists(), "no deja el temporal");
    assert!(guardar(&base, &fuera.join("x.py"), "malo").is_err(), "nunca fuera de la sesión");
    assert!(guardar(&base, &base.join("nuevo.py"), "x").is_err(), "no crea archivos: eso es «Nuevo archivo»");
    assert!(guardar(&base, &base, "x").is_err(), "no pisa una carpeta");
    assert_eq!(std::fs::read_to_string(fuera.join("x.py")).unwrap(), "no\n");
}
