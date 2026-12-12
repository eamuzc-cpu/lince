use super::*;

fn carpeta(nombre: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lince-ide-{nombre}-{}-{}", std::process::id(), crate::eventos::ahora_ms()));
    std::fs::create_dir_all(&d).unwrap();
    fs::normalizar(&d).unwrap()
}

#[test]
fn relativa_no_deja_salir_de_la_carpeta() {
    let b = Path::new(r"C:\proy");
    assert_eq!(relativa(b, r"C:\proy\src\a.js").as_deref(), Some("src/a.js"));
    assert_eq!(relativa(b, r"c:\PROY\a.js").as_deref(), Some("a.js"), "Windows no distingue mayúsculas");
    assert_eq!(relativa(b, "./a.js").as_deref(), Some("a.js"));
    for mala in ["", "..", "../x", "src/../../x", r"C:\proyecto2\a.js", r"D:\a", "/etc", "a//b", "HEAD:a"] {
        assert_eq!(relativa(b, mala), None, "{mala}");
    }
}

#[test]
fn busca_texto_con_columna_del_editor_y_respeta_mayusculas() {
    let d = carpeta("busca");
    std::fs::write(d.join("a.txt"), "nada\n😀 Boleta y boleta\n").unwrap();
    std::fs::write(d.join("b.png"), "boleta").unwrap();
    let v = vec!["a.txt".to_string(), "b.png".into(), "../fuera.txt".into()];
    let (h, cortado) = buscar_en(&d, &v, "boleta", false, Duration::from_secs(5));
    assert!(!cortado);
    // El emoji ocupa dos unidades UTF-16: la B está en la columna 4.
    assert_eq!(h, vec![Hallazgo { ruta: "a.txt".into(), linea: 2, col: 4, texto: "😀 Boleta y boleta".into() }]);
    assert_eq!(buscar_en(&d, &v, "boleta", true, Duration::from_secs(5)).0[0].col, 13);
    std::fs::write(d.join("a.txt"), "x\n".repeat(TOPE_HALLAZGOS + 5)).unwrap();
    let (h, cortado) = buscar_en(&d, &v, "x", false, Duration::from_secs(5));
    assert!(h.len() == TOPE_HALLAZGOS && cortado);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn el_recorrido_sin_git_salta_lo_pesado() {
    let d = carpeta("recorre");
    std::fs::create_dir_all(d.join("node_modules")).unwrap();
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("node_modules/x.js"), "").unwrap();
    std::fs::write(d.join("src/a.js"), "").unwrap();
    assert_eq!(recorrer(&d), ["src/a.js"]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn blame_da_commit_por_linea_y_no_incluye_correos() {
    let a = "a".repeat(40);
    let t = format!("{a} 1 1 2\nauthor Ana Díaz\nauthor-mail <ana@x.cl>\nauthor-time 1700000000\nsummary primero\nfilename f\n\tuno\n{a} 2 2\n\tauthor falso\n");
    let v = parsear_blame(&t);
    assert_eq!(v["lineas"], json!(["aaaaaaaa", "aaaaaaaa"]));
    assert_eq!(v["commits"]["aaaaaaaa"], json!({"author": "Ana Díaz", "ts": 1700000000, "summary": "primero"}));
    assert!(!v.to_string().contains("ana@x.cl"));
}

#[tokio::test]
async fn version_da_el_commit_y_vacio_si_no_existia() {
    let d = carpeta("version");
    let git = async |a: &[&str]| git_env(&d, a, &[], 30).await.unwrap();
    git(&["init", "-q"]).await;
    std::fs::create_dir_all(d.join("s")).unwrap();
    std::fs::write(d.join("s/a.txt"), "v1\n").unwrap();
    assert_eq!(contenido_en(&d, "HEAD", "s/a.txt").await.unwrap(), "", "sin commits todo es nuevo");
    git(&["add", "-A"]).await;
    git(&["-c", "user.name=x", "-c", "user.email=x@local", "commit", "-qm", "uno"]).await;
    std::fs::write(d.join("s/a.txt"), "v2\n").unwrap();
    std::fs::write(d.join("nuevo.txt"), "n\n").unwrap();
    assert_eq!(contenido_en(&d, "HEAD", "s/a.txt").await.unwrap(), "v1\n");
    assert_eq!(contenido_en(&d.join("s"), "HEAD", "a.txt").await.unwrap(), "v1\n", "sesión en una subcarpeta del repo");
    assert_eq!(contenido_en(&d, "HEAD", "nuevo.txt").await.unwrap(), "");
    assert!(contenido_en(&d, "refs/lince/checkpoints/s1/9", "s/a.txt").await.is_err());
    assert_eq!(lista(&d).await, ["nuevo.txt", "s/a.txt"]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn la_terminal_exige_el_origen_exacto_de_lince() {
    let con = |o: &str| HeaderMap::from_iter([(header::ORIGIN, o.parse().unwrap())]);
    assert!(origen_propio(&con("http://127.0.0.1:7777"), 7777) && origen_propio(&con("http://localhost:7777"), 7777));
    assert!(!origen_propio(&HeaderMap::new(), 7777), "sin Origin no entra");
    for malo in ["http://127.0.0.1:7778", "https://evil.com", "http://127.0.0.1:77770", "null", "http://127.0.0.1:7777.evil.com"] {
        assert!(!origen_propio(&con(malo), 7777), "{malo}");
    }
}

#[cfg(windows)]
#[test]
fn la_consola_ejecuta_en_la_carpeta_y_termina() {
    use std::io::{Read, Write};
    let d = carpeta("pty");
    let (p, mut sale, mut entra) = terminal::Pty::abrir("cmd.exe /q", &d, 80, 24).unwrap();
    let lector = std::thread::spawn(move || {
        let mut v = vec![];
        let _ = sale.read_to_end(&mut v);
        String::from_utf8_lossy(&v).into_owned()
    });
    entra.write_all(b"cd > aqui.txt\r\necho li^sto\r\nexit\r\n").unwrap();
    p.esperar();
    p.cerrar();
    let t = lector.join().unwrap();
    assert!(t.contains("listo"), "{t}");
    assert!(std::fs::read_to_string(d.join("aqui.txt")).unwrap().trim().eq_ignore_ascii_case(&d.to_string_lossy()));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn encuentra_lo_que_nombro_el_agente_y_no_abre_nada_sensible() {
    let v = vec!["web/index.html".to_string(), "web/otro-index.html".into(), "api/Index.html".into()];
    assert_eq!(terminan_en(&v, "index.html"), ["web/index.html", "api/Index.html"], "el nombre entero, no un trozo");
    assert_eq!(terminan_en(&v, "web/index.html"), ["web/index.html"]);
    let d = carpeta("externa");
    for (c, n) in [(".ssh", "config.txt"), (".", ".env"), (".", ".credentials.json"), (".", "notas.md")] {
        std::fs::create_dir_all(d.join(c)).unwrap();
        std::fs::write(d.join(c).join(n), "x").unwrap();
    }
    assert!(externa(&d.join("notas.md")).is_some());
    assert!(externa(&d.join(".ssh/config.txt")).is_none() && externa(&d.join(".env")).is_none() && externa(&d.join(".credentials.json")).is_none() && externa(Path::new("//srv/c/a.md")).is_none() && externa(&d.join("no-existe.md")).is_none());
    let _ = std::fs::remove_dir_all(&d);
}
