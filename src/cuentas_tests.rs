use super::*;
use crate::agente::{Linea, parsear_linea};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

// ---------- ayudas ----------

/// 2027-01-15 08:00:00 UTC (viernes).
const AHORA: u64 = 1_800_000_000;
/// Inicio (00:00 UTC) del día de `AHORA`.
const DIA: u64 = 1_799_971_200;

fn cuenta(id: &str) -> Cuenta {
    Cuenta::nueva(id, id, "", "#E59A38")
}

fn datos(ids: &[&str]) -> Datos {
    Datos { cuentas: ids.iter().map(|id| cuenta(id)).collect(), ..Datos::default() }
}

fn lim(hasta: Option<u64>) -> Salida {
    Salida { ok: false, limite: Some(Limite { hasta }), ..Salida::default() }
}

fn bien() -> Salida {
    Salida { ok: true, texto: "ok".into(), ..Salida::default() }
}

fn excluidas(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| (*s).to_string()).collect()
}

fn temp(nombre: &str) -> PathBuf {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("lince-cuentas-{nombre}-{nanos}"))
}

fn limpiar(dir: &Path) {
    let _ = std::fs::remove_dir_all(dir);
}

fn ruta_json(orq: &Path) -> PathBuf {
    orq.join("memoria").join("cuentas.json")
}

fn escribir(ruta: &Path, v: Value) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(ruta, serde_json::to_string_pretty(&v).unwrap()).unwrap();
}

/// `true` si algún evento tiene todas esas claves con esos valores.
fn hay(evs: &[Value], campos: &[(&str, Value)]) -> bool {
    evs.iter().any(|e| campos.iter().all(|(k, v)| e.get(*k) == Some(v)))
}

/// Bucle estándar de una orden: pide cuentas hasta que `responder` dé un resultado final.
fn correr(
    cuentas: &Cuentas,
    emitir: &(dyn Fn(Value) + Sync),
    orden: Option<u64>,
    mut responder: impl FnMut(&Cuenta) -> Salida,
) -> (Salida, Vec<String>) {
    let mut ronda = Ronda::nueva(cuentas, emitir, "director", orden);
    let mut usadas = vec![];
    let r = loop {
        let c = match ronda.siguiente() {
            Ok(c) => c,
            Err(r) => break r,
        };
        usadas.push(c.id.clone());
        let r = responder(&c);
        if let Some(r) = ronda.terminar(&c, r) {
            break r;
        }
    };
    (r, usadas)
}

fn nuevo_cuentas(dir: &Path, d: Datos) -> Cuentas {
    Cuentas::nueva(dir.join("memoria").join("cuentas.json"), dir.join("memoria").join("cuentas"), d)
}

// ---------- 1) parseo de mensajes de límite ----------

#[test]
fn cuentas_clasificar_epochs() {
    assert_eq!(
        clasificar("Claude AI usage limit reached|1800003600", AHORA, 0),
        Fallo::Limite(Some(1_800_003_600))
    );
    // epoch en milisegundos: se divide por 1000
    assert_eq!(
        clasificar("Claude AI usage limit reached|1800003600000", AHORA, 0),
        Fallo::Limite(Some(1_800_003_600))
    );
    // epoch ya pasado: se ignora
    assert_eq!(clasificar("Claude AI usage limit reached|1700000000", AHORA, 0), Fallo::Limite(None));
}

#[test]
fn cuentas_reinicio_horas_textuales() {
    // ahora = 10:00 UTC; el mensaje dice 3pm ese mismo día
    assert_eq!(reinicio("5-hour limit reached ∙ resets 3pm", AHORA + 7200, 0), Some(DIA + 15 * 3600));
    // 3:30 pm y formato 24h
    assert_eq!(reinicio("resets at 3:30 pm", AHORA, 0), Some(DIA + 15 * 3600 + 1800));
    assert_eq!(reinicio("resets at 15:30", AHORA, 0), Some(DIA + 15 * 3600 + 1800));
    // 12am = 00:00 del día siguiente (ya pasó hoy a las 08:00)
    assert_eq!(reinicio("resets 12am", AHORA, 0), Some(DIA + 86_400));
    // 12pm = 12:00 de hoy
    assert_eq!(reinicio("resets 12pm", AHORA, 0), Some(DIA + 43_200));
    // las 3pm ya pasaron (ahora son las 18:00): mañana a las 15:00
    assert_eq!(reinicio("resets 3pm", AHORA + 10 * 3600, 0), Some(DIA + 86_400 + 15 * 3600));
    // UTC-3: ahora son las 13:00 UTC = 10:00 local; 3pm local = 18:00 UTC
    assert_eq!(reinicio("resets 3pm", AHORA + 5 * 3600, -10_800), Some(1_800_036_000));
}

#[test]
fn cuentas_clasificar_limites() {
    assert!(matches!(
        clasificar("You've hit your limit · resets 3am (America/Santiago)", AHORA, 0),
        Fallo::Limite(Some(_))
    ));
    // fuera de rango: sigue siendo límite, pero sin hora
    assert_eq!(reinicio("resets 25:00", AHORA, 0), None);
    assert_eq!(reinicio("resets 13pm", AHORA, 0), None);
    assert_eq!(
        clasificar(r#"API Error: 429 {"type":"error","error":{"type":"rate_limit_error"}}"#, AHORA, 0),
        Fallo::Limite(None)
    );
    // un 429 suelto, sin palabras de error/límite, no es un límite
    assert_eq!(clasificar("linea 429 del archivo", AHORA, 0), Fallo::Otro);
    assert_eq!(clasificar("Too many requests", AHORA, 0), Fallo::Limite(None));
}

#[test]
fn cuentas_clasificar_fuera_de_rango_es_limite() {
    // con una palabra de límite, una hora fuera de rango sigue siendo límite (pero sin hora)
    assert_eq!(clasificar("You've hit your limit · resets 25:00", AHORA, 0), Fallo::Limite(None));
    assert_eq!(clasificar("You've hit your limit · resets 13pm", AHORA, 0), Fallo::Limite(None));
    // sin ninguna palabra de límite, una hora suelta no es un límite
    assert_eq!(clasificar("resets 25:00", AHORA, 0), Fallo::Otro);
}

#[test]
fn cuentas_clasificar_sin_sesion_y_otros() {
    assert_eq!(clasificar("Not logged in · Please run /login", AHORA, 0), Fallo::SinSesion);
    assert_eq!(clasificar("no_credential", AHORA, 0), Fallo::SinSesion);
    assert_eq!(clasificar("OAuth token has expired", AHORA, 0), Fallo::SinSesion);
    assert_eq!(clasificar("error de compilacion en main.rs", AHORA, 0), Fallo::Otro);
    assert_eq!(clasificar("", AHORA, 0), Fallo::Otro);
}

#[test]
fn cuentas_hora_local() {
    assert_eq!(hora_local(AHORA, 0), "08:00");
    assert_eq!(hora_local(AHORA, -10_800), "05:00");
    assert_eq!(hora_local(AHORA, 3600), "09:00");
}

// ---------- 2) elección de cuenta por política ----------

#[test]
fn cuentas_elegir_prioridad() {
    let d = datos(&["a", "b", "c"]);
    assert_eq!(d.elegir("x", &[], 1000, 0).map(|c| c.id.as_str()), Some("a"));

    let mut d = datos(&["a", "b", "c"]);
    d.cuentas[0].estado = Estado::Agotada;
    d.cuentas[0].agotada_hasta = Some(2000);
    assert_eq!(d.elegir("x", &[], 1000, 0).map(|c| c.id.as_str()), Some("b"));

    // ya vencida: vuelve a ser utilizable
    d.cuentas[0].agotada_hasta = Some(900);
    assert_eq!(d.elegir("x", &[], 1000, 0).map(|c| c.id.as_str()), Some("a"));

    let mut d = datos(&["a", "b", "c"]);
    d.cuentas[0].activa = false;
    assert_eq!(d.elegir("x", &[], 1000, 0).map(|c| c.id.as_str()), Some("b"));

    let mut d = datos(&["a", "b", "c"]);
    d.cuentas[0].estado = Estado::SinSesion;
    d.cuentas[1].estado = Estado::Error;
    assert_eq!(d.elegir("x", &[], 1000, 0).map(|c| c.id.as_str()), Some("c"));

    let mut d = datos(&["a", "b", "c"]);
    for c in &mut d.cuentas {
        c.estado = Estado::Agotada;
        c.agotada_hasta = Some(2000);
    }
    assert!(d.elegir("x", &[], 1000, 0).is_none());

    let mut d = datos(&["a", "b", "c"]);
    d.cuentas[0].activa = false;
    d.cuentas[1].estado = Estado::Error;
    d.cuentas[2].activa = false;
    assert!(d.elegir("x", &[], 1000, 0).is_none());

    let d = datos(&["a", "b", "c"]);
    let ex = excluidas(&["a"]);
    assert_eq!(d.elegir("x", &ex, 1000, 0).map(|c| c.id.as_str()), Some("b"));
    let ex = excluidas(&["a", "b", "c"]);
    assert!(d.elegir("x", &ex, 1000, 0).is_none());
}

#[test]
fn cuentas_elegir_repartir() {
    let mut d = datos(&["a", "b", "c"]);
    d.politica = Politica::Repartir;
    for (rr, id) in ["a", "b", "c", "a", "b"].iter().enumerate() {
        assert_eq!(d.elegir("x", &[], 1000, rr).map(|c| c.id.as_str()), Some(*id), "rr={rr}");
    }

    d.cuentas[1].estado = Estado::Agotada;
    d.cuentas[1].agotada_hasta = Some(2000);
    for (rr, id) in ["a", "c", "a"].iter().enumerate() {
        assert_eq!(d.elegir("x", &[], 1000, rr).map(|c| c.id.as_str()), Some(*id), "rr={rr}");
    }

    for c in &mut d.cuentas {
        c.estado = Estado::Agotada;
        c.agotada_hasta = Some(2000);
    }
    assert!(d.elegir("x", &[], 1000, 0).is_none());
}

#[test]
fn cuentas_elegir_fija() {
    // sin asignación: la primera ACTIVA (a inactiva -> b), y no rota
    let mut d = datos(&["a", "b", "c"]);
    d.politica = Politica::Fija;
    d.cuentas[0].activa = false;
    assert_eq!(d.elegir("director", &[], 1000, 0).map(|c| c.id.as_str()), Some("b"));

    // esa misma está agotada: None aunque c esté lista
    d.cuentas[1].estado = Estado::Agotada;
    d.cuentas[1].agotada_hasta = Some(2000);
    assert!(d.elegir("director", &[], 1000, 0).is_none());

    // asignación por agente
    let mut d = datos(&["a", "b", "c"]);
    d.politica = Politica::Fija;
    d.asignacion.insert("explorador".into(), "c".into());
    assert_eq!(d.elegir("explorador", &[], 1000, 0).map(|c| c.id.as_str()), Some("c"));
    assert_eq!(d.elegir("director", &[], 1000, 0).map(|c| c.id.as_str()), Some("a"));

    // comodín
    let mut d = datos(&["a", "b", "c"]);
    d.politica = Politica::Fija;
    d.asignacion.insert("*".into(), "b".into());
    assert_eq!(d.elegir("director", &[], 1000, 0).map(|c| c.id.as_str()), Some("b"));
    assert_eq!(d.elegir("explorador", &[], 1000, 0).map(|c| c.id.as_str()), Some("b"));

    // la asignada está agotada
    d.cuentas[1].estado = Estado::Agotada;
    d.cuentas[1].agotada_hasta = Some(2000);
    assert!(d.elegir("director", &[], 1000, 0).is_none());

    // la asignada está excluida
    let mut d = datos(&["a", "b", "c"]);
    d.politica = Politica::Fija;
    d.asignacion.insert("director".into(), "b".into());
    let ex = excluidas(&["b"]);
    assert!(d.elegir("director", &ex, 1000, 0).is_none());

    // asignación a un id que no existe
    let mut d = datos(&["a", "b", "c"]);
    d.politica = Politica::Fija;
    d.asignacion.insert("director".into(), "zzz".into());
    assert!(d.elegir("director", &[], 1000, 0).is_none());
}

#[test]
fn cuentas_reactivar_datos() {
    let mut d = datos(&["a", "b", "c", "d", "e"]);
    d.cuentas[0].estado = Estado::Agotada;
    d.cuentas[0].agotada_hasta = Some(900);
    d.cuentas[1].estado = Estado::Agotada;
    d.cuentas[1].agotada_hasta = Some(2000);
    d.cuentas[2].estado = Estado::SinSesion;
    d.cuentas[2].agotada_hasta = Some(100);
    d.cuentas[3].estado = Estado::Error;
    d.cuentas[4].estado = Estado::Agotada;
    d.cuentas[4].agotada_hasta = None;

    assert_eq!(d.reactivar(1000), vec!["a".to_string()]);
    assert_eq!(d.cuentas[0].estado, Estado::Lista);
    assert_eq!(d.cuentas[0].agotada_hasta, None);
    assert_eq!(d.cuentas[1].estado, Estado::Agotada);
    assert_eq!(d.cuentas[1].agotada_hasta, Some(2000));
    assert_eq!(d.cuentas[2].estado, Estado::SinSesion);
    assert_eq!(d.cuentas[3].estado, Estado::Error);
    assert_eq!(d.cuentas[4].estado, Estado::Agotada);
    // nada más cambia
    assert!(d.reactivar(1000).is_empty());
}

#[test]
fn cuentas_motivo_sin_cuentas() {
    let mut d = datos(&["a", "b"]);
    d.cuentas[0].estado = Estado::Agotada;
    d.cuentas[0].agotada_hasta = Some(AHORA);
    d.cuentas[1].estado = Estado::Agotada;
    d.cuentas[1].agotada_hasta = Some(AHORA + 3600);
    let m = d.motivo_sin_cuentas(AHORA - 3600, 0);
    assert!(m.contains(&format!("todas las cuentas agotadas hasta {}", hora_local(AHORA, 0))), "{m}");

    let mut d = datos(&["a"]);
    d.cuentas[0].activa = false;
    assert!(d.motivo_sin_cuentas(AHORA, 0).contains("no hay cuentas activas"));

    let mut d = datos(&["a", "bea"]);
    d.cuentas[0].estado = Estado::Agotada;
    d.cuentas[0].agotada_hasta = Some(AHORA + 3600);
    d.cuentas[1].estado = Estado::SinSesion;
    let m = d.motivo_sin_cuentas(AHORA, 0);
    assert!(m.contains("agotadas hasta"), "{m}");
    assert!(m.contains("bea"), "{m}");

    let mut d = datos(&["bea"]);
    d.cuentas[0].estado = Estado::SinSesion;
    assert!(d.motivo_sin_cuentas(AHORA, 0).contains("sesión iniciada"));
}

#[test]
fn cuentas_sumar_uso() {
    let mut d = datos(&["a"]);
    let u = UsoEvento {
        tokens_in: 100,
        tokens_out: 20,
        costo_usd: 0.5,
        por_modelo: vec![("opus".into(), 100, 20, 0.5)],
    };
    d.sumar_uso("a", &u);
    d.sumar_uso("a", &u);

    let uso = &d.cuentas[0].uso;
    assert_eq!(uso.turnos, 2);
    assert_eq!(uso.tokens_in, 200);
    assert_eq!(uso.tokens_out, 40);
    assert!((uso.costo_usd_estimado - 1.0).abs() < 1e-9);
    assert_eq!(uso.por_modelo["opus"].turnos, 2);
    assert_eq!(uso.por_modelo["opus"].tokens_in, 200);
    assert_eq!(uso.por_modelo["opus"].tokens_out, 40);
    assert!((uso.por_modelo["opus"].costo_usd_estimado - 1.0).abs() < 1e-9);

    // una cuenta desconocida no entra en pánico ni cambia nada
    d.sumar_uso("desconocida", &u);
    assert_eq!(d.cuentas.len(), 1);
    assert_eq!(d.cuentas[0].uso.turnos, 2);
}

#[test]
fn cuentas_ids() {
    for id in ["ana", "cuenta-2", "a"] {
        assert!(id_valido(id), "{id} debería ser válido");
    }
    for id in ["", "-x", "Ana", "a b", "a_b", "ñ"] {
        assert!(!id_valido(id), "{id} debería ser inválido");
    }
    assert!(!id_valido(&"a".repeat(25)));
    assert!(id_valido(&"a".repeat(24)));

    assert_eq!(id_desde_nombre("Cuenta de Ana", &[]), "cuenta-de-ana");
    let existentes = vec![cuenta("cuenta-de-ana")];
    assert_eq!(id_desde_nombre("Cuenta de Ana", &existentes), "cuenta-de-ana-2");
    let existentes = vec![cuenta("cuenta-de-ana"), cuenta("cuenta-de-ana-2")];
    assert_eq!(id_desde_nombre("Cuenta de Ana", &existentes), "cuenta-de-ana-3");
    assert_eq!(id_desde_nombre("¡¡¡", &[]), "cuenta");
    let largo = id_desde_nombre(&"a".repeat(60), &[]);
    assert!(largo.len() <= 24, "{largo} es demasiado largo");
    assert!(id_valido(&largo));
}

// ---------- 3) reintentos de una orden con Ronda ----------

#[test]
fn cuentas_ronda_rota_al_agotarse() {
    let dir = temp("ronda-rota");
    let cuentas = nuevo_cuentas(&dir, datos(&["a", "b", "c"]));
    let eventos = Mutex::new(vec![]);
    let emitir = |v: Value| eventos.lock().unwrap().push(v);

    let hasta = unix_secs() + 3600;
    let (r, usadas) = correr(&cuentas, &emitir, Some(7), |c| {
        if c.id == "a" { lim(Some(hasta)) } else { bien() }
    });

    assert_eq!(usadas, vec!["a", "b"]);
    assert!(r.ok);
    assert_eq!(r.cuenta.as_deref(), Some("b"));

    let d = cuentas.datos();
    let a = d.por_id("a").unwrap();
    assert_eq!(a.estado, Estado::Agotada);
    assert_eq!(a.agotada_hasta, Some(hasta));
    assert_eq!(d.por_id("b").unwrap().estado, Estado::Lista);

    let evs = eventos.lock().unwrap();
    assert!(hay(&evs, &[("t", json!("cuenta")), ("id", json!("a")), ("estado", json!("agotada"))]));
    assert!(hay(
        &evs,
        &[
            ("t", json!("rotacion")),
            ("de", json!("a")),
            ("a", json!("b")),
            ("motivo", json!("agotada")),
            ("orden_id", json!(7)),
            ("agente", json!("director")),
        ]
    ));
    assert_eq!(evs.iter().filter(|e| e["t"] == json!("cuenta_uso")).count(), 2);
    limpiar(&dir);
}

#[test]
fn cuentas_ronda_todas_agotadas() {
    let dir = temp("ronda-todas");
    let cuentas = nuevo_cuentas(&dir, datos(&["a", "b", "c"]));
    let eventos = Mutex::new(vec![]);
    let emitir = |v: Value| eventos.lock().unwrap().push(v);

    let (r, usadas) = correr(&cuentas, &emitir, Some(1), |_| lim(Some(unix_secs() + 3600)));

    // cada cuenta se prueba una sola vez: no hay bucle infinito
    assert_eq!(usadas, vec!["a", "b", "c"]);
    assert_eq!(usadas.len(), 3);
    assert!(!r.ok);
    assert!(r.ayuda);
    assert_eq!(r.cuenta, None);
    assert!(r.motivo.contains("todas las cuentas agotadas"), "{}", r.motivo);
    limpiar(&dir);
}

#[test]
fn cuentas_ronda_limite_sin_hora() {
    for (horas, nombre) in [(5u64, "ronda-sin-hora-5"), (2, "ronda-sin-hora-2")] {
        let dir = temp(nombre);
        let mut d = datos(&["a", "b"]);
        d.horas_reinicio = horas;
        let cuentas = nuevo_cuentas(&dir, d);
        let eventos = Mutex::new(vec![]);
        let emitir = |v: Value| eventos.lock().unwrap().push(v);

        let t0 = unix_secs();
        let (r, _) = correr(&cuentas, &emitir, None, |c| {
            if c.id == "a" { lim(None) } else { bien() }
        });
        let t1 = unix_secs();
        assert!(r.ok);

        let h = cuentas.datos().por_id("a").unwrap().agotada_hasta.unwrap();
        let min = t0 + horas * 3600;
        let max = t1 + horas * 3600 + 5;
        assert!(h >= min && h <= max, "h={h} fuera de [{min}, {max}] (horas={horas})");
        limpiar(&dir);
    }
}

#[test]
fn cuentas_ronda_sin_sesion() {
    let dir = temp("ronda-sin-sesion");
    let cuentas = nuevo_cuentas(&dir, datos(&["a", "b"]));
    let eventos = Mutex::new(vec![]);
    let emitir = |v: Value| eventos.lock().unwrap().push(v);

    let (r, usadas) = correr(&cuentas, &emitir, None, |c| {
        if c.id == "a" {
            Salida { ok: false, sin_sesion: true, ..Salida::default() }
        } else {
            bien()
        }
    });

    assert_eq!(usadas, vec!["a", "b"]);
    assert!(r.ok);
    assert_eq!(cuentas.datos().por_id("a").unwrap().estado, Estado::SinSesion);
    {
        let evs = eventos.lock().unwrap();
        assert!(hay(
            &evs,
            &[("t", json!("rotacion")), ("de", json!("a")), ("a", json!("b")), ("motivo", json!("sin_sesion"))]
        ));
    }

    // en una orden NUEVA, a no vuelve a elegirse mientras siga sin sesión
    let mut ronda = Ronda::nueva(&cuentas, &emitir, "director", Some(8));
    assert_eq!(ronda.siguiente().map(|c| c.id).unwrap(), "b");
    limpiar(&dir);
}

#[test]
fn cuentas_ronda_fallo_normal_no_rota() {
    let dir = temp("ronda-fallo-normal");
    let cuentas = nuevo_cuentas(&dir, datos(&["a", "b"]));
    let eventos = Mutex::new(vec![]);
    let emitir = |v: Value| eventos.lock().unwrap().push(v);

    let (r, usadas) = correr(&cuentas, &emitir, None, |_| {
        Salida { ok: false, motivo: "boom".into(), ..Salida::default() }
    });

    assert_eq!(usadas, vec!["a"]);
    assert!(!r.ok);
    assert_eq!(r.motivo, "boom");
    assert_eq!(cuentas.datos().por_id("a").unwrap().estado, Estado::Lista);
    let evs = eventos.lock().unwrap();
    assert!(!hay(&evs, &[("t", json!("rotacion"))]));
    limpiar(&dir);
}

#[test]
fn cuentas_ronda_exito_registra_uso_y_ventana() {
    let dir = temp("ronda-exito");
    let cuentas = nuevo_cuentas(&dir, datos(&["a"]));
    let eventos = Mutex::new(vec![]);
    let emitir = |v: Value| eventos.lock().unwrap().push(v);

    let uso = UsoEvento {
        tokens_in: 100,
        tokens_out: 20,
        costo_usd: 0.5,
        por_modelo: vec![("opus".into(), 100, 20, 0.5)],
    };
    let cupo = Cupo { rechazado: false, utilizacion: Some(0.93), reinicia: Some(AHORA) };
    let (r, _) = correr(&cuentas, &emitir, None, |_| {
        Salida { ok: true, uso: Some(uso.clone()), cupo: Some(cupo.clone()), ..Salida::default() }
    });
    assert!(r.ok);
    assert_eq!(r.cuenta.as_deref(), Some("a"));

    let a = cuentas.datos().por_id("a").cloned().unwrap();
    assert_eq!(a.uso.turnos, 1);
    assert_eq!(a.uso.tokens_in, 100);
    assert_eq!(a.uso.tokens_out, 20);
    assert!((a.uso.costo_usd_estimado - 0.5).abs() < 1e-9);
    assert_eq!(a.uso.por_modelo["opus"].turnos, 1);
    assert!(a.ultima_vez.is_some());
    let v = a.ventana.unwrap();
    assert!((v.utilizacion - 0.93).abs() < 1e-9);
    assert_eq!(v.reinicia, AHORA);
    limpiar(&dir);

    // un cupo sin utilización no cambia la ventana
    let dir = temp("ronda-exito-sin-utilizacion");
    let cuentas = nuevo_cuentas(&dir, datos(&["a"]));
    let eventos = Mutex::new(vec![]);
    let emitir = |v: Value| eventos.lock().unwrap().push(v);
    let cupo = Cupo { rechazado: false, utilizacion: None, reinicia: Some(AHORA) };
    let (r, _) = correr(&cuentas, &emitir, None, |_| {
        Salida { ok: true, uso: Some(UsoEvento::default()), cupo: Some(cupo.clone()), ..Salida::default() }
    });
    assert!(r.ok);
    assert!(cuentas.datos().por_id("a").unwrap().ventana.is_none());
    limpiar(&dir);
}

#[test]
fn cuentas_elegir_reactiva_vencida() {
    let dir = temp("elegir-vencida");
    let mut d = datos(&["a", "b"]);
    let ahora = unix_secs();
    d.cuentas[0].estado = Estado::Agotada;
    d.cuentas[0].agotada_hasta = Some(ahora - 1);
    let cuentas = nuevo_cuentas(&dir, d);

    let c = cuentas.elegir("director", &[]).unwrap();
    assert_eq!(c.id, "a");
    let a = cuentas.datos().por_id("a").cloned().unwrap();
    assert_eq!(a.estado, Estado::Lista);
    assert_eq!(a.agotada_hasta, None);
    limpiar(&dir);
}

#[test]
fn cuentas_ronda_fija_no_rota() {
    let dir = temp("ronda-fija");
    let mut d = datos(&["a", "b"]);
    d.politica = Politica::Fija;
    d.cuentas[0].estado = Estado::Agotada;
    d.cuentas[0].agotada_hasta = Some(unix_secs() + 3600);
    let cuentas = nuevo_cuentas(&dir, d);
    let eventos = Mutex::new(vec![]);
    let emitir = |v: Value| eventos.lock().unwrap().push(v);

    let mut ronda = Ronda::nueva(&cuentas, &emitir, "director", None);
    let err = ronda.siguiente().unwrap_err();
    assert!(!err.ok);
    assert!(err.ayuda);
    limpiar(&dir);
}

#[test]
fn cuentas_reactivar_devuelve_nombres() {
    let dir = temp("reactivar-nombres");
    let mut d = datos(&["a", "b", "c"]);
    let ahora = unix_secs();
    d.cuentas[0].estado = Estado::Agotada;
    d.cuentas[0].agotada_hasta = Some(ahora - 1);
    d.cuentas[1].estado = Estado::Agotada;
    d.cuentas[1].agotada_hasta = Some(ahora + 3600);
    d.cuentas[2].estado = Estado::SinSesion;
    let cuentas = nuevo_cuentas(&dir, d);

    assert_eq!(cuentas.reactivar(ahora), vec![("a".to_string(), "a".to_string())]);
    assert_eq!(cuentas.datos().por_id("a").unwrap().estado, Estado::Lista);
    limpiar(&dir);
}

// ---------- 4) persistencia de cuentas.json ----------

#[test]
fn cuentas_cargar_sin_archivo() {
    let orq = temp("cargar-sin-archivo");
    let d = Cuentas::cargar(&orq).datos();

    assert_eq!(d.politica, Politica::Prioridad);
    assert_eq!(d.horas_reinicio, 5);
    assert_eq!(d.cuentas.len(), 1);
    let p = &d.cuentas[0];
    assert_eq!(p.id, "principal");
    assert_eq!(p.carpeta, "");
    assert!(p.activa);
    assert_eq!(p.estado, Estado::Lista);
    assert!(ruta_json(&orq).exists());
    limpiar(&orq);
}

#[test]
fn cuentas_cargar_ida_y_vuelta() {
    let orq = temp("cargar-ida-vuelta");
    let c1 = Cuentas::cargar(&orq);
    c1.mutar(|d| {
        let mut ana = cuenta("ana");
        ana.nombre = "Ana".into();
        ana.carpeta = r"C:\otra".into();
        ana.estado = Estado::Agotada;
        ana.agotada_hasta = Some(123);
        d.cuentas.push(ana);
        let u = UsoEvento {
            tokens_in: 10,
            tokens_out: 5,
            costo_usd: 0.25,
            por_modelo: vec![("sonnet".into(), 10, 5, 0.25)],
        };
        d.sumar_uso("ana", &u);
        d.politica = Politica::Repartir;
        d.asignacion.insert("director".into(), "ana".into());
    });

    let antes = c1.datos();
    let mut esperado = antes.clone();
    let carpeta = orq.join("memoria").join("cuentas").join("ana").to_string_lossy().into_owned();
    esperado.cuentas.iter_mut().find(|c| c.id == "ana").unwrap().carpeta = carpeta.clone();

    let despues = Cuentas::cargar(&orq).datos();
    assert_eq!(despues, esperado);
    assert_eq!(despues.por_id("ana").unwrap().carpeta, carpeta);
    limpiar(&orq);
}

#[test]
fn cuentas_cargar_json_roto() {
    for (nombre, contenido) in [("cargar-json-basura", "esto no es json"), ("cargar-json-vacio", "")] {
        let orq = temp(nombre);
        let ruta = ruta_json(&orq);
        std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        std::fs::write(&ruta, contenido).unwrap();

        let d = Cuentas::cargar(&orq).datos();
        assert_eq!(d.cuentas.len(), 1);
        assert_eq!(d.cuentas[0].id, "principal");

        // se reescribió un JSON válido
        let txt = std::fs::read_to_string(&ruta).unwrap();
        let v: Value = serde_json::from_str(&txt).unwrap();
        assert!(v["cuentas"].as_array().is_some_and(|a| !a.is_empty()));
        limpiar(&orq);
    }
}

#[test]
fn cuentas_json_solo_metadatos() {
    let orq = temp("json-metadatos");
    let c = Cuentas::cargar(&orq);
    c.mutar(|d| {
        let u = UsoEvento {
            tokens_in: 3,
            tokens_out: 4,
            costo_usd: 0.1,
            por_modelo: vec![("m".into(), 3, 4, 0.1)],
        };
        d.sumar_uso("principal", &u);
    });

    let txt = std::fs::read_to_string(ruta_json(&orq)).unwrap();
    let v: Value = serde_json::from_str(&txt).unwrap();
    let esperadas = [
        "id",
        "nombre",
        "carpeta",
        "email",
        "plan",
        "color",
        "activa",
        "estado",
        "agotada_hasta",
        "uso",
        "ventana",
        "ultima_vez",
    ];
    let mut esp: Vec<&str> = esperadas.to_vec();
    esp.sort_unstable();

    for cuenta in v["cuentas"].as_array().unwrap() {
        let obj = cuenta.as_object().unwrap();
        let mut claves: Vec<&str> = obj.keys().map(String::as_str).collect();
        claves.sort_unstable();
        assert_eq!(claves, esp);
        assert!(!claves.iter().any(|k| k.contains("token") || k.contains("credential")));
    }
    limpiar(&orq);
}

#[test]
fn cuentas_estados_y_politicas_serializan() {
    assert_eq!(serde_json::to_string(&Estado::Lista).unwrap(), "\"lista\"");
    assert_eq!(serde_json::to_string(&Estado::Agotada).unwrap(), "\"agotada\"");
    assert_eq!(serde_json::to_string(&Estado::SinSesion).unwrap(), "\"sin_sesion\"");
    assert_eq!(serde_json::to_string(&Estado::Error).unwrap(), "\"error\"");
    assert_eq!(serde_json::to_string(&Politica::Prioridad).unwrap(), "\"prioridad\"");
    assert_eq!(serde_json::to_string(&Politica::Fija).unwrap(), "\"fija\"");
    assert_eq!(serde_json::to_string(&Politica::Repartir).unwrap(), "\"repartir\"");
}

#[test]
fn cuentas_json_estado_desconocido() {
    let orq = temp("json-estado-raro");
    escribir(
        &ruta_json(&orq),
        json!({
            "politica": "prioridad",
            "horas_reinicio": 5,
            "asignacion": {},
            "cuentas": [{"id": "a", "nombre": "A", "estado": "rara"}]
        }),
    );

    let d = Cuentas::cargar(&orq).datos();
    assert!(!d.cuentas.is_empty());
    limpiar(&orq);
}

#[test]
fn cuentas_marcar_persiste() {
    let orq = temp("marcar-persiste");
    let c = Cuentas::cargar(&orq);
    assert!(c.marcar("principal", Estado::Agotada, Some(999)));
    assert!(!c.marcar("principal", Estado::Agotada, Some(999)));

    let c2 = Cuentas::cargar(&orq);
    let p = c2.datos().por_id("principal").cloned().unwrap();
    assert_eq!(p.estado, Estado::Agotada);
    assert_eq!(p.agotada_hasta, Some(999));
    limpiar(&orq);
}

#[test]
fn cuentas_sanear_ids_y_carpetas() {
    let orq = temp("sanear-ids");
    escribir(
        &ruta_json(&orq),
        json!({
            "politica": "prioridad",
            "horas_reinicio": 5,
            "asignacion": {},
            "cuentas": [
                {"id": "a", "nombre": "Primera"},
                {"id": "a", "nombre": "Segunda"},
                {"id": "../x", "nombre": "Mala"},
                {"id": "A B", "nombre": "Mala"},
                {"id": "", "nombre": "Mala"}
            ]
        }),
    );

    let d = Cuentas::cargar(&orq).datos();
    assert_eq!(d.cuentas.len(), 1);
    assert_eq!(d.cuentas[0].id, "a");
    assert_eq!(d.cuentas[0].nombre, "Primera");
    assert_eq!(d.cuentas[0].carpeta, "");
    limpiar(&orq);

    // lista vacía -> queda la cuenta principal
    let orq = temp("sanear-lista-vacia");
    escribir(&ruta_json(&orq), json!({"cuentas": []}));
    let d = Cuentas::cargar(&orq).datos();
    assert_eq!(d.cuentas.len(), 1);
    assert_eq!(d.cuentas[0].id, "principal");
    limpiar(&orq);
}

#[test]
fn cuentas_sanear_horas_de_reinicio() {
    let orq = temp("sanear-horas-bajas");
    escribir(&ruta_json(&orq), json!({"horas_reinicio": 0}));
    assert_eq!(Cuentas::cargar(&orq).datos().horas_reinicio, 1);
    limpiar(&orq);

    let orq = temp("sanear-horas-altas");
    escribir(&ruta_json(&orq), json!({"horas_reinicio": 9999}));
    assert_eq!(Cuentas::cargar(&orq).datos().horas_reinicio, 168);
    limpiar(&orq);
}

// ---------- 5) parseo de las líneas de la CLI ----------

#[test]
fn cuentas_parsear_rate_limit_event() {
    let l = parsear_linea(
        r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed_warning","resetsAt":1796412600,"utilization":0.93}}"#,
    );
    assert_eq!(l, vec![Linea::Cupo(Cupo { rechazado: false, utilizacion: Some(0.93), reinicia: Some(1_796_412_600) })]);

    let l = parsear_linea(
        r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected","resetsAt":1796412600,"utilization":0.93}}"#,
    );
    assert_eq!(l, vec![Linea::Cupo(Cupo { rechazado: true, utilizacion: Some(0.93), reinicia: Some(1_796_412_600) })]);

    let l = parsear_linea(r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed"}}"#);
    assert_eq!(l, vec![Linea::Cupo(Cupo { rechazado: false, utilizacion: None, reinicia: None })]);
}

#[test]
fn cuentas_parsear_result_con_uso() {
    let l = parsear_linea(
        r#"{"type":"result","result":"fin","usage":{"input_tokens":2,"cache_creation_input_tokens":33352,"cache_read_input_tokens":13488,"output_tokens":217},"total_cost_usd":0.00691398,"modelUsage":{"claude-haiku-5-5":{"inputTokens":2,"outputTokens":217,"cacheReadInputTokens":13488,"cacheCreationInputTokens":33352,"costUSD":0.00691398}}}"#,
    );
    assert_eq!(l.len(), 2);
    assert!(matches!(l.first(), Some(Linea::Final { .. })));
    match &l[1] {
        Linea::Uso(u) => {
            assert_eq!(u.tokens_in, 46_842);
            assert_eq!(u.tokens_out, 217);
            assert!((u.costo_usd - 0.00691398).abs() < 1e-9);
            assert_eq!(u.por_modelo.len(), 1);
            let (modelo, tin, tout, costo) = &u.por_modelo[0];
            assert_eq!(modelo, "claude-haiku-5-5");
            assert_eq!((*tin, *tout), (46_842, 217));
            assert!((*costo - 0.00691398).abs() < 1e-9);
        }
        otro => panic!("se esperaba Linea::Uso, llegó {otro:?}"),
    }
}

#[test]
fn cuentas_parsear_result_con_error_api() {
    let l = parsear_linea(
        r#"{"type":"result","is_error":true,"api_error":"no_credential","result":"Not logged in · Please run /login","usage":{"input_tokens":0,"cache_creation_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":0}}"#,
    );
    assert!(l.iter().any(|x| matches!(x, Linea::ErrorApi(e) if e == "no_credential")), "{l:?}");
}

#[test]
fn cuentas_parsear_result_sin_uso() {
    let l = parsear_linea(r#"{"type":"result","result":"fin","session_id":"s1"}"#);
    assert_eq!(l.len(), 1);
    assert!(matches!(l.first(), Some(Linea::Final { .. })));
    assert!(!l.iter().any(|x| matches!(x, Linea::Uso(_))));
}

#[test]
fn cuentas_parsear_result_correcto_no_es_limite() {
    // un resultado correcto puede mencionar «429»/«rate_limit» sin ser un límite
    let l = parsear_linea(
        r#"{"type":"result","result":"todo bien: 429 rate_limit","usage":{"input_tokens":1,"output_tokens":2}}"#,
    );
    assert!(matches!(l.first(), Some(Linea::Final { .. })));
    assert!(!l.iter().any(|x| matches!(x, Linea::Cupo(_) | Linea::ErrorApi(_))));
}

#[test]
fn el_ritmo_estima_turnos_y_se_reinicia_con_la_ventana() {
    let v = Ventana::con_lectura(None, 0.50, 100, 1);
    assert_eq!(v.turnos_restantes(), None, "una sola lectura no dice el ritmo");
    let v = Ventana::con_lectura(Some(v), 0.60, 100, 2);
    assert_eq!(v.turnos_restantes(), Some(4));
    let v = Ventana::con_lectura(Some(v), 0.05, 200, 3);
    assert_eq!((v.lecturas.len(), v.turnos_restantes()), (1, None));
}