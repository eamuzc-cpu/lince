use super::*;
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(nombre: &str) -> std::path::PathBuf {
    let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("lince_prefs_{nombre}_{n}"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn defaults_validos_y_valores() {
    assert!(Prefs::default().validar().is_ok());
    let r = Rsvp::default();
    assert_eq!(r.wpm, 350);
    assert_eq!(r.chunk, 1);
    assert_eq!(r.ancho, 800);
    assert_eq!(r.alto, 240);
    assert_eq!(r.tam_fuente, 56);
    assert_eq!(r.color_fuente, "#EAE6DF");
    assert_eq!(r.color_fondo, "#0B0D0E");
    assert_eq!(r.alineacion, "center");
    assert_eq!(r.atajo, "Ctrl+Alt+R");
    assert_eq!(r.color_orp, "#E59A38");
}

#[test]
fn rsvp_validar_rangos() {
    let con = |f: Flujo| {
        let mut r = Rsvp::default();
        f(&mut r);
        r.validar().is_ok()
    };
    // wpm
    assert!(!con(|r| r.wpm = 99));
    assert!(con(|r| r.wpm = 100));
    assert!(con(|r| r.wpm = 1500));
    assert!(!con(|r| r.wpm = 1501));
    // chunk
    assert!(!con(|r| r.chunk = 0));
    assert!(con(|r| r.chunk = 1));
    assert!(con(|r| r.chunk = 5));
    assert!(!con(|r| r.chunk = 6));
    // ancho
    assert!(!con(|r| r.ancho = 299));
    assert!(con(|r| r.ancho = 300));
    assert!(con(|r| r.ancho = 1920));
    assert!(!con(|r| r.ancho = 1921));
    // alto
    assert!(!con(|r| r.alto = 119));
    assert!(con(|r| r.alto = 120));
    assert!(con(|r| r.alto = 1080));
    assert!(!con(|r| r.alto = 1081));
    // tam_fuente
    assert!(!con(|r| r.tam_fuente = 15));
    assert!(con(|r| r.tam_fuente = 16));
    assert!(con(|r| r.tam_fuente = 160));
    assert!(!con(|r| r.tam_fuente = 161));
    // colores
    assert!(!con(|r| r.color_fuente = "rojo".into()));
    assert!(!con(|r| r.color_fuente = "#12345".into()));
    assert!(!con(|r| r.color_fuente = "#GGGGGG".into()));
    assert!(con(|r| r.color_fuente = "#aabbcc".into()));
    assert!(!con(|r| r.color_fondo = "rojo".into()));
    assert!(!con(|r| r.color_fondo = "#12345".into()));
    assert!(!con(|r| r.color_fondo = "#GGGGGG".into()));
    assert!(con(|r| r.color_fondo = "#aabbcc".into()));
    assert!(!con(|r| r.color_orp = "rojo".into()));
    assert!(!con(|r| r.color_orp = "#12345".into()));
    assert!(!con(|r| r.color_orp = "#GGGGGG".into()));
    assert!(con(|r| r.color_orp = "#aabbcc".into()));
    // alineación
    assert!(!con(|r| r.alineacion = "justify".into()));
    assert!(con(|r| r.alineacion = "left".into()));
    assert!(con(|r| r.alineacion = "right".into()));
    assert!(con(|r| r.alineacion = "center".into()));
    // atajo
    assert!(!con(|r| r.atajo = "R".into()));
    assert!(!con(|r| r.atajo = "".into()));
    assert!(con(|r| r.atajo = "Ctrl+Shift+X".into()));

    // El mensaje de error nombra el campo.
    let r = Rsvp { wpm: 99, ..Rsvp::default() };
    let e = r.validar().unwrap_err();
    assert!(e.contains("wpm"), "mensaje: {e}");
}

/// Pequeño alias para claridad en `rsvp_validar_rangos`.
type Flujo = fn(&mut Rsvp);

#[test]
fn prefs_validar_campos() {
    let ok = |f: fn(&mut Prefs)| {
        let mut p = Prefs::default();
        f(&mut p);
        p.validar().is_ok()
    };

    assert!(!ok(|p| p.general.abrir_al_iniciar = "otra".into()));
    assert!(!ok(|p| p.general.idioma = "en".into()));

    assert!(!ok(|p| p.memoria.limite_proyecto = 999));
    assert!(ok(|p| p.memoria.limite_proyecto = 1000));
    assert!(ok(|p| p.memoria.limite_proyecto = 50_000));
    assert!(!ok(|p| p.memoria.limite_proyecto = 50_001));

    assert!(!ok(|p| p.vista_previa.dispositivo = "nokia".into()));
    assert!(ok(|p| p.vista_previa.dispositivo = "iphone15".into()));

    assert!(!ok(|p| p.apariencia.velocidad_orbitas = -0.1));
    assert!(ok(|p| p.apariencia.velocidad_orbitas = 0.0));
    assert!(ok(|p| p.apariencia.velocidad_orbitas = 3.0));
    assert!(!ok(|p| p.apariencia.velocidad_orbitas = 3.1));
    assert!(!ok(|p| p.apariencia.velocidad_orbitas = f32::NAN));

    assert!(!ok(|p| p.apariencia.densidad_estrellas = -0.1));
    assert!(ok(|p| p.apariencia.densidad_estrellas = 0.0));
    assert!(ok(|p| p.apariencia.densidad_estrellas = 3.0));
    assert!(!ok(|p| p.apariencia.densidad_estrellas = 3.1));
    assert!(!ok(|p| p.apariencia.densidad_estrellas = f32::NAN));

    assert!(!ok(|p| p.apariencia.tamano_fuente = 89));
    assert!(ok(|p| p.apariencia.tamano_fuente = 90));
    assert!(ok(|p| p.apariencia.tamano_fuente = 130));
    assert!(!ok(|p| p.apariencia.tamano_fuente = 131));

    assert!(!ok(|p| p.sistema.intervalo_s = 0));
    assert!(ok(|p| p.sistema.intervalo_s = 1));
    assert!(ok(|p| p.sistema.intervalo_s = 10));
    assert!(!ok(|p| p.sistema.intervalo_s = 11));

    assert!(!ok(|p| p.sistema.umbral_cpu = 9));
    assert!(ok(|p| p.sistema.umbral_cpu = 10));
    assert!(ok(|p| p.sistema.umbral_cpu = 100));
    assert!(!ok(|p| p.sistema.umbral_cpu = 101));
    assert!(!ok(|p| p.sistema.umbral_ram = 9));
    assert!(ok(|p| p.sistema.umbral_ram = 10));
    assert!(ok(|p| p.sistema.umbral_ram = 100));
    assert!(!ok(|p| p.sistema.umbral_ram = 101));
    assert!(!ok(|p| p.sistema.umbral_disco = 9));
    assert!(ok(|p| p.sistema.umbral_disco = 10));
    assert!(ok(|p| p.sistema.umbral_disco = 100));
    assert!(!ok(|p| p.sistema.umbral_disco = 101));
}

#[test]
fn prefs_validar_atajos() {
    // id desconocido
    let mut p = Prefs::default();
    p.atajos.insert("inventado".into(), "Ctrl+Shift+K".into());
    assert!(p.validar().is_err());

    // atajo inválido
    let mut p = Prefs::default();
    p.atajos.insert("izq".into(), "B".into());
    assert!(p.validar().is_err());

    // dos ids con la misma combinación
    let mut p = Prefs::default();
    p.atajos.insert("izq".into(), "Ctrl+B".into());
    p.atajos.insert("abajo".into(), "Ctrl+B".into());
    assert!(p.validar().is_err());

    // mayúsculas/espacios equivalentes cuentan como duplicado
    let mut p = Prefs::default();
    p.atajos.insert("izq".into(), "ctrl+b".into());
    p.atajos.insert("abajo".into(), "Ctrl+B".into());
    assert!(p.validar().is_err());
}

#[test]
fn atajos_por_defecto_y_efectivos() {
    let d = atajos_por_defecto();
    let claves: Vec<&str> = d.keys().map(|s| s.as_str()).collect();
    assert_eq!(claves, vec!["abajo", "buscar", "cerrar", "cine", "der", "enviar", "ia", "izq", "nueva", "ordenar", "rapido", "solo3d", "terminal"]);
    for (k, v) in &d {
        assert!(crate::rsvp::parse_atajo(v).is_ok(), "atajo por defecto {k}={v}");
    }

    let mut p = Prefs::default();
    p.atajos.insert("izq".into(), "Ctrl+Shift+I".into());
    p.atajos.insert("extra".into(), "Ctrl+Shift+E".into());
    let e = p.atajos_efectivos();
    assert_eq!(e.get("izq").map(String::as_str), Some("Ctrl+Shift+I"));
    assert_eq!(e.get("abajo").map(String::as_str), Some("Ctrl+J"));
    assert_eq!(e.get("extra").map(String::as_str), Some("Ctrl+Shift+E"));

    // Ya usabas la combinación de un atajo que llegó después: gana el tuyo y las preferencias siguen valiendo.
    let mut p = Prefs::default();
    p.atajos.insert("izq".into(), "ctrl+p".into());
    p.rsvp.atajo = "Ctrl+Shift+F".into();
    assert!(p.validar().is_ok());
    let e = p.atajos_efectivos();
    assert!(!e.contains_key("rapido") && !e.contains_key("buscar") && e.contains_key("terminal"));
}

#[test]
fn serde_defaults_y_parcial() {
    let p: Prefs = serde_json::from_str("{}").unwrap();
    assert_eq!(p, Prefs::default());

    let p: Prefs = serde_json::from_str(r#"{"rsvp":{"wpm":500}}"#).unwrap();
    assert_eq!(p.rsvp.wpm, 500);
    assert_eq!(p.rsvp.chunk, 1);

    let orig = Prefs::default();
    let json = serde_json::to_string(&orig).unwrap();
    let vuelta: Prefs = serde_json::from_str(&json).unwrap();
    assert_eq!(orig, vuelta);
}

#[test]
fn cargar_comportamiento() {
    let d = temp_dir("cargar");
    let ruta = d.join("config.json");

    // Ruta inexistente -> default.
    assert_eq!(Prefs::cargar(&ruta), Prefs::default());

    // JSON roto -> default.
    std::fs::write(&ruta, "{ esto no es json").unwrap();
    assert_eq!(Prefs::cargar(&ruta), Prefs::default());

    // Valores fuera de rango -> default.
    let mut p = Prefs::default();
    p.rsvp.wpm = 5;
    std::fs::write(&ruta, serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(Prefs::cargar(&ruta), Prefs::default());

    // Válido -> se conserva.
    p.rsvp.wpm = 500;
    std::fs::write(&ruta, serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(Prefs::cargar(&ruta).rsvp.wpm, 500);

    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn movimiento_animado_por_defecto_valida_y_migra() {
    assert_eq!(Prefs::default().apariencia.movimiento, "animado");
    for m in ["sistema", "animado", "reducido"] {
        let mut p = Prefs::default();
        p.apariencia.movimiento = m.into();
        assert!(p.validar().is_ok(), "{m}");
    }
    let mut malo = Prefs::default();
    malo.apariencia.movimiento = "otro".into();
    assert!(malo.validar().is_err());

    let d = temp_dir("movimiento");
    let ruta = d.join("config.json");
    // Archivo viejo: solo el checkbox. true -> «reducido»; false o ausente -> «animado».
    std::fs::write(&ruta, r#"{"apariencia":{"reducir_movimiento":true}}"#).unwrap();
    assert_eq!(Prefs::cargar(&ruta).apariencia.movimiento, "reducido");
    std::fs::write(&ruta, r#"{"apariencia":{"reducir_movimiento":false}}"#).unwrap();
    assert_eq!(Prefs::cargar(&ruta).apariencia.movimiento, "animado");
    // Si ya hay `movimiento`, manda ese.
    std::fs::write(&ruta, r#"{"apariencia":{"reducir_movimiento":true,"movimiento":"sistema"}}"#).unwrap();
    assert_eq!(Prefs::cargar(&ruta).apariencia.movimiento, "sistema");
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn constelacion_defaults_validos_y_rangos() {
    let a = Apariencia::default();
    assert_eq!(a.constelacion_calidad, 3);
    assert_eq!(a.constelacion_max_nodos, 0);
    assert!(!a.constelacion_auto);
    // Los defaults tienen que validar: un fallo aquí perdería TODAS las preferencias.
    assert!(Prefs::default().validar().is_ok());

    let con = |f: fn(&mut Prefs)| {
        let mut p = Prefs::default();
        f(&mut p);
        p.validar().is_ok()
    };
    // calidad 1..=5
    assert!(!con(|p| p.apariencia.constelacion_calidad = 0));
    assert!(con(|p| p.apariencia.constelacion_calidad = 1));
    assert!(con(|p| p.apariencia.constelacion_calidad = 5));
    assert!(!con(|p| p.apariencia.constelacion_calidad = 6));
    // max_nodos: 0 = todos, o 100..=20000
    assert!(con(|p| p.apariencia.constelacion_max_nodos = 0));
    assert!(!con(|p| p.apariencia.constelacion_max_nodos = 1));
    assert!(!con(|p| p.apariencia.constelacion_max_nodos = 99));
    assert!(con(|p| p.apariencia.constelacion_max_nodos = 100));
    assert!(con(|p| p.apariencia.constelacion_max_nodos = 5000));
    assert!(con(|p| p.apariencia.constelacion_max_nodos = 20_000));
    assert!(!con(|p| p.apariencia.constelacion_max_nodos = 20_001));

    // El mensaje de error nombra el campo.
    let mut p = Prefs::default();
    p.apariencia.constelacion_calidad = 9;
    let e = p.validar().unwrap_err();
    assert!(e.contains("constelacion_calidad"), "mensaje: {e}");
    p.apariencia.constelacion_calidad = 3;
    p.apariencia.constelacion_max_nodos = 50;
    let e = p.validar().unwrap_err();
    assert!(e.contains("constelacion_max_nodos"), "mensaje: {e}");
}

#[test]
fn constelacion_archivo_viejo_carga_con_defaults() {
    // Las preferencias viven en `memoria/config.json` (lince.toml no lleva `apariencia`):
    // un archivo anterior a estos campos debe cargar con los valores por defecto.
    let d = temp_dir("constelacion");
    let ruta = d.join("config.json");
    std::fs::write(
        &ruta,
        r#"{"apariencia":{"velocidad_orbitas":1.5,"auto_rotacion":false,"densidad_estrellas":1.0,"mostrar_etiquetas":true,"tamano_fuente":100,"movimiento":"animado"}}"#,
    )
    .unwrap();
    let p = Prefs::cargar(&ruta);
    assert_eq!(p.apariencia.velocidad_orbitas, 1.5);
    assert_eq!(p.apariencia.constelacion_calidad, 3);
    assert_eq!(p.apariencia.constelacion_max_nodos, 0);
    assert!(!p.apariencia.constelacion_auto);
    // Y se conserva tal cual tras guardar y volver a leer.
    let json = serde_json::to_string(&p).unwrap();
    let vuelta: Prefs = serde_json::from_str(&json).unwrap();
    assert_eq!(p, vuelta);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn constelacion_notas_defaults_y_validez() {
    let a = Apariencia::default();
    assert!(!a.constelacion_guardar_notas);
    assert_eq!(a.constelacion_carpeta_notas, "_lince");
    // El default tiene que validar: un fallo aquí perdería TODAS las preferencias.
    assert!(Prefs::default().validar().is_ok());
    assert!(carpeta_notas_valida("_lince").is_ok());

    // Un archivo viejo (sin estos campos) carga con los valores por defecto.
    let d = temp_dir("constelacion_notas");
    let ruta = d.join("config.json");
    std::fs::write(&ruta, r#"{"apariencia":{"movimiento":"animado"}}"#).unwrap();
    let p = Prefs::cargar(&ruta);
    assert!(!p.apariencia.constelacion_guardar_notas);
    assert_eq!(p.apariencia.constelacion_carpeta_notas, "_lince");
    // Y se conservan tal cual tras guardar y volver a leer.
    let mut p = p;
    p.apariencia.constelacion_guardar_notas = true;
    p.apariencia.constelacion_carpeta_notas = "Notas/Lince".into();
    assert!(p.validar().is_ok());
    let json = serde_json::to_string(&p).unwrap();
    let vuelta: Prefs = serde_json::from_str(&json).unwrap();
    assert_eq!(p, vuelta);
    std::fs::remove_dir_all(&d).unwrap();
}

#[test]
fn constelacion_carpeta_notas_validas() {
    for c in ["_lince", "notas", "Notas/Lince", "a\\b", "_lince/2026-12-07", "carpeta con espacios", "ñandú/á", "a/b/c", "memorias", "orquestador2", ".lince", "git"] {
        assert!(carpeta_notas_valida(c).is_ok(), "«{c}» debería valer");
    }
    // 120 caracteres sí, 121 no.
    assert!(carpeta_notas_valida(&"a".repeat(120)).is_ok());
    assert!(carpeta_notas_valida(&"a".repeat(121)).is_err());
}

#[test]
fn constelacion_carpeta_notas_rechaza_vacia_y_larga() {
    for c in ["", "   ", "\t", "\n"] {
        assert!(carpeta_notas_valida(c).is_err(), "«{c:?}» debería fallar");
    }
    assert!(carpeta_notas_valida(&format!("{}/x", "a".repeat(120))).is_err());
}

#[test]
fn constelacion_carpeta_notas_rechaza_puntos_suspensivos() {
    for c in ["..", "../x", "a/../b", "a..b", "_lince/..", "..\\x"] {
        assert!(carpeta_notas_valida(c).is_err(), "«{c}» debería fallar");
    }
}

#[test]
fn constelacion_carpeta_notas_rechaza_absolutas() {
    for c in ["/notas", "\\notas", "C:\\notas", "c:/notas", "C:", "Z:_lince", "//servidor/notas"] {
        assert!(carpeta_notas_valida(c).is_err(), "«{c}» debería fallar");
    }
}

#[test]
fn constelacion_carpeta_notas_rechaza_caracteres_prohibidos() {
    for ch in ['<', '>', ':', '|', '?', '*'] {
        let c = format!("notas{ch}raras");
        assert!(carpeta_notas_valida(&c).is_err(), "«{c}» debería fallar");
    }
    for ch in ['\u{0}', '\u{1}', '\u{7}', '\t', '\n', '\u{7f}'] {
        let c = format!("notas{ch}raras");
        assert!(carpeta_notas_valida(&c).is_err(), "{c:?} debería fallar");
    }
}

#[test]
fn constelacion_carpeta_notas_rechaza_componentes_reservados() {
    for c in [".", "./x", "x/.", "memoria", "Memoria", "MEMORIA", "a/memoria/b", "orquestador", "Orquestador", ".git", ".GIT", "x/.git", "x\\Memoria"] {
        assert!(carpeta_notas_valida(c).is_err(), "«{c}» debería fallar");
    }
}

#[test]
fn constelacion_carpeta_notas_rechaza_punto_o_espacio_final() {
    for c in ["carpeta.", "carpeta ", "a/b.", "a/b ", "a./b", "a /b", "_lince./x"] {
        assert!(carpeta_notas_valida(c).is_err(), "«{c}» debería fallar");
    }
    // Un punto o espacio en medio sí vale.
    for c in ["a.b", "a b", "_lince/hoja 1"] {
        assert!(carpeta_notas_valida(c).is_ok(), "«{c}» debería valer");
    }
}

#[test]
fn constelacion_carpeta_notas_error_de_prefs_nombra_el_campo() {
    for c in ["", "..", "/abs", "memoria", "C:\\x", "carpeta.", "a|b"] {
        let mut p = Prefs::default();
        p.apariencia.constelacion_carpeta_notas = c.into();
        let e = p.validar().unwrap_err();
        assert!(e.contains("constelacion_carpeta_notas"), "«{c}»: mensaje: {e}");
        // Y el flag es solo un booleano: no rompe la validación.
        p.apariencia.constelacion_guardar_notas = true;
        assert!(p.validar().is_err());
    }
}

#[test]
fn conflictos_casos() {
    // Sin duplicados con los defaults.
    let cs = conflictos(&atajos_por_defecto(), "Ctrl+Alt+R");
    assert!(!cs.iter().any(|c| c.tipo == "duplicado"));
    // Con la ventana propia ningún atajo por defecto lo reserva ya el navegador.
    assert!(!cs.iter().any(|c| c.tipo == "reservado"), "reservados inesperados: {cs:?}");

    // Pero los que Chromium no deja interceptar siguen avisando.
    let mut ui = BTreeMap::new();
    ui.insert("cerrar".to_string(), "Alt+F4".to_string());
    assert!(conflictos(&ui, "Ctrl+Alt+R").iter().any(|c| c.tipo == "reservado" && c.mensaje.contains("cerrar")));

    let mut ui = BTreeMap::new();
    ui.insert("nueva".to_string(), "Ctrl+Tab".to_string());
    assert!(conflictos(&ui, "Ctrl+Alt+R").iter().any(|c| c.tipo == "reservado" && c.mensaje.contains("nueva")));

    // Duplicado entre UI y RSVP.
    let mut ui = BTreeMap::new();
    ui.insert("izq".to_string(), "Ctrl+B".to_string());
    assert!(conflictos(&ui, "Ctrl+B").iter().any(|c| c.tipo == "duplicado"));

    // AltGr.
    assert!(conflictos(&BTreeMap::new(), "Ctrl+Alt+Q").iter().any(|c| c.tipo == "altgr"));
    assert!(conflictos(&BTreeMap::new(), "Ctrl+Alt+R").iter().any(|c| c.tipo == "altgr"));
    assert!(!conflictos(&BTreeMap::new(), "Ctrl+Alt+Shift+Q").iter().any(|c| c.tipo == "altgr"));

    // Atajo inválido ignorado sin pánico.
    let mut ui = BTreeMap::new();
    ui.insert("izq".to_string(), "B".to_string());
    let _ = conflictos(&ui, "no-es-atajo");
}

#[test]
fn aspecto_orbes_por_defecto_orbes_y_solo_valores_conocidos() {
    // Por defecto se ven los orbes de siempre; «planetas» es opcional.
    assert_eq!(Apariencia::default().aspecto_orbes, "orbes");
    let con = |v: &str| {
        let mut p = Prefs::default();
        p.apariencia.aspecto_orbes = v.into();
        p.validar()
    };
    assert!(con("orbes").is_ok());
    assert!(con("planetas").is_ok());
    let e = con("pieles").unwrap_err();
    assert!(e.contains("aspecto_orbes"), "mensaje: {e}");
    // Un prefs.json viejo, sin el campo, toma el valor por defecto.
    let a: Apariencia = serde_json::from_str(r#"{"velocidad_orbitas": 1.0}"#).unwrap();
    assert_eq!(a.aspecto_orbes, "orbes");
}
