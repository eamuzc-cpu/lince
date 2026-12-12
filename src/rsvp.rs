//! Lector RSVP: preparación del texto en bloques (puro), atajos (texto <-> modificadores + VK) y,
//! en Windows, el atajo global, la captura de la selección de cualquier app y la ventana del lector.
use serde::Serialize;

pub const LIMITE_CHARS: usize = 50_000;

// ---------- bloques ----------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bloque {
    pub texto: String,
    /// Duración relativa: la página multiplica por `60000 / wpm` (ms).
    pub peso: f32,
    /// Índice (en caracteres) de la letra pivote del PRIMER token.
    pub orp: usize,
    /// El bloque abre una frase (la primera o la que sigue a `. ! ? …`).
    pub frase_ini: bool,
}

/// Quita cierres de comillas/paréntesis al final: `"fin."` y `fin.)` terminan en `.`.
fn sin_cierres(t: &str) -> &str {
    t.trim_end_matches(['"', '\'', ')', ']', '}', '»', '”', '’', '*'])
}

/// ¿El token cierra una frase? (`. ! ? …`; los dos puntos no cuentan como frase).
pub fn fin_de_frase(t: &str) -> bool {
    sin_cierres(t).ends_with(['.', '!', '?', '…'])
}

/// Pausa extra tras el token: ×1.5 en `. ! ? : …`, ×1.2 en `, ;`, ×1 en el resto.
pub fn factor_puntuacion(t: &str) -> f32 {
    let s = sin_cierres(t);
    if s.ends_with(['.', '!', '?', '…', ':']) {
        1.5
    } else if s.ends_with([',', ';']) {
        1.2
    } else {
        1.0
    }
}

/// Palabras de más de 12 letras (o dígitos) pesan ×1.3.
pub fn factor_palabra(t: &str) -> f32 {
    if t.chars().filter(|c| c.is_alphanumeric()).count() > 12 { 1.3 } else { 1.0 }
}

/// Letra pivote (ORP) por largo de palabra, 0-based: 1→0, 2–5→1, 6–9→2, 10–13→3, 14+→4.
pub fn orp_indice(largo: usize) -> usize {
    match largo {
        0 | 1 => 0,
        2..=5 => 1,
        6..=9 => 2,
        10..=13 => 3,
        _ => 4,
    }
}

/// Índice del pivote dentro del token (en caracteres), saltando la puntuación inicial (`"¿Hola` → la `o`).
pub fn orp_en_token(t: &str) -> usize {
    let chars: Vec<char> = t.chars().collect();
    let ini = chars.iter().position(|c| c.is_alphanumeric()).unwrap_or(0);
    let fin = chars.iter().rposition(|c| c.is_alphanumeric()).map_or(chars.len(), |i| i + 1);
    let nucleo = fin.saturating_sub(ini).max(1);
    (ini + orp_indice(nucleo)).min(chars.len().saturating_sub(1))
}

/// Peso de un bloque: suma del peso de sus palabras por la pausa del último token.
pub fn peso_bloque(tokens: &[&str]) -> f32 {
    let base: f32 = tokens.iter().map(|t| factor_palabra(t)).sum();
    base * tokens.last().map_or(1.0, |t| factor_puntuacion(t))
}

/// Milisegundos que dura un bloque de `peso` a `wpm` palabras por minuto.
#[cfg_attr(not(test), allow(dead_code))]
pub fn duracion_ms(peso: f32, wpm: u32) -> f64 {
    60_000.0 / f64::from(wpm.max(1)) * f64::from(peso)
}

/// Texto limitado a `LIMITE_CHARS` caracteres. Devuelve (texto, ¿se recortó?).
pub fn limitar(texto: &str) -> (String, bool) {
    if texto.chars().count() <= LIMITE_CHARS { (texto.to_string(), false) } else { (texto.chars().take(LIMITE_CHARS).collect(), true) }
}

/// Divide el texto en bloques de hasta `chunk` palabras. Un bloque se corta antes si su última palabra cierra frase.
pub fn dividir_bloques(texto: &str, chunk: usize) -> Vec<Bloque> {
    let chunk = chunk.clamp(1, 5);
    let mut out = vec![];
    let mut actual: Vec<&str> = vec![];
    let mut frase_nueva = true;
    let mut ini_actual = true;
    let cerrar = |actual: &mut Vec<&str>, ini: bool, out: &mut Vec<Bloque>| {
        if actual.is_empty() {
            return;
        }
        out.push(Bloque { texto: actual.join(" "), peso: peso_bloque(actual), orp: orp_en_token(actual[0]), frase_ini: ini });
        actual.clear();
    };
    for t in texto.split_whitespace() {
        if actual.is_empty() {
            ini_actual = frase_nueva;
        }
        actual.push(t);
        frase_nueva = fin_de_frase(t);
        if actual.len() >= chunk || frase_nueva {
            cerrar(&mut actual, ini_actual, &mut out);
        }
    }
    cerrar(&mut actual, ini_actual, &mut out);
    out
}

// ---------- atajos ----------

pub const MOD_ALT: u32 = 1;
pub const MOD_CONTROL: u32 = 2;
pub const MOD_SHIFT: u32 = 4;
pub const MOD_WIN: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Atajo {
    pub mods: u32,
    pub vk: u32,
}

const TECLAS: [(&str, u32); 15] = [
    ("Space", 0x20), ("Enter", 0x0D), ("Esc", 0x1B), ("Tab", 0x09), (".", 0xBE), (",", 0xBC), ("-", 0xBD),
    ("Up", 0x26), ("Down", 0x28), ("Left", 0x25), ("Right", 0x27), ("Backspace", 0x08), ("Delete", 0x2E), ("Insert", 0x2D), ("Ñ", 0xC0),
];

fn vk_de(nombre: &str) -> Option<u32> {
    let n = nombre.trim();
    if n.chars().count() == 1 {
        let c = n.chars().next()?.to_ascii_uppercase();
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c as u32);
        }
    }
    if let Some(f) = n.strip_prefix(['F', 'f']).and_then(|d| d.parse::<u32>().ok()).filter(|d| (1..=12).contains(d)) {
        return Some(0x6F + f);
    }
    let bajo = n.to_ascii_lowercase();
    let alias = match bajo.as_str() {
        "escape" => "Esc",
        "return" => "Enter",
        "period" => ".",
        "comma" => ",",
        "spacebar" | " " => "Space",
        "ñ" => "Ñ",
        "arrowup" => "Up",
        "arrowdown" => "Down",
        "arrowleft" => "Left",
        "arrowright" => "Right",
        _ => n,
    };
    TECLAS.iter().find(|(k, _)| k.eq_ignore_ascii_case(alias)).map(|(_, v)| *v)
}

fn nombre_de(vk: u32) -> Option<String> {
    if (0x41..=0x5A).contains(&vk) || (0x30..=0x39).contains(&vk) {
        return char::from_u32(vk).map(|c| c.to_string());
    }
    if (0x70..=0x7B).contains(&vk) {
        return Some(format!("F{}", vk - 0x6F));
    }
    TECLAS.iter().find(|(_, v)| *v == vk).map(|(k, _)| (*k).to_string())
}

/// `"Ctrl+Alt+R"` -> modificadores + tecla virtual. Exige al menos un modificador y exactamente una tecla.
pub fn parse_atajo(s: &str) -> Result<Atajo, String> {
    let mut mods = 0;
    let mut vk = None;
    for parte in s.split('+').map(str::trim) {
        if parte.is_empty() {
            // "Ctrl++" no es válido; el signo + como tecla no se admite
            return Err("atajo vacío o con '+' de más".into());
        }
        match parte.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" | "mayus" => mods |= MOD_SHIFT,
            "win" | "meta" | "super" => mods |= MOD_WIN,
            _ => {
                if vk.is_some() {
                    return Err(format!("más de una tecla en «{s}»"));
                }
                vk = Some(vk_de(parte).ok_or_else(|| format!("tecla desconocida: «{parte}»"))?);
            }
        }
    }
    let vk = vk.ok_or("falta la tecla")?;
    if mods == 0 {
        return Err("el atajo necesita al menos un modificador (Ctrl, Alt, Shift o Win)".into());
    }
    Ok(Atajo { mods, vk })
}

/// Forma canónica: `Ctrl+Alt+Shift+Win+Tecla`.
pub fn formatear_atajo(a: &Atajo) -> String {
    let mut p: Vec<String> = vec![];
    for (m, n) in [(MOD_CONTROL, "Ctrl"), (MOD_ALT, "Alt"), (MOD_SHIFT, "Shift"), (MOD_WIN, "Win")] {
        if a.mods & m != 0 {
            p.push(n.into());
        }
    }
    p.push(nombre_de(a.vk).unwrap_or_else(|| format!("VK{:#04x}", a.vk)));
    p.join("+")
}

/// Normaliza un atajo escrito de cualquier forma a su forma canónica (para comparar conflictos).
pub fn normalizar_atajo(s: &str) -> Result<String, String> {
    parse_atajo(s).map(|a| formatear_atajo(&a))
}

// ---------- estado compartido y publicación del texto (el texto vive solo en memoria) ----------

use crate::Compartido;
use serde_json::{Value, json};
use std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicU32, AtomicU64, Ordering},
};
use tokio::sync::broadcast;

pub struct RsvpEstado {
    /// Eventos para la ventana del lector y para la UI: `rsvp` (estado del atajo) y `texto` (hay texto nuevo).
    pub tx: broadcast::Sender<Value>,
    /// Último texto preparado (id + payload). Nunca va al disco, a los logs ni al Bus de sesión.
    pub ultimo: Mutex<Option<(u64, Value)>>,
    pub n: AtomicU64,
    /// "pendiente" | "ok" | "atajo_ocupado" | "atajo_invalido"
    pub estado_atajo: Mutex<String>,
    /// Hilo del atajo global (para avisarle de un cambio de combinación).
    pub hilo: AtomicU32,
    pub pendiente: Mutex<Option<String>>,
    /// PID del Edge de la ventana del lector (0 = ninguna).
    pub pid_ventana: AtomicU32,
}

impl RsvpEstado {
    pub fn nuevo() -> Self {
        Self {
            tx: broadcast::channel(16).0,
            ultimo: Mutex::new(None),
            n: AtomicU64::new(0),
            estado_atajo: Mutex::new("pendiente".into()),
            hilo: AtomicU32::new(0),
            pendiente: Mutex::new(None),
            pid_ventana: AtomicU32::new(0),
        }
    }

    pub fn poner_estado(&self, estado: &str, atajo: &str) {
        *self.estado_atajo.lock().unwrap_or_else(PoisonError::into_inner) = estado.to_string();
        // Sin suscriptores `send` falla: es normal.
        let _ = self.tx.send(json!({"t": "rsvp", "estado": estado, "atajo": atajo}));
    }

    /// Lo que se manda a un cliente que acaba de conectarse.
    pub fn repetir(&self, atajo: &str) -> Vec<Value> {
        let mut v = vec![json!({"t": "rsvp", "estado": *self.estado_atajo.lock().unwrap_or_else(PoisonError::into_inner), "atajo": atajo})];
        if let Some((id, _)) = &*self.ultimo.lock().unwrap_or_else(PoisonError::into_inner) {
            v.push(json!({"t": "texto", "id": id}));
        }
        v
    }

    pub fn payload(&self, id: u64) -> Option<Value> {
        self.ultimo.lock().unwrap_or_else(PoisonError::into_inner).as_ref().filter(|(i, _)| *i == id).map(|(_, p)| p.clone())
    }
}

/// Prepara el texto (bloques según la configuración actual), lo guarda en memoria y avisa a la ventana. Devuelve el id.
pub fn publicar(est: &Compartido, texto: Option<&str>, aviso: Option<&str>) -> u64 {
    let cfg = est.prefs().rsvp;
    let (limpio, recortado) = texto.map(limitar).unwrap_or_default();
    let bloques = dividir_bloques(&limpio, cfg.chunk as usize);
    let mensaje = if bloques.is_empty() { Some("No hay texto seleccionado".to_string()) } else { aviso.map(str::to_string).or(recortado.then(|| format!("Texto recortado a {LIMITE_CHARS} caracteres"))) };
    let id = est.rsvp.n.fetch_add(1, Ordering::Relaxed) + 1;
    let payload = json!({"id": id, "bloques": bloques, "mensaje": mensaje, "config": cfg});
    *est.rsvp.ultimo.lock().unwrap_or_else(PoisonError::into_inner) = Some((id, payload));
    let _ = est.rsvp.tx.send(json!({"t": "texto", "id": id}));
    id
}

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

#[cfg(not(windows))]
pub fn iniciar(_est: Compartido) {}
#[cfg(not(windows))]
pub fn reconfigurar(_est: &Compartido, _atajo: &str) {}
#[cfg(not(windows))]
pub async fn abrir(est: Compartido, texto: Option<String>, aviso: Option<String>) {
    publicar(&est, texto.as_deref(), aviso.as_deref());
}
#[cfg(not(windows))]
pub fn cerrar_ventana(_est: &Compartido) {}

#[cfg(test)]
#[path = "rsvp_tests.rs"]
mod tests;