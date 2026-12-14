use super::*;

struct Temporal(PathBuf);
impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `(temporal, proyecto, carpeta de Lince)`.
fn banco(nombre: &str) -> (Temporal, PathBuf, PathBuf) {
    let t = std::env::temp_dir().join(format!("lince-codigo-{nombre}-{}-{}", std::process::id(), crate::eventos::ahora_ms()));
    let (p, o) = (t.join("proyecto"), t.join("orq"));
    for d in [p.join("src"), p.join(".git"), p.join(".lince"), o.clone()] {
        std::fs::create_dir_all(d).unwrap();
    }
    for (r, c) in [("src/a.js", "uno\ndos\n"), (".env", "CLAVE=1"), (".git/config", "x"), (".lince/p.md", "x"), ("src/llave.pem", "x")] {
        std::fs::write(p.join(r), c).unwrap();
    }
    std::fs::write(t.join("fuera.txt"), "x").unwrap();
    (Temporal(t), p, o)
}

fn codigo<T>(r: Result<T, Fallo>) -> u16 {
    r.map_or_else(|e| e.0.as_u16(), |_| 200)
}

#[test]
fn lo_vedado_no_se_abre_ni_se_escribe() {
    let (t, p, o) = banco("vedado");
    let absoluta = p.join("src/a.js").to_string_lossy().into_owned();
    // Los tres últimos solo valen en Windows: en Linux `/x` se lee como `x` dentro de la carpeta, y los otros dos no existen.
    for r in [".env", "src/../.env", ".git/config", ".lince/p.md", "src/llave.pem", "../fuera.txt", &absoluta, ".ENV", "src/a.js::$DATA"].into_iter().take(if cfg!(windows) { 9 } else { 6 }) {
        assert_eq!(codigo(ubicar(&p, &o, r)), 403, "leer {r}");
        assert_eq!(codigo(escribir(&p, &o, r, "", "robado")), 403, "escribir {r}");
    }
    assert_eq!(std::fs::read_to_string(p.join(".env")).unwrap(), "CLAVE=1");
    assert_eq!(std::fs::read_to_string(t.0.join("fuera.txt")).unwrap(), "x");
    assert_eq!(codigo(ubicar(&p, &o, "src/a.js")), 200);
    assert_eq!(codigo(ubicar(&p, &o, "src")), 404, "una carpeta no es un archivo");
    assert_eq!(codigo(escribir(&p, &o, "src/nuevo.js", "", "x")), 404, "guardar no crea archivos");
}

#[test]
fn la_lista_no_nombra_lo_vedado() {
    let (t, p, _) = banco("lista");
    let ve = vista::filtro(&p, &p.join("lince"));
    assert!(ve("src/a.js") && ve("environment.ts"));
    for r in [".env", "sub/.env.local", "src/llave.pem", ".lince/p.md", "lince/ui/a.js", "../fuera.txt"] {
        assert!(!ve(r), "{r}");
    }
    drop(t);
}

#[test]
fn guardar_exige_la_version_que_se_abrio() {
    let (_t, p, o) = banco("version");
    let v1 = abrir(&p.join("src/a.js")).unwrap().version;
    let Guardado::Hecho(v2) = escribir(&p, &o, "src/a.js", &v1, "uno\nDOS\n").unwrap() else { panic!("debía guardar") };
    assert_eq!(v2, abrir(&p.join("src/a.js")).unwrap().version, "la versión devuelta es la del disco");
    assert!(crate::vigilancia::es_del_usuario(&p.join("src/a.js")), "una orden en curso no lo revierte");
    // Con la versión vieja no se escribe nada y vuelve lo que hay en el PC.
    let Guardado::Conflicto(l) = escribir(&p, &o, "src/a.js", &v1, "pisado").unwrap() else { panic!("debía avisar") };
    assert_eq!((l.texto.as_str(), l.version), ("uno\nDOS\n", v2));
    assert_eq!(std::fs::read_to_string(p.join("src/a.js")).unwrap(), "uno\nDOS\n");
}

#[test]
fn lo_que_se_estropearia_al_guardar_queda_en_solo_lectura() {
    let (_t, p, o) = banco("lectura");
    let f = p.join("src/a.js");
    for (bytes, edita) in [(&b"a\r\nb\r\n"[..], true), (b"a\nb\n", true), (b"sin salto", true), (b"a\r\nb\n", false), (b"a\rb", false), (b"a\xf1o", false)] {
        std::fs::write(&f, bytes).unwrap();
        let l = abrir(&f).unwrap();
        assert_eq!(l.motivo.is_none(), edita, "{bytes:?}");
        assert_eq!(codigo(escribir(&p, &o, "src/a.js", &l.version, "x")), if edita { 200 } else { 415 }, "{bytes:?}");
    }
    std::fs::write(&f, b"a\0b").unwrap();
    assert_eq!(codigo(abrir(&f)), 415);
    std::fs::write(&f, vec![b'a'; TOPE + 1]).unwrap();
    assert_eq!(codigo(abrir(&f)), 413);
    assert_eq!(codigo(escribir(&p, &o, "src/a.js", "", &"a".repeat(TOPE + 1))), 413);
}

#[test]
fn el_diff_de_una_orden_sale_sin_claves() {
    let d = "diff --git a/.env b/.env\n+CLAVE=1\ndiff --git a/src/a.js b/src/a.js\n+ok\ndiff --git \"a/mi clave.pem\" \"b/mi clave.pem\"\n+x\n";
    assert_eq!(sin_claves(d), "diff --git a/src/a.js b/src/a.js\n+ok\n");
}