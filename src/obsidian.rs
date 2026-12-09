//! Abrir una nota en Obsidian (v19): solo desde el PC, sin `cmd` (el URI va entre comillas a `explorer.exe`, que lo entrega al
//! Explorador de Windows y así Obsidian queda fuera del Job Object de Lince). Sin Obsidian, o fuera de sus bóvedas, la nota se
//! abre con el programa por defecto.
use std::path::{Path, PathBuf};

/// `obsidian://open?path=…` con la ruta codificada byte a byte (los espacios como `%20`: Obsidian no entiende `+`).
pub fn uri(ruta: &Path) -> String {
    let mut s = String::from("obsidian://open?path=");
    for b in ruta.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

/// Carpetas de las bóvedas que Obsidian tiene registradas (`%APPDATA%\obsidian\obsidian.json`).
pub fn bovedas_de(json: &str) -> Vec<PathBuf> {
    let v: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).unwrap_or_default();
    v["vaults"].as_object().into_iter().flatten().filter_map(|(_, b)| b["path"].as_str().map(PathBuf::from)).collect()
}

/// ¿Está registrado el protocolo `obsidian://`? (Se pregunta una vez.)
fn registrado() -> bool {
    static R: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *R.get_or_init(|| {
        let mut c = std::process::Command::new("reg");
        c.args(["query", r"HKCR\obsidian\shell\open\command"]).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        c.status().is_ok_and(|s| s.success())
    })
}

/// Las bóvedas en las que «Abrir en Obsidian» funciona (vacío si Obsidian no está instalado).
pub fn bovedas() -> Vec<PathBuf> {
    if !registrado() {
        return vec![];
    }
    let Some(appdata) = std::env::var_os("APPDATA") else { return vec![] };
    std::fs::read_to_string(PathBuf::from(appdata).join("obsidian").join("obsidian.json")).map(|t| bovedas_de(&t)).unwrap_or_default()
}

pub fn dentro(ruta: &Path, bovedas: &[PathBuf]) -> bool {
    let clave = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let k = clave(ruta);
    bovedas.iter().any(|b| k.starts_with(&format!("{}\\", clave(b))))
}

/// Qué se le pasa a `explorer.exe` y con qué modo: (`obsidian` | `defecto`, argumento ya entre comillas).
pub fn orden(ruta: &Path, bovedas: &[PathBuf]) -> (&'static str, String) {
    if dentro(ruta, bovedas) {
        ("obsidian", format!("\"{}\"", uri(ruta)))
    } else {
        // Una ruta de Windows no puede contener comillas: entre comillas es un solo argumento.
        ("defecto", format!("\"{}\"", ruta.to_string_lossy().replace('"', "")))
    }
}

pub fn abrir(argumento: &str) -> std::io::Result<()> {
    let mut c = std::process::Command::new("explorer.exe");
    #[cfg(windows)]
    std::os::windows::process::CommandExt::raw_arg(&mut c, argumento);
    #[cfg(not(windows))]
    c.arg(argumento);
    c.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_uri_codifica_espacios_acentos_y_signos() {
        let u = uri(Path::new(r"C:\Mi Bóveda\a & b #1?.md"));
        assert_eq!(u, "obsidian://open?path=C%3A%5CMi%20B%C3%B3veda%5Ca%20%26%20b%20%231%3F.md");
        assert!(!u.contains(' ') && !u.contains('+') && !u.contains('"'));
    }

    #[test]
    fn las_bovedas_salen_de_obsidian_json_y_solo_lo_de_dentro_va_a_obsidian() {
        let b = bovedas_de("\u{feff}{\"vaults\":{\"1\":{\"path\":\"C:\\\\x\\\\Boveda\",\"ts\":1},\"2\":{\"ts\":2}}}");
        assert_eq!(b, [PathBuf::from(r"C:\x\Boveda")]);
        assert!(bovedas_de("no es json").is_empty());
        assert!(dentro(Path::new(r"c:\X\boveda\sub\n.md"), &b), "sin distinguir mayúsculas");
        assert!(!dentro(Path::new(r"C:\x\Boveda2\n.md"), &b) && !dentro(Path::new(r"C:\x\Boveda"), &b));
        assert_eq!(orden(Path::new(r"C:\x\Boveda\n.md"), &b).0, "obsidian");
        let (modo, arg) = orden(Path::new(r"C:\otra\una nota.md"), &b);
        assert_eq!((modo, arg.as_str()), ("defecto", "\"C:\\otra\\una nota.md\""));
    }
}