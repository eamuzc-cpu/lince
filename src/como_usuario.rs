//! `lince --como <usuario> <programa.exe> [args…]`: corre un agente con OTRO usuario de Windows (plan Hermes v3).
//! Así el aislamiento lo pone Windows: ese usuario no puede abrir tu perfil, Lince, `.ssh` ni tu bóveda DPAPI.
//! - El pedido llega por stdin y se pasa como argumento (`{pedido}` o al final): sin cmd.exe, sin inyección.
//! - La contraseña llega en `LINCE_COMO_SECRET` (bóveda de Lince, declarada en `env_permitidas`) y no pasa al hijo,
//!   que recibe solo el entorno de su propio perfil.
//! - El hijo va a un Job Object propio: si Lince corta el turno (mata este proceso), el hijo muere con él.

pub const ENV_CLAVE: &str = "LINCE_COMO_SECRET";
/// Carpeta de trabajo del usuario aislado (la crea `herramientas/hermes-usuario.ps1`).
const TRABAJO: &str = r"C:\HermesTrabajo";
/// Windows corta la línea de comando en 32 767 caracteres.
const MAX_LINEA: usize = 32_000;

/// Cita un argumento según las reglas de `CommandLineToArgvW` / MSVCRT.
pub fn citar(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '\n', '\x0b', '"']) {
        return a.to_string();
    }
    let mut s = String::from("\"");
    let mut barras = 0;
    for c in a.chars() {
        match c {
            '\\' => barras += 1,
            '"' => {
                s.push_str(&"\\".repeat(barras * 2 + 1));
                s.push('"');
                barras = 0;
            }
            _ => {
                s.push_str(&"\\".repeat(barras));
                s.push(c);
                barras = 0;
            }
        }
    }
    s.push_str(&"\\".repeat(barras * 2));
    s.push('"');
    s
}

/// Tope de `CreateProcessWithLogonW` para la línea de comando (1024, con margen).
const MAX_LOGON: usize = 1000;

/// Lo que recibe el agente cuando su pedido no cabe en la línea de comando.
pub fn aviso_archivo(p: &std::path::Path) -> String {
    format!("Tu tarea completa está en el archivo {} (UTF-8). Léelo entero primero y haz exactamente lo que pide; responde aquí.", p.display())
}

/// Borra el archivo del pedido al salir (también si el lanzamiento falla).
struct Borrar(Option<std::path::PathBuf>);
impl Drop for Borrar {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Arma la línea de comando: el pedido reemplaza `{pedido}` o va al final.
pub fn linea(programa: &str, args: &[String], pedido: &str) -> Result<String, String> {
    let ext = std::path::Path::new(programa).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext != "exe" {
        return Err(format!("«{programa}» debe ser un .exe con ruta completa (un .cmd/.bat pasaría el pedido por cmd.exe)"));
    }
    let mut partes: Vec<String> = vec![citar(programa)];
    let mut puesto = false;
    for a in args {
        if a == "{pedido}" {
            partes.push(citar(pedido));
            puesto = true;
        } else {
            partes.push(citar(a));
        }
    }
    if !puesto && !pedido.is_empty() {
        partes.push(citar(pedido));
    }
    let l = partes.join(" ");
    if l.len() > MAX_LINEA {
        return Err(format!("el pedido es demasiado largo para la línea de comando ({} caracteres, máximo {MAX_LINEA})", l.len()));
    }
    Ok(l)
}

#[cfg(windows)]
pub fn correr(args: Vec<String>) -> anyhow::Result<()> {
    use std::io::Read;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{
        CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessWithLogonW, GetExitCodeProcess, INFINITE,
        LOGON_WITH_PROFILE, PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
    };
    let [usuario, programa, resto @ ..] = args.as_slice() else {
        anyhow::bail!("uso: lince --como <usuario> <programa.exe> [args…]");
    };
    let clave = std::env::var(ENV_CLAVE).map_err(|_| anyhow::anyhow!("falta la contraseña de «{usuario}»: guárdala en Configuración → Llaves como {ENV_CLAVE}"))?;
    let mut pedido = String::new();
    std::io::stdin().read_to_string(&mut pedido)?;
    // CreateProcessWithLogonW acepta solo 1024 caracteres de línea de comando («El parámetro no es correcto»): un pedido
    // largo va a un archivo en la carpeta de trabajo (el usuario aislado la puede leer) y la línea lleva solo el aviso.
    let mut archivo = None;
    let largo = linea(programa, resto, &pedido).map_err(anyhow::Error::msg)?.encode_utf16().count();
    if largo > MAX_LOGON {
        let p = std::path::Path::new(TRABAJO).join("pedidos").join(format!("{}-{}.txt", std::process::id(), crate::memoria::unix_secs()));
        std::fs::create_dir_all(p.parent().unwrap_or(std::path::Path::new(TRABAJO)))?;
        std::fs::write(&p, &pedido)?;
        pedido = aviso_archivo(&p);
        archivo = Some(p);
    }
    let linea = linea(programa, resto, &pedido).map_err(anyhow::Error::msg)?;
    let _borrar = Borrar(archivo); // el pedido no se queda en disco al terminar
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (wu, wd, wc, wp, wt) = (w(usuario), w("."), w(&clave), w(programa), w(TRABAJO));
    let mut wl = w(&linea); // CreateProcessWithLogonW puede escribir en la línea de comando
    drop(clave);
    // SAFETY: FFI de Win32 con buffers UTF-16 terminados en 0 que viven hasta el final del bloque; los structs se
    // inicializan en ceros (válido para ellos) y los handles devueltos se cierran o se dejan vivir a propósito (el job).
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        si.dwFlags = STARTF_USESTDHANDLES;
        si.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
        si.hStdOutput = GetStdHandle(STD_OUTPUT_HANDLE);
        si.hStdError = GetStdHandle(STD_ERROR_HANDLE);
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let ok = CreateProcessWithLogonW(
            wu.as_ptr(), wd.as_ptr(), wc.as_ptr(), LOGON_WITH_PROFILE, wp.as_ptr(), wl.as_mut_ptr(),
            CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT, std::ptr::null(), wt.as_ptr(), &si, &mut pi,
        );
        anyhow::ensure!(ok != 0, "no se pudo lanzar «{programa}» como «{usuario}»: {}", std::io::Error::last_os_error());
        // Job propio con KILL_ON_JOB_CLOSE: el handle se cierra al morir este proceso, y con él muere el hijo.
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let en_job = !job.is_null()
            && SetInformationJobObject(job, JobObjectExtendedLimitInformation, std::ptr::addr_of!(info).cast(), std::mem::size_of_val(&info) as u32) != 0
            && AssignProcessToJobObject(job, pi.hProcess) != 0;
        if !en_job {
            let e = std::io::Error::last_os_error();
            TerminateProcess(pi.hProcess, 1); // sin job no hay forma de cortarlo después: no se arranca
            anyhow::bail!("no se pudo encerrar al hijo en un Job Object: {e}");
        }
        ResumeThread(pi.hThread);
        WaitForSingleObject(pi.hProcess, INFINITE);
        let mut codigo = 1u32;
        GetExitCodeProcess(pi.hProcess, &mut codigo);
        CloseHandle(pi.hThread);
        CloseHandle(pi.hProcess);
        drop(_borrar); // `exit` no corre los Drop
        std::process::exit(codigo as i32);
    }
}

#[cfg(not(windows))]
pub fn correr(_args: Vec<String>) -> anyhow::Result<()> {
    anyhow::bail!("--como solo existe en Windows")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cita_como_windows() {
        assert_eq!(citar("simple"), "simple");
        assert_eq!(citar(""), "\"\"");
        assert_eq!(citar("con espacio"), "\"con espacio\"");
        assert_eq!(citar(r#"di "hola""#), r#""di \"hola\"""#);
        assert_eq!(citar(r"C:\a b\"), r#""C:\a b\\""#);
        assert_eq!(citar(r#"a\"b"#), r#""a\\\"b""#);
        assert_eq!(citar("a & b | c"), "\"a & b | c\"");
    }

    #[test]
    fn el_aviso_de_pedido_largo_cabe_en_la_linea_de_logon() {
        let p = std::path::Path::new(TRABAJO).join("pedidos").join("123456-1796950000.txt");
        let l = linea(r"C:/Users/lince-hermes/AppData/Local/hermes/bin/hermes.exe", &["-z".into()], &aviso_archivo(&p)).unwrap();
        assert!(l.encode_utf16().count() <= MAX_LOGON, "{l}");
    }

    #[test]
    fn linea_pone_el_pedido_y_rechaza_cmd() {
        let p = r"C:\h\hermes.exe";
        assert_eq!(linea(p, &["-z".into()], "hola mundo").unwrap(), r#"C:\h\hermes.exe -z "hola mundo""#);
        assert_eq!(linea(p, &["-q".into(), "{pedido}".into(), "-Q".into()], "x").unwrap(), r"C:\h\hermes.exe -q x -Q");
        assert!(linea(r"C:\h\hermes.cmd", &[], "x").is_err());
        assert!(linea("hermes", &[], "x").is_err());
        assert!(linea(p, &[], &"a".repeat(MAX_LINEA)).is_err());
    }
}
