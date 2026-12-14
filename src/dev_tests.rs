use super::*;

fn puerto(url: &str) -> Option<u16> {
    reqwest::Url::parse(url).ok().and_then(|u| u.port_or_known_default())
}

/// Carpeta temporal única por test (nombre del test + nanosegundos).
fn carpeta_temp(test: &str) -> std::path::PathBuf {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let d = std::env::temp_dir().join(format!("lince_dev_{test}_{n}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn escribir(base: &std::path::Path, rel: &str, contenido: &str) {
    let p = base.join(rel);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(p, contenido).unwrap();
}

#[test]
fn detectar_package_vite() {
    let d = detectar_package(r#"{"scripts":{"dev":"vite"},"devDependencies":{"vite":"^5"}}"#).unwrap();
    assert_eq!(d.comando.join(" "), "npm run dev");
    assert_eq!(d.url, "http://localhost:5173");
    assert!(d.fuente.contains("package.json"), "fuente inesperada: {}", d.fuente);
}

#[test]
fn detectar_package_next() {
    let d = detectar_package(r#"{"scripts":{"dev":"next dev"},"dependencies":{"next":"14"}}"#).unwrap();
    assert_eq!(d.comando.join(" "), "npm run dev");
    assert_eq!(puerto(&d.url), Some(3000));
}

#[test]
fn detectar_package_astro() {
    let d = detectar_package(r#"{"scripts":{"dev":"astro dev"}}"#).unwrap();
    assert_eq!(puerto(&d.url), Some(4321));
}

#[test]
fn detectar_package_puertos_en_el_script() {
    for (script, esperado) in [("vite --port 4000", 4000u16), ("vite --port=4001", 4001), ("vite -p 4002", 4002)] {
        let json = format!(r#"{{"scripts":{{"dev":"{script}"}}}}"#);
        let d = detectar_package(&json).unwrap_or_else(|| panic!("no detectó {script:?}"));
        assert_eq!(puerto(&d.url), Some(esperado), "script {script:?} -> url {}", d.url);
    }
}

#[test]
fn detectar_package_script_start() {
    let d = detectar_package(r#"{"scripts":{"start":"react-scripts start"}}"#).unwrap();
    assert_eq!(d.comando.join(" "), "npm start");
    assert_eq!(puerto(&d.url), Some(3000));
}

#[test]
fn detectar_package_generico_y_dev_gana_a_start() {
    let d = detectar_package(r#"{"scripts":{"dev":"node server.js"}}"#).unwrap();
    assert_eq!(puerto(&d.url), Some(3000), "genérico debe ser 3000");

    let d = detectar_package(r#"{"scripts":{"dev":"vite","start":"node server.js"}}"#).unwrap();
    assert_eq!(d.comando.join(" "), "npm run dev", "dev debe ganar a start");
}

#[test]
fn detectar_package_sin_scripts() {
    assert!(detectar_package(r#"{"scripts":{"build":"x"}}"#).is_none());
    assert!(detectar_package("esto no es json").is_none());
    assert!(detectar_package("{}").is_none());
}

#[test]
fn url_de_tauri_dev_url_y_dev_path() {
    assert_eq!(url_de_tauri(r#"{"build":{"devUrl":"http://localhost:1420"}}"#), Some("http://localhost:1420".to_string()));
    assert_eq!(url_de_tauri(r#"{"build":{"devPath":"http://localhost:8080"}}"#), Some("http://localhost:8080".to_string()));
    assert_eq!(url_de_tauri(r#"{"build":{"devPath":"../dist"}}"#), None);
    assert_eq!(url_de_tauri("{}"), None);
    assert!(url_de_tauri("no json").is_none());
}

#[test]
fn puerto_en_log_encuentra_el_puerto() {
    assert_eq!(puerto_en_log("  ➜  Local:   http://localhost:5174/"), Some(5174));
    assert_eq!(puerto_en_log("Server on http://127.0.0.1:3001 ready"), Some(3001));
    assert_eq!(puerto_en_log("http://[::1]:8080/"), Some(8080));
    assert_eq!(puerto_en_log("sin url"), None);
    assert_eq!(puerto_en_log("http://localhost:abc"), None);
    assert_eq!(puerto_en_log("http://localhost:99999"), None, "fuera de u16");
}

#[test]
fn detectar_package_json_en_carpeta() {
    let dir = carpeta_temp("detectar_package_json_en_carpeta");
    escribir(&dir, "package.json", r#"{"scripts":{"dev":"vite"},"devDependencies":{"vite":"^5"}}"#);
    let d = detectar(&dir, &crate::config::VistaPrevia::default()).expect("debería detectar package.json");
    assert_eq!(puerto(&d.url), Some(5173));
    assert!(d.fuente.contains("package.json"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn detectar_cae_al_por_defecto() {
    let dir = carpeta_temp("detectar_cae_al_por_defecto");
    let por_defecto = crate::config::VistaPrevia { comando: vec!["x".into()], url: Some("http://localhost:9000".into()) };
    let d = detectar(&dir, &por_defecto).expect("debería usar el por_defecto");
    assert_eq!(puerto(&d.url), Some(9000));
    assert_eq!(d.comando, vec!["x".to_string()]);

    let nada = detectar(&dir, &crate::config::VistaPrevia::default());
    assert!(nada.is_none(), "sin nada configurado no hay detección: {nada:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn detectar_toml_del_proyecto_gana() {
    let dir = carpeta_temp("detectar_toml_del_proyecto_gana");
    escribir(&dir, "package.json", r#"{"scripts":{"dev":"vite"},"devDependencies":{"vite":"^5"}}"#);
    escribir(&dir, ".lince/proyecto.toml", "[vista_previa]\nurl = \"http://localhost:4444\"\ncomando = [\"pnpm\",\"dev\"]\n");
    let d = detectar(&dir, &crate::config::VistaPrevia::default()).expect("debería detectar");
    assert_eq!(d.url, "http://localhost:4444");
    assert_eq!(d.comando, vec!["pnpm".to_string(), "dev".to_string()]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn detectar_toml_solo_url_completa_con_la_deteccion() {
    let dir = carpeta_temp("detectar_toml_solo_url_completa_con_la_deteccion");
    escribir(&dir, "package.json", r#"{"scripts":{"dev":"vite"},"devDependencies":{"vite":"^5"}}"#);
    escribir(&dir, ".lince/proyecto.toml", "[vista_previa]\nurl = \"http://localhost:4444\"\n");
    let d = detectar(&dir, &crate::config::VistaPrevia::default()).expect("debería detectar");
    assert_eq!(d.url, "http://localhost:4444");
    assert_eq!(d.comando.join(" "), "npm run dev");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn detectar_tauri_cambia_la_url() {
    let dir = carpeta_temp("detectar_tauri_cambia_la_url");
    escribir(&dir, "package.json", r#"{"scripts":{"dev":"vite"},"devDependencies":{"vite":"^5"}}"#);
    escribir(&dir, "src-tauri/tauri.conf.json", r#"{"build":{"devUrl":"http://localhost:1420"}}"#);
    let d = detectar(&dir, &crate::config::VistaPrevia::default()).expect("debería detectar");
    assert_eq!(d.url, "http://localhost:1420");
    assert_eq!(d.comando.join(" "), "npm run dev");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[tokio::test]
async fn matar_arbol_alcanza_a_los_nietos() {
    let marca = format!("31{}", std::process::id()); // segundos de `sleep` que nadie más usa
    let vivos = || std::fs::read_dir("/proc").unwrap().flatten().filter(|e| std::fs::read(e.path().join("cmdline")).is_ok_and(|c| c == format!("sleep\0{marca}\0").as_bytes())).count();
    let mut cmd = tokio::process::Command::new("sh");
    cmd.args(["-c", &format!("sleep {marca} & sleep {marca}; true")]).process_group(0);
    let mut hijo = cmd.spawn().unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(vivos(), 2);
    super::matar_arbol(hijo.id());
    hijo.wait().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(vivos(), 0);
}
