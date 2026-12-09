use super::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

/// Carpeta temporal única por test, bajo `std::env::temp_dir()`.
fn temp_dir(test: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-cfgviva-{test}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// Un `lince.toml` mínimo válido, con el nombre del director y el id del agente que se pidan.
fn lince(nombre_director: &str, id_agente: &str) -> String {
    format!(
        r#"
[director]
id = "director"
nombre = "{nombre_director}"
comando = ["claude"]

[[agentes]]
id = "{id_agente}"
nombre = "A"
comando = ["x"]
"#
    )
}

/// Escribe `texto` en `<tmp>/lince.toml` y devuelve (carpeta, ruta).
fn preparar(test: &str, texto: &str) -> (PathBuf, PathBuf) {
    let tmp = temp_dir(test);
    let ruta = tmp.join("lince.toml");
    std::fs::write(&ruta, texto).unwrap();
    (tmp, ruta)
}

#[test]
fn cargar_aprueba_y_actual_no_relee_el_disco() {
    let (tmp, ruta) = preparar("no-relee", &lince("D", "a"));
    let cv = ConfigViva::cargar(ruta.clone()).unwrap();

    assert_eq!(cv.actual().director.nombre, "D");
    assert_eq!(cv.actual().agentes[0].id, "a");
    assert_eq!(cv.texto(), lince("D", "a"), "texto() es el texto aprobado");
    assert!(!cv.cambiada_fuera(), "recién cargado, el disco coincide");

    // Editar el archivo por fuera no cambia lo aprobado en memoria.
    std::fs::write(&ruta, lince("Otro", "b")).unwrap();
    let cfg = cv.actual();
    assert_eq!(cfg.director.nombre, "D", "actual() nunca relee el disco");
    assert_eq!(cfg.agentes[0].id, "a");
    assert!(cv.cambiada_fuera(), "el disco difiere del último texto visto");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn aplicar_instala_el_cambio_y_deja_de_avisar() {
    let (tmp, ruta) = preparar("aplicar", &lince("D", "a"));
    let cv = ConfigViva::cargar(ruta.clone()).unwrap();

    let nuevo = lince("Nuevo", "b");
    std::fs::write(&ruta, &nuevo).unwrap();
    assert!(cv.cambiada_fuera());
    assert_eq!(cv.actual().director.nombre, "D");

    cv.aplicar().unwrap();

    assert_eq!(cv.actual().director.nombre, "Nuevo");
    assert_eq!(cv.actual().agentes[0].id, "b");
    assert!(!cv.cambiada_fuera(), "aplicar deja el disco al día");
    assert_eq!(cv.texto(), nuevo);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn ignorar_silencia_sin_aplicar_y_el_siguiente_cambio_avisa() {
    let (tmp, ruta) = preparar("ignorar", &lince("D", "a"));
    let cv = ConfigViva::cargar(ruta.clone()).unwrap();

    std::fs::write(&ruta, lince("Externo1", "b")).unwrap();
    assert!(cv.cambiada_fuera());

    cv.ignorar();

    assert_eq!(cv.actual().director.nombre, "D", "ignorar no aplica el cambio");
    assert_eq!(cv.actual().agentes[0].id, "a");
    assert!(!cv.cambiada_fuera(), "el cambio ignorado deja de avisar");

    // Un segundo cambio externo vuelve a avisar.
    std::fs::write(&ruta, lince("Externo2", "c")).unwrap();
    assert!(cv.cambiada_fuera());
    assert_eq!(cv.actual().director.nombre, "D");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn aplicar_toml_invalido_da_error_y_conserva_la_anterior() {
    let (tmp, ruta) = preparar("aplicar-invalido", &lince("D", "a"));
    let cv = ConfigViva::cargar(ruta.clone()).unwrap();

    std::fs::write(&ruta, "esto no es = [toml").unwrap();
    assert!(cv.aplicar().is_err(), "un TOML inválido no se aplica");
    assert_eq!(cv.actual().director.nombre, "D", "se conserva la config aprobada");
    assert_eq!(cv.actual().agentes[0].id, "a");
    assert_eq!(cv.texto(), lince("D", "a"));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn escribir_invalido_no_toca_el_disco() {
    let (tmp, ruta) = preparar("escribir-invalido", &lince("D", "a"));
    let cv = ConfigViva::cargar(ruta.clone()).unwrap();
    let antes = std::fs::read_to_string(&ruta).unwrap();

    // TOML roto y TOML bien formado pero inválido como config (sin [director]).
    for malo in ["no = [cerrado", "[servidor]\npuerto = 1\n"] {
        assert!(cv.escribir(malo.to_string()).is_err(), "{malo:?} no debe aceptarse");
        assert_eq!(std::fs::read_to_string(&ruta).unwrap(), antes, "el disco no se toca");
        assert_eq!(cv.actual().director.nombre, "D", "la config en memoria no se toca");
    }
    assert!(!cv.cambiada_fuera());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn escribir_valido_actualiza_memoria_y_disco() {
    let (tmp, ruta) = preparar("escribir-valido", &lince("D", "a"));
    let cv = ConfigViva::cargar(ruta.clone()).unwrap();

    let nuevo = lince("Escrito", "z");
    cv.escribir(nuevo.clone()).unwrap();

    assert_eq!(cv.actual().director.nombre, "Escrito");
    assert_eq!(cv.actual().agentes[0].id, "z");
    assert!(!cv.cambiada_fuera(), "lo escrito coincide con el disco");
    assert_eq!(std::fs::read_to_string(&ruta).unwrap(), nuevo, "se escribe el texto validado");
    assert_eq!(cv.texto(), nuevo);

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn borrar_el_archivo_cuenta_como_cambio() {
    let (tmp, ruta) = preparar("borrar", &lince("D", "a"));
    let cv = ConfigViva::cargar(ruta.clone()).unwrap();

    std::fs::remove_file(&ruta).unwrap();

    assert!(cv.cambiada_fuera(), "la ausencia del archivo es un cambio");
    assert_eq!(cv.actual().director.nombre, "D", "actual() sigue con la aprobada");
    assert!(cv.aplicar().is_err(), "no se puede aplicar lo que ya no está");
    assert_eq!(cv.actual().director.nombre, "D");
    assert_eq!(cv.actual().agentes[0].id, "a");

    let _ = std::fs::remove_dir_all(&tmp);
}
