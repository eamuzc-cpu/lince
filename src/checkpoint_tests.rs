//! Pruebas de `checkpoint`: fotos en `refs/lince/…` sin tocar la rama, el índice ni HEAD del usuario.
//! Las de integración usan un repo git de verdad en una carpeta temporal única y la borran al terminar.
use super::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

// -------------------- utilidades --------------------

/// Carpeta temporal única por prueba: `temp_dir()` + pid + contador + nanosegundos.
fn unica(nombre: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-ck-{nombre}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// El repo de la prueba y, aparte, la carpeta `tmp` de los índices (fuera del repo).
struct Entorno {
    repo: PathBuf,
    tmp: PathBuf,
}

impl Drop for Entorno {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.repo);
        let _ = std::fs::remove_dir_all(&self.tmp);
    }
}

/// git de verdad, síncrono y sin esperas: devuelve la salida o el error de stderr.
fn g_intento(dir: &Path, args: &[&str]) -> Result<String, String> {
    let salida = Command::new("git")
        .args(["-c", "core.quotepath=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|e| format!("no se pudo ejecutar git {args:?}: {e}"))?;
    if !salida.status.success() {
        return Err(String::from_utf8_lossy(&salida.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&salida.stdout).into_owned())
}

/// Como `g_intento`, pero un fallo de git es un fallo de la prueba.
fn g(dir: &Path, args: &[&str]) -> String {
    g_intento(dir, args).unwrap_or_else(|e| panic!("git {args:?} falló en {dir:?}: {e}"))
}

/// Repo recién creado, sin ningún commit, con la configuración mínima de las pruebas.
fn entorno_vacio(nombre: &str) -> Entorno {
    let e = Entorno { repo: unica(&format!("{nombre}-repo")), tmp: unica(&format!("{nombre}-tmp")) };
    g(&e.repo, &["init", "-q"]);
    g(&e.repo, &["config", "user.name", "Lince Pruebas"]);
    g(&e.repo, &["config", "user.email", "pruebas@lince.local"]);
    // Sin conversión de fin de línea: los conteos de `--numstat` deben ser los del texto escrito.
    g(&e.repo, &["config", "core.autocrlf", "false"]);
    e
}

/// Repo con un commit inicial que ya contiene `archivos`.
fn entorno(nombre: &str, archivos: &[(&str, &str)]) -> Entorno {
    let e = entorno_vacio(nombre);
    for (ruta, texto) in archivos {
        escribir(&e.repo, ruta, texto);
    }
    g(&e.repo, &["add", "-A"]);
    g(&e.repo, &["commit", "-q", "-m", "inicio"]);
    e
}

fn escribir(dir: &Path, ruta: &str, texto: &str) {
    let p = dir.join(ruta);
    if let Some(padre) = p.parent() {
        std::fs::create_dir_all(padre).unwrap();
    }
    std::fs::write(&p, texto).unwrap_or_else(|e| panic!("no se pudo escribir {p:?}: {e}"));
}

fn leer(dir: &Path, ruta: &str) -> String {
    let p = dir.join(ruta);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("no se pudo leer {p:?}: {e}"))
}

fn existe(dir: &Path, ruta: &str) -> bool {
    dir.join(ruta).exists()
}

/// Solo lo que está preparado (primera columna de `status --porcelain`, sin los `??`).
fn preparado(dir: &Path) -> Vec<String> {
    let salida = g(dir, &["status", "--porcelain", "-z"]);
    let mut v: Vec<String> = salida
        .split('\0')
        .filter(|p| p.len() > 2)
        .filter(|p| {
            let b = p.as_bytes();
            b[0] != b' ' && b[0] != b'?'
        })
        .map(|p| p.to_string())
        .collect();
    v.sort();
    v
}

/// Fila comparable de un cambio: ruta, estado y conteos de líneas.
type Fila = (String, String, u64, u64);

fn fila(ruta: &str, estado: &str, mas: u64, menos: u64) -> Fila {
    (ruta.to_string(), estado.to_string(), mas, menos)
}

/// Los cambios ordenados por ruta, para no depender del orden en que git los devuelva.
fn resumen(v: &[Archivo]) -> Vec<Fila> {
    let mut r: Vec<Fila> = v.iter().map(|a| (a.ruta.clone(), a.estado.clone(), a.mas, a.menos)).collect();
    r.sort();
    r
}

fn rutas(v: &[Archivo]) -> Vec<String> {
    let mut r: Vec<String> = v.iter().map(|a| a.ruta.clone()).collect();
    r.sort();
    r
}

// -------------------- unir y sobrantes (puros) --------------------

#[test]
fn unir_mezcla_estados_con_numeros_y_cuenta_los_binarios_en_cero() {
    let estados = "M\x00a.txt\x00A\x00b.txt\x00D\x00c.txt\x00M\x00bin.dat\x00";
    let numeros = "3\t1\ta.txt\x000\t2\tc.txt\x00-\t-\tbin.dat\x00";
    assert_eq!(
        unir(estados, numeros),
        vec![
            Archivo { estado: "M".into(), ruta: "a.txt".into(), mas: 3, menos: 1 },
            // Sin entrada en `--numstat`: cuenta 0.
            Archivo { estado: "A".into(), ruta: "b.txt".into(), mas: 0, menos: 0 },
            Archivo { estado: "D".into(), ruta: "c.txt".into(), mas: 0, menos: 2 },
            // Un binario trae `-` en las dos columnas: cuenta 0.
            Archivo { estado: "M".into(), ruta: "bin.dat".into(), mas: 0, menos: 0 },
        ]
    );

    let binario = unir("M\x00bin.dat\x00", "-\t-\tbin.dat\x00");
    assert_eq!((binario[0].mas, binario[0].menos), (0, 0), "un binario cuenta 0");
    assert_eq!(binario[0].estado, "M");
}

#[test]
fn unir_con_entrada_vacia_da_vector_vacio() {
    assert!(unir("", "").is_empty());
    assert!(unir("", "3\t1\ta.txt\x00").is_empty(), "sin estados no hay archivos");
    let solo_estado = unir("M\x00x.txt\x00", "");
    assert_eq!(solo_estado.len(), 1, "sin números el archivo queda con 0/0");
    assert_eq!((solo_estado[0].mas, solo_estado[0].menos), (0, 0));

    // Entradas incompletas o basura: se ignoran sin pánico.
    assert!(unir("\x00", "\x00").len() <= 1, "un NUL suelto no entra en pánico");
    assert!(unir("M", "x").is_empty());
}

#[test]
fn sobrantes_devuelve_los_mas_viejos_con_orden_numerico() {
    // 10 va después de 9: ordenar como texto devolvería otra cosa.
    assert_eq!(sobrantes(vec![10, 9, 100, 2], 2), vec![2, 9]);
    assert_eq!(sobrantes(vec![9, 10], 1), vec![9], "con tope 1 sobra el más chico");

    // Con menos que el tope no sobra nada.
    assert_eq!(sobrantes(vec![5, 3], 50), Vec::<u64>::new());
    assert_eq!(sobrantes(vec![1, 2, 3], 3), Vec::<u64>::new());
    assert_eq!(sobrantes(vec![], 0), Vec::<u64>::new());

    // El tope real de la sesión: 52 checkpoints dejan fuera los dos primeros.
    let cincuenta_y_dos: Vec<u64> = (1..=52u64).rev().collect();
    assert_eq!(sobrantes(cincuenta_y_dos, 50), vec![1, 2]);
}

// -------------------- integración con git --------------------

#[tokio::test]
async fn abrir_y_cerrar_reportan_m_a_d_sin_tocar_head_indice_ni_rama() {
    let e = entorno("abrir-cerrar", &[("m.txt", "uno\n"), ("d.txt", "se va\n"), ("s.txt", "base\n")]);
    // Un cambio del usuario ya preparado antes de la orden, en un archivo que la orden no toca.
    escribir(&e.repo, "s.txt", "preparado\n");
    g(&e.repo, &["add", "--", "s.txt"]);

    let head_antes = g(&e.repo, &["rev-parse", "HEAD"]);
    let rama_antes = g(&e.repo, &["rev-parse", "--abbrev-ref", "HEAD"]);
    let preparado_antes = preparado(&e.repo);
    assert_eq!(preparado_antes.len(), 1, "hay un cambio preparado de partida");

    let n = abrir(&e.repo, &e.tmp, "ses", "haz algo").await.unwrap();
    assert_eq!(n, 1, "el primer checkpoint de la sesión es el 1");

    // La «orden»: modifica, crea y borra.
    escribir(&e.repo, "m.txt", "uno\ndos\n");
    escribir(&e.repo, "nuevo.txt", "nuevo\n");
    std::fs::remove_file(e.repo.join("d.txt")).unwrap();

    let v = cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();
    assert_eq!(
        resumen(&v),
        vec![fila("d.txt", "D", 0, 1), fila("m.txt", "M", 1, 0), fila("nuevo.txt", "A", 1, 0)],
        "M, A y D con sus conteos"
    );

    // Ni HEAD, ni rama, ni lo preparado cambian.
    assert_eq!(g(&e.repo, &["rev-parse", "HEAD"]), head_antes, "HEAD no se mueve");
    assert_eq!(g(&e.repo, &["rev-parse", "--abbrev-ref", "HEAD"]), rama_antes, "la rama no cambia");
    assert_eq!(preparado(&e.repo), preparado_antes, "el índice del usuario queda igual");
    assert_eq!(g(&e.repo, &["diff", "--cached", "--name-status"]).trim(), "M\ts.txt");

    // El checkpoint quedó guardado en su ref, con el texto normalizado.
    let l = listar(&e.repo, "ses").await;
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].n, 1);
    assert_eq!(l[0].texto, "haz algo");
    assert!(l[0].ts > 0, "con fecha");
    let despues = refs_de("ses", n).1;
    assert!(g_intento(&e.repo, &["rev-parse", "-q", "--verify", despues.as_str()]).is_ok(), "existe la ref «después»");
}

#[tokio::test]
async fn un_cambio_preparado_sigue_preparado_tras_abrir_cerrar_y_restaurar() {
    let e = entorno("preparado", &[("s.txt", "base\n"), ("m.txt", "uno\n")]);
    escribir(&e.repo, "s.txt", "preparado\n");
    g(&e.repo, &["add", "--", "s.txt"]);
    let antes = preparado(&e.repo);
    assert_eq!(antes, vec!["M  s.txt".to_string()]);

    let n = abrir(&e.repo, &e.tmp, "ses", "orden").await.unwrap();
    escribir(&e.repo, "m.txt", "dos\n");
    let v = cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();
    assert_eq!(resumen(&v), vec![fila("m.txt", "M", 1, 1)]);

    let r = restaurar(&e.repo, &e.tmp, "ses", n, true).await.unwrap();
    assert_eq!((r.restaurados, r.borrados), (1, 0));
    assert_eq!(leer(&e.repo, "m.txt"), "uno\n");
    assert_eq!(preparado(&e.repo), antes, "restaurar trabaja en el árbol, no en el índice");
    assert_eq!(leer(&e.repo, "s.txt"), "preparado\n", "el contenido preparado sigue ahí");
}

#[tokio::test]
async fn restaurar_solo_la_orden_devuelve_modificado_creado_y_borrado() {
    let e = entorno("restaurar-orden", &[("m.txt", "uno\n"), ("d.txt", "dos\n")]);
    // Un archivo del usuario, sin seguimiento, que ya existía antes de la orden.
    escribir(&e.repo, "nota.txt", "del usuario\n");

    let n = abrir(&e.repo, &e.tmp, "ses", "orden").await.unwrap();
    escribir(&e.repo, "m.txt", "uno\ncambiado\n");
    escribir(&e.repo, "nuevo.txt", "creado\n");
    std::fs::remove_file(e.repo.join("d.txt")).unwrap();
    let v = cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();
    assert_eq!(v.len(), 3);

    let r = restaurar(&e.repo, &e.tmp, "ses", n, true).await.unwrap();
    assert_eq!((r.restaurados, r.borrados), (2, 1));
    assert!(r.avisos.is_empty(), "sin avisos: {:?}", r.avisos);
    assert_eq!(leer(&e.repo, "m.txt"), "uno\n", "el modificado vuelve");
    assert!(!existe(&e.repo, "nuevo.txt"), "el nuevo se borra");
    assert_eq!(leer(&e.repo, "d.txt"), "dos\n", "el borrado reaparece");
    assert_eq!(leer(&e.repo, "nota.txt"), "del usuario\n", "lo que ya existía y nadie tocó sigue intacto");
}

#[tokio::test]
async fn lince_y_lo_ignorado_no_aparecen_en_cambios_ni_se_restauran() {
    let e = entorno("ignorados", &[("a.txt", "uno\n"), (".gitignore", "*.log\n")]);
    escribir(&e.repo, ".lince/estado.json", "{\"n\":0}\n");
    escribir(&e.repo, "basura.log", "log 1\n");

    let n = abrir(&e.repo, &e.tmp, "ses", "orden").await.unwrap();
    escribir(&e.repo, "a.txt", "dos\n");
    escribir(&e.repo, ".lince/estado.json", "{\"n\":1}\n");
    escribir(&e.repo, "basura.log", "log 2\n");

    let v = cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();
    assert_eq!(resumen(&v), vec![fila("a.txt", "M", 1, 1)], "solo el archivo versionado");
    assert_eq!(rutas(&v), vec!["a.txt".to_string()]);

    // La foto tampoco los guarda.
    let antes = refs_de("ses", n).0;
    let arbol = g(&e.repo, &["ls-tree", "-r", "--name-only", antes.as_str()]);
    assert!(arbol.contains("a.txt"), "el árbol del checkpoint tiene lo versionado: {arbol}");
    assert!(!arbol.contains(".lince"), ".lince/ queda fuera: {arbol}");
    assert!(!arbol.contains("basura.log"), "lo ignorado queda fuera: {arbol}");

    let r = restaurar(&e.repo, &e.tmp, "ses", n, true).await.unwrap();
    assert_eq!((r.restaurados, r.borrados), (1, 0));
    assert_eq!(leer(&e.repo, "a.txt"), "uno\n");
    assert_eq!(leer(&e.repo, ".lince/estado.json"), "{\"n\":1}\n", ".lince/ no se toca");
    assert_eq!(leer(&e.repo, "basura.log"), "log 2\n", "lo ignorado no se toca");
}

#[tokio::test]
async fn cerrar_sin_cambios_descarta_el_checkpoint() {
    let e = entorno("sin-cambios", &[("a.txt", "uno\n")]);
    let n = abrir(&e.repo, &e.tmp, "ses", "nada").await.unwrap();
    assert_eq!(listar(&e.repo, "ses").await.len(), 1);

    let v = cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();
    assert!(v.is_empty(), "sin cambios no hay archivos: {v:?}");
    assert!(listar(&e.repo, "ses").await.is_empty(), "y el checkpoint no se lista");

    // Tampoco queda la ref «después» ni se puede deshacer ese checkpoint.
    let despues = refs_de("ses", n).1;
    assert!(g_intento(&e.repo, &["rev-parse", "-q", "--verify", despues.as_str()]).is_err());
    let err = plan(&e.repo, &e.tmp, "ses", n, false).await.unwrap_err();
    assert!(err.contains("ya no existe"), "error esperado, vino: {err}");
}

#[tokio::test]
async fn plan_marca_los_posteriores_y_restaurar_guarda_un_checkpoint_de_seguridad() {
    let e = entorno("posteriores", &[("a.txt", "uno\n"), ("b.txt", "b1\n")]);
    let n = abrir(&e.repo, &e.tmp, "ses", "orden").await.unwrap();
    escribir(&e.repo, "a.txt", "dos\n");
    let v = cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();
    assert_eq!(resumen(&v), vec![fila("a.txt", "M", 1, 1)]);

    // Después de la orden: a.txt vuelve a cambiar y b.txt también (pero b.txt no lo tocó la orden).
    escribir(&e.repo, "a.txt", "tres\n");
    escribir(&e.repo, "b.txt", "b2\n");

    let p = plan(&e.repo, &e.tmp, "ses", n, true).await.unwrap();
    assert_eq!(resumen(&p.archivos), vec![fila("a.txt", "M", 1, 1)], "solo lo que tocó la orden");
    assert_eq!(p.posteriores, vec!["a.txt".to_string()], "a.txt cambió otra vez después");

    let antes = listar(&e.repo, "ses").await.len();
    let r = restaurar(&e.repo, &e.tmp, "ses", n, true).await.unwrap();
    assert_eq!(r.restaurados, 1);
    assert_eq!(leer(&e.repo, "a.txt"), "uno\n");
    assert_eq!(leer(&e.repo, "b.txt"), "b2\n", "fuera de la orden: «deshacer» no lo toca");

    let l = listar(&e.repo, "ses").await;
    assert_eq!(l.len(), antes + 1, "restaurar deja un checkpoint de seguridad");
    assert_eq!(l.last().unwrap().n, n + 1, "y es el siguiente número");
    assert!(l.last().unwrap().texto.contains("antes de restaurar"));
}

#[tokio::test]
async fn restaurar_hasta_aqui_revierte_tambien_lo_posterior() {
    let e = entorno("hasta-aqui", &[("a.txt", "uno\n"), ("b.txt", "b1\n")]);
    let n = abrir(&e.repo, &e.tmp, "ses", "orden").await.unwrap();
    escribir(&e.repo, "a.txt", "dos\n");
    let _ = cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();

    // Cambios de después de la orden, incluido un archivo nuevo.
    escribir(&e.repo, "a.txt", "tres\n");
    escribir(&e.repo, "b.txt", "b2\n");
    escribir(&e.repo, "tarde.txt", "después\n");

    let p = plan(&e.repo, &e.tmp, "ses", n, false).await.unwrap();
    assert_eq!(
        resumen(&p.archivos),
        vec![fila("a.txt", "M", 1, 1), fila("b.txt", "M", 1, 1), fila("tarde.txt", "A", 1, 0)],
        "«Restaurar hasta aquí» ve todo lo cambiado desde el checkpoint"
    );
    assert!(p.posteriores.is_empty(), "sin solo_orden no hay posteriores");

    let r = restaurar(&e.repo, &e.tmp, "ses", n, false).await.unwrap();
    assert_eq!((r.restaurados, r.borrados), (2, 1));
    assert_eq!(leer(&e.repo, "a.txt"), "uno\n");
    assert_eq!(leer(&e.repo, "b.txt"), "b1\n");
    assert!(!existe(&e.repo, "tarde.txt"), "el archivo creado después también se borra");
}

#[tokio::test]
async fn si_la_orden_cambio_gitignore_no_borra_los_nuevos_y_avisa() {
    let e = entorno("gitignore", &[(".gitignore", "*.log\n"), ("a.txt", "uno\n")]);
    // Existía antes de la orden, pero ignorado: nadie lo sigue.
    escribir(&e.repo, "notas.log", "del usuario\n");

    let n = abrir(&e.repo, &e.tmp, "ses", "orden").await.unwrap();
    // La orden deja de ignorar los .log y además crea un archivo.
    escribir(&e.repo, ".gitignore", "");
    escribir(&e.repo, "nuevo.txt", "creado\n");

    let v = cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();
    assert_eq!(
        resumen(&v),
        vec![fila(".gitignore", "M", 0, 1), fila("notas.log", "A", 1, 0), fila("nuevo.txt", "A", 1, 0)],
        "sin el .gitignore, notas.log pasa a verse como nuevo"
    );

    let r = restaurar(&e.repo, &e.tmp, "ses", n, true).await.unwrap();
    assert_eq!(r.restaurados, 1, "solo se restaura el .gitignore");
    assert_eq!(r.borrados, 0, "con un .gitignore tocado no se borra ningún «nuevo»");
    assert_eq!(r.avisos.len(), 2, "un aviso por cada «A»: {:?}", r.avisos);
    assert!(r.avisos.iter().all(|a| a.contains(".gitignore")), "los avisos lo explican: {:?}", r.avisos);

    assert!(existe(&e.repo, "notas.log"), "un archivo del usuario que ya existía no se borra");
    assert_eq!(leer(&e.repo, "notas.log"), "del usuario\n");
    assert!(existe(&e.repo, "nuevo.txt"), "se avisa en vez de borrar");
    assert_eq!(leer(&e.repo, ".gitignore"), "*.log\n", "el .gitignore vuelve a como estaba");
}

#[tokio::test]
async fn en_un_repo_sin_commits_abrir_y_cerrar_funcionan() {
    let e = entorno_vacio("sin-commits");
    assert!(g_intento(&e.repo, &["rev-parse", "-q", "--verify", "HEAD"]).is_err(), "no hay HEAD");

    let n = abrir(&e.repo, &e.tmp, "ses", "primera orden").await.unwrap();
    assert_eq!(n, 1);
    escribir(&e.repo, "a.txt", "hola\n");
    let v = cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();
    assert_eq!(resumen(&v), vec![fila("a.txt", "A", 1, 0)]);
    assert_eq!(listar(&e.repo, "ses").await.len(), 1);

    // Sigue sin commit en la rama del usuario: el checkpoint no creó ninguno.
    assert!(g_intento(&e.repo, &["rev-parse", "-q", "--verify", "HEAD"]).is_err(), "HEAD sigue vacío");
    assert!(refs_de("ses", n).0.contains("refs/lince/checkpoints/ses/1"));
}

#[tokio::test]
async fn una_subcarpeta_solo_ve_sus_cambios_y_con_rutas_relativas() {
    let e = entorno("subcarpeta", &[("raiz.txt", "r1\n"), ("sub/a.txt", "a1\n"), ("sub/b.txt", "b1\n")]);
    let carpeta = e.repo.join("sub");

    let n = abrir(&carpeta, &e.tmp, "ses", "orden en sub").await.unwrap();
    escribir(&carpeta, "a.txt", "a2\n");
    escribir(&e.repo, "raiz.txt", "r2\n"); // fuera de la carpeta de la sesión

    let v = cerrar(&carpeta, &e.tmp, "ses", n).await.unwrap();
    assert_eq!(resumen(&v), vec![fila("a.txt", "M", 1, 1)], "no ve lo de fuera ni repite el prefijo");
    assert!(!rutas(&v).iter().any(|r| r.contains("raiz") || r.contains("sub/")), "rutas relativas a la carpeta: {:?}", rutas(&v));

    let r = restaurar(&carpeta, &e.tmp, "ses", n, true).await.unwrap();
    assert_eq!(r.restaurados, 1);
    assert_eq!(leer(&carpeta, "a.txt"), "a1\n", "restaura dentro de la subcarpeta");
    assert_eq!(leer(&e.repo, "raiz.txt"), "r2\n", "lo de fuera de la carpeta no se toca");
}

#[tokio::test]
async fn abrir_numera_correlativo_y_listar_los_ordena() {
    let e = entorno("numeros", &[("a.txt", "inicio\n")]);
    let mut ns = vec![];
    for (i, texto) in ["primera", "segunda  orden", "tercera"].iter().enumerate() {
        let n = abrir(&e.repo, &e.tmp, "ses", texto).await.unwrap();
        escribir(&e.repo, "a.txt", &format!("cambio {i}\n"));
        let v = cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();
        assert!(!v.is_empty(), "cada orden deja cambios");
        ns.push(n);
    }
    assert_eq!(ns, vec![1, 2, 3], "los números van en orden");

    let l = listar(&e.repo, "ses").await;
    assert_eq!(l.iter().map(|p| p.n).collect::<Vec<_>>(), vec![1, 2, 3], "listar ordena por número");
    assert_eq!(l[1].texto, "segunda orden", "el texto se normaliza a una línea");
    assert!(l.iter().all(|p| p.ts > 0));

    // Otra sesión no ve los checkpoints ajenos.
    assert!(listar(&e.repo, "otra").await.is_empty());
}

#[tokio::test]
async fn plan_avisa_si_el_checkpoint_no_existe_o_si_la_orden_no_termino() {
    let e = entorno("plan-errores", &[("a.txt", "uno\n")]);

    let err = plan(&e.repo, &e.tmp, "ses", 7, false).await.unwrap_err();
    assert!(err.contains("ya no existe"), "error esperado, vino: {err}");

    let n = abrir(&e.repo, &e.tmp, "ses", "sin cerrar").await.unwrap();
    escribir(&e.repo, "a.txt", "dos\n");
    let err = plan(&e.repo, &e.tmp, "ses", n, true).await.unwrap_err();
    assert!(err.contains("no terminó"), "«deshacer» necesita la foto de después: {err}");

    // «Restaurar hasta aquí» no la necesita.
    let p = plan(&e.repo, &e.tmp, "ses", n, false).await.unwrap();
    assert_eq!(resumen(&p.archivos), vec![fila("a.txt", "M", 1, 1)]);
}

#[tokio::test]
async fn restaurar_sin_nada_que_deshacer_devuelve_ceros_y_no_guarda_checkpoint() {
    let e = entorno("restaurar-vacio", &[("a.txt", "uno\n")]);
    let n = abrir(&e.repo, &e.tmp, "ses", "orden").await.unwrap();
    escribir(&e.repo, "a.txt", "dos\n");
    let _ = cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();

    let r = restaurar(&e.repo, &e.tmp, "ses", n, true).await.unwrap();
    assert_eq!((r.restaurados, r.borrados), (1, 0));
    assert_eq!(leer(&e.repo, "a.txt"), "uno\n");
    let con_seguridad = listar(&e.repo, "ses").await.len();

    // Ya no hay nada que deshacer: ni toca nada ni suma otro checkpoint.
    let r = restaurar(&e.repo, &e.tmp, "ses", n, true).await.unwrap();
    assert_eq!((r.restaurados, r.borrados), (0, 0));
    assert!(r.avisos.is_empty());
    assert_eq!(listar(&e.repo, "ses").await.len(), con_seguridad);
}

#[tokio::test]
async fn diff_texto_muestra_el_cambio_y_puede_limitarse_a_un_archivo() {
    let e = entorno("diff-texto", &[("a.txt", "uno\n"), ("b.txt", "b1\n")]);
    let n = abrir(&e.repo, &e.tmp, "ses", "orden").await.unwrap();
    escribir(&e.repo, "a.txt", "uno\ndos\n");
    escribir(&e.repo, "b.txt", "b2\n");
    let _ = cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();

    let (antes, despues) = refs_de("ses", n);
    let completo = diff_texto(&e.repo, &antes, &despues, false, None).await.unwrap();
    assert!(completo.contains("+dos"), "el diff trae la línea nueva: {completo}");
    assert!(completo.contains("a.txt") && completo.contains("b.txt"));

    let solo_uno = diff_texto(&e.repo, &antes, &despues, false, Some("a.txt")).await.unwrap();
    assert!(solo_uno.contains("+dos"), "a.txt sí: {solo_uno}");
    assert!(!solo_uno.contains("b.txt"), "y nada de b.txt: {solo_uno}");

    let stat = diff_texto(&e.repo, &antes, &despues, true, None).await.unwrap();
    assert!(stat.contains("2 files changed") || stat.contains("2 archivos"), "modo --stat: {stat}");
}

#[tokio::test]
async fn es_repo_solo_dentro_de_un_repo() {
    let e = entorno("es-repo", &[("a.txt", "uno\n")]);
    assert!(es_repo(&e.repo).await, "un repo con commit lo es");

    let suelto = e.tmp.join("suelto");
    std::fs::create_dir_all(&suelto).unwrap();
    assert!(!es_repo(&suelto).await, "una carpeta suelta no");

    let e_vacio = entorno_vacio("es-repo-vacio");
    assert!(es_repo(&e_vacio.repo).await, "un repo recién creado también (sin commits)");
    assert!(!es_repo(&e.repo.join("no-existe")).await, "una ruta que no existe no");
}

// -------------------- fin de línea al restaurar --------------------

#[test]
fn igualar_fin_de_linea_sigue_al_archivo_actual() {
    assert_eq!(igualar_fin_de_linea(b"a\r\nb\r\n", b"x\n"), Some(b"a\nb\n".to_vec()), "estaba en LF");
    assert_eq!(igualar_fin_de_linea(b"a\nb\n", b"x\r\n"), Some(b"a\r\nb\r\n".to_vec()), "estaba en CRLF");
    assert_eq!(igualar_fin_de_linea(b"a\n", b"x\n"), None, "ya coincide");
    assert_eq!(igualar_fin_de_linea(b"a\r\n", b"x\r\ny\n"), None, "mezclado: no se toca");
    assert_eq!(igualar_fin_de_linea(b"a\r\n\0", b"x\n"), None, "binario: no se toca");
}

#[tokio::test]
async fn restaurar_con_autocrlf_conserva_el_lf_del_usuario() {
    let e = entorno("crlf", &[("a.txt", "uno\ndos\n")]);
    g(&e.repo, &["config", "core.autocrlf", "true"]);
    let n = abrir(&e.repo, &e.tmp, "ses", "orden").await.unwrap();
    escribir(&e.repo, "a.txt", "uno\ndos\ntres\n");
    cerrar(&e.repo, &e.tmp, "ses", n).await.unwrap();
    restaurar(&e.repo, &e.tmp, "ses", n, true).await.unwrap();
    assert_eq!(leer(&e.repo, "a.txt"), "uno\ndos\n");
}


#[tokio::test]
async fn sin_seguir_pesados_o_binarios_no_entran_y_deshacer_no_los_destruye() {
    let e = entorno_vacio("pesados");
    std::fs::write(e.repo.join("base.txt"), "base\n").unwrap();
    std::fs::write(e.repo.join("render.mp4"), b"video").unwrap();
    std::fs::write(e.repo.join("datos.raro"), b"a\0b").unwrap();
    std::fs::write(e.repo.join("grande.log"), "x".repeat(1_100_000)).unwrap();
    let antes = foto(&e.repo, &e.tmp, "antes").await.unwrap();
    let en_foto = g(&e.repo, &["ls-tree", "-r", "--name-only", &antes]);
    assert_eq!(en_foto.trim(), "base.txt", "solo texto liviano");

    // El grande se achica y el binario pasa a texto: ahora sí entran, pero no son «nuevos».
    std::fs::write(e.repo.join("grande.log"), "poco\n").unwrap();
    std::fs::write(e.repo.join("datos.raro"), "texto\n").unwrap();
    std::fs::write(e.repo.join("nuevo.txt"), "del agente\n").unwrap();
    let despues = foto(&e.repo, &e.tmp, "después").await.unwrap();
    let v = cambios(&e.repo, &antes, &despues).await.unwrap();
    assert_eq!(v.iter().map(|a| a.ruta.as_str()).collect::<Vec<_>>(), ["nuevo.txt"]);
    devolver(&e.repo, &antes, &v).await.unwrap();
    assert!(e.repo.join("grande.log").exists() && e.repo.join("datos.raro").exists() && e.repo.join("render.mp4").exists());
    assert!(!e.repo.join("nuevo.txt").exists());

    // Al revés: uno que estaba y creció hasta quedar fuera no cuenta como borrado (no se le pisa con la versión vieja).
    std::fs::write(e.repo.join("crece.txt"), "corto\n").unwrap();
    let a = foto(&e.repo, &e.tmp, "a").await.unwrap();
    std::fs::write(e.repo.join("crece.txt"), "y".repeat(1_100_000)).unwrap();
    let b = foto(&e.repo, &e.tmp, "b").await.unwrap();
    assert!(cambios(&e.repo, &a, &b).await.unwrap().is_empty());
}

#[tokio::test]
async fn miles_de_medios_sin_seguir_no_frenan_la_foto() {
    let e = entorno_vacio("miles");
    for i in 0..3500 {
        std::fs::write(e.repo.join(format!("cuadro-{i}.png")), b"p").unwrap();
    }
    std::fs::write(e.repo.join("guion.md"), "# guion\n").unwrap();
    let h = foto(&e.repo, &e.tmp, "con miles").await.unwrap();
    assert_eq!(g(&e.repo, &["ls-tree", "-r", "--name-only", &h]).trim(), "guion.md");
}