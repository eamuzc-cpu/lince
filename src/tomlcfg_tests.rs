use super::*;
use crate::config::{AgenteCfg, Entrada, Formato};

const TOML_EJ: &str = r##"# nota del usuario
[servidor]
puerto = 7878   # el puerto
max_rondas = 6

[proyecto]
carpeta = "C:\\proy"

[director]
id = "director"
nombre = "Director"
comando = ["claude", "-p"]
timeout_s = 900

# agente de lectura
[[agentes]]
id = "uno"
nombre = "Uno"
comando = ["claude", "-p"]
mcp = []   # sin mcp
color = "#4CC9B0"

[[agentes]]
id = "dos"
nombre = "Dos"
comando = ["agy", "-p", "{pedido_corto}"]
entrada = "archivo"
"##;

fn agente_base() -> AgenteEdit {
    AgenteEdit {
        id: "nuevo".into(),
        nombre: "Nuevo".into(),
        modelo: "m".into(),
        rol: "r".into(),
        color: "#112233".into(),
        activo: true,
        timeout_s: 600,
        comando: vec!["claude".into(), "-p".into()],
        entrada: "stdin".into(),
        formato: "claude-stream".into(),
        ..Default::default()
    }
}

fn agentes(doc: &DocumentMut) -> Vec<&Table> {
    doc["agentes"].as_array_of_tables().unwrap().iter().collect()
}

// ---------- validar_plantillas ----------

#[test]
fn validar_plantillas_casos() {
    for ok in ["{orq}/claude-aislado.json", "{pedido_corto}", "Lee {archivo}", "{sesion}", "sin plantillas"] {
        assert!(validar_plantillas(ok).is_ok(), "debería ser Ok: {ok:?}");
    }

    let e = validar_plantillas("{prompt}").unwrap_err();
    assert!(e.contains("desconocida"), "mensaje: {e}");

    assert!(validar_plantillas("{orq").is_err());
    assert!(validar_plantillas("orq}").is_err());
    assert!(validar_plantillas("{{orq}}").is_err());
}

// ---------- id_agente_valido ----------

#[test]
fn id_agente_valido_casos() {
    for ok in ["explorador", "a", "neon-2", "agente_1"] {
        assert!(id_agente_valido(ok), "debería ser válido: {ok:?}");
    }
    for malo in ["", "Mayus", "1abc", "con espacio", "a/b", "ñandu"] {
        assert!(!id_agente_valido(malo), "debería ser inválido: {malo:?}");
    }
    assert!(!id_agente_valido(&"a".repeat(33)));
    assert!(id_agente_valido(&"a".repeat(32)));
}

// ---------- validar_agente ----------

#[test]
fn validar_agente_base_ok() {
    assert!(validar_agente(&agente_base(), &[], false).is_ok());
}

#[test]
fn validar_agente_campos() {
    let con = |f: fn(&mut AgenteEdit)| validar_agente(&{ let mut a = agente_base(); f(&mut a); a }, &[], false).is_ok();

    // id repetido
    let a = agente_base();
    assert!(validar_agente(&a, &["nuevo".to_string()], false).is_err());
    // id inválido
    assert!(!con(|a| a.id = "Mal".into()));
    // nombre
    assert!(!con(|a| a.nombre = String::new()));
    assert!(!con(|a| a.nombre = "n".repeat(41)));
    // color
    assert!(!con(|a| a.color = "rojo".into()));
    // timeout
    assert!(!con(|a| a.timeout_s = 9));
    assert!(con(|a| a.timeout_s = 10));
    assert!(con(|a| a.timeout_s = 7200));
    assert!(!con(|a| a.timeout_s = 7201));
    // entrada / formato
    assert!(!con(|a| a.entrada = "pipe".into()));
    assert!(!con(|a| a.formato = "json".into()));
    // comando
    assert!(!con(|a| a.comando = vec![]));
    assert!(!con(|a| a.comando = vec![String::new()]));
    // plantillas
    assert!(!con(|a| a.comando = vec!["claude".into(), "{x}".into()]));
    assert!(!con(|a| a.reanudar = vec!["{x}".into()]));
    // caracteres no válidos y largo
    assert!(!con(|a| a.comando = vec!["claude".into(), "a\0b".into()]));
    assert!(!con(|a| a.comando = vec!["claude".into(), "a".repeat(2001)]));
    // entrada archivo exige plantilla en el comando
    assert!(!con(|a| a.entrada = "archivo".into()));
    assert!(con(|a| {
        a.entrada = "archivo".into();
        a.comando = vec!["claude".into(), "{pedido_corto}".into()];
    }));
    // límites de texto
    assert!(!con(|a| a.prompt_extra = "p".repeat(4001)));
    assert!(!con(|a| a.rol = "r".repeat(601)));
    assert!(!con(|a| a.modelo = "m".repeat(61)));
}

#[test]
fn validar_agente_director() {
    // id distinto de "director" -> Err.
    assert!(validar_agente(&agente_base(), &[], true).is_err());
    // con id "director" -> Ok.
    let mut a = agente_base();
    a.id = "director".into();
    assert!(validar_agente(&a, &[], true).is_ok());
}

// ---------- From<&AgenteCfg> ----------

#[test]
fn agente_edit_desde_cfg() {
    let cfg = AgenteCfg {
        id: "x".into(),
        nombre: "X".into(),
        modelo: "mod".into(),
        rol: "rol".into(),
        comando: vec!["claude".into(), "-p".into()],
        formato: Formato::Texto,
        entrada: Entrada::Archivo,
        reanudar: vec!["--continue".into()],
        mcp: vec!["web".into()],
        color: "#010203".into(),
        activo: true,
        timeout_s: 900,
        prompt_extra: "pe".into(),
        ..Default::default()
    };
    let e = AgenteEdit::from(&cfg);
    assert_eq!(e.entrada, "archivo");
    assert_eq!(e.formato, "texto");
    assert_eq!(e.comando, cfg.comando);
    assert_eq!(e.reanudar, cfg.reanudar);
    assert_eq!(e.mcp, cfg.mcp);
    assert_eq!(e.timeout_s, cfg.timeout_s);
}

// ---------- aplicar_agente ----------

#[test]
fn aplicar_agente_modifica_existente() {
    let a = AgenteEdit {
        id: "uno".into(),
        nombre: "Uno B".into(),
        rol: "lee".into(),
        color: "#FFFFFF".into(),
        comando: vec!["claude".into(), "-p".into(), "--model".into(), "haiku".into()],
        timeout_s: 300,
        activo: true,
        solo_lectura: true,
        mcp: vec!["web".into()],
        entrada: "stdin".into(),
        formato: "claude-stream".into(),
        ..Default::default()
    };
    let out = aplicar_agente(TOML_EJ, &a, false).unwrap();
    assert!(out.contains("# nota del usuario"));
    assert!(out.contains("# agente de lectura"));
    assert!(out.contains("# el puerto"));
    assert!(out.contains("nombre = \"Uno B\""));
    assert!(out.contains("\"haiku\""));
    assert!(out.contains("mcp = [\"web\"]"));
    // El agente "dos" sigue igual.
    assert!(out.contains("entrada = \"archivo\""));

    let doc: DocumentMut = out.parse().unwrap();
    assert_eq!(agentes(&doc).len(), 2);
}

#[test]
fn aplicar_agente_errores_y_nuevo() {
    // Id inexistente con nuevo=false -> Err.
    let mut a = agente_base();
    a.id = "zzz".into();
    assert!(aplicar_agente(TOML_EJ, &a, false).is_err());

    // nuevo=true con id existente -> Err.
    let mut a = agente_base();
    a.id = "uno".into();
    assert!(aplicar_agente(TOML_EJ, &a, true).is_err());

    // nuevo=true con id "tres" agrega al final.
    let a = AgenteEdit {
        id: "tres".into(),
        nombre: "Tres".into(),
        color: "#000000".into(),
        comando: vec!["claude".into()],
        entrada: "stdin".into(),
        formato: "claude-stream".into(),
        timeout_s: 600,
        ..Default::default()
    };
    let out = aplicar_agente(TOML_EJ, &a, true).unwrap();
    assert_eq!(out.matches("[[agentes]]").count(), 3);
    let doc: DocumentMut = out.parse().unwrap();
    let ags = agentes(&doc);
    assert_eq!(ags.len(), 3);
    assert_eq!(ags[2].get("id").and_then(|i| i.as_str()), Some("tres"));
}

#[test]
fn aplicar_agente_director() {
    let a = AgenteEdit {
        id: "director".into(),
        prompt_extra: "reglas extra".into(),
        timeout_s: 1200,
        ..Default::default()
    };
    let out = aplicar_agente(TOML_EJ, &a, false).unwrap();
    let doc: DocumentMut = out.parse().unwrap();

    let dir = doc["director"].as_table().unwrap();
    assert_eq!(dir.get("prompt_extra").and_then(|i| i.as_str()), Some("reglas extra"));
    assert_eq!(dir.get("timeout_s").and_then(|i| i.as_integer()), Some(1200));
    // Los agentes no cambian.
    assert_eq!(agentes(&doc).len(), 2);
    assert!(out.contains("color = \"#4CC9B0\""));
}

// ---------- borrar_agente ----------

#[test]
fn borrar_agente_casos() {
    let out = borrar_agente(TOML_EJ, "uno").unwrap();
    assert_eq!(out.matches("[[agentes]]").count(), 1);
    assert!(out.contains("id = \"dos\""));
    assert!(!out.contains("id = \"uno\""));
    assert!(out.contains("# nota del usuario"));

    assert!(borrar_agente(TOML_EJ, "zzz").is_err());
}

// ---------- reordenar_agentes ----------

#[test]
fn reordenar_agentes_casos() {
    let ids = vec!["dos".to_string(), "uno".to_string()];
    let out = reordenar_agentes(TOML_EJ, &ids).unwrap();
    let p_dos = out.find("id = \"dos\"").unwrap();
    let p_uno = out.find("id = \"uno\"").unwrap();
    assert!(p_dos < p_uno);

    // Solo "dos": queda primero y "uno" detrás.
    let ids = vec!["dos".to_string()];
    let out = reordenar_agentes(TOML_EJ, &ids).unwrap();
    let p_dos = out.find("id = \"dos\"").unwrap();
    let p_uno = out.find("id = \"uno\"").unwrap();
    assert!(p_dos < p_uno);
}

#[test]
fn reordenar_ids_desconocidos_se_ignoran() {
    // Ids desconocidos no borran ni duplican agentes: quedan los dos, en su orden original.
    let ids = vec!["zzz".to_string(), "uno".to_string()];
    let out = reordenar_agentes(TOML_EJ, &ids).unwrap();
    assert_eq!(agentes(&out.parse::<DocumentMut>().unwrap()).len(), 2);
    let p_dos = out.find("id = \"dos\"").unwrap();
    let p_uno = out.find("id = \"uno\"").unwrap();
    assert!(p_uno < p_dos);
}

// ---------- fijar_campos ----------

#[test]
fn fijar_campos_casos() {
    let out = fijar_campos(TOML_EJ, "servidor", &[("max_rondas", Valor::Num(9))]).unwrap();
    assert!(out.contains("max_rondas = 9"));
    assert!(out.contains("# el puerto"));
    assert!(out.contains("puerto = 7878"));

    let out = fijar_campos(TOML_EJ, "proyecto", &[("carpeta", Valor::Texto("D:/otro".into()))]).unwrap();
    assert!(out.contains("carpeta = \"D:/otro\""));

    let out = fijar_campos(
        TOML_EJ,
        "vista_previa",
        &[
            ("url", Valor::Texto("http://localhost:3000".into())),
            ("comando", Valor::Lista(vec!["npm".into(), "run".into(), "dev".into()])),
        ],
    )
    .unwrap();
    assert!(out.contains("[vista_previa]"));
    let doc: DocumentMut = out.parse().unwrap();
    let vp = doc["vista_previa"].as_table().unwrap();
    assert_eq!(vp.get("url").and_then(|i| i.as_str()), Some("http://localhost:3000"));
    assert_eq!(vp.get("comando").and_then(|i| i.as_array()).map(|a| a.len()), Some(3));

    // Valor::Quitar borra una clave existente.
    let out = fijar_campos(TOML_EJ, "servidor", &[("max_rondas", Valor::Quitar)]).unwrap();
    assert!(!out.contains("max_rondas"));
    // Y no falla si la clave no existe.
    assert!(fijar_campos(TOML_EJ, "servidor", &[("noexiste", Valor::Quitar)]).is_ok());
}

// ---------- TOML inválido ----------

#[test]
fn toml_invalido_da_err() {
    const MALO: &str = "[servidor\npuerto = 1";
    let a = agente_base();
    assert!(aplicar_agente(MALO, &a, true).is_err());
    assert!(borrar_agente(MALO, "uno").is_err());
    assert!(reordenar_agentes(MALO, &[]).is_err());
    assert!(fijar_campos(MALO, "servidor", &[]).is_err());
}

#[test]
fn catalogo_modelos_y_fijar_modelo_puesto() {
    let m1 = ModeloEdit {
        id: "neon-high".into(),
        nombre: "Neon High".into(),
        etiqueta: "Gemini 4 Neon (High)".into(),
        comando: vec!["agy".into(), "--model".into(), "gemini-4-neon-high".into()],
        formato: "agy-stream".into(),
        entrada: "stdin".into(),
        reanudar: vec!["--resume".into(), "{sesion}".into()],
        costo: "cuota".into(),
        puede_dirigir: true,
        color: "#E59A38".into(),
        timeout_s: 900,
        ..Default::default()
    };
    let m2 = ModeloEdit {
        id: "opus-5-5".into(),
        nombre: "Opus 5.5".into(),
        etiqueta: "Opus 5.5".into(),
        comando: vec!["claude".into(), "-p".into(), "--model".into(), "opus".into()],
        formato: "claude-stream".into(),
        entrada: "stdin".into(),
        reanudar: vec!["--resume".into(), "{sesion}".into()],
        costo: "pago".into(),
        puede_dirigir: true,
        tiene_terminal: true,
        puede_editar: true,
        color: "#E59A38".into(),
        timeout_s: 900,
        ..Default::default()
    };
    assert!(validar_modelo(&m1, &[]).is_ok());
    let t = aplicar_modelo(TOML_EJ, &m1, true).unwrap();
    let t = aplicar_modelo(&t, &m2, true).unwrap();
    let t = fijar_modelo_puesto(&t, "director", Some("neon-high"), Some(Some("opus-5-5"))).unwrap();
    let cfg = crate::config::Config::desde_texto(&t).unwrap();
    assert_eq!(cfg.director.modelo_id.as_deref(), Some("neon-high"));
    assert_eq!(cfg.director.respaldo_id.as_deref(), Some("opus-5-5"));
    assert_eq!(cfg.director.formato, Formato::AgyStream);
    // No deja borrar un modelo en uso por el Director.
    assert!(borrar_modelo(&t, "neon-high").is_err());
    // Cambiar al vuelo a Opus 5.5 y borrar neon-high sí funciona.
    let t2 = fijar_modelo_puesto(&t, "director", Some("opus-5-5"), Some(None)).unwrap();
    let t3 = borrar_modelo(&t2, "neon-high").unwrap();
    let cfg2 = crate::config::Config::desde_texto(&t3).unwrap();
    assert_eq!(cfg2.director.modelo_id.as_deref(), Some("opus-5-5"));
    assert_eq!(cfg2.director.formato, Formato::ClaudeStream);
    assert!(cfg2.modelo("neon-high").is_none());
}

#[test]
fn fijar_activo_apaga_y_enciende_solo_ese_puesto() {
    let base = "[director]\nid = \"director\"\n\n[[agentes]]\nid = \"a\"\n# nota\nactivo = true\n\n[[agentes]]\nid = \"b\"\n";
    let off = fijar_activo(base, "a", false).unwrap();
    assert!(off.contains("# nota") && off.contains("activo = false"));
    let cfg = |t: &str| doc(t).unwrap();
    assert_eq!(agentes(&cfg(&off))[0]["activo"].as_bool(), Some(false));
    assert!(agentes(&cfg(&off))[1].get("activo").is_none(), "b no se toca");
    assert_eq!(agentes(&cfg(&fijar_activo(&off, "b", true).unwrap()))[1]["activo"].as_bool(), Some(true));
    assert!(fijar_activo(base, "zzz", false).is_err());
}