//! Pruebas de `vista.rs`: validación de rutas (la frontera de seguridad) y el servidor de archivos de verdad, por HTTP.
use super::*;
use std::sync::atomic::{AtomicU32, Ordering};

/// Carpeta temporal única por test; se borra al terminar, aunque falle.
struct Temporal(PathBuf);
impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn temporal(test: &str) -> Temporal {
    static N: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-vista-{test}-{}-{nanos}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&p).unwrap();
    Temporal(p)
}

fn escribe(base: &Path, rel: &str, contenido: &[u8]) {
    let p = base.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, contenido).unwrap();
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(ToString::to_string).collect()
}

// ---------- funciones puras ----------

#[test]
fn decodificar_porcentajes() {
    assert_eq!(decodificar("a%20b%2Fc").as_deref(), Some("a b/c"));
    assert_eq!(decodificar("ni%C3%B1o.png").as_deref(), Some("niño.png"));
    assert_eq!(decodificar("100%"), None, "% roto");
    assert_eq!(decodificar("%zz"), None);
    assert_eq!(decodificar("%FF"), None, "no es UTF-8");
}

#[test]
fn segmentos_acepta_lo_normal_y_rechaza_lo_peligroso() {
    assert_eq!(segmentos("web/index.html"), Ok(s(&["web", "index.html"])));
    assert_eq!(segmentos("./web//a.css"), Ok(s(&["web", "a.css"])));
    assert_eq!(segmentos("web\\img\\a.png"), Ok(s(&["web", "img", "a.png"])), "la barra invertida vale como /");
    assert_eq!(segmentos("/a/b"), Ok(s(&["a", "b"])), "la barra inicial no vuelve la ruta absoluta");
    assert_eq!(segmentos(""), Ok(vec![]));
    for mala in ["../x", "a/../../x", "a/..", "..\\x", "C:/Windows/win.ini", "a:b", "a\0b", "a/b.", "a/b ", "con*", "a|b", "x?y"] {
        assert_eq!(segmentos(mala), Err(ErrRuta::Invalida), "{mala:?}");
    }
}

#[test]
fn archivos_sensibles_nunca_se_sirven() {
    for n in [".env", ".ENV", ".env.local", "id_rsa", "id_ed25519.pub", "clave.pem", "a.KEY", "x.pfx", ".npmrc", ".netrc", "lince.toml", "claude-aislado.json"] {
        assert!(es_sensible(n), "{n}");
    }
    for n in ["index.html", "environment.ts", "turquesa.png", "monkey.js", "keyboard.css", "README.md"] {
        assert!(!es_sensible(n), "{n}");
    }
}

#[test]
fn tipo_y_content_type_por_extension() {
    let t = |n: &str| tipo_de(Path::new(n));
    assert_eq!((t("a.HTML"), t("a.png"), t("a.svg"), t("a.pdf"), t("a.mp4"), t("a.mp3"), t("a.md"), t("a.rs"), t("a.xyz"), t("sin")), ("html", "imagen", "imagen", "pdf", "video", "audio", "md", "texto", "otro", "otro"));
    assert_eq!(content_type(Path::new("a.html")), "text/html; charset=utf-8");
    assert_eq!(content_type(Path::new("a.css")), "text/css; charset=utf-8");
    assert_eq!(content_type(Path::new("a.js")), "text/javascript; charset=utf-8");
    assert_eq!(content_type(Path::new("a.pdf")), "application/pdf");
    assert_eq!(content_type(Path::new("a.woff2")), "font/woff2");
    assert_eq!(content_type(Path::new("a.bin")), "application/octet-stream");
}

#[test]
fn rango_de_bytes() {
    assert_eq!(rango("bytes=0-99", 1000), Some(Ok((0, 99))));
    assert_eq!(rango("bytes=900-", 1000), Some(Ok((900, 999))));
    assert_eq!(rango("bytes=-100", 1000), Some(Ok((900, 999))), "los últimos 100");
    assert_eq!(rango("bytes=0-5000", 1000), Some(Ok((0, 999))), "se recorta al final");
    assert_eq!(rango("bytes=2000-", 1000), Some(Err(())));
    assert_eq!(rango("bytes=5-2", 1000), Some(Err(())));
    assert_eq!(rango("bytes=0-1,5-6", 1000), None, "varios rangos: se sirve entero");
    assert_eq!(rango("items=0-1", 1000), None);
    assert_eq!(rango("bytes=-", 1000), None);
    assert_eq!(rango("bytes=0-0", 0), Some(Err(())));
}

#[test]
fn url_codifica_cada_trozo() {
    assert_eq!(url_de(5000, "web/index.html"), "http://127.0.0.1:5000/__archivo/web/index.html");
    assert_eq!(url_de(5000, "mi web/ñandú #1.png"), "http://127.0.0.1:5000/__archivo/mi%20web/%C3%B1and%C3%BA%20%231.png");
}

// ---------- resolver: la frontera ----------

#[test]
fn resolver_deja_pasar_lo_de_dentro_y_rechaza_lo_demas() {
    let (t, o) = (temporal("resolver"), temporal("orq"));
    let base = t.0.join("proyecto");
    escribe(&base, "web/index.html", b"<h1>hola</h1>");
    escribe(&base, ".git/config", b"x");
    escribe(&base, ".lince/proyecto.md", b"x");
    escribe(&base, "web/.env", b"SECRETO=1");
    escribe(&t.0, "afuera.txt", b"secreto");

    let ok = resolver(&base, &o.0, &s(&["web", "index.html"])).unwrap();
    assert!(ok.ends_with("index.html") && ok.is_file());
    assert_eq!(resolver(&base, &o.0, &s(&["web", "nada.html"])), Err(ErrRuta::NoExiste));
    for vedado in [&[".git", "config"][..], &[".lince", "proyecto.md"], &["web", ".env"]] {
        assert_eq!(resolver(&base, &o.0, &s(vedado)), Err(ErrRuta::Fuera), "{vedado:?}");
    }
}

#[test]
fn resolver_no_sirve_la_carpeta_de_lince_ni_sus_datos() {
    let t = temporal("lince-dentro");
    // La sesión CONTIENE a Lince: su carpeta no se sirve.
    let orq = t.0.join("orquestador");
    escribe(&orq, "lince.toml", b"x");
    escribe(&orq, "ui/index.html", b"x");
    escribe(&t.0, "web/index.html", b"ok");
    assert_eq!(resolver(&t.0, &orq, &s(&["orquestador", "ui", "index.html"])), Err(ErrRuta::Fuera));
    assert!(resolver(&t.0, &orq, &s(&["web", "index.html"])).is_ok());
    // La sesión está DENTRO de Lince: sus datos (memoria) no se sirven aunque estén bajo la carpeta.
    escribe(&orq, "memoria/cuentas/token.json", b"x");
    escribe(&orq, "proyecto/index.html", b"ok");
    assert!(resolver(&orq.join("proyecto"), &orq, &s(&["index.html"])).is_ok(), "un proyecto dentro de Lince sí se ve");
    assert_eq!(resolver(&orq, &orq, &s(&["memoria", "cuentas", "token.json"])), Err(ErrRuta::Fuera));
}

#[cfg(windows)]
#[test]
fn resolver_no_sigue_enlaces_hacia_afuera() {
    let (t, o) = (temporal("enlace"), temporal("orq-enlace"));
    let base = t.0.join("proyecto");
    escribe(&base, "a.txt", b"x");
    escribe(&t.0, "fuera/secreto.txt", b"secreto");
    // Una unión de directorio (`mklink /J`) no necesita privilegios.
    let hecho = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(base.join("atajo")).arg(t.0.join("fuera")).output().is_ok_and(|o| o.status.success());
    if !hecho {
        eprintln!("no se pudo crear la unión de directorio: se omite");
        return;
    }
    assert!(base.join("atajo").join("secreto.txt").is_file(), "el enlace existe y apunta afuera");
    assert_eq!(resolver(&base, &o.0, &s(&["atajo", "secreto.txt"])), Err(ErrRuta::Fuera));
    assert!(resolver(&base, &o.0, &s(&["a.txt"])).is_ok());
}

// ---------- el servidor, por HTTP ----------

struct Servidor {
    _t: Temporal,
    _o: Temporal,
    base: PathBuf,
    puerto: u16,
    cliente: reqwest::Client,
    fin: AbortHandle,
}
impl Drop for Servidor {
    fn drop(&mut self) {
        self.fin.abort();
    }
}

async fn levantar(test: &str) -> Servidor {
    let (t, o) = (temporal(test), temporal("orq"));
    let base = t.0.join("proyecto");
    escribe(&base, "web/index.html", b"<link rel=stylesheet href=estilo.css><img src=img/foto.png>");
    escribe(&base, "web/estilo.css", b"body{color:red}");
    escribe(&base, "web/img/foto.png", &[0x89, b'P', b'N', b'G']);
    escribe(&base, "web/ni\u{f1}o.txt", "hola".as_bytes());
    escribe(&base, "doc.pdf", b"%PDF-1.4");
    escribe(&base, "datos.bin", &(0..=255u8).collect::<Vec<_>>());
    escribe(&base, ".env", b"SECRETO=1");
    escribe(&base, ".git/config", b"x");
    escribe(&t.0, "afuera.txt", b"secreto");
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let puerto = listener.local_addr().unwrap().port();
    let a = Arc::new(Archivos { puerto, carpeta: base.clone(), orq: o.0.clone(), sitio: Mutex::new(String::new()) });
    let app = router(a);
    let h = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let cliente = reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    Servidor { _t: t, _o: o, base, puerto, cliente, fin: h.abort_handle() }
}

impl Servidor {
    async fn get(&self, ruta: &str) -> reqwest::Response {
        self.cliente.get(format!("http://127.0.0.1:{}{ruta}", self.puerto)).send().await.unwrap()
    }
}

#[tokio::test]
async fn html_con_css_e_imagen_relativos_se_sirve_con_su_tipo() {
    let sv = levantar("html").await;
    let r = sv.get("/__archivo/web/index.html").await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.headers()["content-type"], "text/html; charset=utf-8");
    assert_eq!(r.headers()["x-content-type-options"], "nosniff");
    assert_eq!(r.headers()["cache-control"], "no-store");
    assert!(r.text().await.unwrap().contains("estilo.css"));
    // Lo que el HTML pide con rutas relativas cae junto a él.
    let css = sv.get("/__archivo/web/estilo.css").await;
    assert_eq!((css.status().as_u16(), css.headers()["content-type"].to_str().unwrap().to_string()), (200, "text/css; charset=utf-8".to_string()));
    assert_eq!(sv.get("/__archivo/web/img/foto.png").await.headers()["content-type"], "image/png");
    assert_eq!(sv.get("/__archivo/doc.pdf").await.headers()["content-type"], "application/pdf");
    let n = sv.get("/__archivo/web/ni%C3%B1o.txt").await;
    assert_eq!((n.status().as_u16(), n.text().await.unwrap()), (200, "hola".to_string()), "nombres con ñ y %XX");
}

#[tokio::test]
async fn traversal_y_rutas_raras_dan_403() {
    let sv = levantar("traversal").await;
    for ruta in [
        "/__archivo/..%2fafuera.txt",
        "/__archivo/web/..%2f..%2fafuera.txt",
        "/__archivo/..%5cafuera.txt",
        "/__archivo/%2e%2e%2fafuera.txt",
        "/__archivo/C:/Windows/win.ini",
        "/__archivo/web/a%00.txt",
        "/__archivo/%zz",
    ] {
        let r = sv.get(ruta).await;
        assert_eq!(r.status(), 403, "{ruta}");
        assert!(!r.text().await.unwrap().contains("secreto"), "{ruta} filtró el contenido");
    }
}

#[tokio::test]
async fn claves_y_carpetas_vedadas_dan_403_y_lo_que_no_existe_404() {
    let sv = levantar("vedados").await;
    // En Linux `.GIT` es otra carpeta, que aquí no existe.
    for ruta in ["/__archivo/.env", "/__archivo/.git/config", "/__archivo/.GIT/config"].into_iter().take(if cfg!(windows) { 3 } else { 2 }) {
        assert_eq!(sv.get(ruta).await.status(), 403, "{ruta}");
    }
    assert_eq!(sv.get("/__archivo/web/no-esta.html").await.status(), 404);
}

#[cfg(windows)]
#[tokio::test]
async fn una_union_hacia_afuera_da_403() {
    let sv = levantar("union").await;
    let fuera = sv.base.parent().unwrap().to_path_buf();
    let hecho = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(sv.base.join("atajo")).arg(&fuera).output().is_ok_and(|o| o.status.success());
    if !hecho {
        return;
    }
    assert_eq!(sv.get("/__archivo/atajo/afuera.txt").await.status(), 403);
}

#[tokio::test]
async fn el_host_y_el_metodo_se_comprueban() {
    let sv = levantar("host").await;
    let url = format!("http://127.0.0.1:{}/__archivo/web/estilo.css", sv.puerto);
    let r = sv.cliente.get(&url).header("host", "evil.example").send().await.unwrap();
    assert_eq!(r.status(), 403, "DNS rebinding");
    let r = sv.cliente.post(&url).send().await.unwrap();
    assert_eq!(r.status(), 405);
}

#[tokio::test]
async fn una_carpeta_redirige_con_barra_y_sirve_su_index() {
    let sv = levantar("carpeta").await;
    let r = sv.get("/__archivo/web").await;
    assert_eq!(r.status(), 308);
    assert_eq!(r.headers()["location"], "/__archivo/web/");
    let r = sv.get("/__archivo/web/").await;
    assert_eq!(r.status(), 200);
    assert!(r.text().await.unwrap().contains("estilo.css"));
    assert_eq!(sv.get("/__archivo/web/img/").await.status(), 404, "carpeta sin index.html");
}

#[tokio::test]
async fn los_enlaces_absolutos_de_un_sitio_se_buscan_desde_su_carpeta() {
    let sv = levantar("sitio").await;
    // Antes de abrir un HTML no hay carpeta de sitio: «/estilo.css» cae en la raíz de la sesión y no existe.
    assert_eq!(sv.get("/estilo.css").await.status(), 404);
    sv.get("/__archivo/web/index.html").await;
    let r = sv.get("/estilo.css").await;
    assert_eq!(r.status(), 200);
    assert_eq!(r.text().await.unwrap(), "body{color:red}");
    assert_eq!(sv.get("/img/foto.png").await.status(), 200);
    // Y siguen valiendo las mismas defensas.
    assert_eq!(sv.get("/..%2f..%2fafuera.txt").await.status(), 403);
    assert_eq!(sv.get("/.env").await.status(), 404, "el .env está en la raíz, no en web/");
}

#[tokio::test]
async fn rangos_para_video_y_audio() {
    let sv = levantar("rango").await;
    let url = format!("http://127.0.0.1:{}/__archivo/datos.bin", sv.puerto);
    let r = sv.cliente.get(&url).header("range", "bytes=10-19").send().await.unwrap();
    assert_eq!(r.status(), 206);
    assert_eq!(r.headers()["content-range"], "bytes 10-19/256");
    assert_eq!(r.headers()["accept-ranges"], "bytes");
    assert_eq!(r.bytes().await.unwrap().to_vec(), (10..=19u8).collect::<Vec<_>>());
    let r = sv.cliente.get(&url).header("range", "bytes=250-").send().await.unwrap();
    assert_eq!((r.status().as_u16(), r.bytes().await.unwrap().len()), (206, 6));
    let r = sv.cliente.get(&url).header("range", "bytes=999-").send().await.unwrap();
    assert_eq!(r.status(), 416);
    assert_eq!(r.headers()["content-range"], "bytes */256");
    let r = sv.get("/__archivo/datos.bin").await;
    assert_eq!((r.status().as_u16(), r.bytes().await.unwrap().len()), (200, 256));
}
