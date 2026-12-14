use super::*;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU32, Ordering};

/// Catálogo de prueba: un Claude que dirige y edita, un gratis que no dirige y un lector que no edita.
/// El principal tiene un `[[agentes]]` escritor, así que puede cambiar archivos.
const LINCE: &str = r##"
[[modelos]]
id = "claude-dir"
nombre = "Claude Dir"
etiqueta = "Claude Dir"
comando = ["claude", "-p"]
formato = "claude-stream"
entrada = "stdin"
env_permitidas = ["ANTHROPIC_API_KEY", "GITHUB_TOKEN"]
costo = "pago"
puede_dirigir = true
puede_editar = true

[[modelos]]
id = "gratis"
nombre = "Gratis"
comando = ["gratis-bin"]
costo = "gratis"
puede_dirigir = false
env_permitidas = ["OTRA_LLAVE"]

[[modelos]]
id = "lector"
nombre = "Lector"
comando = ["lector-bin"]
costo = "pago"
puede_dirigir = false
puede_editar = false
env_permitidas = ["ANTHROPIC_API_KEY"]

[director]
id = "director"
nombre = "Director"
modelo_id = "claude-dir"
mcp = ["memoria"]

[[agentes]]
id = "escritor"
nombre = "Escritor"
modelo_id = "claude-dir"
mcp = ["memoria"]
solo_lectura = false
"##;

fn config() -> Config {
    Config::desde_texto(LINCE).expect("la config de prueba debe ser válida")
}

/// El mismo equipo, pero con el único `[[agentes]]` en solo lectura: el principal no puede escribir.
fn config_sin_escritores() -> Config {
    Config::desde_texto(&LINCE.replace("solo_lectura = false", "solo_lectura = true")).expect("la config de prueba debe ser válida")
}

/// Carpeta temporal única por test, bajo `std::env::temp_dir()`.
fn temp_dir(test: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-sistemas-{test}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn propuesta(v: Value) -> String {
    v.to_string()
}

// ---------- validar ----------

#[test]
fn validar_acepta_lo_minimo_con_presupuesto_por_defecto() {
    let tmp = temp_dir("minimo");
    let cfg = config();
    let (s, avisos) = validar(r#"{"nombre":"Auditoría","objetivo":"Revisar el módulo de pagos"}"#, &cfg, &tmp, &[]).unwrap();
    assert!(avisos.is_empty(), "sin avisos: {avisos:?}");
    assert_eq!(s.nombre, "Auditoría");
    assert_eq!(s.modelo, "claude-dir");
    assert_eq!(s.presupuesto, Some(DEFECTO));
    assert!(!s.escribe);
    assert_eq!(s.fase, Fase::Propuesto);
    assert_eq!(s.contrato.carpeta, crate::fs::normalizar(&tmp).unwrap());
}

#[test]
fn validar_acepta_auto_aprobar_y_programado_queda_permanente() {
    let tmp = temp_dir("auto");
    let (s, _) = validar(r#"{"nombre":"Tutor","objetivo":"Ronda diaria","cada_horas":24,"auto_aprobar":true}"#, &config(), &tmp, &[]).unwrap();
    assert!(s.auto_aprobar && s.permanente && s.cada_horas == 24);
    let (s, _) = validar(r#"{"nombre":"Anti","objetivo":"Noticias","cada_horas":168}"#, &config(), &tmp, &[]).unwrap();
    assert!(!s.auto_aprobar, "por defecto la entrega espera tu revisión");
}

#[test]
fn validar_rechaza_campos_desconocidos() {
    let tmp = temp_dir("campo");
    let cfg = config();
    let err = validar(&propuesta(json!({"nombre": "X", "objetivo": "Y", "comando": ["rm", "-rf"]})), &cfg, &tmp, &[]).unwrap_err();
    assert!(err.contains("comando"), "{err}");
}

#[test]
fn validar_rechaza_modelo_inexistente_o_que_no_dirige() {
    let tmp = temp_dir("modelo");
    let cfg = config();
    let err = validar(&propuesta(json!({"nombre": "X", "objetivo": "Y", "modelo": "fantasma"})), &cfg, &tmp, &[]).unwrap_err();
    assert!(err.contains("catálogo"), "{err}");
    let err = validar(&propuesta(json!({"nombre": "X", "objetivo": "Y", "modelo": "gratis"})), &cfg, &tmp, &[]).unwrap_err();
    assert!(err.contains("no puede dirigir"), "{err}");
    // `lector` tampoco dirige.
    assert!(validar(&propuesta(json!({"nombre": "X", "objetivo": "Y", "modelo": "lector"})), &cfg, &tmp, &[]).is_err());
}

#[test]
fn validar_rechaza_carpetas_invalidas() {
    let tmp = temp_dir("carpetas");
    let cfg = config();
    let base = tmp.join("base");
    std::fs::create_dir_all(&base).unwrap();

    let err = validar(&propuesta(json!({"nombre": "X", "objetivo": "Y", "carpeta": "../fuera"})), &cfg, &base, &[]).unwrap_err();
    assert!(err.contains(".."), "{err}");

    let otro = tmp.join("otro");
    std::fs::create_dir_all(&otro).unwrap();
    let absoluta = crate::fs::normalizar(&otro).unwrap().display().to_string();
    let err = validar(&propuesta(json!({"nombre": "X", "objetivo": "Y", "carpeta": absoluta})), &cfg, &base, &[]).unwrap_err();
    assert!(err.contains("dentro"), "{err}");

    let cuenta = base.join("cuenta");
    std::fs::create_dir_all(&cuenta).unwrap();
    let protegidas = vec![crate::fs::normalizar(&cuenta).unwrap()];
    let err = validar(&propuesta(json!({"nombre": "X", "objetivo": "Y", "carpeta": "cuenta"})), &cfg, &base, &protegidas).unwrap_err();
    assert!(err.contains("protegida"), "{err}");
}

#[test]
fn validar_acepta_una_subcarpeta_de_la_base() {
    let tmp = temp_dir("subcarpeta");
    let cfg = config();
    let sub = tmp.join("modulo");
    std::fs::create_dir_all(&sub).unwrap();
    let (s, _) = validar(&propuesta(json!({"nombre": "X", "objetivo": "Y", "carpeta": "modulo"})), &cfg, &tmp, &[]).unwrap();
    assert_eq!(s.contrato.carpeta, crate::fs::normalizar(&sub).unwrap());
}

#[test]
fn validar_recorta_el_presupuesto_excesivo_con_aviso() {
    let tmp = temp_dir("presupuesto");
    let cfg = config();
    let pedido = json!({
        "nombre": "X",
        "objetivo": "Y",
        "presupuesto": {"turnos": 500, "tokens": 99_000_000u64, "minutos": 9_999}
    });
    let (s, avisos) = validar(&propuesta(pedido), &cfg, &tmp, &[]).unwrap();
    assert_eq!(s.presupuesto, Some(TOPES));
    assert!(avisos.iter().any(|a| a.contains("recort")), "{avisos:?}");
}

#[test]
fn validar_deja_sin_escritura_si_el_principal_no_escribe() {
    let tmp = temp_dir("sin-escritores");
    let cfg = config_sin_escritores();
    let (s, avisos) = validar(&propuesta(json!({"nombre": "X", "objetivo": "Y", "escribe": true})), &cfg, &tmp, &[]).unwrap();
    assert!(!s.escribe);
    assert!(avisos.iter().any(|a| a.contains("solo lectura")), "{avisos:?}");
}

// ---------- validar_equipo ----------

#[test]
fn equipo_rechaza_lo_que_no_cabe() {
    let cfg = config();
    let siete: Vec<Value> = (0..7).map(|i| json!({"nombre": format!("Sub {i}")})).collect();
    let err = validar_equipo(&Value::Array(siete).to_string(), &cfg, true).unwrap_err();
    assert!(err.contains('7') && err.contains("6"), "{err}");

    let err = validar_equipo(&propuesta(json!([{"nombre": "Ana", "modelo": "fantasma"}])), &cfg, true).unwrap_err();
    assert!(err.contains("catálogo"), "{err}");

    // El slug los deja iguales: mismo id repetido.
    let err = validar_equipo(&propuesta(json!([{"nombre": "Ana"}, {"nombre": "ANA"}])), &cfg, true).unwrap_err();
    assert!(err.contains("repetido"), "{err}");

    for malo in ["tests", "Director"] {
        let err = validar_equipo(&propuesta(json!([{"nombre": malo}])), &cfg, true).unwrap_err();
        assert!(err.contains("no válido"), "«{malo}»: {err}");
    }
}

#[test]
fn equipo_sin_modelo_elige_el_gratis() {
    let cfg = config();
    let (equipo, avisos) = validar_equipo(&propuesta(json!([{"nombre": "Ana", "rol": "revisa"}])), &cfg, true).unwrap();
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(equipo.len(), 1);
    assert_eq!(equipo[0].id, "ana");
    assert_eq!(equipo[0].modelo, "gratis");
}

#[test]
fn equipo_escribe_solo_si_puede_editar_y_el_sistema_escribe() {
    let cfg = config();
    let uno = |modelo: &str| propuesta(json!([{"nombre": "Ana", "modelo": modelo, "escribe": true}]));

    let (equipo, avisos) = validar_equipo(&uno("claude-dir"), &cfg, true).unwrap();
    assert!(equipo[0].escribe);
    assert!(avisos.is_empty(), "{avisos:?}");

    // El modelo no puede editar: queda en solo lectura y se avisa.
    let (equipo, avisos) = validar_equipo(&uno("lector"), &cfg, true).unwrap();
    assert!(!equipo[0].escribe);
    assert!(avisos.iter().any(|a| a.contains("solo lectura")), "{avisos:?}");

    // El sistema no escribe: no importa el modelo.
    let (equipo, avisos) = validar_equipo(&uno("claude-dir"), &cfg, false).unwrap();
    assert!(!equipo[0].escribe);
    assert!(avisos.iter().any(|a| a.contains("solo lectura")), "{avisos:?}");
}

// ---------- configuracion ----------

fn sistema_de_prueba(cfg: &Config, base: &Path) -> Sistema {
    let (mut s, _) = validar(r#"{"nombre":"Auditoría","objetivo":"Revisar el módulo"}"#, cfg, base, &[]).unwrap();
    s.id = "x1-abc".into();
    s.escribe = true;
    s.equipo = vec![
        Sub { id: "ana".into(), nombre: "Ana".into(), rol: String::new(), modelo: "claude-dir".into(), respaldo: None, escribe: true, ..Sub::default() },
        Sub { id: "carla".into(), nombre: "Carla".into(), rol: String::new(), modelo: "claude-dir".into(), respaldo: None, escribe: false, ..Sub::default() },
        Sub { id: "bob".into(), nombre: "Bob".into(), rol: String::new(), modelo: "gratis".into(), respaldo: None, escribe: true, ..Sub::default() },
        Sub { id: "leo".into(), nombre: "Leo".into(), rol: String::new(), modelo: "lector".into(), respaldo: None, escribe: false, ..Sub::default() },
    ];
    s
}

#[test]
fn programado_solo_se_relanza_si_termino_y_le_toca() {
    use crate::sistemas_run::toca_programado;
    let mut s = Sistema { cada_horas: 168, proxima: 1000, fase: Fase::Cumplido, ..Sistema::default() };
    assert!(toca_programado(&s, 1000));
    assert!(!toca_programado(&s, 999), "todavía no le toca");
    for f in [Fase::Propuesto, Fase::Espera, Fase::Pausado, Fase::Corriendo, Fase::Interrumpido] {
        s.fase = f;
        assert!(!toca_programado(&s, 5000), "{f:?} espera por ti");
    }
    s.fase = Fase::Archivado;
    assert!(toca_programado(&s, 5000));
    s.cada_horas = 0;
    assert!(!toca_programado(&s, 5000), "sin programar no se lanza");
}

#[test]
fn configuracion_del_hijo_es_suya_y_de_solo_lectura() {
    let tmp = temp_dir("configuracion");
    let cfg = config();
    let s = sistema_de_prueba(&cfg, &tmp);
    let c = configuracion(&cfg, &s).expect("la configuración del hijo debe resolverse");

    assert_eq!(c.director.id, "sis-x1-abc");
    assert_eq!(c.director.nombre, "Auditoría");
    assert!(c.director.solo_lectura);
    assert_eq!(c.director.modelo_id.as_deref(), Some("claude-dir"));
    assert_eq!(c.servidor.max_rondas, s.presupuesto.unwrap().turnos);

    let sub = |id: &str| c.agentes.iter().find(|a| a.id == id).unwrap_or_else(|| panic!("falta el subagente {id}"));
    assert_eq!(c.agentes.len(), 4);
    assert!(!sub("ana").solo_lectura, "escribe y puede editar");
    assert!(sub("carla").solo_lectura, "no pidió escribir");
    assert!(sub("leo").solo_lectura, "su modelo no puede editar");

    // Ningún MCP para un sistema hijo, aunque el principal lo tuviera.
    assert!(c.director.mcp.is_empty());
    assert!(c.agentes.iter().all(|a| a.mcp.is_empty()));

    // Con MCP aprobados en el sistema, los subagentes Claude los reciben con permiso; el director no.
    let mut con = s.clone();
    con.mcp = vec!["agentes-vida".into()];
    let c2 = configuracion(&cfg, &con).unwrap();
    let carla = c2.agentes.iter().find(|a| a.id == "carla").unwrap();
    assert_eq!(carla.mcp, vec!["agentes-vida".to_string()]);
    assert!(carla.comando.windows(2).any(|w| w[0] == "--allowedTools" && w[1].contains("mcp__agentes-vida")));
    assert!(c2.director.mcp.is_empty());
    assert!(contrato_texto(&con).contains("agentes-vida"));

    // Variables: solo las que ya tenía el principal.
    assert_eq!(sub("bob").env_permitidas, Vec::<String>::new());
    assert_eq!(sub("leo").env_permitidas, vec!["ANTHROPIC_API_KEY".to_string()]);
    assert!(c.director.env_permitidas.iter().any(|e| e == "GITHUB_TOKEN"));
    assert!(c.agentes.iter().all(|a| !a.env_permitidas.iter().any(|e| e == "OTRA_LLAVE")));

    // Si el sistema no escribe, nadie del equipo escribe.
    let mut sin = s.clone();
    sin.escribe = false;
    let c = configuracion(&cfg, &sin).unwrap();
    assert!(c.agentes.iter().all(|a| a.solo_lectura));

    // Un modelo fuera del catálogo no da configuración.
    let mut roto = s.clone();
    roto.modelo = "fantasma".into();
    assert!(configuracion(&cfg, &roto).is_none());
}

// ---------- solapan ----------

#[test]
fn solapan_ignora_caja_y_barra_final() {
    assert!(solapan(Path::new(r"C:\a"), Path::new(r"C:\a\b")));
    assert!(solapan(Path::new(r"C:\a\b"), Path::new(r"C:\a")));
    assert!(solapan(Path::new(r"C:\A"), Path::new(r"c:\a\b")));
    assert!(solapan(Path::new(r"C:\a\"), Path::new(r"C:\a\b")));
    assert!(solapan(Path::new(r"C:\a"), Path::new(r"C:\a")));
    // No basta con compartir prefijo de texto.
    assert!(!solapan(Path::new(r"C:\ab"), Path::new(r"C:\a")));
    assert!(!solapan(Path::new(r"C:\a"), Path::new(r"C:\ab")));
}

// ---------- Sistema ----------

#[test]
fn agotado_por_turnos_tokens_y_tiempo() {
    let mut s = Sistema { presupuesto: Some(Presupuesto { turnos: 5, tokens: 1_000, minutos: 10 }), ..Default::default() };
    assert!(s.agotado().is_none());

    s.turnos = 5;
    assert!(s.agotado().unwrap().contains("rondas"));
    s.turnos = 0;

    s.tokens = 1_000;
    assert!(s.agotado().unwrap().contains("tokens"));
    s.tokens = 0;

    s.activo_ms = 10 * 60_000;
    assert!(s.agotado().unwrap().contains("tiempo"));
}

#[test]
fn contar_orden_corta_en_el_tope_por_subagente() {
    let mut s = Sistema::default();
    for i in 1..=MAX_ORDENES_SUB {
        s.contar_orden("ana").unwrap();
        assert_eq!(s.ordenes_sub["ana"], i);
    }
    let err = s.contar_orden("ana").unwrap_err();
    assert!(err.contains("tope"), "{err}");
    assert_eq!(s.turnos, 0, "las órdenes no gastan rondas del director");
    // Otro subagente empieza su propia cuenta.
    s.contar_orden("bob").unwrap();
    assert_eq!(s.ordenes_sub["bob"], 1);
}

#[test]
fn un_sistema_de_medios_admite_mas_ordenes() {
    let mut s = Sistema { en_carpeta: true, ..Default::default() };
    for _ in 0..MAX_ORDENES_MEDIOS {
        s.contar_orden("ana").unwrap();
    }
    assert!(s.contar_orden("ana").unwrap_err().contains("60"));
    assert!(contrato_texto(&s).contains("60/60") && contrato_texto(&s).contains("Trabajos largos"));
    assert!(!contrato_texto(&Sistema::default()).contains("Trabajos largos"));
}

#[test]
fn repetido_detiene_al_subagente() {
    let mut s = Sistema::default();
    assert!(!s.repetido("ana", "otra cosa"));
    assert!(!s.repetido("ana", "Revisé  los tests"));
    // Igual salvo espacios y mayúsculas: se detiene.
    assert!(s.repetido("ana", "revisé LOS   tests"));
    assert_eq!(s.detenidos, vec!["ana".to_string()]);
    let err = s.contar_orden("ana").unwrap_err();
    assert!(err.contains("detenido"), "{err}");
    // Un resultado vacío no cuenta como repetición.
    assert!(!s.repetido("bob", "   "));
    assert!(!s.detenidos.iter().any(|d| d == "bob"));
}

// ---------- guardar / cargar ----------

#[test]
fn guardar_y_cargar_reanuda_lo_interrumpido() {
    let tmp = temp_dir("guardar");
    let corriendo = Sistema { id: "x1-aaa".into(), nombre: "A".into(), fase: Fase::Corriendo, turnos: 3, creado: 1, ..Default::default() };
    let pausado = Sistema { id: "x1-bbb".into(), nombre: "B".into(), fase: Fase::Pausado, creado: 2, ..Default::default() };
    guardar(&tmp, &corriendo).unwrap();
    guardar(&tmp, &pausado).unwrap();

    // Basura que no debe entrar: id inválido, JSON roto y un archivo que no es .json.
    std::fs::write(tmp.join("malo.json"), r#"{"id":"zz-malo","nombre":"Malo","fase":"corriendo"}"#).unwrap();
    std::fs::write(tmp.join("roto.json"), "{ esto no es json").unwrap();
    std::fs::write(tmp.join("nota.txt"), "{}").unwrap();

    let v = cargar(&tmp);
    assert_eq!(v.len(), 2, "solo los sistemas con id válido");
    assert_eq!(v[0].id, "x1-aaa");
    assert_eq!(v[0].fase, Fase::Interrumpido);
    assert_eq!(v[0].motivo, "Lince se cerró mientras trabajaba");
    assert_eq!(v[0].turnos, 3, "lo demás se conserva");
    assert_eq!(v[1].id, "x1-bbb");
    assert_eq!(v[1].fase, Fase::Pausado, "lo que no corría no se toca");

    assert!(cargar(&tmp.join("no-existe")).is_empty());
}

#[test]
fn slug_quita_tildes_y_enes() {
    assert_eq!(slug("Diseñador Gráfico"), "disenador-grafico");
    assert_eq!(slug("QA_Álvaro "), "qa-alvaro");
    assert_eq!(slug("tests"), "tests");
}

#[test]
fn la_ultima_ronda_todavia_puede_ordenar() {
    let mut s = Sistema { presupuesto: Some(Presupuesto { turnos: 1, tokens: 1_000, minutos: 10 }), turnos: 1, ..Default::default() };
    assert!(s.agotado().is_some(), "no hay otra ronda");
    s.contar_orden("ana").unwrap();
    s.tokens = 1_000;
    assert!(s.contar_orden("bob").unwrap_err().contains("tokens"));
    assert!(contrato_texto(&s).contains("ana 1/8"), "el contrato muestra los dos contadores");
}

#[test]
fn json_dentro_de_markdown_se_entiende() {
    assert_eq!(json_de("```json\n[{\"nombre\":\"a\"}]\n```"), "[{\"nombre\":\"a\"}]");
    assert_eq!(json_de("Mi equipo: {\"x\":[1]} listo"), "{\"x\":[1]}");
    assert_eq!(json_de("sin json"), "sin json");
    let (equipo, _) = validar_equipo("```json\n[{\"nombre\":\"Ana\"}]\n```", &config(), false).unwrap();
    assert_eq!(equipo[0].id, "ana");
}

#[test]
fn cada_subagente_tiene_relevo_y_el_relevo_no_gana_variables() {
    let cfg = config();
    let (equipo, _) = validar_equipo(r#"[{"nombre":"Ana","modelo":"claude-dir"},{"nombre":"Bea"}]"#, &cfg, false).unwrap();
    assert_eq!(equipo[0].respaldo.as_deref(), Some("gratis"));
    assert_eq!(equipo[1].respaldo.as_deref(), Some("lector"), "otro barato distinto del suyo");
    assert!(validar_equipo(r#"[{"nombre":"Ana","respaldo":"nada"}]"#, &cfg, false).is_err());
    // El relevo se resuelve del catálogo (que trae OTRA_LLAVE): al acotarlo, se cae.
    let mut alt = cfg.resolver_con_modelo(&cfg.agentes[0], "gratis", false).unwrap();
    assert!(!alt.env_permitidas.is_empty());
    acotar(&cfg, &mut alt);
    assert!(alt.env_permitidas.is_empty() && alt.mcp.is_empty());
}

#[test]
fn el_equipo_elegido_por_ti_queda_fijo() {
    let tmp = temp_dir("fijo");
    let (s, _) = validar(r#"{"nombre":"F","objetivo":"o","equipo":[{"nombre":"Ana","modelo":"gratis"}]}"#, &config(), &tmp, &[]).unwrap();
    assert!(s.equipo_fijo);
    assert_eq!(s.equipo.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["ana"]);
}

#[test]
fn reubicar_cambia_la_ruta_real_por_la_de_la_copia() {
    let (de, a) = (Path::new(r"C:\Proy\web"), Path::new(r"C:\Temp\lince-wt\x1\web"));
    let t = reubicar("escribe c:/proy/WEB/a.txt y C:\\Proy\\web\\ñ.md; C:\\Otro queda", de, a);
    assert_eq!(t, "escribe C:/Temp/lince-wt/x1/web/a.txt y C:\\Temp\\lince-wt\\x1\\web\\ñ.md; C:\\Otro queda");
}

#[test]
fn las_posiciones_son_fijas_por_id_y_no_se_pisan() {
    let a = posicion("x1-0", &[]);
    assert_eq!(a, posicion("x1-0", &[]), "determinista");
    let r = (a[0] * a[0] + a[2] * a[2]).sqrt();
    assert!((2300.0..=3400.0).contains(&r) && a[1].abs() <= 120.0, "{a:?}");
    let mut puestas = vec![a];
    for i in 1..4 {
        let p = posicion(&format!("x1-{i}"), &puestas);
        assert!(puestas.iter().all(|o| ((o[0] - p[0]).powi(2) + (o[2] - p[2]).powi(2)).sqrt() > 1500.0), "{p:?}");
        puestas.push(p);
    }
}
