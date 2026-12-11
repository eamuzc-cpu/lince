//! Permisos reales: `solo_lectura` traducido a flags de cada CLI, y aprobación de los comandos de la vista previa.
use crate::config::{AgenteCfg, Formato};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;

const PROHIBIDAS: [&str; 5] = ["Edit", "Write", "NotebookEdit", "Bash", "PowerShell"];

fn tallo(arg: &str) -> String {
    Path::new(arg).file_stem().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

fn es_agy(cfg: &AgenteCfg) -> bool {
    cfg.formato == Formato::AgyStream || cfg.comando.first().is_some_and(|p| tallo(p) == "agy")
}

/// ¿La CLI de este agente impide de verdad escribir cuando va en solo lectura? (Comprobado a mano: `claude
/// --permission-mode plan` y `agy --mode plan` / `--settings request-review` no escriben. De `opencode --agent plan` no hay garantía.)
pub fn garantiza_solo_lectura(cfg: &AgenteCfg) -> bool {
    cfg.formato == Formato::ClaudeStream || es_agy(cfg)
}

/// Se añade al final del pedido. En modo plan, `agy` a veces entrega un «plan» y pide aprobación en vez de responder.
pub fn nota_solo_lectura(cfg: &AgenteCfg) -> &'static str {
    if cfg.solo_lectura && cfg.formato != Formato::ClaudeStream && cfg.formato != Formato::AgyStream {
        "\n\nModo solo lectura: responde TODO directamente en este mensaje. No redactes un plan de implementación, no crees archivos y no pidas aprobación."
    } else {
        ""
    }
}

/// Deja `flag valor` una sola vez: sustituye el valor o inserta el par en `en`.
fn fijar(args: &mut Vec<String>, flag: &str, valor: &str, en: usize) {
    match args.iter().position(|a| a == flag) {
        Some(i) if i + 1 < args.len() => args[i + 1] = valor.into(),
        Some(_) => args.push(valor.into()),
        None => {
            let en = en.min(args.len());
            args.splice(en..en, [flag.to_string(), valor.to_string()]);
        }
    }
}

/// Añade a la línea de comandos lo que impide escribir. No hace nada si el agente puede editar.
pub fn restringir(args: &mut Vec<String>, cfg: &AgenteCfg) {
    if !cfg.solo_lectura {
        return;
    }
    if cfg.formato == Formato::ClaudeStream {
        // El Director Claude ya va sin herramientas (`--tools ""`) y se marca solo_lectura al resolver su modelo (v16): en `plan`
        // Claude se pone a «planear» y contesta que no puede editar. Él delega, así que va en `dontAsk`; los demás, en `plan`.
        // Con MCP también `dontAsk`: `plan` bloquea toda herramienta MCP aunque esté en --allowedTools (comprobado con la CLI);
        // la escritura sigue cerrada por la lista de prohibidas de abajo.
        let sin_plan = cfg.es_director || cfg.id == "director" || !cfg.mcp.is_empty();
        fijar(args, "--permission-mode", if sin_plan { "dontAsk" } else { "plan" }, args.len());
        let actual = args.iter().position(|a| a == "--disallowedTools").and_then(|i| args.get(i + 1)).cloned().unwrap_or_default();
        let mut lista: Vec<&str> = actual.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        for h in PROHIBIDAS {
            if !lista.contains(&h) {
                lista.push(h);
            }
        }
        fijar(args, "--disallowedTools", &lista.join(","), args.len());
    } else if es_agy(cfg) {
        args.retain(|a| a != "--dangerously-skip-permissions");
        // En `AgyStream` el aislamiento va por `--settings agy-director-aislado.gen.json` (y sin `--disable-slash-commands`+`--mode plan`).
        if cfg.formato != Formato::AgyStream {
            fijar(args, "--mode", "plan", 1);
        }
    } else if args.iter().any(|a| tallo(a) == "opencode")
        && let Some(run) = args.iter().position(|a| a == "run")
    {
        args.retain(|a| a != "--auto"); // sin --auto, lo que el agente «plan» pregunte se rechaza
        let run = args.iter().position(|a| a == "run").unwrap_or(run);
        fijar(args, "--agent", "plan", run + 1);
    }
}

// ---------- vista previa: aprobación de comandos ----------

fn scripts_de(carpeta: &Path, comando: &[String]) -> Option<Value> {
    if !comando.first().is_some_and(|p| matches!(tallo(p).as_str(), "npm" | "pnpm" | "yarn" | "bun")) {
        return None;
    }
    let texto = std::fs::read_to_string(carpeta.join("package.json")).ok()?;
    let v: Value = serde_json::from_str(texto.trim_start_matches('\u{feff}')).ok()?;
    v.get("scripts").cloned()
}

/// Lo que ejecuta de verdad un `npm run x` (o `npm start`), para enseñarlo antes de aprobar.
pub fn detalle_scripts(carpeta: &Path, comando: &[String]) -> Option<String> {
    let scripts = scripts_de(carpeta, comando)?;
    let nombre = comando.iter().skip(1).find(|a| *a != "run" && !a.starts_with('-'))?;
    let lineas: Vec<String> = [format!("pre{nombre}"), nombre.clone(), format!("post{nombre}")]
        .iter()
        .filter_map(|n| scripts[n.as_str()].as_str().map(|s| format!("{n}: {s}")))
        .collect();
    (!lineas.is_empty()).then(|| lineas.join("\n"))
}

/// Huella de «esto se va a ejecutar aquí». Con npm entran los scripts: cambiar `package.json` obliga a aprobar de nuevo.
pub fn clave_comando(carpeta: &Path, comando: &[String]) -> String {
    clave_comando_en(carpeta, carpeta, comando)
}

/// La de un comando aprobado en `aprobada_en` que va a correr en `corre_en` (la copia de un sistema): los scripts que
/// cuentan son los que se van a ejecutar, así que uno cambiado en la copia pide aprobación otra vez.
pub fn clave_comando_en(aprobada_en: &Path, corre_en: &Path, comando: &[String]) -> String {
    let partes = serde_json::json!([aprobada_en.to_string_lossy(), comando, scripts_de(corre_en, comando)]);
    Sha256::digest(partes.to_string().as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn leer_aprobados(orq: &Path) -> Vec<String> {
    std::fs::read_to_string(orq.join("memoria").join("dev-aprobados.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Las aprobaciones viven en `memoria/` del orquestador, nunca dentro del proyecto.
pub fn aprobado(orq: &Path, clave: &str) -> bool {
    leer_aprobados(orq).iter().any(|c| c == clave)
}

pub fn aprobar(orq: &Path, clave: &str) -> std::io::Result<()> {
    let mut lista = leer_aprobados(orq);
    if lista.iter().any(|c| c == clave) {
        return Ok(());
    }
    lista.push(clave.to_string());
    std::fs::create_dir_all(orq.join("memoria"))?;
    std::fs::write(orq.join("memoria").join("dev-aprobados.json"), serde_json::to_string_pretty(&lista)?)
}

#[cfg(test)]
#[path = "permisos_tests.rs"]
mod tests;
