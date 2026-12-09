//! Pruebas del cursor SSE: foto vs reanudación, anillo descartado y efímeros.
use super::*;
use serde_json::json;

/// Los `n` de la foto, en orden. Los eventos sin `n` (efímeros) quedan fuera.
fn numeros(foto: &[serde_json::Value]) -> Vec<u64> {
    foto.iter().filter_map(|e| e["n"].as_u64()).collect()
}

/// La vuelta actual del bus, tal como la ve un cliente que se conecta.
fn vuelta_actual(bus: &Bus) -> u64 {
    bus.suscribir_desde(None).vuelta
}

#[test]
fn sin_cursor_la_foto_es_completa() {
    let bus = Bus::new("s");
    for i in 0..3 {
        bus.emitir(json!({"t":"log","texto": i.to_string()}));
    }
    let s = bus.suscribir_desde(None);
    assert!(s.completo);
    assert_eq!(numeros(&s.foto), vec![1, 2, 3]);
    assert_eq!(s.foto[0]["texto"], json!("0"));
}

#[test]
fn con_cursor_solo_llega_lo_posterior() {
    let bus = Bus::new("s");
    bus.emitir(json!({"t":"chat","de":"usuario","texto":"uno"})); // n=1, cola fija
    bus.emitir(json!({"t":"log","texto":"dos"})); // n=2, anillo
    bus.emitir(json!({"t":"chat","de":"lince","texto":"tres"})); // n=3, cola fija
    let vuelta = vuelta_actual(&bus);

    let s = bus.suscribir_desde(Some((vuelta, 1)));
    assert!(!s.completo, "un cursor válido no pide la foto entera");
    assert_eq!(numeros(&s.foto), vec![2, 3]);
    assert_eq!(s.vuelta, vuelta);
}

#[test]
fn vuelta_distinta_pide_la_foto_completa() {
    let bus = Bus::new("s");
    for _ in 0..3 {
        bus.emitir(json!({"t":"chat","de":"usuario","texto":"x"}));
    }
    let vuelta = vuelta_actual(&bus);

    let s = bus.suscribir_desde(Some((vuelta + 1, 2)));
    assert!(s.completo, "una vuelta que no es la actual no se puede reanudar");
    assert_eq!(numeros(&s.foto), vec![1, 2, 3]);
}

#[test]
fn n_mayor_que_el_ultimo_pide_la_foto_completa() {
    let bus = Bus::new("s");
    for _ in 0..3 {
        bus.emitir(json!({"t":"log","texto":"x"}));
    }
    let vuelta = vuelta_actual(&bus);

    let s = bus.suscribir_desde(Some((vuelta, 4)));
    assert!(s.completo, "pedir desde el futuro no se puede reanudar");
    assert_eq!(numeros(&s.foto), vec![1, 2, 3]);
}

#[test]
fn anillo_descartado_no_se_puede_reanudar() {
    let bus = Bus::new("s");
    for i in 0..(ANILLO + 5) {
        bus.emitir(json!({"t":"log","texto": i}));
    }
    let vuelta = vuelta_actual(&bus);

    // n=1 ya salió del anillo: reanudar desde ahí dejaría un hueco.
    let s = bus.suscribir_desde(Some((vuelta, 1)));
    assert!(s.completo, "reanudar desde un n descartado es un hueco");
    assert_eq!(numeros(&s.foto), (6..=(ANILLO as u64 + 5)).collect::<Vec<_>>());

    // Un n que todavía está en el anillo sí reanuda, solo con lo posterior.
    let s = bus.suscribir_desde(Some((vuelta, 400)));
    assert!(!s.completo);
    assert_eq!(
        numeros(&s.foto),
        (401..=(ANILLO as u64 + 5)).collect::<Vec<_>>()
    );
}

#[test]
fn hidratar_cambia_la_vuelta_e_invalida_el_cursor() {
    let bus = Bus::new("s");
    bus.emitir(json!({"t":"log","texto":"en memoria"})); // n=1, anillo
    let vuelta = vuelta_actual(&bus);

    bus.hidratar(
        vec![
            json!({"t":"chat","de":"usuario","texto":"hola","n":2}),
            json!({"t":"log","texto":"del disco","n":3}),
        ],
        10,
    );

    let viejo = bus.suscribir_desde(Some((vuelta, 1)));
    assert!(viejo.completo, "el cursor de la vuelta anterior no sirve");
    assert_eq!(viejo.vuelta, vuelta + 1);

    // La foto quedó reemplazada por lo hidratado y la numeración sigue desde el tope.
    let s = bus.suscribir_desde(None);
    assert!(s.completo);
    assert_eq!(numeros(&s.foto), vec![2, 3]);

    bus.emitir(json!({"t":"chat","de":"usuario","texto":"nuevo"}));
    let s = bus.suscribir_desde(Some((vuelta + 1, 3)));
    assert!(!s.completo, "con la vuelta nueva sí se reanuda");
    assert_eq!(numeros(&s.foto), vec![11]);
}

#[test]
fn chat_delta_no_lleva_n_ni_queda_en_la_foto() {
    let bus = Bus::new("s");
    let mut rx = bus.suscribir_desde(None).rx;

    bus.emitir(json!({"t":"chat_delta","de":"usuario","texto":"escri"}));

    let vivo = rx.try_recv().expect("el efímero igual se ve en vivo");
    assert_eq!(vivo["t"], json!("chat_delta"));
    assert!(vivo.get("n").is_none(), "lo efímero no consume numeración");
    assert_eq!(vivo["sesion"], json!("s"));

    let s = bus.suscribir_desde(None);
    assert!(s.foto.is_empty(), "quien se conecta tarde no ve el chat_delta");
    // Tampoco gastó un n: el próximo evento arranca en 1.
    bus.emitir(json!({"t":"chat","de":"usuario","texto":"hola"}));
    assert_eq!(numeros(&bus.suscribir_desde(None).foto), vec![1]);
}

#[test]
fn los_eventos_en_vivo_llegan_por_rx_sin_huecos() {
    let bus = Bus::new("s");
    bus.emitir(json!({"t":"chat","de":"usuario","texto":"antes"})); // n=1
    let s = bus.suscribir_desde(Some((vuelta_actual(&bus), 1)));
    assert!(!s.completo);
    assert!(s.foto.is_empty(), "no hay nada posterior todavía");
    let mut rx = s.rx;

    bus.emitir(json!({"t":"herramienta","texto":"ls"})); // n=2
    bus.emitir(json!({"t":"chat","de":"lince","texto":"listo"})); // n=3

    let primero = rx.try_recv().expect("el vivo llega por rx");
    assert_eq!(primero["n"], json!(2));
    assert_eq!(primero["sesion"], json!("s"));
    let segundo = rx.try_recv().expect("el vivo llega por rx");
    assert_eq!(segundo["n"], json!(3));
    assert_eq!(segundo["texto"], json!("listo"));
}

#[test]
fn cursor_ida_y_vuelta() {
    let texto = "a:3:9,b:4:10";
    let c = leer_cursor(texto);
    assert_eq!(c.len(), 2);
    assert_eq!(c["a"], (3, 9));
    assert_eq!(c["b"], (4, 10));
    assert_eq!(escribir_cursor(&c), texto);
    assert_eq!(leer_cursor(&escribir_cursor(&c)), c);

    let vacio = leer_cursor("");
    assert!(vacio.is_empty());
    assert_eq!(escribir_cursor(&vacio), "");

    // Un nombre con dos puntos no se inventa: solo hay sesion:vuelta:n.
    let raro = leer_cursor("ses ion:1:2");
    assert_eq!(raro["ses ion"], (1, 2));
    assert_eq!(escribir_cursor(&raro), "ses ion:1:2");
}

#[test]
fn cursor_mal_escrito_se_ignora() {
    for malo in ["", " ", "s", "s:1", "s:uno:2", "s:1:dos", ":1:2", "s:1:2:3", "::"] {
        assert!(leer_cursor(malo).is_empty(), "debería ignorarse: {malo:?}");
    }

    // Lo roto se descarta, lo sano sobrevive.
    let c = leer_cursor("s:1:2,basura,t:3:4");
    assert_eq!(c.len(), 2);
    assert_eq!(c["s"], (1, 2));
    assert_eq!(c["t"], (3, 4));
}
