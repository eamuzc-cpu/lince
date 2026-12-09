//! Sistema de archivos para la UI: navegador de carpetas, explorador de la sesión y creación de proyectos.
//! Todo lo que recibe una ruta del cliente la valida aquí.
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Carpetas que el explorador de archivos no muestra.
const IGNORADAS: [&str; 3] = ["target", "node_modules", ".git"];
const RESERVADOS: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4",
    "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

#[derive(Debug, Serialize, PartialEq)]
pub struct Entrada {
    pub nombre: String,
    pub ruta: String,
    pub dir: bool,
}

/// Quita el prefijo `\\?\` que deja `canonicalize` en Windows.
pub fn limpiar(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
}

/// Ruta absoluta canónica y sin prefijo; `None` si no existe.
pub fn normalizar(p: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(p).ok().map(|c| limpiar(&c))
}

/// Nombre válido para una carpeta nueva: sin `\/:*?"<>|`, sin `..`, sin control, sin nombres reservados de Windows.
pub fn nombre_carpeta_valido(n: &str) -> bool {
    if n.is_empty() || n.len() > 100 || n != n.trim() || n.ends_with('.') || n.contains("..") {
        return false;
    }
    if n.chars().any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c)) {
        return false;
    }
    let base = n.split('.').next().unwrap_or(n).to_uppercase();
    !RESERVADOS.contains(&base.as_str())
}

/// Carpeta que ninguna ruta HTTP puede listar ni leer: las carpetas de las cuentas de Claude (guardan credenciales).
static PROTEGIDA: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Registra la carpeta protegida (canónica, tal como la devuelve `canonicalize`). Se llama una vez al arrancar.
pub fn proteger(carpeta: &Path) {
    if let Ok(c) = std::fs::canonicalize(carpeta) {
        let _ = PROTEGIDA.set(c);
    }
}

/// ¿Está esta ruta canónica dentro de la carpeta protegida?
pub fn es_protegida(real: &Path) -> bool {
    PROTEGIDA.get().is_some_and(|p| real.starts_with(p))
}

/// Devuelve la ruta canónica (sin `\\?\`) de `candidata` solo si existe y está dentro de `base` (tras resolver `..` y enlaces).
/// Una ruta relativa se interpreta desde `base`. Nunca devuelve algo dentro de la carpeta protegida.
pub fn ruta_dentro(base: &Path, candidata: &Path) -> Option<PathBuf> {
    let base = std::fs::canonicalize(base).ok()?;
    let completa = if candidata.is_absolute() { candidata.to_path_buf() } else { base.join(candidata) };
    let real = std::fs::canonicalize(completa).ok()?;
    (real.starts_with(&base) && !es_protegida(&real)).then(|| limpiar(&real))
}

/// Unidades de disco existentes (`C:\`, `D:\`…).
pub fn unidades() -> Vec<PathBuf> {
    ('A'..='Z').map(|l| PathBuf::from(format!("{l}:\\"))).filter(|p| p.is_dir()).collect()
}

/// Subcarpetas de `ruta` (sin las ocultas con punto), ordenadas sin distinguir mayúsculas.
pub fn subcarpetas(ruta: &Path) -> std::io::Result<Vec<Entrada>> {
    let mut v: Vec<Entrada> = std::fs::read_dir(ruta)?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| Entrada { nombre: e.file_name().to_string_lossy().into_owned(), ruta: e.path().to_string_lossy().into_owned(), dir: true })
        .filter(|e| !e.nombre.starts_with('.') && !e.nombre.starts_with('$'))
        .filter(|e| !std::fs::canonicalize(&e.ruta).is_ok_and(|p| es_protegida(&p)))
        .collect();
    v.sort_by_key(|e| e.nombre.to_lowercase());
    Ok(v)
}

/// Contenido de una carpeta de la sesión: carpetas primero, ignorando `target`, `node_modules` y `.git`.
/// `ruta` debe estar dentro de `base`.
pub fn listar_archivos(base: &Path, ruta: &Path) -> Option<Vec<Entrada>> {
    let dir = ruta_dentro(base, ruta).filter(|d| d.is_dir())?;
    let mut v: Vec<Entrada> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let nombre = e.file_name().to_string_lossy().into_owned();
            let es_dir = e.file_type().ok()?.is_dir();
            if es_dir && IGNORADAS.contains(&nombre.as_str()) {
                return None;
            }
            if std::fs::canonicalize(e.path()).is_ok_and(|p| es_protegida(&p)) {
                return None; // ni siquiera se muestra
            }
            Some(Entrada { nombre, ruta: limpiar(&e.path()).to_string_lossy().into_owned(), dir: es_dir })
        })
        .collect();
    v.sort_by_key(|e| (!e.dir, e.nombre.to_lowercase()));
    Some(v)
}

#[derive(Debug, PartialEq)]
pub enum ErrLectura {
    Fuera,
    Binario,
    Grande,
}

/// Lee un archivo de texto de la sesión (máx. `max` bytes, sin NUL). Valida que esté dentro de `base`.
pub fn leer_texto(base: &Path, ruta: &Path, max: u64) -> Result<String, ErrLectura> {
    let real = ruta_dentro(base, ruta).filter(|p| p.is_file()).ok_or(ErrLectura::Fuera)?;
    if std::fs::metadata(&real).map_err(|_| ErrLectura::Fuera)?.len() > max {
        return Err(ErrLectura::Grande);
    }
    let bytes = std::fs::read(&real).map_err(|_| ErrLectura::Fuera)?;
    if bytes.contains(&0) {
        return Err(ErrLectura::Binario);
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Crea `padre/nombre` (README.md vacío y, opcional, `git init`). Devuelve la ruta creada.
pub fn crear_proyecto(padre: &Path, nombre: &str, readme: bool) -> Result<PathBuf, String> {
    if !nombre_carpeta_valido(nombre) {
        return Err("nombre no válido: sin \\ / : * ? \" < > |, sin .. y sin nombres reservados".into());
    }
    let padre = normalizar(padre).filter(|p| p.is_dir()).ok_or("la carpeta padre no existe")?;
    let destino = padre.join(nombre);
    if destino.exists() {
        return Err("ya existe una carpeta con ese nombre".into());
    }
    std::fs::create_dir(&destino).map_err(|e| format!("no se pudo crear la carpeta: {e}"))?;
    if readme {
        std::fs::write(destino.join("README.md"), "").map_err(|e| format!("no se pudo crear README.md: {e}"))?;
    }
    Ok(destino)
}

#[cfg(test)]
#[path = "fs_tests.rs"]
mod tests;
