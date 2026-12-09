//! `lince-setup.exe`: instala Lince para el usuario actual (sin permisos de administrador) y lo desinstala.
//!
//! Sin argumentos pregunta con cuadros de diálogo. `--silencioso` no pregunta nada; además admite `--escritorio`,
//! `--destino <carpeta>`, `--nombre <producto>`, `--desinstalar` y `--borrar-datos` (para pruebas y despliegues).
#![cfg_attr(not(test), windows_subsystem = "windows")]

use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

/// El programa que se instala. Se elige al compilar: `LINCE_EXE_PATH=<…>\lince.exe`.
const LINCE: &[u8] = include_bytes!(env!("LINCE_EXE_PATH"));
const VERSION: &str = env!("CARGO_PKG_VERSION");
const SIN_VENTANA: u32 = 0x0800_0000;

/// Detección oficial de WebView2 («Detect if a WebView2 Runtime is already installed», learn.microsoft.com): el valor `pv`
/// de cualquiera de estas claves, con una versión mayor que 0.0.0.0.
const WEBVIEW2: [&str; 3] = [
    r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    r"HKLM\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    r"HKCU\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
];
const ENLACE_WEBVIEW2: &str = "https://developer.microsoft.com/microsoft-edge/webview2/consumer/";

struct Opciones {
    silencioso: bool,
    desinstalar: bool,
    escritorio: bool,
    borrar_datos: bool,
    nombre: String,
    destino: Option<PathBuf>,
}

fn opciones(args: &[String]) -> Result<Opciones, String> {
    let mut o = Opciones { silencioso: false, desinstalar: false, escritorio: false, borrar_datos: false, nombre: "Lince".into(), destino: None };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--silencioso" => o.silencioso = true,
            "--desinstalar" => o.desinstalar = true,
            "--escritorio" => o.escritorio = true,
            "--borrar-datos" => o.borrar_datos = true,
            "--destino" => o.destino = Some(it.next().ok_or("falta la carpeta de --destino")?.into()),
            "--nombre" => o.nombre = it.next().ok_or("falta el nombre de --nombre")?.clone(),
            otro => return Err(format!("opción desconocida: {otro}")),
        }
    }
    // El nombre acaba en rutas y en el registro.
    if o.nombre.is_empty() || !o.nombre.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == ' ') {
        return Err("el nombre solo puede llevar letras, números, espacios y guiones".into());
    }
    Ok(o)
}

fn ancho(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn dialogo(titulo: &str, texto: &str, estilo: u32) -> i32 {
    // SAFETY: las dos cadenas son UTF-16 terminadas en cero y viven durante la llamada.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(std::ptr::null_mut(), ancho(texto).as_ptr(), ancho(titulo).as_ptr(), estilo) }
}

fn preguntar(titulo: &str, texto: &str, si_por_defecto: bool) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_YESNO};
    dialogo(titulo, texto, MB_YESNO | MB_ICONQUESTION | if si_por_defecto { 0 } else { MB_DEFBUTTON2 }) == IDYES
}

fn avisar(titulo: &str, texto: &str, error: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_ICONINFORMATION, MB_OK};
    dialogo(titulo, texto, MB_OK | if error { MB_ICONERROR } else { MB_ICONINFORMATION });
}

fn entorno(nombre: &str) -> Result<PathBuf, String> {
    std::env::var_os(nombre).filter(|v| !v.is_empty()).map(PathBuf::from).ok_or_else(|| format!("falta la variable {nombre}"))
}

fn salida(programa: &str, args: &[&str]) -> Result<std::process::Output, String> {
    Command::new(programa).args(args).creation_flags(SIN_VENTANA).output().map_err(|e| format!("no se pudo ejecutar {programa}: {e}"))
}

fn powershell(script: &str) -> Result<(), String> {
    let o = salida("powershell", &["-NoProfile", "-NonInteractive", "-Command", script])?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

fn comillas(p: &Path) -> String {
    p.to_string_lossy().replace('\'', "''")
}

fn hay_webview2() -> bool {
    WEBVIEW2.iter().any(|clave| {
        salida("reg", &["query", clave, "/v", "pv"]).is_ok_and(|o| o.status.success() && version_valida(&String::from_utf8_lossy(&o.stdout)))
    })
}

/// De la salida de `reg query`: la línea `pv  REG_SZ  <versión>` con una versión distinta de vacía y de 0.0.0.0.
fn version_valida(salida: &str) -> bool {
    salida.lines().filter_map(|l| l.split_once("REG_SZ")).any(|(_, v)| {
        let v = v.trim();
        !v.is_empty() && v != "0.0.0.0"
    })
}

fn clave_desinstalar(nombre: &str) -> String {
    format!(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\{nombre}")
}

/// Acceso directo en una carpeta especial del usuario (`Programs` = menú Inicio, `Desktop` = escritorio).
fn acceso(carpeta: &str, nombre: &str, exe: &Path, destino: &Path) -> Result<(), String> {
    powershell(&format!(
        "$ErrorActionPreference='Stop'; $d=[Environment]::GetFolderPath('{carpeta}', 'Create'); $s=(New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $d '{nombre}.lnk')); \
         $s.TargetPath='{}'; $s.WorkingDirectory='{}'; $s.Description='Lince'; $s.Save()",
        comillas(exe),
        comillas(destino)
    ))
}

fn instalar(o: &Opciones, destino: &Path) -> Result<(), String> {
    std::fs::create_dir_all(destino).map_err(|e| format!("no se pudo crear {}: {e}", destino.display()))?;
    let (exe, desinstalador) = (destino.join("lince.exe"), destino.join("desinstalar.exe"));
    std::fs::write(&exe, LINCE).map_err(|e| format!("no se pudo copiar lince.exe (¿está Lince abierto? ciérralo y repite): {e}"))?;
    let yo = std::env::current_exe().map_err(|e| e.to_string())?;
    if yo != desinstalador {
        std::fs::copy(&yo, &desinstalador).map_err(|e| format!("no se pudo copiar el desinstalador: {e}"))?;
    }
    acceso("Programs", &o.nombre, &exe, destino)?;
    if o.escritorio {
        acceso("Desktop", &o.nombre, &exe, destino)?;
    }
    let clave = clave_desinstalar(&o.nombre);
    let orden = format!("\"{}\" --desinstalar --nombre \"{}\" --destino \"{}\"", desinstalador.display(), o.nombre, destino.display());
    for (valor, tipo, dato) in [
        ("DisplayName", "REG_SZ", o.nombre.clone()),
        ("DisplayVersion", "REG_SZ", VERSION.to_string()),
        ("Publisher", "REG_SZ", "Lince".to_string()),
        ("DisplayIcon", "REG_SZ", exe.to_string_lossy().into_owned()),
        ("InstallLocation", "REG_SZ", destino.to_string_lossy().into_owned()),
        ("UninstallString", "REG_SZ", orden),
        ("EstimatedSize", "REG_DWORD", (LINCE.len() / 1024).to_string()),
        ("NoModify", "REG_DWORD", "1".to_string()),
        ("NoRepair", "REG_DWORD", "1".to_string()),
    ] {
        let r = salida("reg", &["add", &clave, "/v", valor, "/t", tipo, "/d", &dato, "/f"])?;
        if !r.status.success() {
            return Err(format!("no se pudo registrar el desinstalador: {}", String::from_utf8_lossy(&r.stderr).trim()));
        }
    }
    Ok(())
}

fn desinstalar(o: &Opciones, destino: &Path, borrar_datos: bool) -> Result<(), String> {
    // Solo se tocan los archivos que este instalador puso: nunca se borra una carpeta entera que no sea suya.
    let exe = destino.join("lince.exe");
    if exe.exists() {
        std::fs::remove_file(&exe).map_err(|e| format!("no se pudo quitar lince.exe (¿está Lince abierto? ciérralo y repite): {e}"))?;
    }
    for carpeta in ["Programs", "Desktop"] {
        powershell(&format!("$d=[Environment]::GetFolderPath('{carpeta}'); if ($d) {{ $p=Join-Path $d '{}.lnk'; if (Test-Path $p) {{ Remove-Item $p -Force }} }}", o.nombre))?;
    }
    let _ = salida("reg", &["delete", &clave_desinstalar(&o.nombre), "/f"])?;
    if borrar_datos {
        let datos = entorno("LOCALAPPDATA")?.join("Lince");
        if datos.exists() {
            std::fs::remove_dir_all(&datos).map_err(|e| format!("no se pudieron borrar los datos de {}: {e}", datos.display()))?;
        }
    }
    // El desinstalador no puede borrarse mientras corre: un cmd espera a que termine y lo hace.
    // Las rutas van en el entorno del hijo y no en la línea de órdenes: cmd expandiría como variable
    // un «%…%» que formara parte del nombre de la carpeta.
    let desinstalador = destino.join("desinstalar.exe");
    Command::new("cmd")
        .raw_arg("/C ping 127.0.0.1 -n 3 >nul & del /f /q \"%LINCE_DESINSTALADOR%\" & rmdir \"%LINCE_CARPETA%\"")
        .env("LINCE_DESINSTALADOR", &desinstalador)
        .env("LINCE_CARPETA", destino)
        .creation_flags(SIN_VENTANA)
        .current_dir(std::env::temp_dir())
        .spawn()
        .map_err(|e| format!("no se pudo programar el borrado: {e}"))?;
    Ok(())
}

fn correr(o: &mut Opciones) -> Result<(), String> {
    let titulo = format!("Instalador de {}", o.nombre);
    let destino = match &o.destino {
        Some(d) => d.clone(),
        None => entorno("LOCALAPPDATA")?.join("Programs").join(&o.nombre),
    };
    if o.desinstalar {
        let mut borrar = o.borrar_datos;
        if !o.silencioso {
            if !preguntar(&titulo, &format!("¿Desinstalar {} de este usuario?", o.nombre), true) {
                return Ok(());
            }
            borrar = preguntar(&titulo, "¿Borrar TAMBIÉN tus datos (configuración, cuentas, llaves e historial)?\n\nNo se puede deshacer. Si dudas, elige No.", false);
        }
        desinstalar(o, &destino, borrar)?;
        if !o.silencioso {
            avisar(&titulo, if borrar { "Desinstalado, y tus datos borrados." } else { "Desinstalado. Tus datos se conservan en %LOCALAPPDATA%\\Lince." }, false);
        }
        return Ok(());
    }
    if !o.silencioso {
        if !preguntar(&titulo, &format!("Se instalará {} {VERSION} para tu usuario en:\n{}\n\n¿Continuar?", o.nombre, destino.display()), true) {
            return Ok(());
        }
        o.escritorio = preguntar(&titulo, "¿Crear también un acceso directo en el escritorio?", false);
    }
    instalar(o, &destino)?;
    if !o.silencioso {
        if !hay_webview2()
            && preguntar(&titulo, &format!("Falta Microsoft Edge WebView2, que Lince usa para su ventana.\n\nDescárgalo desde la página oficial:\n{ENLACE_WEBVIEW2}\n\n¿Abrirla ahora?"), true)
        {
            let _ = Command::new("explorer.exe").arg(ENLACE_WEBVIEW2).spawn();
        }
        avisar(&titulo, "Instalado. Ábrelo desde el menú Inicio.", false);
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let silencioso = args.iter().any(|a| a == "--silencioso");
    let r = opciones(&args).and_then(|mut o| correr(&mut o));
    if let Err(e) = r {
        if silencioso {
            eprintln!("{e}");
        } else {
            avisar("Instalador de Lince", &e, true);
        }
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webview2_y_opciones() {
        assert!(version_valida("    pv    REG_SZ    130.0.2849.80\r\n"));
        assert!(!version_valida("    pv    REG_SZ    0.0.0.0\r\n"));
        assert!(!version_valida("    pv    REG_SZ    \r\n"));
        assert!(!version_valida("ERROR: no se encontró"));
        let o = opciones(&["--silencioso".into(), "--nombre".into(), "Lince Prueba".into()]).unwrap();
        assert!(o.silencioso && o.nombre == "Lince Prueba" && !o.borrar_datos);
        assert!(opciones(&["--nombre".into(), "a'; calc".into()]).is_err());
        assert!(opciones(&["--otra".into()]).is_err());
    }
}
