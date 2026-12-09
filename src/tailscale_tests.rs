//! Pruebas de `leer_estado`, `leer_serve` y de `Cli::revisar` (con una CLI falsa: nunca se habla con Tailscale de
//! verdad ni se escribe en su configuración).
use super::*;
use serde_json::json;
use std::path::{Path, PathBuf};

/// Carpeta temporal única por test, bajo `std::env::temp_dir()`.
fn temp_dir(test: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-tailscale-{test}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

// ---------- leer_estado ----------

#[test]
fn leer_estado_quita_el_punto_final_y_mira_los_certificados() {
    let v = json!({
        "BackendState": "Running",
        "Self": { "DNSName": "PC.Tail.Ts.Net." },
        "CertDomains": ["pc.tail.ts.net"],
        "AuthURL": "https://login.tailscale.com/a/abc",
    });
    let e = leer_estado(&v);
    assert_eq!(e.backend, "Running");
    assert_eq!(e.dns, "pc.tail.ts.net", "el DNSName va en minúsculas y sin el punto final");
    assert!(e.certificados, "CertDomains contiene el nombre de este equipo");
    assert_eq!(e.auth_url, "https://login.tailscale.com/a/abc");
}

#[test]
fn sin_certificados_no_hay_https() {
    let base = |certificados: Value| json!({ "BackendState": "Running", "Self": { "DNSName": "pc.tail.ts.net." }, "CertDomains": certificados });

    assert!(!leer_estado(&base(Value::Null)).certificados, "CertDomains null: sin certificados");
    assert!(!leer_estado(&base(json!([]))).certificados, "CertDomains vacío: sin certificados");
    assert!(!leer_estado(&base(json!(["otro.ts.net"]))).certificados, "certificado de otro nombre: no vale");
}

// ---------- leer_serve ----------

#[test]
fn leer_serve_distingue_libre_activo_ocupado_y_funnel() {
    assert_eq!(leer_serve(&json!({}), 7878), Serve::Libre, "sin nada configurado el 443 está libre");

    let nuestro = |proxy: &str| {
        json!({
            "TCP": { "443": { "HTTPS": true } },
            "Web": { "h.ts.net:443": { "Handlers": { "/": { "Proxy": proxy } } } },
        })
    };

    assert_eq!(leer_serve(&nuestro("http://127.0.0.1:7878"), 7878), Serve::Activo, "el 443 ya reenvía a Lince");
    assert_eq!(leer_serve(&nuestro("http://127.0.0.1:9999"), 7878), Serve::Ocupado, "el 443 sirve otra cosa: no se pisa");

    let mut funnel = nuestro("http://127.0.0.1:7878");
    funnel["AllowFunnel"] = json!({ "h.ts.net:443": true });
    assert_eq!(leer_serve(&funnel, 7878), Serve::Funnel, "funnel manda aunque el destino sea el nuestro");

    let otro_puerto = json!({
        "TCP": { "8443": { "HTTPS": true } },
        "Web": { "h.ts.net:8443": { "Handlers": { "/": { "Proxy": "http://127.0.0.1:7878" } } } },
    });
    assert_eq!(leer_serve(&otro_puerto, 7878), Serve::Libre, "solo importa el 443; el 8443 no lo ocupa");
}

// ---------- Cli::revisar ----------

#[tokio::test]
async fn revisar_sin_ejecutable_no_esta_instalado() {
    // Ruta con carpetas (y sin archivo): no se puede confundir con el nombre pelado que busca en el PATH.
    let exe = std::env::temp_dir().join("lince-tailscale-que-no-existe").join("tailscale.exe");
    let d = Cli { exe }.revisar(7878, true).await;
    assert!(!d.instalado, "si el ejecutable no está, no está instalado");
    assert!(d.error.starts_with("no se pudo ejecutar"), "el error lo dice: {}", d.error);
}

/// CLI falsa: un `.cmd` que anota cada llamada en `llamadas.log` y responde el mismo JSON siempre.
/// El `.cmd` recibe los argumentos en `%*`, así que sirve igual para `status`, `serve status` y `serve --bg`.
#[cfg(windows)]
fn cli_falsa(nombre: &str, estado: &str, serve: &str) -> (PathBuf, PathBuf) {
    let dir = temp_dir(nombre);
    let log = dir.join("llamadas.log");
    let exe = dir.join("tailscale.cmd");

    let mut guion = String::from("@echo off\r\n");
    guion.push_str(&format!("echo %* >>\"{}\"\r\n", log.display()));
    guion.push_str("if \"%1 %2\"==\"status --json\" (\r\n");
    guion.push_str(&format!("  echo {estado}\r\n"));
    guion.push_str("  exit /b 0\r\n)\r\n");
    guion.push_str("if \"%1 %2\"==\"serve status\" (\r\n");
    guion.push_str(&format!("  echo {serve}\r\n"));
    guion.push_str("  exit /b 0\r\n)\r\n");
    guion.push_str("exit /b 0\r\n");
    std::fs::write(&exe, guion).unwrap();
    (exe, log)
}

#[cfg(windows)]
fn llamadas(log: &Path) -> String {
    // Al ejecutar un `.cmd`, Windows le pasa los argumentos con sus propias comillas (`"--https=443"`):
    // se quitan para poder comparar la llamada tal como se le haría a `tailscale.exe`.
    std::fs::read_to_string(log).unwrap_or_default().to_ascii_lowercase().replace('"', "")
}

#[cfg(windows)]
const ESTADO_LISTO: &str = r#"{"BackendState":"Running","Self":{"DNSName":"h.ts.net."},"CertDomains":["h.ts.net"]}"#;

#[cfg(windows)]
#[tokio::test]
async fn revisar_deja_serve_apuntando_a_lince_si_el_443_esta_libre() {
    let (exe, log) = cli_falsa("libre", ESTADO_LISTO, "{}");
    let d = Cli { exe }.revisar(7878, true).await;

    assert!(d.error.is_empty(), "sin errores: {}", d.error);
    let l = llamadas(&log);
    assert!(
        l.contains("serve --bg --https=443 http://127.0.0.1:7878"),
        "debería dejar serve apuntando a Lince: {l:?}"
    );
    assert!(!l.contains("funnel"), "Lince nunca publica por funnel: {l:?}");
    assert!(!l.contains("reset"), "Lince nunca hace `serve reset`: {l:?}");
}

#[cfg(windows)]
#[tokio::test]
async fn revisar_no_escribe_si_el_443_ya_es_nuestro() {
    let activo = r#"{"TCP":{"443":{"HTTPS":true}},"Web":{"h.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:7878"}}}}}"#;
    let (exe, log) = cli_falsa("activo", ESTADO_LISTO, activo);
    let d = Cli { exe }.revisar(7878, true).await;

    assert!(d.error.is_empty(), "sin errores: {}", d.error);
    assert_eq!(d.serve, Serve::Activo);
    let l = llamadas(&log);
    assert!(!l.contains("serve --bg"), "ya estaba bien: no se toca nada: {l:?}");
    assert!(!l.contains("funnel") && !l.contains("reset"), "{l:?}");
}

#[cfg(windows)]
#[tokio::test]
async fn revisar_sin_sesion_no_toca_serve_ni_up() {
    let estado = r#"{"BackendState":"NeedsLogin","AuthURL":"https://login.tailscale.com/a/x"}"#;
    let (exe, log) = cli_falsa("sin-sesion", estado, "{}");
    let d = Cli { exe }.revisar(7878, true).await;

    assert_eq!(d.backend, "NeedsLogin");
    assert_eq!(d.auth_url, "https://login.tailscale.com/a/x");
    let l = llamadas(&log);
    assert!(!l.contains("serve"), "sin sesión no se toca serve: {l:?}");
    assert!(!l.contains("up"), "sin sesión no se lanza `up`: {l:?}");
    assert!(!l.contains("funnel") && !l.contains("reset"), "{l:?}");
}

#[cfg(windows)]
#[tokio::test]
async fn revisar_sin_certificados_no_escribe_serve() {
    let estado = r#"{"BackendState":"Running","Self":{"DNSName":"h.ts.net."},"CertDomains":[]}"#;
    let (exe, log) = cli_falsa("sin-certs", estado, "{}");
    let d = Cli { exe }.revisar(7878, true).await;

    assert!(!d.error.is_empty(), "sin certificados hay que avisar");
    assert_eq!(d.serve, Serve::Libre, "se miró el serve antes de rendirse");
    let l = llamadas(&log);
    assert!(!l.contains("--bg"), "sin HTTPS no se publica nada: {l:?}");
    assert!(!l.contains("funnel") && !l.contains("reset"), "{l:?}");
}

#[cfg(windows)]
#[tokio::test]
async fn revisar_sin_actuar_nunca_escribe() {
    let (exe, log) = cli_falsa("solo-mirar", ESTADO_LISTO, "{}");
    let d = Cli { exe }.revisar(7878, false).await;

    assert!(d.error.is_empty(), "sin errores: {}", d.error);
    assert_eq!(d.serve, Serve::Libre);
    let l = llamadas(&log);
    assert!(!l.contains("--bg"), "sin actuar no se toca serve: {l:?}");
    assert!(!l.contains("up"), "sin actuar no se lanza `up`: {l:?}");
    assert!(!l.contains("funnel") && !l.contains("reset"), "{l:?}");
}
