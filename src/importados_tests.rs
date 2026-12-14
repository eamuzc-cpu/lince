use super::*;
use crate::importar::Origen;

const TOML: &str = r#"
[[modelos]]
id = "claude"
nombre = "Claude"
comando = ["claude", "-p"]
formato = "claude-stream"
puede_dirigir = true
puede_editar = true
[[modelos]]
id = "texto"
nombre = "Texto"
comando = ["x"]
puede_dirigir = true
puede_editar = true
[director]
id = "director"
nombre = "D"
modelo_id = "claude"
[[agentes]]
id = "a"
nombre = "A"
modelo_id = "claude"
"#;

fn def(nombre: &str, dir: &Path, herramientas: &[&str]) -> Definicion {
    let ruta = dir.join(format!("{nombre}.md"));
    std::fs::write(&ruta, format!("---\nname: {nombre}\n---\nEres {nombre}.\n")).unwrap();
    Definicion { nombre: nombre.into(), descripcion: format!("hace de {nombre}"), modelo: String::new(), herramientas: herramientas.iter().map(|h| (*h).into()).collect(), ruta, origen: Origen::Claude }
}

fn escenario(nombre: &str) -> (PathBuf, Importable) {
    let base = std::env::temp_dir().join(format!("lince-importados-{nombre}-{}", std::process::id()));
    let agentes = base.join(".claude").join("agents");
    std::fs::create_dir_all(&agentes).unwrap();
    let imp = Importable {
        nombre: "beta".into(),
        descripcion: "hace videos".into(),
        claude: true,
        agy: false,
        subagentes: vec![def("revisor", &agentes, &["Read", "Grep"]), def("studio", &agentes, &[])],
        mcp: vec!["comfyui".into(), "stocky".into()],
        skills: vec!["motion".into()],
        mcp_config: Some(base.join("mcp_config.json")),
        director: def("beta", &agentes, &[]),
    };
    (base, imp)
}

#[test]
fn importar_arma_un_sistema_persistente_con_sus_subagentes() {
    let (base, imp) = escenario("arma");
    let cfg = Config::desde_texto(TOML).unwrap();
    let s = armar(&cfg, &imp, &[], &Pedido { escribe: true, ..Default::default() }, &base, &[]).unwrap();
    assert!(s.permanente && s.equipo_fijo && s.escribe && s.importado.is_some());
    assert_eq!(s.modelo, "claude");
    let equipo: Vec<(&str, bool)> = s.equipo.iter().map(|e| (e.id.as_str(), e.escribe)).collect();
    assert_eq!(equipo, [("revisor", false), ("studio", true)], "quien solo lee, solo lee");
    assert!(armar(&cfg, &imp, &[], &Pedido { carpeta: "no-existe".into(), ..Default::default() }, &base, &[]).is_err());
    assert!(armar(&cfg, &imp, &[], &Pedido::default(), &base, std::slice::from_ref(&base)).is_err(), "carpeta protegida");
}

#[test]
fn cada_puesto_se_viste_con_su_definicion_y_el_director_va_sin_mcp() {
    let (base, imp) = escenario("viste");
    let cfg = Config::desde_texto(TOML).unwrap();
    let s = armar(&cfg, &imp, &[], &Pedido { escribe: true, ..Default::default() }, &base, &[]).unwrap();
    let i = s.importado.as_ref().unwrap();
    let mut obrero = cfg.resolver_con_modelo(&cfg.agentes[0], "claude", false).unwrap();
    vestir(&mut obrero, i, "studio", "studio", &s.equipo[1].mcp);
    let linea = obrero.comando.join(" ");
    assert!(linea.contains("--agent studio") && linea.contains("--mcp-config") && linea.contains("mcp__comfyui,mcp__stocky"), "{linea}");
    assert!(!linea.contains("--disable-slash-commands"), "los importados usan sus skills: {linea}");
    assert!(std::env::var_os("USERPROFILE").is_none() || linea.contains("--add-dir"), "y pueden trabajar en todo el usuario: {linea}");
    let mut director = cfg.resolver_con_modelo(&cfg.director, "claude", true).unwrap();
    vestir(&mut director, i, "director", "beta", &i.mcp);
    assert!(director.comando.join(" ").contains("--agent beta") && !director.comando.iter().any(|a| a == "--mcp-config"));
    // Una CLI sin `--agent` recibe el texto de la definición como rol.
    let mut otro = cfg.resolver_con_modelo(&cfg.agentes[0], "texto", false).unwrap();
    vestir(&mut otro, i, "revisor", "revisor", &[]);
    assert!(otro.rol.contains("Eres revisor.") && !otro.comando.iter().any(|a| a == "--agent"));
}

#[test]
fn en_solo_lectura_no_hay_mcp_ajenos_ni_orquestacion() {
    let (base, imp) = escenario("limites");
    let cfg = Config::desde_texto(&TOML.replace("id = \"a\"\nnombre = \"A\"\nmodelo_id = \"claude\"", "id = \"a\"\nnombre = \"A\"\nmodelo_id = \"claude\"\nmcp = [\"comfyui\"]\nsolo_lectura = false")).unwrap();
    let mut s = armar(&cfg, &imp, &[], &Pedido { escribe: true, ..Default::default() }, &base, &[]).unwrap();
    s.id = "x1-lim".into();
    let c = crate::sistemas::configuracion(&cfg, &s).unwrap();
    let linea = |id: &str| c.agentes.iter().find(|a| a.id == id).unwrap().comando.join(" ");
    assert!(linea("studio").contains("mcp__comfyui,mcp__stocky"), "quien escribe tiene los de su plugin");
    assert!(!linea("revisor").contains("mcp__") && !linea("revisor").contains("--mcp-config"), "herramientas cerradas, sin GPU: {}", linea("revisor"));
    // En solo lectura, quien escribía se queda solo con los MCP que tu equipo ya tiene; lo ajeno, ni a la vista.
    s.escribe = false;
    let lector = crate::sistemas::configuracion(&cfg, &s).unwrap().agentes.iter().find(|a| a.id == "studio").unwrap().comando.join(" ");
    assert!(lector.contains("--allowedTools mcp__comfyui") && !lector.contains("mcp__comfyui,mcp__stocky") && lector.contains("mcp__stocky"), "{lector}");
    for id in ["studio", "revisor"] {
        assert!(linea(id).contains("--disallowedTools Task,"), "{}", linea(id));
    }
    assert!(c.director.comando.iter().all(|a| a != "--mcp-config"));
}

#[test]
fn el_equipo_sale_del_flujo_real_con_rol_completo_y_carpeta_de_medios() {
    let (base, mut imp) = escenario("flujo");
    let agentes = base.join(".claude").join("agents");
    let medios = base.join("publicidad");
    std::fs::create_dir_all(&medios).unwrap();
    for i in 0..220 {
        std::fs::write(medios.join(format!("r{i}.mp4")), b"v").unwrap();
    }
    // La definición cita una guía y la guía cita al revisor, a otra guía y a ComfyUI.
    std::fs::write(&imp.director.ruta, "---\nname: beta\n---\nSigue `publicidad\\GUIA.md`. Nunca `studio-fantasma`.\n").unwrap();
    std::fs::write(medios.join("GUIA.md"), "Puerta 3: revisa `revisor-final`. Receta en `RECETA.md`.\n").unwrap();
    std::fs::write(medios.join("RECETA.md"), "Stills en ComfyUI.\n").unwrap();
    imp.subagentes.clear();
    imp.mcp.clear();
    imp.mcp_config = None;
    imp.director.descripcion = "rol ".repeat(1000);
    let mut suelto = imp.clone();
    suelto.subagentes = vec![def("revisor-final", &agentes, &["Read", "Grep"])];
    suelto.director = def("otro-plugin", &agentes, &[]);
    let cfg = Config::desde_texto(&TOML.replace("modelo_id = \"claude\"\n\"#", "modelo_id = \"claude\"\n").replace("id = \"a\"\nnombre = \"A\"", "id = \"a\"\nnombre = \"A\"\nmcp = [\"comfyui\"]")).unwrap();
    let s = armar(&cfg, &imp, std::slice::from_ref(&suelto), &Pedido { escribe: true, carpeta: "publicidad".into(), ..Default::default() }, &base, &[]).unwrap();
    assert_eq!(s.equipo.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["beta-obrero", "revisor-final"]);
    assert!(s.equipo[0].escribe && !s.equipo[1].escribe, "quien produce no aprueba");
    assert_eq!((s.equipo[0].mcp.clone(), s.equipo[1].mcp.len()), (vec!["comfyui".to_string()], 0), "un solo dueño de la GPU");
    assert_eq!(s.equipo[0].rol.chars().count(), 4000, "rol sin cortar");
    assert!(s.en_carpeta, "carpeta de medios");
    assert_eq!(s.presupuesto, Some(DE_MEDIOS));
    let c = crate::sistemas::configuracion(&cfg, &s).unwrap();
    assert!(c.director.timeout_s == 7200 && c.agentes.iter().all(|a| a.timeout_s == 7200), "un render no se corta a los 10 minutos");
    // Conectar otro MCP a uno ya importado: solo a quien produce.
    let mut con = s.clone();
    let nuevos = vec!["comfyui".to_string(), "estudio-beta".to_string()];
    assert!(cambiar_mcp(&mut con, &nuevos).unwrap());
    assert!(!cambiar_mcp(&mut con, &nuevos).unwrap(), "lo mismo otra vez no es un cambio");
    assert_eq!((con.equipo[0].mcp.clone(), con.equipo[1].mcp.len()), (nuevos, 0));
    con.importado.as_mut().unwrap().mcp_config = Some("plugin.json".into());
    assert!(cambiar_mcp(&mut con, &[]).is_err(), "los de un plugin no se mezclan");
    // Una carpeta vacía se declara de medios.
    let nueva = base.join("nueva");
    std::fs::create_dir_all(&nueva).unwrap();
    assert!(!de_medios(&nueva));
    std::fs::write(nueva.join(".lince-medios"), "").unwrap();
    assert!(de_medios(&nueva));
    assert!(s.contrato.criterio_exito.contains("GUIA.md") && !s.contrato.criterio_exito.contains("RECETA.md"), "solo las que él cita");
    let _ = std::fs::remove_dir_all(&base);
}