//! Pruebas de `tocados.rs`: qué herramientas marcan, cómo se relativizan las rutas y cómo se anota el estado.
use super::*;
use crate::checkpoint::Archivo;
use crate::sesiones::Sesion;
use serde_json::json;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, atomic::{AtomicU32, Ordering}},
};

/// Carpeta temporal única por test, bajo `std::env::temp_dir()`.
fn temp_dir(test: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-tocados-{test}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// Borra la carpeta temporal al terminar, aunque el test falle.
struct Temporal(PathBuf);
impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn mapa(ses: &Sesion) -> Mapa {
    ses.tocados.lock().unwrap().clone()
}

fn toque(ses: &Sesion, ruta: &str) -> Toque {
    mapa(ses).get(ruta).cloned().unwrap_or_else(|| panic!("falta {ruta} en tocados"))
}

fn archivo(estado: &str, ruta: &str) -> Archivo {
    Archivo { estado: estado.into(), ruta: ruta.into(), mas: 1, menos: 0 }
}

/// Sesión de prueba con `orq` y `proyecto` propios, y la carpeta de la sesión ya creada.
fn sesion(test: &str) -> (Temporal, Arc<Sesion>, PathBuf) {
    let raiz = temp_dir(test);
    let orq = raiz.join("orq");
    let proyecto = raiz.join("proyecto");
    std::fs::create_dir_all(&orq).unwrap();
    std::fs::create_dir_all(&proyecto).unwrap();
    let ses = Sesion::nueva(&orq, "sprueba".into(), "prueba".into(), proyecto.clone(), HashMap::new());
    std::fs::create_dir_all(ses.tocados_json.parent().unwrap()).unwrap();
    (Temporal(raiz), ses, proyecto)
}

// 1. `herramientas`: `(herramienta, ruta)` de las líneas `assistant`.

#[test]
fn herramientas_lee_la_ruta_de_cada_herramienta() {
    let linea = json!({
        "type": "assistant",
        "message": {"content": [
            {"type": "tool_use", "name": "Read", "input": {"file_path": r"C:\proyecto\src\a.rs"}},
            {"type": "tool_use", "name": "Grep", "input": {"pattern": "x", "path": "src"}},
            {"type": "tool_use", "name": "Glob", "input": {"pattern": "**/*.rs"}},
            {"type": "tool_use", "name": "Edit", "input": {"file_path": "src/b.rs"}},
            {"type": "tool_use", "name": "Write", "input": {"file_path": "src/c.rs"}},
            {"type": "tool_use", "name": "NotebookEdit", "input": {"notebook_path": "nb/a.ipynb"}},
            {"type": "tool_use", "name": "Bash", "input": {"command": "ls"}}
        ]}
    })
    .to_string();

    let esperado: Vec<(String, String)> = [
        ("Read", r"C:\proyecto\src\a.rs"),
        ("Grep", "src"),
        ("Edit", "src/b.rs"),
        ("Write", "src/c.rs"),
        ("NotebookEdit", "nb/a.ipynb"),
    ]
    .iter()
    .map(|(h, r)| (h.to_string(), r.to_string()))
    .collect();

    assert_eq!(herramientas(&linea), esperado, "Glob sin path y Bash se omiten");
}

#[test]
fn herramientas_ignora_lo_que_no_es_una_orden_del_asistente() {
    assert!(herramientas("no es json").is_empty(), "una línea rota no aporta nada");
    assert!(herramientas("").is_empty());
    assert!(herramientas(&json!({"type": "user", "message": {"content": []}}).to_string()).is_empty(), "otro type");
    assert!(herramientas(&json!({"type": "result"}).to_string()).is_empty(), "otro type sin message");
    assert!(
        herramientas(&json!({"type": "assistant", "message": {"content": "texto"}}).to_string()).is_empty(),
        "content que no es una lista"
    );
}

// 2. `relativa`: ruta relativa a la carpeta de la sesión, con `/`.

#[test]
fn relativa_admite_absolutas_dentro_de_la_carpeta() {
    let carpeta = Path::new(r"C:\proyecto");
    assert_eq!(relativa(carpeta, r"C:\proyecto\src\a.rs").as_deref(), Some("src/a.rs"));
    assert_eq!(relativa(carpeta, "C:/proyecto/src/a.rs").as_deref(), Some("src/a.rs"));
    // Windows no distingue mayúsculas.
    assert_eq!(relativa(carpeta, r"c:\PROYECTO\src\a.rs").as_deref(), Some("src/a.rs"));
    assert_eq!(relativa(carpeta, "C:/Proyecto/Src/A.Rs").as_deref(), Some("Src/A.Rs"));
    // La propia carpeta no es una ruta relativa válida.
    assert_eq!(relativa(carpeta, r"C:\proyecto").as_deref(), None);
    assert_eq!(relativa(carpeta, r"C:\proyecto\").as_deref(), None);
    assert_eq!(relativa(carpeta, "C:/proyecto/").as_deref(), None);
}

#[test]
fn relativa_rechaza_lo_que_queda_fuera() {
    let carpeta = Path::new(r"C:\proyecto");
    for fuera in [r"D:\otro\a.rs", r"C:\otro\src\a.rs", r"C:\proyecto-otro\x", r"C:\proyectos\a.rs"] {
        assert_eq!(relativa(carpeta, fuera), None, "{fuera} queda fuera de la carpeta");
    }
}

#[test]
fn relativa_limpia_las_relativas_y_rechaza_lo_vedado() {
    let carpeta = Path::new(r"C:\proyecto");
    assert_eq!(relativa(carpeta, "src/a.rs").as_deref(), Some("src/a.rs"));
    assert_eq!(relativa(carpeta, "./src/a.rs").as_deref(), Some("src/a.rs"));
    assert_eq!(relativa(carpeta, r"src\a.rs").as_deref(), Some("src/a.rs"));
    for mala in ["src/../a.rs", "../a.rs", ".git/config", ".lince/estado.json", ""] {
        assert_eq!(relativa(carpeta, mala), None, "{mala:?} no vale");
    }
}

#[test]
fn relativa_no_entra_en_panico_con_acentos_ni_eñes() {
    let carpeta = Path::new(r"C:\proyecto");
    assert_eq!(relativa(carpeta, "src/ñandú/canción.rs").as_deref(), Some("src/ñandú/canción.rs"));
    assert_eq!(relativa(carpeta, r"C:\proyecto\año\canción.rs").as_deref(), Some("año/canción.rs"));
    // Cortar por la longitud de la carpeta cae en medio de un carácter multibyte: no debe entrar en pánico.
    assert_eq!(relativa(carpeta, r"C:\proyeccó\x").as_deref(), None);
    assert_eq!(relativa(carpeta, r"C:\proyección\x").as_deref(), None);
    assert_eq!(relativa(Path::new(r"C:\año"), "c:/AÑO/ñ.rs").as_deref(), Some("ñ.rs"));
}

// 3. `anotar`: precedencia, `veces`, último agente/ts y `ck`.

#[test]
fn anotar_primera_vez_siempre_cuenta_uno() {
    let mut m = Mapa::new();
    let t = anotar(&mut m, "src/a.rs", Tipo::Consultado, "ana", 100, None, false);
    assert_eq!(t.veces, 1, "el primer toque vale 1 aunque no venga con contar");
    assert_eq!(m["src/a.rs"], t, "lo devuelto es lo guardado");
}

#[test]
fn anotar_respeta_la_precedencia_y_no_baja_la_marca() {
    let mut m = Mapa::new();
    let a = anotar(&mut m, "src/a.rs", Tipo::Modificado, "ana", 100, Some(3), true);
    assert_eq!((a.tipo, a.veces, a.ck), (Tipo::Modificado, 1, Some(3)));

    // Leer algo ya modificado no le quita la marca ni suma un toque.
    let b = anotar(&mut m, "src/a.rs", Tipo::Consultado, "beto", 200, None, false);
    assert_eq!(b.tipo, Tipo::Modificado, "consultar no baja la marca");
    assert_eq!(b.veces, 1, "sin contar no suma");
    assert_eq!((b.agente.as_str(), b.ts), ("beto", 200), "agente y ts son los del último");
    assert_eq!(b.ck, Some(3), "ck se conserva si llega None");

    // Creado gana a todo.
    let c = anotar(&mut m, "src/a.rs", Tipo::Creado, "caro", 300, None, false);
    assert_eq!(c.tipo, Tipo::Creado);
    assert_eq!(c.veces, 1);

    // Y ya no se pierde.
    let d = anotar(&mut m, "src/a.rs", Tipo::Consultado, "dani", 400, Some(9), true);
    assert_eq!((d.tipo, d.veces, d.ck), (Tipo::Creado, 2, Some(9)), "contar suma y un ck nuevo reemplaza al viejo");
    assert_eq!((d.agente.as_str(), d.ts), ("dani", 400));
    assert_eq!(m["src/a.rs"], d);
}

#[test]
fn anotar_creado_desde_cero_no_se_baja_a_modificado() {
    let mut m = Mapa::new();
    anotar(&mut m, "src/nuevo.rs", Tipo::Creado, "ana", 10, Some(1), true);
    let t = anotar(&mut m, "src/nuevo.rs", Tipo::Modificado, "ana", 20, Some(2), true);
    assert_eq!(t.tipo, Tipo::Creado, "un cambio posterior no vuelve creado en modificado");
    assert_eq!(t.veces, 2);
    assert_eq!(t.ck, Some(2));
}

// 4. `herramienta` y `del_diff` sobre una sesión real.

#[test]
fn herramienta_marca_segun_el_tipo_y_el_archivo() {
    let (_t, ses, proyecto) = sesion("herramienta");
    std::fs::create_dir_all(proyecto.join("src")).unwrap();
    std::fs::write(proyecto.join("src").join("a.rs"), "fn a() {}\n").unwrap();

    herramienta(&ses, "ana", false, "Read", &proyecto.join("src/a.rs").to_string_lossy());
    let t = toque(&ses, "src/a.rs");
    assert_eq!((t.tipo, t.agente.as_str(), t.veces), (Tipo::Consultado, "ana", 1), "Read de existente");

    // Leer algo que no existe no marca nada.
    herramienta(&ses, "ana", false, "Read", &proyecto.join("src/no.rs").to_string_lossy());
    assert!(!mapa(&ses).contains_key("src/no.rs"), "Read de inexistente no marca");

    // Write de algo que no existe: creado.
    herramienta(&ses, "ana", false, "Write", &proyecto.join("src/nuevo.rs").to_string_lossy());
    let t = toque(&ses, "src/nuevo.rs");
    assert_eq!((t.tipo, t.agente.as_str(), t.veces), (Tipo::Creado, "ana", 1), "Write de inexistente");

    // Edit en solo_lectura no marca ni cuenta.
    herramienta(&ses, "beto", true, "Edit", &proyecto.join("src/a.rs").to_string_lossy());
    let t = toque(&ses, "src/a.rs");
    assert_eq!((t.tipo, t.agente.as_str(), t.veces), (Tipo::Consultado, "ana", 1), "solo_lectura no escribe");

    // Edit normal sobre un archivo existente: modificado y cuenta otro toque.
    herramienta(&ses, "beto", false, "Edit", &proyecto.join("src/a.rs").to_string_lossy());
    let t = toque(&ses, "src/a.rs");
    assert_eq!((t.tipo, t.agente.as_str(), t.veces), (Tipo::Modificado, "beto", 2), "Edit de existente");
}

#[test]
fn el_evento_lleva_la_accion_aunque_el_tipo_acumulado_sea_mayor() {
    let (_t, ses, proyecto) = sesion("accion");
    std::fs::write(proyecto.join("a.rs"), "fn a() {}\n").unwrap();
    let (_foto, mut rx) = ses.bus.suscribir();

    herramienta(&ses, "ana", false, "Edit", &proyecto.join("a.rs").to_string_lossy());
    herramienta(&ses, "ana", false, "Read", &proyecto.join("a.rs").to_string_lossy());
    let (e1, e2) = (rx.try_recv().unwrap(), rx.try_recv().unwrap());
    assert_eq!((e1["accion"].as_str(), e1["toque"]["tipo"].as_str()), (Some("modificado"), Some("modificado")));
    // La interfaz solo hace la onda de «archivo tocado» con ediciones: aquí tipo acumulado = modificado, acción = consultado.
    assert_eq!((e2["accion"].as_str(), e2["toque"]["tipo"].as_str()), (Some("consultado"), Some("modificado")));
}

#[test]
fn herramienta_ignora_lo_que_queda_fuera_de_la_carpeta() {
    let (_t, ses, proyecto) = sesion("herramienta-afuera");
    let fuera = proyecto.parent().unwrap().join("afuera.rs");
    std::fs::write(&fuera, "x").unwrap();

    herramienta(&ses, "ana", false, "Read", &fuera.to_string_lossy());
    assert!(mapa(&ses).is_empty(), "una ruta fuera de la carpeta no se anota");
}

#[test]
fn del_diff_marca_altas_cambios_y_no_repite_lo_ya_contado() {
    let (_t, ses, proyecto) = sesion("del-diff");
    std::fs::create_dir_all(proyecto.join("src")).unwrap();

    // La herramienta del mismo agente ya contó este archivo dentro de la orden.
    herramienta(&ses, "ana", false, "Write", &proyecto.join("src/ya.rs").to_string_lossy());
    let antes = toque(&ses, "src/ya.rs");
    assert_eq!((antes.tipo, antes.veces), (Tipo::Creado, 1));

    del_diff(
        &ses,
        "ana",
        0,
        7,
        &[archivo("A", "src/nuevo.rs"), archivo("M", "src/tocado.rs"), archivo("M", "src/ya.rs"), archivo("D", "src/borrado.rs")],
    );

    let alta = toque(&ses, "src/nuevo.rs");
    assert_eq!((alta.tipo, alta.agente.as_str(), alta.veces, alta.ck), (Tipo::Creado, "ana", 1, Some(7)), "A es creado");

    let cambio = toque(&ses, "src/tocado.rs");
    assert_eq!((cambio.tipo, cambio.veces, cambio.ck), (Tipo::Modificado, 1, Some(7)), "M es modificado");

    let mismo = toque(&ses, "src/ya.rs");
    assert_eq!(mismo.tipo, Tipo::Creado, "creado gana a modificado");
    assert_eq!(mismo.veces, 1, "no se vuelve a contar lo que la herramienta del mismo agente ya contó");
    assert_eq!(mismo.ck, Some(7));

    assert!(!mapa(&ses).contains_key("src/borrado.rs"), "D se ignora: ya no está en el árbol");

    // Un agente distinto sí suma un toque.
    del_diff(&ses, "beto", 0, 8, &[archivo("M", "src/ya.rs")]);
    let beto = toque(&ses, "src/ya.rs");
    assert_eq!((beto.agente.as_str(), beto.veces, beto.ck), ("beto", 2, Some(8)));
}

#[test]
fn tocados_json_se_guarda_y_cargar_lo_lee() {
    let (_t, ses, proyecto) = sesion("persistencia");
    std::fs::create_dir_all(proyecto.join("src")).unwrap();
    std::fs::write(proyecto.join("src").join("a.rs"), "x").unwrap();

    herramienta(&ses, "ana", false, "Read", &proyecto.join("src/a.rs").to_string_lossy());
    herramienta(&ses, "beto", false, "Write", &proyecto.join("src/b.rs").to_string_lossy());
    del_diff(&ses, "ana", 0, 3, &[archivo("M", "src/a.rs")]);

    let guardado = ses.tocados_json.clone();
    assert!(guardado.is_file(), "tocados.json se escribe en la carpeta de la sesión");

    let en_memoria = mapa(&ses);
    assert_eq!(en_memoria.len(), 2);
    assert_eq!(cargar(&guardado), en_memoria, "lo guardado es exactamente lo que hay en memoria");
}

#[test]
fn copiar_antes_guarda_lo_leido_y_no_lo_pisa() {
    let (_t, ses, proyecto) = sesion("antes");
    let (a, nuevo, clave) = (proyecto.join("a.rs"), proyecto.join("nuevo.rs"), proyecto.join(".env"));
    std::fs::write(&a, "uno").unwrap();
    std::fs::write(&clave, "X=1").unwrap();
    let mut leidos = HashMap::new();
    let mut usar = |n, nombre, p: &Path| copiar_antes(&ses, n, &mut leidos, nombre, &p.to_string_lossy());

    usar(1, "Read", &a);
    std::fs::write(&a, "dos").unwrap(); // la edición llegó al disco antes que su aviso
    usar(1, "Edit", &a);
    std::fs::write(&a, "tres").unwrap();
    usar(1, "Edit", &a);
    usar(1, "Write", &nuevo);
    usar(1, "Edit", &clave);
    usar(2, "Edit", &a);

    assert_eq!(antes_de(&ses, 1, "a.rs").as_deref(), Some("uno"));
    assert_eq!(antes_de(&ses, 2, "a.rs").as_deref(), Some("tres"), "cada orden con lo suyo");
    assert_eq!(antes_de(&ses, 1, "nuevo.rs").as_deref(), Some(""), "no existía");
    assert_eq!(antes_de(&ses, 1, ".env"), None, "las claves no se copian");
}