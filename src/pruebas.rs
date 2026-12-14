//! Ejecutor de tests integrado: detectar el comando del proyecto, correrlo y resumir su salida.
use crate::{
    Estado,
    agente::{limpiar_ansi, por_lineas, recortar},
    permisos,
    sesiones::Sesion,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::Path,
    process::Stdio,
    sync::{Arc, Mutex, PoisonError, atomic::Ordering},
    time::{Duration, Instant},
};
use tokio::process::Command;

const PLAZO: Duration = Duration::from_secs(600);
const MAX_DIRECTOR: usize = 3000;
const MAX_FALLOS: usize = 30;
const MAX_SALIDA: usize = 2_000_000;

// ---------- detección ----------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Comando {
    pub comando: Vec<String>,
    pub fuente: &'static str,
}

#[derive(Deserialize)]
struct Proyecto {
    tests: Option<String>,
}

/// Parte un comando en palabras; `"con espacios"` es una sola (p. ej. `cargo test --manifest-path "Mi Proyecto/Cargo.toml"`).
fn partir(c: &str) -> Vec<String> {
    let (mut out, mut actual, mut comillas, mut hay) = (vec![], String::new(), false, false);
    for ch in c.chars() {
        match ch {
            '"' => {
                comillas = !comillas;
                hay = true;
            }
            c if c.is_whitespace() && !comillas => {
                if hay || !actual.is_empty() {
                    out.push(std::mem::take(&mut actual));
                }
                hay = false;
            }
            c => actual.push(c),
        }
    }
    if hay || !actual.is_empty() {
        out.push(actual);
    }
    out
}

/// ¿Hay archivos de prueba? En la raíz, uno con `ext_raiz` (p. ej. `.test.mjs`); en `sub` (test/, tests/), cualquiera con `ext_sub`.
fn tiene_archivo_de_prueba(carpeta: &Path, ext_raiz: &[&str], sub: &[&str], ext_sub: &[&str]) -> bool {
    let coincide = |d: &Path, ext: &[&str]| {
        std::fs::read_dir(d).into_iter().flatten().flatten().any(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            e.path().is_file() && ext.iter().any(|x| n.ends_with(x))
        })
    };
    coincide(carpeta, ext_raiz) || sub.iter().any(|s| carpeta.join(s).is_dir() && coincide(&carpeta.join(s), ext_sub))
}

/// `.lince/proyecto.toml` (`tests = "..."`) manda; si no, se deduce de los archivos del proyecto: cargo, npm (con un script `test`
/// de verdad), pytest (con `uv` si hay `uv.lock`), `node --test` (archivos `*.test.js|mjs|cjs`) y go.
pub fn detectar(carpeta: &Path) -> Option<Comando> {
    let de = |c: &str, fuente| Some(Comando { comando: partir(c), fuente }).filter(|c| !c.comando.is_empty());
    let leer = |r: &str| std::fs::read_to_string(carpeta.join(r)).ok();
    if let Some(t) = leer(".lince/proyecto.toml").and_then(|t| toml::from_str::<Proyecto>(&t).ok()).and_then(|p| p.tests) {
        return de(&t, ".lince/proyecto.toml");
    }
    if carpeta.join("Cargo.toml").is_file() {
        return de("cargo test", "Cargo.toml");
    }
    let paquete = leer("package.json").and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok());
    // El `npm init` deja «echo "Error: no test specified" && exit 1»: eso no es un test.
    if paquete.as_ref().and_then(|v| v["scripts"]["test"].as_str()).is_some_and(|s| !s.contains("no test specified")) {
        return de("npm test", "package.json");
    }
    let uv = carpeta.join("uv.lock").is_file();
    let pytest = |fuente| if uv { de("uv run pytest -q", "uv") } else { de("pytest -q", fuente) };
    if carpeta.join("pytest.ini").is_file() || carpeta.join("pyproject.toml").is_file() {
        return pytest("pytest");
    }
    if carpeta.join("conftest.py").is_file() || tiene_archivo_de_prueba(carpeta, &["_test.py"], &["tests", "test"], &[".py"]) {
        return pytest("pytest");
    }
    if tiene_archivo_de_prueba(carpeta, &[".test.js", ".test.mjs", ".test.cjs"], &["test", "tests"], &[".js", ".mjs", ".cjs"]) {
        return de("node --test", "node --test");
    }
    if carpeta.join("go.mod").is_file() {
        return de("go test ./...", "go.mod");
    }
    None
}

/// Si no se detectó nada: hasta 4 comandos para proponer, buscando en las subcarpetas directas (p. ej. un proyecto dentro de la
/// carpeta de la sesión). Cada uno lleva la ruta de la subcarpeta (entre comillas si tiene espacios).
pub fn sugerencias(carpeta: &Path) -> Vec<String> {
    let mut subs: Vec<_> = std::fs::read_dir(carpeta).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).collect();
    subs.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
    let mut out = vec![];
    for e in subs {
        let nombre = e.file_name().to_string_lossy().into_owned();
        if nombre.starts_with('.') || matches!(nombre.as_str(), "node_modules" | "target" | "venv" | "dist" | "build" | "__pycache__") {
            continue;
        }
        let Some(c) = detectar(&e.path()).filter(|c| c.fuente != ".lince/proyecto.toml") else { continue };
        let q = if nombre.contains(char::is_whitespace) { format!("\"{nombre}\"") } else { nombre.clone() };
        let manifiesto = if nombre.contains(char::is_whitespace) { format!("\"{nombre}/Cargo.toml\"") } else { format!("{nombre}/Cargo.toml") };
        out.push(match c.fuente {
            "Cargo.toml" => format!("cargo test --manifest-path {manifiesto}"),
            "package.json" => format!("npm test --prefix {q}"),
            "pytest" => format!("pytest -q {q}"),
            "uv" => format!("uv run pytest -q {q}"),
            "node --test" => format!("node --test {q}"),
            _ => format!("go test ./{nombre}/..."),
        });
        if out.len() == 4 {
            break;
        }
    }
    out
}

/// Guarda `tests = "<comando>"` en `<carpeta>/.lince/proyecto.toml` conservando lo demás que hubiera. Devuelve el comando guardado.
pub fn guardar_comando(carpeta: &Path, comando: &str) -> Result<String, String> {
    let c = comando.trim();
    if c.is_empty() || c.chars().count() > 300 || c.chars().any(char::is_control) {
        return Err("el comando está vacío, es demasiado largo o tiene saltos de línea".into());
    }
    let ruta = carpeta.join(".lince").join("proyecto.toml");
    let mut d: toml_edit::DocumentMut = std::fs::read_to_string(&ruta).unwrap_or_default().parse().map_err(|e| format!("{} no es un TOML válido: {e}", ruta.display()))?;
    d["tests"] = toml_edit::value(c);
    std::fs::create_dir_all(ruta.parent().unwrap_or(carpeta)).map_err(|e| e.to_string())?;
    std::fs::write(&ruta, d.to_string()).map_err(|e| format!("no se pudo guardar {}: {e}", ruta.display()))?;
    Ok(c.to_string())
}
// ---------- resumen de la salida ----------

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Fallo {
    pub nombre: String,
    pub archivo: Option<String>,
    pub linea: Option<u32>,
    pub mensaje: String,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Resumen {
    pub pasan: u32,
    pub fallan: u32,
    pub total: u32,
    pub fallos: Vec<Fallo>,
}

/// `src/a.rs:10:5` (con o sin paréntesis o dos puntos al final) -> (`src/a.rs`, 10).
fn ubicacion(palabra: &str) -> Option<(String, u32)> {
    let p = palabra.trim_matches(['(', ')', ',', ';']).trim_end_matches(':');
    // La letra de unidad (`C:`) no cuenta como separador.
    let desde = if p.as_bytes().get(1) == Some(&b':') { 2 } else { 0 };
    let i = desde + p[desde..].find(':')?;
    let (archivo, resto) = (&p[..i], &p[i + 1..]);
    let linea = resto.split(':').next()?.parse().ok()?;
    Path::new(archivo).extension().is_some().then(|| (archivo.to_string(), linea))
}

fn buscar_ubicacion<'a>(mut lineas: impl Iterator<Item = &'a str>) -> Option<(String, u32)> {
    lineas.find_map(|l| l.split_whitespace().find_map(ubicacion))
}

/// El número que precede a `etiqueta` en una línea tipo `3 passed; 1 failed` o `1 failed | 2 passed (3)`.
fn cuenta(linea: &str, etiqueta: &str) -> u32 {
    let pal: Vec<&str> = linea.split(|c: char| c.is_whitespace() || matches!(c, ';' | ',' | '|' | '(' | ')' | '=')).filter(|s| !s.is_empty()).collect();
    pal.windows(2).find(|w| w[1] == etiqueta).and_then(|w| w[0].parse().ok()).unwrap_or(0)
}

fn poner(r: &mut Resumen, nombre: &str, ubic: Option<(String, u32)>, mensaje: &str) {
    if r.fallos.len() < MAX_FALLOS {
        let (archivo, linea) = ubic.map_or((None, None), |(a, l)| (Some(a), Some(l)));
        r.fallos.push(Fallo { nombre: nombre.trim().to_string(), archivo, linea, mensaje: recortar(mensaje.trim(), 300) });
    }
}

fn de_cargo(l: &[&str]) -> Option<Resumen> {
    let mut r = Resumen::default();
    let mut hubo = false;
    for x in l.iter().filter(|x| x.starts_with("test result:")) {
        hubo = true;
        r.pasan += cuenta(x, "passed");
        r.fallan += cuenta(x, "failed");
    }
    for (i, x) in l.iter().enumerate() {
        let Some(nombre) = x.strip_prefix("---- ").and_then(|s| s.strip_suffix(" stdout ----")) else { continue };
        let bloque: Vec<&str> = l[i + 1..].iter().take_while(|s| !s.starts_with("---- ") && !s.starts_with("test result:") && **s != "failures:").copied().collect();
        let panico = bloque.iter().position(|s| s.contains("panicked at "));
        let ubic = panico.and_then(|p| buscar_ubicacion(std::iter::once(bloque[p])));
        let mensaje = bloque
            .iter()
            .skip(panico.map_or(0, |p| p + 1))
            .take_while(|s| !s.starts_with("note:"))
            .filter(|s| !s.trim().is_empty())
            .take(4)
            .map(|s| s.trim())
            .collect::<Vec<_>>()
            .join(" · ");
        poner(&mut r, nombre, ubic, &mensaje);
    }
    r.total = r.pasan + r.fallan;
    hubo.then_some(r)
}

/// Errores de compilación de rustc: `error[E…]: msg` seguido de `--> archivo:línea:columna`.
fn de_rustc(l: &[&str]) -> Vec<Fallo> {
    let mut r = Resumen::default();
    for (i, x) in l.iter().enumerate() {
        if !(x.starts_with("error[") || x.starts_with("error:")) {
            continue;
        }
        let ubic = l[i + 1..].iter().take(3).find_map(|s| s.trim_start().strip_prefix("--> ")).and_then(ubicacion);
        if ubic.is_some() {
            poner(&mut r, "compilación", ubic, x);
        }
    }
    r.fallos
}

/// Jest (`● suite › nombre`, `Tests: …`) y Vitest (`FAIL archivo > nombre`, `Tests  …`).
fn de_js(l: &[&str]) -> Option<Resumen> {
    let totales = l.iter().rev().map(|x| x.trim()).find(|x| (x.starts_with("Tests:") || x.starts_with("Tests ")) && (x.contains(" passed") || x.contains(" failed")))?;
    let mut r = Resumen { pasan: cuenta(totales, "passed"), fallan: cuenta(totales, "failed"), ..Resumen::default() };
    r.total = r.pasan + r.fallan;
    for (i, x) in l.iter().enumerate() {
        let t = x.trim();
        let Some(nombre) = t.strip_prefix("● ").or_else(|| t.strip_prefix("FAIL ").filter(|s| s.contains(" > "))) else { continue };
        let resto = &l[i + 1..];
        let fin = resto.iter().position(|s| s.trim().starts_with("● ") || s.trim().starts_with("FAIL ")).unwrap_or(resto.len());
        let bloque = &resto[..fin.min(40)];
        let mensaje = bloque.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).take(3).collect::<Vec<_>>().join(" · ");
        let ubic = buscar_ubicacion(bloque.iter().copied().filter(|s| !s.contains("node_modules")));
        if !r.fallos.iter().any(|f| f.nombre == nombre.trim()) {
            poner(&mut r, nombre, ubic, &mensaje);
        }
    }
    Some(r)
}

fn de_pytest(l: &[&str]) -> Option<Resumen> {
    // Última línea: «1 failed, 2 passed in 0.02s» (a veces rodeada de «=»).
    let totales = l.iter().rev().find(|x| x.contains(" in ") && (x.contains(" passed") || x.contains(" failed") || x.contains(" error")))?;
    let mut r = Resumen { pasan: cuenta(totales, "passed"), fallan: cuenta(totales, "failed") + cuenta(totales, "error") + cuenta(totales, "errors"), ..Resumen::default() };
    r.total = r.pasan + r.fallan;
    for x in l {
        let Some(resto) = x.strip_prefix("FAILED ").or_else(|| x.strip_prefix("ERROR ")) else { continue };
        let (id, mensaje) = resto.split_once(" - ").unwrap_or((resto, ""));
        let (archivo, nombre) = id.split_once("::").unwrap_or((id, id));
        // La línea sale del pie del traceback: `archivo:N: Excepción`.
        let prefijo = format!("{archivo}:");
        let linea = l.iter().filter_map(|s| s.strip_prefix(&prefijo)).filter_map(|s| s.split(':').next()?.parse().ok()).next_back();
        if r.fallos.len() < MAX_FALLOS {
            r.fallos.push(Fallo { nombre: nombre.to_string(), archivo: Some(archivo.to_string()), linea, mensaje: recortar(mensaje.trim(), 300) });
        }
    }
    Some(r)
}

/// Si no se reconoce el formato: las líneas que suenan a fallo.
fn generico(l: &[&str], ok: bool) -> Resumen {
    let mut r = Resumen::default();
    if !ok {
        for x in l.iter().filter(|x| x.contains("FAIL") || x.to_lowercase().contains("error")).take(MAX_FALLOS) {
            poner(&mut r, "salida", buscar_ubicacion(std::iter::once(*x)), x);
        }
        if r.fallos.is_empty() {
            let cola: Vec<&str> = l.iter().rev().filter(|x| !x.trim().is_empty()).take(5).copied().collect();
            poner(&mut r, "salida", None, &cola.into_iter().rev().collect::<Vec<_>>().join(" · "));
        }
    }
    r
}

/// `ok`: el comando terminó con código 0.
pub fn resumir(salida: &str, ok: bool) -> Resumen {
    let l: Vec<&str> = salida.lines().collect();
    let mut r = de_cargo(&l).or_else(|| de_js(&l)).or_else(|| de_pytest(&l)).unwrap_or_default();
    if !ok && r.fallos.is_empty() {
        let compila = de_rustc(&l);
        r.fallos = if compila.is_empty() { generico(&l, ok).fallos } else { compila };
    }
    r
}

/// Lo que ve el director: conteo y solo los fallos.
pub fn texto_director(r: &Resumen, ok: bool, motivo: &str) -> String {
    let mut s = format!("{}: {} pasan, {} fallan, {} en total.", if ok { "TESTS OK" } else { "TESTS FALLIDOS" }, r.pasan, r.fallan, r.total);
    if !motivo.is_empty() {
        s.push_str(&format!(" {motivo}"));
    }
    for f in &r.fallos {
        let donde = match (&f.archivo, f.linea) {
            (Some(a), Some(l)) => format!(" [{a}:{l}]"),
            (Some(a), None) => format!(" [{a}]"),
            _ => String::new(),
        };
        s.push_str(&format!("\n- {}{donde}: {}", f.nombre, f.mensaje));
    }
    recortar(&s, MAX_DIRECTOR - 1)
}

/// Avance de `cargo test`: `running N tests` suma al total; `test x ... ok` cuenta uno hecho.
pub fn avance(linea: &str) -> (u32, u32) {
    if let Some(n) = linea.strip_prefix("running ").and_then(|s| s.split_whitespace().next()).and_then(|n| n.parse().ok()) {
        return (n, 0);
    }
    let hecho = linea.starts_with("test ") && !linea.starts_with("test result:") && linea.contains(" ... ");
    (0, u32::from(hecho))
}

/// ¿Es la línea de un test de `cargo test` que falló? (`test a::b ... FAILED`). Otros ejecutores no la traen: ahí no hay conteo.
pub fn es_fallo(linea: &str) -> bool {
    linea.starts_with("test ") && linea.ends_with(" ... FAILED")
}

// ---------- ejecución ----------

/// Si se cancela el turno del director, la tarjeta no puede quedarse «corriendo».
struct Cortada(Option<(Arc<Sesion>, u64)>);
impl Drop for Cortada {
    fn drop(&mut self) {
        if let Some((ses, n)) = self.0.take() {
            ses.bus.emitir(json!({"t":"tests_fin","run":n,"ok":false,"motivo":"cancelado","resumen":Resumen::default()}));
        }
    }
}

/// El comando pendiente de aprobación (clave y pregunta para la UI), o `None` si ya se aprobó.
pub fn pendiente(est: &Estado, ses: &Sesion, c: &Comando) -> Option<(String, Value)> {
    // Un sistema que trabaja en una copia usa la aprobación que diste a la carpeta real.
    let aprobada_en = ses.sistema.get().and_then(|v| v.carpeta_real()).unwrap_or_else(|| ses.carpeta.clone());
    let clave = permisos::clave_comando_en(&aprobada_en, &ses.carpeta, &c.comando);
    if permisos::aprobado(&est.orq, &clave) {
        return None;
    }
    let pregunta = json!({"clave": clave, "comando": c.comando.join(" "), "carpeta": ses.carpeta.to_string_lossy(),
        "scripts": permisos::detalle_scripts(&ses.carpeta, &c.comando)});
    Some((clave, pregunta))
}

/// Corre el comando (ya aprobado), emite los eventos `tests*` y guarda la salida completa en la memoria episódica.
/// Devuelve el resumen para el director; `None` si ya hay otra corrida en la sesión.
pub async fn correr(ses: &Arc<Sesion>, c: &Comando, tarea: &str, pide: &str) -> Option<String> {
    let _unica = ses.tests.try_lock().ok()?;
    let n = ses.orden_n.fetch_add(1, Ordering::Relaxed) + 1;
    let linea_comando = c.comando.join(" ");
    ses.bus.emitir(json!({"t":"tests","run":n,"comando":linea_comando,"pide":pide}));
    let mut cortada = Cortada(Some((ses.clone(), n)));
    let inicio = Instant::now();
    let (ok, motivo, salida) = ejecutar(ses, c, n).await;
    cortada.0 = None;
    let resumen = resumir(&salida, ok);
    let archivo = ses.memoria.guardar_tarea(tarea, &format!("tests-{n}.log"), &salida).await.ok().map(|p| p.display().to_string());
    let texto = texto_director(&resumen, ok, &motivo);
    ses.bus.emitir(json!({"t":"tests_fin","run":n,"ok":ok,"motivo":motivo,"resumen":resumen,"archivo":archivo,"ms":inicio.elapsed().as_millis() as u64}));
    Some(texto)
}

/// (¿código 0?, motivo si no terminó, salida completa).
async fn ejecutar(ses: &Sesion, c: &Comando, n: u64) -> (bool, String, String) {
    let Some((programa, args)) = c.comando.split_first() else { return (false, "comando vacío".into(), String::new()) };
    let mut cmd = Command::new(crate::robustez::resolver_programa(programa));
    crate::agente::sin_llaves(&mut cmd);
    cmd.args(args)
        .current_dir(&ses.carpeta)
        .env("CI", "true") // vitest y jest sin modo «watch»
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0); // grupo propio: `matar_arbol` mata el grupo entero
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let mut hijo = match cmd.spawn() {
        Ok(h) => h,
        Err(e) => return (false, format!("no se pudo lanzar «{programa}»: {e}"), String::new()),
    };
    let mut arbol = crate::dev::Arbol(hijo.id());
    let _registro = crate::sistema::registrar(hijo.id(), &ses.id, "tests");
    let (Some(out), Some(err)) = (hijo.stdout.take(), hijo.stderr.take()) else { return (false, "sin salida".into(), String::new()) };
    let todo = Mutex::new((String::new(), 0u32, 0u32, Instant::now(), 0u32));
    let anotar = |l: String| {
        let l = limpiar_ansi(&l);
        let (total, hecho) = avance(&l);
        let mut g = todo.lock().unwrap_or_else(PoisonError::into_inner);
        if g.0.len() < MAX_SALIDA {
            g.0.push_str(&l);
            g.0.push('\n');
        }
        g.1 += total;
        g.2 += hecho;
        g.4 += u32::from(es_fallo(&l));
        if g.3.elapsed() > Duration::from_millis(300) {
            g.3 = Instant::now();
            ses.bus.emitir(json!({"t":"tests_avance","run":n,"hechos":g.2,"total":g.1,"fallan":g.4,"linea":recortar(&l, 160)}));
        }
    };
    let leer = async {
        tokio::join!(por_lineas(out, &anotar), por_lineas(err, &anotar));
        hijo.wait().await
    };
    let (ok, motivo) = tokio::select! {
        r = tokio::time::timeout(PLAZO, leer) => match r {
            Ok(Ok(s)) => {
                arbol.0 = None;
                (s.success(), String::new())
            }
            Ok(Err(e)) => (false, format!("error esperando al proceso: {e}")),
            Err(_) => (false, format!("timeout: más de {} s", PLAZO.as_secs())),
        },
        () = ses.tests_cancelar.notified() => (false, "cancelado".into()),
    };
    drop(arbol);
    let salida = std::mem::take(&mut todo.lock().unwrap_or_else(PoisonError::into_inner).0);
    (ok, motivo, salida)
}

#[cfg(test)]
#[path = "pruebas_tests.rs"]
mod tests;
