use super::*;
use crate::db::Destino;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

fn temp(nombre: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-hist-{nombre}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn abrir(dir: &Path) -> Arc<Db> {
    Db::abrir(&dir.join("lince.db")).unwrap()
}

fn limpiar(dir: &Path) {
    for _ in 0..40 {
        if std::fs::remove_dir_all(dir).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn destino(conv: &str, carpeta: &str) -> Destino {
    Destino { conversacion: conv.into(), sesion: "ses-1".into(), carpeta: carpeta.into() }
}

fn chat(n: u64, de: &str, texto: &str, ts: i64) -> Value {
    json!({"t": "chat", "de": de, "texto": texto, "n": n, "ts": ts})
}

fn ids(db: &Db, busca: &str, carpeta: &str) -> Vec<String> {
    listar(db, busca, carpeta).unwrap().into_iter().map(|f| f.id).collect()
}

#[test]
fn listar_solo_conversaciones_con_mensajes_y_la_mas_reciente_primero() {
    let dir = temp("listar");
    let db = abrir(&dir);

    let a = destino("conv-a", r"C:\uno");
    let b = destino("conv-b", r"C:\dos");
    db.evento(&a, &chat(1, "usuario", "hola desde a", 1000));
    db.evento(&a, &chat(2, "director", "respuesta en a", 1001));
    db.evento(&b, &chat(1, "usuario", "hola desde b", 2000));
    // Solo una orden: la conversación existe, pero no tiene ningún mensaje que mostrar.
    db.evento(&destino("conv-solo-orden", r"C:\uno"), &json!({"t": "orden", "orden_id": 1, "para": "ana", "texto": "x", "n": 1, "ts": 3000}));

    let filas = listar(&db, "", "").unwrap();
    assert_eq!(filas.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), vec!["conv-b", "conv-a"]);
    assert_eq!(filas[0].titulo, "hola desde b");
    assert_eq!(filas[0].carpeta, r"C:\dos");
    assert_eq!(filas[0].mensajes, 1);
    assert_eq!(filas[0].estado, "ok");
    assert_eq!(filas[0].costo_usd, 0.0);
    assert!(!filas[0].abierta);
    assert_eq!(filas[1].mensajes, 2);
    assert_eq!(filas[1].titulo, "hola desde a");
    assert_eq!(filas[1].actualizada, 1001);

    drop(db);
    limpiar(&dir);
}

#[test]
fn listar_busca_por_titulo_y_por_texto_de_mensaje() {
    let dir = temp("buscar");
    let db = abrir(&dir);

    let a = destino("conv-titulo", r"C:\p");
    db.evento(&a, &chat(1, "usuario", "mensaje inicial anodino", 1000));
    renombrar(&db, "conv-titulo", "Plan de vacaciones");

    let b = destino("conv-texto", r"C:\p");
    db.evento(&b, &chat(1, "usuario", "mensaje inicial", 2000));
    // Los mensajes del director también cuentan para la búsqueda.
    db.evento(&b, &chat(2, "director", "hablamos del presupuesto anual", 2001));

    assert_eq!(ids(&db, "vacaciones", ""), vec!["conv-titulo"]);
    assert_eq!(ids(&db, "presupuesto", ""), vec!["conv-texto"]);
    // También mira el texto de los mensajes del título automático.
    assert_eq!(ids(&db, "anodino", ""), vec!["conv-titulo"]);
    assert!(ids(&db, "nada-de-esto", "").is_empty());
    // Los espacios de alrededor no cuentan.
    assert_eq!(ids(&db, "  vacaciones  ", ""), vec!["conv-titulo"]);

    drop(db);
    limpiar(&dir);
}

#[test]
fn listar_busca_porcentaje_y_guion_bajo_literales() {
    let dir = temp("literal");
    let db = abrir(&dir);

    db.evento(&destino("conv-100", r"C:\p"), &chat(1, "usuario", "avance 100% listo", 1000));
    db.evento(&destino("conv-1000", r"C:\p"), &chat(1, "usuario", "avance 1000 listo", 2000));
    db.evento(&destino("conv-guion", r"C:\p"), &chat(1, "usuario", "variable a_b lista", 3000));
    db.evento(&destino("conv-x", r"C:\p"), &chat(1, "usuario", "variable axb lista", 4000));

    // Sin escapar, «%» sería «cualquier cosa» y «_» un carácter cualquiera.
    assert_eq!(ids(&db, "100%", ""), vec!["conv-100"]);
    assert_eq!(ids(&db, "a_b", ""), vec!["conv-guion"]);

    drop(db);
    limpiar(&dir);
}

#[test]
fn listar_filtra_por_carpeta() {
    let dir = temp("carpeta");
    let db = abrir(&dir);

    db.evento(&destino("conv-uno", r"C:\uno"), &chat(1, "usuario", "hola", 1000));
    db.evento(&destino("conv-dos", r"C:\dos"), &chat(1, "usuario", "hola", 2000));

    assert_eq!(ids(&db, "", r"C:\uno"), vec!["conv-uno"]);
    assert_eq!(ids(&db, "", r"C:\dos"), vec!["conv-dos"]);
    assert!(ids(&db, "", r"C:\tres").is_empty());
    // Sin filtro, todas.
    assert_eq!(ids(&db, "", "").len(), 2);
    assert_eq!(carpetas(&db).unwrap(), vec![r"C:\dos".to_string(), r"C:\uno".to_string()]);

    drop(db);
    limpiar(&dir);
}

#[test]
fn vista_previa_da_titulo_carpeta_y_los_primeros_ocho_mensajes() {
    let dir = temp("vista");
    let db = abrir(&dir);
    let d = destino("conv-vista", r"C:\proy");

    db.evento(&d, &chat(1, "usuario", "primero", 1000));
    // Un chat vacío no se muestra; una orden tampoco es un mensaje.
    db.evento(&d, &chat(2, "director", "", 1001));
    db.evento(&d, &chat(3, "director", "segundo", 1002));
    db.evento(&d, &json!({"t": "orden", "orden_id": 1, "para": "ana", "texto": "no es chat", "n": 4, "ts": 1003}));
    for n in 5..=12u64 {
        db.evento(&d, &chat(n, "usuario", &format!("m{n}"), 1000 + n as i64));
    }

    let v = vista_previa(&db, "conv-vista").unwrap();
    assert_eq!(v["id"], json!("conv-vista"));
    assert_eq!(v["titulo"], json!("primero"));
    assert_eq!(v["carpeta"], json!(r"C:\proy"));
    let ms = v["mensajes"].as_array().unwrap();
    assert_eq!(ms.len(), 8);
    assert_eq!(ms[0], json!({"de": "usuario", "texto": "primero"}));
    assert_eq!(ms[1], json!({"de": "director", "texto": "segundo"}));
    assert_eq!(ms[7], json!({"de": "usuario", "texto": "m10"}));

    // El texto de la vista previa se recorta a 400 caracteres.
    let largo = "x".repeat(500);
    db.evento(&destino("conv-largo", r"C:\proy"), &chat(1, "usuario", &largo, 2000));
    let v = vista_previa(&db, "conv-largo").unwrap();
    let texto = v["mensajes"][0]["texto"].as_str().unwrap();
    assert_eq!(texto.chars().count(), 401);
    assert!(texto.ends_with('…'));

    // Una conversación que no existe no rompe: todo vacío.
    assert_eq!(vista_previa(&db, "no-existe").unwrap(), json!({"id": "no-existe", "titulo": "", "carpeta": "", "mensajes": []}));

    drop(db);
    limpiar(&dir);
}

#[test]
fn renombrar_cambia_el_titulo() {
    let dir = temp("renombrar");
    let db = abrir(&dir);
    db.evento(&destino("conv-r", r"C:\p"), &chat(1, "usuario", "título automático", 1000));

    assert_eq!(vista_previa(&db, "conv-r").unwrap()["titulo"], json!("título automático"));
    renombrar(&db, "conv-r", "Otro nombre");
    assert_eq!(vista_previa(&db, "conv-r").unwrap()["titulo"], json!("Otro nombre"));

    drop(db);
    limpiar(&dir);
}

#[test]
fn borrar_y_recuperar_una_conversacion() {
    let dir = temp("borrar");
    let db = abrir(&dir);
    db.evento(&destino("conv-1", r"C:\uno"), &chat(1, "usuario", "uno", 1000));
    db.evento(&destino("conv-2", r"C:\dos"), &chat(1, "usuario", "dos", 2000));

    borrar(&db, "conv-1", true);
    assert_eq!(ids(&db, "", ""), vec!["conv-2"]);
    assert_eq!(carpetas(&db).unwrap(), vec![r"C:\dos".to_string()]);
    // Sigue en la base (recuperable): sus datos no se perdieron.
    assert_eq!(vista_previa(&db, "conv-1").unwrap()["titulo"], json!("uno"));
    assert_eq!(db.cargar("conv-1", 100, None).unwrap().0.len(), 1);

    borrar(&db, "conv-1", false);
    assert_eq!(ids(&db, "", ""), vec!["conv-2", "conv-1"]);
    assert_eq!(carpetas(&db).unwrap(), vec![r"C:\dos".to_string(), r"C:\uno".to_string()]);

    drop(db);
    limpiar(&dir);
}

#[test]
fn purgar_borradas_borra_la_conversacion_y_sus_eventos() {
    let dir = temp("purgar");
    let db = abrir(&dir);
    db.evento(&destino("conv-1", r"C:\uno"), &chat(1, "usuario", "uno", 1000));
    db.evento(&destino("conv-2", r"C:\dos"), &chat(1, "usuario", "dos", 2000));

    borrar(&db, "conv-1", true);
    purgar_borradas(&db);

    assert_eq!(ids(&db, "", ""), vec!["conv-2"]);
    assert!(db.cargar("conv-1", 100, None).unwrap().0.is_empty());
    // La fila desapareció: ya no hay título ni carpeta.
    let v = vista_previa(&db, "conv-1").unwrap();
    assert_eq!(v["titulo"], json!(""));
    assert_eq!(v["carpeta"], json!(""));
    assert_eq!(carpetas(&db).unwrap(), vec![r"C:\dos".to_string()]);
    // La otra conversación quedó intacta.
    assert_eq!(db.cargar("conv-2", 100, None).unwrap().0.len(), 1);

    // Purgar sin nada borrado no cambia nada.
    purgar_borradas(&db);
    assert_eq!(ids(&db, "", ""), vec!["conv-2"]);

    drop(db);
    limpiar(&dir);
}

#[test]
fn markdown_exporta_mensajes_ordenes_resultados_tests_y_gasto() {
    let eventos = vec![
        json!({"t": "chat", "de": "usuario", "texto": "hola"}),
        json!({"t": "chat", "de": "director", "texto": "voy"}),
        json!({"t": "chat", "de": "sistema", "texto": "nota"}),
        json!({"t": "chat", "de": "usuario", "texto": ""}),
        json!({"t": "orden", "orden_id": 3, "para": "ana", "texto": "compila"}),
        json!({"t": "resultado", "de": "ana", "orden_id": 3, "ok": true, "texto": "hecho",
            "cambios": {"archivos": [{"estado": "modificado", "ruta": "src/a.rs"}], "mas": 2, "menos": 1}}),
        json!({"t": "resultado", "de": "beto", "orden_id": 4, "ok": false, "texto": "falló"}),
        json!({"t": "tests_fin", "ok": true}),
        json!({"t": "tests_fin", "ok": false}),
        json!({"t": "gasto", "gasto": {"usd": 1.25, "tokens_in": 1000, "tokens_out": 2000}}),
        json!({"t": "gasto", "gasto": {"usd": 0.5, "tokens_in": 10, "tokens_out": 20}}),
        json!({"t": "desconocido", "texto": "no se exporta"}),
    ];
    let md = markdown("Plan", r"C:\proy", &eventos);

    assert!(md.starts_with("# Plan\n\nCarpeta: `C:\\proy`\n"), "{md}");
    assert!(md.contains("\n## Tú\n\nhola\n"));
    assert!(md.contains("\n## Director\n\nvoy\n"));
    assert!(md.contains("\n## Sistema\n\nnota\n"));
    assert!(!md.contains("\n## Tú\n\n\n"), "un chat vacío no se exporta");
    assert!(md.contains("\n### Orden #3 → ana\n\ncompila\n"));
    assert!(md.contains("\n### ✓ Resultado de ana (orden #3)\n\nhecho\n"));
    assert!(md.contains("\nArchivos (+2 −1):\n- modificado `src/a.rs`\n"));
    assert!(md.contains("\n### ✕ Resultado de beto (orden #4)\n\nfalló\n"));
    assert!(md.contains("\n### Tests: pasan\n"));
    assert!(md.contains("\n### Tests: fallan\n"));
    // Manda el último «gasto» (el gasto no se acumula en el Markdown).
    assert!(md.ends_with("Gasto: US$ 0.5000 · 30 tokens\n"), "{md}");

    // Sin título ni carpeta se pone un encabezado neutro y el gasto arranca en cero.
    let md = markdown("", "", &[]);
    assert!(md.starts_with("# Conversación\n\nCarpeta: ``\n"));
    assert!(md.ends_with("Gasto: US$ 0.0000 · 0 tokens\n"));
}
