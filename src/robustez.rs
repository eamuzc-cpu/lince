//! Cosas que fallaban sin avisar: ejecutables que no se encuentran, logs sin tope, fallos pasajeros y diagnóstico.
use crate::{agente::Salida, config::AgenteCfg};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

/// Sustituye `%NOMBRE%`; una variable desconocida se deja como está.
pub fn expandir_variables(s: &str, var: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut resto = s;
    while let Some(i) = resto.find('%') {
        out.push_str(&resto[..i]);
        let tras = &resto[i + 1..];
        match tras.find('%').and_then(|j| var(&tras[..j]).map(|v| (j, v))) {
            Some((j, v)) => {
                out.push_str(&v);
                resto = &tras[j + 1..];
            }
            None => {
                out.push('%');
                resto = tras;
            }
        }
    }
    out.push_str(resto);
    out
}

/// En Windows `npm`, `opencode`… son `.cmd` (Rust solo busca `.exe`). Además, un PATH guardado como `REG_SZ` llega
/// con `%LOCALAPPDATA%` literal y así no se encontraba `agy`.
pub fn resolver_en(programa: &str, path: &str, var: &dyn Fn(&str) -> Option<String>) -> PathBuf {
    if !programa.contains(['\\', '/']) {
        let extensiones: &[&str] = if Path::new(programa).extension().is_some() { &[""] } else { &[".exe", ".cmd", ".bat"] };
        for dir in path.split(';').filter(|d| !d.is_empty()) {
            let dir = PathBuf::from(expandir_variables(dir.trim_matches('"'), var));
            if let Some(c) = extensiones.iter().map(|e| dir.join(format!("{programa}{e}"))).find(|c| c.is_file()) {
                return c;
            }
        }
    }
    PathBuf::from(programa)
}

pub fn resolver_programa(programa: &str) -> PathBuf {
    if cfg!(windows) {
        resolver_en(programa, &std::env::var("PATH").unwrap_or_default(), &|n| std::env::var(n).ok())
    } else if programa.contains('/') {
        PathBuf::from(programa)
    } else {
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join(programa)).find(|p| p.is_file()).unwrap_or_else(|| PathBuf::from(programa))
    }
}

/// Al llegar a `max` bytes el log pasa a `<nombre>.1` (pisando el anterior): nunca más de dos archivos.
pub fn rotar_log(ruta: &Path, max: u64) {
    if std::fs::metadata(ruta).is_ok_and(|m| m.len() >= max) {
        let mut viejo = ruta.as_os_str().to_owned();
        viejo.push(".1");
        // Si falla (alguien lo tiene abierto) se sigue escribiendo en el mismo: no hay dónde avisarlo.
        let _ = std::fs::rename(ruta, viejo);
    }
}

/// ¿Vale la pena repetir una vez? Nunca si es la cuota, la sesión, un timeout propio o ni siquiera arrancó.
pub fn es_transitorio(r: &Salida) -> bool {
    if r.ok || r.limite.is_some() || r.sin_sesion || r.ayuda || r.codigo.is_none() {
        return false;
    }
    let pista = format!("{} {}", r.motivo, r.texto).to_lowercase();
    let hay = |l: &[&str]| l.iter().any(|p| pista.contains(p));
    if hay(&["quota", "resource_exhausted", "insufficient balance", "rate limit", "429", "usage limit"]) {
        return false;
    }
    r.texto.trim().is_empty()
        || hay(&["timed out", "etimedout", "econnreset", "econnrefused", "enotfound", "connection reset", "socket hang up", "503"])
}

// ---------- diagnóstico ----------

#[derive(Debug, Clone, Serialize)]
pub struct Diag {
    pub id: String,
    pub existe: bool,
    pub ruta: String,
    pub version: String,
}

/// Qué ejecutar para saber la versión (sin lanzar ningún modelo). Con `powershell -File x.ps1`, el programa es el script.
pub fn comando_version(comando: &[String]) -> Vec<String> {
    let Some(programa) = comando.first() else { return vec![] };
    let es_ps = Path::new(programa).file_stem().is_some_and(|n| n.eq_ignore_ascii_case("powershell") || n.eq_ignore_ascii_case("pwsh"));
    let mut v = match comando.iter().position(|a| a.eq_ignore_ascii_case("-file")).filter(|i| es_ps && i + 1 < comando.len()) {
        Some(i) => comando[..=i + 1].to_vec(),
        None => vec![programa.clone()],
    };
    v.push("--version".into());
    v
}

/// `orq` es la carpeta de Lince: las plantillas del comando (`{orq}/agentes/agente-nvidia.ps1`) se expanden ANTES de buscar el
/// archivo; si no, el script nunca «existe» y salía un falso «sin CLI» en cada arranque.
pub async fn diagnosticar(a: &AgenteCfg, orq: &Path) -> Diag {
    let orq_s = orq.to_string_lossy();
    let comando = crate::agente::sustituir(&a.comando, &[("orq", orq_s.as_ref()), ("sesion", ""), ("archivo", ""), ("pedido_corto", "")]);
    let args = comando_version(&comando);
    let programa = args.first().map(|p| resolver_programa(p)).unwrap_or_default();
    // El ejecutable que importa: el script de `-File` si lo hay; si no, el programa.
    let script = args.iter().position(|x| x.eq_ignore_ascii_case("-file")).and_then(|i| args.get(i + 1));
    let objetivo = script.map(PathBuf::from).unwrap_or_else(|| programa.clone());
    let mut d = Diag { id: a.id.clone(), existe: objetivo.is_file(), ruta: objetivo.display().to_string(), version: String::new() };
    if !d.existe {
        return d;
    }
    let mut cmd = tokio::process::Command::new(&programa);
    cmd.args(&args[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    d.version = match tokio::time::timeout(Duration::from_secs(20), cmd.output()).await {
        Ok(Ok(o)) if o.status.success() => {
            crate::agente::recortar(crate::agente::limpiar_ansi(&String::from_utf8_lossy(&o.stdout)).lines().next().unwrap_or("").trim(), 60)
        }
        Ok(Ok(o)) => format!("--version falló ({})", o.status),
        Ok(Err(e)) => format!("no arranca: {e}"),
        Err(_) => "--version no respondió en 20 s".into(),
    };
    d
}

#[cfg(test)]
#[path = "robustez_tests.rs"]
mod tests;
