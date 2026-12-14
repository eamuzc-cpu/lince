//! Verificación tras cada orden: lo que un agente no debía tocar se devuelve a como estaba.
//! - Un agente de solo lectura que no es Claude (su CLI no se puede garantizar): cualquier cambio en la carpeta.
//! - Cualquier agente: cambios dentro de la carpeta de Lince o de sus datos.
//! - Un sistema hijo (v23): cambios en su repo fuera de la carpeta de su contrato.
//!
//! Solo ve lo que ve git (repos, archivos no ignorados). Antes de revertir se deja una ref para recuperar.
use crate::{
    Estado,
    checkpoint::{self, Archivo},
    config::{AgenteCfg, Formato},
    sesiones::Sesion,
};
use std::path::{Path, PathBuf};

/// ¿Hay que comprobar que este agente no escribió nada? (A Claude lo frena su CLI: `plan` y herramientas prohibidas.)
pub fn verificable(cfg: &AgenteCfg) -> bool {
    cfg.solo_lectura && cfg.formato != Formato::ClaudeStream
}

/// ¿`ruta` queda dentro de alguna carpeta protegida? Windows no distingue mayúsculas.
pub fn prohibida(ruta: &Path, protegidas: &[PathBuf]) -> bool {
    // Con `/`: los dos sistemas la separan en carpetas. Con `\`, en Linux la ruta entera sería un solo nombre.
    let bajo = |p: &Path| PathBuf::from(crate::fs::limpiar(p).to_string_lossy().replace('\\', "/").to_lowercase());
    let r = bajo(ruta);
    protegidas.iter().any(|p| r.starts_with(bajo(p)))
}

struct Foto {
    carpeta: PathBuf,
    hash: String,
    /// Todo cambio cuenta (si no, solo los de rutas protegidas).
    todo: bool,
    /// Lo que cambie fuera de aquí se revierte (sistemas hijos).
    permitida: Option<PathBuf>,
    /// Solo se informa, no se revierte: la carpeta real de un sistema que trabaja en una copia (puedes ser tú).
    solo_avisar: bool,
    /// La carpeta de Lince: foto con binarios incluidos.
    completa: bool,
}

/// Las fotos de antes de la orden.
#[derive(Default)]
pub struct Vigia {
    fotos: Vec<Foto>,
    /// No se pudo fotografiar una carpeta que había que vigilar.
    pub fallo: Option<String>,
}

async fn fotografiar(carpeta: &Path, tmp: &Path, mensaje: &str, completa: bool) -> Result<String, String> {
    if completa { checkpoint::foto_completa(carpeta, tmp, mensaje).await } else { checkpoint::foto(carpeta, tmp, mensaje).await }
}

pub async fn antes(est: &Estado, ses: &Sesion, cfg: &AgenteCfg) -> Vigia {
    let mut v = Vigia::default();
    let todo = verificable(cfg);
    let mut objetivos = vec![];
    let mut vigiladas = vec![];
    if !cfg.solo_lectura
        && let Some(real) = ses.sistema.get().and_then(|v| v.carpeta_real())
        && let Ok(raiz) = crate::git::git_env(&real, &["rev-parse", "--show-toplevel"], &[], 30).await
        && let Some(raiz) = crate::fs::normalizar(Path::new(raiz.trim()))
        && let Ok(hash) = checkpoint::foto(&raiz, &est.temporales(), "vigilancia").await
    {
        vigiladas.push(Foto { carpeta: raiz, hash, todo: true, permitida: None, solo_avisar: true, completa: false });
    }
    if todo || ses.ve_orq {
        objetivos.push((ses.carpeta.clone(), todo, None));
    }
    if let Some(sis) = ses.sistema.get()
        && let Ok(raiz) = crate::git::git_env(&ses.carpeta, &["rev-parse", "--show-toplevel"], &[], 30).await
        && let Some(raiz) = crate::fs::normalizar(Path::new(raiz.trim()))
    {
        if sis.carpeta_real().is_some() {
            objetivos.push((raiz, false, Some(ses.carpeta.clone()))); // en su copia: lo de fuera de su carpeta se revierte
        } else if !cfg.solo_lectura
            && let Ok(hash) = checkpoint::foto(&raiz, &est.temporales(), "vigilancia").await
        {
            // «En tu carpeta» (decisión del usuario): fuera de su carpeta solo se avisa, no se revierte.
            vigiladas.push(Foto { carpeta: raiz, hash, todo: true, permitida: None, solo_avisar: true, completa: false });
        }
    }
    // La carpeta de Lince puede ser un repo aparte (anidado o fuera de la sesión): su foto es propia.
    if est.orq.join(".git").exists() && est.orq != ses.carpeta {
        objetivos.push((est.orq.clone(), false, None));
    }
    for (carpeta, todo, permitida) in objetivos {
        if !checkpoint::es_repo(&carpeta).await {
            if todo {
                ses.log(&cfg.id, "la carpeta no es un repo git: no se puede verificar que no escriba");
            }
            continue;
        }
        let completa = carpeta.starts_with(&est.orq);
        match fotografiar(&carpeta, &est.temporales(), "vigilancia", completa).await {
            Ok(hash) => v.fotos.push(Foto { carpeta, hash, todo, permitida, solo_avisar: false, completa }),
            Err(e) => {
                ses.log(&cfg.id, &format!("sin verificación: {}", crate::agente::recortar(&e, 200)));
                v.fallo = Some(format!("no se puede vigilar {}: {}", carpeta.display(), crate::agente::recortar(&e, 200)));
            }
        }
    }
    v.fotos.append(&mut vigiladas);
    v
}

/// Lo que se revirtió: las rutas y, por cada carpeta, la copia (ref de git) donde quedó lo que había antes de revertir.
#[derive(Debug, Default)]
pub struct Revertido {
    pub rutas: Vec<String>,
    /// (carpeta del repo, ref con la copia).
    pub copias: Vec<(PathBuf, String)>,
    /// Avisos sobre cambios en una carpeta que solo se vigila (no se revierten, pero queda cómo estaba).
    pub ajenas: Vec<String>,
}

impl Revertido {
    pub fn is_empty(&self) -> bool {
        self.rutas.is_empty()
    }

    /// El aviso del chat: qué archivos, dónde está la copia exacta y cómo recuperar uno (por si lo cambió otro programa y no el agente).
    pub fn aviso(&self, agente: &str) -> String {
        let mut t = aviso(agente, &self.rutas);
        if let Some((carpeta, copia)) = self.copias.first() {
            t.push_str(&format!(
                " Copia exacta: {copia} (en {}). Para recuperar un archivo: git -C \"{}\" checkout {copia} -- <ruta>.",
                carpeta.display(),
                carpeta.display()
            ));
        }
        t
    }
}

/// Revierte lo no permitido. Devuelve las rutas revertidas y dónde quedó la copia.
pub async fn despues(est: &Estado, ses: &Sesion, vigia: Vigia) -> Revertido {
    let mut revertidas = Revertido::default();
    for f in vigia.fotos {
        if f.solo_avisar {
            if let Ok(ahora) = checkpoint::foto(&f.carpeta, &est.temporales(), "tras la orden").await
                && let Ok(v) = checkpoint::cambios(&f.carpeta, &f.hash, &ahora).await
                && !v.is_empty()
            {
                let antes = format!("refs/lince/revertido/{}/{}-antes", ses.id, crate::eventos::ahora_ms());
                if let Err(e) = crate::git::git_env(&f.carpeta, &["update-ref", &antes, &f.hash], &[], 60).await {
                    crate::registro(&format!("sin copia de la carpeta real: {e}"));
                }
                let rutas: Vec<String> = v.into_iter().map(|a| a.ruta).take(10).collect();
                revertidas.ajenas.push(format!(
                    "mientras trabajaba en su copia cambiaron archivos en tu carpeta real: {}. No los toqué (puede que fueras tú). Cómo estaban antes: git -C \"{}\" checkout {antes} -- <ruta>",
                    rutas.join(", "),
                    f.carpeta.display()
                ));
            }
            continue;
        }
        match revisar_foto(est, ses, &f).await {
            Ok((v, copia)) => {
                if let Some(c) = copia {
                    revertidas.copias.push((f.carpeta.clone(), c));
                }
                revertidas.rutas.extend(v);
            }
            Err(e) => {
                crate::registro(&format!("verificación en {}: {e}", f.carpeta.display()));
                ses.bus.emitir(serde_json::json!({"t":"chat","de":"sistema","texto":format!("No se pudo verificar {}: {e}", f.carpeta.display())}));
            }
        }
    }
    revertidas
}

/// Rutas que tocaste tú desde el explorador (crear, mover, renombrar, papelera): la vigilancia no las revierte aunque
/// coincidan con una orden en curso. Se olvidan a las 2 h.
fn del_usuario() -> &'static std::sync::Mutex<Vec<(String, std::time::Instant)>> {
    static R: std::sync::OnceLock<std::sync::Mutex<Vec<(String, std::time::Instant)>>> = std::sync::OnceLock::new();
    R.get_or_init(Default::default)
}

fn clave_ruta(p: &Path) -> String {
    crate::fs::limpiar(p).to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

pub fn marcar_del_usuario(p: &Path) {
    let mut v = del_usuario().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    v.retain(|(_, t)| t.elapsed().as_secs() < 7200);
    v.push((clave_ruta(p), std::time::Instant::now()));
}

/// La ruta (o una carpeta que la contiene) la tocó el usuario hace poco.
pub fn es_del_usuario(p: &Path) -> bool {
    let k = clave_ruta(p);
    del_usuario().lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().any(|(r, t)| t.elapsed().as_secs() < 7200 && (k == *r || k.starts_with(&format!("{r}\\"))))
}

async fn revisar_foto(est: &Estado, ses: &Sesion, f: &Foto) -> Result<(Vec<String>, Option<String>), String> {
    let ahora = fotografiar(&f.carpeta, &est.temporales(), "tras la orden", f.completa).await?;
    let protegidas = est.protegidas();
    // lince.toml tal como Lince lo conoce es un guardado del usuario desde Configuración, no de un agente.
    let propio = |ruta: &Path| ruta == est.viva.ruta() && std::fs::read_to_string(ruta).is_ok_and(|t| t == est.viva.texto());
    let malos: Vec<Archivo> = checkpoint::cambios(&f.carpeta, &f.hash, &ahora)
        .await?
        .into_iter()
        .filter(|a| {
            let ruta = f.carpeta.join(&a.ruta);
            let fuera = f.permitida.as_ref().is_some_and(|p| !prohibida(&ruta, std::slice::from_ref(p)));
            (f.todo || fuera || prohibida(&ruta, &protegidas)) && !propio(&ruta) && !es_del_usuario(&ruta)
        })
        .collect();
    if malos.is_empty() {
        return Ok((vec![], None));
    }
    let copia = format!("refs/lince/revertido/{}/{}", ses.id, crate::eventos::ahora_ms());
    crate::git::git_env(&f.carpeta, &["update-ref", &copia, &ahora], &[], 60).await?;
    let r = checkpoint::devolver(&f.carpeta, &f.hash, &malos).await?;
    for a in &r.avisos {
        crate::registro(a);
    }
    crate::registro(&format!("revertidos {} archivo(s) en {}; copia en {copia}", malos.len(), f.carpeta.display()));
    // Dentro de la carpeta de la sesión se nombran como los ve el usuario; fuera, enteras.
    let nombre = |r: PathBuf| r.strip_prefix(&ses.carpeta).unwrap_or(&r).display().to_string();
    Ok((malos.into_iter().map(|a| nombre(f.carpeta.join(a.ruta))).collect(), Some(copia)))
}

/// El aviso para el usuario (y, recortado, para el director).
pub fn aviso(agente: &str, revertidas: &[String]) -> String {
    let lista = revertidas.iter().take(10).cloned().collect::<Vec<_>>().join(", ");
    let mas = revertidas.len().saturating_sub(10);
    format!(
        "Lince revirtió {} archivo(s) que {agente} no debía cambiar: {lista}{}. Copia de lo revertido en refs/lince/revertido/ del repo.",
        revertidas.len(),
        if mas > 0 { format!(" y {mas} más") } else { String::new() }
    )
}

#[cfg(test)]
#[path = "vigilancia_tests.rs"]
mod tests;
