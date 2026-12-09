//! Checkpoints git: foto del árbol de trabajo en `refs/lince/…` sin tocar la rama, el índice ni HEAD del usuario.
//! `checkpoints/<sesión>/<n>` es el estado ANTES de la orden y `despues/<sesión>/<n>` el estado al terminar.
use crate::{fs, git::git_env};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const TOPE: usize = 50;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Archivo {
    /// "A" (no existía), "M" o "D" (ya no existe).
    pub estado: String,
    /// Relativa a la carpeta de la sesión, con `/`.
    pub ruta: String,
    pub mas: u64,
    pub menos: u64,
}

#[derive(Debug, Serialize)]
pub struct Punto {
    pub n: u64,
    pub ts: u64,
    pub texto: String,
}

/// Qué haría «Deshacer» o «Restaurar hasta aquí».
#[derive(Debug, Serialize)]
pub struct Plan {
    /// Respecto del checkpoint: "A" se borra; "M" y "D" vuelven a como estaban.
    pub archivos: Vec<Archivo>,
    /// Rutas que volvieron a cambiar después de la orden (deshacer se lleva también esos cambios).
    pub posteriores: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Restaurado {
    pub restaurados: usize,
    pub borrados: usize,
    pub avisos: Vec<String>,
}

async fn git(carpeta: &Path, args: &[&str]) -> Result<String, String> {
    git_env(carpeta, args, &[], 60).await
}

pub async fn es_repo(carpeta: &Path) -> bool {
    git(carpeta, &["rev-parse", "--is-inside-work-tree"]).await.is_ok_and(|s| s.trim() == "true")
}

fn referencia(clase: &str, sesion: &str, n: u64) -> String {
    format!("refs/lince/{clase}/{sesion}/{n}")
}

/// Borra el índice temporal pase lo que pase.
struct Temporal(PathBuf);
impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Medios y binarios: sin seguir no entran en la foto (en una carpeta de producción son miles y varios GB).
pub(crate) const BINARIOS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "psd", "mp4", "mov", "mkv", "webm", "avi", "wav", "mp3", "flac", "ogg",
    "m4a", "aac", "zip", "7z", "rar", "gz", "tar", "exe", "dll", "bin", "safetensors", "ckpt", "gguf", "pt", "pth", "onnx", "iso",
    "apk", "jar", "class", "o", "obj", "pdb", "lib", "so", "pdf", "ttf", "otf", "woff", "woff2", "blend", "fbx", "glb", "pyc",
];
const MAX_SIN_SEGUIR: u64 = 1024 * 1024;
pub(crate) const MAX_ARCHIVOS: usize = 10_000;
/// En el cuerpo del commit: lo que quedó fuera por tamaño o contenido (puede cambiar entre dos fotos).
const MARCA_FUERA: &str = "lince-fuera:";

/// Commit suelto con lo rastreado y el texto sin seguir de hasta 1 MB (respeta `.gitignore`, sin `.lince/`).
/// `tmp` guarda el índice temporal.
pub async fn foto(carpeta: &Path, tmp: &Path, mensaje: &str) -> Result<String, String> {
    foto_con(carpeta, tmp, mensaje, false).await
}

/// Con todo, binarios incluidos: para vigilar la carpeta de Lince.
pub async fn foto_completa(carpeta: &Path, tmp: &Path, mensaje: &str) -> Result<String, String> {
    foto_con(carpeta, tmp, mensaje, true).await
}

/// De los sin seguir: (los de texto que entran, los que quedan fuera por tamaño o por traer bytes nulos).
fn clasificar(carpeta: &Path, lista: &str) -> (Vec<String>, Vec<String>) {
    let (mut dentro, mut fuera) = (vec![], vec![]);
    for ruta in lista.split('\0').filter(|r| !r.is_empty() && !r.ends_with('/')) {
        let p = carpeta.join(ruta);
        if p.extension().and_then(|e| e.to_str()).is_some_and(|e| BINARIOS.iter().any(|b| e.eq_ignore_ascii_case(b))) {
            continue;
        }
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        let binario = || {
            let mut b = Vec::new();
            std::fs::File::open(&p).is_ok_and(|f| std::io::Read::read_to_end(&mut std::io::Read::take(f, 8000), &mut b).is_ok()) && b.contains(&0)
        };
        if m.len() > MAX_SIN_SEGUIR || binario() { fuera.push(ruta.to_string()) } else { dentro.push(ruta.to_string()) }
    }
    (dentro, fuera)
}

/// Cuántos archivos de texto sin seguir tendría que meter la foto (para avisar antes de lanzar).
pub async fn contar(carpeta: &Path) -> Result<usize, String> {
    let sueltos = git_env(carpeta, &["ls-files", "-o", "--exclude-standard", "-z", "--", "."], &[], 120).await?;
    let raiz = carpeta.to_path_buf();
    tokio::task::spawn_blocking(move || clasificar(&raiz, &sueltos).0.len()).await.map_err(|e| e.to_string())
}

async fn foto_con(carpeta: &Path, tmp: &Path, mensaje: &str, todo: bool) -> Result<String, String> {
    static N: AtomicU64 = AtomicU64::new(0);
    std::fs::create_dir_all(tmp).map_err(|e| e.to_string())?;
    let indice = Temporal(tmp.join(format!("idx-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))));
    // Partir del índice real conserva su caché de `stat`: no hay que volver a leer lo que no cambió.
    let real = carpeta.join(git(carpeta, &["rev-parse", "--git-path", "index"]).await?.trim());
    if real.is_file() {
        std::fs::copy(&real, &indice.0).map_err(|e| format!("no se pudo copiar el índice: {e}"))?;
    }
    let ruta = indice.0.to_string_lossy().into_owned();
    let env = [("GIT_INDEX_FILE", ruta.as_str())];
    let mut cuerpo = mensaje.to_string();
    let lento = |e: String| if e.starts_with("git tardó") { format!("la foto de la carpeta no terminó ({e}): es muy grande; agrega lo pesado a .gitignore") } else { e };
    if todo {
        git_env(carpeta, &["add", "-A", "--", "."], &env, 120).await.map_err(lento)?;
    } else {
        // Sin nada rastreado bajo la carpeta git se queja del «.»: no hay nada que actualizar.
        if let Err(e) = git_env(carpeta, &["add", "-u", "--", "."], &env, 120).await
            && !e.contains("did not match")
        {
            return Err(lento(e));
        }
        let sueltos = git_env(carpeta, &["ls-files", "-o", "--exclude-standard", "-z", "--", "."], &env, 120).await.map_err(lento)?;
        let raiz = carpeta.to_path_buf();
        let (dentro, fuera) = tokio::task::spawn_blocking(move || clasificar(&raiz, &sueltos)).await.map_err(|e| e.to_string())?;
        if dentro.len() > MAX_ARCHIVOS {
            return Err(format!("hay {} archivos de texto sin seguir en esta carpeta (tope {MAX_ARCHIVOS}): agrega a .gitignore lo que no sea trabajo tuyo", dentro.len()));
        }
        if !dentro.is_empty() {
            let lista = Temporal(indice.0.with_extension("lista"));
            std::fs::write(&lista.0, dentro.join("\0")).map_err(|e| e.to_string())?;
            let de = format!("--pathspec-from-file={}", lista.0.display());
            git_env(carpeta, &["--literal-pathspecs", "add", &de, "--pathspec-file-nul"], &env, 120).await.map_err(lento)?;
        }
        if !fuera.is_empty() {
            cuerpo = format!("{mensaje}\n\n{MARCA_FUERA}\n{}", fuera.join("\n"));
        }
    }
    git_env(carpeta, &["rm", "--cached", "-r", "-q", "--ignore-unmatch", "--", ".lince"], &env, 60).await?;
    let arbol = git_env(carpeta, &["write-tree"], &env, 60).await?;
    let padre = git(carpeta, &["rev-parse", "-q", "--verify", "HEAD"]).await.ok();
    // Por archivo: la lista de lo que quedó fuera puede no caber en la línea de comandos.
    let nota = Temporal(indice.0.with_extension("msg"));
    std::fs::write(&nota.0, &cuerpo).map_err(|e| e.to_string())?;
    let nota_ruta = nota.0.to_string_lossy().into_owned();
    let mut args = vec!["-c", "user.name=Lince", "-c", "user.email=lince@local", "commit-tree", arbol.trim(), "-F", &nota_ruta];
    if let Some(p) = &padre {
        args.extend(["-p", p.trim()]);
    }
    Ok(git(carpeta, &args).await?.trim().to_string())
}

pub async fn listar(carpeta: &Path, sesion: &str) -> Vec<Punto> {
    let base = format!("refs/lince/checkpoints/{sesion}/");
    let formato = "--format=%(refname:lstrip=4)%09%(creatordate:unix)%09%(contents:subject)";
    let salida = git(carpeta, &["for-each-ref", formato, &base]).await.unwrap_or_default();
    let mut v: Vec<Punto> = salida
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            Some(Punto { n: p.next()?.parse().ok()?, ts: p.next()?.parse().unwrap_or(0), texto: p.next().unwrap_or("").to_string() })
        })
        .collect();
    v.sort_by_key(|p| p.n);
    v
}

/// Los números que sobran al pasar de `tope` (los más viejos).
pub fn sobrantes(mut ns: Vec<u64>, tope: usize) -> Vec<u64> {
    ns.sort_unstable();
    let fuera = ns.len().saturating_sub(tope);
    ns.truncate(fuera);
    ns
}

async fn borrar_refs(carpeta: &Path, sesion: &str, n: u64) {
    for clase in ["checkpoints", "despues"] {
        // Si no existía, no hay nada que borrar.
        let _ = git(carpeta, &["update-ref", "-d", &referencia(clase, sesion, n)]).await;
    }
}

/// Foto «antes»: crea el checkpoint siguiente de la sesión y devuelve su número.
pub async fn abrir(carpeta: &Path, tmp: &Path, sesion: &str, texto: &str) -> Result<u64, String> {
    let titulo: String = texto.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
    let hash = foto(carpeta, tmp, if titulo.is_empty() { "orden" } else { &titulo }).await?;
    let ns: Vec<u64> = listar(carpeta, sesion).await.iter().map(|p| p.n).collect();
    let n = ns.last().copied().unwrap_or(0) + 1;
    git(carpeta, &["update-ref", &referencia("checkpoints", sesion, n), &hash]).await?;
    // Un sistema hijo (sesión «sx…») no poda: «Revertir» necesita todos sus checkpoints, y pueden pasar de 50.
    let tope = if sesion.starts_with("sx") { usize::MAX } else { TOPE };
    for viejo in sobrantes(ns.into_iter().chain([n]).collect(), tope) {
        borrar_refs(carpeta, sesion, viejo).await;
    }
    Ok(n)
}

/// Foto «después» y qué cambió. Sin cambios, el checkpoint se descarta.
pub async fn cerrar(carpeta: &Path, tmp: &Path, sesion: &str, n: u64) -> Result<Vec<Archivo>, String> {
    let despues = foto(carpeta, tmp, "después").await?;
    let v = cambios(carpeta, &referencia("checkpoints", sesion, n), &despues).await?;
    if v.is_empty() {
        borrar_refs(carpeta, sesion, n).await;
    } else {
        git(carpeta, &["update-ref", &referencia("despues", sesion, n), &despues]).await?;
    }
    Ok(v)
}

/// Une `--name-status -z` (`M\0ruta\0`) con `--numstat -z` (`3\t1\truta\0`). Un binario trae `-` y cuenta 0.
pub fn unir(estados: &str, numeros: &str) -> Vec<Archivo> {
    let mut lineas = std::collections::HashMap::new();
    for e in numeros.split('\0') {
        let mut p = e.splitn(3, '\t');
        if let (Some(a), Some(b), Some(ruta)) = (p.next(), p.next(), p.next()) {
            lineas.insert(ruta, (a.parse().unwrap_or(0), b.parse().unwrap_or(0)));
        }
    }
    let mut campos = estados.split('\0');
    let mut v = vec![];
    while let (Some(estado), Some(ruta)) = (campos.next(), campos.next()) {
        let (mas, menos) = lineas.get(ruta).copied().unwrap_or((0, 0));
        let estado = match estado.chars().next() {
            Some('A') => "A",
            Some('D') => "D",
            _ => "M",
        };
        v.push(Archivo { estado: estado.into(), ruta: ruta.to_string(), mas, menos });
    }
    v
}

const DIFF: [&str; 4] = ["diff", "--no-renames", "--relative", "--no-ext-diff"];

pub async fn cambios(carpeta: &Path, a: &str, b: &str) -> Result<Vec<Archivo>, String> {
    let estados = git(carpeta, &[&DIFF[..], &["--name-status", "-z", a, b]].concat()).await?;
    let numeros = git(carpeta, &[&DIFF[..], &["--numstat", "-z", a, b]].concat()).await?;
    let mut v = unir(&estados, &numeros);
    // «Nuevo» o «borrado» solo porque en la otra foto quedó fuera no es un cambio: «Deshacer» destruiría algo tuyo.
    for (estado, rev) in [("A", a), ("D", b)] {
        if v.iter().any(|x| x.estado == estado) {
            let fuera = excluidos(carpeta, rev).await;
            v.retain(|x| x.estado != estado || !fuera.contains(&x.ruta));
        }
    }
    Ok(v)
}

/// Lo que esa foto dejó fuera (vacío si `rev` no es una foto con lista).
async fn excluidos(carpeta: &Path, rev: &str) -> std::collections::HashSet<String> {
    let texto = git(carpeta, &["log", "-1", "--format=%B", rev, "--"]).await.unwrap_or_default();
    texto.split_once(MARCA_FUERA).map(|(_, l)| l.lines().filter(|l| !l.is_empty()).map(str::to_string).collect()).unwrap_or_default()
}

/// Texto del diff entre dos fotos (o `--stat`), opcionalmente de un solo archivo.
pub async fn diff_texto(carpeta: &Path, a: &str, b: &str, stat: bool, ruta: Option<&str>) -> Result<String, String> {
    let mut args = vec!["--literal-pathspecs"];
    args.extend(DIFF);
    if stat {
        args.push("--stat");
    }
    args.extend([a, b, "--"]);
    args.extend(ruta);
    git(carpeta, &args).await
}

/// Las refs de antes y después de la orden `n`.
pub fn refs_de(sesion: &str, n: u64) -> (String, String) {
    (referencia("checkpoints", sesion, n), referencia("despues", sesion, n))
}

/// `solo_orden`: «Deshacer» (solo lo que tocó esa orden). Si no, «Restaurar hasta aquí» (todo lo cambiado desde entonces).
pub async fn plan(carpeta: &Path, tmp: &Path, sesion: &str, n: u64, solo_orden: bool) -> Result<Plan, String> {
    let (antes, despues) = refs_de(sesion, n);
    git(carpeta, &["rev-parse", "-q", "--verify", &antes]).await.map_err(|_| "ese checkpoint ya no existe".to_string())?;
    let ahora = foto(carpeta, tmp, "ahora").await?;
    let mut archivos = cambios(carpeta, &antes, &ahora).await?;
    let mut posteriores = vec![];
    if solo_orden {
        let tocados = cambios(carpeta, &antes, &despues).await.map_err(|_| "la orden no terminó: usa «Restaurar hasta aquí»".to_string())?;
        archivos.retain(|a| tocados.iter().any(|t| t.ruta == a.ruta));
        let luego = cambios(carpeta, &despues, &ahora).await?;
        posteriores = luego.into_iter().map(|a| a.ruta).filter(|r| archivos.iter().any(|a| &a.ruta == r)).collect();
    }
    Ok(Plan { archivos, posteriores })
}

/// `git restore` aplica `core.autocrlf`: se deja el fin de línea que tenía el archivo justo antes (si era uniforme).
pub fn igualar_fin_de_linea(restaurado: &[u8], antes: &[u8]) -> Option<Vec<u8>> {
    let saltos = antes.iter().filter(|&&b| b == b'\n').count();
    let crlf = antes.windows(2).filter(|w| w == b"\r\n").count();
    if saltos == 0 || (crlf != 0 && crlf != saltos) || antes.contains(&0) || restaurado.contains(&0) {
        return None;
    }
    let mut out = Vec::with_capacity(restaurado.len());
    for (i, &b) in restaurado.iter().enumerate() {
        if b == b'\r' && restaurado.get(i + 1) == Some(&b'\n') {
            continue;
        }
        if b == b'\n' && crlf != 0 {
            out.push(b'\r');
        }
        out.push(b);
    }
    (out != restaurado).then_some(out)
}

/// Aplica el plan. Antes guarda otro checkpoint, así que restaurar también se puede deshacer.
pub async fn restaurar(carpeta: &Path, tmp: &Path, sesion: &str, n: u64, solo_orden: bool) -> Result<Restaurado, String> {
    let p = plan(carpeta, tmp, sesion, n, solo_orden).await?;
    if p.archivos.is_empty() {
        return Ok(Restaurado { restaurados: 0, borrados: 0, avisos: vec![] });
    }
    // El hash, no la ref: el checkpoint de seguridad puede empujar al viejo fuera del tope.
    let origen = git(carpeta, &["rev-parse", &refs_de(sesion, n).0]).await?.trim().to_string();
    let seguro = abrir(carpeta, tmp, sesion, &format!("antes de restaurar el checkpoint {n}")).await?;
    let r = devolver(carpeta, &origen, &p.archivos).await?;
    cerrar(carpeta, tmp, sesion, seguro).await?;
    Ok(r)
}

/// Deja `archivos` como estaban en la foto `origen` (los que no existían, "A", se borran).
pub async fn devolver(carpeta: &Path, origen: &str, archivos: &[Archivo]) -> Result<Restaurado, String> {
    let mut r = Restaurado { restaurados: 0, borrados: 0, avisos: vec![] };
    // Si cambió un .gitignore, un archivo «nuevo» puede ser uno del usuario que antes estaba ignorado: no se borra.
    let ignorados_cambiaron = archivos.iter().any(|a| a.ruta.ends_with(".gitignore"));
    let volver: Vec<&str> = archivos.iter().filter(|a| a.estado != "A").map(|a| a.ruta.as_str()).collect();
    let previos: Vec<(PathBuf, Vec<u8>)> = volver.iter().filter_map(|r| Some((carpeta.join(r), std::fs::read(carpeta.join(r)).ok()?))).collect();
    for lote in volver.chunks(50) {
        let mut args = vec!["--literal-pathspecs", "restore", "--source", origen, "--worktree", "--"];
        args.extend(lote);
        git(carpeta, &args).await?;
        r.restaurados += lote.len();
    }
    for (ruta, antes) in previos {
        let ajustado = std::fs::read(&ruta).ok().and_then(|ahora| igualar_fin_de_linea(&ahora, &antes));
        if let Some(bytes) = ajustado
            && let Err(e) = std::fs::write(&ruta, bytes)
        {
            r.avisos.push(format!("{} quedó restaurado, pero no se pudo ajustar su fin de línea: {e}", ruta.display()));
        }
    }
    for a in archivos.iter().filter(|a| a.estado == "A") {
        if ignorados_cambiaron {
            r.avisos.push(format!("no se borró {} (cambió un .gitignore: revísalo a mano)", a.ruta));
            continue;
        }
        let Some(real) = fs::ruta_dentro(carpeta, Path::new(&a.ruta)) else { continue };
        match std::fs::remove_file(real) {
            Ok(()) => r.borrados += 1,
            Err(e) => r.avisos.push(format!("no se pudo borrar {}: {e}", a.ruta)),
        }
    }
    Ok(r)
}

#[cfg(test)]
#[path = "checkpoint_tests.rs"]
mod tests;
