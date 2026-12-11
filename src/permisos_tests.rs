use super::*;
use crate::config::{AgenteCfg, Entrada, Formato};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Carpeta temporal única por test, bajo `std::env::temp_dir()`.
fn temp_dir(test: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-permisos-{test}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// Igual que el helper de los tests de `agente.rs`.
fn cfg(comando: &[&str], mcp: &[&str], formato: Formato) -> AgenteCfg {
    AgenteCfg {
        id: "x".into(),
        nombre: "X".into(),
        comando: comando.iter().map(|s| s.to_string()).collect(),
        formato,
        entrada: Entrada::Stdin,
        reanudar: vec!["--resume".into(), "{sesion}".into()],
        mcp: mcp.iter().map(|s| s.to_string()).collect(),
        color: String::new(),
        activo: true,
        timeout_s: 5,
        ..Default::default()
    }
}

/// El mismo agente, pero marcado como solo lectura.
fn cfg_ro(comando: &[&str], formato: Formato) -> AgenteCfg {
    let mut c = cfg(comando, &[], formato);
    c.solo_lectura = true;
    c
}

fn args(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn cuenta(a: &[String], flag: &str) -> usize {
    a.iter().filter(|x| x.as_str() == flag).count()
}

fn valor_de<'a>(a: &'a [String], flag: &str) -> Option<&'a str> {
    a.iter().position(|x| x.as_str() == flag).and_then(|i| a.get(i + 1)).map(String::as_str)
}

fn escribir_pkg(carpeta: &Path, texto: &str) {
    std::fs::write(carpeta.join("package.json"), texto).unwrap();
}

/// Las herramientas que Claude no debe poder usar en solo lectura.
const ESPERADAS: [&str; 5] = ["Edit", "Write", "NotebookEdit", "Bash", "PowerShell"];

// ---------- garantiza_solo_lectura ----------

#[test]
fn garantiza_para_claude_stream_y_agy() {
    assert!(garantiza_solo_lectura(&cfg(&["claude", "-p"], &[], Formato::ClaudeStream)), "Claude Stream siempre garantiza");
    // El programa se reconoce por file_stem, sin importar la caja ni la ruta.
    assert!(garantiza_solo_lectura(&cfg(&["C:/tools/AGY.exe", "-p"], &[], Formato::Texto)), "agy en mayúsculas y con ruta");
    assert!(garantiza_solo_lectura(&cfg(&["agy"], &[], Formato::Texto)));
}

#[test]
fn no_garantiza_para_opencode_ni_otros() {
    assert!(!garantiza_solo_lectura(&cfg(&["opencode", "run"], &[], Formato::Texto)));
    assert!(!garantiza_solo_lectura(&cfg(&["cargo", "run"], &[], Formato::Texto)));
    // `agy` no es el primer argumento: no cuenta como el programa agy.
    assert!(!garantiza_solo_lectura(&cfg(&["otra", "agy"], &[], Formato::Texto)));
}

// ---------- restringir ----------

#[test]
fn sin_solo_lectura_no_toca_nada() {
    let c = cfg(&["claude", "-p"], &[], Formato::ClaudeStream);
    let mut a = args(&["claude", "--permission-mode", "acceptEdits", "-p"]);
    let antes = a.clone();
    restringir(&mut a, &c);
    assert_eq!(a, antes, "un agente que puede editar conserva sus flags");

    let c = cfg(&["opencode", "run"], &[], Formato::Texto);
    let mut a = args(&["opencode", "run", "--auto"]);
    let antes = a.clone();
    restringir(&mut a, &c);
    assert_eq!(a, antes, "tampoco se toca opencode sin solo_lectura");
}

#[test]
fn solo_lectura_con_mcp_va_en_dontask_sin_escritura() {
    let mut c = cfg_ro(&["claude", "-p"], Formato::ClaudeStream);
    c.mcp = vec!["agentes-vida".into()];
    let mut a = args(&["claude", "-p"]);
    restringir(&mut a, &c);
    assert_eq!(valor_de(&a, "--permission-mode"), Some("dontAsk"), "plan bloquea el MCP: {a:?}");
    let lista: Vec<&str> = valor_de(&a, "--disallowedTools").unwrap().split(',').collect();
    for h in ESPERADAS {
        assert!(lista.contains(&h), "sigue sin poder escribir: falta {h} en {lista:?}");
    }
}

#[test]
fn claude_sustituye_permiso_y_conserva_prohibidas() {
    let c = cfg_ro(&["claude", "-p"], Formato::ClaudeStream);
    let mut a = args(&["claude", "--permission-mode", "acceptEdits", "--disallowedTools", "Read", "-p"]);
    restringir(&mut a, &c);

    assert_eq!(cuenta(&a, "--permission-mode"), 1, "un solo --permission-mode: {a:?}");
    assert_eq!(valor_de(&a, "--permission-mode"), Some("plan"));

    assert_eq!(cuenta(&a, "--disallowedTools"), 1, "un solo --disallowedTools: {a:?}");
    let lista: Vec<&str> = valor_de(&a, "--disallowedTools").unwrap().split(',').map(str::trim).collect();
    assert!(lista.contains(&"Read"), "conserva las prohibidas previas: {lista:?}");
    for h in ESPERADAS {
        assert!(lista.contains(&h), "falta {h} en {lista:?}");
    }
    assert_eq!(lista.len(), lista.iter().collect::<std::collections::HashSet<_>>().len(), "sin duplicados: {lista:?}");
    assert!(a.contains(&"-p".to_string()), "no pierde otros argumentos");
}

#[test]
fn claude_inserta_los_flags_si_faltan() {
    let c = cfg_ro(&["claude"], Formato::ClaudeStream);
    let mut a = args(&["claude", "-p"]);
    restringir(&mut a, &c);

    assert_eq!(cuenta(&a, "--permission-mode"), 1);
    assert_eq!(valor_de(&a, "--permission-mode"), Some("plan"));
    assert_eq!(cuenta(&a, "--disallowedTools"), 1);
    let lista: Vec<&str> = valor_de(&a, "--disallowedTools").unwrap().split(',').map(str::trim).collect();
    for h in ESPERADAS {
        assert!(lista.contains(&h), "falta {h} en {lista:?}");
    }
}

#[test]
fn claude_no_duplica_prohibidas_ya_presentes() {
    let c = cfg_ro(&["claude"], Formato::ClaudeStream);
    let mut a = args(&["claude", "--disallowedTools", "Edit,Write,NotebookEdit,Bash,PowerShell"]);
    restringir(&mut a, &c);

    let lista: Vec<&str> = valor_de(&a, "--disallowedTools").unwrap().split(',').map(str::trim).collect();
    assert_eq!(lista.len(), ESPERADAS.len(), "ni de más ni de menos: {lista:?}");
    for h in ESPERADAS {
        assert!(lista.contains(&h), "ya estaba y se conserva {h}: {lista:?}");
    }
}

#[test]
fn agy_inserta_el_modo_y_quita_el_skip() {
    let c = cfg_ro(&["agy"], Formato::Texto);
    let mut a = args(&["agy", "-p", "--dangerously-skip-permissions"]);
    restringir(&mut a, &c);

    assert_eq!(a, args(&["agy", "--mode", "plan", "-p"]), "inserta --mode plan en la posición 1: {a:?}");
    assert!(!a.iter().any(|x| x == "--dangerously-skip-permissions"));
    assert_eq!(cuenta(&a, "--mode"), 1);
}

#[test]
fn agy_sustituye_un_modo_existente() {
    let c = cfg_ro(&["agy"], Formato::Texto);
    let mut a = args(&["agy", "--mode", "yolo", "--dangerously-skip-permissions"]);
    restringir(&mut a, &c);

    assert_eq!(cuenta(&a, "--mode"), 1, "no agrega otro --mode: {a:?}");
    assert_eq!(valor_de(&a, "--mode"), Some("plan"));
    assert_eq!(a.len(), 3, "el valor se sustituye, no se anexa: {a:?}");
    assert!(!a.iter().any(|x| x == "--dangerously-skip-permissions"));
}

#[test]
fn opencode_inserta_agente_plan_despues_de_run_y_quita_auto() {
    let c = cfg_ro(&["opencode", "run"], Formato::Texto);
    let mut a = args(&["opencode", "run", "--auto", "--model", "x"]);
    restringir(&mut a, &c);

    assert_eq!(a, args(&["opencode", "run", "--agent", "plan", "--model", "x"]), "inserta justo después de run: {a:?}");
    assert!(!a.iter().any(|x| x == "--auto"));
}

#[test]
fn opencode_sustituye_un_agente_existente() {
    let c = cfg_ro(&["C:/bin/opencode.exe"], Formato::Texto);
    let mut a = args(&["C:/bin/opencode.exe", "run", "--agent", "build", "--auto"]);
    restringir(&mut a, &c);

    assert_eq!(cuenta(&a, "--agent"), 1, "no agrega otro --agent: {a:?}");
    assert_eq!(valor_de(&a, "--agent"), Some("plan"));
    assert!(!a.iter().any(|x| x == "--auto"));
}

#[test]
fn opencode_sin_run_no_se_toca() {
    let c = cfg_ro(&["opencode"], Formato::Texto);
    let mut a = args(&["opencode", "--auto", "--agent", "build"]);
    let antes = a.clone();
    restringir(&mut a, &c);
    assert_eq!(a, antes, "sin subcomando run no hay nada que restringir");
}

#[test]
fn otros_programas_no_se_tocan_aunque_sean_solo_lectura() {
    let c = cfg_ro(&["cargo"], Formato::Texto);
    let mut a = args(&["cargo", "run", "--auto", "--permission-mode", "x"]);
    let antes = a.clone();
    restringir(&mut a, &c);
    assert_eq!(a, antes);
}

// ---------- clave_comando ----------

#[test]
fn clave_es_sha256_hexadecimal_y_estable() {
    let tmp = temp_dir("clave-estable");
    let clave = clave_comando(&tmp, &args(&["cargo", "run"]));
    assert_eq!(clave.len(), 64, "SHA-256 en hexadecimal: {clave}");
    assert!(clave.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "solo hex en minúsculas: {clave}");
    assert_eq!(clave, clave_comando(&tmp, &args(&["cargo", "run"])), "estable entre llamadas");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn clave_cambia_con_la_carpeta_y_los_argumentos() {
    let uno = temp_dir("clave-carpeta-1");
    let dos = temp_dir("clave-carpeta-2");
    let base = clave_comando(&uno, &args(&["cargo", "run"]));

    assert_ne!(base, clave_comando(&dos, &args(&["cargo", "run"])), "otra carpeta, otra clave");
    assert_ne!(base, clave_comando(&uno, &args(&["cargo", "test"])), "otro argumento, otra clave");

    let _ = std::fs::remove_dir_all(&uno);
    let _ = std::fs::remove_dir_all(&dos);
}

#[test]
fn clave_distingue_argumentos_separados_de_uno_con_espacios() {
    let tmp = temp_dir("clave-ambiguo");
    let junto = clave_comando(&tmp, &args(&["cargo", "a b"]));
    let separado = clave_comando(&tmp, &args(&["cargo", "a", "b"]));
    assert_ne!(junto, separado, "[a b] y [a,b] no pueden compartir clave");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn clave_de_npm_incluye_los_scripts() {
    let tmp = temp_dir("clave-npm");
    escribir_pkg(&tmp, r#"{"scripts":{"dev":"vite"}}"#);
    let antes = clave_comando(&tmp, &args(&["npm", "run", "dev"]));

    escribir_pkg(&tmp, r#"{"scripts":{"dev":"vite --host"}}"#);
    let despues = clave_comando(&tmp, &args(&["npm", "run", "dev"]));
    assert_ne!(antes, despues, "cambiar el script de npm obliga a aprobar de nuevo");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn clave_de_un_programa_que_no_es_npm_ignora_package_json() {
    let tmp = temp_dir("clave-no-npm");
    escribir_pkg(&tmp, r#"{"scripts":{"dev":"vite"}}"#);
    let antes = clave_comando(&tmp, &args(&["cargo", "run"]));

    escribir_pkg(&tmp, r#"{"scripts":{"dev":"vite --host"}}"#);
    let despues = clave_comando(&tmp, &args(&["cargo", "run"]));
    assert_eq!(antes, despues, "sin npm los scripts no entran en la huella");

    let _ = std::fs::remove_dir_all(&tmp);
}

// ---------- detalle_scripts ----------

#[test]
fn detalle_muestra_el_script_de_run_y_de_start() {
    let tmp = temp_dir("detalle-npm");
    escribir_pkg(&tmp, r#"{"scripts":{"dev":"vite --port 3000","start":"node server.js"}}"#);

    let dev = detalle_scripts(&tmp, &args(&["npm", "run", "dev"])).expect("npm run dev tiene detalle");
    assert!(dev.contains("vite --port 3000"), "muestra el texto de dev: {dev}");

    let start = detalle_scripts(&tmp, &args(&["npm", "start"])).expect("npm start tiene detalle");
    assert!(start.contains("node server.js"), "muestra el texto de start: {start}");

    let pnpm = detalle_scripts(&tmp, &args(&["pnpm", "run", "dev"])).expect("pnpm también");
    assert!(pnpm.contains("vite --port 3000"));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn detalle_es_none_sin_npm_o_sin_package_json() {
    let tmp = temp_dir("detalle-none");
    escribir_pkg(&tmp, r#"{"scripts":{"dev":"vite"}}"#);
    assert_eq!(detalle_scripts(&tmp, &args(&["cargo", "run"])), None, "otro programa no tiene scripts de npm");

    let vacia = tmp.join("sin-pkg");
    std::fs::create_dir_all(&vacia).unwrap();
    assert_eq!(detalle_scripts(&vacia, &args(&["npm", "run", "dev"])), None, "sin package.json no hay detalle");

    let _ = std::fs::remove_dir_all(&tmp);
}

// ---------- aprobados ----------

#[test]
fn aprobar_y_consultar_una_clave() {
    let tmp = temp_dir("aprobados");
    let orq = tmp.join("orq");

    assert!(!aprobado(&orq, "clave-1"), "nada aprobado al principio");

    aprobar(&orq, "clave-1").unwrap();
    assert!(aprobado(&orq, "clave-1"));
    assert!(!aprobado(&orq, "clave-2"), "una clave distinta sigue sin aprobar");
    assert!(orq.join("memoria").join("dev-aprobados.json").is_file(), "se guarda en <orq>/memoria");

    // Aprobar dos veces no duplica.
    aprobar(&orq, "clave-1").unwrap();
    let lista: Vec<String> =
        serde_json::from_str(&std::fs::read_to_string(orq.join("memoria").join("dev-aprobados.json")).unwrap()).unwrap();
    assert_eq!(lista, vec!["clave-1".to_string()], "sin duplicados: {lista:?}");

    // Otra clave se suma.
    aprobar(&orq, "clave-2").unwrap();
    assert!(aprobado(&orq, "clave-1"));
    assert!(aprobado(&orq, "clave-2"));

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn un_archivo_corrupto_cuenta_como_nada_aprobado() {
    let tmp = temp_dir("aprobados-corrupto");
    let orq = tmp.join("orq");
    std::fs::create_dir_all(orq.join("memoria")).unwrap();
    std::fs::write(orq.join("memoria").join("dev-aprobados.json"), "{ esto no es json").unwrap();

    assert!(!aprobado(&orq, "clave-1"), "un archivo roto no aprueba nada");

    // Y aprobar lo repara sin perder la clave nueva.
    aprobar(&orq, "clave-1").unwrap();
    assert!(aprobado(&orq, "clave-1"));

    let _ = std::fs::remove_dir_all(&tmp);
}

/// Regresión v16: el Director (Claude) se marca solo_lectura al resolver su modelo y quedaba en `--permission-mode plan`, donde
/// decía «no puedo editar» en vez de delegar. Tiene que ir en dontAsk (sin herramientas); los demás solo lectura siguen en plan.
#[test]
fn el_director_claude_nunca_queda_en_modo_plan() {
    let mut c = cfg_ro(&["claude", "-p"], Formato::ClaudeStream);
    c.id = "director".into();
    let mut a = args(&["claude", "-p", "--permission-mode", "dontAsk", "--tools", ""]);
    restringir(&mut a, &c);
    assert_eq!(valor_de(&a, "--permission-mode"), Some("dontAsk"));
    assert_eq!(cuenta(&a, "--permission-mode"), 1);
    assert!(valor_de(&a, "--disallowedTools").unwrap().contains("Edit"), "sigue sin poder escribir");
    // Aunque el comando no trajera el flag, se pone dontAsk y no plan.
    let mut a = args(&["claude", "-p"]);
    restringir(&mut a, &c);
    assert_eq!(valor_de(&a, "--permission-mode"), Some("dontAsk"));
    // Un agente de solo lectura que NO es el Director conserva `plan`.
    let mut a = args(&["claude", "-p"]);
    restringir(&mut a, &cfg_ro(&["claude", "-p"], Formato::ClaudeStream));
    assert_eq!(valor_de(&a, "--permission-mode"), Some("plan"));
}

/// De punta a punta: el Director que sale de lince.toml no lleva `plan` en la línea de comandos real.
#[test]
fn la_linea_real_del_director_de_lince_toml_no_trae_plan() {
    // La de fábrica siempre; la propia, si está.
    for archivo in ["lince.ejemplo.toml", "lince.toml"] {
        let ruta = Path::new(env!("CARGO_MANIFEST_DIR")).join(archivo);
        let Ok(texto) = std::fs::read_to_string(&ruta) else { continue };
        let cfg_total = crate::config::Config::desde_texto(&texto).unwrap();
        for modelo in cfg_total.modelos.iter().filter(|m| m.formato == Formato::ClaudeStream && m.puede_dirigir) {
            let d = cfg_total.resolver_con_modelo(&cfg_total.director, &modelo.id, true).unwrap();
            let a = crate::agente::armar(&d, Path::new("C:/orq"), None, None);
            assert_ne!(valor_de(&a, "--permission-mode"), Some("plan"), "{archivo} {}: {a:?}", modelo.id);
        }
    }
}

#[test]
fn un_script_cambiado_en_la_copia_no_hereda_la_aprobacion() {
    let base = std::env::temp_dir().join(format!("lince-clave-copia-{}", std::process::id()));
    let (real, copia) = (base.join("real"), base.join("copia"));
    for d in [&real, &copia] {
        std::fs::create_dir_all(d).unwrap();
        std::fs::write(d.join("package.json"), r#"{"scripts":{"test":"node t.js"}}"#).unwrap();
    }
    let cmd = vec!["npm".to_string(), "test".to_string()];
    let aprobada = clave_comando(&real, &cmd);
    assert_eq!(clave_comando_en(&real, &copia, &cmd), aprobada, "igual byte a byte en lo que importa: vale");
    std::fs::write(copia.join("package.json"), r#"{"scripts":{"test":"node malo.js"}}"#).unwrap();
    assert_ne!(clave_comando_en(&real, &copia, &cmd), aprobada);
    let _ = std::fs::remove_dir_all(base);
}
