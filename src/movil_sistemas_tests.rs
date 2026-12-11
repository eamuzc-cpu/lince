//! Pruebas de las rutas de sistemas del teléfono (`movil_sistemas`).
use super::*;
use crate::sistemas::Contrato;
use serde_json::json;
use std::path::PathBuf;

#[test]
fn el_estado_corto_de_cada_fase() {
    let casos = [
        (Fase::Corriendo, "trabajando"),
        (Fase::Espera, "aprobacion"),
        (Fase::Pausado, "pausado"),
        (Fase::Interrumpido, "pausado"),
        (Fase::Error, "error"),
        (Fase::Listo, "listo"),
        (Fase::Propuesto, "listo"),
        (Fase::Cumplido, "inactivo"),
        (Fase::Rechazado, "inactivo"),
        (Fase::Apagado, "inactivo"),
        (Fase::Archivado, "inactivo"),
    ];
    for (fase, esperado) in casos {
        let s = Sistema { fase, ..Default::default() };
        assert_eq!(estado(&s), esperado, "fase {fase:?}");
    }
}

#[test]
fn el_resumen_no_ensena_el_disco_y_recorta_lo_largo() {
    let s = Sistema {
        contrato: Contrato { carpeta: PathBuf::from(r"C:\secreto\carpeta"), ..Default::default() },
        bitacora: vec!["arrancó".into(), "entregó".into()],
        motivo: "m".repeat(250),
        ..Default::default()
    };
    let j = resumen(&s, true, false);
    let texto = j.to_string();
    assert!(!texto.contains("secreto"), "la carpeta absoluta no viaja al teléfono: {texto}");
    assert_eq!(j["ultimo"], json!("entregó"), "ultimo es la última entrada de la bitácora");
    assert_eq!(j["escribe_ahora"], json!(true));
    assert_eq!(j["en_cola"], json!(false));
    assert_eq!(j["motivo"].as_str().unwrap().chars().count(), 200, "el motivo se corta a 200 caracteres");
}

#[test]
fn sin_bitacora_el_ultimo_va_nulo() {
    let j = resumen(&Sistema::default(), false, true);
    assert_eq!(j["ultimo"], serde_json::Value::Null, "sin bitácora, ultimo es null");
}
