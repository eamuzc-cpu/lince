//! Botón «Servidor»: abre en otra ventana el Lince del servidor (sus sesiones, con 3D) por un túnel SSH.
//! Las sesiones de ese Lince son las mismas que ve el teléfono; las del PC siguen en esta ventana.
use crate::Compartido;
use axum::{
    Json,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;
use std::{process::Stdio, sync::Mutex, sync::PoisonError, time::Duration};

/// Puerto local del túnel: el servidor lo acepta como propio (`LINCE_PUERTO_TUNEL` en servidor/docker-compose.yml).
pub const PUERTO: u16 = 7880;
// shortcut: ruta fija del socket que deja servidor/tunel.py; hacerla configurable si algún día hay otro servidor.
const SOCKET: &str = "/srv/lince/tunel/lince.sock";

static TUNEL: Mutex<Option<tokio::process::Child>> = Mutex::new(None);

/// Los argumentos de `ssh` (aparte para probarlos). `--` impide que el alias se lea como opción.
pub fn argumentos(destino: &str) -> Vec<String> {
    let mut a: Vec<String> = ["-N", "-o", "BatchMode=yes", "-o", "ExitOnForwardFailure=yes", "-o", "ServerAliveInterval=30", "-o", "ServerAliveCountMax=3", "-L"]
        .map(String::from)
        .to_vec();
    a.push(format!("127.0.0.1:{PUERTO}:{SOCKET}"));
    a.push("--".into());
    a.push(destino.into());
    a
}

async fn responde() -> bool {
    let Ok(c) = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(4)).build() else { return false };
    c.get(format!("http://127.0.0.1:{PUERTO}/movil/ping")).send().await.is_ok_and(|r| r.status().is_success())
}

fn error(c: StatusCode, t: impl Into<String>) -> Response {
    (c, Json(json!({"error": t.into()}))).into_response()
}

pub async fn abrir(State(est): State<Compartido>) -> Response {
    let Some(destino) = est.config_fresca().servidor.remoto_ssh.clone().filter(|s| !s.trim().is_empty() && !s.starts_with('-')) else {
        return error(StatusCode::CONFLICT, "Falta el alias SSH del servidor: en lince.toml, sección [servidor], pon remoto_ssh = \"<alias>\".");
    };
    if !responde().await {
        {
            let mut t = TUNEL.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(mut viejo) = t.take() {
                let _ = viejo.start_kill();
            }
            let mut cmd = tokio::process::Command::new("ssh");
            cmd.args(argumentos(&destino)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
            #[cfg(windows)]
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            match cmd.spawn() {
                Ok(h) => *t = Some(h),
                Err(e) => return error(StatusCode::BAD_GATEWAY, format!("No se pudo abrir ssh: {e}")),
            }
        }
        let mut listo = false;
        for _ in 0..30 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if responde().await {
                listo = true;
                break;
            }
        }
        if !listo {
            return error(
                StatusCode::GATEWAY_TIMEOUT,
                format!("El servidor no respondió en 15 s. Revisa que «ssh {destino}» entre sin contraseña y que Lince esté corriendo allá."),
            );
        }
    }
    let url = format!("http://127.0.0.1:{PUERTO}/");
    let _ = crate::ventana::abrir(&url, &est.orq.join("memoria").join("edge-perfil-servidor"));
    Json(json!({"ok": true, "url": url})).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remoto::es_loopback_con;

    #[test]
    fn el_tunel_vale_como_local_solo_en_su_puerto() {
        assert!(es_loopback_con("127.0.0.1:7880", 7878, Some(7880)));
        assert!(es_loopback_con("localhost:7878", 7878, Some(7880)));
        for malo in ["127.0.0.1:7880", "127.0.0.1:7881", "evil.com:7880", "127.0.0.1.evil.com:7880", ""] {
            assert!(!es_loopback_con(malo, 7878, if malo == "127.0.0.1:7880" { None } else { Some(7880) }), "{malo}");
        }
    }

    #[test]
    fn ssh_no_lee_el_alias_como_opcion() {
        let a = argumentos("-oProxyCommand=calc");
        let i = a.iter().position(|x| x == "--").expect("lleva --");
        assert_eq!(a[i + 1], "-oProxyCommand=calc");
        assert!(a.contains(&format!("127.0.0.1:{PUERTO}:{SOCKET}")));
    }
}