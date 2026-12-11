//! La CLI de Tailscale: estado, `serve` (solo dentro de la tailnet) y `up`. Lince nunca usa `funnel`.
use serde::Serialize;
use serde_json::Value;
use std::{path::PathBuf, process::Stdio, time::Duration};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct EstadoTs {
    /// `Running`, `Stopped`, `NeedsLogin`…
    pub backend: String,
    /// Nombre MagicDNS sin el punto final.
    pub dns: String,
    /// La tailnet tiene «HTTPS Certificates» activado para este equipo.
    pub certificados: bool,
    pub auth_url: String,
}

pub fn leer_estado(v: &Value) -> EstadoTs {
    let texto = |v: &Value| v.as_str().unwrap_or("").to_string();
    let dns = texto(&v["Self"]["DNSName"]).trim_end_matches('.').to_ascii_lowercase();
    let certificados = !dns.is_empty() && v["CertDomains"].as_array().is_some_and(|l| l.iter().any(|d| d.as_str().is_some_and(|d| d.eq_ignore_ascii_case(&dns))));
    EstadoTs { backend: texto(&v["BackendState"]), dns, certificados, auth_url: texto(&v["AuthURL"]) }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Serve {
    /// No se ha podido o no hace falta mirar.
    #[default]
    Desconocido,
    /// El puerto 443 está libre.
    Libre,
    /// Ya reenvía `/` a este Lince.
    Activo,
    /// El 443 sirve otra cosa: no se pisa.
    Ocupado,
    /// El 443 está abierto a internet (`funnel`): Lince no se publica ahí.
    Funnel,
}

/// `serve status --json`: qué hay en el 443.
pub fn leer_serve(v: &Value, puerto: u16) -> Serve {
    let en_443 = |m: &Value| m.as_object().into_iter().flatten().filter(|(k, _)| k.ends_with(":443")).map(|(_, v)| v.clone()).collect::<Vec<_>>();
    if en_443(&v["AllowFunnel"]).iter().any(|x| x.as_bool() == Some(true)) {
        return Serve::Funnel;
    }
    let destino = format!("http://127.0.0.1:{puerto}");
    if en_443(&v["Web"]).iter().any(|w| w["Handlers"]["/"]["Proxy"].as_str() == Some(&destino)) {
        return Serve::Activo;
    }
    if v["TCP"]["443"].is_null() && en_443(&v["Web"]).is_empty() { Serve::Libre } else { Serve::Ocupado }
}

/// Lo que ve el usuario en Configuración → App móvil.
#[derive(Debug, Default, Clone, Serialize)]
pub struct Diagnostico {
    pub instalado: bool,
    pub backend: String,
    pub dns: String,
    pub certificados: bool,
    pub serve: Serve,
    /// `https://<pc>.ts.net/movil/ping` respondió desde este PC (certificado y serve bien).
    pub https_ok: bool,
    pub latencia_ms: Option<u64>,
    pub auth_url: String,
    pub error: String,
}

#[derive(Debug, Clone)]
pub struct Cli {
    pub exe: PathBuf,
}

impl Cli {
    /// `LINCE_TAILSCALE` cambia el ejecutable (pruebas con una CLI falsa).
    pub fn localizar() -> Self {
        let instalada = std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("Tailscale").join("tailscale.exe")).filter(|p| p.is_file());
        let exe = std::env::var_os("LINCE_TAILSCALE").map(PathBuf::from).or(instalada).unwrap_or_else(|| "tailscale.exe".into());
        Self { exe }
    }

    /// Siempre con tope de tiempo: `up` y `serve` pueden quedarse esperando a que alguien haga algo en el panel.
    async fn ejecutar(&self, args: &[&str], segundos: u64) -> Result<String, String> {
        let mut c = tokio::process::Command::new(&self.exe);
        c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        #[cfg(windows)]
        c.creation_flags(0x0800_0000);
        let hijo = c.spawn().map_err(|e| format!("no se pudo ejecutar Tailscale: {e}"))?;
        let o = tokio::time::timeout(Duration::from_secs(segundos), hijo.wait_with_output())
            .await
            .map_err(|_| format!("`tailscale {}` no respondió en {segundos} s (¿falta activar algo en el panel de Tailscale?)", args.join(" ")))?
            .map_err(|e| e.to_string())?;
        if o.status.success() {
            Ok(String::from_utf8_lossy(&o.stdout).into_owned())
        } else {
            Err(crate::agente::recortar(String::from_utf8_lossy(&o.stderr).trim(), 400))
        }
    }

    pub async fn estado(&self) -> Result<EstadoTs, String> {
        // `status` sale con código ≠ 0 cuando está parado, pero el JSON viene igual en versiones antiguas.
        let t = self.ejecutar(&["status", "--json"], 8).await?;
        serde_json::from_str(&t).map(|v| leer_estado(&v)).map_err(|e| format!("estado de Tailscale ilegible: {e}"))
    }

    async fn serve(&self, puerto: u16) -> Result<Serve, String> {
        let t = self.ejecutar(&["serve", "status", "--json"], 8).await?;
        let v: Value = serde_json::from_str(if t.trim().is_empty() { "{}" } else { &t }).map_err(|e| format!("serve status ilegible: {e}"))?;
        Ok(leer_serve(&v, puerto))
    }

    /// Mira el estado y, con `actuar`, deja `serve` apuntando a Lince (idempotente: solo escribe si el 443 está libre).
    pub async fn revisar(&self, puerto: u16, actuar: bool) -> Diagnostico {
        let mut d = Diagnostico { instalado: self.exe.is_file() || self.exe.components().count() == 1, ..Default::default() };
        if let Err(e) = self.completar(&mut d, puerto, actuar).await {
            d.instalado &= !e.starts_with("no se pudo ejecutar");
            d.error = e;
        }
        d
    }

    async fn completar(&self, d: &mut Diagnostico, puerto: u16, actuar: bool) -> Result<(), String> {
        let mut e = self.estado().await?;
        // Servicio vivo pero sin la app de la bandeja: es ella la que lo conecta. La abrimos y esperamos hasta 20 s.
        if actuar && matches!(e.backend.as_str(), "NoState" | "Starting" | "") && self.abrir_app() {
            for _ in 0..10 {
                tokio::time::sleep(Duration::from_secs(2)).await;
                if let Ok(n) = self.estado().await {
                    e = n;
                    if !matches!(e.backend.as_str(), "NoState" | "Starting" | "") {
                        break;
                    }
                }
            }
        }
        if actuar && e.backend == "Stopped" {
            self.ejecutar(&["up"], 20).await?; // sin flags: no cambia ninguna preferencia
            e = self.estado().await?;
        }
        (d.backend, d.dns, d.certificados, d.auth_url) = (e.backend, e.dns, e.certificados, e.auth_url);
        if d.backend != "Running" {
            return Ok(());
        }
        d.serve = self.serve(puerto).await?;
        if !d.certificados {
            return Err("activa MagicDNS y «HTTPS Certificates» en el panel de Tailscale (DNS)".into());
        }
        match d.serve {
            Serve::Libre if actuar => {
                self.ejecutar(&["serve", "--bg", "--https=443", &format!("http://127.0.0.1:{puerto}")], 20).await?;
                d.serve = self.serve(puerto).await?;
            }
            Serve::Ocupado => return Err("el puerto 443 de `tailscale serve` ya sirve otra cosa: no la piso".into()),
            Serve::Funnel => return Err("el puerto 443 está publicado a internet (funnel): Lince no se sirve ahí. Quítalo con `tailscale funnel --https=443 off`".into()),
            _ => {}
        }
        Ok(())
    }

    /// Abre `tailscale-ipn.exe` (junto a la CLI). Si ya está abierta no hace nada nuevo. Falso si no existe (p. ej. CLI de prueba).
    fn abrir_app(&self) -> bool {
        let app = self.exe.with_file_name("tailscale-ipn.exe");
        app.is_file() && std::process::Command::new(&app).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok()
    }

    /// Quita lo que puso Lince (y nada más: nunca `serve reset`).
    pub async fn quitar_serve(&self, puerto: u16) -> Result<(), String> {
        if self.serve(puerto).await? == Serve::Activo {
            self.ejecutar(&["serve", "--https=443", "--set-path=/", "off"], 10).await?;
        }
        Ok(())
    }

    /// `tailscale login`: devuelve la URL para iniciar sesión (solo la oficial).
    pub async fn url_de_inicio(&self) -> Result<String, String> {
        let valida = |u: &str| u.starts_with("https://login.tailscale.com/");
        let e = self.estado().await?;
        if valida(&e.auth_url) {
            return Ok(e.auth_url);
        }
        // Se queda esperando al navegador: basta con que genere la URL.
        let _ = self.ejecutar(&["login", "--timeout=5s"], 8).await;
        let u = self.estado().await?.auth_url;
        if valida(&u) { Ok(u) } else { Err("Tailscale no dio una URL: inicia sesión desde el ícono de Tailscale".into()) }
    }
}

#[cfg(test)]
#[path = "tailscale_tests.rs"]
mod tests;
