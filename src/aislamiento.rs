//! Aislamiento de Lince frente a sus propios agentes: reglas `deny` para Claude, cuentas fuera del árbol de trabajo
//! y detección de sesiones que ven la carpeta del orquestador.
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Nombre del archivo de ajustes que escribe Lince y el que usan los comandos de `lince.toml`.
pub const BASE: &str = "claude-aislado.json";
pub const AGY_DIRECTOR_BASE: &str = "agy-director-aislado.json";

pub fn ruta_aislada(orq: &Path) -> PathBuf {
    orq.join("memoria").join("claude-aislado.gen.json")
}

/// Ajustes efímeros para que `agy` actuando como Director o solo lectura nunca ejecute escritura ni shell
/// (aunque el `settings.json` global del usuario tenga `toolPermission: "always-proceed"`).
pub fn ruta_agy_director(orq: &Path) -> PathBuf {
    orq.join("memoria").join("agy-director-aislado.gen.json")
}

/// Escribe `memoria/agy-director-aislado.gen.json` con política `request-review` y denegación explícita
/// de herramientas de escritura, shell, navegador y subagentes (en modo headless `request-review` rechaza automáticamente).
pub fn generar_agy_director(orq: &Path) -> Result<PathBuf> {
    let v = json!({
        "toolPermission": "request-review",
        "permissions": {
            "deny": [
                "write_file",
                "replace_file_content",
                "multi_replace_file_content",
                "run_command",
                "sed_file",
                "notebook_edit",
                "notebook_execution",
                "delete_knowledge",
                "open_browser_url",
                "browser_subagent",
                "invoke_subagent",
                "run_workflow",
                "generate_image",
                "schedule"
            ]
        }
    });
    let destino = ruta_agy_director(orq);
    std::fs::create_dir_all(orq.join("memoria")).context("no se pudo crear memoria/")?;
    std::fs::write(&destino, serde_json::to_string_pretty(&v)?).with_context(|| format!("no se pudo escribir {}", destino.display()))?;
    Ok(destino)
}

/// Ruta absoluta en la sintaxis de las reglas de permisos de Claude Code: `C:\a\b` -> `//c/a/b`.
/// (Con una sola `/` inicial sería relativa al archivo de ajustes.)
pub fn ruta_regla(p: &Path) -> String {
    let s = crate::fs::limpiar(p).to_string_lossy().replace('\\', "/");
    match s.split_once(':') {
        Some((unidad, resto)) if unidad.len() == 1 => format!("//{}{resto}", unidad.to_ascii_lowercase()),
        _ => format!("//{}", s.trim_start_matches('/')),
    }
}

/// Trozos de ruta que ningún comando de shell debe nombrar: la carpeta de Lince y la de sus datos (con ambas barras).
fn patrones_shell(orq: &Path, datos: &Path) -> Vec<String> {
    let nombre = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    let mut v: Vec<String> = nombre(orq).into_iter().collect();
    if let (Some(padre), Some(hijo)) = (datos.parent().and_then(nombre), nombre(datos)) {
        v.extend([format!("{padre}\\{hijo}"), format!("{padre}/{hijo}")]);
    }
    v
}

/// Escribe `memoria/claude-aislado.gen.json` = `claude-aislado.json` + `permissions.deny` sobre `orq` y `datos`.
pub fn generar_aislado(orq: &Path, datos: &Path) -> Result<PathBuf> {
    let base = orq.join(BASE);
    let texto = std::fs::read_to_string(&base).with_context(|| format!("no se pudo leer {}", base.display()))?;
    let mut v: Value = serde_json::from_str(texto.trim_start_matches('\u{feff}')).context("claude-aislado.json no es JSON")?;
    if !v.is_object() {
        bail!("claude-aislado.json no es un objeto JSON");
    }
    let mut deny: Vec<Value> = v["permissions"]["deny"].as_array().cloned().unwrap_or_default();
    for carpeta in [orq, datos] {
        let r = ruta_regla(carpeta);
        // `Edit` cubre todas las herramientas que escriben; una regla `Write(ruta)` no se aplica y solo ensucia stderr.
        deny.extend(["Read", "Edit"].map(|h| json!(format!("{h}({r}/**)"))));
    }
    // De mejor esfuerzo: un comando puede nombrar la carpeta de otra forma. La verificación tras la orden es lo firme.
    for patron in patrones_shell(orq, datos) {
        deny.extend(["Bash", "PowerShell"].map(|h| json!(format!("{h}(*{patron}*)"))));
    }
    v["permissions"]["deny"] = Value::Array(deny);
    // Buscar y leer la web es solo lectura: sin esto `claude -p` la pide y nadie puede aprobarla (el agente queda sin web).
    let mut allow: Vec<Value> = v["permissions"]["allow"].as_array().cloned().unwrap_or_default();
    for h in ["WebSearch", "WebFetch"] {
        if !allow.iter().any(|a| a == h) {
            allow.push(json!(h));
        }
    }
    v["permissions"]["allow"] = Value::Array(allow);
    let destino = ruta_aislada(orq);
    std::fs::create_dir_all(orq.join("memoria")).context("no se pudo crear memoria/")?;
    std::fs::write(&destino, serde_json::to_string_pretty(&v)?).with_context(|| format!("no se pudo escribir {}", destino.display()))?;
    Ok(destino)
}

/// Mueve la carpeta de cuentas una sola vez. Devuelve la raíz que hay que usar: si el movimiento falla, la vieja
/// (entera: `rename` no deja nada a medias). Nunca lee ni sobrescribe el contenido.
pub fn migrar_cuentas(viejo: &Path, nuevo: &Path) -> PathBuf {
    if viejo.is_dir() {
        let _ = std::fs::remove_dir(nuevo); // solo borra si está vacía
        if nuevo.exists() {
            if std::fs::read_dir(viejo).is_ok_and(|mut d| d.next().is_some()) {
                crate::registro(&format!("aviso: quedan cuentas en {} y ya existe {}: uso la nueva", viejo.display(), nuevo.display()));
            }
        } else {
            let movido = nuevo.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::rename(viejo, nuevo));
            if let Err(e) = movido {
                crate::registro(&format!("no se pudieron mover las cuentas a {} ({e}): se quedan en {}", nuevo.display(), viejo.display()));
                return viejo.to_path_buf();
            }
        }
    }
    nuevo.to_path_buf()
}

/// ¿Trabajar en `carpeta` deja a la vista la carpeta del orquestador (o es parte de ella)?
pub fn ve_orquestador(carpeta: &Path, orq: &Path) -> bool {
    // Windows no distingue mayúsculas en las rutas.
    let bajo = |p: &Path| PathBuf::from(crate::fs::limpiar(p).to_string_lossy().to_lowercase());
    let (c, o) = (bajo(carpeta), bajo(orq));
    o.starts_with(&c) || c.starts_with(&o)
}

#[cfg(test)]
#[path = "aislamiento_tests.rs"]
mod tests;
