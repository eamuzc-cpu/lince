use super::*;

// ---------- ORP ----------

#[test]
fn orp_indice_casos() {
    assert_eq!(orp_indice(0), 0);
    assert_eq!(orp_indice(1), 0);
    assert_eq!(orp_indice(2), 1);
    assert_eq!(orp_indice(5), 1);
    assert_eq!(orp_indice(6), 2);
    assert_eq!(orp_indice(9), 2);
    assert_eq!(orp_indice(10), 3);
    assert_eq!(orp_indice(13), 3);
    assert_eq!(orp_indice(14), 4);
    assert_eq!(orp_indice(40), 4);
}

#[test]
fn orp_en_token_casos() {
    assert_eq!(orp_en_token("hola"), 1);
    assert_eq!(orp_en_token("a"), 0);
    // Salta la puntuación inicial: ini=1, núcleo "Hola"=4 -> 1+1
    assert_eq!(orp_en_token("¿Hola?"), 2);
    assert_eq!(orp_en_token("extraordinariamente"), 4);
    // Un token solo de puntuación no entra en pánico.
    let i = orp_en_token("...");
    assert!(i < 3);
    assert_eq!(orp_en_token(""), 0);
}

// ---------- fin de frase y pesos ----------

#[test]
fn fin_de_frase_casos() {
    assert!(fin_de_frase("casa."));
    assert!(fin_de_frase("¡Hola!"));
    assert!(fin_de_frase("¿Quien?"));
    assert!(fin_de_frase("fin…"));
    assert!(fin_de_frase("basta.\""));
    assert!(fin_de_frase("(listo.)"));
    assert!(!fin_de_frase("hola,"));
    assert!(!fin_de_frase("nota:"));
    assert!(!fin_de_frase("casa"));
}

#[test]
fn factor_puntuacion_casos() {
    assert_eq!(factor_puntuacion("fin."), 1.5);
    assert_eq!(factor_puntuacion("pregunta?"), 1.5);
    assert_eq!(factor_puntuacion("lista:"), 1.5);
    assert_eq!(factor_puntuacion("uno,"), 1.2);
    assert_eq!(factor_puntuacion("dos;"), 1.2);
    assert_eq!(factor_puntuacion("tres"), 1.0);
    assert_eq!(factor_puntuacion("\"fin.\""), 1.5);
}

#[test]
fn factor_palabra_casos() {
    assert_eq!(factor_palabra("casa"), 1.0);
    assert_eq!(factor_palabra("extraordinaria"), 1.3); // 14 letras
    assert_eq!(factor_palabra("doceletrasss"), 1.0); // 12 letras
    assert_eq!(factor_palabra("treceletrasss"), 1.3); // 13 letras
    assert_eq!(factor_palabra("hola,,,,,,,,,,,,"), 1.0);
}

#[test]
fn peso_bloque_casos() {
    assert!((peso_bloque(&["hola"]) - 1.0).abs() < 1e-5);
    assert!((peso_bloque(&["hola", "mundo."]) - 3.0).abs() < 1e-5);
    assert!((peso_bloque(&["extraordinaria"]) - 1.3).abs() < 1e-5);
    assert!((peso_bloque(&["extraordinaria", "fin."]) - 3.45).abs() < 1e-5);
    assert_eq!(peso_bloque(&[]), 0.0);
}

#[test]
fn duracion_ms_casos() {
    assert_eq!(duracion_ms(1.0, 300), 200.0);
    assert_eq!(duracion_ms(2.0, 600), 200.0);
    assert_eq!(duracion_ms(1.0, 0), 60_000.0);
}

// ---------- limitar ----------

#[test]
fn limitar_casos() {
    let (t, rec) = limitar("hola");
    assert_eq!(t, "hola");
    assert!(!rec);

    let largo = "a".repeat(LIMITE_CHARS + 10);
    let (t, rec) = limitar(&largo);
    assert_eq!(t.chars().count(), LIMITE_CHARS);
    assert!(rec);

    let acentos = "ñ".repeat(LIMITE_CHARS + 1);
    let (t, rec) = limitar(&acentos);
    assert_eq!(t.chars().count(), LIMITE_CHARS);
    assert!(rec);
}

// ---------- dividir_bloques ----------

#[test]
fn dividir_bloques_vacios() {
    assert!(dividir_bloques("", 1).is_empty());
    assert!(dividir_bloques("   \n\t ", 1).is_empty());
}

#[test]
fn dividir_bloques_chunk_1() {
    let bs = dividir_bloques("Hola mundo. Adios", 1);
    assert_eq!(bs.len(), 3);
    assert_eq!(bs[0].texto, "Hola");
    assert!(bs[0].frase_ini);
    assert_eq!(bs[1].texto, "mundo.");
    assert!(!bs[1].frase_ini);
    assert!((bs[1].peso - 1.5).abs() < 1e-5);
    assert_eq!(bs[2].texto, "Adios");
    assert!(bs[2].frase_ini);
}

#[test]
fn dividir_bloques_chunk_2_corta_en_frase() {
    let bs = dividir_bloques("Hola mundo. Adios", 2);
    let textos: Vec<&str> = bs.iter().map(|b| b.texto.as_str()).collect();
    assert_eq!(textos, vec!["Hola mundo.", "Adios"]);
    assert!(bs[0].frase_ini);
    assert!(bs[1].frase_ini);
}

#[test]
fn dividir_bloques_chunk_3() {
    let bs = dividir_bloques("uno dos tres cuatro cinco", 3);
    let textos: Vec<&str> = bs.iter().map(|b| b.texto.as_str()).collect();
    assert_eq!(textos, vec!["uno dos tres", "cuatro cinco"]);
}

#[test]
fn dividir_bloques_clamp() {
    // chunk 0 se trata como 1.
    let bs = dividir_bloques("uno dos tres cuatro cinco", 0);
    assert_eq!(bs.len(), 5);
    // chunk 99 se trata como 5.
    let bs = dividir_bloques("uno dos tres cuatro cinco", 99);
    assert_eq!(bs.len(), 1);
    assert_eq!(bs[0].texto, "uno dos tres cuatro cinco");
}

#[test]
fn dividir_bloques_orp_primer_token() {
    let bs = dividir_bloques("Hola mundo. Adios", 2);
    assert_eq!(bs[0].orp, orp_en_token("Hola"));
}

#[test]
fn dividir_bloques_normaliza_espacios() {
    let bs = dividir_bloques("Hola   mundo.\n\tAdios", 2);
    let textos: Vec<&str> = bs.iter().map(|b| b.texto.as_str()).collect();
    assert_eq!(textos, vec!["Hola mundo.", "Adios"]);
}

#[test]
fn dividir_bloques_corta_en_interrogacion() {
    let bs = dividir_bloques("uno dos? tres cuatro", 5);
    let textos: Vec<&str> = bs.iter().map(|b| b.texto.as_str()).collect();
    assert_eq!(textos, vec!["uno dos?", "tres cuatro"]);
}

#[test]
fn dividir_bloques_conserva_todas_las_palabras() {
    let texto = (0..30).map(|i| format!("w{i}")).collect::<Vec<_>>().join(" ");
    for chunk in 1..=5 {
        let total: usize = dividir_bloques(&texto, chunk).iter().map(|b| b.texto.split_whitespace().count()).sum();
        assert_eq!(total, 30, "chunk {chunk}");
    }
}

// ---------- atajos ----------

#[test]
fn parse_atajo_casos() {
    let a = parse_atajo("Ctrl+Alt+R").unwrap();
    assert_eq!(a.mods, MOD_CONTROL | MOD_ALT);
    assert_eq!(a.mods, 3);
    assert_eq!(a.vk, 0x52);
    assert_eq!(formatear_atajo(&a), "Ctrl+Alt+R");

    assert_eq!(normalizar_atajo("alt+ctrl+r").unwrap(), "Ctrl+Alt+R");

    let a = parse_atajo("Control+Shift+F5").unwrap();
    assert_eq!(a.mods, 6);
    assert_eq!(a.vk, 0x74);
    assert_eq!(formatear_atajo(&a), "Ctrl+Shift+F5");

    let a = parse_atajo("Win+Space").unwrap();
    assert_eq!(a.mods, 8);
    assert_eq!(a.vk, 0x20);

    let a = parse_atajo("Ctrl+.").unwrap();
    assert_eq!(a.vk, 0xBE);
    assert_eq!(formatear_atajo(&a), "Ctrl+.");

    assert_eq!(parse_atajo("Ctrl+Enter").unwrap().vk, 0x0D);
    assert_eq!(formatear_atajo(&parse_atajo("Ctrl+Escape").unwrap()), "Ctrl+Esc");
    assert_eq!(parse_atajo("Ctrl+Up").unwrap().vk, 0x26);
    assert_eq!(parse_atajo("Ctrl+1").unwrap().vk, 0x31);
    assert_eq!(normalizar_atajo("ctrl+ñ").unwrap(), "Ctrl+Ñ");

    let a = parse_atajo("Ctrl+Alt+Shift+Win+Q").unwrap();
    assert_eq!(a.mods, 15);
    assert_eq!(formatear_atajo(&a), "Ctrl+Alt+Shift+Win+Q");
}

#[test]
fn parse_atajo_errores() {
    for malo in ["R", "Ctrl", "Ctrl+Alt", "Ctrl+A+B", "Ctrl+€", "Ctrl+F13", "", "Ctrl++", "+", "Ctrl+Alt+"] {
        assert!(parse_atajo(malo).is_err(), "debería fallar: {malo:?}");
    }
}

#[test]
fn atajo_ida_y_vuelta() {
    for s in ["Ctrl+B", "Ctrl+J", "Ctrl+Alt+B", "Ctrl+.", "Ctrl+T", "Ctrl+W", "Ctrl+Enter", "Ctrl+Alt+R", "Shift+F1"] {
        let a = parse_atajo(s).unwrap();
        let t = formatear_atajo(&a);
        let b = parse_atajo(&t).unwrap();
        assert_eq!(a, b, "atajo {s}");
        assert_eq!(t, s, "texto de {s}");
        assert_eq!(t, formatear_atajo(&b));
    }
}
