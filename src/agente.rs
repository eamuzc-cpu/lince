//! Lanzar un CLI como proceso hijo, leer su stdout línea a línea y emitir eventos.
use crate::{
    config::{AgenteCfg, Entrada, Formato},
    cuentas::{self, Cuenta, Cupo, Fallo, Limite, UsoEvento},
    sesiones::Sesion,
};
use serde_json::{Value, json};
use std::{collections::VecDeque, path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
};

#[derive(Debug, Default)]
pub struct Salida {
    pub ok: bool,
    pub texto: String,
    pub sesion: Option<String>,
    /// Si `!ok`: por qué falló.
    pub motivo: String,
    /// El agente necesita a una persona: hubo permisos denegados, timeout o ninguna cuenta disponible.
    pub ayuda: bool,
    /// Herramientas cuyo permiso se denegó (claude-stream `permission_denials`).
    pub denegados: Vec<String>,
    /// Falló porque la cuenta alcanzó su límite de uso.
    pub limite: Option<Limite>,
    /// Falló porque la cuenta no tiene sesión iniciada.
    pub sin_sesion: bool,
    /// Tokens y costo de la llamada (línea `result`).
    pub uso: Option<UsoEvento>,
    /// Último cupo reportado por la CLI.
    pub cupo: Option<Cupo>,
    /// Código de salida de un proceso que falló (`None`: no llegó a lanzarse o no terminó).
    pub codigo: Option<i32>,
    /// Id de la cuenta con la que se hizo la llamada (lo rellena `cuentas::Ronda`).
    pub cuenta: Option<String>,
    /// Cuánto tardó el proceso.
    pub ms: Option<u64>,
}

impl Salida {
    fn fallo(motivo: impl Into<String>) -> Self {
        Self { motivo: motivo.into(), ..Self::default() }
    }
}

/// Una línea de stdout de `claude --output-format stream-json`, ya interpretada.
#[derive(Debug, PartialEq)]
pub enum Linea {
    Sesion(String),
    Texto(String),
    /// Trozo de texto mientras se genera (`--include-partial-messages`).
    Delta(String),
    Herramienta { nombre: String, detalle: String },
    Final { texto: Option<String>, sesion: Option<String>, error: bool, denegados: Vec<String> },
    /// Solo si la línea `result` trae `usage`.
    Uso(UsoEvento),
    /// `rate_limit_event`: sale también cuando todo va bien; solo `rechazado` es un límite.
    Cupo(Cupo),
    /// `api_error` de una línea `result` (p. ej. `no_credential`).
    ErrorApi(String),
    Crudo(String),
}

fn uso_de(v: &Value) -> Option<UsoEvento> {
    let u = v["usage"].as_object()?;
    let n = |o: &serde_json::Map<String, Value>, k: &str| o.get(k).and_then(Value::as_u64).unwrap_or(0);
    let por_modelo = v["modelUsage"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(m, x)| {
            let o = x.as_object()?;
            Some((m.clone(), n(o, "inputTokens") + n(o, "cacheReadInputTokens") + n(o, "cacheCreationInputTokens"), n(o, "outputTokens"), x["costUSD"].as_f64().unwrap_or(0.0)))
        })
        .collect();
    Some(UsoEvento {
        tokens_in: n(u, "input_tokens") + n(u, "cache_creation_input_tokens") + n(u, "cache_read_input_tokens"),
        tokens_out: n(u, "output_tokens"),
        costo_usd: v["total_cost_usd"].as_f64().unwrap_or(0.0),
        por_modelo,
    })
}

pub fn recortar(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.to_string() } else { format!("{}…", s.chars().take(max).collect::<String>()) }
}

fn resumen_input(input: &Value) -> String {
    let clave = ["command", "file_path", "path", "pattern", "url", "query", "description", "prompt"]
        .iter()
        .find_map(|k| input[*k].as_str());
    let primera = || input.as_object()?.values().find_map(Value::as_str);
    recortar(clave.or_else(primera).unwrap_or(""), 120)
}

pub fn parsear_linea(linea: &str) -> Vec<Linea> {
    let v = match serde_json::from_str::<Value>(linea) {
        Ok(v) if v.is_object() => v,
        _ => return vec![Linea::Crudo(linea.to_string())],
    };
    let cadena = |x: &Value| x.as_str().map(str::to_string);
    match v["type"].as_str() {
        Some("system") if v["subtype"] == "init" => cadena(&v["session_id"]).map(Linea::Sesion).into_iter().collect(),
        Some("assistant") => v["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|b| match b["type"].as_str() {
                Some("text") => cadena(&b["text"]).map(Linea::Texto),
                Some("tool_use") => Some(Linea::Herramienta {
                    nombre: b["name"].as_str().unwrap_or("?").to_string(),
                    detalle: resumen_input(&b["input"]),
                }),
                _ => None,
            })
            .collect(),
        Some("result") => {
            let mut out = vec![Linea::Final {
                texto: cadena(&v["result"]),
                sesion: cadena(&v["session_id"]),
                error: v["is_error"].as_bool().unwrap_or(false),
                denegados: v["permission_denials"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|d| d["tool_name"].as_str().unwrap_or("?").to_string())
                    .collect(),
            }];
            out.extend(uso_de(&v).map(Linea::Uso));
            out.extend(cadena(&v["api_error"]).map(Linea::ErrorApi));
            out
        }
        Some("stream_event") => {
            let d = &v["event"]["delta"];
            if v["event"]["type"] == "content_block_delta" && d["type"] == "text_delta" {
                cadena(&d["text"]).map(Linea::Delta).into_iter().collect()
            } else {
                vec![]
            }
        }
        Some("rate_limit_event") => {
            let i = &v["rate_limit_info"];
            vec![Linea::Cupo(Cupo {
                rechazado: matches!(i["status"].as_str(), Some("rejected" | "blocked")),
                utilizacion: i["utilization"].as_f64(),
                reinicia: i["resetsAt"].as_u64(),
            })]
        }
        _ => vec![],
    }
}

/// Envuelve un prompt para `agy --input-format stream-json` (un mensaje NDJSON por línea + EOF).
pub fn envolver_stdin_agy(texto: &str) -> String {
    format!("{}\n", json!({"event": "user", "message": {"content": texto}}))
}

fn uso_agy(u: &Value) -> Option<UsoEvento> {
    let o = u.as_object()?;
    let n = |k: &str| o.get(k).and_then(Value::as_u64).unwrap_or(0);
    let tokens_in = n("input_tokens") + n("cache_read_tokens");
    let tokens_out = n("output_tokens") + n("thinking_tokens");
    (tokens_in > 0 || tokens_out > 0).then(|| UsoEvento { tokens_in, tokens_out, costo_usd: 0.0, por_modelo: vec![] })
}

/// Interpreta una línea NDJSON de `agy --output-format stream-json`.
/// Nota: `result.usage` en `agy` es acumulado entre turnos con `--resume`; el consumo de ESTE turno viene en `step_update.usage`.
pub fn parsear_linea_agy(linea: &str) -> Vec<Linea> {
    let v = match serde_json::from_str::<Value>(linea) {
        Ok(v) if v.is_object() => v,
        _ => return vec![Linea::Crudo(linea.to_string())],
    };
    let cadena = |x: &Value| x.as_str().filter(|s| !s.is_empty()).map(str::to_string);
    match v["event"].as_str() {
        Some("init") => cadena(&v["conversation_id"]).map(Linea::Sesion).into_iter().collect(),
        Some("step_update") => {
            let su = &v["step_update"];
            let mut out = vec![];
            let tipo = su["step_type"].as_str().unwrap_or("");
            if tipo == "agent_response" {
                if let Some(d) = su["text_delta"].as_str().filter(|s| !s.is_empty()) {
                    out.push(Linea::Delta(d.to_string()));
                }
                if let Some(u) = uso_agy(&su["usage"]) {
                    out.push(Linea::Uso(u));
                }
            } else if !tipo.is_empty()
                && !matches!(tipo, "user_input" | "system_message")
                && su["state"].as_str() == Some("ACTIVE")
            {
                let detalle = su["tool_name"].as_str().or_else(|| su["description"].as_str()).unwrap_or("");
                out.push(Linea::Herramienta { nombre: tipo.to_string(), detalle: recortar(detalle, 120) });
            }
            out
        }
        Some("result") => {
            let res = &v["result"];
            let error = res["status"].as_str().is_some_and(|s| s.eq_ignore_ascii_case("error"));
            let mut out = vec![Linea::Final {
                texto: res["response"].as_str().map(str::to_string),
                sesion: cadena(&res["conversation_id"]),
                error,
                denegados: vec![],
            }];
            if let Some(err) = cadena(&res["error"]) {
                out.push(Linea::ErrorApi(err));
            }
            out
        }
        _ => vec![],
    }
}

/// Reemplaza `{clave}` por su valor en cada argumento.
pub fn sustituir(args: &[String], vars: &[(&str, &str)]) -> Vec<String> {
    args.iter()
        .map(|a| vars.iter().fold(a.clone(), |acc, (k, v)| acc.replace(&format!("{{{k}}}"), v)))
        .collect()
}

/// Arma la línea de comandos: sustituciones, `--mcp-config` por cada MCP y `reanudar` si hay sesión.
/// El prompt nunca va aquí: entra por stdin o por un archivo (`archivo`).
pub fn armar(cfg: &AgenteCfg, orq: &Path, sesion: Option<&str>, archivo: Option<&Path>) -> Vec<String> {
    let orq_s = orq.to_string_lossy();
    let arch = archivo.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let corto = if archivo.is_some() { format!("Lee el archivo {arch} y haz lo que pide.") } else { String::new() };
    let vars = [("orq", orq_s.as_ref()), ("sesion", sesion.unwrap_or("")), ("archivo", &arch), ("pedido_corto", &corto)];
    let mut args = sustituir(&cfg.comando, &vars);
    if cfg.formato == Formato::ClaudeStream {
        // Los agentes Claude van con los ajustes generados, que les prohíben leer o tocar Lince.
        let aislado = crate::aislamiento::ruta_aislada(orq).to_string_lossy().into_owned();
        match args.iter().position(|a| a == "--settings") {
            Some(i) => {
                if let Some(v) = args.get_mut(i + 1).filter(|v| v.ends_with(crate::aislamiento::BASE)) {
                    *v = aislado;
                }
            }
            None => args.extend(["--settings".into(), aislado]),
        }
        for m in &cfg.mcp {
            args.push("--mcp-config".into());
            args.push(orq.join("mcp").join(format!("{m}.json")).to_string_lossy().into_owned());
        }
    } else if cfg.formato == Formato::AgyStream {
        if !args.iter().any(|a| a == "--output-format") {
            args.extend(["--output-format".into(), "stream-json".into()]);
        }
        if cfg.entrada == Entrada::Stdin && !args.iter().any(|a| a == "--input-format") {
            args.extend(["--input-format".into(), "stream-json".into()]);
        }
        // Aislamiento de `agy` como Director o solo lectura: bloquea escritura/shell vía `--settings`.
        if cfg.id == "director" || cfg.solo_lectura {
            let aislado = crate::aislamiento::ruta_agy_director(orq);
            if !aislado.is_file() {
                let _ = crate::aislamiento::generar_agy_director(orq);
            }
            let aislado_s = aislado.to_string_lossy().into_owned();
            match args.iter().position(|a| a == "--settings") {
                Some(i) => {
                    if let Some(v) = args.get_mut(i + 1).filter(|v| v.ends_with(crate::aislamiento::AGY_DIRECTOR_BASE)) {
                        *v = aislado_s;
                    }
                }
                None => args.extend(["--settings".into(), aislado_s]),
            }
        }
    }
    crate::permisos::restringir(&mut args, cfg);
    if sesion.is_some() {
        args.extend(sustituir(&cfg.reanudar, &vars));
    }
    args
}

pub fn limpiar_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            if it.peek() == Some(&'[') {
                it.next();
                for d in it.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

/// Lee `r` línea a línea (tolerando bytes no UTF-8) y llama a `f` por cada una.
pub(crate) async fn por_lineas<R: AsyncReadExt + Unpin>(r: R, mut f: impl FnMut(String)) {
    let mut lector = BufReader::new(r);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match lector.read_until(b'\n', &mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(_) => f(String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string()),
        }
    }
}

/// Ejecuta el comando ya armado. Emite `log`/`herramienta`; los `estado` los emite quien llama.
pub async fn correr(ses: &Sesion, cfg: &AgenteCfg, args: Vec<String>, stdin: Option<String>) -> Salida {
    correr_con(ses, cfg, args, stdin, None).await
}

/// Como `correr`, con la cuenta de Claude elegida: su carpeta va en `CLAUDE_CONFIG_DIR` (la principal usa la normal).
pub async fn correr_con(ses: &Sesion, cfg: &AgenteCfg, args: Vec<String>, stdin: Option<String>, cuenta: Option<&Cuenta>) -> Salida {
    #[cfg(debug_assertions)]
    if let Some(r) = cuenta.and_then(simular_limite) {
        ses.log(&cfg.id, &format!("(simulación) la cuenta {} alcanzó su límite", cuenta.map(|c| c.nombre.as_str()).unwrap_or("?")));
        return r;
    }
    let inicio = std::time::Instant::now();
    let mut salida = correr_interno(ses, cfg, args, stdin, cuenta).await;
    salida.ms = u64::try_from(inicio.elapsed().as_millis()).ok();
    if !salida.ok {
        ses.log(&cfg.id, &format!("✗ {}", recortar(&salida.motivo, 500)));
    }
    salida
}

/// Solo en debug: `LINCE_SIMULAR_LIMITE=<id de cuenta>` devuelve un límite sintético ANTES de lanzar el proceso.
#[cfg(debug_assertions)]
fn simular_limite(c: &Cuenta) -> Option<Salida> {
    let ids = std::env::var("LINCE_SIMULAR_LIMITE").ok()?;
    ids.split(',').any(|i| i.trim() == c.id).then(|| {
        let hasta = crate::memoria::unix_secs() + 120; // vuelve sola a los 2 min: así se ve también la reactivación
        Salida { motivo: format!("Claude AI usage limit reached|{hasta}"), limite: Some(Limite { hasta: Some(hasta) }), ..Salida::default() }
    })
}

/// ¿Una variable de entorno que no debe heredar el agente? (`*_API_KEY`, `*_TOKEN`, `*SECRET*`).
pub fn sensible(nombre: &str, permitidas: &[String]) -> bool {
    let n = nombre.to_ascii_uppercase();
    (n.ends_with("_API_KEY") || n.ends_with("_TOKEN") || n.contains("SECRET")) && !permitidas.iter().any(|p| p.eq_ignore_ascii_case(nombre))
}

/// Servidores de desarrollo y pruebas: en Linux (el servidor) las llaves llegan a Lince por el entorno (`claves.env`) y no
/// son de esos procesos. En Windows se dejan: ahí Lince las guarda cifradas y lo que haya en el entorno es del usuario.
pub fn sin_llaves(cmd: &mut tokio::process::Command) {
    if cfg!(unix) {
        for (nombre, _) in std::env::vars_os() {
            if nombre.to_str().is_some_and(|n| sensible(n, &[])) {
                cmd.env_remove(&nombre);
            }
        }
    }
}

/// `opencode run` habla por defecto con un servidor de fondo que se queda con el entorno de quien lo arrancó primero: una llave
/// cambiada después no le llega (401). Con `--standalone` usa un servidor propio que hereda el entorno de ESTA ejecución,
/// así la llave de Configuración (o la variable de Windows) vale al instante. Solo si el agente declara llaves en `env_permitidas`.
pub fn privado_si_hay_llave(args: &mut Vec<String>, cfg: &AgenteCfg) {
    let es_opencode = args.iter().any(|a| std::path::Path::new(a).file_stem().is_some_and(|n| n.eq_ignore_ascii_case("opencode")));
    if cfg.env_permitidas.is_empty() || !es_opencode || args.iter().any(|a| a == "--standalone" || a == "--server") {
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "run") {
        args.insert(i + 1, "--standalone".into());
    }
}

/// Una cuenta secundaria tiene su propia carpeta de Claude: sin esto `--agent` no encuentra los de `~/.claude/agents`.
/// Se copia en cada llamada para que valga la definición de ahora.
fn llevar_agente(args: &[String], casa: &std::path::Path, cuenta: &std::path::Path) {
    let Some(nombre) = args.iter().position(|a| a == "--agent").and_then(|i| args.get(i + 1)).filter(|n| crate::mcp::nombre_valido(n)) else { return };
    let archivo = format!("{nombre}.md");
    let origen = casa.join(".claude").join("agents").join(&archivo);
    if !origen.is_file() {
        return;
    }
    let destino = cuenta.join("agents");
    if let Err(e) = std::fs::create_dir_all(&destino).and_then(|()| std::fs::copy(&origen, destino.join(&archivo))) {
        crate::registro(&format!("no se pudo llevar el agente {nombre} a la cuenta: {e}"));
    }
}

async fn correr_interno(ses: &Sesion, cfg: &AgenteCfg, args: Vec<String>, stdin: Option<String>, cuenta: Option<&Cuenta>) -> Salida {
    let mut args = args;
    privado_si_hay_llave(&mut args, cfg);
    let Some((programa, resto)) = args.split_first() else { return Salida::fallo("comando vacío") };
    // `lince` es este mismo ejecutable (p. ej. `lince --como lince-hermes …` para correr con otro usuario de Windows).
    let ruta = match (programa.as_str(), std::env::current_exe()) {
        ("lince", Ok(exe)) => exe,
        _ => crate::robustez::resolver_programa(programa),
    };
    let mut cmd = Command::new(ruta);
    cmd.args(resto)
        .current_dir(&ses.carpeta)
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // Las llaves y tokens del entorno de Lince no son de los agentes, salvo las que cada uno declare.
    for (nombre, _) in std::env::vars_os() {
        if nombre.to_str().is_some_and(|n| sensible(n, &cfg.env_permitidas)) {
            cmd.env_remove(&nombre);
        }
    }
    // Las llaves guardadas en Configuración (cifradas) valen más que la variable de Windows; solo las que este agente declara.
    if let Some(dir) = crate::llaves::dir() {
        for (nombre, llave) in crate::llaves::para_agente(&dir, &cfg.env_permitidas) {
            cmd.env(nombre, llave.secreto());
        }
    }
    if let Some(c) = cuenta {
        match c.dir_config() {
            Some(dir) => {
                if let Some(casa) = std::env::var_os("USERPROFILE") {
                    llevar_agente(&args, std::path::Path::new(&casa), dir);
                }
                cmd.env("CLAUDE_CONFIG_DIR", dir)
            }
            None => cmd.env_remove("CLAUDE_CONFIG_DIR"), // principal: por si Lince arrancó con la variable puesta
        };
    }
    // El script NVIDIA pasa lo que manda por el mismo filtro (`lince --redactar`).
    if let Ok(exe) = std::env::current_exe() {
        cmd.env("LINCE_EXE", exe);
    }
    #[cfg(unix)]
    cmd.process_group(0); // grupo propio: `matar_arbol` mata el grupo entero
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    let mut hijo = match cmd.spawn() {
        Ok(h) => h,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Salida::fallo(format!("no se encontró el comando '{programa}': ¿está instalado y en el PATH?"));
        }
        Err(e) => return Salida::fallo(format!("no se pudo lanzar '{programa}': {e}")),
    };
    // Para el monitor del sistema: este PID (y sus hijos) son del agente.
    let _registro = crate::sistema::registrar(hijo.id(), &ses.id, &cfg.id);
    let mut arbol = crate::dev::Arbol(hijo.id());

    if let (Some(texto), Some(mut si)) = (stdin, hijo.stdin.take()) {
        // Escudo de secretos: nada con forma de llave sale hacia el modelo. Se anota cuántos, nunca cuáles.
        let (limpio, ocultos) = crate::secretos::ocultar(&texto);
        if ocultos > 0 {
            ses.log(&cfg.id, &format!("escudo: oculté {ocultos} secreto(s) antes de enviar el pedido"));
        }
        let texto = limpio.into_owned();
        let envio = if cfg.formato == Formato::AgyStream { envolver_stdin_agy(&texto) } else { texto };
        tokio::spawn(async move {
            // Si el hijo muere antes de leer todo, el error de escritura no aporta: ya lo dirá su salida.
            let _ = si.write_all(envio.as_bytes()).await;
        });
    }
    let (Some(stdout), Some(stderr)) = (hijo.stdout.take(), hijo.stderr.take()) else {
        return Salida::fallo("no se pudo capturar la salida del proceso");
    };
    let err_tarea = tokio::spawn(async move {
        let mut ultimas: VecDeque<String> = VecDeque::new();
        por_lineas(stderr, |l| {
            if ultimas.len() == 8 {
                ultimas.pop_front();
            }
            ultimas.push_back(limpiar_ansi(&l));
        })
        .await;
        ultimas.into_iter().collect::<Vec<_>>().join("\n")
    });

    let (mut acumulado, mut sesion, mut final_, mut es_error) = (String::new(), None, None, false);
    let mut denegados: Vec<String> = vec![];
    // Solo el director habla con el usuario: su texto se ve mientras llega.
    let mut chat_vivo = (cfg.id == "director").then(EnVivo::default);
    let (mut uso, mut cupo, mut error_api): (Option<UsoEvento>, Option<Cupo>, Option<String>) = (None, None, None);
    let lectura = async {
        por_lineas(stdout, |linea| match cfg.formato {
            Formato::Texto => {
                let l = limpiar_ansi(&linea);
                ses.log(&cfg.id, &l);
                acumulado.push_str(&l);
                acumulado.push('\n');
            }
            Formato::AgyStream => {
                for item in parsear_linea_agy(&linea) {
                    match item {
                        Linea::Sesion(s) => sesion = Some(s),
                        Linea::Delta(t) => {
                            acumulado.push_str(&t);
                            if let Some(v) = chat_vivo.as_mut() {
                                v.parciales = true;
                                v.sumar(ses, &t);
                            }
                        }
                        Linea::Herramienta { nombre, detalle } => ses.emitir_de_orden(
                            json!({"t":"herramienta","agente":cfg.id,"nombre":nombre,"detalle":detalle}),
                        ),
                        Linea::Final { texto, sesion: s, error, denegados: d } => {
                            if let Some(t) = texto.filter(|t| !t.is_empty()) {
                                final_ = Some(t);
                            }
                            denegados = d;
                            sesion = s.or(sesion.take());
                            es_error |= error;
                        }
                        Linea::Uso(u) => match uso.as_mut() {
                            Some(acc) => {
                                acc.tokens_in += u.tokens_in;
                                acc.tokens_out += u.tokens_out;
                            }
                            None => uso = Some(u),
                        },
                        Linea::ErrorApi(e) => error_api = Some(e),
                        Linea::Crudo(l) => ses.log(&cfg.id, &l),
                        Linea::Texto(_) | Linea::Cupo(_) => {}
                    }
                }
                // Si `result` llegó sin ningún `step_update.usage`, tomar el uso de `result` como último recurso.
                if uso.is_none()
                    && let Ok(v) = serde_json::from_str::<Value>(&linea)
                    && v["event"] == "result"
                {
                    uso = uso_agy(&v["result"]["usage"]);
                }
            }
            Formato::ClaudeStream => {
                for (nombre, ruta) in crate::tocados::herramientas(&linea) {
                    crate::tocados::herramienta(ses, &cfg.id, cfg.solo_lectura, &nombre, &ruta);
                }
                for item in parsear_linea(&linea) {
                    match item {
                        Linea::Sesion(s) => {
                            // De un trabajador (corre dentro de una orden): con esto se puede retomar si Lince se cierra.
                            if crate::sesiones::ORDEN.try_with(|_| ()).is_ok() {
                                ses.emitir_de_orden(json!({"t":"sesion_agente","agente":cfg.id,"id_sesion":s,"cuenta":cuenta.map(|c| &c.id)}));
                            }
                            sesion = Some(s);
                        }
                        Linea::Texto(t) => {
                            ses.log(&cfg.id, &t);
                            acumulado.push_str(&t);
                            acumulado.push('\n');
                            // Sin trozos parciales (otra versión de la CLI): al menos bloque a bloque.
                            if let Some(v) = chat_vivo.as_mut().filter(|v| !v.parciales) {
                                v.sumar(ses, &format!("{t}\n"));
                            }
                        }
                        Linea::Delta(t) => {
                            if let Some(v) = chat_vivo.as_mut() {
                                v.parciales = true;
                                v.sumar(ses, &t);
                            }
                        }
                        Linea::Herramienta { nombre, detalle } => ses.emitir_de_orden(
                            json!({"t":"herramienta","agente":cfg.id,"nombre":nombre,"detalle":detalle}),
                        ),
                        Linea::Final { texto, sesion: s, error, denegados: d } => {
                            final_ = texto;
                            denegados = d;
                            sesion = s.or(sesion.take());
                            es_error |= error;
                        }
                        Linea::Uso(u) => uso = Some(u),
                        Linea::Cupo(c) => cupo = Some(c),
                        Linea::ErrorApi(e) => error_api = Some(e),
                        Linea::Crudo(l) => ses.log(&cfg.id, &l),
                    }
                }
            }
        })
        .await;
        hijo.wait().await
    };
    let espera = match limite(cfg) {
        Some(t) => tokio::time::timeout(t, lectura).await,
        None => Ok(lectura.await),
    };
    let estado_salida = match espera {
        Ok(r) => {
            arbol.0 = None; // terminó solo: lo que dejara corriendo no se toca
            r
        }
        Err(_) => {
            drop(arbol); // antes de matar al padre: después ya no se ven sus hijos
            // kill_on_drop también lo haría, pero así esperamos a que muera de verdad.
            let _ = hijo.kill().await;
            return Salida { ayuda: true, ..Salida::fallo(format!("timeout: más de {} s sin terminar", cfg.timeout_s)) };
        }
    };
    let stderr_cola = err_tarea.await.unwrap_or_default();
    let texto = final_.unwrap_or(acumulado).trim().to_string();
    let status = match estado_salida {
        Ok(s) => s,
        Err(e) => return Salida::fallo(format!("error esperando al proceso: {e}")),
    };
    if status.success() && !es_error {
        let ayuda = !denegados.is_empty();
        return Salida { ok: true, texto, sesion, ayuda, denegados, uso, cupo, ..Salida::default() };
    }
    // Solo una salida que YA falló se mira en busca de «límite» o «sin sesión»: un resultado correcto puede decir «429».
    let (ahora, off) = (crate::memoria::unix_secs(), cuentas::offset_local_s());
    let pista = format!("{} {} {}", error_api.as_deref().unwrap_or(""), if es_error { texto.as_str() } else { "" }, stderr_cola);
    let (mut limite, mut sin_sesion) = (None, false);
    match cuentas::clasificar(&pista, ahora, off) {
        Fallo::Limite(h) => limite = Some(Limite { hasta: h }),
        Fallo::SinSesion => sin_sesion = true,
        Fallo::Otro => {}
    }
    if let Some(c) = cupo.as_ref().filter(|c| c.rechazado) {
        limite = Some(Limite { hasta: c.reinicia.filter(|h| *h > ahora).or(limite.and_then(|l| l.hasta)) });
        sin_sesion = false;
    }
    if limite.is_none() && cfg.proveedor() == Some(crate::saldos::Proveedor::Gemini) {
        let low = pista.to_lowercase();
        if ["resource_exhausted", "quota", "rate limit", "429"].iter().any(|k| low.contains(k)) {
            limite = Some(Limite { hasta: None });
        }
    }
    let motivo = if !stderr_cola.trim().is_empty() {
        stderr_cola
    } else if let Some(e) = error_api.as_deref().filter(|s| !s.trim().is_empty()) {
        e.to_string()
    } else if !texto.is_empty() {
        texto.clone()
    } else {
        format!("terminó con {status}")
    };
    let ayuda = !denegados.is_empty();
    let codigo = status.code();
    Salida { ok: false, codigo, texto, sesion, motivo, ayuda, denegados, limite, sin_sesion, uso, cupo, ..Salida::default() }
}

/// Cuánto se espera al proceso. Claude Code trabaja sin límite (se detiene con «Cancelar»); solo el botón «Probar» (90 s o menos) lo corta.
fn limite(cfg: &AgenteCfg) -> Option<Duration> {
    (cfg.formato != Formato::ClaudeStream || cfg.timeout_s <= 90).then(|| Duration::from_secs(cfg.timeout_s))
}

/// El texto del director que se va mostrando: sin los bloques del protocolo y sin avisar en cada letra.
#[derive(Default)]
struct EnVivo {
    texto: String,
    parciales: bool,
    visto: String,
    cuando: Option<std::time::Instant>,
}

impl EnVivo {
    fn sumar(&mut self, ses: &Sesion, trozo: &str) {
        self.texto.push_str(trozo);
        if self.cuando.is_some_and(|c| c.elapsed() < Duration::from_millis(60)) {
            return; // lo que falte va con el siguiente trozo (o con el mensaje final)
        }
        let visible = crate::director::visible(&self.texto);
        if visible.is_empty() || visible == self.visto {
            return;
        }
        // El texto entero, no la diferencia: quien se conecta a mitad no necesita lo anterior.
        ses.bus.emitir(json!({"t":"chat_delta","texto":visible}));
        self.visto = visible;
        self.cuando = Some(std::time::Instant::now());
    }
}

/// ¿Este agente recibe el prompt por archivo?
pub fn por_archivo(cfg: &AgenteCfg) -> bool {
    cfg.entrada == Entrada::Archivo
}

#[cfg(test)]
mod tests {
    #[test]
    fn el_agente_pedido_viaja_a_la_cuenta_secundaria_con_su_version_de_ahora() {
        let base = std::env::temp_dir().join(format!("lince-agente-cuenta-{}-{}", std::process::id(), crate::eventos::ahora_ms()));
        let (casa, cuenta) = (base.join("casa"), base.join("cuenta"));
        std::fs::create_dir_all(casa.join(".claude").join("agents")).unwrap();
        let origen = casa.join(".claude").join("agents").join("director-x.md");
        let args: Vec<String> = ["claude", "--agent", "director-x"].map(String::from).to_vec();
        for texto in ["v1", "v2"] {
            std::fs::write(&origen, texto).unwrap();
            super::llevar_agente(&args, &casa, &cuenta);
            assert_eq!(std::fs::read_to_string(cuenta.join("agents").join("director-x.md")).unwrap(), texto);
        }
        super::llevar_agente(&["claude".into(), "--agent".into(), "..\\fuera".into()], &casa, &cuenta);
        assert_eq!(std::fs::read_dir(cuenta.join("agents")).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn linea_init() {
        let l = parsear_linea(r#"{"type":"system","subtype":"init","session_id":"abc","tools":[]}"#);
        assert_eq!(l, vec![Linea::Sesion("abc".into())]);
    }

    #[test]
    fn linea_assistant_texto_y_herramienta() {
        let l = parsear_linea(
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"hola"},
            {"type":"tool_use","name":"Read","input":{"file_path":"a.rs"}}]}}"#,
        );
        assert_eq!(
            l,
            vec![Linea::Texto("hola".into()), Linea::Herramienta { nombre: "Read".into(), detalle: "a.rs".into() }]
        );
    }

    #[test]
    fn linea_result_y_error() {
        let l = parsear_linea(r#"{"type":"result","result":"fin","session_id":"s1","is_error":true}"#);
        assert_eq!(
            l,
            vec![Linea::Final { texto: Some("fin".into()), sesion: Some("s1".into()), error: true, denegados: vec![] }]
        );
    }

    #[test]
    fn linea_result_con_permisos_denegados() {
        let l = parsear_linea(r#"{"type":"result","result":"x","permission_denials":[{"tool_name":"Bash"},{"tool_name":"Edit"}]}"#);
        assert_eq!(
            l,
            vec![Linea::Final { texto: Some("x".into()), sesion: None, error: false, denegados: vec!["Bash".into(), "Edit".into()] }]
        );
    }

    #[test]
    fn linea_no_json_y_desconocida() {
        assert_eq!(parsear_linea("hola mundo"), vec![Linea::Crudo("hola mundo".into())]);
        assert_eq!(parsear_linea("42"), vec![Linea::Crudo("42".into())]);
        assert!(parsear_linea(r#"{"type":"user","message":{}}"#).is_empty());
    }

    /// El agente de mentira guarda tal cual lo que le llega por la entrada: ahí no puede estar ni la llave guardada en
    /// Configuración (aunque no tenga forma de llave) ni otra con prefijo conocido.
    #[cfg(windows)]
    #[tokio::test]
    async fn una_llave_guardada_nunca_llega_a_la_entrada_del_agente() {
        let raiz = std::env::temp_dir().join(format!("lince-escudo-{}", std::process::id()));
        let (orq, proyecto) = (raiz.join("orq"), raiz.join("proyecto"));
        std::fs::create_dir_all(&orq).unwrap();
        std::fs::create_dir_all(&proyecto).unwrap();
        let guardada = "Zorro-azul-1987-sin-forma-de-llave";
        crate::llaves::guardar(&raiz.join("datos"), "PRUEBA_API_KEY", guardada).unwrap();
        let ses = crate::sesiones::Sesion::nueva(&orq, "sescudo".into(), "escudo".into(), proyecto, Default::default());
        let recibido = raiz.join("recibido.txt");
        let orden = format!("[IO.File]::WriteAllText('{}', [Console]::In.ReadToEnd())", recibido.display());
        let mut agente = cfg(&["powershell", "-NoProfile", "-Command", &orden], &[], Formato::Texto);
        agente.timeout_s = 60;
        let pedido = format!("usa {guardada} y también ghp_a1B2c3D4e5F6g7H8i9J0k1L2m3N4 en el commit 0123456789abcdef0123456789abcdef01234567");
        correr(&ses, &agente, agente.comando.clone(), Some(pedido)).await;
        let llego = std::fs::read_to_string(&recibido).unwrap();
        let _ = std::fs::remove_dir_all(&raiz);
        assert!(!llego.contains(guardada) && !llego.contains("a1B2c3D4"), "{llego}");
        assert_eq!(llego.matches(crate::secretos::MARCA).count(), 2, "{llego}");
        assert!(llego.contains("0123456789abcdef0123456789abcdef01234567"), "el hash de git sí llega: {llego}");
    }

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

    #[test]
    fn claude_code_no_tiene_limite_de_tiempo_y_los_demas_si() {
        let con = |formato, timeout_s| limite(&AgenteCfg { timeout_s, ..cfg(&["x"], &[], formato) });
        assert_eq!(con(Formato::ClaudeStream, 1200), None);
        assert_eq!(con(Formato::ClaudeStream, 90), Some(Duration::from_secs(90)), "«Probar» sí se corta");
        assert_eq!(con(Formato::AgyStream, 1200), Some(Duration::from_secs(1200)));
        assert_eq!(con(Formato::Texto, 900), Some(Duration::from_secs(900)));
    }

    #[test]
    fn sustitucion_y_mcp_y_reanudar() {
        let c = cfg(&["claude", "--settings", "{orq}/a.json"], &["web", "db"], Formato::ClaudeStream);
        let orq = PathBuf::from("C:/o");
        let sin = armar(&c, &orq, None, None);
        assert_eq!(&sin[..3], ["claude", "--settings", "C:/o/a.json"]);
        assert_eq!(sin.iter().filter(|a| *a == "--mcp-config").count(), 2);
        assert!(sin[4].ends_with("web.json"));
        assert!(!sin.contains(&"--resume".to_string()));
        let con = armar(&c, &orq, Some("S1"), None);
        assert_eq!(&con[con.len() - 2..], ["--resume", "S1"]);
    }

    #[test]
    fn mcp_solo_en_claude_stream_y_pedido_corto() {
        let c = cfg(&["agy", "-p", "{pedido_corto}"], &["web"], Formato::Texto);
        let a = armar(&c, Path::new("o"), None, Some(Path::new("p.md")));
        assert_eq!(a, ["agy", "-p", "Lee el archivo p.md y haz lo que pide."]);
    }

    #[test]
    fn claude_siempre_con_los_ajustes_aislados() {
        let orq = Path::new("o");
        let gen_s = crate::aislamiento::ruta_aislada(orq).to_string_lossy().into_owned();
        let con = armar(&cfg(&["claude", "--settings", "{orq}/claude-aislado.json"], &[], Formato::ClaudeStream), orq, None, None);
        assert_eq!(con, ["claude", "--settings", gen_s.as_str()]);
        let sin = armar(&cfg(&["claude"], &[], Formato::ClaudeStream), orq, None, None);
        assert_eq!(sin, ["claude", "--settings", gen_s.as_str()]);
    }

    #[test]
    fn ansi_fuera() {
        assert_eq!(limpiar_ansi("\x1b[32mok\x1b[0m\r"), "ok");
    }

    #[tokio::test]
    async fn comando_inexistente_es_fallo_claro() {
        let est = crate::sesiones::Sesion::para_tests();
        let c = cfg(&["no-existe-lince-xyz"], &[], Formato::Texto);
        let s = correr(&est, &c, c.comando.clone(), None).await;
        assert!(!s.ok);
        assert!(s.motivo.contains("no se encontró"), "{}", s.motivo);
    }

    #[tokio::test]
    async fn proceso_real_texto_y_exit_code() {
        let est = crate::sesiones::Sesion::para_tests();
        let c = cfg(&["cmd", "/C", "echo hola& exit 3"], &[], Formato::Texto);
        let s = correr(&est, &c, c.comando.clone(), None).await;
        assert!(!s.ok);
        assert_eq!(s.texto, "hola");
    }

    #[test]
    fn parsear_linea_agy_init_delta_uso_y_result() {
        let init = r#"{"event":"init","conversation_id":"conv-123","init":{"model":"gemini-4-neon-high"}}"#;
        assert_eq!(parsear_linea_agy(init), vec![Linea::Sesion("conv-123".into())]);

        let delta = r#"{"event":"step_update","step_update":{"conversation_id":"conv-123","step_index":1,"state":"ACTIVE","step_type":"agent_response","text_delta":"Hola"}}"#;
        assert_eq!(parsear_linea_agy(delta), vec![Linea::Delta("Hola".into())]);

        let done = r#"{"event":"step_update","step_update":{"conversation_id":"conv-123","step_index":1,"state":"DONE","step_type":"agent_response","text_delta":"!","usage":{"input_tokens":100,"output_tokens":20,"thinking_tokens":15,"cache_read_tokens":400}}}"#;
        let items = parsear_linea_agy(done);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0], Linea::Delta("!".into()));
        assert_eq!(items[1], Linea::Uso(UsoEvento { tokens_in: 500, tokens_out: 35, costo_usd: 0.0, por_modelo: vec![] }));

        let err = r#"{"event":"result","result":{"conversation_id":"","status":"ERROR","response":"","error":"RESOURCE_EXHAUSTED"}}"#;
        let items = parsear_linea_agy(err);
        assert_eq!(
            items,
            vec![
                Linea::Final { texto: Some(String::new()), sesion: None, error: true, denegados: vec![] },
                Linea::ErrorApi("RESOURCE_EXHAUSTED".into()),
            ]
        );
    }

    #[test]
    fn agy_stream_director_inyecta_formatos_y_aislamiento() {
        let dir = std::env::temp_dir().join(format!("lince-agy-armar-{}", std::process::id()));
        let mut c = cfg(&["agy", "--model", "gemini-4-neon-high"], &[], Formato::AgyStream);
        c.id = "director".into();
        c.solo_lectura = true;
        let args = armar(&c, &dir, Some("conv-9"), None);
        assert!(args.windows(2).any(|w| w == ["--output-format", "stream-json"]), "{args:?}");
        assert!(args.windows(2).any(|w| w == ["--input-format", "stream-json"]), "{args:?}");
        assert!(args.windows(2).any(|w| w == ["--resume", "conv-9"]), "{args:?}");
        let esperado = crate::aislamiento::ruta_agy_director(&dir).to_string_lossy().into_owned();
        assert!(args.windows(2).any(|w| w == ["--settings", esperado.as_str()]), "{args:?}");
        assert!(crate::aislamiento::ruta_agy_director(&dir).is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn envolver_stdin_agy_es_ndjson_valido() {
        let s = envolver_stdin_agy("hola\nmundo \"1\"");
        assert!(s.ends_with('\n'));
        assert_eq!(s.lines().count(), 1);
        let v: Value = serde_json::from_str(s.trim()).unwrap();
        assert_eq!(v["event"], "user");
        assert_eq!(v["message"]["content"], "hola\nmundo \"1\"");
    }
}
