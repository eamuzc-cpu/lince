//! Mover un proyecto entre el PC y el servidor (botón ⇄ de la pestaña Sistemas). Copia la carpeta entera con `tar` por
//! el SSH del túnel (sin `node_modules`, `target` ni demás carpetas que se regeneran) y abre una sesión en el destino.
//! Pisa los archivos con la misma ruta y no borra nada de lo que ya hubiera allá. La conversación no viaja: solo el proyecto.
//! Solo desde el PC (no está en `remoto::REMOTAS`).
use crate::{Compartido, tunel};
use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

/// Dónde vive `/trabajo` del contenedor en el servidor.
const TRABAJO_HOST: &str = "/srv/lince/trabajo";
/// Lo que se regenera (y pesa): no viaja.
const FUERA: [&str; 8] = ["node_modules", "target", ".venv", "venv", "__pycache__", "dist", ".next", "bandeja"];
/// Más que esto no se sube: el servidor tiene poco disco (`TOPE_MB` del contenedor).
const MAX_SUBIR: u64 = 2 << 30;

#[derive(Deserialize)]
pub struct Pedido {
    sesion: String,
}

fn error(c: StatusCode, t: impl Into<String>) -> Response {
    (c, Json(json!({"error": t.into()}))).into_response()
}

/// Nombre de carpeta que viaja bien por `sh` y por Windows: letras, números, `.`, `_`, `-` y espacio.
pub fn nombre_valido(n: &str) -> bool {
    !n.is_empty() && n != "." && n != ".." && !n.starts_with('-') && n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' '))
}

/// `/trabajo/a/b` del contenedor → (`/srv/lince/trabajo/a`, `b`). `/trabajo` → (`/srv/lince`, `trabajo`).
pub fn en_host(carpeta: &str) -> Option<(String, String)> {
    let resto = carpeta.trim_end_matches('/').strip_prefix("/trabajo")?;
    if !(resto.is_empty() || resto.starts_with('/')) {
        return None;
    }
    let partes: Vec<&str> = resto.split('/').filter(|p| !p.is_empty()).collect();
    if partes.iter().any(|p| !nombre_valido(p)) {
        return None;
    }
    match partes.split_last() {
        None => Some(("/srv/lince".into(), "trabajo".into())),
        Some((ultimo, padres)) => Some((padres.iter().fold(TRABAJO_HOST.to_string(), |a, p| format!("{a}/{p}")), (*ultimo).to_string())),
    }
}

fn excluir() -> Vec<String> {
    FUERA.iter().map(|f| format!("--exclude={f}")).collect()
}

fn cmd(programa: &str) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(programa);
    c.kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    c
}

/// Corre `origen | destino` y espera a los dos (hasta 30 min). Error con lo que dijo el que falló.
async fn tuberia(mut origen: tokio::process::Command, mut destino: tokio::process::Command) -> Result<(), String> {
    origen.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut a = origen.spawn().map_err(|e| format!("no se pudo empezar la copia: {e}"))?;
    let salida: Stdio = a.stdout.take().ok_or("sin salida")?.try_into().map_err(|e| format!("tubería: {e}"))?;
    destino.stdin(salida).stdout(Stdio::null()).stderr(Stdio::piped());
    let b = destino.spawn().map_err(|e| format!("no se pudo empezar la copia: {e}"))?;
    let espera = async { tokio::join!(a.wait_with_output(), b.wait_with_output()) };
    let (ra, rb) = tokio::time::timeout(Duration::from_secs(1800), espera).await.map_err(|_| "la copia tardó más de 30 min".to_string())?;
    for r in [ra, rb] {
        let o = r.map_err(|e| e.to_string())?;
        if !o.status.success() {
            let t = String::from_utf8_lossy(&o.stderr);
            return Err(format!("la copia falló: {}", t.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("sin detalle")));
        }
    }
    Ok(())
}

async fn cliente() -> Result<reqwest::Client, Response> {
    reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(20)).build().map_err(|_| error(StatusCode::INTERNAL_SERVER_ERROR, "sin cliente HTTP"))
}

/// Base del PC para lo que llega del servidor: `remoto_carpeta` de `[servidor]` o `~/Lince-proyectos`.
fn base_pc(est: &Compartido) -> PathBuf {
    est.config_fresca().servidor.remoto_carpeta.clone().filter(|s| !s.trim().is_empty()).map(PathBuf::from)
        .unwrap_or_else(|| std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default().join("Lince-proyectos"))
}

/// Servidor → PC: copia la carpeta de una sesión del servidor y abre una sesión en el PC.
pub async fn traer(State(est): State<Compartido>, Json(p): Json<Pedido>) -> Response {
    let Some(alias) = tunel::destino(&est) else { return error(StatusCode::CONFLICT, "Falta remoto_ssh en [servidor] de lince.toml.") };
    let c = match cliente().await { Ok(c) => c, Err(r) => return r };
    let lista: Vec<Value> = match c.get(format!("http://127.0.0.1:{}/api/sesiones", tunel::PUERTO)).send().await {
        Ok(r) => r.bytes().await.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(),
        Err(_) => return error(StatusCode::BAD_GATEWAY, "El servidor no responde: abre la pestaña Sistemas para conectar el túnel."),
    };
    let Some(carpeta) = lista.iter().find(|s| s["id"] == p.sesion.as_str()).and_then(|s| s["carpeta"].as_str()).map(str::to_string) else {
        return error(StatusCode::NOT_FOUND, "Esa sesión ya no está en el servidor.");
    };
    let Some((padre, nombre)) = en_host(&carpeta) else { return error(StatusCode::BAD_REQUEST, format!("No sé copiar «{carpeta}»: solo carpetas de /trabajo con nombres simples.")) };
    let base = base_pc(&est);
    if let Err(e) = std::fs::create_dir_all(&base) {
        return error(StatusCode::INTERNAL_SERVER_ERROR, format!("No se pudo crear {}: {e}", base.display()));
    }
    let mut ssh = cmd("ssh");
    ssh.args(["-o", "BatchMode=yes", "--", &alias, &format!("nice -n 19 tar -C '{padre}' {} -cf - '{nombre}'", excluir().join(" "))]);
    let mut tar = cmd("tar");
    tar.arg("-xf").arg("-").arg("-C").arg(&base);
    if let Err(e) = tuberia(ssh, tar).await {
        return error(StatusCode::BAD_GATEWAY, e);
    }
    let destino = base.join(&nombre);
    Json(json!({"ok": true, "carpeta": destino.to_string_lossy()})).into_response()
}

/// Tamaño de lo que viajaría (sin `FUERA`), cortando apenas pasa el tope.
fn tamaño(p: &Path, tope: u64) -> u64 {
    let mut total = 0u64;
    let mut pila = vec![p.to_path_buf()];
    while let Some(d) = pila.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                if !FUERA.contains(&e.file_name().to_string_lossy().as_ref()) {
                    pila.push(e.path());
                }
            } else if t.is_file() {
                total += e.metadata().map(|m| m.len()).unwrap_or(0);
                if total > tope {
                    return total;
                }
            }
        }
    }
    total
}

/// PC → servidor: copia la carpeta de una sesión del PC a `/trabajo/<nombre>` y abre allá una sesión.
pub async fn llevar(State(est): State<Compartido>, Json(p): Json<Pedido>) -> Response {
    let Some(alias) = tunel::destino(&est) else { return error(StatusCode::CONFLICT, "Falta remoto_ssh en [servidor] de lince.toml.") };
    let Some(ses) = est.sesion(&p.sesion) else { return error(StatusCode::NOT_FOUND, "sesión desconocida") };
    let carpeta = ses.carpeta.clone();
    let (Some(padre), Some(nombre)) = (carpeta.parent().map(Path::to_path_buf), carpeta.file_name().map(|n| n.to_string_lossy().into_owned())) else {
        return error(StatusCode::BAD_REQUEST, "Esa carpeta no se puede mover.");
    };
    if !nombre_valido(&nombre) || nombre == "trabajo" || nombre == "bandeja" {
        return error(StatusCode::BAD_REQUEST, format!("Renombra la carpeta «{nombre}» a letras, números, «-» o «_» para llevarla al servidor."));
    }
    let c2 = carpeta.clone();
    let peso = tokio::task::spawn_blocking(move || tamaño(&c2, MAX_SUBIR)).await.unwrap_or(u64::MAX);
    if peso > MAX_SUBIR {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "Pasa de 2 GB (sin node_modules, target ni dist): el servidor no tiene espacio para eso.");
    }
    let mut tar = cmd("tar");
    tar.arg("-C").arg(&padre).args(excluir()).arg("-cf").arg("-").arg(&nombre);
    let mut ssh = cmd("ssh");
    ssh.args(["-o", "BatchMode=yes", "--", &alias, &format!("mkdir -p {TRABAJO_HOST} && nice -n 19 tar -C {TRABAJO_HOST} -xf - && chown -R 10001:10001 '{TRABAJO_HOST}/{nombre}'")]);
    if let Err(e) = tuberia(tar, ssh).await {
        return error(StatusCode::BAD_GATEWAY, e);
    }
    let c = match cliente().await { Ok(c) => c, Err(r) => return r };
    match c.post(format!("http://127.0.0.1:{}/api/sesiones", tunel::PUERTO)).header("content-type", "application/json").body(json!({"carpeta": format!("/trabajo/{nombre}")}).to_string()).send().await {
        Ok(r) if r.status().is_success() => {
            let s: Value = r.bytes().await.ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            Json(json!({"ok": true, "url": format!("http://127.0.0.1:{}/?sesion={}", tunel::PUERTO, s["id"].as_str().unwrap_or(""))})).into_response()
        }
        Ok(r) => error(StatusCode::BAD_GATEWAY, format!("Se copió, pero el servidor no abrió la sesión: {}", r.text().await.unwrap_or_default())),
        Err(_) => error(StatusCode::BAD_GATEWAY, "Se copió, pero el servidor no respondió para abrir la sesión: reintenta desde Sistemas."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_carpetas_de_trabajo_con_nombres_simples() {
        assert_eq!(en_host("/trabajo"), Some(("/srv/lince".into(), "trabajo".into())));
        assert_eq!(en_host("/trabajo/web/"), Some(("/srv/lince/trabajo".into(), "web".into())));
        assert_eq!(en_host("/trabajo/a/b c"), Some(("/srv/lince/trabajo/a".into(), "b c".into())));
        for malo in ["/etc", "/trabajoX/a", "/trabajo/../etc", "/trabajo/a'b", "/trabajo/$(x)", "/trabajo/-r"] {
            assert_eq!(en_host(malo), None, "{malo}");
        }
    }

    #[test]
    fn tamaño_salta_lo_que_se_regenera() {
        let d = std::env::temp_dir().join(format!("lince-migrar-{}", std::process::id()));
        std::fs::create_dir_all(d.join("node_modules")).unwrap();
        std::fs::write(d.join("node_modules/x"), vec![0u8; 5000]).unwrap();
        std::fs::write(d.join("a.txt"), vec![0u8; 10]).unwrap();
        assert_eq!(tamaño(&d, u64::MAX), 10);
        let _ = std::fs::remove_dir_all(&d);
    }
}
