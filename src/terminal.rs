//! Consola de verdad para la terminal del editor: una pseudoconsola de Windows (ConPTY) con PowerShell adentro.
use std::{
    io::{self, PipeReader, PipeWriter},
    path::Path,
};

/// La consola de Windows, por ruta completa: no depende del PATH.
pub fn consola() -> String {
    let raiz = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    format!(r#""{raiz}\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo"#)
}

#[cfg(windows)]
pub use win::Pty;

#[cfg(windows)]
mod win {
    use super::*;
    use std::{
        os::windows::{
            ffi::OsStrExt,
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
        },
        sync::atomic::{AtomicBool, Ordering},
    };
    use windows_sys::Win32::System::{
        Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole},
        Threading::{
            CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, INFINITE, InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
            PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute, WaitForSingleObject,
        },
    };

    pub struct Pty {
        consola: HPCON,
        proceso: OwnedHandle,
        pid: u32,
        cerrada: AtomicBool,
    }

    fn medida(cols: u16, filas: u16) -> COORD {
        COORD { X: cols.clamp(20, 500) as i16, Y: filas.clamp(5, 300) as i16 }
    }

    impl Pty {
        /// Arranca `comando` en `carpeta`. Devuelve la consola, de dónde leer su salida y dónde escribirle.
        pub fn abrir(comando: &str, carpeta: &Path, cols: u16, filas: u16) -> io::Result<(Self, PipeReader, PipeWriter)> {
            let (su_entrada, entra) = io::pipe()?;
            let (sale, su_salida) = io::pipe()?;
            let mut consola: HPCON = 0;
            // SAFETY: los dos extremos viven durante la llamada; la consola se queda con copias propias.
            let r = unsafe { CreatePseudoConsole(medida(cols, filas), su_entrada.as_raw_handle(), su_salida.as_raw_handle(), 0, &mut consola) };
            if r < 0 {
                return Err(io::Error::from_raw_os_error(r));
            }
            match lanzar(consola, comando, carpeta) {
                Ok((proceso, pid)) => Ok((Self { consola, proceso, pid, cerrada: AtomicBool::new(false) }, sale, entra)),
                Err(e) => {
                    drop((sale, su_salida)); // sin lector, cerrar no espera a nadie
                    // SAFETY: la consola es nuestra y no se vuelve a usar.
                    unsafe { ClosePseudoConsole(consola) };
                    Err(e)
                }
            }
        }

        pub fn medir(&self, cols: u16, filas: u16) {
            if !self.cerrada.load(Ordering::Acquire) {
                // SAFETY: la consola sigue abierta (la cierra el mismo dueño, después del último `medir`).
                unsafe { ResizePseudoConsole(self.consola, medida(cols, filas)) };
            }
        }

        /// Bloquea hasta que la consola termina (`exit` o cierre).
        pub fn esperar(&self) {
            // SAFETY: el identificador vive tanto como `self`.
            unsafe { WaitForSingleObject(self.proceso.as_raw_handle(), INFINITE) };
        }

        /// Termina la consola y todo lo que se lanzó desde ella. Se puede llamar más de una vez.
        pub fn cerrar(&self) {
            if !self.cerrada.swap(true, Ordering::AcqRel) {
                // Con nuestro identificador aún abierto, Windows no puede haber reusado el pid.
                crate::dev::matar_arbol(Some(self.pid));
                // SAFETY: se cierra una sola vez (lo asegura `cerrada`).
                unsafe { ClosePseudoConsole(self.consola) };
            }
        }
    }

    impl Drop for Pty {
        fn drop(&mut self) {
            self.cerrar();
        }
    }

    fn lanzar(consola: HPCON, comando: &str, carpeta: &Path) -> io::Result<(OwnedHandle, u32)> {
        let mut linea: Vec<u16> = comando.encode_utf16().chain([0]).collect();
        let dir: Vec<u16> = crate::fs::limpiar(carpeta).as_os_str().encode_wide().chain([0]).collect();
        let mut largo = 0usize;
        // SAFETY: la primera llamada solo pregunta el tamaño; el búfer (alineado a 8) vive hasta después de crear el proceso.
        unsafe {
            InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut largo);
            let mut bufer = vec![0u64; largo.div_ceil(8)];
            let lista = bufer.as_mut_ptr().cast();
            if InitializeProcThreadAttributeList(lista, 1, 0, &mut largo) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut info: PROCESS_INFORMATION = std::mem::zeroed();
            let mut ok = UpdateProcThreadAttribute(lista, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize, consola as *const _, size_of::<HPCON>(), std::ptr::null_mut(), std::ptr::null());
            if ok != 0 {
                let mut si: STARTUPINFOEXW = std::mem::zeroed();
                si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
                // Entradas y salidas vacías a propósito: si no, hereda las redirigidas de Lince en vez de usar la consola.
                si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
                si.lpAttributeList = lista;
                ok = CreateProcessW(std::ptr::null(), linea.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0, EXTENDED_STARTUPINFO_PRESENT, std::ptr::null(), dir.as_ptr(), &si.StartupInfo, &mut info);
            }
            let e = io::Error::last_os_error();
            DeleteProcThreadAttributeList(lista);
            if ok == 0 {
                return Err(e);
            }
            drop(OwnedHandle::from_raw_handle(info.hThread));
            Ok((OwnedHandle::from_raw_handle(info.hProcess), info.dwProcessId))
        }
    }
}

#[cfg(not(windows))]
pub struct Pty;

#[cfg(not(windows))]
impl Pty {
    pub fn abrir(_: &str, _: &Path, _: u16, _: u16) -> io::Result<(Self, PipeReader, PipeWriter)> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "la terminal solo está en Windows"))
    }
    pub fn medir(&self, _: u16, _: u16) {}
    pub fn esperar(&self) {}
    pub fn cerrar(&self) {}
}
