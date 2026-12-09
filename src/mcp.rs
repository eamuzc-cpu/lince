//! MCP: lista de los que tiene Claude (`claude mcp list`), definiciones de usuario y asignación por agente.
use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::{Value, json};
use std::{collections::HashMap, path::Path, process::Stdio, time::Duration};
use tokio::process::Command;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct McpInfo {
    pub nombre: String,
    /// "claude.ai" | "plugin" | "usuario"
    pub origen: String,
    pub destino: String,
    /// "ok" | "auth" | "fallo" | "desconocido"
    pub estado: String,
    pub detalle: String,
}

fn origen_de(nombre: &str) -> &'static str {
    if nombre.starts_with("claude.ai ") {
        "claude.ai"
    } else if nombre.starts_with("plugin:") {
        "plugin"
    } else {
        "usuario"
    }
}

/// Parsea la salida de `claude mcp list`. Cada línea útil es `nombre: destino - ✔ Connected`.
/// El nombre puede tener `:` (plugin:figma:figma) y espacios (claude.ai Canva), así que se parte
/// en el primer ": " y el estado en el último " - ".
pub fn parsear_lista(texto: &str) -> Vec<McpInfo> {
    texto
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let (nombre, resto) = l.split_once(": ")?;
            let (destino, detalle) = resto.rsplit_once(" - ")?;
            let detalle = detalle.trim();
            let estado = if detalle.starts_with('✔') || (detalle.contains("Connected") && !detalle.contains("Failed")) {
                "ok"
            } else if detalle.starts_with('!') || detalle.contains("authentication") {
                "auth"
            } else if detalle.starts_with('✘') || detalle.contains("Failed") {
                "fallo"
            } else {
                return None; // no es una línea de servidor (p. ej. un aviso)
            };
            Some(McpInfo {
                nombre: nombre.trim().to_string(),
                origen: origen_de(nombre.trim()).to_string(),
                destino: destino.trim().to_string(),
                estado: estado.to_string(),
                detalle: detalle.trim_start_matches(['✔', '!', '✘', ' ']).to_string(),
            })
        })
        .collect()
}

/// Ejecuta `claude mcp list` (tarda ~10-20 s).
pub async fn listar_claude(cwd: &Path) -> Result<Vec<McpInfo>> {
    let mut cmd = Command::new(crate::robustez::resolver_programa("claude"));
    cmd.args(["mcp", "list"]).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let salida = tokio::time::timeout(Duration::from_secs(90), cmd.output())
        .await
        .context("`claude mcp list` tardó más de 90 s")?
        .context("no se pudo ejecutar `claude mcp list`")?;
    Ok(parsear_lista(&String::from_utf8_lossy(&salida.stdout)))
}

/// Definiciones reales de MCP de usuario en ~/.claude.json: `mcpServers` y `projects.<carpeta>.mcpServers`.
pub fn definiciones_usuario(home: &Path, proyecto: &Path) -> HashMap<String, Value> {
    let Ok(txt) = std::fs::read_to_string(home.join(".claude.json")) else { return HashMap::new() };
    let Ok(v) = serde_json::from_str::<Value>(&txt) else { return HashMap::new() };
    let mut out = HashMap::new();
    let mut tomar = |m: &Value| {
        for (k, def) in m.as_object().into_iter().flatten() {
            out.insert(k.clone(), def.clone());
        }
    };
    tomar(&v["mcpServers"]);
    // Las rutas de `projects` usan / o \ según quién las escribió: se compara normalizado.
    let norm = |s: &str| s.replace('\\', "/").trim_end_matches('/').to_lowercase();
    let buscada = norm(&proyecto.to_string_lossy());
    for (ruta, p) in v["projects"].as_object().into_iter().flatten() {
        if norm(ruta) == buscada {
            tomar(&p["mcpServers"]);
        }
    }
    out
}

/// Solo letras, números, `_`, `-` y `.`: el nombre acaba siendo parte de un nombre de archivo.
pub fn nombre_valido(n: &str) -> bool {
    !n.is_empty() && n.len() <= 64 && !n.starts_with('.') && n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Escribe `mcp/<nombre>.json` con la definición real.
pub async fn escribir_archivo(orq: &Path, nombre: &str, def: &Value) -> Result<()> {
    if !nombre_valido(nombre) {
        bail!("nombre de MCP no válido para archivo: {nombre}");
    }
    let dir = orq.join("mcp");
    tokio::fs::create_dir_all(&dir).await.context("no se pudo crear mcp/")?;
    let cuerpo = serde_json::to_string_pretty(&json!({"mcpServers": {nombre: def}}))?;
    tokio::fs::write(dir.join(format!("{nombre}.json")), cuerpo).await.context("no se pudo escribir el json del MCP")
}

/// Agrega o quita `mcp` de la lista `mcp` del agente `agente` en el texto de lince.toml, conservando comentarios.
pub fn asignar_en_texto(texto: &str, agente: &str, mcp: &str, activo: bool) -> Result<String> {
    let mut doc: toml_edit::DocumentMut = texto.parse().context("lince.toml no es TOML válido")?;
    let tabla = doc["agentes"]
        .as_array_of_tables_mut()
        .and_then(|t| t.iter_mut().find(|t| t.get("id").and_then(|i| i.as_str()) == Some(agente)))
        .with_context(|| format!("agente '{agente}' no existe en lince.toml"))?;
    let mut nombres: Vec<String> =
        tabla.get("mcp").and_then(|m| m.as_array()).into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
    nombres.retain(|n| n != mcp);
    if activo {
        nombres.push(mcp.to_string());
    }
    // Se edita el arreglo existente en sitio para conservar el comentario de la misma línea.
    if let Some(arr) = tabla.get_mut("mcp").and_then(|i| i.as_array_mut()) {
        arr.clear();
        nombres.iter().for_each(|n| arr.push(n.as_str()));
    } else {
        let mut arr = toml_edit::Array::new();
        nombres.iter().for_each(|n| arr.push(n.as_str()));
        tabla["mcp"] = toml_edit::value(arr);
    }
    Ok(doc.to_string())
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
