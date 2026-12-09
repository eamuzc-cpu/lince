//! Git mínimo para el panel "Cambios": `git status --porcelain -z` y `git diff`.
use crate::fs;
use serde::Serialize;
use std::{path::Path, process::Stdio, time::Duration};
use tokio::process::Command;

#[derive(Debug, Serialize, PartialEq)]
pub struct Cambio {
    /// Los dos caracteres de estado de git (` M`, `??`, `A `…), sin recortar.
    pub estado: String,
    /// Ruta relativa a la raíz del repo, con `/`.
    pub ruta: String,
}

/// Parsea la salida de `git status --porcelain -z`: entradas `XY ruta` separadas por NUL.
/// En renombres/copias (`R`/`C`) el NUL siguiente trae la ruta original, que se descarta.
pub fn parsear_porcelain(salida: &str) -> Vec<Cambio> {
    let mut v = vec![];
    let mut partes = salida.split('\0');
    while let Some(p) = partes.next() {
        // `get` y no índices: una entrada rara con multibyte al inicio no debe provocar un pánico.
        let (Some(estado), Some(ruta)) = (p.get(..2), p.get(3..)) else { continue };
        if p.as_bytes().get(2) != Some(&b' ') || ruta.is_empty() {
            continue;
        }
        if estado.contains('R') || estado.contains('C') {
            partes.next();
        }
        v.push(Cambio { estado: estado.to_string(), ruta: ruta.to_string() });
    }
    v
}

async fn git(carpeta: &Path, args: &[&str]) -> Result<String, String> {
    git_env(carpeta, args, &[], 15).await
}

/// git con variables de entorno y plazo propios.
pub(crate) async fn git_env(carpeta: &Path, args: &[&str], env: &[(&str, &str)], segundos: u64) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.quotepath=false"]).args(args).envs(env.iter().copied()).current_dir(carpeta).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    // Carpetas de medios sin git: su historial de texto vive aparte.
    if let Some((repo, raiz)) = crate::sombra::de(carpeta) {
        cmd.env("GIT_DIR", repo).env("GIT_WORK_TREE", raiz);
    }
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let salida = tokio::time::timeout(Duration::from_secs(segundos), cmd.output())
        .await
        .map_err(|_| format!("git tardó más de {segundos} s"))?
        .map_err(|e| format!("no se pudo ejecutar git: {e}"))?;
    if !salida.status.success() {
        return Err(String::from_utf8_lossy(&salida.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&salida.stdout).into_owned())
}

/// `None` si la carpeta no es un repo git.
pub async fn cambios(carpeta: &Path) -> Option<Vec<Cambio>> {
    git(carpeta, &["rev-parse", "--is-inside-work-tree"]).await.ok()?;
    git(carpeta, &["status", "--porcelain", "-z"]).await.ok().map(|s| parsear_porcelain(&s))
}

/// Diff de un archivo. `ruta` es relativa a la raíz del repo; se valida que caiga dentro de `carpeta`.
/// Un archivo sin seguimiento (`??`) se devuelve entero como líneas añadidas.
pub async fn diff(carpeta: &Path, ruta: &str) -> Result<String, String> {
    let dentro = fs::ruta_dentro(carpeta, Path::new(ruta)).ok_or("ruta fuera de la carpeta de la sesión")?;
    let relativa = dentro.strip_prefix(fs::ruta_dentro(carpeta, Path::new(".")).ok_or("carpeta no válida")?).map_err(|_| "ruta fuera")?;
    let rel = relativa.to_string_lossy().replace('\\', "/");
    let sin_seguimiento = git(carpeta, &["ls-files", "--error-unmatch", "--", &rel]).await.is_err();
    if sin_seguimiento {
        let t = fs::leer_texto(carpeta, &dentro, 500_000).map_err(|_| "no se pudo leer el archivo nuevo".to_string())?;
        return Ok(format!("@@ archivo nuevo @@\n{}", t.lines().map(|l| format!("+{l}")).collect::<Vec<_>>().join("\n")));
    }
    git(carpeta, &["diff", "HEAD", "--", &rel]).await
}

#[cfg(test)]
#[path = "git_tests.rs"]
mod tests;
