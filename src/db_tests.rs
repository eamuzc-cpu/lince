use super::*;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn temp(nombre: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("lince-db-{nombre}-{}-{nanos}-{n}", std::process::id()))
}

fn abrir(dir: &Path) -> Arc<Db> {
    std::fs::create_dir_all(dir).unwrap();
    Db::abrir(&dir.join("lince.db")).unwrap()
}

fn limpiar(dir: &Path) {
    for _ in 0..5 {
        if std::fs::remove_dir_all(dir).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn destino(conv: &str) -> Destino {
    Destino { conversacion: conv.into(), sesion: "ses-1".into(), carpeta: r"C:\proyecto".into() }
}

fn chat(n: u64, de: &str, texto: &str) -> Value {
    json!({"t": "chat", "de": de, "texto": texto, "n": n, "ts": 1000 + n as i64})
}

fn orden(n: u64) -> Value {
    json!({"t": "orden", "n": n, "ts": 1000 + n as i64, "texto": "haz algo"})
}

fn resultado(n: u64) -> Value {
    json!({"t": "resultado", "n": n, "ts": 1000 + n as i64, "texto": "hecho"})
}

#[test]
fn evento_y_cargar_paginan_por_turnos_del_usuario() {
    let dir = temp("cargar-turnos");
    let db = abrir(&dir);
    let d = destino("conv-1");
    for ev in [chat(1, "usuario", "primer tema"), orden(2), resultado(3), chat(4, "usuario", "segundo tema"), orden(5), resultado(6)] {
        db.evento(&d, &ev);
    }

    // Un turno: desde el último mensaje del usuario. Ninguna orden queda sin su resultado.
    let (v, mas) = db.cargar("conv-1", 1, None).unwrap();
    assert_eq!(v.len(), 3);
    assert_eq!(v[0]["texto"], json!("segundo tema"));
    assert_eq!(v[1]["t"], json!("orden"));
    assert_eq!(v[2]["t"], json!("resultado"));
    assert!(mas);

    // Dos turnos: la conversación entera.
    let (v, mas) = db.cargar("conv-1", 2, None).unwrap();
    assert_eq!(v.len(), 6);
    assert_eq!(v[0]["texto"], json!("primer tema"));
    assert!(!mas);

    // `antes` pagina hacia atrás: solo lo anterior al mensaje 4.
    let (v, mas) = db.cargar("conv-1", 1, Some(4)).unwrap();
    assert_eq!(v.len(), 3);
    assert_eq!(v[0]["texto"], json!("primer tema"));
    assert_eq!(v[2]["t"], json!("resultado"));
    assert!(!mas);

    // Pedir más turnos de los que hay no falla.
    let (v, mas) = db.cargar("conv-1", 20, None).unwrap();
    assert_eq!(v.len(), 6);
    assert!(!mas);
    // Una conversación desconocida está vacía.
    let (v, mas) = db.cargar("no-existe", 3, None).unwrap();
    assert!(v.is_empty());
    assert!(!mas);

    drop(db);
    limpiar(&dir);
}

#[test]
fn maximos_toma_el_mayor_seq_y_el_mayor_entre_orden_id_y_run() {
    let dir = temp("maximos");
    let db = abrir(&dir);
    let d = destino("conv-max");
    db.evento(&d, &chat(4, "usuario", "hola"));
    db.evento(&d, &json!({"t": "orden", "n": 7, "ts": 1001, "orden_id": 3, "run": 2}));
    db.evento(&d, &json!({"t": "resultado", "n": 9, "ts": 1002, "run": 8}));

    assert_eq!(db.maximos("conv-max"), (9, 8));
    assert_eq!(db.maximos("no-existe"), (0, 0));

    drop(db);
    limpiar(&dir);
}

#[test]
fn marcar_estado_y_leerlo() {
    let dir = temp("estado");
    let db = abrir(&dir);
    let d = destino("conv-estado");

    assert_eq!(db.estado_de("conv-estado"), None);
    db.marcar_estado(&d, "en_turno", 1000);
    assert_eq!(db.estado_de("conv-estado").as_deref(), Some("en_turno"));
    db.marcar_estado(&d, "ok", 1001);
    assert_eq!(db.estado_de("conv-estado").as_deref(), Some("ok"));
    assert_eq!(db.estado_de("otra-conv"), None);

    drop(db);
    limpiar(&dir);
}

#[test]
fn titulo_de_corta_a_ocho_palabras_con_puntos_suspensivos() {
    assert_eq!(titulo_de("uno dos tres cuatro cinco seis siete ocho"), "uno dos tres cuatro cinco seis siete ocho");
    assert_eq!(titulo_de("uno dos tres cuatro cinco seis siete ocho nueve"), "uno dos tres cuatro cinco seis siete ocho…");
    assert_eq!(titulo_de("  hola   mundo  "), "hola mundo");
    assert_eq!(titulo_de(""), "");
    // El texto se recorta a 80 caracteres; una sola palabra no lleva puntos.
    let t = titulo_de(&"a".repeat(100));
    assert_eq!(t.chars().count(), 80);
    assert!(!t.ends_with('…'));
}

#[test]
fn los_tipos_efimeros_no_se_guardan() {
    let dir = temp("efimeros");
    let db = abrir(&dir);
    let d = destino("conv-efimera");

    db.evento(&d, &chat(1, "usuario", "hola"));
    db.evento(&d, &json!({"t": "estado", "estado": "en_turno", "n": 10, "ts": 1000}));
    db.evento(&d, &json!({"t": "chat_delta", "texto": "parcial", "n": 11, "ts": 1001}));
    db.evento(&d, &orden(4));

    let (v, _) = db.cargar("conv-efimera", 10, None).unwrap();
    assert_eq!(v.len(), 2, "{v:?}");
    assert_eq!(v[0]["t"], json!("chat"));
    assert_eq!(v[1]["t"], json!("orden"));
    // Si se hubieran guardado, el seq máximo sería 11.
    assert_eq!(db.maximos("conv-efimera").0, 4);

    drop(db);
    limpiar(&dir);
}

#[test]
fn abrir_dos_veces_no_falla_y_los_datos_siguen() {
    let dir = temp("abrir-dos-veces");
    let ruta = dir.join("lince.db");

    {
        let db = abrir(&dir);
        let d = destino("conv-persistente");
        db.evento(&d, &chat(1, "usuario", "no te olvides de mí"));
        db.evento(&d, &orden(2));
        db.marcar_estado(&d, "en_turno", 1000);
        assert!(db.vaciar(), "no se pudo vaciar lo pendiente");
    }

    // La segunda apertura vuelve a correr las migraciones: no deben fallar.
    let db = Db::abrir(&ruta).unwrap();
    let (v, mas) = db.cargar("conv-persistente", 10, None).unwrap();
    assert_eq!(v.len(), 2);
    assert_eq!(v[0]["texto"], json!("no te olvides de mí"));
    assert_eq!(db.estado_de("conv-persistente").as_deref(), Some("en_turno"));
    assert_eq!(db.maximos("conv-persistente"), (2, 0));
    assert!(!mas);

    drop(db);
    limpiar(&dir);
}

#[test]
fn guardar_cola_y_leerla() {
    let dir = temp("cola");
    let db = abrir(&dir);
    let d = destino("conv-cola");

    // Sin fila en la base: no hay cola.
    assert_eq!(db.cola("conv-cola"), None);

    // La fila existe (por un evento) pero nunca se guardó la cola: sigue sin haberla.
    db.evento(&d, &chat(1, "usuario", "hola"));
    assert_eq!(db.cola("conv-cola"), None);

    // Guardar y leer el JSON tal cual se guardó.
    let json_cola = json!([{"id": 1, "pedido": {"chat": "primero"}}, {"id": 2, "pedido": {"chat": "segundo"}}]).to_string();
    db.guardar_cola(&d, json_cola.clone(), 1500);
    let leida = db.cola("conv-cola").expect("falta la cola guardada");
    assert_eq!(leida, json_cola);
    let v: Value = serde_json::from_str(&leida).unwrap();
    assert_eq!(v[1]["pedido"]["chat"], json!("segundo"));

    // Guardar otra cosa reemplaza la cola: no se acumula.
    db.guardar_cola(&d, "[]".into(), 1501);
    assert_eq!(db.cola("conv-cola").as_deref(), Some("[]"));

    // Una conversación desconocida no tiene cola.
    assert_eq!(db.cola("no-existe"), None);

    drop(db);
    limpiar(&dir);
}

#[test]
fn cargar_no_corta_en_un_chat_de_usuario_con_guia() {
    let dir = temp("cargar-guia");
    let db = abrir(&dir);
    let d = destino("conv-guia");

    db.evento(&d, &chat(1, "usuario", "pedido real"));
    db.evento(&d, &orden(2));
    db.evento(&d, &resultado(3));
    // Una nota en vivo: también es un chat del usuario, pero no abre un turno nuevo.
    db.evento(&d, &json!({"t": "chat", "de": "usuario", "texto": "nota en vivo", "guia": true, "n": 4, "ts": 1004}));
    db.evento(&d, &orden(5));

    // Un solo turno: el corte es el pedido real, así que la guía queda dentro del turno.
    let (v, mas) = db.cargar("conv-guia", 1, None).unwrap();
    assert_eq!(v.len(), 5, "{v:?}");
    assert_eq!(v[0]["texto"], json!("pedido real"));
    assert_eq!(v[3]["t"], json!("chat"));
    assert_eq!(v[3]["texto"], json!("nota en vivo"));
    assert_eq!(v[3]["guia"], json!(true));
    assert_eq!(v[4]["t"], json!("orden"));
    assert!(!mas);

    drop(db);
    limpiar(&dir);
}

/// La caché que ya existía guardaba títulos y extractos sin redactar: tras la migración 3 no queda rastro en el disco.
#[test]
fn la_migracion_3_borra_del_disco_lo_que_la_cache_guardaba_sin_redactar() {
    let ruta = temp("migracion3").join("lince.db");
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    let llave = format!("nvapi-{}", "Qw7".repeat(18));
    {
        let c = rusqlite::Connection::open(&ruta).unwrap();
        c.pragma_update(None, "journal_mode", "WAL").unwrap();
        c.execute_batch(MIGRACIONES[0]).unwrap();
        c.execute_batch(MIGRACIONES[1]).unwrap();
        c.pragma_update(None, "user_version", 2).unwrap();
        let mut st = c
            .prepare("INSERT INTO const_archivos (ruta, raiz, proyecto, carpeta, nombre, mtime_ns, size, palabras, titulo, extracto, wikilinks_json, tags_json) VALUES (?1, 'r', 'p', '', 'n.md', 1, 1, 1, ?2, ?3, '[]', '[]')")
            .unwrap();
        for i in 0..300 {
            st.execute(rusqlite::params![format!("r/n{i}.md"), format!("Título {llave}"), format!("{} {llave}", "relleno ".repeat(20))]).unwrap();
        }
        drop(st);
        // Y restos de filas borradas antes (así quedaban en páginas libres con el borrado normal).
        c.execute_batch("DELETE FROM const_archivos WHERE ruta > 'r/n2'; PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
    }
    let contiene = |r: &std::path::Path| std::fs::read(r).is_ok_and(|b| b.windows(12).any(|w| w == b"nvapi-Qw7Qw7"));
    assert!(contiene(&ruta), "la base de partida sí tiene la llave");
    drop(Db::abrir(&ruta).unwrap());
    let c = rusqlite::Connection::open(&ruta).unwrap();
    assert_eq!(c.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0)).unwrap(), 4);
    c.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
    drop(c);
    assert!(!contiene(&ruta), "la llave sigue en la base");
    assert!(!contiene(&ruta.with_file_name("lince.db-wal")), "la llave sigue en el WAL");
}