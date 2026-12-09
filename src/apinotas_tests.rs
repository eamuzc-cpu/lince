//! «Convertir en enlaces» sobre una bóveda desechable.
use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

fn temp(nombre: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let d = std::env::temp_dir().join(format!("lince-enlazar-{nombre}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn escribir(base: &Ruta, rel: &str, texto: &str) {
    let p = base.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, texto).unwrap();
}

fn indexar(dir: &Ruta, boveda: &Ruta) -> constelacion::Resultado {
    let db = dir.join("lince.db");
    drop(crate::db::Db::abrir(&db).unwrap());
    constelacion::indexar(&db, &constelacion::Opciones::nueva(boveda.to_path_buf(), vec![])).unwrap()
}

#[test]
fn enlaza_con_respaldo_el_enlace_resuelve_y_deshacer_respeta_lo_editado_despues() {
    let dir = temp("lote");
    let boveda = dir.join("boveda");
    escribir(&boveda, "P/guia-principal.md", "# Guía principal\n\nContenido.\n");
    escribir(&boveda, "P/uno.md", "# Uno\r\n\r\nVer la Guía principal antes de nada. `Guía principal` en código no.\r\n");
    escribir(&boveda, "P/dos.md", "# Dos\n\nTambién la guía principal.\n");
    escribir(&boveda, "externos/lib/tres.md", "# Tres\n\nLa guía principal.\n");
    let idx = indexar(&dir, &boveda);
    let p = propuestas(&idx, &boveda, &[]);
    assert_eq!(p.iter().map(|x| x.ruta.as_str()).collect::<Vec<_>>(), ["P/dos.md", "P/uno.md"], "sin las de terceros");
    assert!(p[1].despues.contains("[[guia-principal|Guía principal]]"), "{}", p[1].despues);
    let pedidos: Vec<Pedido> = p.iter().map(|x| Pedido { ruta: x.ruta.clone(), destino: x.destino.clone(), mtime_ns: x.mtime_ns.clone(), size: x.size, hash: x.hash.clone() }).collect();
    let respaldos = dir.join("respaldos");
    let (id, aplicados, omitidos) = aplicar_cambios(&idx, &boveda, &[], &respaldos, &pedidos).unwrap();
    assert_eq!((aplicados, omitidos.len()), (2, 0), "{omitidos:?}");
    let uno = std::fs::read_to_string(boveda.join("P/uno.md")).unwrap();
    assert_eq!(uno, "# Uno\r\n\r\nVer la [[guia-principal|Guía principal]] antes de nada. `Guía principal` en código no.\r\n");
    // El enlace nuevo llega justo a la nota que se quería.
    let despues = indexar(&dir, &boveda);
    let d = crate::constelacion_layout::disponer(&despues.archivos, false);
    let ruta = |n: u32| relativa(&despues.archivos[d.archivos[d.nodos[n as usize][6] as usize]]);
    assert!(d.enlaces.iter().any(|&[a, b]| ruta(a) == "P/uno.md" && ruta(b) == "P/guia-principal.md"), "{:?}", d.enlaces);
    // Deshacer: «dos» se editó después y no se pisa; «uno» vuelve a su original byte a byte.
    escribir(&boveda, "P/dos.md", "# Dos\n\nEditado por el usuario.\n");
    let (restaurados, intactos, no_escritas) = deshacer_lote(&respaldos.join(&id), &boveda, &[]).unwrap();
    assert_eq!((restaurados, intactos.len()), (1, 1));
    assert!(no_escritas.is_empty());
    assert!(std::fs::read_to_string(boveda.join("P/uno.md")).unwrap().contains("Ver la Guía principal antes"));
    assert!(std::fs::read_to_string(boveda.join("P/dos.md")).unwrap().contains("Editado por el usuario"));
}

#[test]
fn no_aplica_si_cambio_desde_la_vista_previa_ni_fuera_de_lo_permitido() {
    let dir = temp("barreras");
    let boveda = dir.join("boveda");
    escribir(&boveda, "P/guia-principal.md", "# Guía principal\n");
    escribir(&boveda, "P/uno.md", "# Uno\n\nVer la guía principal.\n");
    escribir(&boveda, "privada/dos.md", "# Dos\n\nVer la guía principal.\n");
    let idx = indexar(&dir, &boveda);
    let excluidas = vec![boveda.join("privada")];
    let p = propuestas(&idx, &boveda, &excluidas);
    assert_eq!(p.len(), 1, "lo excluido ni se propone");
    let respaldos = dir.join("respaldos");
    let pedido = Pedido { ruta: p[0].ruta.clone(), destino: p[0].destino.clone(), mtime_ns: p[0].mtime_ns.clone(), size: p[0].size, hash: p[0].hash.clone() };
    escribir(&boveda, "P/uno.md", "# Uno\n\nVer la guía principal. Y algo más.\n");
    let (_, aplicados, omitidos) = aplicar_cambios(&idx, &boveda, &excluidas, &respaldos, std::slice::from_ref(&pedido)).unwrap();
    assert_eq!((aplicados, omitidos.len()), (0, 1));
    for ruta in ["privada/dos.md", "../fuera.md", "P/no-existe.md"] {
        let otro = Pedido { ruta: ruta.into(), ..pedido.clone() };
        let (_, aplicados, _) = aplicar_cambios(&idx, &boveda, &excluidas, &respaldos, &[otro]).unwrap();
        assert_eq!(aplicados, 0, "{ruta}");
    }
    assert_eq!(std::fs::read_to_string(boveda.join("privada/dos.md")).unwrap(), "# Dos\n\nVer la guía principal.\n");
    assert!(deshacer_lote(&respaldos.join("000"), &boveda, &excluidas).is_err());
}
/// Lo que decide la nota automática: solo lo ocurrido desde que empezó el turno, y consultar no es cambiar.
#[test]
fn la_nota_del_turno_cuenta_solo_cambios_reales_desde_que_empezo() {
    let db = temp("conversacion").join("lince.db");
    drop(crate::db::Db::abrir(&db).unwrap());
    let c = Connection::open(&db).unwrap();
    c.execute("INSERT INTO conversaciones (id, sesion_id, titulo, carpeta, creada, actualizada) VALUES ('c1', 's1', 'Título', 'C:\\x', 1, 2)", []).unwrap();
    let eventos = [
        (10, "tocado", None, None, r#"{"ruta":"viejo.rs","accion":"modificado"}"#),
        (110, "orden", None, None, r#"{"para":"implementador"}"#),
        (120, "tocado", None, None, r#"{"ruta":"leido.rs","accion":"consultado","toque":{"tipo":"consultado"}}"#),
        (130, "memoria", None, None, r#"{"texto":"usa axum"}"#),
        (140, "chat", Some("director"), Some("Hecho."), "{}"),
    ];
    for (i, (ts, tipo, de, texto, p)) in eventos.iter().enumerate() {
        c.execute("INSERT INTO eventos (conversacion_id, seq, ts, tipo, de, texto, payload_json) VALUES ('c1', ?1, ?2, ?3, ?4, ?5, ?6)", params![i as i64, ts, tipo, de, texto, p]).unwrap();
    }
    let l = leer_conversacion(&db, "c1", 100).unwrap();
    assert!(l.tocadas.is_empty(), "solo se consultó: no hay cambios ({:?})", l.tocadas);
    assert_eq!((l.titulo.as_str(), l.agentes.len(), l.hechos.len(), l.resumen.as_str()), ("Título", 1, 1, "Hecho."));
    c.execute("INSERT INTO eventos (conversacion_id, seq, ts, tipo, payload_json) VALUES ('c1', 9, 150, 'tocado', ?1)", params![r#"{"ruta":"nuevo.rs","accion":"creado"}"#]).unwrap();
    assert_eq!(leer_conversacion(&db, "c1", 100).unwrap().tocadas, ["nuevo.rs"]);
}

#[test]
fn cada_lote_tiene_su_propia_carpeta_y_el_id_antiguo_sigue_valiendo() {
    let respaldos = temp("lotes").join("respaldos");
    let (a, dir_a) = nuevo_lote(&respaldos).unwrap();
    let (b, dir_b) = nuevo_lote(&respaldos).unwrap();
    assert_ne!(a, b, "dos lotes nunca comparten id");
    assert!(dir_a.is_dir() && dir_b.is_dir(), "cada lote tiene su carpeta");
    // Los nuevos y los antiguos (solo el milisegundo) pasan; una ruta no.
    assert!(id_valido(&a) && id_valido(&b));
    assert!(id_valido("1735689600000"), "un lote antiguo se sigue pudiendo deshacer");
    for malo in ["", "../x", "a/b", "a.b", "x y"] {
        assert!(!id_valido(malo), "{malo}");
    }
}

#[test]
fn la_nota_que_no_se_pudo_escribir_queda_marcada_y_deshacer_lo_dice() {
    let dir = temp("fallo");
    let boveda = dir.join("boveda");
    escribir(&boveda, "P/guia-principal.md", "# Guía principal\n");
    escribir(&boveda, "P/uno.md", "# Uno\n\nVer la guía principal.\n");
    let idx = indexar(&dir, &boveda);
    let p = propuestas(&idx, &boveda, &[]);
    assert_eq!(p.len(), 1);
    let pedidos: Vec<Pedido> = p.iter().map(|x| Pedido { ruta: x.ruta.clone(), destino: x.destino.clone(), mtime_ns: x.mtime_ns.clone(), size: x.size, hash: x.hash.clone() }).collect();
    // Nota de solo lectura: la escritura falla.
    let nota = boveda.join("P/uno.md");
    let mut permisos = std::fs::metadata(&nota).unwrap().permissions();
    permisos.set_readonly(true);
    std::fs::set_permissions(&nota, permisos).unwrap();
    let respaldos = dir.join("respaldos");
    let (id, aplicados, omitidos) = aplicar_cambios(&idx, &boveda, &[], &respaldos, &pedidos).unwrap();
    assert_eq!(aplicados, 0, "no se escribió nada");
    assert_eq!(omitidos.len(), 1);
    let (restaurados, intactos, no_escritas) = deshacer_lote(&respaldos.join(&id), &boveda, &[]).unwrap();
    assert_eq!((restaurados, intactos.len(), no_escritas.len()), (0, 0, 1), "no se cuenta como «editada después»");
    assert!(no_escritas[0].ends_with("uno.md"), "{no_escritas:?}");
}

#[test]
fn la_vista_previa_compara_tambien_el_contenido() {
    let dir = temp("contenido");
    let boveda = dir.join("boveda");
    escribir(&boveda, "P/guia-principal.md", "# Guía principal\n");
    escribir(&boveda, "P/uno.md", "# Uno\n\nVer la guía principal.\n");
    let idx = indexar(&dir, &boveda);
    let p = propuestas(&idx, &boveda, &[]);
    assert_eq!(p.len(), 1);
    let (mtime, size) = { let m = std::fs::symlink_metadata(boveda.join("P/uno.md")).unwrap(); sello(&m) };
    let pedido = |hash: String| Pedido { ruta: p[0].ruta.clone(), destino: p[0].destino.clone(), mtime_ns: mtime.to_string(), size, hash };
    let respaldos = dir.join("respaldos");
    // Mismo mtime y tamaño, pero otro contenido: no se aplica.
    let (_, aplicados, omitidos) = aplicar_cambios(&idx, &boveda, &[], &respaldos, &[pedido("00".repeat(32))]).unwrap();
    assert_eq!(aplicados, 0);
    assert!(omitidos[0]["motivo"].as_str().unwrap().contains("cambió"), "{omitidos:?}");
    // Con el hash de la vista previa sí se aplica.
    let (_, aplicados, omitidos) = aplicar_cambios(&idx, &boveda, &[], &respaldos, &[pedido(p[0].hash.clone())]).unwrap();
    assert_eq!((aplicados, omitidos.len()), (1, 0), "{omitidos:?}");
}
