//! Primer uso (v22): dónde viven los datos de Lince, qué se escribe la primera vez y el asistente.
//!
//! Instalado, todo va en `%LOCALAPPDATA%\Lince` (nunca junto al exe). Desarrollando, manda el `lince.toml` de la carpeta
//! actual o del repo que contiene a `target\…\lince.exe`.
use crate::Compartido;
use axum::{Json, extract::State, http::StatusCode};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

const EJEMPLO: &str = include_str!("../lince.ejemplo.toml");
const AISLADO: &str = include_str!("../claude-aislado.ejemplo.json");
const SCRIPT_NVIDIA: &str = include_str!("../agentes/agente-nvidia.ps1");
const SCRIPT_CODEX: &str = include_str!("../agentes/agente-codex.ps1");

/// La carpeta de Lince (`orq`): carpeta actual con `lince.toml` → repo del exe → carpeta de datos del usuario.
pub fn carpeta_base(actual: &Path, exe: &Path, datos: &Path) -> PathBuf {
    if actual.join("lince.toml").is_file() {
        return actual.to_path_buf();
    }
    let es = |p: Option<&Path>, n: &[&str]| p.and_then(Path::file_name).is_some_and(|f| n.iter().any(|x| f.eq_ignore_ascii_case(x)));
    let perfil = exe.parent();
    let target = perfil.and_then(Path::parent);
    if es(perfil, &["release", "debug"])
        && es(target, &["target"])
        && let Some(repo) = target.and_then(Path::parent)
        && repo.join("lince.toml").is_file()
    {
        return repo.to_path_buf();
    }
    datos.to_path_buf()
}

fn marca(orq: &Path) -> PathBuf {
    orq.join("memoria").join("primera-vez")
}

/// Escribe lo que falte en la carpeta de datos. Nunca sobrescribe nada del usuario.
// shortcut: el script NVIDIA no se actualiza solo al instalar una versión nueva; versionarlo cuando haya una segunda.
pub fn sembrar(orq: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(orq.join("memoria"))?;
    std::fs::create_dir_all(orq.join("agentes"))?;
    let nuevo = !orq.join("lince.toml").exists();
    for (ruta, texto) in [("lince.toml", EJEMPLO), ("claude-aislado.json", AISLADO), ("agentes/agente-nvidia.ps1", SCRIPT_NVIDIA), ("agentes/agente-codex.ps1", SCRIPT_CODEX)] {
        let destino = orq.join(ruta);
        if !destino.exists() {
            std::fs::write(destino, texto)?;
        }
    }
    if nuevo {
        std::fs::write(marca(orq), "")?;
    }
    Ok(())
}

/// Las CLI con las que Lince puede trabajar y si están en el PATH.
fn clis() -> Value {
    json!(
        [("claude", "Claude Code", "https://claude.com/claude-code"), ("agy", "Gemini", ""), ("opencode", "opencode", "https://opencode.ai")]
            .map(|(programa, nombre, enlace)| json!({"programa": programa, "nombre": nombre, "enlace": enlace, "instalado": crate::robustez::resolver_programa(programa).is_file()}))
    )
}

pub async fn estado(State(est): State<Compartido>) -> Json<Value> {
    let carpeta = est.carpeta_defecto.clone();
    Json(json!({
        "pendiente": marca(&est.orq).exists(),
        "carpeta": carpeta.to_string_lossy(),
        "contiene_lince": crate::aislamiento::ve_orquestador(&carpeta, &est.orq),
        "clis": clis(),
    }))
}

/// El asistente ya se mostró: no vuelve a abrirse solo.
pub async fn listo(State(est): State<Compartido>) -> StatusCode {
    let _ = std::fs::remove_file(marca(&est.orq));
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporal(nombre: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lince-primer-uso-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn la_carpeta_actual_manda_luego_el_repo_del_exe_y_si_no_los_datos() {
        let r = temporal("base");
        let (repo, otra, datos) = (r.join("repo"), r.join("otra"), r.join("datos"));
        std::fs::create_dir_all(repo.join("target").join("release")).unwrap();
        std::fs::create_dir_all(&otra).unwrap();
        std::fs::write(repo.join("lince.toml"), "").unwrap();
        let exe = repo.join("target").join("release").join("lince.exe");
        assert_eq!(carpeta_base(&repo, &otra.join("lince.exe"), &datos), repo);
        assert_eq!(carpeta_base(&otra, &exe, &datos), repo);
        // Instalado (el exe no cuelga de un `target`): aunque haya un lince.toml cerca, van los datos del usuario.
        assert_eq!(carpeta_base(&otra, &repo.join("lince.exe"), &datos), datos);
        let _ = std::fs::remove_dir_all(r);
    }

    #[test]
    fn el_ejemplo_trae_codex_con_el_script_de_la_carpeta() {
        let cfg = crate::config::Config::desde_texto(EJEMPLO).unwrap();
        let m = cfg.modelos.iter().find(|m| m.id == "codex-6-3-astra").expect("codex en el ejemplo");
        assert!(m.comando.iter().any(|a| a == "{orq}/agentes/agente-codex.ps1"), "{:?}", m.comando);
    }

    #[test]
    fn sembrar_escribe_una_vez_y_no_pisa_lo_del_usuario() {
        let d = temporal("sembrar");
        sembrar(&d).unwrap();
        assert!(marca(&d).exists() && d.join("agentes").join("agente-nvidia.ps1").exists() && d.join("agentes").join("agente-codex.ps1").exists());
        let cfg = crate::config::Config::desde_texto(&std::fs::read_to_string(d.join("lince.toml")).unwrap()).unwrap();
        assert_eq!(cfg.director.modelo_id.as_deref(), Some("claude-opus"));
        assert_eq!(cfg.agentes.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["explorador", "implementador"]);
        assert!(cfg.proyecto.carpeta.is_none() && cfg.modelos.iter().all(|m| m.formato == crate::config::Formato::ClaudeStream || m.id == "codex-6-3-astra"), "Claude y Codex, sin bóveda");
        std::fs::write(d.join("lince.toml"), "mio").unwrap();
        std::fs::remove_file(marca(&d)).unwrap();
        sembrar(&d).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("lince.toml")).unwrap(), "mio");
        assert!(!marca(&d).exists(), "con configuración propia no es primera vez");
        let _ = std::fs::remove_dir_all(d);
    }
}
