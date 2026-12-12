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

// ---------- operaciones del explorador (clic derecho y arrastrar): siempre dentro de la carpeta de la sesión ----------

/// Crea un archivo vacío o una carpeta `nombre` dentro de `dir` (que debe estar dentro de `base`).
pub fn crear_en(base: &Path, dir: &Path, nombre: &str, carpeta: bool) -> Result<PathBuf, String> {
    if !nombre_carpeta_valido(nombre) {
        return Err("nombre no válido: sin \\ / : * ? \" < > |, sin .. y sin nombres reservados".into());
    }
    let dir = ruta_dentro(base, dir).filter(|d| d.is_dir()).ok_or("carpeta fuera de la sesión o inexistente")?;
    let destino = dir.join(nombre);
    if destino.exists() {
        return Err("ya existe algo con ese nombre".into());
    }
    if carpeta { std::fs::create_dir(&destino) } else { std::fs::File::create_new(&destino).map(drop) }.map_err(|e| format!("no se pudo crear: {e}"))?;
    Ok(destino)
}

/// Editor: reemplaza el contenido de un archivo de texto que ya existe dentro de la sesión. Escribe a un temporal al lado y lo renombra,
/// así un corte a mitad nunca deja el archivo a medias.
pub fn guardar(base: &Path, ruta: &Path, contenido: &str) -> Result<PathBuf, String> {
    let real = ruta_dentro(base, ruta).filter(|p| p.is_file()).ok_or("archivo fuera de la sesión o inexistente")?;
    let tmp = real.with_extension(format!("{}.lince-tmp", real.extension().and_then(|e| e.to_str()).unwrap_or("")));
    std::fs::write(&tmp, contenido).map_err(|e| format!("no se pudo guardar: {e}"))?;
    std::fs::rename(&tmp, &real).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("no se pudo guardar: {e}")
    })?;
    Ok(real)
}

/// Mueve `origen` a la carpeta `destino` (arrastrar) y/o le cambia el nombre (renombrar). Nunca la raíz, nunca dentro de sí misma,
/// nunca encima de algo que ya existe.
pub fn mover(base: &Path, origen: &Path, destino: &Path, nombre: Option<&str>) -> Result<PathBuf, String> {
    let raiz = ruta_dentro(base, base).ok_or("la carpeta de la sesión no existe")?;
    let origen = ruta_dentro(base, origen).filter(|o| *o != raiz).ok_or("origen fuera de la sesión o inexistente")?;
    let dir = ruta_dentro(base, destino).filter(|d| d.is_dir()).ok_or("destino fuera de la sesión o inexistente")?;
    if dir.starts_with(&origen) {
        return Err("no se puede mover una carpeta dentro de sí misma".into());
    }
    let nombre = nombre.map(str::to_string).or_else(|| origen.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
    if !nombre_carpeta_valido(&nombre) {
        return Err("nombre no válido: sin \\ / : * ? \" < > |, sin .. y sin nombres reservados".into());
    }
    let final_ = dir.join(&nombre);
    if final_ == origen {
        return Ok(final_);
    }
    // En Windows «a.txt» → «A.txt» es el mismo archivo: se permite solo ese caso.
    if final_.exists() && !final_.to_string_lossy().eq_ignore_ascii_case(&origen.to_string_lossy()) {
        return Err("ya existe algo con ese nombre en el destino".into());
    }
    std::fs::rename(&origen, &final_).map_err(|e| format!("no se pudo mover: {e}"))?;
    Ok(final_)
}

/// Manda `ruta` a la Papelera de reciclaje (se puede recuperar). Nunca la raíz de la sesión.
/// B7: copia un archivo o carpeta soltado desde el Explorador de Windows dentro de la sesión. Nunca encima de algo que
/// existe, nunca desde la carpeta protegida, sin seguir enlaces y con tope de archivos (una carpeta enorme no cuelga Lince).
pub fn copiar_dentro(base: &Path, origen: &Path, destino: &Path) -> Result<PathBuf, String> {
    const TOPE: usize = 5000;
    let canon = std::fs::canonicalize(origen).map_err(|_| "no existe lo que soltaste")?;
    if es_protegida(&canon) {
        return Err("esa carpeta está protegida".into());
    }
    // Sin el prefijo \\?\ de canonicalize: si no, «dentro de sí misma» no se detecta y la copia no termina nunca.
    let origen = limpiar(&canon);
    let dir = ruta_dentro(base, destino).filter(|d| d.is_dir()).ok_or("destino fuera de la sesión o inexistente")?;
    if dir.starts_with(&origen) {
        return Err("no se puede copiar una carpeta dentro de sí misma".into());
    }
    let nombre = origen.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if !nombre_carpeta_valido(&nombre) {
        return Err("nombre no válido".into());
    }
    let final_ = dir.join(&nombre);
    if final_.exists() {
        return Err(format!("ya existe «{nombre}» en esa carpeta"));
    }
    let mut n = 0usize;
    fn copiar(de: &Path, a: &Path, n: &mut usize, hondo: usize) -> Result<(), String> {
        *n += 1;
        if *n > TOPE {
            return Err(format!("más de {TOPE} archivos: cópialo con el Explorador"));
        }
        if hondo > 64 {
            return Err("carpetas demasiado anidadas: cópialo con el Explorador".into());
        }
        let m = std::fs::symlink_metadata(de).map_err(|e| e.to_string())?;
        if m.file_type().is_symlink() {
            return Ok(());
        }
        if m.is_dir() {
            std::fs::create_dir(a).map_err(|e| format!("no se pudo crear {}: {e}", a.display()))?;
            for e in std::fs::read_dir(de).map_err(|e| e.to_string())?.flatten() {
                copiar(&e.path(), &a.join(e.file_name()), n, hondo + 1)?;
            }
            Ok(())
        } else {
            std::fs::copy(de, a).map(drop).map_err(|e| format!("no se pudo copiar {}: {e}", de.display()))
        }
    }
    if let Err(e) = copiar(&origen, &final_, &mut n, 0) {
        // A medias no sirve: se deshace lo copiado (está dentro de la sesión y lo creamos nosotros).
        let _ = if final_.is_dir() { std::fs::remove_dir_all(&final_) } else { std::fs::remove_file(&final_) };
        return Err(e);
    }
    Ok(final_)
}

pub fn a_papelera(base: &Path, ruta: &Path) -> Result<(), String> {
    let raiz = ruta_dentro(base, base).ok_or("la carpeta de la sesión no existe")?;
    let real = ruta_dentro(base, ruta).filter(|r| *r != raiz).ok_or("fuera de la sesión o inexistente")?;
    papelera_os(&real)
}

#[cfg(windows)]
fn papelera_os(p: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW};
    // Doble cero al final: SHFileOperation recibe una lista de rutas.
    let ancha: Vec<u16> = p.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = ancha.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16;
    // SAFETY: `op` apunta a `ancha`, que vive hasta el final de la llamada.
    let r = unsafe { SHFileOperationW(&mut op) };
    if r == 0 && op.fAnyOperationsAborted == 0 { Ok(()) } else { Err(format!("no se pudo mandar a la papelera (código {r})")) }
}

#[cfg(not(windows))]
fn papelera_os(p: &Path) -> Result<(), String> {
    if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }.map_err(|e| format!("no se pudo borrar: {e}"))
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
