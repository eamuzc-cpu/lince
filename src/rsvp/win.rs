//! Win32 del lector RSVP: atajo global (RegisterHotKey), captura de la selección de cualquier app
//! (Ctrl+C sintético + portapapeles restaurado) y la ventana del lector (Edge en modo app, siempre encima).
use super::{Atajo, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, parse_atajo, publicar};
use crate::{Compartido, registro};
use std::{ffi::c_void, ptr::null_mut, time::Duration};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard, SetClipboardData},
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        Ole::CF_UNICODETEXT,
        Threading::GetCurrentThreadId,
    },
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, RegisterHotKey, SendInput, UnregisterHotKey, VK_CONTROL, VK_MENU, VK_SHIFT},
        WindowsAndMessaging::{
            EnumWindows, GetCursorPos, GetMessageW, GetWindowThreadProcessId, HWND_TOPMOST, IsWindowVisible, MSG, PM_NOREMOVE, PeekMessageW, PostMessageW, PostThreadMessageW,
            SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos, WM_CLOSE, WM_HOTKEY, WM_USER,
        },
    },
};

const WM_RECONFIGURAR: u32 = WM_USER + 1;
const ID_ATAJO: i32 = 1;
const MOD_NOREPEAT: u32 = 0x4000;

// ---------- atajo global ----------

/// Arranca el hilo del atajo. El registro, el cambio de combinación y el bucle de mensajes viven en ese mismo hilo.
pub fn iniciar(est: Compartido) {
    let rt = tokio::runtime::Handle::current();
    let atajo = est.prefs().rsvp.atajo;
    let spawn = std::thread::Builder::new().name("lince-atajo".into()).spawn(move || hilo(est, rt, atajo));
    if let Err(e) = spawn {
        registro(&format!("no se pudo crear el hilo del atajo RSVP: {e}"));
    }
}

fn hilo(est: Compartido, rt: tokio::runtime::Handle, atajo: String) {
    // SAFETY: llamadas FFI de Win32 con punteros a variables locales válidas. Se crea la cola de mensajes del hilo
    // (PeekMessageW) ANTES de publicar su id: sin cola, PostThreadMessageW fallaría.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
        est.rsvp.hilo.store(GetCurrentThreadId(), std::sync::atomic::Ordering::Relaxed);
        registrar(&est, &atajo);
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            match msg.message {
                WM_HOTKEY => {
                    let aviso_texto = capturar();
                    let est2 = est.clone();
                    rt.spawn(async move { abrir(est2, aviso_texto.texto, aviso_texto.aviso).await });
                }
                WM_RECONFIGURAR => {
                    UnregisterHotKey(null_mut(), ID_ATAJO);
                    let nuevo = est.rsvp.pendiente.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
                    if let Some(a) = nuevo {
                        registrar(&est, &a);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Registra la combinación (siempre desde el hilo del atajo) y avisa del resultado.
unsafe fn registrar(est: &Compartido, atajo: &str) {
    let a: Atajo = match parse_atajo(atajo) {
        Ok(a) => a,
        Err(e) => {
            registro(&format!("atajo RSVP no válido: {e}"));
            est.rsvp.poner_estado("atajo_invalido", atajo);
            return;
        }
    };
    // SAFETY: hwnd nulo = atajo del hilo actual; los modificadores son los de MOD_*.
    let ok = unsafe { RegisterHotKey(null_mut(), ID_ATAJO, a.mods | MOD_NOREPEAT, a.vk) } != 0;
    if !ok {
        registro(&format!("no se pudo registrar el atajo RSVP {atajo}: otra aplicación lo usa"));
    }
    est.rsvp.poner_estado(if ok { "ok" } else { "atajo_ocupado" }, atajo);
}

/// Pide al hilo del atajo que cambie la combinación.
pub fn reconfigurar(est: &Compartido, atajo: &str) {
    *est.rsvp.pendiente.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(atajo.to_string());
    let hilo = est.rsvp.hilo.load(std::sync::atomic::Ordering::Relaxed);
    if hilo != 0 {
        // SAFETY: el id es de un hilo nuestro con cola de mensajes ya creada.
        unsafe { PostThreadMessageW(hilo, WM_RECONFIGURAR, 0, 0) };
    }
}

// ---------- captura de la selección ----------

struct Captura {
    texto: Option<String>,
    aviso: Option<String>,
}

enum Portapapeles {
    Texto(String),
    Vacio,
    /// Imagen, archivos…: no se puede restaurar.
    Otro,
}

fn abrir_portapapeles() -> bool {
    // OpenClipboard falla si otro proceso lo tiene abierto: se reintenta.
    for _ in 0..20 {
        // SAFETY: FFI sin punteros.
        if unsafe { OpenClipboard(null_mut()) } != 0 {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

fn leer_portapapeles() -> Option<Portapapeles> {
    if !abrir_portapapeles() {
        return None;
    }
    // SAFETY: el portapapeles está abierto; GlobalLock da un puntero válido hasta GlobalUnlock; el texto UTF-16 acaba en NUL.
    let r = unsafe {
        if IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT)) == 0 {
            if windows_sys::Win32::System::DataExchange::CountClipboardFormats() == 0 { Portapapeles::Vacio } else { Portapapeles::Otro }
        } else {
            let h = GetClipboardData(u32::from(CF_UNICODETEXT));
            if h.is_null() {
                Portapapeles::Otro
            } else {
                let p = GlobalLock(h) as *const u16;
                if p.is_null() {
                    Portapapeles::Otro
                } else {
                    let mut n = 0;
                    while *p.add(n) != 0 && n < 4_000_000 {
                        n += 1;
                    }
                    let t = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                    GlobalUnlock(h);
                    Portapapeles::Texto(t)
                }
            }
        }
    };
    // SAFETY: lo abrimos arriba.
    unsafe { CloseClipboard() };
    Some(r)
}

fn escribir_portapapeles(texto: &str) -> bool {
    if !abrir_portapapeles() {
        return false;
    }
    let utf16: Vec<u16> = texto.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: se reserva memoria movible del tamaño exacto, se copia y se entrega al portapapeles (que pasa a ser su dueño).
    let ok = unsafe {
        EmptyClipboard();
        let h = GlobalAlloc(GMEM_MOVEABLE, utf16.len() * 2);
        if h.is_null() {
            false
        } else {
            let p = GlobalLock(h) as *mut u16;
            if p.is_null() {
                false
            } else {
                std::ptr::copy_nonoverlapping(utf16.as_ptr(), p, utf16.len());
                GlobalUnlock(h);
                !SetClipboardData(u32::from(CF_UNICODETEXT), h).is_null()
            }
        }
    };
    // SAFETY: lo abrimos arriba.
    unsafe { CloseClipboard() };
    ok
}

fn vaciar_portapapeles() {
    if abrir_portapapeles() {
        // SAFETY: portapapeles abierto.
        unsafe {
            EmptyClipboard();
            CloseClipboard();
        }
    }
}

fn tecla(vk: u16, arriba: bool) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if arriba { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 } } }
}

fn enviar_ctrl_c() {
    let entradas = [tecla(VK_CONTROL, false), tecla(b'C' as u16, false), tecla(b'C' as u16, true), tecla(VK_CONTROL, true)];
    // SAFETY: arreglo local válido y tamaño de INPUT correcto.
    unsafe { SendInput(entradas.len() as u32, entradas.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
}

fn modificadores_pulsados() -> bool {
    // SAFETY: FFI sin punteros. El bit alto indica tecla abajo.
    [VK_CONTROL, VK_MENU, VK_SHIFT, 0x5B, 0x5C].iter().any(|&vk| unsafe { GetAsyncKeyState(i32::from(vk)) } < 0)
}

/// Copia la selección de la app activa: guarda el portapapeles, envía Ctrl+C, lee el cambio y RESTAURA el original.
fn capturar() -> Captura {
    let previo = leer_portapapeles();
    // El atajo lleva Ctrl+Alt: hay que esperar a que se suelten, o la app recibiría Ctrl+Alt+C.
    for _ in 0..50 {
        if !modificadores_pulsados() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // SAFETY: FFI sin punteros.
    let antes = unsafe { GetClipboardSequenceNumber() };
    enviar_ctrl_c();
    let mut cambio = false;
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(10));
        // SAFETY: FFI sin punteros.
        if unsafe { GetClipboardSequenceNumber() } != antes {
            cambio = true;
            break;
        }
    }
    if !cambio {
        return Captura { texto: None, aviso: None };
    }
    std::thread::sleep(Duration::from_millis(30)); // la app termina de escribir
    let nuevo = match leer_portapapeles() {
        Some(Portapapeles::Texto(t)) if !t.trim().is_empty() => Some(t),
        _ => None,
    };
    let mut aviso = None;
    match previo {
        Some(Portapapeles::Texto(t)) => {
            if !escribir_portapapeles(&t) {
                aviso = Some("No se pudo restaurar el portapapeles".to_string());
            }
        }
        Some(Portapapeles::Vacio) => vaciar_portapapeles(),
        Some(Portapapeles::Otro) => aviso = Some("El portapapeles tenía algo que no es texto: no se pudo restaurar".to_string()),
        None => {}
    }
    Captura { texto: nuevo, aviso }
}

// ---------- ventana del lector ----------

struct Busqueda {
    pid: u32,
    hwnd: HWND,
}

unsafe extern "system" fn al_enumerar(hwnd: HWND, lparam: LPARAM) -> i32 {
    // SAFETY: lparam es un `*mut Busqueda` vivo durante EnumWindows.
    let b = unsafe { &mut *(lparam as *mut Busqueda) };
    let mut pid = 0u32;
    // SAFETY: FFI con puntero a variable local.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    // SAFETY: FFI sin punteros.
    if pid == b.pid && unsafe { IsWindowVisible(hwnd) } != 0 {
        b.hwnd = hwnd;
        return 0;
    }
    1
}

/// Ventana visible de nivel superior de ese proceso.
fn ventana_de(pid: u32) -> Option<HWND> {
    if pid == 0 {
        return None;
    }
    let mut b = Busqueda { pid, hwnd: null_mut() };
    // SAFETY: `b` vive hasta que EnumWindows vuelve.
    unsafe { EnumWindows(Some(al_enumerar), &mut b as *mut Busqueda as LPARAM) };
    (!b.hwnd.is_null()).then_some(b.hwnd)
}

/// Rectángulo de trabajo del monitor donde está el cursor.
fn monitor_del_cursor() -> RECT {
    let mut p = POINT { x: 0, y: 0 };
    let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    // SAFETY: punteros a variables locales; cbSize inicializado.
    unsafe {
        GetCursorPos(&mut p);
        let m = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(m, &mut mi) != 0 {
            return mi.rcWork;
        }
    }
    RECT { left: 0, top: 0, right: 1920, bottom: 1080 }
}

fn colocar(hwnd: HWND, x: i32, y: i32, w: i32, h: i32) {
    // SAFETY: hwnd válido (acaba de enumerarse). TOPMOST se mantiene aunque SetForegroundWindow falle.
    unsafe {
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW);
        SetForegroundWindow(hwnd);
    }
}

/// Publica el texto y muestra la ventana del lector (la reutiliza si ya está abierta).
pub async fn abrir(est: Compartido, texto: Option<String>, aviso: Option<String>) {
    publicar(&est, texto.as_deref(), aviso.as_deref());
    let cfg = est.prefs().rsvp;
    let area = monitor_del_cursor();
    let (w, h) = (cfg.ancho as i32, cfg.alto as i32);
    let x = area.left + ((area.right - area.left) - w).max(0) / 2;
    let y = area.top + ((area.bottom - area.top) - h).max(0) / 2;

    let pid = est.rsvp.pid_ventana.load(std::sync::atomic::Ordering::Relaxed);
    if let Some(hw) = ventana_de(pid) {
        colocar(hw, x, y, w, h);
        return;
    }
    est.rsvp.pid_ventana.store(0, std::sync::atomic::Ordering::Relaxed);
    let url = format!("http://127.0.0.1:{}/rsvp", est.cfg.servidor.puerto);
    // Perfil propio: con el de la ventana principal, el msedge nuevo le cedería la ventana a ese proceso y no habría PID que seguir.
    let perfil = est.orq.join("memoria").join("edge-perfil-rsvp");
    let Some(edge) = crate::ventana::buscar_edge() else {
        crate::ventana::abrir(&url, &perfil);
        return;
    };
    let hijo = tokio::process::Command::new(edge)
        .arg(format!("--app={url}"))
        .arg(format!("--user-data-dir={}", perfil.display()))
        .arg(format!("--window-size={w},{h}"))
        .arg(format!("--window-position={x},{y}"))
        .arg("--no-first-run")
        // InPrivate y sin sincronización: un perfil nuevo muestra el aviso de «inicio de sesión de Windows» encima del lector.
        .arg("--inprivate")
        .arg("--disable-sync")
        .arg("--no-default-browser-check")
        .spawn();
    let Ok(hijo) = hijo else {
        registro("no se pudo abrir Edge para el lector RSVP");
        return;
    };
    let Some(pid) = hijo.id() else { return };
    est.rsvp.pid_ventana.store(pid, std::sync::atomic::Ordering::Relaxed);
    // El título tarda en aparecer: se sondea hasta ~5 s y entonces se coloca (Edge puede ignorar --window-size/position).
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if let Some(hw) = ventana_de(pid) {
            colocar(hw, x, y, w, h);
            return;
        }
    }
    registro("la ventana del lector RSVP no apareció en 5 s");
}

/// Cierra la ventana del lector (WM_CLOSE).
pub fn cerrar_ventana(est: &Compartido) {
    let pid = est.rsvp.pid_ventana.load(std::sync::atomic::Ordering::Relaxed);
    if let Some(hw) = ventana_de(pid) {
        // SAFETY: hwnd válido.
        unsafe { PostMessageW(hw, WM_CLOSE, 0, 0) };
    }
    est.rsvp.pid_ventana.store(0, std::sync::atomic::Ordering::Relaxed);
}

const _: (u32, u32, u32, u32, *mut c_void) = (MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, null_mut()); // los MOD_* de la parte pura son los de Win32
