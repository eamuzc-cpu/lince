use super::*;
use reqwest::Url;

fn url(s: &str) -> Url {
    Url::parse(s).unwrap()
}

#[test]
fn destino_valido_acepta_loopback_http() {
    for ok in ["http://localhost:5173", "http://127.0.0.1:3000/app?x=1", "http://[::1]:8080", " http://localhost:5173 "] {
        let r = destino_valido(ok, &[]);
        assert!(r.is_ok(), "debería aceptar {ok:?}: {r:?}");
    }
    let u = destino_valido("http://127.0.0.1:3000/app?x=1", &[]).unwrap();
    assert_eq!(u.port_or_known_default(), Some(3000));
    assert_eq!(u.path(), "/app");
    assert_eq!(u.query(), Some("x=1"));
}

#[test]
fn destino_valido_rechaza_esquema_host_credenciales_y_basura() {
    for malo in [
        "https://localhost:5173",
        "http://example.com",
        "http://192.168.1.5:3000",
        "http://localhost.evil.com:80",
        "http://user:pass@localhost:3000",
        "ftp://localhost",
        "no es url",
        "",
    ] {
        assert!(destino_valido(malo, &[]).is_err(), "debería rechazar {malo:?}");
    }
}

#[test]
fn destino_valido_host_externo_menciona_loopback() {
    let e = destino_valido("http://example.com", &[]).unwrap_err();
    assert!(e.contains("loopback"), "el error debería mencionar loopback: {e:?}");
}

#[test]
fn destino_valido_respeta_puertos_prohibidos() {
    assert!(destino_valido("http://localhost:7878", &[7878]).is_err());
    assert!(destino_valido("http://localhost:7878", &[]).is_ok());
    assert!(destino_valido("http://127.0.0.1:7878/x", &[7878, 6000]).is_err());
}

#[test]
fn host_permitido_solo_loopback_del_puerto() {
    assert!(host_permitido("127.0.0.1:5000", 5000));
    assert!(host_permitido("localhost:5000", 5000));
    for malo in ["127.0.0.1:5001", "evil.com:5000", "127.0.0.1", "", "localhost.evil.com:5000"] {
        assert!(!host_permitido(malo, 5000), "no debería permitir {malo:?}");
    }
}

#[test]
fn reescribir_location_apunta_al_proxy() {
    let upstream = url("http://localhost:5173/");
    let proxy = "http://127.0.0.1:6000";
    assert_eq!(reescribir_location("http://localhost:5173/login?next=/a#x", &upstream, proxy), "http://127.0.0.1:6000/login?next=/a#x");
    assert_eq!(reescribir_location("http://127.0.0.1:5173/home", &upstream, proxy), "http://127.0.0.1:6000/home");
    assert_eq!(reescribir_location("/relativa", &upstream, proxy), "/relativa");
    assert_eq!(reescribir_location("http://localhost:3000/otra", &upstream, proxy), "http://localhost:3000/otra");
    assert_eq!(reescribir_location("https://example.com/x", &upstream, proxy), "https://example.com/x");
    assert_eq!(reescribir_location("mailto:a@b.c", &upstream, proxy), "mailto:a@b.c");
}

#[test]
fn inyectar_picker_tras_head() {
    let html = "<!doctype html><html><head><title>x</title></head><body><script src=a.js></script></body></html>";
    let r = inyectar_picker(html, "<S>");
    assert_eq!(r, "<!doctype html><html><head><S><title>x</title></head><body><script src=a.js></script></body></html>");
    let i_head = r.find("<head>").unwrap() + "<head>".len();
    let i_tag = r.find("<S>").unwrap();
    let i_titulo = r.find("<title>").unwrap();
    assert_eq!(i_tag, i_head);
    assert!(i_tag < i_titulo);
}

#[test]
fn inyectar_picker_head_mayusculas() {
    let html = "<HTML><HEAD lang=x><meta charset=utf-8></HEAD><BODY></BODY></HTML>";
    let r = inyectar_picker(html, "<S>");
    assert_eq!(r, "<HTML><HEAD lang=x><S><meta charset=utf-8></HEAD><BODY></BODY></HTML>");
}

#[test]
fn inyectar_picker_no_confunde_header_con_head() {
    let html = "<header>nav</header><script>1</script>";
    let r = inyectar_picker(html, "<S>");
    assert_eq!(r, "<header>nav</header><S><script>1</script>");
    assert!(!r.starts_with("<S>"));
}

#[test]
fn inyectar_picker_sin_head_ni_script_va_al_inicio() {
    let html = "<p>hola</p>";
    assert_eq!(inyectar_picker(html, "<S>"), "<S><p>hola</p>");
}

#[test]
fn inyectar_picker_tras_doctype() {
    let html = "<!DOCTYPE html><p>x</p>";
    assert_eq!(inyectar_picker(html, "<S>"), "<!DOCTYPE html><S><p>x</p>");
}

#[test]
fn inyectar_picker_conserva_el_documento() {
    for html in [
        "<!doctype html><html><head><title>x</title></head><body><script src=a.js></script></body></html>",
        "<header>nav</header><script>1</script>",
        "<p>hola</p>",
        "<!DOCTYPE html><p>x</p>",
    ] {
        let r = inyectar_picker(html, "<S>");
        assert!(r.contains("<S>"));
        assert_eq!(r.replacen("<S>", "", 1), html, "el resto del documento debe quedar intacto");
    }
}

#[test]
fn inyectar_picker_con_acentos_y_emoji_no_panica() {
    let html = "<!doctype html><head><title>ñoño 🎨</title></head><body><p>añejo 👨‍👩‍👧</p></body>";
    let r = inyectar_picker(html, "<script></script>");
    assert!(r.contains("🎨"));
    assert!(r.contains("añejo"));
    assert_eq!(r.replacen("<script></script>", "", 1), html);
    // Sin <head> ni <script>, con emoji y doctype.
    let sin = "<!DOCTYPE html><p>é</p>";
    assert_eq!(inyectar_picker(sin, "X"), "<!DOCTYPE html>X<p>é</p>");
}

#[test]
fn cabeceras_peticion_limpia_y_reescribe_origenes() {
    let mut h = HeaderMap::new();
    h.insert(header::HOST, HeaderValue::from_static("127.0.0.1:6000"));
    h.insert(header::CONNECTION, HeaderValue::from_static("keep-alive"));
    h.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("gzip"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from_static("5"));
    h.insert(header::ORIGIN, HeaderValue::from_static("http://127.0.0.1:6000"));
    h.insert(header::REFERER, HeaderValue::from_static("http://127.0.0.1:6000/pagina"));
    h.insert(header::COOKIE, HeaderValue::from_static("a=1"));
    h.insert(HeaderName::from_static("x-custom"), HeaderValue::from_static("v"));
    h.insert(HeaderName::from_static("sec-websocket-key"), HeaderValue::from_static("abc"));

    let up = url("http://localhost:5173");
    let out = cabeceras_peticion(&h, &up, "http://127.0.0.1:6000");

    assert!(out.get(header::HOST).is_none(), "no debe reenviar host");
    assert!(out.get(header::CONNECTION).is_none(), "no debe reenviar connection");
    assert!(out.get(header::CONTENT_LENGTH).is_none(), "no debe reenviar content-length");
    assert!(out.get("sec-websocket-key").is_none(), "no debe reenviar sec-websocket-*");
    assert_eq!(out.get(header::ACCEPT_ENCODING).unwrap().to_str().unwrap(), "identity");
    assert_eq!(out.get(header::ORIGIN).unwrap().to_str().unwrap(), "http://localhost:5173");
    assert_eq!(out.get(header::REFERER).unwrap().to_str().unwrap(), "http://localhost:5173/pagina");
    assert_eq!(out.get(header::COOKIE).unwrap().to_str().unwrap(), "a=1");
    assert_eq!(out.get("x-custom").unwrap().to_str().unwrap(), "v");
}

#[test]
fn limpiar_respuesta_quita_bloqueos_y_reescribe_location() {
    let mut h = HeaderMap::new();
    h.insert(HeaderName::from_static("x-frame-options"), HeaderValue::from_static("DENY"));
    h.insert(HeaderName::from_static("content-security-policy"), HeaderValue::from_static("default-src 'none'"));
    h.insert(HeaderName::from_static("content-security-policy-report-only"), HeaderValue::from_static("default-src 'none'"));
    h.insert(header::TRANSFER_ENCODING, HeaderValue::from_static("chunked"));
    h.insert(header::CONNECTION, HeaderValue::from_static("keep-alive"));
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html"));
    h.insert(header::LOCATION, HeaderValue::from_static("http://localhost:5173/dest"));

    let up = url("http://localhost:5173/");
    limpiar_respuesta(&mut h, &up, "http://127.0.0.1:6000");

    assert!(h.get("x-frame-options").is_none());
    assert!(h.get("content-security-policy").is_none());
    assert!(h.get("content-security-policy-report-only").is_none());
    assert!(h.get(header::TRANSFER_ENCODING).is_none());
    assert!(h.get(header::CONNECTION).is_none());
    assert_eq!(h.get(header::CONTENT_TYPE).unwrap().to_str().unwrap(), "text/html");
    assert_eq!(h.get(header::LOCATION).unwrap().to_str().unwrap(), "http://127.0.0.1:6000/dest");
}

#[test]
fn script_picker_envuelve_y_escapa_el_origen() {
    let s = script_picker("http://127.0.0.1:7878");
    assert!(s.starts_with("(function(PADRE){"));
    assert!(s.ends_with("})(\"http://127.0.0.1:7878\");\n"), "final inesperado (len {})", s.len());

    let raro = script_picker("a\"b\nc");
    // El argumento final debe ser JSON válido: se extrae lo que hay entre "})(" y ");".
    let inicio = raro.rfind("})(").expect("falta el cierre de la IIFE") + 3;
    let fin = raro.rfind(");").expect("falta el punto y coma final");
    let arg = &raro[inicio..fin];
    let decodificado: String = serde_json::from_str(arg).expect("el origen debe ir como JSON válido");
    assert_eq!(decodificado, "a\"b\nc");
    assert!(raro.contains(r#"})("a\"b\nc");"#));
}
