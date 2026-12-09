//! Tests del detector de menciones (los escribe el ayudante).
//!
//! Cada caso arma notas reales con `parsear` (así la huella sale del mismo camino que en la bóveda) y comprueba
//! `detectar`. Los índices de los pares son posiciones en el `Vec<Archivo>` que se pasa.
use super::*;
use crate::constelacion::{parsear, Archivo};

/// Una nota de prueba: `parsear` da título, alias y huella; el resto del `Archivo` no lo mira `detectar`.
fn nota(proyecto: &str, nombre: &str, texto: &str) -> Archivo {
    let p = parsear(texto, nombre);
    Archivo { proyecto: proyecto.to_string(), titulo: p.titulo, aliases: p.aliases, huella: p.huella, ..Default::default() }
}

/// ¿Aparece el par (quién, a quién)?
fn hay(ms: &[(u32, u32)], quien: usize, a_quien: usize) -> bool {
    ms.contains(&(quien as u32, a_quien as u32))
}

// -------------------- 1) mayúsculas y tildes --------------------

#[test]
fn menciona_sin_distinguir_mayusculas_ni_tildes() {
    let notas = vec![
        nota("alfa", "guia.md", "---\ntitle: Guía de Instalación Rápida\n---\n\nLos pasos, en orden.\n"),
        nota("alfa", "otra.md", "Lee la guia de instalacion rapida antes de empezar.\n"),
    ];
    let ms = detectar(&notas);
    assert!(hay(&ms, 1, 0), "«guia de instalacion rapida» menciona «Guía de Instalación Rápida»: {ms:?}");
}

// -------------------- 2) palabra dentro de palabra --------------------

#[test]
fn una_palabra_dentro_de_otra_no_cuenta() {
    let notas = vec![
        nota("alfa", "despensa.md", "---\ntitle: Despensa\n---\n\nLo que hay detrás.\n"),
        nota("alfa", "otra.md", "Abrimos varias midespensas en el barrio.\n"),
    ];
    let ms = detectar(&notas);
    assert!(!hay(&ms, 1, 0), "«midespensas» no menciona «Despensa»: {ms:?}");
    assert!(ms.is_empty(), "no hay ninguna mención: {ms:?}");
}

// -------------------- 3) código y cabecera YAML --------------------

#[test]
fn no_cuenta_dentro_de_codigo_ni_de_la_cabecera() {
    let texto = "---\ntitle: Donante\ndescription: Protocolo Kafka en la cabecera\n---\n\n\
                 ```\nProtocolo Kafka dentro de un cerco\n```\n\n\
                 Y también `Protocolo Kafka` en una línea de código.\n";
    let notas = vec![
        nota("alfa", "kafka.md", "---\ntitle: Protocolo Kafka\n---\n\nLa nota de verdad.\n"),
        nota("alfa", "donante.md", texto),
    ];
    let ms = detectar(&notas);
    assert!(ms.is_empty(), "ni la cabecera YAML ni el código mencionan: {ms:?}");
}

// -------------------- 4) enlaces y URL --------------------

#[test]
fn lo_ya_enlazado_y_las_url_no_cuentan() {
    let texto = "Ver [[Bitácora Lunar]] y [Bitácora Lunar](x.md) y además\n\
                 https://ejemplo.com/Bitacora-Lunar para el resto.\n";
    let notas = vec![
        nota("alfa", "bitacora.md", "---\ntitle: Bitácora Lunar\n---\n\nDiario de a bordo.\n"),
        nota("alfa", "donante.md", texto),
    ];
    let ms = detectar(&notas);
    assert!(ms.is_empty(), "enlaces y URL ya estaban escritos: {ms:?}");
}

// -------------------- 5) alias del frontmatter --------------------

#[test]
fn los_alias_del_frontmatter_tambien_se_detectan() {
    let notas = vec![
        nota("alfa", "principal.md", "---\ntitle: Nota Principal\naliases: [Nombre Secreto]\n---\n\nCuerpo.\n"),
        nota("alfa", "otra.md", "Eso lo cuenta el nombre secreto sin enlazarlo.\n"),
    ];
    let ms = detectar(&notas);
    assert!(hay(&ms, 1, 0), "el alias «Nombre Secreto» menciona la nota: {ms:?}");
}

// -------------------- 6) mismo proyecto y ambigüedad --------------------

#[test]
fn prefiere_el_mismo_proyecto_y_calla_si_es_ambiguo() {
    let notas = vec![
        nota("alfa", "mio.md", "---\ntitle: Motor Cuántico\n---\n\nDel proyecto alfa.\n"),
        nota("beta", "ajeno.md", "---\ntitle: Motor Cuántico\n---\n\nDel proyecto beta.\n"),
        nota("alfa", "local.md", "Ajustamos el motor cuantico en alfa.\n"),
        nota("gamma", "foraneo.md", "Ajustamos el motor cuantico en gamma.\n"),
    ];
    let ms = detectar(&notas);
    assert!(hay(&ms, 2, 0), "la nota de alfa menciona la del mismo proyecto: {ms:?}");
    assert!(!hay(&ms, 2, 1), "no debe caer en la nota del otro proyecto: {ms:?}");
    assert!(!ms.iter().any(|&(quien, _)| quien == 3), "fuera del proyecto y ambiguo no menciona: {ms:?}");
}

// -------------------- 7) títulos genéricos, cortos y demasiado comunes --------------------

#[test]
fn genericos_cortos_y_demasiado_comunes_no_mencionan() {
    let mut notas = vec![
        nota("alfa", "plan.md", "---\ntitle: Plan\n---\n\nCosas por hacer.\n"),
        nota("alfa", "readme.md", "---\ntitle: README\n---\n\nCómo se arranca.\n"),
        nota("alfa", "corta.md", "---\ntitle: Ix\n---\n\nNada.\n"),
        nota("alfa", "delta.md", "---\ntitle: Delta Vorágine\n---\n\nLa nota rara.\n"),
    ];
    // 26 notas la nombran: más del tope max(25, n/40) → es una palabra corriente de la bóveda.
    for i in 0..26 {
        notas.push(nota("alfa", &format!("d{i:02}.md"), "Hablamos de Delta Vorágine en el trabajo.\n"));
    }
    let ms = detectar(&notas);
    assert!(ms.is_empty(), "ni genéricos, ni cortos, ni la palabra ubicua mencionan: {ms:?}");
}

// -------------------- 8) una nota nueva, sin releer las viejas --------------------

#[test]
fn una_nota_nueva_queda_mencionada_por_las_viejas() {
    // Las huellas se calculan ahora: la nota destino todavía no existe.
    let mut notas = vec![
        nota("alfa", "vieja1.md", "Hoy miramos la aurora boreal desde el cerro.\n"),
        nota("alfa", "vieja2.md", "Otra aurora boreal, la misma idea.\n"),
    ];
    let huellas: Vec<usize> = notas.iter().map(|n| n.huella.len()).collect();
    // Aparece la nota nueva: solo su título, sin cuerpo ni vuelta a leer las viejas.
    notas.push(Archivo { proyecto: "alfa".to_string(), titulo: "Aurora Boreal".to_string(), ..Default::default() });
    let ms = detectar(&notas);
    assert!(hay(&ms, 0, 2), "la vieja 1 menciona la nota nueva: {ms:?}");
    assert!(hay(&ms, 1, 2), "la vieja 2 menciona la nota nueva: {ms:?}");
    assert!(huellas.iter().all(|&h| h > 0), "las huellas se calcularon antes: {huellas:?}");
}

// -------------------- 9) tope por nota --------------------

#[test]
fn tope_de_doce_menciones_por_nota() {
    const NOMBRES: [&str; 15] = [
        "Alfa", "Bravo", "Charlie", "Delta", "Eco", "Foxtrot", "Golf", "Hotel", "India", "Julieta", "Kilo", "Lima", "Mike",
        "Noviembre", "Oscar",
    ];
    let mut notas: Vec<Archivo> = NOMBRES
        .iter()
        .enumerate()
        .map(|(i, n)| nota("alfa", &format!("destino{i:02}.md"), &format!("---\ntitle: Nebulosa {n}\n---\n\nCuerpo propio.\n")))
        .collect();
    let lista: Vec<String> = NOMBRES.iter().map(|n| format!("nebulosa {}", n.to_lowercase())).collect();
    let donante = notas.len();
    notas.push(nota("alfa", "donante.md", &format!("Hoy: {}.\n", lista.join(", "))));
    let ms = detectar(&notas);
    let suyas = ms.iter().filter(|&&(quien, _)| quien == donante as u32).count();
    assert_eq!(suyas, 12, "una nota menciona como mucho 12: {ms:?}");
    assert_eq!(ms.len(), 12, "no hay otras menciones: {ms:?}");
}
