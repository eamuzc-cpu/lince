//! Llaves de API guardadas desde Configuración. Cifradas con DPAPI en `%LOCALAPPDATA%\Lince\llaves.json` (nunca en `memoria/`
//! ni en `lince.toml`). Prioridad: la guardada en Lince > la variable de Windows. Al lanzar un agente solo se inyectan las que
//! él declara en `env_permitidas`. La llave completa nunca sale de aquí hacia la UI, la API, los eventos ni los logs:
//! solo sus últimos 4 caracteres, y la llave sola viaja a su proveedor (`probar`).
use crate::{config::AgenteCfg, saldos::Llave};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

const ARCHIVO: &str = "llaves.json";
const AGENTE_PRUEBA_NVIDIA: &str = "z-ai/glm-5.3-flash";

/// Carpeta de las llaves: `%LOCALAPPDATA%\Lince`. `None` si no hay (no se guarda nada).
pub fn dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()).map(|p| PathBuf::from(p).join("Lince"))
}

/// Nombre de variable que se puede guardar: mayúsculas, dígitos y `_`, y de las que Lince ya trata como secretas
/// (`*_API_KEY`, `*_TOKEN`, `*SECRET*`). Así nadie guarda `PATH` ni `COMSPEC` para inyectárselo a un agente.
pub fn nombre_valido(n: &str) -> bool {
    (5..=64).contains(&n.len())
        && n.starts_with(|c: char| c.is_ascii_uppercase())
        && n.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && crate::agente::sensible(n, &[])
}

/// Normaliza lo que escribió el usuario (`nvidia_api_key ` → `NVIDIA_API_KEY`).
pub fn nombre_normal(n: &str) -> String {
    n.trim().to_ascii_uppercase()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn de_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

fn leer_mapa(dir: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(dir.join(ARCHIVO)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn escribir_mapa(dir: &Path, m: &BTreeMap<String, String>) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("no se pudo crear la carpeta de llaves: {e}"))?;
    let tmp = dir.join(format!("{ARCHIVO}.tmp"));
    let texto = serde_json::to_string_pretty(m).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, texto).and_then(|()| std::fs::rename(&tmp, dir.join(ARCHIVO))).map_err(|e| format!("no se pudo guardar la llave: {e}"))
}

/// Guarda (cifrada) la llave de `nombre`; reemplaza la anterior. Sin DPAPI no guarda nada: nunca cae a texto plano.
pub fn guardar(dir: &Path, nombre: &str, valor: &str) -> Result<(), String> {
    let nombre = nombre_normal(nombre);
    if !nombre_valido(&nombre) {
        return Err("el nombre debe ir en MAYÚSCULAS y terminar en _API_KEY o _TOKEN (o contener SECRET)".into());
    }
    let llave = Llave::nueva(valor).ok_or("la llave está vacía, es demasiado larga o lleva espacios o caracteres no válidos")?;
    crate::secretos::conocer(llave.secreto());
    let cifrada = crate::dpapi::cifrar(llave.secreto().as_bytes()).ok_or("no se pudo cifrar con DPAPI: la llave no se guardó")?;
    let mut m = leer_mapa(dir);
    m.insert(nombre, hex(&cifrada));
    escribir_mapa(dir, &m)
}

/// Quita la llave guardada en Lince. `true` si había una. La variable de Windows no se toca.
pub fn borrar(dir: &Path, nombre: &str) -> Result<bool, String> {
    let mut m = leer_mapa(dir);
    let habia = m.remove(&nombre_normal(nombre)).is_some();
    if habia {
        escribir_mapa(dir, &m)?;
    }
    Ok(habia)
}

/// La llave guardada en Lince para `nombre`, ya descifrada.
pub fn de_lince(dir: &Path, nombre: &str) -> Option<Llave> {
    let c = de_hex(leer_mapa(dir).get(&nombre_normal(nombre))?)?;
    let llave = String::from_utf8(crate::dpapi::descifrar(&c)?).ok().and_then(|t| Llave::nueva(&t))?;
    crate::secretos::conocer(llave.secreto()); // el escudo la tapa en cualquier prompt, aunque no tenga forma de llave
    Some(llave)
}

/// Al arrancar: todas las guardadas quedan conocidas por el escudo, las use un agente o no.
pub fn conocer_todas(dir: &Path) {
    for nombre in leer_mapa(dir).keys() {
        let _ = de_lince(dir, nombre);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Origen {
    Lince,
    Windows,
    Falta,
}

/// La que vale: la de Lince y, si no hay, la variable de Windows.
pub fn efectiva(dir: Option<&Path>, nombre: &str) -> (Origen, Option<Llave>) {
    if let Some(l) = dir.and_then(|d| de_lince(d, nombre)) {
        return (Origen::Lince, Some(l));
    }
    match std::env::var(nombre).ok().and_then(|v| Llave::nueva(&v)) {
        Some(l) => (Origen::Windows, Some(l)),
        None => (Origen::Falta, None),
    }
}

/// Atajo para quien solo necesita el valor (los saldos de DeepSeek).
pub fn valor(nombre: &str) -> Option<Llave> {
    efectiva(dir().as_deref(), nombre).1
}

/// Para mostrar: `…ab12`. Con menos de 12 caracteres no se enseña ninguno (no se regala media llave).
pub fn ultimos4(l: &Llave) -> String {
    let s = l.secreto();
    if s.len() < 12 { "…".into() } else { format!("…{}", &s[s.len() - 4..]) }
}

/// Una fila de la sección «Llaves de API». No tiene campo para la llave: no hay forma de serializarla.
#[derive(Debug, Serialize, PartialEq)]
pub struct Fila {
    pub nombre: String,
    pub origen: Origen,
    pub ultimos4: Option<String>,
    /// Ids de los agentes que la declaran en `env_permitidas`.
    pub agentes: Vec<String>,
    /// Hay una prueba para su proveedor.
    pub probable: bool,
    /// Además de la de Lince, existe la variable de Windows (si se borra la de Lince, vuelve a valer esa).
    pub en_windows: bool,
}

/// Una fila por variable que algún agente pida en `env_permitidas`, más las que el usuario guardó a mano.
pub fn filas(dir: Option<&Path>, agentes: &[AgenteCfg]) -> Vec<Fila> {
    let mut quien: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for a in agentes {
        for v in &a.env_permitidas {
            let n = nombre_normal(v);
            if nombre_valido(&n) {
                let l = quien.entry(n).or_default();
                if !l.contains(&a.id) {
                    l.push(a.id.clone());
                }
            }
        }
    }
    let guardadas: BTreeSet<String> = dir.map(|d| leer_mapa(d).into_keys().collect()).unwrap_or_default();
    for n in guardadas {
        quien.entry(n).or_default();
    }
    quien
        .into_iter()
        .map(|(nombre, agentes)| {
            let (origen, l) = efectiva(dir, &nombre);
            Fila { probable: proveedor(&nombre).is_some(), en_windows: std::env::var(&nombre).ok().and_then(|v| Llave::nueva(&v)).is_some(), ultimos4: l.as_ref().map(ultimos4), origen, agentes, nombre }
        })
        .collect()
}

// ---------- probar ----------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Proveedor {
    Nvidia,
    Deepseek,
}

fn proveedor(nombre: &str) -> Option<Proveedor> {
    match nombre_normal(nombre).as_str() {
        "NVIDIA_API_KEY" => Some(Proveedor::Nvidia),
        "DEEPSEEK_API_KEY" => Some(Proveedor::Deepseek),
        _ => None,
    }
}

#[derive(Debug, Serialize, PartialEq)]
pub struct Prueba {
    pub ok: bool,
    pub estado: Option<u16>,
    pub mensaje: String,
}

/// Dónde se prueba cada proveedor. Las variables `LINCE_*_BASE` existen para los tests (un servidor local) y SOLO valen si
/// apuntan a loopback: con cualquier otra URL se usa el proveedor de verdad, así la llave nunca se manda a un tercero.
fn base(p: Proveedor) -> String {
    let var = match p {
        Proveedor::Nvidia => "LINCE_NVIDIA_BASE",
        Proveedor::Deepseek => "LINCE_DEEPSEEK_BASE",
    };
    base_de(p, std::env::var(var).ok())
}

fn base_de(p: Proveedor, anulada: Option<String>) -> String {
    let defecto = match p {
        Proveedor::Nvidia => "https://integrate.api.nvidia.com/v1",
        Proveedor::Deepseek => "https://api.deepseek.com",
    };
    anulada
        .and_then(|v| crate::preview::destino_valido(&v, &[]).ok()) // http y loopback, sin credenciales
        .map_or_else(|| defecto.to_string(), |u| u.as_str().trim_end_matches('/').to_string())
}

/// El texto que ve el usuario para cada respuesta del proveedor.
pub fn mensaje_de(p: &str, estado: u16) -> (bool, String) {
    match estado {
        200..=299 => (true, format!("{p} aceptó la llave ({estado}): funciona.")),
        401 | 403 => (false, format!("{p} rechazó la llave ({estado}): está revocada, vencida o mal copiada.")),
        429 => (false, format!("{p} respondió 429: demasiadas peticiones ahora; vuelve a probar en un minuto.")),
        s if s >= 500 => (false, format!("{p} falló por su lado ({s}); no se pudo comprobar la llave.")),
        s => (false, format!("{p} respondió {s}; no se pudo comprobar la llave.")),
    }
}

/// Una petición mínima y autenticada a su proveedor: 200 = funciona, 401 = mala, 429 = límite.
pub async fn probar(nombre: &str, llave: &Llave) -> Result<Prueba, String> {
    let Some(p) = proveedor(nombre) else { return Err("no hay una prueba para esta variable".into()) };
    let cliente = reqwest::Client::builder().no_proxy().timeout(std::time::Duration::from_secs(25)).build().map_err(|e| e.to_string())?;
    let (nom, req) = match p {
        Proveedor::Nvidia => (
            "NVIDIA",
            cliente.post(format!("{}/chat/completions", base(p))).header("content-type", "application/json").body(
                serde_json::json!({"model": AGENTE_PRUEBA_NVIDIA, "messages": [{"role": "user", "content": "ok"}], "max_tokens": 1}).to_string(),
            ),
        ),
        Proveedor::Deepseek => ("DeepSeek", cliente.get(format!("{}/models", base(p)))),
    };
    Ok(match req.bearer_auth(llave.secreto()).send().await {
        Ok(r) => {
            let estado = r.status().as_u16();
            let (ok, mensaje) = mensaje_de(nom, estado);
            Prueba { ok, estado: Some(estado), mensaje }
        }
        // El error de reqwest lleva la URL, no la cabecera; aun así pasa por el redactor.
        Err(e) => Prueba { ok: false, estado: None, mensaje: crate::secretos::redactar(&format!("No se pudo contactar con {nom}: {e}")).into_owned() },
    })
}

/// Lo que hay que inyectarle a un agente: solo lo guardado en Lince y solo lo que declara en `env_permitidas`.
/// (Las variables de Windows ya las hereda, salvo que Lince guarde otra.)
pub fn para_agente(dir: &Path, permitidas: &[String]) -> Vec<(String, Llave)> {
    permitidas.iter().filter_map(|n| de_lince(dir, n).map(|l| (nombre_normal(n), l))).collect()
}

#[cfg(test)]
#[path = "llaves_tests.rs"]
mod tests;
