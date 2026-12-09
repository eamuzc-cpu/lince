use super::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

// ---------- helpers ----------

/// Carpeta temporal única por test (nombre + pid + nanosegundos + contador).
fn temp_dir(test: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-pruebas-{test}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn escribir(base: &Path, rel: &str, contenido: &str) {
    let p = base.join(rel);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(p, contenido).unwrap();
}

fn fallo(nombre: &str, archivo: &str, linea: u32, mensaje: &str) -> Fallo {
    Fallo { nombre: nombre.into(), archivo: Some(archivo.into()), linea: Some(linea), mensaje: mensaje.into() }
}

// ---------- detección ----------

#[test]
fn detectar_cargo_toml() {
    let d = temp_dir("detectar_cargo_toml");
    escribir(&d, "Cargo.toml", "[package]\nname = \"x\"\n");
    let c = detectar(&d).expect("Cargo.toml debería dar cargo test");
    assert_eq!(c.comando, vec!["cargo".to_string(), "test".to_string()]);
    assert_eq!(c.fuente, "Cargo.toml");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn detectar_package_json_con_script_test() {
    let d = temp_dir("detectar_package_json_con_script_test");
    escribir(&d, "package.json", r#"{"scripts":{"test":"jest"}}"#);
    let c = detectar(&d).expect("package.json con scripts.test debería dar npm test");
    assert_eq!(c.comando, vec!["npm".to_string(), "test".to_string()]);
    assert_eq!(c.fuente, "package.json");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn detectar_package_json_sin_script_test_es_none() {
    let d = temp_dir("detectar_package_json_sin_script_test_es_none");
    escribir(&d, "package.json", r#"{"scripts":{"build":"tsc"}}"#);
    assert!(detectar(&d).is_none(), "sin script test y sin nada más no hay comando");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn detectar_pytest_ini() {
    let d = temp_dir("detectar_pytest_ini");
    escribir(&d, "pytest.ini", "[pytest]\n");
    let c = detectar(&d).expect("pytest.ini debería dar pytest -q");
    assert_eq!(c.comando, vec!["pytest".to_string(), "-q".to_string()]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn detectar_pyproject_toml() {
    let d = temp_dir("detectar_pyproject_toml");
    escribir(&d, "pyproject.toml", "[tool.pytest.ini_options]\n");
    let c = detectar(&d).expect("pyproject.toml debería dar pytest -q");
    assert_eq!(c.comando, vec!["pytest".to_string(), "-q".to_string()]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn detectar_lince_proyecto_gana_a_cargo() {
    let d = temp_dir("detectar_lince_proyecto_gana_a_cargo");
    escribir(&d, "Cargo.toml", "[package]\nname = \"x\"\n");
    escribir(&d, ".lince/proyecto.toml", "tests = \"pnpm run test:ci\"\n");
    let c = detectar(&d).expect(".lince/proyecto.toml debería mandar");
    assert_eq!(c.comando, vec!["pnpm".to_string(), "run".to_string(), "test:ci".to_string()]);
    assert_eq!(c.fuente, ".lince/proyecto.toml");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn detectar_lince_tests_vacio_es_none() {
    let d = temp_dir("detectar_lince_tests_vacio_es_none");
    escribir(&d, ".lince/proyecto.toml", "tests = \"\"\n");
    assert!(detectar(&d).is_none(), "un tests vacío no es un comando");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn detectar_carpeta_vacia_es_none() {
    let d = temp_dir("detectar_carpeta_vacia_es_none");
    assert!(detectar(&d).is_none(), "carpeta vacía no tiene nada que correr");
    let _ = std::fs::remove_dir_all(&d);
}

// ---------- resumen: cargo ----------

#[test]
fn resumir_cargo_un_test_que_falla() {
    let salida = r#"running 2 tests
test a::b ... ok
test a::c ... FAILED

failures:

---- a::c stdout ----
thread 'a::c' panicked at src/a.rs:10:5:
assertion `left == right` failed
  left: 1
 right: 2
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace

failures:
    a::c

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
"#;
    let r = resumir(salida, false);
    assert_eq!((r.pasan, r.fallan, r.total), (1, 1, 2), "{r:?}");
    assert_eq!(r.fallos.len(), 1, "{r:?}");
    let f = &r.fallos[0];
    assert_eq!(f.nombre, "a::c");
    assert_eq!(f.archivo.as_deref(), Some("src/a.rs"));
    assert_eq!(f.linea, Some(10));
    assert!(f.mensaje.contains("assertion `left == right` failed"), "mensaje: {:?}", f.mensaje);
}

#[test]
fn resumir_cargo_panico_con_pid_y_ruta_windows() {
    // Rust nuevo imprime el id del hilo y en Windows la ruta con `\`.
    let salida = r#"running 1 test
test x ... FAILED

---- x stdout ----
thread 'x' (1234) panicked at src\a.rs:10:5:
algo salio mal

failures:
    x

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
"#;
    let r = resumir(salida, false);
    assert_eq!((r.pasan, r.fallan, r.total), (0, 1, 1), "{r:?}");
    assert_eq!(r.fallos.len(), 1, "{r:?}");
    let f = &r.fallos[0];
    assert_eq!(f.nombre, "x");
    assert_eq!(f.archivo.as_deref(), Some(r"src\a.rs"));
    assert_eq!(f.linea, Some(10));
    assert_eq!(f.mensaje, "algo salio mal");
}

#[test]
fn resumir_cargo_varios_test_result_se_suman() {
    let salida = r#"running 1 test
test a ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
"#;
    let r = resumir(salida, false);
    assert_eq!((r.pasan, r.fallan, r.total), (3, 1, 4), "{r:?}");
}

#[test]
fn resumir_cargo_error_de_compilacion() {
    let salida = r#"   Compiling app v0.1.0
error[E0308]: mismatched types
 --> src/a.rs:3:5
  |
3 |     let x: u8 = "hola";
  |            ^^ expected `u8`, found `&str`

error: could not compile `app` (bin "app") due to 1 previous error
"#;
    let r = resumir(salida, false);
    assert_eq!(r.fallos.len(), 1, "{r:?}");
    let f = &r.fallos[0];
    assert_eq!(f.nombre, "compilación");
    assert_eq!(f.archivo.as_deref(), Some("src/a.rs"));
    assert_eq!(f.linea, Some(3));
    assert!(f.mensaje.contains("E0308"), "mensaje: {:?}", f.mensaje);
}

// ---------- resumen: jest / vitest ----------

#[test]
fn resumir_jest() {
    let salida = r#" FAIL  src/a.test.js
  ● suite › nombre

    expect(received).toBe(expected) // Object.is equality

    Expected: 3
    Received: 2

      4 |   expect(1 + 1).toBe(3);
      5 | });
        at Object.<anonymous> (src/a.test.js:5:13)

Tests:       1 failed, 2 passed, 3 total
Snapshots:   0 total
Time:        0.8 s
Ran all test suites.
"#;
    let r = resumir(salida, false);
    assert_eq!((r.pasan, r.fallan, r.total), (2, 1, 3), "{r:?}");
    assert_eq!(r.fallos.len(), 1, "{r:?}");
    let f = &r.fallos[0];
    assert_eq!(f.nombre, "suite › nombre");
    assert_eq!(f.archivo.as_deref(), Some("src/a.test.js"));
    assert_eq!(f.linea, Some(5));
    assert!(f.mensaje.contains("Expected: 3"), "mensaje: {:?}", f.mensaje);
}

#[test]
fn resumir_vitest() {
    let salida = r#" FAIL  src/a.test.ts > s > n
AssertionError: expected 1 to be 2
 ❯ src/a.test.ts:5:13

      Tests  1 failed | 2 passed (3)
"#;
    let r = resumir(salida, false);
    assert_eq!((r.pasan, r.fallan, r.total), (2, 1, 3), "{r:?}");
    assert_eq!(r.fallos.len(), 1, "{r:?}");
    let f = &r.fallos[0];
    assert_eq!(f.nombre, "src/a.test.ts > s > n");
    assert_eq!(f.archivo.as_deref(), Some("src/a.test.ts"));
    assert_eq!(f.linea, Some(5));
    assert!(f.mensaje.contains("AssertionError"), "mensaje: {:?}", f.mensaje);
}

// ---------- resumen: pytest ----------

#[test]
fn resumir_pytest_q() {
    let salida = r#"============ test session starts ============
collected 2 items

test_a.py::test_ok PASSED                                            [ 50%]
test_a.py::test_x FAILED                                             [100%]

=================================== FAILURES ===================================
_________________________________ test_x __________________________________

    def test_x():
>       assert 1 == 2
E       assert 1 == 2

test_a.py:3: AssertionError
=========================== short test summary info ============================
FAILED test_a.py::test_x - assert 1 == 2
========================= 1 failed, 1 passed in 0.02s =========================
"#;
    let r = resumir(salida, false);
    assert_eq!((r.pasan, r.fallan, r.total), (1, 1, 2), "{r:?}");
    assert_eq!(r.fallos.len(), 1, "{r:?}");
    let f = &r.fallos[0];
    assert_eq!(f.nombre, "test_x");
    assert_eq!(f.archivo.as_deref(), Some("test_a.py"));
    assert_eq!(f.linea, Some(3));
    assert_eq!(f.mensaje, "assert 1 == 2");
}

// ---------- resumen: desconocido ----------

#[test]
fn resumir_desconocido_con_fail_marca_la_linea() {
    let salida = r#"arrancando
FAIL src/x.js:3:1 algo se rompio
fin"#;
    let r = resumir(salida, false);
    assert_eq!(r.fallos.len(), 1, "{r:?}");
    let f = &r.fallos[0];
    assert_eq!(f.nombre, "salida");
    assert_eq!(f.archivo.as_deref(), Some("src/x.js"));
    assert_eq!(f.linea, Some(3));
    assert!(f.mensaje.contains("algo se rompio"), "mensaje: {:?}", f.mensaje);
}

#[test]
fn resumir_desconocido_muestra_la_cola() {
    let salida = "uno\ndos\ntres\ncuatro\ncinco\nseis\nsiete\n";
    let r = resumir(salida, false);
    assert_eq!(r.fallos.len(), 1, "{r:?}");
    let f = &r.fallos[0];
    assert_eq!(f.nombre, "salida");
    assert!(f.archivo.is_none(), "{f:?}");
    // Sin líneas de fallo reconocibles se muestra la cola (las últimas 5 líneas).
    assert!(f.mensaje.contains("tres"), "mensaje: {:?}", f.mensaje);
    assert!(f.mensaje.contains("siete"), "mensaje: {:?}", f.mensaje);
}

#[test]
fn resumir_ok_sin_formato_no_tiene_fallos() {
    let r = resumir("todo bien\nlisto\n", true);
    assert_eq!((r.pasan, r.fallan, r.total), (0, 0, 0), "{r:?}");
    assert!(r.fallos.is_empty(), "{r:?}");
}

// ---------- texto para el director ----------

#[test]
fn texto_director_con_conteos_y_fallos() {
    let r = Resumen {
        pasan: 3,
        fallan: 2,
        total: 5,
        fallos: vec![
            fallo("tests::suma", "src/a.rs", 10, "assertion failed"),
            fallo("tests::resta", "src/b.rs", 3, "panic inesperado"),
        ],
    };
    let t = texto_director(&r, false, "");
    assert!(t.contains("TESTS FALLIDOS"), "{t}");
    assert!(t.contains("3 pasan"), "{t}");
    assert!(t.contains("2 fallan"), "{t}");
    assert!(t.contains("5 en total"), "{t}");
    assert!(t.contains("[src/a.rs:10]"), "{t}");
    assert!(t.contains("[src/b.rs:3]"), "{t}");
    assert!(t.contains("tests::suma"), "{t}");
    assert!(t.contains("assertion failed"), "{t}");

    let ok = texto_director(&Resumen { pasan: 5, fallan: 0, total: 5, fallos: vec![] }, true, "");
    assert!(ok.contains("TESTS OK"), "{ok}");
}

#[test]
fn texto_director_incluye_el_motivo() {
    let t = texto_director(&Resumen::default(), false, "cancelado");
    assert!(t.contains("cancelado"), "{t}");
}

#[test]
fn texto_director_no_pasa_de_3000_caracteres() {
    let largos: Vec<Fallo> = (0..30)
        .map(|i| fallo(&format!("caso_{i}_{}", "n".repeat(60)), &format!("src/archivo_largo_{i}.rs"), i + 1, &"x".repeat(280)))
        .collect();
    let r = Resumen { pasan: 0, fallan: 30, total: 30, fallos: largos };
    let t = texto_director(&r, false, "cancelado");
    assert!(t.chars().count() <= MAX_DIRECTOR, "{} caracteres", t.chars().count());
    assert!(t.chars().count() <= 3000, "{} caracteres", t.chars().count());
    assert!(t.contains("TESTS FALLIDOS"), "{t}");
}

// ---------- avance ----------

#[test]
fn avance_running_da_el_total() {
    assert_eq!(avance("running 12 tests"), (12, 0));
    assert_eq!(avance("running 0 tests"), (0, 0));
}

#[test]
fn avance_test_ok_cuenta_uno_hecho() {
    assert_eq!(avance("test a::b ... ok"), (0, 1));
}

#[test]
fn avance_test_result_no_cuenta() {
    assert_eq!(avance("test result: ok. 12 passed; 0 failed; 0 ignored"), (0, 0));
}

#[test]
fn es_fallo_solo_con_la_linea_de_un_test_que_fallo() {
    assert!(es_fallo("test a::b ... FAILED"));
    assert!(!es_fallo("test a::b ... ok"));
    assert!(!es_fallo("test result: FAILED. 1 passed; 1 failed; 0 ignored"), "el resumen no es un test");
    assert!(!es_fallo("FAILED"));
    assert!(!es_fallo("tests failed ... FAILED"), "no empieza por «test »");
    // un test que falló sigue contando como hecho para la barra
    assert_eq!(avance("test a::b ... FAILED"), (0, 1));
}

#[test]
fn avance_linea_cualquiera_no_cuenta() {
    assert_eq!(avance("corriendo la suite"), (0, 0));
    assert_eq!(avance(""), (0, 0));
}

// ---------- v18: más detección, sugerencias y guardar ----------

#[test]
fn detectar_uv_pytest_node_test_y_go() {
    let d = temp_dir("v18_uv");
    escribir(&d, "pyproject.toml", "[project]\nname='x'\n");
    escribir(&d, "uv.lock", "");
    assert_eq!(detectar(&d).unwrap().comando, ["uv", "run", "pytest", "-q"]);
    let d = temp_dir("v18_tests_py");
    escribir(&d, "tests/test_a.py", "def test_a(): pass\n");
    assert_eq!(detectar(&d).unwrap().comando, ["pytest", "-q"], "una carpeta tests/ con test_*.py basta");
    let d = temp_dir("v18_node");
    escribir(&d, "util.test.mjs", "");
    assert_eq!(detectar(&d).unwrap().comando, ["node", "--test"]);
    let d = temp_dir("v18_node_sub");
    escribir(&d, "tests/a.mjs", "");
    assert_eq!(detectar(&d).unwrap().comando, ["node", "--test"]);
    let d = temp_dir("v18_go");
    escribir(&d, "go.mod", "module x\n");
    assert_eq!(detectar(&d).unwrap().comando, ["go", "test", "./..."]);
    // El script de relleno de `npm init` no es un test; el real sí.
    let d = temp_dir("v18_npm_relleno");
    escribir(&d, "package.json", r#"{"scripts":{"test":"echo \"Error: no test specified\" && exit 1"}}"#);
    assert!(detectar(&d).is_none());
    escribir(&d, "package.json", r#"{"scripts":{"test":"vitest"}}"#);
    assert_eq!(detectar(&d).unwrap().comando, ["npm", "test"]);
}

#[test]
fn el_comando_entre_comillas_es_una_sola_palabra() {
    assert_eq!(partir(r#"cargo test --manifest-path "Mi Proyecto/Cargo.toml""#), ["cargo", "test", "--manifest-path", "Mi Proyecto/Cargo.toml"]);
    assert_eq!(partir("  a   b  "), ["a", "b"]);
    assert!(partir("   ").is_empty());
}

#[test]
fn sin_nada_en_la_carpeta_se_sugiere_el_proyecto_de_una_subcarpeta() {
    let d = temp_dir("v18_sug");
    escribir(&d, "app/Cargo.toml", "[package]\nname='a'\n");
    escribir(&d, "Mi Sitio/package.json", r#"{"scripts":{"test":"jest"}}"#);
    escribir(&d, "docs/leeme.md", "");
    escribir(&d, "node_modules/x/package.json", r#"{"scripts":{"test":"y"}}"#);
    assert!(detectar(&d).is_none());
    let s = sugerencias(&d);
    assert_eq!(s, ["cargo test --manifest-path app/Cargo.toml", "npm test --prefix \"Mi Sitio\""], "{s:?}");
    // Lo sugerido se puede guardar y después se detecta (con el nombre con espacios intacto).
    let g = guardar_comando(&d, &s[1]).unwrap();
    let c = detectar(&d).unwrap();
    assert_eq!(c.comando.last().unwrap(), "Mi Sitio");
    assert_eq!((c.fuente, c.comando), (".lince/proyecto.toml", partir(&g)));
}

#[test]
fn guardar_conserva_lo_demas_y_rechaza_comandos_malos() {
    let d = temp_dir("v18_guardar");
    escribir(&d, ".lince/proyecto.toml", "# mío\ndev = \"npm run dev\"\n");
    guardar_comando(&d, "  cargo test  ").unwrap();
    let t = std::fs::read_to_string(d.join(".lince/proyecto.toml")).unwrap();
    assert!(t.contains("# mío") && t.contains("dev = \"npm run dev\"") && t.contains("tests = \"cargo test\""), "{t}");
    for malo in ["", "   ", "a\nb"] {
        assert!(guardar_comando(&d, malo).is_err(), "{malo:?}");
    }
    assert!(guardar_comando(&d, &"x".repeat(301)).is_err());
}