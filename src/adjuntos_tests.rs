//! Tests de `adjuntos.rs` (chips del mensaje y carpetas de fuera) y de `principal::guion_soltar`.
use super::*;
#[cfg(windows)]
use crate::principal::guion_soltar;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

// ---------- ayudas ----------

/// Carpeta temporal única y canónica: cada test trabaja en la suya.
fn temp(nombre: &str) -> PathBuf {
    static N: AtomicUsize = AtomicUsize::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let raiz = std::env::temp_dir().join(format!("lince-adjuntos-{nombre}-{nanos}-{}", N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&raiz).unwrap();
    crate::fs::normalizar(&raiz).expect("la carpeta temporal recién creada se puede canonizar")
}

fn sub(raiz: &Path, nombre: &str) -> PathBuf {
    let d = raiz.join(nombre);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn archivo(dir: &Path, nombre: &str, contenido: &str) -> PathBuf {
    let p = dir.join(nombre);
    std::fs::write(&p, contenido).unwrap();
    p
}

fn texto(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn limpiar(raiz: &Path) {
    let _ = std::fs::remove_dir_all(raiz);
}

/// Lo que va dentro de `window.__soltar?.( … )`, ya leído como JSON.
fn leer(guion: &str) -> Value {
    let cuerpo = guion.strip_prefix("window.__soltar?.(").expect("el guion abre con la llamada a __soltar");
    let cuerpo = cuerpo.strip_suffix(')').expect("el guion cierra con el paréntesis de la llamada");
    serde_json::from_str(cuerpo).expect("el argumento de __soltar es JSON válido")
}

// ---------- analizar ----------

#[test]
fn dentro_de_la_sesion_no_comparte_y_fuera_comparte_su_carpeta() {
    let raiz = temp("dentro-fuera");
    let sesion = sub(&raiz, "sesion");
    let fuera = sub(&raiz, "fuera");
    let carpeta = sub(&raiz, "carpeta-fuera");
    let dentro = archivo(&sesion, "dentro.txt", "hola");
    let uno = archivo(&fuera, "uno.md", "uno");
    let dos = archivo(&fuera, "dos.txt", "dos");

    let a = analizar(&sesion, &[], &[texto(&dentro), texto(&uno), texto(&dos), texto(&carpeta)]);

    assert_eq!(
        a.vista,
        vec![
            Adjunto { ruta: texto(&dentro), nombre: "dentro.txt".into(), dir: false, protegida: false },
            Adjunto { ruta: texto(&uno), nombre: "uno.md".into(), dir: false, protegida: false },
            Adjunto { ruta: texto(&dos), nombre: "dos.txt".into(), dir: false, protegida: false },
            Adjunto { ruta: texto(&carpeta), nombre: "carpeta-fuera".into(), dir: true, protegida: false },
        ]
    );
    // Dentro de la sesión ya lo ve el agente: no se comparte nada.
    // Los dos archivos de `fuera` comparten una sola carpeta; la carpeta de fuera se comparte a sí misma.
    assert_eq!(a.dirs.len(), 2, "carpetas compartidas: {:?}", a.dirs);
    assert!(a.dirs.contains(&fuera), "falta la carpeta de los dos archivos: {:?}", a.dirs);
    assert!(a.dirs.contains(&carpeta), "falta la carpeta suelta: {:?}", a.dirs);

    limpiar(&raiz);
}

#[test]
fn orq_y_datos_son_protegidas_y_no_aportan_carpetas() {
    let raiz = temp("protegidas");
    let sesion = sub(&raiz, "sesion");
    let orq = sub(&raiz, "orq");
    let datos = sub(&raiz, "datos");
    let orq_memoria = sub(&orq, "memoria");
    let vecino = sub(&raiz, "orq2");

    let en_orq = archivo(&orq, "raiz.txt", "x");
    let anidado = archivo(&orq_memoria, "anidado.txt", "x");
    let en_datos = archivo(&datos, "cache.json", "x");
    let al_lado = archivo(&vecino, "suelto.txt", "x");
    let con_puntos = orq_memoria.join("..").join("raiz.txt");
    let datos_puntos = datos.join("..").join("datos").join("cache.json");

    let mut rutas = vec![texto(&en_orq), texto(&anidado), texto(&en_datos), texto(&con_puntos), texto(&datos_puntos)];
    #[cfg(windows)]
    {
        // Windows no distingue mayúsculas: la misma ruta escrita en mayúsculas sigue siendo Lince.
        let _ = archivo(&orq, "mayus.txt", "x");
        rutas.push(format!("{}\\MAYUS.TXT", texto(&orq).to_uppercase()));
        rutas.push(format!("{}\\CACHE.JSON", texto(&datos).to_uppercase()));
    }

    let a = analizar(&sesion, &[orq.clone(), datos.clone()], &rutas);

    assert_eq!(a.vista.len(), rutas.len());
    for (i, chip) in a.vista.iter().enumerate() {
        assert!(chip.protegida, "«{}» cae dentro de Lince y debe venir protegida", rutas[i]);
    }
    assert!(a.dirs.is_empty(), "una ruta protegida no comparte carpetas: {:?}", a.dirs);

    // Una carpeta vecina con nombre parecido no es `orq`: se compara por componentes, no por texto.
    let b = analizar(&sesion, &[orq, datos], &[texto(&al_lado)]);
    assert!(!b.vista[0].protegida, "«{}» no está dentro de Lince", texto(&al_lado));
    assert_eq!(b.dirs, vec![vecino.clone()]);

    limpiar(&raiz);
}

#[test]
fn rutas_inexistentes_o_vacias_se_ignoran() {
    let raiz = temp("invalidas");
    let sesion = sub(&raiz, "sesion");
    let real = archivo(&sesion, "real.txt", "x");
    let fantasma = raiz.join("no-existe").join("nada.txt");

    let a = analizar(&sesion, &[], &[String::new(), "   ".into(), texto(&fantasma), texto(&real)]);

    assert_eq!(a.vista.len(), 1, "solo la ruta que existe deja chip: {:?}", a.vista);
    assert_eq!(a.vista[0].ruta, texto(&real));
    assert!(!a.vista[0].protegida);
    assert!(a.dirs.is_empty(), "está dentro de la sesión: {:?}", a.dirs);

    limpiar(&raiz);
}

#[test]
fn mas_de_veinte_rutas_solo_dejan_veinte() {
    let raiz = temp("tope");
    let sesion = sub(&raiz, "sesion");
    let mut rutas = vec![];
    let mut carpetas = vec![];
    for i in 0..25 {
        let d = sub(&raiz, &format!("d{i:02}"));
        let p = archivo(&d, &format!("a{i:02}.txt"), "x");
        rutas.push(texto(&p));
        carpetas.push(d);
    }

    let a = analizar(&sesion, &[], &rutas);

    assert_eq!(a.vista.len(), 20);
    let nombres: Vec<String> = a.vista.iter().map(|c| c.nombre.clone()).collect();
    let esperados: Vec<String> = (0..MAX_RUTAS).map(|i| format!("a{i:02}.txt")).collect();
    assert_eq!(nombres, esperados, "se toman las primeras 20 rutas, en orden");
    assert_eq!(a.vista.len(), MAX_RUTAS);
    for r in &rutas[MAX_RUTAS..] {
        assert!(a.vista.iter().all(|c| &c.ruta != r), "«{r}» sobra");
    }
    assert_eq!(a.dirs.len(), MAX_RUTAS, "solo las 20 primeras aportan su carpeta: {:?}", a.dirs);
    for d in &carpetas[..MAX_RUTAS] {
        assert!(a.dirs.contains(d), "falta {:?}", d);
    }

    limpiar(&raiz);
}

// ---------- guion_soltar ----------

#[cfg(windows)]
#[test]
fn guion_soltar_lleva_fase_shift_y_rutas() {
    let raiz = temp("guion");
    let nota = archivo(&raiz, "nota.md", "hola");
    let carpeta = sub(&raiz, "carpeta");
    let rutas = vec![nota.clone(), carpeta.clone()];

    let guion = guion_soltar("suelta", &rutas, false);

    assert!(guion.starts_with("window.__soltar?.("), "{guion}");
    assert!(guion.ends_with(')'), "{guion}");
    let v = leer(&guion);
    assert_eq!(v["fase"], json!("suelta"));
    assert_eq!(v["shift"], json!(false));
    let rs = v["rutas"].as_array().expect("`rutas` es un arreglo");
    assert_eq!(rs.len(), 2);
    assert_eq!(rs[0]["ruta"], json!(texto(&nota)));
    assert_eq!(rs[0]["nombre"], json!("nota.md"));
    assert_eq!(rs[0]["dir"], json!(false));
    assert_eq!(rs[1]["ruta"], json!(texto(&carpeta)));
    assert_eq!(rs[1]["nombre"], json!("carpeta"));
    assert_eq!(rs[1]["dir"], json!(true));

    limpiar(&raiz);
}

#[cfg(windows)]
#[test]
fn guion_soltar_escapa_comillas_barra_y_cierre_de_script() {
    let raro = PathBuf::from("C:\\carpeta \"doblada\"\\</script>\\archivo\u{2028}raro.md");

    let guion = guion_soltar("suelta", std::slice::from_ref(&raro), false);

    assert!(guion.starts_with("window.__soltar?.("), "{guion}");
    assert!(guion.ends_with(')'), "{guion}");
    let v = leer(&guion);
    let r = &v["rutas"][0];
    assert_eq!(r["ruta"], json!(raro.to_string_lossy()), "la ruta vuelve igual: {r}");
    assert_eq!(r["ruta"].as_str().unwrap(), raro.to_string_lossy());
    assert_eq!(r["nombre"], json!("archivo\u{2028}raro.md"));
    assert_eq!(r["dir"], json!(false));
}

#[cfg(windows)]
#[test]
fn guion_soltar_solo_lee_contenido_con_shift_y_texto_pequeno() {
    let raiz = temp("contenido");
    let md = archivo(&raiz, "nota.md", "# Título\n\nhola\n");
    let txt = archivo(&raiz, "LEEME.TXT", "texto");
    let pdf = archivo(&raiz, "doc.pdf", "%PDF-1.4");
    let grande = archivo(&raiz, "grande.md", &"a".repeat(200 * 1024 + 1));
    // Una carpeta llamada .md no es un archivo de texto: no se lee.
    let carpeta = sub(&raiz, "carpeta.md");

    let con_shift = leer(&guion_soltar("suelta", &[md.clone(), txt.clone()], true));
    assert_eq!(con_shift["rutas"][0]["contenido"], json!("# Título\n\nhola\n"), "un .md pequeño va con su texto");
    assert_eq!(con_shift["rutas"][1]["contenido"], json!("texto"), "un .txt pequeño también");

    let sin_shift = leer(&guion_soltar("suelta", std::slice::from_ref(&md), false));
    assert!(sin_shift["rutas"][0].get("contenido").is_none(), "sin Shift no se lee nada");

    let otros = leer(&guion_soltar("suelta", &[pdf, grande, carpeta], true));
    for (i, motivo) in ["un .pdf", "un .md de más de 200 KB", "una carpeta"].iter().enumerate() {
        assert!(otros["rutas"][i].get("contenido").is_none(), "no debe traer contenido: {motivo}");
    }

    limpiar(&raiz);
}

#[cfg(windows)]
#[test]
fn guion_soltar_entra_y_sale_no_leen_contenido() {
    let raiz = temp("fases");
    let md = archivo(&raiz, "nota.md", "hola");

    for fase in ["entra", "sale"] {
        let v = leer(&guion_soltar(fase, std::slice::from_ref(&md), true));
        assert_eq!(v["fase"], json!(fase));
        assert_eq!(v["shift"], json!(true));
        assert!(v["rutas"][0].get("contenido").is_none(), "«{fase}» no lee el archivo");
    }

    limpiar(&raiz);
}
