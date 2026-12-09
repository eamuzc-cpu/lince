use super::*;
use serde_json::json;

/// Una llave realista de cada familia que reconoce `redactar`.
fn llaves() -> Vec<&'static str> {
    vec![
        "sk-a1B2c3D4e5F6g7H8i9J0k1L2",
        "sk-ant-api03-abcdefghijklmnopqrstuvwx",
        "ghp_A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6",
        "github_pat_11ABCDEFG0123456789_abcdefghijklmnopqrstuv",
        "AIzaSyA1b2C3d4E5f6G7h8I9j0K1l2M3n4",
        "Bearer eyJhbGciOiJIUzI1NiJ9.abc.def",
        "xoxb-123456789012-abcdefghij",
    ]
}

#[test]
fn redacta_las_llaves_conocidas() {
    for clave in llaves() {
        let texto = format!("antes {clave} después");
        let r = redactar(&texto);
        assert!(r.contains(MARCA), "no se redactó {clave}: {r}");
        assert!(!r.contains(clave), "quedó la llave {clave}: {r}");
        // Lo de alrededor se conserva.
        assert!(r.starts_with("antes "), "{r}");
        assert!(r.ends_with(" después"), "{r}");
    }
}

#[test]
fn conserva_el_prefijo_de_la_llave() {
    let r = redactar("token: sk-a1B2c3D4e5F6g7H8i9J0k1L2");
    assert_eq!(r, "token: sk-[SECRETO-OCULTO]");

    let r = redactar("ghp_A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6");
    assert_eq!(r, "ghp_[SECRETO-OCULTO]");
}

#[test]
fn varias_llaves_en_el_mismo_texto() {
    let texto = "uno sk-a1B2c3D4e5F6g7H8i9J0k1L2 dos ghp_A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6 tres";
    let r = redactar(texto);
    assert_eq!(r.matches(MARCA).count(), 2, "{r}");
    assert!(!r.contains("a1B2c3D4"));
    assert!(!r.contains("A1b2C3d4"));
}

#[test]
fn texto_normal_no_cambia() {
    for t in [
        "desk-top",
        "risk-free",
        "task-force-de-nombre-muy-largo-aqui",
        "risk_free y task_force",
        "sk- corto",
        "Bearer corto",
        "",
    ] {
        let r = redactar(t);
        assert_eq!(r, t, "cambió un texto inocente: {t:?}");
        assert!(matches!(r, Cow::Borrowed(_)), "debería volver prestado: {t:?}");
    }
}

#[test]
fn acentos_y_emojis_alrededor_no_rompen() {
    let clave = "sk-a1B2c3D4e5F6g7H8i9J0k1L2";
    let texto = format!("🎉 ñandú señal: {clave} ✅ fin 👋");
    let r = redactar(&texto);
    assert!(r.contains(MARCA), "{r}");
    assert!(!r.contains(clave), "{r}");
    assert!(r.starts_with("🎉 ñandú señal: "), "{r}");
    assert!(r.ends_with(" ✅ fin 👋"), "{r}");

    // Sin secretos, el texto multibyte vuelve tal cual.
    let t = "corazón 💚, cañón y pingüino";
    assert_eq!(redactar(t), t);
}

#[test]
fn redactar_json_recorre_objetos_y_listas() {
    let clave = "ghp_A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6";
    let mut v = json!({
        "mensaje": format!("token {clave}"),
        "anidado": {
            "lista": [
                format!("Bearer {}", "eyJhbGciOiJIUzI1NiJ9.abc.def"),
                42,
                {"texto": format!("{clave} fin")}
            ]
        },
        "numero": 7,
        "bool": true,
        "nulo": null
    });
    redactar_json(&mut v);

    assert!(!v.to_string().contains(clave), "{v}");
    assert_eq!(v["mensaje"], json!("token ghp_[SECRETO-OCULTO]"));
    assert_eq!(v["anidado"]["lista"][0], json!("Bearer [SECRETO-OCULTO]"));
    assert_eq!(v["anidado"]["lista"][1], json!(42));
    assert_eq!(v["anidado"]["lista"][2]["texto"], json!("ghp_[SECRETO-OCULTO] fin"));
    assert_eq!(v["numero"], json!(7));
    assert_eq!(v["bool"], json!(true));
    assert!(v["nulo"].is_null());
}

#[test]
fn redactar_json_no_toca_las_claves() {
    let clave = "sk-a1B2c3D4e5F6g7H8i9J0k1L2";
    let mut v = json!({"valor": "limpio"});
    v.as_object_mut().unwrap().insert(clave.to_string(), json!("otro valor"));

    redactar_json(&mut v);

    // La clave es nuestra: se queda como está; los valores se redactan.
    assert!(v.get(clave).is_some(), "{v}");
    assert_eq!(v["valor"], json!("limpio"));
}

#[test]
fn redactar_json_deja_las_cadenas_limpias() {
    let mut v = json!({"a": "desk-top ok", "b": ["risk-free", "task-force"]});
    let antes = v.clone();
    redactar_json(&mut v);
    assert_eq!(v, antes);
}

// ---------- sin_llave_a_medias: retener la última palabra mientras llega ----------

#[test]
fn sin_llave_a_medias_quita_la_ultima_palabra_si_empieza_como_llave() {
    assert_eq!(sin_llave_a_medias("clave sk-ab"), "clave ");
    assert_eq!(sin_llave_a_medias("token: ghp_"), "token: ");
    assert_eq!(sin_llave_a_medias("mira AIza"), "mira ");
    assert_eq!(sin_llave_a_medias("xox"), "");
    // Sin espacios previos, la única palabra es la que se retiene.
    assert_eq!(sin_llave_a_medias("sk-ab"), "");
    assert_eq!(sin_llave_a_medias("github_pat_11AB"), "");
    assert_eq!(sin_llave_a_medias("Bearer"), "");
}

#[test]
fn sin_llave_a_medias_deja_igual_el_texto_normal() {
    for t in ["hola mundo", "riesgo asumido", "tarea hecha", "desk top", "una frase completa", ""] {
        assert_eq!(sin_llave_a_medias(t), t, "cambió un texto inocente: {t:?}");
    }
    // Una palabra a medias que no se parece a una llave se queda.
    assert_eq!(sin_llave_a_medias("hola mu"), "hola mu");
    assert_eq!(sin_llave_a_medias("clave s"), "clave s");
}

#[test]
fn sin_llave_a_medias_acentos_y_emojis_no_rompen() {
    // Un espacio multibyte (no separable) tampoco puede cortar dentro de un carácter.
    assert_eq!(sin_llave_a_medias("clave\u{a0}sk-ab"), "clave\u{a0}");

    for t in [
        "🎉 ñandú señal 🚀",
        "emoji 🎉 sk-a",
        "corazón 💚",
        "ñ",
        "pingüino 🐧 sk-",
        "  ",
        "",
    ] {
        let r = sin_llave_a_medias(t);
        // Nunca entra en pánico y siempre devuelve un prefijo del original.
        assert!(t.starts_with(r), "no es prefijo de {t:?}: {r:?}");
    }
    assert_eq!(sin_llave_a_medias("emoji 🎉 sk-a"), "emoji 🎉 ");
    assert_eq!(sin_llave_a_medias("🎉 ñandú señal 🚀"), "🎉 ñandú señal 🚀");
}

#[test]
fn redacta_las_llaves_de_nvidia() {
    let llave = "nvapi-AbCdEf0123456789_ghIJKLmnopQRSTuvwxYZ-0123456789abcdefghij";
    for texto in [format!("401 con {llave} rechazada"), format!("Authorization: Bearer {llave}"), format!("NVIDIA_API_KEY={llave}"), llave.to_string()] {
        let r = redactar(&texto);
        assert!(!r.contains(&llave[6..]), "quedó la llave: {r}");
        assert!(r.contains("nvapi-[SECRETO-OCULTO]") || r.contains("Bearer [SECRETO-OCULTO]"), "{r}");
    }
    assert_eq!(redactar("la variable nvapi-key no es una llave"), "la variable nvapi-key no es una llave", "demasiado corta");
    assert_eq!(redactar("minvapi-AbCdEf0123456789_ghIJKL"), "minvapi-AbCdEf0123456789_ghIJKL", "el prefijo tiene que empezar palabra");
    let mut v = json!({"texto": format!("clave {llave}"), "lista": [llave]});
    redactar_json(&mut v);
    assert!(!v.to_string().contains("AbCdEf0123456789"), "{v}");
    // Una llave que llega a trozos (streaming) no se enseña a medias.
    assert_eq!(sin_llave_a_medias("mi llave es nvapi-AbCdEf01"), "mi llave es ");
}

// ---------- cada familia de patrón tapa su valor (y ocultar las cuenta) ----------

#[test]
fn tapa_cada_familia_de_patron_y_cuenta_uno() {
    let casos = [
        ("nvapi-a1B2c3D4e5F6g7H8i9J0kLm", "nvapi-[SECRETO-OCULTO]"),
        ("sk-a1B2c3D4e5F6g7H8", "sk-[SECRETO-OCULTO]"),
        ("sk-ant-api03-a1B2c3D4e5F6g7H8", "sk-[SECRETO-OCULTO]"),
        ("AIzaSyA1b2c3D4e5F6g7H8i9J0k", "AIza[SECRETO-OCULTO]"),
        ("ghp_A1b2C3d4E5f6G7h8I9j0K1l2M3n4O5p6", "ghp_[SECRETO-OCULTO]"),
        ("github_pat_11ABCDEFG0123456789_abcdefghijkl", "github_pat_[SECRETO-OCULTO]"),
        ("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.a1B2c3D4e5F6g7H8i9J0k", MARCA),
    ];
    for (llave, tapado) in casos {
        let texto = format!("antes {llave} después");
        let (r, n) = ocultar(&texto);
        assert_eq!(n, 1, "no se contó una sola llave en {llave}: {r}");
        assert_eq!(r.as_ref(), format!("antes {tapado} después").as_str(), "no se tapó {llave}");
    }
}

#[test]
fn tapa_el_valor_asignado_a_un_nombre_de_llave() {
    let valor = "a1B2c3D4e5F6g7H8i9J0k1L2M3n4O5p";

    let entrada = format!("MI_API_KEY={valor}");

    let (r, n) = ocultar(&entrada);
    assert_eq!(n, 1, "{r}");
    assert_eq!(r, "MI_API_KEY=[SECRETO-OCULTO]");

    let entrada = format!("{{\"password\": \"{valor}\"}}");

    let (r, n) = ocultar(&entrada);
    assert_eq!(n, 1, "{r}");
    assert_eq!(r, "{\"password\": \"[SECRETO-OCULTO]\"}");

    let entrada = format!("token: '{valor}'");

    let (r, n) = ocultar(&entrada);
    assert_eq!(n, 1, "{r}");
    assert_eq!(r, "token: '[SECRETO-OCULTO]'");
}

#[test]
fn tapa_el_bloque_pem_completo_y_el_cortado() {
    // Bloque entero: desde BEGIN hasta el END, conservando lo de después.
    let bloque = "-----BEGIN RSA PRIVATE KEY-----\nMIIEa1B2c3D4e5F6g7H8\n-----END RSA PRIVATE KEY-----";
    let entrada = format!("{bloque} fin");
    let (r, n) = ocultar(&entrada);
    assert_eq!(n, 1, "{r}");
    assert_eq!(r, "[SECRETO-OCULTO] fin");

    // Cortado, sin END: se tapa hasta el final del texto.
    let cortado = "-----BEGIN RSA PRIVATE KEY-----\nMIIEa1B2c3D4";
    let (r, n) = ocultar(cortado);
    assert_eq!(n, 1, "{r}");
    assert_eq!(r, "[SECRETO-OCULTO]");
    assert_eq!(redactar(&format!("antes {cortado}")), "antes [SECRETO-OCULTO]");
}

// ---------- falsos positivos: el texto queda idéntico ----------

#[test]
fn no_tapa_hash_uuid_rutas_ni_codigo() {
    let casos = [
        "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0",
        "commit: a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0",
        "123e4567-e89b-12d3-a456-426614174000",
        "session_key: 123e4567-e89b-12d3-a456-426614174000",
        "key_path: src/claves2024/archivo123",
        "let token = leer_token_de_sesion(1234567)",
        "cache_key = \"lista_de_usuarios_pagina\"",
        "foreign key: user_id",
        "https://api.ejemplo.com/v1/recurso?id=42&limite=10",
        "-----BEGIN CERTIFICATE-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA\n-----END CERTIFICATE-----",
    ];
    for texto in casos {
        let (r, n) = ocultar(texto);
        assert_eq!(n, 0, "tapó un falso positivo: {texto}");
        assert_eq!(r, texto, "cambió un falso positivo: {texto}");
        assert_eq!(redactar(texto), texto, "redactar cambió un falso positivo: {texto}");
        assert!(matches!(r, Cow::Borrowed(_)), "debería volver prestado: {texto}");
    }
}

// ---------- conocer(): el valor exacto se tapa aunque no parezca llave ----------

#[test]
fn conocer_tapa_el_valor_exacto_aunque_no_parezca_llave() {
    let valor = "Zorro-azul-1987-xyz";
    conocer(valor);

    let texto = format!("la guardada es {valor} fin");
    let (r, n) = ocultar(&texto);
    assert_eq!(n, 1, "{r}");
    assert_eq!(r, "la guardada es [SECRETO-OCULTO] fin");
    assert_eq!(redactar(&texto), "la guardada es [SECRETO-OCULTO] fin");
    assert!(!r.contains(valor), "{r}");

    // Dos veces en el mismo texto: dos tramos.
    let entrada = format!("{valor} y {valor}");
    let (r, n) = ocultar(&entrada);
    assert_eq!(n, 2, "{r}");
    assert_eq!(r.as_ref(), format!("{MARCA} y {MARCA}").as_str());
}

#[test]
fn conocer_ignora_valores_demasiado_cortos_y_tapa_los_largos() {
    conocer("abcd123"); // 7 caracteres: no se guarda
    assert_eq!(redactar("abcd123"), "abcd123");
    assert_eq!(ocultar("abcd123").1, 0);

    let valor = "Lince-verde-4321-qrs";
    conocer(valor);
    let entrada = format!("mi {valor} aquí");
    let (r, n) = ocultar(&entrada);
    assert_eq!(n, 1, "{r}");
    assert_eq!(r, "mi [SECRETO-OCULTO] aquí");
}
