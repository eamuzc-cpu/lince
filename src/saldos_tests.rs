use super::*;

// ---------- referencias ----------
// 2026-12-04 00:00:00 UTC = 1796342400. Santiago en diciembre es UTC-3.
const AHORA: u64 = 1_796_403_300; // 2026-12-04 16:55 UTC = 13:55 local
const OFFSET: i64 = -10_800;

fn cerca(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn ventana(id: &str, usado: f64, reinicia: Option<u64>) -> VentanaSaldo {
    let mut w = VentanaSaldo::nueva(id, usado, format!("etiqueta {id}"));
    w.reinicia = reinicia;
    w
}

fn saldo(
    proveedor: Proveedor,
    estado: EstadoSaldo,
    ventanas: Vec<VentanaSaldo>,
    dinero: Option<Dinero>,
    disponible: bool,
) -> Saldo {
    Saldo {
        cuenta_id: "c".into(),
        proveedor,
        nombre: "C".into(),
        ventanas,
        saldo_monetario: dinero,
        estado,
        motivo: None,
        actualizado: None,
        disponible,
    }
}

// ---------- 1) parsear_usage_claude ----------

const USAGE_CLAUDE: &str = r#"You are currently using your subscription to power your Claude Code usage

Current session: 16% used · resets Dec 4, 6:49pm (America/Santiago)
Current week (all models): 16% used · resets Dec 10, 9:59am (America/Santiago)

What's contributing to your usage?
Approximate · sessions on this machine only · shares overlap

Last 24h · 1989 requests · 35 sessions
  89%  Start fresh when you switch tasks · run /clear
  Top skills: /rust-skills 4%, /emil-design-eng 3%
"#;

#[test]
fn usage_claude_dos_ventanas() {
    let v = parsear_usage_claude(USAGE_CLAUDE, AHORA, OFFSET);
    assert_eq!(v.len(), 2);
    assert_eq!(v[0].id, "5h");
    assert_eq!(v[0].etiqueta, "Sesión 5 h");
    assert!(cerca(v[0].usado, 0.16));
    assert_eq!(v[0].reinicia, Some(1_796_420_940)); // 4 dic 21:49 UTC
    assert_eq!(v[0].nivel, Nivel::Cian);
    assert!(v[0].reinicia_texto.as_deref().unwrap().contains("America/Santiago"));
    assert_eq!(v[1].id, "semana");
    assert_eq!(v[1].etiqueta, "Semana");
    assert!(cerca(v[1].usado, 0.16));
    assert_eq!(v[1].reinicia, Some(1_796_907_540)); // 10 dic 12:59 UTC
    assert!(v[1].reinicia_texto.as_deref().unwrap().contains("America/Santiago"));
}

#[test]
fn usage_claude_semana_por_modelo() {
    let texto = format!(
        "{USAGE_CLAUDE}\nCurrent week (Sonnet): 3% used · resets Dec 10, 10am (America/Santiago)\n"
    );
    let v = parsear_usage_claude(&texto, AHORA, OFFSET);
    assert_eq!(v.len(), 3);
    assert_eq!(v[2].id, "semana-sonnet");
    assert_eq!(v[2].etiqueta, "Semana · Sonnet");
    assert!(cerca(v[2].usado, 0.03));
    assert_eq!(v[2].reinicia, Some(1_796_907_600)); // 10 dic 13:00 UTC
}

#[test]
fn usage_claude_sin_reinicio() {
    let v = parsear_usage_claude("Current session: 0% used", AHORA, OFFSET);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].usado, 0.0);
    assert_eq!(v[0].reinicia, None);
    assert_eq!(v[0].reinicia_texto, None);
}

#[test]
fn usage_claude_sin_sesion_es_vacio() {
    assert!(parsear_usage_claude("Not logged in · Please run /login", AHORA, OFFSET).is_empty());
}

#[test]
fn usage_claude_cien_por_ciento() {
    let v = parsear_usage_claude("Current session: 100% used", AHORA, OFFSET);
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].usado, 1.0);
    assert_eq!(v[0].nivel, Nivel::Berm);
}

// ---------- 2) fecha_reinicio ----------

#[test]
fn fecha_reinicio_casos() {
    assert_eq!(fecha_reinicio("Dec 10, 10am (America/Santiago)", AHORA, OFFSET), Some(1_796_907_600));
    assert_eq!(fecha_reinicio("Dec 10", AHORA, OFFSET), Some(1_796_871_600)); // medianoche local
    assert_eq!(fecha_reinicio("6:50pm", AHORA, OFFSET), Some(1_796_421_000)); // hoy 18:50 local
    assert_eq!(fecha_reinicio("Jan 2, 3pm", AHORA, OFFSET), Some(1_798_912_800)); // 2027
    assert_eq!(fecha_reinicio("pronto", AHORA, OFFSET), None);
    assert_eq!(fecha_reinicio("Dec 99", AHORA, OFFSET), None);
}

// ---------- 3) iso_a_epoch ----------

#[test]
fn iso_a_epoch_casos() {
    assert_eq!(iso_a_epoch("2026-12-04T00:00:00Z"), Some(1_796_342_400));
    assert_eq!(iso_a_epoch("2026-12-04T00:00:00.123Z"), Some(1_796_342_400));
    assert_eq!(iso_a_epoch("1970-01-01T00:00:00Z"), None);
    assert_eq!(iso_a_epoch("2026-12-04T00:00:00"), None);
    assert_eq!(iso_a_epoch("hola"), None);
    assert_eq!(iso_a_epoch(""), None);
}

// ---------- 4) parsear_agy ----------

const AGY: &str = r#"{"conversation_id":"","status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.4549735188484192,"reset_time":"2026-12-08T12:20:50Z"},{"id":"gemini-5h","name":"Five Hour Limit Remaining","window":"5h","remaining_fraction":0.9977437853813171,"reset_time":"2026-12-04T22:41:41Z"}]},{"name":"Claude and GPT models","buckets":[{"id":"3p-weekly","window":"weekly","remaining_fraction":1,"reset_time":"1970-01-01T00:00:00Z"},{"id":"3p-5h","window":"5h","remaining_fraction":1,"reset_time":"1970-01-01T00:00:00Z"}]}]}}}"#;

#[test]
fn agy_cuatro_ventanas() {
    let texto = format!("algo de ruido antes del json\n{AGY}\n");
    let v = parsear_agy(&texto).expect("json válido");
    assert_eq!(v.len(), 4);

    let g = v.iter().find(|w| w.id == "gemini-weekly").unwrap();
    assert!(cerca(g.usado, 1.0 - 0.4549735188484192));
    assert_eq!(g.etiqueta, "Semana · Gemini");
    assert_eq!(g.grupo.as_deref(), Some("Gemini Models"));
    assert_eq!(g.reinicia, iso_a_epoch("2026-12-08T12:20:50Z"));

    let h = v.iter().find(|w| w.id == "gemini-5h").unwrap();
    assert!(cerca(h.usado, 1.0 - 0.9977437853813171));
    assert_eq!(h.etiqueta, "5 h · Gemini");
    assert_eq!(h.reinicia, iso_a_epoch("2026-12-04T22:41:41Z"));

    for id in ["3p-weekly", "3p-5h"] {
        let p = v.iter().find(|w| w.id == id).unwrap();
        assert_eq!(p.usado, 0.0);
        assert_eq!(p.reinicia, None);
        assert_eq!(p.grupo.as_deref(), Some("Claude and GPT models"));
    }
    let p = v.iter().find(|w| w.id == "3p-weekly").unwrap();
    assert_eq!(p.etiqueta, "Semana · Claude and GPT");
}

#[test]
fn agy_errores() {
    assert!(parsear_agy("no hay json por acá").is_err());
    assert!(parsear_agy(r#"{"command":{"data":{}}}"#).is_err());
    assert!(parsear_agy(r#"{"command":{"data":{"groups":[]}}}"#).is_err());
}

// ---------- 5) parsear_balance ----------

const BALANCE: &str = r#"{"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"10.00","granted_balance":"0.00","topped_up_balance":"10.00"},{"currency":"USD","total_balance":"4.50","granted_balance":"0","topped_up_balance":"4.50"}]}"#;

#[test]
fn balance_prefiere_usd() {
    let b = parsear_balance(BALANCE).expect("json válido");
    assert!(b.disponible);
    assert_eq!(b.moneda, "USD");
    assert!(cerca(b.monto, 4.5));
}

#[test]
fn balance_solo_cny() {
    let b = parsear_balance(
        r#"{"is_available":true,"balance_infos":[{"currency":"CNY","total_balance":"10.00"}]}"#,
    )
    .expect("json válido");
    assert_eq!(b.moneda, "CNY");
    assert!(cerca(b.monto, 10.0));
}

#[test]
fn balance_no_disponible_se_respeta() {
    let b = parsear_balance(
        r#"{"is_available":false,"balance_infos":[{"currency":"USD","total_balance":"4.50"}]}"#,
    )
    .expect("json válido");
    assert!(!b.disponible);
}

#[test]
fn balance_errores() {
    assert!(parsear_balance(r#"{"is_available":true,"balance_infos":[]}"#).is_err());
    assert!(
        parsear_balance(r#"{"is_available":true,"balance_infos":[{"currency":"USD","total_balance":"x"}]}"#)
            .is_err()
    );
    assert!(parsear_balance("{roto").is_err());
}

// ---------- 6) nivel ----------

#[test]
fn nivel_por_tramos() {
    assert_eq!(nivel(0.0), Nivel::Cian);
    assert_eq!(nivel(0.599), Nivel::Cian);
    assert_eq!(nivel(0.60), Nivel::Ambar);
    assert_eq!(nivel(0.849), Nivel::Ambar);
    assert_eq!(nivel(0.85), Nivel::Berm);
    assert_eq!(nivel(1.0), Nivel::Berm);
}

// ---------- 7) referencia y uso de DeepSeek ----------

#[test]
fn referencia_deepseek_respeta_la_del_usuario() {
    assert_eq!(referencia_deepseek(Some(20.0), 5.0, 3.0), 20.0);
    assert_eq!(referencia_deepseek(Some(0.0), 5.0, 3.0), 5.0);
    assert_eq!(referencia_deepseek(Some(-1.0), 5.0, 3.0), 5.0);
    assert_eq!(referencia_deepseek(None, 5.0, 3.0), 5.0);
    assert_eq!(referencia_deepseek(None, 2.0, 7.0), 7.0);
}

#[test]
fn usado_deepseek_casos() {
    assert!(cerca(usado_deepseek(5.0, 20.0), 0.75));
    assert_eq!(usado_deepseek(30.0, 20.0), 0.0);
    assert_eq!(usado_deepseek(0.0, 20.0), 1.0);
    assert_eq!(usado_deepseek(0.0, 0.0), 1.0);
}

// ---------- 8) la llave no se filtra ----------

#[test]
fn llave_no_aparece_en_debug() {
    let llave = Llave::nueva("sk-secreto-123").expect("llave válida");
    assert_eq!(llave.secreto(), "sk-secreto-123");
    assert!(!format!("{llave:?}").contains("secreto"));
    assert!(!format!("{llave:#?}").contains("secreto"));
    let opcion = Some(llave.clone());
    assert!(!format!("{opcion:?}").contains("secreto"));
    assert!(!format!("{opcion:#?}").contains("secreto"));
}

#[test]
fn llave_valida_y_recorta() {
    assert_eq!(Llave::nueva("  sk-abc  ").unwrap().secreto(), "sk-abc");
    assert!(Llave::nueva("").is_none());
    assert!(Llave::nueva("  ").is_none());
    assert!(Llave::nueva("con espacio").is_none());
    assert!(Llave::nueva("sk-abc\ndef").is_none());
}

#[test]
fn serializar_no_filtra_la_llave() {
    let s = saldo(
        Proveedor::Deepseek,
        EstadoSaldo::Ok,
        vec![VentanaSaldo::nueva("saldo", 0.5, "Saldo")],
        Some(Dinero { moneda: "USD".into(), monto: 4.5 }),
        true,
    );
    let txt = serde_json::to_string(&s).expect("saldo serializable");
    assert!(!txt.contains("secreto"));
    assert!(!txt.contains("\"key\""));
    assert!(!txt.contains("\"llave\""));

    let c = CuentaApi {
        id: "deepseek".into(),
        nombre: "DeepSeek".into(),
        proveedor: Proveedor::Deepseek,
        fuente: "dpapi".into(),
        referencia: None,
        max_visto: 0.0,
    };
    let txt = serde_json::to_string(&c).expect("cuenta serializable");
    assert!(!txt.contains("secreto"));
    assert!(!txt.contains("\"key\""));
    assert!(!txt.contains("\"llave\""));
}

// ---------- 9) llave_de_auth ----------

#[test]
fn llave_de_auth_solo_deepseek() {
    let l = llave_de_auth(r#"{"deepseek":{"type":"api","key":"sk-x"}}"#).expect("llave de deepseek");
    assert_eq!(l.secreto(), "sk-x");

    assert!(llave_de_auth(r#"{"opencode":{"type":"api","key":"sk-x"}}"#).is_none());
    assert!(llave_de_auth(r#"{"deepseek":{"type":"oauth","key":"sk-x"}}"#).is_none());
    assert!(llave_de_auth("{roto").is_none());
}

// ---------- 10) cruza_umbral ----------

#[test]
fn cruza_umbral_justo_en_el_limite() {
    let abajo = ventana("a", 0.97, None);
    assert!(cruza_umbral([&abajo], 98, AHORA).is_none());
    let justo = ventana("b", 0.98, None);
    assert_eq!(cruza_umbral([&justo], 98, AHORA).map(|w| w.id.as_str()), Some("b"));
}

#[test]
fn cruza_umbral_ignora_vencidas_y_cuenta_sin_reinicio() {
    let vencida = ventana("vencida", 1.0, Some(AHORA));
    let pasada = ventana("pasada", 1.0, Some(AHORA - 1));
    assert!(cruza_umbral([&vencida, &pasada], 98, AHORA).is_none());

    let sin_hora = ventana("sin-hora", 0.99, None);
    assert_eq!(cruza_umbral([&sin_hora], 98, AHORA).map(|w| w.id.as_str()), Some("sin-hora"));
}

#[test]
fn cruza_umbral_devuelve_la_que_reinicia_mas_tarde() {
    let sin_hora = ventana("sin-hora", 0.99, None);
    let cerca = ventana("cerca", 0.99, Some(AHORA + 50));
    let lejos = ventana("lejos", 0.99, Some(AHORA + 100));
    let v = [&sin_hora, &cerca, &lejos];
    assert_eq!(cruza_umbral(v, 98, AHORA).map(|w| w.id.as_str()), Some("lejos"));
}

// ---------- 11) sin_cuota ----------

#[test]
fn sin_cuota_deepseek() {
    let a = AjustesSaldos::default();

    let no_disponible = saldo(
        Proveedor::Deepseek,
        EstadoSaldo::Ok,
        vec![],
        Some(Dinero { moneda: "USD".into(), monto: 10.0 }),
        false,
    );
    assert!(sin_cuota(&no_disponible, &a, false, AHORA).is_some());

    let bajo = saldo(
        Proveedor::Deepseek,
        EstadoSaldo::Ok,
        vec![],
        Some(Dinero { moneda: "USD".into(), monto: 0.05 }),
        true,
    );
    assert!(sin_cuota(&bajo, &a, false, AHORA).is_some());

    let holgado = saldo(
        Proveedor::Deepseek,
        EstadoSaldo::Ok,
        vec![],
        Some(Dinero { moneda: "USD".into(), monto: 5.0 }),
        true,
    );
    assert!(sin_cuota(&holgado, &a, false, AHORA).is_none());

    let viejo = saldo(
        Proveedor::Deepseek,
        EstadoSaldo::Viejo,
        vec![],
        Some(Dinero { moneda: "USD".into(), monto: 0.0 }),
        false,
    );
    assert!(sin_cuota(&viejo, &a, false, AHORA).is_none());
}

#[test]
fn sin_cuota_gemini_segun_grupo() {
    let a = AjustesSaldos::default();
    let g = saldo(
        Proveedor::Gemini,
        EstadoSaldo::Ok,
        vec![ventana("gemini-5h", 0.99, None)],
        None,
        true,
    );
    assert!(sin_cuota(&g, &a, false, AHORA).is_some());
    assert!(sin_cuota(&g, &a, true, AHORA).is_none());
}

#[test]
fn sin_cuota_claude_nunca() {
    let a = AjustesSaldos::default();
    let c = saldo(
        Proveedor::Claude,
        EstadoSaldo::Ok,
        vec![ventana("5h", 1.0, None)],
        None,
        true,
    );
    assert!(sin_cuota(&c, &a, false, AHORA).is_none());
}

// ---------- 12) aplicar ----------

fn bien(usado: f64) -> Lectura {
    Lectura::Bien { ventanas: vec![ventana("5h", usado, None)], dinero: None, disponible: true }
}

#[test]
fn aplicar_bien_y_luego_fallo_conserva_datos() {
    let mut s = Saldo::vacio(Proveedor::Claude, "principal", "Principal");

    aplicar(&mut s, bien(0.2), 100);
    assert_eq!(s.estado, EstadoSaldo::Ok);
    assert_eq!(s.actualizado, Some(100));
    assert_eq!(s.motivo, None);
    assert_eq!(s.ventanas.len(), 1);

    aplicar(&mut s, Lectura::Fallo("se cayó".into()), 200);
    assert_eq!(s.estado, EstadoSaldo::Viejo);
    assert_eq!(s.ventanas.len(), 1, "un fallo conserva las ventanas anteriores");
    assert_eq!(s.actualizado, Some(100));
    assert_eq!(s.motivo.as_deref(), Some("se cayó"));
}

#[test]
fn aplicar_fallo_sin_dato_previo_es_error() {
    let mut s = Saldo::vacio(Proveedor::Claude, "principal", "Principal");
    assert_eq!(s.actualizado, None);
    aplicar(&mut s, Lectura::Fallo("nunca hubo dato".into()), 100);
    assert_eq!(s.estado, EstadoSaldo::Error);
    assert!(s.ventanas.is_empty());
}

#[test]
fn aplicar_sin_sesion_limpia_ventanas() {
    let mut s = Saldo::vacio(Proveedor::Claude, "principal", "Principal");
    aplicar(&mut s, bien(0.2), 100);
    assert!(!s.ventanas.is_empty());

    aplicar(&mut s, Lectura::SinSesion("sin sesión".into()), 200);
    assert_eq!(s.estado, EstadoSaldo::SinSesion);
    assert!(s.ventanas.is_empty());
    assert_eq!(s.actualizado, None);
    assert_eq!(s.motivo.as_deref(), Some("sin sesión"));
}

// ---------- 13) pendientes / debounce / intervalos ----------

fn temporales() -> (std::path::PathBuf, std::path::PathBuf) {
    let panel = std::env::temp_dir();
    let pid = std::process::id();
    (
        panel.join(format!("lince-saldos-raiz-inexistente-{pid}")),
        panel.join(format!("lince-saldos-home-inexistente-{pid}")),
    )
}

fn lanzar(
    est: &SaldosEstado,
    datos: &Datos,
    raiz: &Path,
    home: &Path,
    ahora: u64,
) -> Vec<(Proveedor, String)> {
    est.pendientes(datos, raiz, home, ahora).0.into_iter().map(|(clave, _)| clave).collect()
}

fn anotar_todo(est: &SaldosEstado, claves: &[(Proveedor, String)], ahora: u64) {
    for clave in claves {
        est.anotar(
            clave,
            Lectura::Bien { ventanas: vec![ventana("5h", 0.1, None)], dinero: None, disponible: true },
            ahora,
        );
    }
}

fn claves_base() -> Vec<(Proveedor, String)> {
    vec![
        (Proveedor::Claude, "principal".into()),
        (Proveedor::Gemini, "agy".into()),
        (Proveedor::Deepseek, "deepseek".into()),
    ]
}

/// Deja el estado justo después de que el debounce de Claude lanzó su consulta.
fn hasta_debounce() -> (SaldosEstado, Datos, std::path::PathBuf, std::path::PathBuf) {
    let (raiz, home) = temporales();
    assert!(!raiz.exists() && !home.exists());
    let est = SaldosEstado::default();
    let datos = Datos::default();

    let primera = lanzar(&est, &datos, &raiz, &home, AHORA);
    assert_eq!(primera, claves_base());
    assert!(lanzar(&est, &datos, &raiz, &home, AHORA).is_empty(), "en curso");
    anotar_todo(&est, &primera, AHORA);

    assert!(lanzar(&est, &datos, &raiz, &home, AHORA + 100).is_empty());

    est.tocar(Proveedor::Claude, Some("principal"));
    assert!(lanzar(&est, &datos, &raiz, &home, AHORA + 10).is_empty(), "debounce de 30 s");
    let del_debounce = lanzar(&est, &datos, &raiz, &home, AHORA + 30);
    assert_eq!(del_debounce, vec![(Proveedor::Claude, "principal".to_string())]);
    anotar_todo(&est, &del_debounce, AHORA + 30);

    (est, datos, raiz, home)
}

#[test]
fn pendientes_respeta_el_debounce() {
    let _ = hasta_debounce();
}

#[test]
fn pendientes_cinco_minutos_desde_la_ultima_consulta() {
    let (est, datos, raiz, home) = hasta_debounce();
    // Claude volvió a consultarse a los 30 s, así que sus 5 min vencen a los 330 s.
    let lanzadas = lanzar(&est, &datos, &raiz, &home, AHORA + 330);
    assert_eq!(lanzadas, vec![(Proveedor::Claude, "principal".into()), (Proveedor::Gemini, "agy".into())]);
}

// ---------- 14) cuentas ----------

#[test]
fn cuentas_deepseek_por_defecto() {
    let d = Datos::default();
    let ds = d.cuentas_deepseek();
    assert_eq!(ds.len(), 1);
    assert_eq!(ds[0].id, "deepseek");
    assert_eq!(ds[0].fuente, "opencode");
}

#[test]
fn cuenta_deepseek_mut_la_guarda_en_apis() {
    let mut d = Datos::default();
    assert!(d.apis.is_empty());
    let c = d.cuenta_deepseek_mut("deepseek").expect("la de opencode siempre existe");
    assert_eq!(c.id, "deepseek");
    assert!(d.apis.iter().any(|a| a.id == "deepseek"));
    assert!(d.cuenta_deepseek_mut("no-existe").is_none());
}

#[test]
fn cuentas_json_antiguo_usa_defaults() {
    let d: Datos = serde_json::from_str("{\"cuentas\":[]}").expect("json antiguo");
    assert!(d.apis.is_empty());
    assert_eq!(d.saldos.umbral_pct, 98);
    assert_eq!(d.horas_reinicio, 5);
}

#[test]
fn ajustes_saldos_validar() {
    assert!(AjustesSaldos::default().validar().is_ok());

    assert!(AjustesSaldos { umbral_pct: 49, ..Default::default() }.validar().is_err());
    assert!(AjustesSaldos { umbral_pct: 101, ..Default::default() }.validar().is_err());
    assert!(AjustesSaldos { umbral_saldo: -0.1, ..Default::default() }.validar().is_err());
    assert!(AjustesSaldos { umbral_saldo: f64::NAN, ..Default::default() }.validar().is_err());
    assert!(AjustesSaldos { refresco_min: 0, ..Default::default() }.validar().is_err());
    assert!(AjustesSaldos { refresco_deepseek_min: 121, ..Default::default() }.validar().is_err());
}

// ---------- 15) AgenteCfg::proveedor ----------

fn agente(toml: &str) -> crate::config::AgenteCfg {
    toml::from_str(toml).expect("toml de agente válido")
}

#[test]
fn proveedor_segun_el_comando() {
    let claude = agente(
        r#"
id = "a"
nombre = "A"
comando = ["claude", "-p"]
formato = "claude-stream"
"#,
    );
    assert_eq!(claude.proveedor(), Some(Proveedor::Claude));

    let gemini = agente(
        r#"
id = "g"
nombre = "Gemini"
comando = ["agy", "--model", "gemini-4-neon-low"]
"#,
    );
    assert_eq!(gemini.proveedor(), Some(Proveedor::Gemini));
    assert!(!gemini.usa_modelo_de_terceros());

    let deepseek = agente(
        r#"
id = "d"
nombre = "DeepSeek"
comando = ["powershell", "-File", 'C:\x\opencode.ps1', "run", "-m", "deepseek/deepseek-flash"]
"#,
    );
    assert_eq!(deepseek.proveedor(), Some(Proveedor::Deepseek));

    let otro = agente(
        r#"
id = "o"
nombre = "Otro"
comando = ["mi-programa"]
"#,
    );
    assert_eq!(otro.proveedor(), None);
}

#[test]
fn agy_con_modelo_de_terceros() {
    let tercero = agente(
        r#"
id = "t"
nombre = "Tercero"
comando = ["agy", "--model", "claude-opus-5-5"]
"#,
    );
    assert!(tercero.usa_modelo_de_terceros());
}
