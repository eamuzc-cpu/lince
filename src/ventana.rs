//! Ventana de la app (Edge en modo app) y Job Object de Windows para que al morir Lince mueran sus hijos.
use std::path::{Path, PathBuf};

/// Mete a este proceso en un Job Object con KILL_ON_JOB_CLOSE: todos los hijos y nietos
/// (claude, agy, opencode, powershell, node…) mueren cuando Lince muere, se cierre como se cierre.
#[cfg(windows)]
pub fn matar_hijos_al_salir() -> anyhow::Result<()> {
    use windows_sys::Win32::System::{
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        },
        Threading::GetCurrentProcess,
    };
    // SAFETY: FFI de Win32. `info` es un struct local válido (todo ceros es un valor válido para él) y se pasa
    // con su tamaño exacto. El handle del job se deja abierto a propósito: debe vivir tanto como el proceso,
    // porque cerrarlo (al morir el proceso) es lo que dispara la muerte de los hijos.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        anyhow::ensure!(!job.is_null(), "CreateJobObjectW falló");
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            std::ptr::addr_of!(info).cast(),
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        anyhow::ensure!(ok != 0, "SetInformationJobObject falló");
        anyhow::ensure!(AssignProcessToJobObject(job, GetCurrentProcess()) != 0, "AssignProcessToJobObject falló");
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn matar_hijos_al_salir() -> anyhow::Result<()> {
    Ok(())
}

/// ¿Tiene Windows apagados los «Efectos de animación»? La ventana anima aunque lo estén (`--force-prefers-no-reduced-motion`),
/// así que la media query ya no lo dice: «Seguir a Windows» lo lee de aquí.
/// `LINCE_WINDOWS_REDUCE=1|0` lo fuerza (solo para los tests E2E).
#[cfg(windows)]
pub fn windows_sin_animaciones() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    if let Ok(v) = std::env::var("LINCE_WINDOWS_REDUCE") {
        return v == "1";
    }
    let mut activo: i32 = 1;
    // SAFETY: `activo` es un BOOL local válido; SPI_GETCLIENTAREAANIMATION escribe un BOOL ahí.
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, std::ptr::addr_of_mut!(activo).cast(), 0) };
    ok != 0 && activo == 0 // si la consulta falla se asume que anima
}

#[cfg(not(windows))]
pub fn windows_sin_animaciones() -> bool {
    std::env::var("LINCE_WINDOWS_REDUCE").is_ok_and(|v| v == "1")
}

pub fn buscar_edge() -> Option<PathBuf> {
    [r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", r"C:\Program Files\Microsoft\Edge\Application\msedge.exe"]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

/// Abre la ventana de la app. Con Edge: proceso propio (perfil propio) que se puede esperar.
/// Sin Edge: navegador por defecto y `None` (no hay proceso que esperar).
pub fn abrir(url: &str, perfil: &Path) -> Option<tokio::process::Child> {
    if let Some(edge) = buscar_edge() {
        let hijo = tokio::process::Command::new(edge)
            .arg(format!("--app={url}"))
            .arg(format!("--user-data-dir={}", perfil.display()))
            .arg("--no-first-run")
            .arg("--force-prefers-no-reduced-motion") // anima aunque Windows tenga los efectos de animación apagados
            .spawn();
        match hijo {
            Ok(h) => return Some(h),
            Err(e) => crate::registro(&format!("no se pudo abrir Edge: {e}")),
        }
    }
    if let Err(e) = std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn() {
        crate::registro(&format!("no se pudo abrir el navegador: {e}"));
    }
    None
}
