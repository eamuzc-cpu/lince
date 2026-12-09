//! Carpetas que no son repo git (las de medios): sus checkpoints de texto viven en un repo aparte bajo `memoria/sombra/`,
//! sin crear nada dentro de ellas. `git_env` le pone `GIT_DIR`/`GIT_WORK_TREE` a todo git que corra ahí.
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{PoisonError, RwLock},
};

/// (carpeta, repo sombra).
static MAPA: RwLock<Vec<(PathBuf, PathBuf)>> = RwLock::new(Vec::new());

fn ruta_de(orq: &Path, carpeta: &Path) -> PathBuf {
    let h = Sha256::digest(carpeta.to_string_lossy().to_lowercase().as_bytes());
    orq.join("memoria").join("sombra").join(h.iter().take(8).map(|b| format!("{b:02x}")).collect::<String>())
}

/// ¿Está `carpeta` (o una de sus carpetas madre) bajo git de verdad?
pub fn es_repo_real(carpeta: &Path) -> bool {
    carpeta.ancestors().any(|a| a.join(".git").exists())
}

/// (GIT_DIR, GIT_WORK_TREE) si `cwd` cae en una carpeta con repo sombra y no en un repo suyo.
pub fn de(cwd: &Path) -> Option<(PathBuf, PathBuf)> {
    let mapa = MAPA.read().unwrap_or_else(PoisonError::into_inner);
    let (raiz, repo) = mapa.iter().filter(|(r, _)| cwd.starts_with(r)).max_by_key(|(r, _)| r.as_os_str().len())?;
    let propio = cwd.ancestors().take_while(|a| a.starts_with(raiz)).any(|a| a.join(".git").exists());
    (!propio).then(|| (repo.clone(), raiz.clone()))
}

/// Registra el repo sombra de `carpeta` si ya existe (al arrancar).
pub fn registrar(orq: &Path, carpeta: &Path) {
    let repo = ruta_de(orq, carpeta);
    if repo.join("HEAD").is_file() {
        let mut mapa = MAPA.write().unwrap_or_else(PoisonError::into_inner);
        if !mapa.iter().any(|(r, _)| r == carpeta) {
            mapa.push((carpeta.to_path_buf(), repo));
        }
    }
}

/// Crea (una vez) el repo sombra de `carpeta` y lo registra. Con un repo de verdad no hace nada.
pub async fn preparar(orq: &Path, carpeta: &Path) -> Result<(), String> {
    if es_repo_real(carpeta) {
        return Ok(());
    }
    let repo = ruta_de(orq, carpeta);
    if !repo.join("HEAD").is_file() {
        std::fs::create_dir_all(&repo).map_err(|e| e.to_string())?;
        crate::git::git_env(&repo, &["init", "-q", "--bare", "."], &[], 60).await?;
        crate::git::git_env(&repo, &["config", "core.bare", "false"], &[], 30).await?;
        crate::git::git_env(&repo, &["config", "core.autocrlf", "false"], &[], 30).await?;
        // Lo que nunca es trabajo tuyo (sin esto el tope de archivos se agota solo).
        std::fs::create_dir_all(repo.join("info")).map_err(|e| e.to_string())?;
        std::fs::write(repo.join("info").join("exclude"), "node_modules/\n.venv/\nvenv/\n__pycache__/\n.cache/\n.git/\n").map_err(|e| e.to_string())?;
    }
    registrar(orq, carpeta);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn una_carpeta_sin_git_tiene_checkpoints_de_texto_sin_crear_nada_dentro() {
        let base = std::env::temp_dir().join(format!("lince-sombra-{}-{}", std::process::id(), crate::eventos::ahora_ms()));
        let (orq, medios, tmp) = (base.join("orq"), base.join("medios"), base.join("tmp"));
        std::fs::create_dir_all(medios.join("node_modules")).unwrap();
        std::fs::create_dir_all(&orq).unwrap();
        std::fs::write(medios.join("guion.md"), "v1\n").unwrap();
        std::fs::write(medios.join("render.mp4"), b"video").unwrap();
        std::fs::write(medios.join("node_modules").join("x.js"), "x").unwrap();
        // Si el temporal estuviera dentro de un repo, no habría nada que probar.
        if es_repo_real(&medios) {
            return;
        }
        preparar(&orq, &medios).await.unwrap();
        assert!(crate::checkpoint::es_repo(&medios).await);
        let n = crate::checkpoint::abrir(&medios, &tmp, "sx1", "orden").await.unwrap();
        std::fs::write(medios.join("guion.md"), "v2\n").unwrap();
        std::fs::write(medios.join("nuevo.md"), "n\n").unwrap();
        std::fs::write(medios.join("otro.mp4"), b"v").unwrap();
        let v = crate::checkpoint::cerrar(&medios, &tmp, "sx1", n).await.unwrap();
        assert_eq!(v.iter().map(|a| a.ruta.as_str()).collect::<Vec<_>>(), ["guion.md", "nuevo.md"]);
        crate::checkpoint::restaurar(&medios, &tmp, "sx1", n, true).await.unwrap();
        assert_eq!(std::fs::read_to_string(medios.join("guion.md")).unwrap(), "v1\n");
        assert!(!medios.join("nuevo.md").exists() && medios.join("otro.mp4").exists());
        assert!(!medios.join(".git").exists(), "nada nuevo dentro de la carpeta");
        let _ = std::fs::remove_dir_all(&base);
    }
}
