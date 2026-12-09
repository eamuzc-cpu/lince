//! Rutas pegadas en el chat: chips para el mensaje y las carpetas de fuera que se abren a los agentes Claude del turno.
use crate::fs;
use serde::Serialize;
use std::path::{Path, PathBuf};

const MAX_RUTAS: usize = 20;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Adjunto {
    pub ruta: String,
    pub nombre: String,
    pub dir: bool,
    /// Cae dentro de Lince: no se comparte.
    pub protegida: bool,
}

#[derive(Debug, Default)]
pub struct Adjuntos {
    pub vista: Vec<Adjunto>,
    /// Van como `--add-dir` a los agentes Claude de ese turno.
    pub dirs: Vec<PathBuf>,
}

/// ¿`p` es `base` o está dentro? Windows no distingue mayúsculas.
fn bajo(p: &Path, base: &Path) -> bool {
    let n = |x: &Path| PathBuf::from(fs::limpiar(x).to_string_lossy().to_lowercase());
    n(p).starts_with(n(base))
}

/// `protegidas`: la carpeta del orquestador y la de datos de Lince. Las rutas que no existen se ignoran.
pub fn analizar(carpeta: &Path, protegidas: &[PathBuf], rutas: &[String]) -> Adjuntos {
    let protegidas: Vec<PathBuf> = protegidas.iter().map(|p| fs::normalizar(p).unwrap_or_else(|| p.clone())).collect();
    let mut a = Adjuntos::default();
    for r in rutas.iter().take(MAX_RUTAS) {
        // Canónica: un enlace o un `..` no puede esconder que apunta dentro de Lince.
        let Some(real) = fs::normalizar(Path::new(r)) else { continue };
        let dir = real.is_dir();
        let protegida = protegidas.iter().any(|p| bajo(&real, p));
        let nombre = real.file_name().map_or_else(|| real.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
        if !protegida && !bajo(&real, carpeta) {
            let compartir = if dir { Some(real.as_path()) } else { real.parent() };
            if let Some(c) = compartir.map(Path::to_path_buf)
                && !a.dirs.contains(&c)
            {
                a.dirs.push(c);
            }
        }
        a.vista.push(Adjunto { ruta: r.clone(), nombre, dir, protegida });
    }
    a
}

#[cfg(test)]
#[path = "adjuntos_tests.rs"]
mod tests;
