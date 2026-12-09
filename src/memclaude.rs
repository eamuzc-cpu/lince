//! Memoria de Claude (CLAUDE.md, AGENTS.md, ~/.claude/projects/*/memory/*.md) y lectura segura de archivos.
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const MAX_BYTES: u64 = 200_000;

/// Carpeta de proyecto de Claude para `carpeta`: todo lo que no es alfanumérico pasa a `-`.
pub fn slug_proyecto(carpeta: &Path) -> String {
    carpeta.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

fn md_en(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "md"))
        .collect();
    v.sort();
    v
}

fn archivo_json(ruta: &Path) -> Value {
    json!({"nombre": ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), "ruta": ruta.to_string_lossy()})
}

/// Grupos de memoria de Claude: global, del proyecto y `~/.claude/projects/*/memory`.
/// El grupo de la carpeta del proyecto va primero. Los grupos vacíos se omiten.
pub fn listar(home: &Path, proyecto: &Path) -> Vec<Value> {
    let mut grupos: Vec<(String, Vec<PathBuf>)> = vec![];
    let global = home.join(".claude").join("CLAUDE.md");
    grupos.push(("Global".into(), vec![global].into_iter().filter(|p| p.is_file()).collect()));
    let locales = ["CLAUDE.md", "AGENTS.md"].map(|n| proyecto.join(n)).into_iter().filter(|p| p.is_file()).collect();
    grupos.push(("Carpeta del proyecto".into(), locales));
    let propio = slug_proyecto(proyecto);
    let mut resto = vec![];
    for e in std::fs::read_dir(home.join(".claude").join("projects")).into_iter().flatten().flatten() {
        let nombre = e.file_name().to_string_lossy().into_owned();
        let archivos = md_en(&e.path().join("memory"));
        if nombre == propio {
            grupos.push((format!("Memoria de este proyecto ({nombre})"), archivos));
        } else {
            resto.push((nombre, archivos));
        }
    }
    resto.sort_by(|a, b| a.0.cmp(&b.0));
    grupos.extend(resto);
    grupos
        .into_iter()
        .filter(|(_, a)| !a.is_empty())
        .map(|(g, a)| json!({"grupo": g, "archivos": a.iter().map(|p| archivo_json(p)).collect::<Vec<_>>()}))
        .collect()
}

/// Índice MEMORY.md del proyecto de Claude, recortado a `max` caracteres (los últimos).
pub fn indice_memoria(home: &Path, proyecto: &Path, max: usize) -> String {
    let ruta = home.join(".claude").join("projects").join(slug_proyecto(proyecto)).join("memory").join("MEMORY.md");
    let s = std::fs::read_to_string(ruta).unwrap_or_default();
    let n = s.chars().count();
    if n > max { s.chars().skip(n - max).collect() } else { s }
}

/// Devuelve la ruta canónica de `candidata` solo si es un archivo permitido:
/// uno de `archivos` exactos, o un `.md`/`.txt` dentro de alguna de `carpetas` (tras resolver `..` y enlaces).
pub fn ruta_permitida(candidata: &Path, archivos: &[PathBuf], carpetas: &[PathBuf]) -> Option<PathBuf> {
    let real = std::fs::canonicalize(candidata).ok()?;
    if !real.is_file() || crate::fs::es_protegida(&real) {
        return None;
    }
    if archivos.iter().filter_map(|a| std::fs::canonicalize(a).ok()).any(|a| a == real) {
        return Some(real);
    }
    let texto = real.extension().is_some_and(|x| x == "md" || x == "txt");
    let dentro = carpetas.iter().filter_map(|c| std::fs::canonicalize(c).ok()).any(|c| real.starts_with(c));
    (texto && dentro).then_some(real)
}

/// Archivos y carpetas legibles desde la UI.
pub fn permitidos(home: &Path, proyecto: &Path, orq: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let archivos = vec![home.join(".claude").join("CLAUDE.md"), proyecto.join("CLAUDE.md"), proyecto.join("AGENTS.md")];
    let mut carpetas = vec![orq.join("memoria")];
    for e in std::fs::read_dir(home.join(".claude").join("projects")).into_iter().flatten().flatten() {
        carpetas.push(e.path().join("memory"));
    }
    (archivos, carpetas)
}

/// Lee un archivo permitido (máx. 200 KB; lo demás se corta).
pub fn leer(ruta: &Path, home: &Path, proyecto: &Path, orq: &Path) -> Option<String> {
    let (archivos, carpetas) = permitidos(home, proyecto, orq);
    let real = ruta_permitida(ruta, &archivos, &carpetas)?;
    let bytes = std::fs::read(&real).ok()?;
    let corte = bytes.len().min(MAX_BYTES as usize);
    Some(String::from_utf8_lossy(&bytes[..corte]).into_owned())
}

#[cfg(test)]
#[path = "memclaude_tests.rs"]
mod tests;
