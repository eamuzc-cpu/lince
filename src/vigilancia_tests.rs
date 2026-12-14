//! Pruebas de `vigilancia`: qué agentes se verifican, qué rutas están prohibidas, el aviso al usuario y la
//! reversión de `checkpoint::devolver` sobre un repo git temporal.
use super::*;
use crate::config::Config;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

/// Un `AgenteCfg` real, parseado de un lince.toml en memoria (así se prueba también el serde de `formato`).
fn agente(solo_lectura: bool, formato: &str) -> AgenteCfg {
    let texto = format!(
        r#"
[director]
id = "director"
nombre = "Director"
comando = ["claude"]

[[agentes]]
id = "ayudante"
nombre = "Ayudante"
comando = ["ayudante"]
solo_lectura = {solo_lectura}
formato = "{formato}"
"#
    );
    Config::desde_texto(&texto).expect("el lince.toml de prueba es válido").agentes.into_iter().next().expect("hay un agente")
}

// -------------------- verificable --------------------

#[test]
fn verificable_solo_con_solo_lectura_y_formato_generico() {
    assert!(verificable(&agente(true, "texto")), "solo lectura con una CLI sin garantías: hay que verificar");
    assert!(!verificable(&agente(false, "texto")), "si puede escribir, no se verifica");
    assert!(!verificable(&agente(true, "claude-stream")), "a Claude lo frena su propia CLI");
    assert!(!verificable(&agente(false, "claude-stream")));
}

// -------------------- prohibida --------------------

#[test]
fn prohibida_compara_por_componentes_y_sin_mayusculas() {
    let orq = PathBuf::from(r"C:\orq");
    let protegidas = vec![orq.clone()];

    assert!(prohibida(Path::new(r"C:\orq"), &protegidas), "la carpeta protegida misma");
    assert!(prohibida(Path::new(r"C:\orq\sub\archivo.txt"), &protegidas), "dentro");
    assert!(prohibida(Path::new(r"c:\ORQ\Sub"), &protegidas), "Windows no distingue mayúsculas");
    assert!(prohibida(Path::new("C:/orq/sub"), &protegidas), "con barras normales");

    assert!(!prohibida(Path::new(r"C:\orq-otro"), &protegidas), "un prefijo de nombre no es subcarpeta");
    assert!(!prohibida(Path::new(r"C:\orq2\archivo.txt"), &protegidas), "orq2 no es orq");
    assert!(!prohibida(Path::new(r"C:\otra\archivo.txt"), &protegidas), "fuera");
    assert!(!prohibida(Path::new(r"C:\"), &protegidas), "un ancestro no está dentro");
}

#[test]
fn prohibida_alcanza_lo_de_adentro_con_rutas_de_linux() {
    let protegidas = [PathBuf::from("/data/Lince")];
    assert!(prohibida(Path::new("/data/Lince/memoria/lince.db"), &protegidas));
    assert!(!prohibida(Path::new("/data/Lince-otro/x"), &protegidas) && !prohibida(Path::new("/trabajo/x"), &protegidas));
}

#[test]
fn prohibida_sirve_con_varias_carpetas_protegidas() {
    let protegidas = vec![PathBuf::from(r"C:\orq"), PathBuf::from(r"D:\Datos\Lince")];

    assert!(prohibida(Path::new(r"D:\Datos\Lince\a"), &protegidas), "la segunda también cuenta");
    assert!(prohibida(Path::new("D:/datos/lince/a"), &protegidas), "y sin distinguir mayúsculas ni barras");
    assert!(!prohibida(Path::new(r"D:\Datos\Otra"), &protegidas), "una vecina no");
    assert!(!prohibida(Path::new(r"C:\otra"), &protegidas), "y fuera de todas no");
}

// -------------------- aviso --------------------

#[test]
fn aviso_cuenta_lista_hasta_diez_y_resume_el_resto() {
    let dos = vec!["a.txt".to_string(), "b.txt".to_string()];
    let t = aviso("Ana", &dos);
    assert!(t.contains("revirtió 2 archivo(s)"), "{t}");
    assert!(t.contains("a.txt") && t.contains("b.txt"), "lista las rutas: {t}");
    assert!(!t.contains("más"), "sin sobrantes no agrega «y N más»: {t}");

    let doce: Vec<String> = (1..=12).map(|i| format!("f{i}.txt")).collect();
    let t = aviso("Ana", &doce);
    assert!(t.contains("12 archivo(s)"), "cuenta todos: {t}");
    for i in 1..=10 {
        assert!(t.contains(&format!("f{i}.txt")), "falta f{i}.txt en la lista: {t}");
    }
    assert!(!t.contains("f11.txt") && !t.contains("f12.txt"), "solo se listan diez: {t}");
    assert!(t.contains("y 2 más"), "y resume los que sobran: {t}");
}

// -------------------- devolver de checkpoint --------------------

/// Carpeta temporal única por prueba.
fn unica(nombre: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-vig-{nombre}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// git de verdad; un fallo es un fallo de la prueba.
fn git(dir: &Path, args: &[&str]) {
    let salida = Command::new("git")
        .args(["-c", "core.quotepath=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("no se pudo ejecutar git {args:?}: {e}"));
    assert!(salida.status.success(), "git {args:?} falló: {}", String::from_utf8_lossy(&salida.stderr));
}

#[tokio::test]
async fn devolver_restaura_el_modificado_y_borra_el_nuevo() {
    let repo = unica("devolver-repo");
    let tmp = unica("devolver-tmp");
    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.name", "Lince Pruebas"]);
    git(&repo, &["config", "user.email", "pruebas@lince.local"]);
    // Sin conversión de fin de línea: el texto que se escribe es el que se lee.
    git(&repo, &["config", "core.autocrlf", "false"]);
    std::fs::write(repo.join("a.txt"), "uno\n").unwrap();
    std::fs::write(repo.join("b.txt"), "b1\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "inicio"]);

    // La foto «antes»: el estado al que hay que volver.
    let origen = checkpoint::foto(&repo, &tmp, "antes").await.unwrap();

    // Lo que hizo el agente: modifica uno y crea otro.
    std::fs::write(repo.join("a.txt"), "uno\ndos\n").unwrap();
    std::fs::write(repo.join("nuevo.txt"), "creado\n").unwrap();
    let ahora = checkpoint::foto(&repo, &tmp, "después").await.unwrap();

    let cambios = checkpoint::cambios(&repo, &origen, &ahora).await.unwrap();
    let mut rutas: Vec<&str> = cambios.iter().map(|a| a.ruta.as_str()).collect();
    rutas.sort_unstable();
    assert_eq!(rutas, vec!["a.txt", "nuevo.txt"], "un modificado y un nuevo: {cambios:?}");

    let r = checkpoint::devolver(&repo, &origen, &cambios).await.unwrap();
    assert_eq!((r.restaurados, r.borrados), (1, 1), "uno vuelve y uno se borra: {:?}", r.avisos);
    assert!(r.avisos.is_empty(), "sin avisos: {:?}", r.avisos);
    assert_eq!(std::fs::read_to_string(repo.join("a.txt")).unwrap(), "uno\n", "el modificado vuelve a como estaba");
    assert!(!repo.join("nuevo.txt").exists(), "el nuevo se borra");
    assert_eq!(std::fs::read_to_string(repo.join("b.txt")).unwrap(), "b1\n", "lo que nadie tocó sigue igual");

    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn el_aviso_de_reversion_dice_los_archivos_la_copia_y_como_recuperar() {
    let r = Revertido { rutas: vec!["a.css".into(), "b.png".into()], copias: vec![(PathBuf::from("C:/trabajo"), "refs/lince/revertido/s1/123".into())], ajenas: vec![] };
    let t = r.aviso("mecánico");
    assert!(t.contains("2 archivo(s)") && t.contains("a.css, b.png") && t.contains("mecánico"), "{t}");
    assert!(t.contains("refs/lince/revertido/s1/123") && t.contains("git -C") && t.contains("checkout"), "copia exacta y cómo recuperar: {t}");
    assert!(Revertido::default().is_empty() && !r.is_empty());
}
#[test]
fn lo_que_toca_el_usuario_no_se_revierte_y_cubre_lo_de_adentro() {
    let p = std::path::Path::new(r"C:\Proyecto-Marca-Test\Docs");
    assert!(!es_del_usuario(&p.join("a.md")));
    marcar_del_usuario(p);
    assert!(es_del_usuario(&p.join("a.md")) && es_del_usuario(std::path::Path::new(r"c:/proyecto-marca-test/docs")));
    assert!(!es_del_usuario(std::path::Path::new(r"C:\Proyecto-Marca-Test\Docs2\b.md")), "no confunde prefijos");
}
