use super::*;

#[test]
fn salida_vacia_da_vector_vacio() {
    assert!(parsear_porcelain("").is_empty());
}

#[test]
fn estados_y_rutas_se_conservan() {
    let v = parsear_porcelain(" M src/main.rs\0?? nuevo.txt\0A  otro.rs\0");
    assert_eq!(
        v,
        vec![
            Cambio { estado: " M".into(), ruta: "src/main.rs".into() },
            Cambio { estado: "??".into(), ruta: "nuevo.txt".into() },
            Cambio { estado: "A ".into(), ruta: "otro.rs".into() },
        ]
    );
}

#[test]
fn renombre_descarta_la_ruta_original() {
    let v = parsear_porcelain("R  nuevo.rs\0viejo.rs\0 M x.rs\0");
    assert_eq!(
        v,
        vec![
            Cambio { estado: "R ".into(), ruta: "nuevo.rs".into() },
            Cambio { estado: " M".into(), ruta: "x.rs".into() },
        ]
    );
    assert!(!v.iter().any(|c| c.ruta == "viejo.rs"), "la ruta original de un renombre no es un cambio");
}

#[test]
fn conserva_espacios_y_acentos() {
    let v = parsear_porcelain("?? mi carpeta/ñandú.txt\0");
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].estado, "??");
    assert_eq!(v[0].ruta, "mi carpeta/ñandú.txt");
}

#[test]
fn ignora_basura_sin_panico() {
    for basura in ["", "a", "ab", "abc", "abcd", "hola mundo", "\0\0\0"] {
        assert!(parsear_porcelain(basura).is_empty(), "debería ignorar {basura:?}");
    }

    let v = parsear_porcelain("basura\0 M ok.rs\0");
    assert_eq!(v, vec![Cambio { estado: " M".into(), ruta: "ok.rs".into() }]);
}

#[test]
fn multibyte_al_inicio_no_entra_en_panico() {
    // "ñ x" es una entrada válida (estado de 1 carácter + ruta); las otras se descartan. Lo que importa: sin pánico.
    let v = parsear_porcelain("ñ x\0añ y\0ññ z\0");
    assert!(v.len() <= 1);
}

