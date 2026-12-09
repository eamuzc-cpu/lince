//! Escudo de secretos: el ÚNICO filtro para lo que sale hacia un modelo (prompts, pedidos, script NVIDIA) y para lo que se
//! guarda o se muestra (SSE, base de datos, memoria, notas, lince.log). Tapa llaves con prefijo conocido, JWT, claves
//! privadas PEM, valores de aspecto aleatorio asignados a un nombre de llave y las llaves que Lince conoce.
//! Un hash de git o un UUID sueltos no se tocan.
use serde_json::Value;
use std::{borrow::Cow, sync::RwLock};

pub const MARCA: &str = "[SECRETO-OCULTO]";

/// Valores exactos que se tapan aunque no tengan forma de llave: las guardadas en Configuración y las del entorno.
static CONOCIDOS: RwLock<Vec<String>> = RwLock::new(Vec::new());

pub fn conocer(valor: &str) {
    let valor = valor.trim();
    if valor.len() < 8 {
        return;
    }
    let mut v = CONOCIDOS.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    if !v.iter().any(|x| x == valor) {
        v.push(valor.to_string());
    }
}

/// (prefijo, mínimo de caracteres que deben seguirle). `sk-` cubre también `sk-ant-`.
const PREFIJOS: [(&str, usize); 7] = [("sk-", 16), ("ghp_", 20), ("github_pat_", 20), ("AIza", 20), ("xox", 10), ("Bearer ", 12), ("nvapi-", 16)];

fn de_llave(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'+' | b'/' | b'=' | b'~')
}

/// Si en `i` empieza un secreto: (largo del prefijo, fin del secreto).
fn secreto_en(s: &str, i: usize) -> Option<(usize, usize)> {
    let b = s.as_bytes();
    // «desk-top» o «risk-free» no son llaves: el prefijo tiene que empezar palabra.
    if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
        return None;
    }
    let (prefijo, minimo) = PREFIJOS.into_iter().find(|(p, _)| b[i..].starts_with(p.as_bytes()))?;
    let desde = i + prefijo.len();
    let fin = desde + b[desde..].iter().take_while(|&&c| de_llave(c)).count();
    (fin - desde >= minimo).then_some((prefijo.len(), fin))
}

/// Bloque PEM de clave privada entero (hasta su línea END, o hasta el final si llegó cortado).
fn pem_en(s: &str, i: usize) -> Option<usize> {
    let resto = s[i..].strip_prefix("-----BEGIN ")?;
    let cabecera = &resto[..resto.find("-----")?];
    if cabecera.len() > 60 || !cabecera.contains("PRIVATE KEY") {
        return None;
    }
    let fin = resto.find("-----END ").and_then(|e| resto[e + 9..].find("-----").map(|f| e + 9 + f + 5));
    Some(fin.map_or(s.len(), |f| i + 11 + f))
}

/// JWT: `eyJ….eyJ….firma`.
fn jwt_en(b: &[u8], i: usize) -> Option<usize> {
    if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
        return None;
    }
    let trozo = |desde: usize| desde + b[desde..].iter().take_while(|&&c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_').count();
    let a = trozo(i);
    if !b[i..].starts_with(b"eyJ") || a - i < 10 || b.get(a) != Some(&b'.') || !b[a + 1..].starts_with(b"eyJ") {
        return None;
    }
    let m = trozo(a + 1);
    if m - a < 10 || b.get(m) != Some(&b'.') {
        return None;
    }
    let f = trozo(m + 1);
    (f - m > 10).then_some(f)
}

const NOMBRES_DE_LLAVE: [&str; 9] = ["key", "token", "secret", "password", "passwd", "credential", "contraseña", "clave", "auth"];

fn entropia(v: &[u8]) -> f64 {
    let mut cuenta = [0u32; 256];
    v.iter().for_each(|&c| cuenta[c as usize] += 1);
    let n = v.len() as f64;
    cuenta.iter().filter(|&&c| c > 0).map(|&c| -(f64::from(c) / n) * (f64::from(c) / n).log2()).sum()
}

fn es_uuid(v: &[u8]) -> bool {
    v.len() == 36 && v.iter().enumerate().all(|(i, &c)| if matches!(i, 8 | 13 | 18 | 23) { c == b'-' } else { c.is_ascii_hexdigit() })
}

/// `API_KEY = "x9f…"`: el valor de aspecto aleatorio asignado en `i` (que es un `=` o `:`) a un nombre de llave.
fn asignado_en(s: &str, i: usize) -> Option<(usize, usize)> {
    let b = s.as_bytes();
    let comilla_o_espacio = |c: u8| matches!(c, b' ' | b'\t' | b'"' | b'\'' | b'`' | b'\\');
    let fin_nombre = i - b[..i].iter().rev().take_while(|&&c| comilla_o_espacio(c)).count();
    let ini_nombre = fin_nombre - b[..fin_nombre].iter().rev().take_while(|&&c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-' || c >= 0x80).count();
    let nombre = s.get(ini_nombre..fin_nombre)?.to_lowercase();
    if !NOMBRES_DE_LLAVE.iter().any(|n| nombre.contains(n)) {
        return None;
    }
    let desde = i + 1 + b[i + 1..].iter().take_while(|&&c| comilla_o_espacio(c)).count();
    let fin = desde + b[desde..].iter().take_while(|&&c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'+' | b'/' | b'=' | b'~')).count();
    if secreto_en(s, desde).is_some() {
        return None; // ya lo tapa la regla de su prefijo, que lo conserva
    }
    let v = &b[desde..fin];
    let digitos = v.iter().filter(|c| c.is_ascii_digit()).count();
    let letras = v.iter().filter(|c| c.is_ascii_alphabetic()).count();
    // Dos «/» ya es una ruta; un identificador de código casi no lleva cifras.
    (v.len() >= 20 && digitos >= 3 && letras >= 4 && !es_uuid(v) && v.iter().filter(|&&c| c == b'/').count() < 2 && entropia(v) >= 3.5).then_some((desde, fin))
}

/// Los trozos de `s` que son secretos (inicio, fin), en orden y sin pisarse.
pub fn tramos(s: &str) -> Vec<(usize, usize)> {
    let conocidos = CONOCIDOS.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    let b = s.as_bytes();
    // Tramos a tapar (inicio, fin); después se unen los que se pisen.
    let mut tramos: Vec<(usize, usize)> = conocidos.iter().flat_map(|v| s.match_indices(v.as_str()).map(|(i, m)| (i, i + m.len()))).collect();
    let mut i = 0;
    while i < b.len() {
        // Solo inicios ASCII, así el corte nunca cae dentro de un carácter.
        let hallado = match b[i] {
            b'-' => pem_en(s, i).map(|f| (i, f)),
            b'e' => jwt_en(b, i).map(|f| (i, f)),
            b'=' | b':' => asignado_en(s, i),
            b's' | b'g' | b'A' | b'x' | b'B' | b'n' => secreto_en(s, i).map(|(largo, f)| (i + largo, f)),
            _ => None,
        };
        match hallado {
            Some((desde, fin)) => {
                tramos.push((desde, fin));
                i = fin.max(i + 1);
            }
            None => i += 1,
        }
    }
    tramos.sort_unstable();
    let mut unidos: Vec<(usize, usize)> = Vec::new();
    for (desde, fin) in tramos {
        match unidos.last_mut() {
            Some(u) if desde < u.1 => u.1 = u.1.max(fin),
            _ => unidos.push((desde, fin)),
        }
    }
    unidos
}

/// Como `redactar`, y además cuántos secretos tapó.
pub fn ocultar(s: &str) -> (Cow<'_, str>, usize) {
    let tramos = tramos(s);
    if tramos.is_empty() {
        return (Cow::Borrowed(s), 0);
    }
    let (mut out, mut copiado) = (String::new(), 0);
    for &(desde, fin) in &tramos {
        out.push_str(&s[copiado..desde]);
        out.push_str(MARCA);
        copiado = fin;
    }
    out.push_str(&s[copiado..]);
    (Cow::Owned(out), tramos.len())
}

pub fn redactar(s: &str) -> Cow<'_, str> {
    ocultar(s).0
}

/// Mientras un texto llega a trozos, una llave a medias aún es demasiado corta para reconocerse: se retiene la última
/// palabra si empieza como una.
pub fn sin_llave_a_medias(s: &str) -> &str {
    let desde = s.rfind(char::is_whitespace).map_or(0, |i| i + s[i..].chars().next().map_or(1, char::len_utf8));
    let ultima = &s[desde..];
    let parece = PREFIJOS.iter().any(|(p, _)| ultima.contains(p.trim_end()));
    if parece { &s[..desde] } else { s }
}

/// Redacta todas las cadenas de un evento (las claves no: son nuestras).
pub fn redactar_json(v: &mut Value) {
    match v {
        Value::String(s) => {
            if let Cow::Owned(limpio) = redactar(s) {
                *s = limpio;
            }
        }
        Value::Array(a) => a.iter_mut().for_each(redactar_json),
        Value::Object(o) => o.values_mut().for_each(redactar_json),
        _ => {}
    }
}

#[cfg(test)]
#[path = "secretos_tests.rs"]
mod tests;
