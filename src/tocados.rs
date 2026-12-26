//! Qué archivos consultó, creó o modificó cada agente en la sesión (árbol de la pestaña Archivos).
//! Sale de las herramientas que reporta Claude y, para todos, del diff del checkpoint. Se guarda en `tocados.json`.
use crate::{checkpoint::Archivo, sesiones::Sesion};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::PoisonError,
};

/// El orden es la precedencia: leer algo ya modificado no le quita la marca.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tipo {
    Consultado,
    Modificado,
    Creado,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Toque {
    pub tipo: Tipo,
    /// El último que lo tocó.
    pub agente: String,
    /// Milisegundos Unix.
    pub ts: u64,
    pub veces: u32,
    /// Checkpoint de la última orden que lo cambió (para ver su diff).
    #[serde(default)]
    pub ck: Option<u64>,
}

/// Clave: ruta relativa a la carpeta de la sesión, con `/`.
pub type Mapa = BTreeMap<String, Toque>;

/// `(herramienta, ruta)` de las líneas `assistant` de `claude --output-format stream-json`.
pub fn herramientas(linea: &str) -> Vec<(String, String)> {
    let Ok(v) = serde_json::from_str::<Value>(linea) else { return vec![] };
    if v["type"] != "assistant" {
        return vec![];
    }
    v["message"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|b| b["type"] == "tool_use")
        .filter_map(|b| {
            let nombre = b["name"].as_str()?;
            let campo = match nombre {
                "Read" | "Edit" | "MultiEdit" | "Write" => "file_path",
                "NotebookEdit" => "notebook_path",
                "Grep" | "Glob" => "path",
                _ => return None,
            };
            Some((nombre.to_string(), b["input"][campo].as_str()?.to_string()))
        })
        .collect()
}

/// Ruta relativa a `carpeta` con `/`. `None` si queda fuera, sube con `..` o es de `.git`/`.lince`.
pub fn relativa(carpeta: &Path, ruta: &str) -> Option<String> {
    let limpia = |s: &str| s.replace('\\', "/").trim_start_matches("//?/").trim_end_matches('/').to_string();
    let (base, r) = (limpia(&carpeta.to_string_lossy()), limpia(ruta));
    let absoluta = r.starts_with('/') || r.as_bytes().get(1) == Some(&b':');
    let rel = if absoluta {
        // Windows no distingue mayúsculas.
        let cabeza = r.get(..base.len())?;
        if cabeza.to_lowercase() != base.to_lowercase() {
            return None;
        }
        r.get(base.len()..)?.strip_prefix('/')?.to_string()
    } else {
        r.trim_start_matches("./").to_string()
    };
    let mut partes = rel.split('/');
    let primera = partes.next()?;
    let vale = !primera.is_empty() && primera != ".git" && primera != ".lince" && rel.split('/').all(|p| p != "..");
    vale.then_some(rel)
}

/// Aplica un toque. `contar`: es una vez más (el diff no vuelve a contar lo que ya contó la herramienta).
pub fn anotar(mapa: &mut Mapa, ruta: &str, tipo: Tipo, agente: &str, ts: u64, ck: Option<u64>, contar: bool) -> Toque {
    let t = mapa.entry(ruta.to_string()).or_insert(Toque { tipo, agente: agente.to_string(), ts, veces: 0, ck: None });
    t.tipo = t.tipo.max(tipo);
    t.agente = agente.to_string();
    t.ts = ts;
    t.veces += u32::from(contar || t.veces == 0);
    t.ck = ck.or(t.ck);
    t.clone()
}

pub fn cargar(ruta: &Path) -> Mapa {
    std::fs::read_to_string(ruta).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn ahora_ms() -> u64 {
    crate::preview::ahora_ms()
}

/// `accion` es lo que acaba de pasar; `toque.tipo` es el máximo acumulado (leer algo creado antes sigue diciendo «creado»).
fn publicar(ses: &Sesion, mapa: &Mapa, nuevos: Vec<(String, Toque, Tipo)>) {
    if nuevos.is_empty() {
        return;
    }
    for (ruta, toque, accion) in nuevos {
        ses.emitir_de_orden(json!({"t":"tocado","ruta":ruta,"toque":toque,"accion":accion}));
    }
    let escrito = serde_json::to_string(mapa).map_err(std::io::Error::other).and_then(|t| std::fs::write(&ses.tocados_json, t));
    // La carpeta de la sesión puede no existir en pruebas; perder una marca no justifica avisar al usuario.
    if let Err(e) = escrito {
        crate::registro(&format!("no se pudo guardar tocados.json: {e}"));
    }
}

/// Más grande que esto no se copia (el teléfono tampoco lo abre).
const TOPE_COPIA: u64 = 500_000;
/// Órdenes de las que se guarda el «antes».
const ORDENES_CON_COPIA: usize = 60;

fn carpeta_antes(ses: &Sesion, orden: u64) -> PathBuf {
    ses.tocados_json.with_file_name("antes").join(format!("{}-{orden}", ses.conversacion()))
}

fn copia_de(ses: &Sesion, orden: u64, rel: &str) -> PathBuf {
    use sha2::{Digest, Sha256};
    carpeta_antes(ses, orden).join(crate::remoto::hex(&Sha256::digest(rel.to_lowercase().as_bytes())))
}

/// Cómo estaba `rel` antes de que la orden lo cambiara (vacío: no existía). `None`: no quedó copia.
pub fn antes_de(ses: &Sesion, orden: u64, rel: &str) -> Option<String> {
    std::fs::read(copia_de(ses, orden, rel)).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Guarda cómo estaba un archivo antes de su primera edición en la orden: en carpetas sin Git no hay checkpoint con qué
/// comparar. Claude siempre lee antes de editar, así que vale lo leído (`leidos`): al llegar el aviso de la edición, el
/// archivo ya puede estar cambiado.
/// shortcut: no cubre lo que cambie un comando de consola ni a los agentes que no son Claude; para eso, activar Git.
pub fn copiar_antes(ses: &Sesion, orden: u64, leidos: &mut HashMap<String, Vec<u8>>, nombre: &str, ruta: &str) {
    let Some(rel) = relativa(&ses.carpeta, ruta).filter(|r| !r.split('/').any(crate::vista::es_sensible)) else { return };
    let real = ses.carpeta.join(&rel);
    let leer = || match std::fs::metadata(&real) {
        Ok(m) if m.is_file() && m.len() <= TOPE_COPIA => std::fs::read(&real).ok(),
        Ok(_) => None,
        Err(_) => Some(vec![]),
    };
    match nombre {
        "Read" => {
            if let Some(b) = leer() {
                leidos.insert(rel, b);
            }
        }
        "Edit" | "MultiEdit" | "Write" => {
            let destino = copia_de(ses, orden, &rel);
            if destino.exists() {
                return;
            }
            let Some(b) = leidos.remove(&rel).or_else(leer).filter(|b| !b.contains(&0)) else { return };
            let dir = carpeta_antes(ses, orden);
            if !dir.exists() {
                podar(dir.parent().unwrap_or(&dir));
            }
            if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&destino, b)) {
                crate::registro(&format!("no se pudo guardar cómo estaba un archivo antes de la orden: {e}"));
            }
        }
        _ => {}
    }
}

/// Deja sitio para una orden más: borra las copias de las más viejas.
fn podar(base: &Path) {
    let Ok(rd) = std::fs::read_dir(base) else { return };
    let mut v: Vec<_> = rd.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    v.sort();
    for (_, p) in v.iter().take((v.len() + 1).saturating_sub(ORDENES_CON_COPIA)) {
        let _ = std::fs::remove_dir_all(p);
    }
}

/// Una herramienta de un agente Claude. `solo_lectura`: sus intentos de escribir se deniegan, no cuentan.
pub fn herramienta(ses: &Sesion, agente: &str, solo_lectura: bool, nombre: &str, ruta: &str) {
    let Some(rel) = relativa(&ses.carpeta, ruta) else { return };
    let existe = ses.carpeta.join(&rel).is_file();
    let tipo = match nombre {
        "Read" | "Grep" | "Glob" if existe => Tipo::Consultado,
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" if !solo_lectura => {
            if existe { Tipo::Modificado } else { Tipo::Creado }
        }
        _ => return,
    };
    let mut mapa = ses.tocados.lock().unwrap_or_else(PoisonError::into_inner);
    let t = anotar(&mut mapa, &rel, tipo, agente, ahora_ms(), None, true);
    publicar(ses, &mapa, vec![(rel, t, tipo)]);
}

/// Lo que dice el diff del checkpoint `ck` (cubre agentes sin eventos: deepseek, agy…). `inicio`: cuándo empezó la orden.
pub fn del_diff(ses: &Sesion, agente: &str, inicio: u64, ck: u64, archivos: &[Archivo]) {
    let ahora = ahora_ms();
    let mut mapa = ses.tocados.lock().unwrap_or_else(PoisonError::into_inner);
    let nuevos: Vec<(String, Toque, Tipo)> = archivos
        .iter()
        .filter(|a| a.estado != "D") // lo borrado ya no está en el árbol
        .map(|a| {
            let tipo = if a.estado == "A" { Tipo::Creado } else { Tipo::Modificado };
            let ya = mapa.get(&a.ruta).is_some_and(|t| t.agente == agente && t.ts >= inicio && t.tipo != Tipo::Consultado);
            (a.ruta.clone(), anotar(&mut mapa, &a.ruta, tipo, agente, ahora, Some(ck), !ya), tipo)
        })
        .collect();
    publicar(ses, &mapa, nuevos);
}

#[cfg(test)]
#[path = "tocados_tests.rs"]
mod tests;
