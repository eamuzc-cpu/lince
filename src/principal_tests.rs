use super::*;
use crate::prefs::{Geometria, Prefs};

// ---------- IPC ----------

#[test]
fn orden_ipc_reconoce_solo_los_mensajes_validos() {
    let validos = [
        ("minimizar", Orden::Minimizar),
        ("maximizar", Orden::Maximizar),
        ("cerrar", Orden::Cerrar),
        ("arrastrar", Orden::Arrastrar),
        ("estado", Orden::Estado),
        ("borde:n", Orden::Redimensionar(ResizeDirection::North)),
        ("borde:ne", Orden::Redimensionar(ResizeDirection::NorthEast)),
        ("borde:no", Orden::Redimensionar(ResizeDirection::NorthWest)),
    ];
    for (msg, esperado) in validos {
        assert_eq!(orden_ipc(msg), Some(esperado), "mensaje «{msg}»");
    }

    // Cualquier otra cosa se ignora: mayúsculas, espacios, órdenes de otra versión, JSON…
    for msg in ["", "Cerrar", "cerrar ", "enfocar", "salir", "borde:s", "borde:", "{\"o\":\"cerrar\"}"] {
        assert_eq!(orden_ipc(msg), None, "mensaje «{msg}»");
    }
}

// ---------- origen de la UI ----------

#[test]
fn origen_lince_acepta_solo_la_ui_propia() {
    for uri in ["http://127.0.0.1:7878", "http://127.0.0.1:7878/", "http://localhost:7878/rsvp?x=1"] {
        assert!(origen_lince(uri, 7878), "debería aceptar «{uri}»");
    }

    for uri in [
        "http://127.0.0.1:78780/",
        "http://127.0.0.1:7879/",
        "https://127.0.0.1:7878/",
        "http://127.0.0.1.evil.com:7878/",
        "http://evil.com/#http://127.0.0.1:7878",
        "http://127.0.0.1:7878@evil.com/",
        "http://user:pw@127.0.0.1:7878/",
        "about:blank",
        "file:///c:/x",
        "data:text/html,hola",
        "no es url",
        "",
    ] {
        assert!(!origen_lince(uri, 7878), "no debería aceptar «{uri}»");
    }
}

// ---------- navegador externo ----------

#[test]
fn url_externa_solo_http_y_https() {
    let con_query = url_externa("https://example.com/a?b=1&c=2").expect("https debería abrirse");
    assert!(con_query.contains("b=1&c=2"), "se perdió el query: {con_query}");
    assert!(url_externa("http://localhost:5173").is_some());

    for uri in ["file:///C:/Windows/System32/calc.exe", "javascript:alert(1)", "ms-settings:privacy", "calc.exe", ""] {
        assert_eq!(url_externa(uri), None, "«{uri}» no debería abrirse");
    }

    // La URL que se manda al navegador va normalizada: sin espacios.
    let con_espacio = url_externa("https://example.com/a b").expect("debería abrirse");
    assert!(!con_espacio.contains(' '), "quedaron espacios: {con_espacio}");
}

// ---------- dónde abrir la ventana ----------

/// Primario a la izquierda del todo: (0,0,1920,1080) y un segundo monitor a su izquierda.
const MONITORES: &[Area] = &[(0, 0, 1920, 1080), (-1920, 0, 1920, 1080)];

fn geo(x: i32, y: i32, ancho: u32, alto: u32, maximizada: bool) -> Geometria {
    Geometria { x, y, ancho, alto, maximizada }
}

/// Lo que sale cuando no hay nada guardado usable: 1360x860 centrada en el primario.
fn centrada(maximizada: bool) -> Geometria {
    geo(280, 110, 1360, 860, maximizada)
}

#[test]
fn colocar_ventana_sin_guardada_centra_en_el_primario() {
    assert_eq!(colocar_ventana(None, MONITORES), centrada(false));
}

#[test]
fn colocar_ventana_respeta_lo_guardado_visible() {
    let g = geo(100, 50, 1200, 700, false);
    assert_eq!(colocar_ventana(Some(g), MONITORES), g, "posición visible");

    // Un monitor a la izquierda tiene coordenadas negativas y también cuenta.
    let izquierdo = geo(-1800, 50, 1200, 700, false);
    assert_eq!(colocar_ventana(Some(izquierdo), MONITORES), izquierdo, "monitor izquierdo");
}

#[test]
fn colocar_ventana_recentra_lo_que_queda_fuera() {
    // Muy lejos: no se ve nada, pero la maximización se recuerda.
    assert_eq!(colocar_ventana(Some(geo(5000, 5000, 1200, 700, true)), MONITORES), centrada(true));

    // Solo 50 px de ancho visibles no alcanzan para agarrarla; 100 px sí.
    assert_eq!(colocar_ventana(Some(geo(1870, 50, 1200, 700, false)), MONITORES), centrada(false));
    let justa = geo(1820, 50, 1200, 700, false);
    assert_eq!(colocar_ventana(Some(justa), MONITORES), justa);

    // La barra de título por encima de la pantalla: con -500 no se llega, con -20 se ve.
    assert_eq!(colocar_ventana(Some(geo(100, -500, 1200, 700, false)), MONITORES), centrada(false));
    let alta = geo(100, -20, 1200, 700, false);
    assert_eq!(colocar_ventana(Some(alta), MONITORES), alta);
}

#[test]
fn colocar_ventana_corrige_tamanos_y_extremos() {
    // Tamaño enano en posición visible: se sube al mínimo (900x600).
    assert_eq!(colocar_ventana(Some(geo(100, 100, 10, 10, false)), MONITORES), geo(100, 100, 900, 600, false));

    // Valores extremos no hacen pánico: quedan fuera y se recentra.
    let extremo = geo(i32::MAX, i32::MIN, u32::MAX, 700, false);
    assert_eq!(colocar_ventana(Some(extremo), MONITORES), centrada(false));
}

#[test]
fn colocar_ventana_se_adapta_al_monitor() {
    // Monitor chico: no pide más de lo que hay, y deja 48 px para la barra de tareas.
    assert_eq!(colocar_ventana(None, &[(0, 0, 1024, 700)]), geo(0, 24, 1024, 652, false));

    // Sin monitores conocidos se asume 1920x1080.
    assert_eq!(colocar_ventana(None, &[]), centrada(false));
}

// ---------- enviar ----------

#[test]
fn enviar_sin_ventana_devuelve_false() {
    // En las pruebas nunca se creó una ventana: no hay proxy al que mandar la orden.
    assert!(!enviar(Orden::Enfocar));
}

// ---------- preferencias: ventana guardada ----------

fn temp_config(nombre: &str, contenido: &str) -> std::path::PathBuf {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("lince_principal_{nombre}_{n}"));
    std::fs::create_dir_all(&d).unwrap();
    let ruta = d.join("config.json");
    std::fs::write(&ruta, contenido).unwrap();
    ruta
}

#[test]
fn config_sin_ventana_carga_con_none() {
    let ruta = temp_config("sin_ventana", r#"{"rsvp":{"wpm":500}}"#);
    let p = Prefs::cargar(&ruta);
    assert_eq!(p.rsvp.wpm, 500);
    assert!(p.ventana.is_none(), "sin clave «ventana» no se inventa una geometría");
    std::fs::remove_dir_all(ruta.parent().unwrap()).unwrap();
}

#[test]
fn geometria_sobrevive_serde_dentro_de_prefs() {
    let p = Prefs { ventana: Some(geo(-1800, 42, 1200, 700, true)), ..Prefs::default() };

    let json = serde_json::to_string(&p).unwrap();
    let vuelta: Prefs = serde_json::from_str(&json).unwrap();
    assert_eq!(vuelta.ventana, p.ventana);
    assert_eq!(vuelta, p);
}

#[test]
fn ventana_rara_no_invalida_las_prefs() {
    let p = Prefs { ventana: Some(geo(-99999, 0, 0, 0, false)), ..Prefs::default() };
    assert!(p.validar().is_ok(), "la geometría se corrige al abrir, no invalida el resto: {:?}", p.validar());
}
