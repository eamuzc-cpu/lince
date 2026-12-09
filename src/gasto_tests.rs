use super::*;
use std::path::PathBuf;
use std::sync::Arc;

fn casi(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "se esperaba {b}, llegó {a}");
}

fn cuenta(tokens_in: u64, tokens_out: u64, usd: f64) -> Cuenta {
    Cuenta { tokens_in, tokens_out, usd, ..Cuenta::default() }
}

fn presupuesto(tokens: u64, usd: f64) -> Presupuesto {
    Presupuesto { tokens, usd }
}

fn uso(tokens_in: u64, tokens_out: u64, costo_usd: f64) -> UsoEvento {
    UsoEvento { tokens_in, tokens_out, costo_usd, por_modelo: vec![] }
}

// ---------- 1. tokens_estimados ----------

#[test]
fn tokens_estimados_redondea_hacia_arriba() {
    assert_eq!(tokens_estimados(0), 0);
    assert_eq!(tokens_estimados(1), 1);
    assert_eq!(tokens_estimados(4), 1);
    assert_eq!(tokens_estimados(5), 2);
}

// ---------- 2. uso_estimado ----------

#[test]
fn uso_estimado_calcula_el_costo() {
    let p = Precio { entrada: 0.14, salida: 0.28 };
    // 400 caracteres de entrada = 100 tokens; 800 de salida = 200 tokens.
    let u = uso_estimado(400, 800, p);
    assert_eq!(u.tokens_in, 100);
    assert_eq!(u.tokens_out, 200);
    casi(u.costo_usd, (100.0 * p.entrada + 200.0 * p.salida) / 1e6);
    assert!(u.por_modelo.is_empty());
}

#[test]
fn uso_estimado_ignora_precios_negativos() {
    // Solo cuenta la salida válida: 1000 tokens * 0.28.
    let u = uso_estimado(4_000, 4_000, Precio { entrada: -5.0, salida: 0.28 });
    assert_eq!(u.tokens_in, 1_000);
    assert_eq!(u.tokens_out, 1_000);
    casi(u.costo_usd, 1_000.0 * 0.28 / 1e6);

    // Ambos negativos: costo 0, pero los tokens se informan.
    let u = uso_estimado(4_000, 4_000, Precio { entrada: -1.0, salida: -2.0 });
    assert_eq!(u.tokens_in, 1_000);
    assert_eq!(u.tokens_out, 1_000);
    assert_eq!(u.costo_usd, 0.0);
}

// ---------- 3. Cuenta::sumar ----------

#[test]
fn sumar_acumula_y_marca_estimado() {
    let mut c = Cuenta::default();
    c.sumar(&uso(10, 5, 0.25), false);
    assert_eq!(c.tokens_in, 10);
    assert_eq!(c.tokens_out, 5);
    casi(c.usd, 0.25);
    assert!(!c.estimado);

    c.sumar(&uso(3, 7, 0.5), true);
    assert_eq!(c.tokens_in, 13);
    assert_eq!(c.tokens_out, 12);
    casi(c.usd, 0.75);
    assert!(c.estimado);

    // Una vez estimado, sigue estimado aunque después no lo sea.
    c.sumar(&uso(1, 1, 0.0), false);
    assert_eq!(c.tokens_in, 14);
    assert_eq!(c.tokens_out, 13);
    assert!(c.estimado);
}

// ---------- 4. limite / fraccion / nivel ----------

#[test]
fn sin_presupuesto_no_hay_limite_ni_fraccion() {
    let c = cuenta(50, 50, 5.0);
    let d = presupuesto(0, 0.0);
    assert_eq!(c.limite(d), presupuesto(0, 0.0));
    assert_eq!(c.fraccion(d), None);
    assert_eq!(c.nivel(d), Nivel::Ok);
}

#[test]
fn nivel_por_tramos() {
    let d = presupuesto(100, 0.0);

    let c = cuenta(79, 0, 0.0);
    casi(c.fraccion(d).unwrap(), 0.79);
    assert_eq!(c.nivel(d), Nivel::Ok);

    let c = cuenta(80, 0, 0.0);
    casi(c.fraccion(d).unwrap(), 0.80);
    assert_eq!(c.nivel(d), Nivel::Aviso);

    let c = cuenta(100, 0, 0.0);
    casi(c.fraccion(d).unwrap(), 1.0);
    assert_eq!(c.nivel(d), Nivel::Agotado);
}

#[test]
fn manda_el_limite_mas_apretado_entre_tokens_y_usd() {
    let d = presupuesto(100, 1.0);

    // Tokens al 50 %, USD al 90 %: manda USD.
    let c = cuenta(50, 0, 0.9);
    casi(c.fraccion(d).unwrap(), 0.9);
    assert_eq!(c.nivel(d), Nivel::Aviso);

    // Tokens al 90 %, USD al 10 %: manda tokens.
    let c = cuenta(90, 0, 0.1);
    casi(c.fraccion(d).unwrap(), 0.9);
    assert_eq!(c.nivel(d), Nivel::Aviso);
}

#[test]
fn propio_reemplaza_al_defecto() {
    let d = presupuesto(1_000, 10.0);

    let c = Cuenta { propio: Some(presupuesto(100, 1.0)), ..cuenta(90, 0, 0.5) };
    assert_eq!(c.limite(d), presupuesto(100, 1.0));
    casi(c.fraccion(d).unwrap(), 0.9);
    assert_eq!(c.nivel(d), Nivel::Aviso);
}

#[test]
fn propio_cero_es_sin_limite() {
    let d = presupuesto(100, 1.0);

    let c = Cuenta { propio: Some(presupuesto(0, 0.0)), ..cuenta(10_000, 0, 999.0) };
    assert_eq!(c.limite(d), presupuesto(0, 0.0));
    assert_eq!(c.fraccion(d), None);
    assert_eq!(c.nivel(d), Nivel::Ok);
}

#[test]
fn ampliado_suma_cincuenta_por_ciento_del_base() {
    let d = presupuesto(1_000, 2.0);

    let c = Cuenta { ampliado: 1, ..Cuenta::default() };
    assert_eq!(c.limite(d), presupuesto(1_500, 3.0));
    casi(c.limite(d).usd, 3.0);

    let c = Cuenta { ampliado: 2, ..Cuenta::default() };
    assert_eq!(c.limite(d), presupuesto(2_000, 4.0));
    casi(c.limite(d).usd, 4.0);

    // La fracción usa el límite ampliado: 1 200 de 1 500 = 80 %.
    let c = Cuenta { ampliado: 1, ..cuenta(1_200, 0, 0.0) };
    casi(c.fraccion(d).unwrap(), 0.8);
    assert_eq!(c.nivel(d), Nivel::Aviso);
}

// ---------- 5. historial migrado e informe ----------

const DIA: u64 = 86_400;
/// 2027-01-15 00:00 UTC: la fecha local usada en la migración de `cuentas.json`.
const ENEROS_2027: i64 = 1_799_971_200;

/// Mediodía UTC del día `d` (días desde epoch).
fn mediodia_utc(d: u64) -> u64 {
    d * DIA + 12 * 3_600
}

fn apunte(ts: u64, sesion: &str, agente: &str, tin: u64, tout: u64, usd: f64, estimado: bool) -> String {
    format!(
        r#"{{"ts":{ts},"sesion":"{sesion}","agente":"{agente}","tokens_in":{tin},"tokens_out":{tout},"usd":{usd},"estimado":{estimado}}}"#
    )
}

fn temp(nombre: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    std::env::temp_dir().join(format!("lince-gasto-{nombre}-{}-{nanos}-{n}", std::process::id()))
}

fn abrir(dir: &std::path::Path) -> Arc<Db> {
    std::fs::create_dir_all(dir).unwrap();
    Db::abrir(&dir.join("lince.db")).unwrap()
}

/// Escribe `memoria/gasto.jsonl` con una línea por elemento.
fn escribir_gasto(dir: &std::path::Path, lineas: &[String]) {
    let memoria = dir.join("memoria");
    std::fs::create_dir_all(&memoria).unwrap();
    std::fs::write(memoria.join("gasto.jsonl"), lineas.join("\n")).unwrap();
}

fn limpiar(dir: &std::path::Path) {
    for _ in 0..5 {
        if std::fs::remove_dir_all(dir).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

#[test]
fn informe_separa_hoy_y_semana_y_suma_por_agente_y_sesion() {
    let hoy = 20_000u64;
    // 12:00 UTC en el día local `hoy`; el usuario está en UTC-3.
    let ahora = mediodia_utc(hoy);
    let desfase = -3 * 3_600;

    let a = apunte(mediodia_utc(hoy) + 3 * 3_600, "s1", "a", 1, 2, 0.5, true);
    let b = apunte(mediodia_utc(hoy) + 8 * 3_600, "s1", "b", 10, 20, 1.0, false);
    // 02:00 UTC del día de hoy: con desfase -3 h es ayer.
    let c = apunte(hoy * DIA + 2 * 3_600, "s2", "a", 100, 200, 2.0, false);
    // Hace 6 días: entra en la semana.
    let d = apunte(mediodia_utc(hoy - 6), "s3", "c", 1_000, 2_000, 3.0, false);
    // Hace 7 días: ya no entra.
    let e = apunte(mediodia_utc(hoy - 7), "s4", "d", 10_000, 20_000, 4.0, false);

    let basura = [
        String::new(),
        "no es json".into(),
        r#"{"ts":"malo","sesion":"s1","agente":"a","tokens_in":1,"tokens_out":2,"usd":0.5}"#.into(),
        r#"{"ts":1,"sesion":"s1","agente":"a"}"#.into(),
        "[1,2,3]".into(),
    ];
    let lineas: Vec<String> = [a, b, c, d, e].into_iter().chain(basura).collect();

    let dir = temp("informe-hoy-semana");
    escribir_gasto(&dir, &lineas);
    let db = abrir(&dir);
    migrar_historico(&db, &dir, &cuentas::Datos::default());
    let r = informe(&db, ahora, desfase).unwrap();

    // Hoy: solo A y B.
    assert_eq!(r.hoy.total.llamadas, 2);
    assert_eq!(r.hoy.total.tokens, 3 + 30);
    casi(r.hoy.total.usd, 1.5);
    assert!(r.hoy.total.estimado);

    assert_eq!(r.hoy.por_agente.len(), 2);
    let ag = &r.hoy.por_agente["a"];
    assert_eq!((ag.llamadas, ag.tokens), (1, 3));
    casi(ag.usd, 0.5);
    assert!(ag.estimado);
    let ag = &r.hoy.por_agente["b"];
    assert_eq!((ag.llamadas, ag.tokens), (1, 30));
    casi(ag.usd, 1.0);
    assert!(!ag.estimado);

    assert_eq!(r.hoy.por_sesion.len(), 1);
    let se = &r.hoy.por_sesion["s1"];
    assert_eq!((se.llamadas, se.tokens), (2, 33));
    casi(se.usd, 1.5);

    // Semana: A, B, C y D (no E).
    assert_eq!(r.semana.total.llamadas, 4);
    assert_eq!(r.semana.total.tokens, 33 + 300 + 3_000);
    casi(r.semana.total.usd, 1.5 + 2.0 + 3.0);
    assert!(r.semana.total.estimado);

    assert_eq!(r.semana.por_agente.len(), 3);
    let ag = &r.semana.por_agente["a"];
    assert_eq!((ag.llamadas, ag.tokens), (2, 303));
    casi(ag.usd, 2.5);
    assert!(ag.estimado);
    let ag = &r.semana.por_agente["c"];
    assert_eq!((ag.llamadas, ag.tokens), (1, 3_000));
    casi(ag.usd, 3.0);
    assert!(!r.semana.por_agente.contains_key("d"));

    assert_eq!(r.semana.por_sesion.len(), 3);
    let se = &r.semana.por_sesion["s2"];
    assert_eq!((se.llamadas, se.tokens), (1, 300));
    casi(se.usd, 2.0);
    assert_eq!(r.semana.por_sesion["s3"].tokens, 3_000);
    assert!(!r.semana.por_sesion.contains_key("s4"));

    drop(db);
    limpiar(&dir);
}

#[test]
fn informe_respeta_el_desfase_para_hoy() {
    let hoy = 20_000u64;
    // 01:00 UTC del día `hoy`: en UTC-3 todavía es ayer; en UTC+0 es hoy.
    let ts = hoy * DIA + 3_600;
    let linea = apunte(ts, "s1", "a", 5, 5, 0.1, false);
    let ahora = mediodia_utc(hoy);

    let dir = temp("informe-desfase");
    escribir_gasto(&dir, std::slice::from_ref(&linea));
    let db = abrir(&dir);
    migrar_historico(&db, &dir, &cuentas::Datos::default());

    let r = informe(&db, ahora, -3 * 3_600).unwrap();
    assert_eq!(r.hoy.total.llamadas, 0);
    assert_eq!(r.semana.total.llamadas, 1);

    let r = informe(&db, ahora, 0).unwrap();
    assert_eq!(r.hoy.total.llamadas, 1);
    assert_eq!(r.hoy.total.tokens, 10);

    drop(db);
    limpiar(&dir);
}

#[test]
fn inicio_de_dia_respeta_el_desfase_y_la_pagina_hacia_atras() {
    // 01:00 UTC del día 20 000.
    let ahora = 20_000 * DIA + 3_600;

    assert_eq!(inicio_de_dia(ahora, 0, 0), (20_000 * DIA) as i64);
    // En UTC-3 todavía es el día anterior: su medianoche local son las 03:00 UTC.
    let dia_anterior = (20_000 * DIA) as i64 - DIA as i64 + 3 * 3_600;
    assert_eq!(inicio_de_dia(ahora, -3 * 3_600, 0), dia_anterior);
    assert_eq!(inicio_de_dia(ahora, -3 * 3_600, 1), dia_anterior - DIA as i64);
    // 22:00 UTC del día 20 000 con UTC+2 ya es la medianoche del día siguiente local.
    let noche = 20_000 * DIA + 22 * 3_600;
    assert_eq!(inicio_de_dia(noche, 2 * 3_600, 0), (20_001 * DIA) as i64 - 2 * 3_600);
}

#[test]
fn migrar_dos_veces_no_duplica() {
    let hoy = 20_000u64;
    let ahora = mediodia_utc(hoy);
    let lineas = vec![
        apunte(mediodia_utc(hoy), "s1", "a", 1, 1, 0.1, false),
        apunte(mediodia_utc(hoy - 1), "s2", "b", 2, 2, 0.2, false),
    ];

    let dir = temp("migrar-dos-veces");
    escribir_gasto(&dir, &lineas);
    let db = abrir(&dir);
    migrar_historico(&db, &dir, &cuentas::Datos::default());
    migrar_historico(&db, &dir, &cuentas::Datos::default());

    let r = informe(&db, ahora, 0).unwrap();
    assert_eq!(r.total.total.llamadas, 2);
    assert_eq!(r.total.total.tokens, 6);
    casi(r.total.total.usd, 0.3);
    // Los apuntes por agente no son filas de cuenta.
    assert!(uso_por_cuenta(&db, ahora, 0).is_empty());

    // Tras reabrir la base, la marca de migración sigue: tampoco duplica.
    drop(db);
    let db = Db::abrir(&dir.join("lince.db")).unwrap();
    migrar_historico(&db, &dir, &cuentas::Datos::default());
    let r = informe(&db, ahora, 0).unwrap();
    assert_eq!(r.total.total.llamadas, 2);
    assert_eq!(r.total.total.tokens, 6);

    drop(db);
    limpiar(&dir);
}

fn dia(turnos: u64, tokens_in: u64, tokens_out: u64) -> cuentas::UsoDia {
    cuentas::UsoDia { turnos, tokens_in, tokens_out }
}

fn datos_con_dias() -> cuentas::Datos {
    let mut d = cuentas::Datos::default();
    let mut ana = cuentas::Cuenta::nueva("ana", "Ana", "", "#E59A38");
    ana.uso.por_dia.insert("2027-01-15".into(), dia(2, 10, 5));
    ana.uso.por_dia.insert("2027-01-14".into(), dia(3, 30, 3));
    ana.uso.por_dia.insert("2027-01-10".into(), dia(4, 40, 0));
    ana.uso.por_dia.insert("2027-01-09".into(), dia(5, 50, 0));
    ana.uso.por_dia.insert("2027-01-08".into(), dia(6, 60, 0));
    d.cuentas.push(ana);
    d
}

#[test]
fn migrar_importa_los_por_dia_de_las_cuentas() {
    let desfase = cuentas::offset_local_s();
    // Epoch de la fila del 15 a mediodía local; un minuto después, `ahora`.
    let fila_hoy = ENEROS_2027 + 43_200 - desfase;
    let ahora = u64::try_from(fila_hoy + 60).unwrap();

    let dir = temp("migrar-cuentas");
    let db = abrir(&dir);
    migrar_historico(&db, &dir, &datos_con_dias());

    // Son filas de cuenta (agente nulo): no entran en el informe por agente.
    let r = informe(&db, ahora, desfase).unwrap();
    assert_eq!(r.total.total.llamadas, 0);
    assert_eq!(r.total.total.tokens, 0);
    assert!(r.hoy.por_agente.is_empty());
    assert!(r.total.por_sesion.is_empty());

    // Pero sí en el desglose por cuenta.
    let u = uso_por_cuenta(&db, ahora, desfase);
    let ana = &u["ana"];
    assert_eq!(ana["hoy"]["turnos"], json!(2));
    assert_eq!(ana["hoy"]["tokens_in"], json!(10));
    assert_eq!(ana["hoy"]["tokens_out"], json!(5));
    assert_eq!(ana["semana"]["turnos"], json!(2 + 3 + 4 + 5));
    assert_eq!(ana["semana"]["tokens_in"], json!(10 + 30 + 40 + 50));
    assert_eq!(ana["mes"]["turnos"], json!(20));
    assert_eq!(ana["total"]["turnos"], json!(20));
    assert_eq!(ana["total"]["tokens_in"], json!(190));
    assert_eq!(ana["total"]["tokens_out"], json!(8));

    // Y la migración de cuentas tampoco se repite.
    migrar_historico(&db, &dir, &datos_con_dias());
    let u = uso_por_cuenta(&db, ahora, desfase);
    assert_eq!(u["ana"]["total"]["turnos"], json!(20));

    drop(db);
    limpiar(&dir);
}

#[test]
fn el_tope_por_tarea_toma_el_limite_mas_apretado() {
    let t = TopeTarea { tokens: 1000, turnos: 4, minutos: 10 };
    assert_eq!(t.fraccion(500, 1, 60), Some(0.5));
    assert_eq!(t.fraccion(100, 4, 60), Some(1.0));
    assert_eq!(t.fraccion(0, 0, 900), Some(1.5));
    assert_eq!(TopeTarea::default().fraccion(9_999, 99, 9_999), None);
}