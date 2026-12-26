//! Pruebas de `apimovil`: que lo que pide el móvil (shell del service worker, manifest y archivos) exista de
//! verdad en `main.rs`, y que el canje del código entregue la cookie marcada y no se pueda repetir.
use super::*;
use crate::remoto::COOKIE;
use std::path::PathBuf;

/// Patrones de `const REMOTAS` leídos del propio fuente (la constante es privada de `remoto`).
fn remotas() -> Vec<&'static str> {
    let texto = include_str!("remoto.rs");
    let bloque = texto.split("const REMOTAS").nth(1).expect("no encontré const REMOTAS en remoto.rs");
    let bloque = bloque.split("];").next().expect("REMOTAS sin cierre");
    let patrones: Vec<&'static str> = bloque
        .lines()
        .filter_map(|linea| {
            let i = linea.find("\"/")?;
            let resto = &linea[i + 1..];
            let fin = resto.find('"')?;
            Some(&resto[..fin])
        })
        .collect();
    assert!(patrones.len() >= 30, "el análisis de REMOTAS encontró muy pocos patrones: {patrones:?}");
    patrones
}

/// Rutas de `const SHELL` del service worker.
fn shell() -> Vec<&'static str> {
    let texto = include_str!("../ui/movil/sw.js");
    let bloque = texto.split("const SHELL = [").nth(1).expect("no encontré const SHELL en sw.js");
    let bloque = bloque.split("];").next().expect("SHELL sin cierre");
    let rutas: Vec<&'static str> = bloque.split('\'').skip(1).step_by(2).filter(|s| s.starts_with('/')).collect();
    assert!(rutas.len() >= 10, "el análisis de SHELL encontró muy pocas rutas: {rutas:?}");
    rutas
}

/// ¿`main.rs` sirve esa ruta? Vale la ruta exacta o el comodín que la cubre (`/movil/{archivo}`, `/vendor/{*ruta}`).
fn main_tiene_ruta(ruta: &str) -> bool {
    let main = include_str!("main.rs");
    main.contains(&format!(".route(\"{ruta}\""))
        || (ruta.starts_with("/movil/") && main.contains(".route(\"/movil/{archivo}\""))
        || (ruta.starts_with("/vendor/") && main.contains(".route(\"/vendor/{*ruta}\""))
}

#[test]
fn cada_patron_remoto_esta_registrado_en_main() {
    let main = include_str!("main.rs");
    for patron in remotas() {
        assert!(main.contains(&format!(".route(\"{patron}\"")), "REMOTAS permite {patron}, pero main.rs no lo registra con .route");
    }
}

#[test]
fn el_shell_solo_pide_rutas_que_main_sirve() {
    for ruta in shell() {
        assert!(main_tiene_ruta(ruta), "sw.js cachea {ruta}, pero main.rs no sirve esa ruta");
    }
}

#[tokio::test]
async fn archivo_solo_sirve_la_interfaz_embebida() {
    for nombre in ["movil.js", "escena.js", "movil.css", "sw.js"] {
        let r = archivo(Path(nombre.to_string())).await;
        assert_eq!(r.status(), StatusCode::OK, "{nombre} debería servirse");
    }
    for nombre in ["../lince.toml", "remoto.rs", "index.html", ""] {
        let r = archivo(Path(nombre.to_string())).await;
        assert_eq!(r.status(), StatusCode::NOT_FOUND, "{nombre} no es parte de la interfaz embebida");
    }
}

#[tokio::test]
async fn sw_js_permite_el_alcance_movil() {
    let r = archivo(Path("sw.js".to_string())).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers().get("service-worker-allowed").and_then(|v| v.to_str().ok()), Some("/movil"), "el service worker necesita Service-Worker-Allowed: /movil");
}

#[tokio::test]
async fn el_manifest_es_json_y_sus_iconos_existen() {
    let r = manifest().await;
    assert_eq!(r.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(r.into_body(), usize::MAX).await.unwrap();
    let v: serde_json::Value = serde_json::from_slice(&bytes).expect("manifest.webmanifest no es JSON válido");
    assert_eq!(v["start_url"], "/movil");
    let iconos = v["icons"].as_array().expect("el manifest no trae iconos");
    assert!(!iconos.is_empty(), "el manifest no trae ningún icono");
    let main = include_str!("main.rs");
    for icono in iconos {
        let src = icono["src"].as_str().expect("icono sin src");
        assert!(main.contains(&format!(".route(\"{src}\"")), "el icono {src} del manifest no existe como ruta en main.rs");
    }
}

#[test]
fn el_shell_nunca_cachea_la_api() {
    for ruta in shell() {
        assert!(!ruta.starts_with("/api"), "sw.js no debe cachear {ruta}: el estado va siempre a la red");
    }
}

/// Carpeta temporal única por test, bajo `std::env::temp_dir()`.
fn temp_dir(test: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-apimovil-{test}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn remoto_de_prueba(nombre: &str) -> (PathBuf, Remoto) {
    let dir = temp_dir(nombre);
    let remoto = Remoto::cargar(dir.join("dispositivos.json"), crate::tailscale::Cli { exe: PathBuf::from("no-existe") });
    (dir, remoto)
}

#[tokio::test]
async fn canjear_entrega_cookie_httponly_y_el_codigo_no_se_repite() {
    let (_dir, remoto) = remoto_de_prueba("canje");
    let codigo = remoto.nuevo_codigo().unwrap();
    let r = canjear(&remoto, Canje { codigo: codigo.clone(), nombre: "Pixel".into(), modelo: "8".into() }).await;
    assert_eq!(r.status(), StatusCode::NO_CONTENT, "un código válido se canjea con 204");
    let cookie = r.headers().get(header::SET_COOKIE).and_then(|v| v.to_str().ok()).expect("el canje no puso Set-Cookie").to_string();
    assert!(cookie.starts_with(&format!("{COOKIE}=")), "la cookie no es {COOKIE}: {cookie}");
    for marca in ["HttpOnly", "Secure", "SameSite=Strict"] {
        assert!(cookie.contains(marca), "a la cookie le falta {marca}: {cookie}");
    }

    let r = canjear(&remoto, Canje { codigo, nombre: String::new(), modelo: String::new() }).await;
    assert_eq!(r.status(), StatusCode::GONE, "un código ya canjeado debe responder 410");
}

#[test]
fn api_agentes_sirve_todos_los_de_la_config() {
    // TOML propio: lo que el usuario active o desactive en su lince.toml no puede poner en rojo la suite.
    let toml = r##"
[servidor]
puerto = 7878
max_rondas = 3
max_chars_resultado = 4000
[director]
id = "director"
nombre = "Director"
comando = ["claude"]
formato = "claude-stream"
color = "#E59A38"
[[agentes]]
id = "externo"
nombre = "Externo"
comando = ["agy", "-p", "{pedido_corto}"]
formato = "texto"
entrada = "archivo"
color = "#B79CF2"
[[agentes]]
id = "critico"
nombre = "Crítico"
comando = ["agy"]
formato = "texto"
critico = true
color = "#D9534F"
[[agentes]]
id = "apagado"
nombre = "Apagado"
comando = ["agy"]
formato = "texto"
activo = false
color = "#7A8CF0"
"##;
    let cfg = crate::config::Config::desde_texto(toml).expect("el TOML de prueba no parsea");
    let lista: Vec<serde_json::Value> = std::iter::once(&cfg.director)
        .chain(&cfg.agentes)
        .map(|a| serde_json::to_value(a.vista()).expect("la vista de un agente no serializa"))
        .collect();
    let ids: Vec<&str> = lista.iter().filter_map(|a| a["id"].as_str()).collect();
    assert_eq!(ids, ["director", "externo", "critico", "apagado"], "ni los no-Claude ni los apagados se filtran en el servidor");
    assert_eq!(lista[2]["critico"], true);
    assert_eq!(lista[3]["activo"], false);
    assert!(lista.iter().all(|a| !a["color"].as_str().unwrap_or_default().is_empty()));
}

#[test]
fn la_csp_de_movil_solo_deja_lo_propio_y_el_importmap_por_su_hash() {
    // SHA-256("{}") en base64: el contenido exacto del script en línea es lo que se autoriza.
    let csp = csp_movil("<head><script type=\"importmap\">{}</script></head>");
    assert!(csp.contains("script-src 'self' 'sha256-RBNvo1WzZ4oRRq0W9+hknpT7T8If536DEMBg9hyq/4o='"), "{csp}");
    for malo in ["unsafe-inline", "unsafe-eval", "http:", "*"] {
        assert!(!csp.contains(malo), "la CSP no debe tener «{malo}»: {csp}");
    }
    for debe in ["default-src 'none'", "style-src 'self'", "connect-src 'self'", "frame-ancestors 'none'", "base-uri 'none'", "frame-src 'self'"] {
        assert!(csp.contains(debe), "falta «{debe}»: {csp}");
    }
    assert_ne!(csp, csp_movil("<script type=\"importmap\">{\"a\":1}</script>"), "otro importmap, otro hash");
}

#[test]
fn la_pagina_real_de_movil_se_sirve_con_csp_y_su_importmap_coincide() {
    let csp = csp_movil(INDEX_HTML);
    assert!(csp.contains("'sha256-"), "index.html trae un importmap en línea: {csp}");
    assert!(!INDEX_HTML.contains(" style=") && !INDEX_HTML.contains("<style"), "index.html no puede traer estilos en línea");
    assert!(INDEX_HTML.matches("<script").count() == 2, "solo el importmap y el módulo: cualquier otro script en línea lo bloquearía la CSP");
}

#[test]
fn base64_de_los_tres_largos_de_resto() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foobar"), "Zm9vYmFy");
}
