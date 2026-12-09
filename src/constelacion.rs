//! Constelación de memoria (v19): índice incremental de los `.md` de la bóveda (la carpeta por defecto de Lince) con caché en
//! `lince.db` (tablas `const_*`, migración 2). Solo lee texto de los `.md`; nunca entra en `.git`, `node_modules`, carpetas con
//! punto, enlaces simbólicos o uniones (bucles y salidas de la bóveda), ni en Lince (`memoria/`, datos y cuentas).
//! Nada de esto llega al prompt del Director: la UI solo adjunta rutas.
use rusqlite::{Connection, params};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant, UNIX_EPOCH},
};

/// Archivos de más de esto no se leen al indexar (se anotan sin contenido).
pub const MAX_LECTURA: u64 = 512 * 1024;
/// De un archivo grande solo se miran los primeros bytes para enlaces y etiquetas.
const MAX_ANALISIS: usize = 64 * 1024;
pub const MAX_MD: usize = 8000;
pub const PROFUNDIDAD: usize = 12;
const EXTRACTO: usize = 220;

/// Carpetas que nunca se recorren (sin distinguir mayúsculas). Las que empiezan por `.` o `$` tampoco.
const IGNORADAS: [&str; 7] = ["node_modules", "target", "venv", "__pycache__", "graphify-out", "appdata", "site-packages"];
/// Nombres que suelen ser de compilación, pero que también se usan para notas: solo se ignoran si tienen pinta de artefacto.
const QUIZAS_COMPILACION: [&str; 5] = ["dist", "build", "bin", "obj", "out"];
const MARCAS_COMPILACION: [&str; 14] = ["exe", "dll", "pdb", "o", "obj", "class", "jar", "wasm", "so", "lib", "map", "whl", "pyc", "ninja"];
/// Índices de otras carpetas (pestañas) que se conservan en RAM, además del de la bóveda por defecto.
const MAX_INDICES: usize = 6;

/// ¿No se recorre esta carpeta? (la misma regla para las notas y para buscar grafos de Graphify).
pub(crate) fn ignorada(ruta: &Path, nombre: &str) -> bool {
    let bajo = nombre.to_lowercase();
    if nombre.starts_with('.') || nombre.starts_with('$') || IGNORADAS.contains(&bajo.as_str()) {
        return true;
    }
    if !QUIZAS_COMPILACION.contains(&bajo.as_str()) {
        return false;
    }
    // Una `build/` o `out/` con notas propias sí cuenta: `.md` directos y ningún rastro de compilación. Si no se puede
    // leer no se ignora aquí: el recorrido la anotará como «sin acceso».
    let Ok(rd) = std::fs::read_dir(ruta) else { return false };
    let mut con_notas = false;
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        let ext = n.rsplit('.').next().unwrap_or("");
        if e.file_type().is_ok_and(|t| t.is_file()) && (MARCAS_COMPILACION.contains(&ext) || n == "cmakecache.txt") {
            return true;
        }
        con_notas |= ext == "md";
    }
    !con_notas
}
/// Carpetas de código de terceros: sus `.md` (changelogs, docs) se marcan `vendored` y se ocultan por defecto.
const TERCEROS: [&str; 6] = ["externos", "vendor", "vendors", "third_party", "third-party", "thirdparty"];

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct Archivo {
    pub ruta: String,
    pub raiz: String,
    pub proyecto: String,
    /// Carpeta relativa a la raíz (con `/`), vacía si está en la raíz.
    pub carpeta: String,
    pub nombre: String,
    pub mtime_ns: i64,
    pub size: i64,
    pub palabras: u32,
    pub titulo: String,
    pub extracto: String,
    pub wikilinks: Vec<String>,
    pub tags: Vec<String>,
    pub vendored: bool,
    pub aliases: Vec<String>,
    /// `related:`/`relations:` del frontmatter.
    pub relacionados: Vec<String>,
    /// Hashes de sus palabras (ver `menciones`).
    pub huella: Vec<u32>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct Resultado {
    pub archivos: Vec<Archivo>,
    /// Se llegó al tope de archivos o de profundidad: la bóveda está recortada.
    pub recortada: bool,
    /// Archivos leídos y analizados esta vez (los demás salieron de la caché).
    pub leidos: usize,
    pub borrados: usize,
    pub ms: u64,
    /// Cambia cada vez que el índice cambia: identifica el diseño ya armado.
    pub version: u64,
    /// Proyectos que no entraron completos por el tope: (nombre, notas guardadas, notas que hay).
    pub recortados: Vec<(String, usize, usize)>,
    /// Carpetas que no se pudieron leer (relativas; vacía = la raíz). Sus notas guardadas se conservan.
    pub sin_acceso: Vec<String>,
    /// Menciones sin enlazar: (quién menciona, a quién), como índices de `archivos`.
    pub menciones: Vec<(u32, u32)>,
}

// ---------- parser de Markdown ----------

#[derive(Debug, Default, PartialEq)]
pub struct Parseado {
    pub titulo: String,
    pub extracto: String,
    pub palabras: u32,
    pub wikilinks: Vec<String>,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    pub relacionados: Vec<String>,
    pub huella: Vec<u32>,
}

/// Parte la cabecera YAML (`---` en el byte 0) del resto: (título, tags, aliases, relacionados, texto sin cabecera).
fn frontmatter(texto: &str) -> (Option<String>, Vec<String>, Vec<String>, Vec<String>, &str) {
    let resto = texto.strip_prefix("---\r\n").or_else(|| texto.strip_prefix("---\n"));
    let Some(resto) = resto else { return (None, vec![], vec![], vec![], texto) };
    let mut pos = 0;
    let mut cierre = None;
    for linea in resto.split_inclusive('\n') {
        let t = linea.trim_end();
        if t == "---" || t == "..." {
            cierre = Some((pos, pos + linea.len()));
            break;
        }
        pos += linea.len();
        if pos > 8192 {
            break;
        }
    }
    let Some((fin_yaml, fin)) = cierre else { return (None, vec![], vec![], vec![], texto) };
    let (mut titulo, mut tags, mut aliases, mut relacionados) = (None, vec![], vec![], vec![]);
    let mut lista: Option<&mut Vec<String>> = None;
    let limpia = |s: &str| s.trim().trim_matches(['"', '\'']).trim().to_string();
    for linea in resto[..fin_yaml].lines() {
        if let Some(item) = linea.trim_start().strip_prefix("- ") {
            if let Some(l) = lista.as_deref_mut() {
                l.push(limpia(item));
            }
            continue;
        }
        let Some((k, v)) = linea.split_once(':') else {
            lista = None;
            continue;
        };
        let (k, v) = (k.trim().to_lowercase(), v.trim());
        lista = None;
        match k.as_str() {
            "title" if !v.is_empty() => titulo = Some(limpia(v)),
            "tags" | "aliases" | "alias" | "tag" | "related" | "relations" | "relacionados" => {
                let destino = if k.starts_with("tag") { &mut tags } else if k.starts_with("rel") { &mut relacionados } else { &mut aliases };
                if let Some(inline) = v.strip_prefix('[').filter(|x| !x.starts_with('[')).and_then(|x| x.strip_suffix(']')) {
                    destino.extend(inline.split(',').map(limpia).filter(|s| !s.is_empty()));
                } else if !v.is_empty() {
                    destino.extend(v.split(',').map(limpia).filter(|s| !s.is_empty()));
                } else {
                    lista = Some(destino);
                }
            }
            _ => {}
        }
    }
    // «[[Nota|alias]]» → «Nota».
    let relacionados = relacionados.iter().filter_map(|r: &String| r.trim_matches(['"', '\'', '[', ']']).split(['|', '#']).next().map(|x| x.trim().to_string())).filter(|r| !r.is_empty()).take(30).collect();
    (titulo.filter(|t| !t.is_empty()), tags.into_iter().filter(|t| !t.is_empty()).collect(), aliases, relacionados, &resto[fin..])
}

/// Reemplaza por espacios lo que va entre comillas invertidas (`código`): ahí no cuentan enlaces ni etiquetas.
fn sin_codigo_en_linea(linea: &str) -> String {
    let b = linea.as_bytes();
    let mut tandas: Vec<(usize, usize)> = vec![];
    for i in (0..b.len()).filter(|&i| b[i] == b'`') {
        match tandas.last_mut() {
            Some((ini, n)) if *ini + *n == i => *n += 1,
            _ => tandas.push((i, 1)),
        }
    }
    let mut v = b.to_vec();
    let mut k = 0;
    while k < tandas.len() {
        let (ini, n) = tandas[k];
        match tandas[k + 1..].iter().position(|t| t.1 == n) {
            Some(j) => {
                let fin = tandas[k + 1 + j].0 + n;
                v[ini..fin].fill(b' ');
                k += j + 2;
            }
            None => k += 1,
        }
    }
    String::from_utf8(v).unwrap_or_else(|_| linea.to_string())
}

fn es_hex_de_color(t: &str) -> bool {
    matches!(t.len(), 3 | 4 | 6 | 8) && t.chars().all(|c| c.is_ascii_hexdigit())
}

/// `#etiquetas` válidas de una línea (ya sin código): `#` al inicio o tras espacio/paréntesis, luego una letra; nunca `# título`,
/// colores `#E59A38` ni `#123`.
fn etiquetas_de(linea: &str, out: &mut Vec<String>) {
    let cs: Vec<char> = linea.chars().collect();
    for (i, &c) in cs.iter().enumerate() {
        if c != '#' || !(i == 0 || cs[i - 1].is_whitespace() || cs[i - 1] == '(') {
            continue;
        }
        if !cs.get(i + 1).is_some_and(|c| c.is_alphabetic()) {
            continue;
        }
        let t: String = cs[i + 1..].iter().take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/')).collect();
        if !t.is_empty() && !es_hex_de_color(&t) {
            out.push(t.to_lowercase());
        }
    }
}

/// Destinos `[[x]]`, `[[x|alias]]`, `[[x#ancla]]` y `[texto](x.md)` de una línea; sin embeds de binarios ni URLs.
fn enlaces_de(linea: &str, out: &mut Vec<String>) {
    let mut resto = linea;
    while let Some(i) = resto.find("[[") {
        let antes_embed = resto[..i].ends_with('!');
        let Some(f) = resto[i + 2..].find("]]") else { break };
        let dentro = &resto[i + 2..i + 2 + f];
        let destino = dentro.split('|').next().unwrap_or("").split('#').next().unwrap_or("").trim();
        let ext = Path::new(destino).extension().map(|e| e.to_string_lossy().to_lowercase());
        let es_nota = ext.as_deref().is_none_or(|e| e == "md");
        if !destino.is_empty() && (!antes_embed || es_nota) && es_nota {
            out.push(destino.trim_end_matches(".md").trim_end_matches(".MD").to_string());
        }
        resto = &resto[i + 2 + f + 2..];
    }
    let mut resto = linea;
    while let Some(i) = resto.find("](") {
        let Some(f) = resto[i + 2..].find(')') else { break };
        let destino = resto[i + 2..i + 2 + f].split('#').next().unwrap_or("").trim().trim_matches('<').trim_matches('>');
        let bajo = destino.to_lowercase();
        if bajo.ends_with(".md") && !bajo.starts_with("http://") && !bajo.starts_with("https://") && !bajo.starts_with("mailto:") {
            let limpio = destino.replace("%20", " ");
            out.push(limpio[..limpio.len() - 3].to_string());
        }
        resto = &resto[i + 2 + f + 1..];
    }
}

/// Texto «útil» de una línea para el extracto: sin marcas de Markdown.
fn texto_plano(l: &str) -> String {
    let mut s = l.replace("[[", "").replace("]]", "").replace("**", "").replace("__", "").replace('`', "");
    while let (Some(a), Some(b)) = (s.find("]("), s.find("](").and_then(|i| s[i..].find(')').map(|j| i + j))) {
        s.replace_range(a..=b, "");
    }
    s.replace('[', "").trim_start_matches(['>', '-', '*', '+', ' ']).trim().to_string()
}

pub fn parsear(texto: &str, nombre_archivo: &str) -> Parseado {
    let palabras = texto.split_whitespace().count() as u32;
    let analizable = if texto.len() > MAX_ANALISIS {
        let mut f = MAX_ANALISIS;
        while !texto.is_char_boundary(f) {
            f -= 1;
        }
        &texto[..f]
    } else {
        texto
    };
    let (titulo_fm, tags_fm, aliases, relacionados, cuerpo) = frontmatter(analizable);
    let mut p = Parseado { palabras, aliases, relacionados, ..Default::default() };
    let mut huella = crate::menciones::Huella::default();
    let (mut titulo, mut cerco) = (None::<String>, None::<(char, usize)>);
    let mut extracto = String::new();
    for linea in cuerpo.lines() {
        let t = linea.trim_start();
        // Cercos ``` / ~~~: dentro no cuenta nada.
        let marca = t.chars().next().filter(|c| matches!(c, '`' | '~'));
        if let Some(m) = marca {
            let n = t.chars().take_while(|c| *c == m).count();
            if n >= 3 {
                cerco = match cerco {
                    Some((c, k)) if c == m && n >= k && t.trim_end_matches(m).trim().is_empty() => None,
                    Some(otro) => Some(otro),
                    None => Some((m, n)),
                };
                continue;
            }
        }
        if cerco.is_some() {
            continue;
        }
        if titulo.is_none() && let Some(h) = t.strip_prefix("# ") {
            let h = texto_plano(h);
            if !h.is_empty() {
                titulo = Some(h);
            }
            continue;
        }
        let sc = sin_codigo_en_linea(linea);
        huella.linea(&sc);
        enlaces_de(&sc, &mut p.wikilinks);
        etiquetas_de(&sc, &mut p.tags);
        if extracto.chars().count() < EXTRACTO && !t.starts_with('#') && !t.is_empty() && !t.chars().all(|c| matches!(c, '-' | '=' | '*' | '_' | '|' | ' ')) {
            let l = texto_plano(linea);
            if !l.is_empty() {
                if !extracto.is_empty() {
                    extracto.push(' ');
                }
                extracto.push_str(&l);
            }
        }
    }
    p.huella = huella.terminar();
    p.tags.extend(tags_fm.into_iter().map(|t| t.trim_start_matches('#').to_lowercase()));
    p.tags.sort();
    p.tags.dedup();
    p.tags.truncate(30);
    let mut vistos = HashSet::new();
    p.wikilinks.retain(|w| vistos.insert(w.to_lowercase()));
    p.wikilinks.truncate(200);
    p.titulo = titulo_fm.or(titulo).unwrap_or_else(|| nombre_archivo.trim_end_matches(".md").to_string());
    // Se redacta ANTES de recortar: una llave cortada en el borde dejaría escapar su principio.
    p.extracto = crate::secretos::redactar(&extracto).chars().take(EXTRACTO).collect();
    p.titulo = crate::secretos::redactar(&p.titulo).into_owned();
    p
}

// ---------- recorrido acotado del disco ----------

pub struct Opciones {
    pub raiz: PathBuf,
    /// Carpetas que no se recorren (canónicas): Lince y sus datos.
    pub excluir: Vec<PathBuf>,
    pub max_md: usize,
    pub profundidad: usize,
}

impl Opciones {
    pub fn nueva(raiz: PathBuf, excluir: Vec<PathBuf>) -> Self {
        Self { raiz, excluir, max_md: MAX_MD, profundidad: PROFUNDIDAD }
    }
}

fn clave(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").to_lowercase()
}

/// ¿Es un enlace simbólico o una unión de Windows? Nunca se siguen (bucles y salidas de la bóveda).
pub(crate) fn es_enlace(m: &std::fs::Metadata) -> bool {
    if m.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    let reparse = {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
    };
    #[cfg(not(windows))]
    let reparse = false;
    reparse
}
fn nanos(t: std::time::SystemTime) -> i64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX))
}

#[derive(Debug, Default)]
pub struct Recorrido {
    /// `(ruta, mtime_ns, size)` de cada `.md`, ordenados por ruta.
    pub archivos: Vec<(PathBuf, i64, i64)>,
    pub recortada: bool,
    pub recortados: Vec<(String, usize, usize)>,
    /// Carpetas (o archivos) que no se pudieron leer.
    pub ilegibles: Vec<PathBuf>,
}

/// Reparte el tope entre proyectos: todos reciben un mínimo y el resto va en proporción a lo que a cada uno le falta.
fn cuotas(totales: &[usize], tope: usize) -> Vec<usize> {
    let minimo = (tope / totales.len().max(1)).clamp(1, 20);
    let mut dado = vec![0usize; totales.len()];
    let mut libre = tope;
    for (d, &t) in dado.iter_mut().zip(totales) {
        *d = t.min(minimo).min(libre);
        libre -= *d;
    }
    let falta: usize = totales.iter().zip(&dado).map(|(t, d)| t - d).sum();
    let repartir = libre.min(falta);
    if repartir > 0 {
        let mut restos: Vec<(usize, usize)> = vec![];
        for (i, (d, &t)) in dado.iter_mut().zip(totales).enumerate() {
            let parte = (t - *d) * repartir;
            *d += parte / falta;
            libre -= parte / falta;
            restos.push((parte % falta, i));
        }
        restos.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for (_, i) in restos {
            if libre == 0 {
                break;
            }
            if dado[i] < totales[i] {
                dado[i] += 1;
                libre -= 1;
            }
        }
    }
    dado
}

/// Recorre en anchura (así, si hay que recortar, cae primero lo más hondo) y reparte el tope por proyecto: ninguno desaparece.
pub fn recorrer(op: &Opciones) -> Recorrido {
    let excl: Vec<String> = op.excluir.iter().map(|p| clave(p)).collect();
    let mut r = Recorrido::default();
    // Por proyecto (primera carpeta), en el orden en que se hallan: de menos a más profundo.
    let mut por_proy: std::collections::BTreeMap<String, Vec<(PathBuf, i64, i64)>> = Default::default();
    let (mut total, seguro) = (0usize, op.max_md.saturating_mul(10));
    let mut cola = std::collections::VecDeque::from([(op.raiz.clone(), 0usize)]);
    'todo: while let Some((dir, prof)) = cola.pop_front() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            r.ilegibles.push(dir);
            continue;
        };
        let mut entradas = vec![];
        for e in rd {
            match e {
                Ok(e) => entradas.push(e),
                Err(_) => r.ilegibles.push(dir.clone()),
            }
        }
        for e in entradas {
            let nombre = e.file_name().to_string_lossy().into_owned();
            let ruta = e.path();
            let Ok(m) = e.metadata() else {
                r.ilegibles.push(ruta);
                continue;
            };
            if es_enlace(&m) {
                continue;
            }
            if m.is_dir() {
                if ignorada(&ruta, &nombre) {
                    continue;
                }
                let k = clave(&ruta);
                if excl.iter().any(|x| k == *x || k.starts_with(&format!("{x}\\"))) {
                    continue;
                }
                if prof + 1 > op.profundidad {
                    r.recortada = true;
                    continue;
                }
                cola.push_back((ruta, prof + 1));
            } else if m.is_file() && nombre.to_lowercase().ends_with(".md") && !crate::vista::es_sensible(&nombre) {
                if total >= seguro {
                    r.recortada = true;
                    break 'todo;
                }
                total += 1;
                let comps: Vec<_> = ruta.strip_prefix(&op.raiz).unwrap_or(&ruta).components().take(2).collect();
                let proy = if comps.len() > 1 { comps[0].as_os_str().to_string_lossy().into_owned() } else { "(raíz)".to_string() };
                por_proy.entry(proy).or_default().push((ruta, m.modified().map_or(0, nanos), i64::try_from(m.len()).unwrap_or(i64::MAX)));
            }
        }
    }
    let totales: Vec<usize> = por_proy.values().map(Vec::len).collect();
    let dados = if total > op.max_md { cuotas(&totales, op.max_md) } else { totales.clone() };
    for ((nombre, mut v), (n, hay)) in por_proy.into_iter().zip(dados.into_iter().zip(totales)) {
        if n < hay {
            r.recortada = true;
            r.recortados.push((nombre, n, hay));
        }
        v.truncate(n);
        r.archivos.extend(v);
    }
    r.archivos.sort_by_cached_key(|a| clave(&a.0));
    r
}
/// ¿Es un `.md` de terceros (changelogs y docs vendored)?
pub fn es_de_terceros(rel: &Path) -> bool {
    let comps: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
    comps.iter().any(|c| TERCEROS.contains(&c.as_str())) || comps.windows(2).any(|w| w[0] == "npm" && w[1] == "package")
}

fn construir(op: &Opciones, ruta: &Path, mtime_ns: i64, size: i64) -> Archivo {
    let rel = ruta.strip_prefix(&op.raiz).unwrap_or(ruta);
    let comps: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    let nombre = comps.last().cloned().unwrap_or_default();
    // Los `.md` de la raíz forman el proyecto «(raíz)».
    let proyecto = if comps.len() > 1 { comps[0].clone() } else { "(raíz)".to_string() };
    let carpeta = comps[..comps.len().saturating_sub(1)].join("/");
    let (texto, leido) = if u64::try_from(size).unwrap_or(0) <= MAX_LECTURA {
        match std::fs::read(ruta) {
            Ok(b) if !b.contains(&0) => (String::from_utf8_lossy(&b).into_owned(), true),
            _ => (String::new(), false),
        }
    } else {
        (String::new(), false)
    };
    let p = if leido { parsear(&texto, &nombre) } else { Parseado { titulo: nombre.trim_end_matches(".md").to_string(), palabras: u32::try_from(size / 6).unwrap_or(0), ..Default::default() } };
    Archivo {
        ruta: ruta.to_string_lossy().into_owned(),
        raiz: op.raiz.to_string_lossy().into_owned(),
        proyecto,
        carpeta,
        nombre,
        mtime_ns,
        size,
        palabras: p.palabras,
        titulo: p.titulo,
        extracto: p.extracto,
        wikilinks: p.wikilinks,
        tags: p.tags,
        vendored: es_de_terceros(rel),
        aliases: p.aliases,
        relacionados: p.relacionados,
        huella: p.huella,
    }
}

// ---------- caché en SQLite (conexión propia: nunca bloquea la escritura de eventos del chat) ----------

fn conectar(ruta: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(ruta)?;
    c.busy_timeout(Duration::from_secs(5))?;
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(c)
}

fn de_fila(r: &rusqlite::Row) -> rusqlite::Result<Archivo> {
    let lista = |s: String| serde_json::from_str::<Vec<String>>(&s).unwrap_or_default();
    Ok(Archivo {
        ruta: r.get(0)?,
        raiz: r.get(1)?,
        proyecto: r.get(2)?,
        carpeta: r.get(3)?,
        nombre: r.get(4)?,
        mtime_ns: r.get(5)?,
        size: r.get(6)?,
        palabras: r.get(7)?,
        titulo: r.get(8)?,
        extracto: r.get(9)?,
        wikilinks: lista(r.get(10)?),
        tags: lista(r.get(11)?),
        vendored: r.get::<_, i64>(12)? != 0,
        aliases: lista(r.get(13)?),
        relacionados: lista(r.get(14)?),
        huella: r.get::<_, Vec<u8>>(15)?.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect(),
    })
}

const COLUMNAS: &str = "ruta, raiz, proyecto, carpeta, nombre, mtime_ns, size, palabras, titulo, extracto, wikilinks_json, tags_json, vendored, aliases_json, relacionados_json, huella";

pub fn leer_archivos(c: &Connection, raiz: &str) -> rusqlite::Result<Vec<Archivo>> {
    let mut st = c.prepare(&format!("SELECT {COLUMNAS} FROM const_archivos WHERE raiz = ?1 ORDER BY ruta COLLATE NOCASE"))?;
    st.query_map(params![raiz], de_fila)?.collect()
}

/// Indexa la bóveda: recorre el disco, lee SOLO los `.md` cuyo `(mtime_ns, size)` cambió, guarda en lotes y borra de la caché
/// los que ya no existen. Devuelve el índice completo.
pub fn indexar(db: &Path, op: &Opciones) -> Result<Resultado, String> {
    let t0 = Instant::now();
    let mut c = conectar(db).map_err(|e| e.to_string())?;
    let raiz = op.raiz.to_string_lossy().into_owned();
    let Recorrido { archivos: encontrados, recortada, recortados, ilegibles } = recorrer(op);
    let previos: HashMap<String, (i64, i64)> = {
        let mut st = c.prepare("SELECT ruta, mtime_ns, size FROM const_archivos WHERE raiz = ?1").map_err(|e| e.to_string())?;
        st.query_map(params![raiz], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))).map_err(|e| e.to_string())?.flatten().collect()
    };
    let vigentes: HashSet<String> = encontrados.iter().map(|(p, _, _)| p.to_string_lossy().into_owned()).collect();
    let cambiados: Vec<&(PathBuf, i64, i64)> = encontrados.iter().filter(|(p, m, s)| previos.get(p.to_string_lossy().as_ref()) != Some(&(*m, *s))).collect();
    let leidos = cambiados.len();
    for lote in cambiados.chunks(200) {
        let filas: Vec<Archivo> = lote.iter().map(|(p, m, s)| construir(op, p, *m, *s)).collect();
        let t = c.transaction().map_err(|e| e.to_string())?;
        {
            let mut st = t
                .prepare(&format!("INSERT OR REPLACE INTO const_archivos ({COLUMNAS}) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)"))
                .map_err(|e| e.to_string())?;
            for a in &filas {
                st.execute(params![
                    a.ruta, a.raiz, a.proyecto, a.carpeta, a.nombre, a.mtime_ns, a.size, a.palabras, a.titulo, a.extracto,
                    serde_json::to_string(&a.wikilinks).unwrap_or_default(), serde_json::to_string(&a.tags).unwrap_or_default(), i64::from(a.vendored),
                    serde_json::to_string(&a.aliases).unwrap_or_default(), serde_json::to_string(&a.relacionados).unwrap_or_default(),
                    a.huella.iter().flat_map(|h| h.to_le_bytes()).collect::<Vec<u8>>()
                ])
                .map_err(|e| e.to_string())?;
            }
        }
        t.commit().map_err(|e| e.to_string())?;
    }
    // Los que ya no existen (o quedaron fuera por una exclusión nueva) se borran de la caché. Lo que está bajo algo que no se
    // pudo leer (permisos, unidad desconectada) se conserva: no leer no es lo mismo que no existir.
    let tapadas: Vec<String> = ilegibles.iter().map(|p| clave(p)).collect();
    let tapada = |k: &str| {
        let k = clave(Path::new(k));
        tapadas.iter().any(|x| k == *x || k.starts_with(&format!("{}\\", x.trim_end_matches('\\'))))
    };
    let sobran: Vec<&String> = previos.keys().filter(|k| !vigentes.contains(*k) && !tapada(k)).collect();
    for lote in sobran.chunks(200) {
        let t = c.transaction().map_err(|e| e.to_string())?;
        for k in lote {
            t.execute("DELETE FROM const_archivos WHERE ruta = ?1", params![k]).map_err(|e| e.to_string())?;
        }
        t.commit().map_err(|e| e.to_string())?;
    }
    let archivos = leer_archivos(&c, &raiz).map_err(|e| e.to_string())?;
    let mut sin_acceso: Vec<String> = ilegibles.iter().map(|p| p.strip_prefix(&op.raiz).unwrap_or(p).to_string_lossy().replace('\\', "/")).collect();
    sin_acceso.sort();
    sin_acceso.dedup();
    let ms = u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX);
    let menciones = crate::menciones::detectar(&archivos);
    let ms = ms.max(u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX));
    Ok(Resultado { archivos, recortada, leidos, borrados: sobran.len(), ms, version: version_nueva(), recortados, sin_acceso, menciones })
}

// ---------- barreras de seguridad ----------

/// Triple barrera para leer un archivo de la bóveda: cuentas de Claude (`fs::es_protegida`), archivos sensibles
/// (`vista::es_sensible`) y Lince mismo (`memoria/` y la carpeta de datos). `real` debe ser la ruta canónica.
pub fn bloqueada(real: &Path, orq: &Path, datos: &Path) -> bool {
    let k = clave(&crate::fs::limpiar(real));
    let dentro = |base: &Path| {
        let b = clave(&crate::fs::limpiar(&std::fs::canonicalize(base).unwrap_or_else(|_| base.to_path_buf())));
        k == b || k.starts_with(&format!("{b}\\"))
    };
    let nombre = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    crate::fs::es_protegida(real) || crate::vista::es_sensible(&nombre) || dentro(&orq.join("memoria")) || dentro(datos)
}

// ---------- lectura de un documento ----------

pub const MAX_DOCUMENTO: u64 = 500 * 1024;

#[derive(Debug, Serialize)]
pub struct Documento {
    pub ruta: String,
    pub nombre: String,
    pub texto: String,
}

/// Lee un `.md`/`.markdown`/`.txt` de la bóveda: ruta canónica dentro de alguna base (la bóveda por defecto o la carpeta de una
/// pestaña abierta), fuera de la triple barrera, sin entrar en la carpeta de Lince salvo que una pestaña sea esa carpeta, texto
/// UTF-8 de hasta 500 KB y pasado por `secretos::redactar`. El error es `(código HTTP, motivo)`.
pub fn leer_documento(bases: &[PathBuf], orq: &Path, datos: &Path, pestana_en_lince: bool, ruta: &str) -> Result<Documento, (u16, &'static str)> {
    if ruta.is_empty() || ruta.len() > 1024 || ruta.contains('\0') {
        return Err((400, "ruta no válida"));
    }
    let real = std::fs::canonicalize(ruta).map_err(|_| (404, "no existe"))?;
    let real = crate::fs::limpiar(&real);
    let k = clave(&real);
    let dentro = |b: &Path| {
        let b = clave(&crate::fs::limpiar(&std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf())));
        k == b || k.starts_with(&format!("{b}\\"))
    };
    if !bases.iter().any(|b| dentro(b)) {
        return Err((403, "fuera de la bóveda y de las carpetas abiertas"));
    }
    if bloqueada(&real, orq, datos) {
        return Err((403, "archivo protegido"));
    }
    if dentro(orq) && !pestana_en_lince {
        return Err((403, "la carpeta de Lince está oculta en la bóveda"));
    }
    let ext = real.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !matches!(ext.as_str(), "md" | "markdown" | "txt") {
        return Err((415, "solo se leen .md, .markdown y .txt"));
    }
    let meta = std::fs::metadata(&real).map_err(|_| (404, "no existe"))?;
    if !meta.is_file() {
        return Err((400, "no es un archivo"));
    }
    if meta.len() > MAX_DOCUMENTO {
        return Err((413, "más de 500 KB"));
    }
    let bytes = std::fs::read(&real).map_err(|_| (404, "no se pudo leer"))?;
    if bytes.contains(&0) {
        return Err((415, "archivo binario"));
    }
    let texto = String::from_utf8_lossy(&bytes);
    Ok(Documento {
        ruta: real.to_string_lossy().into_owned(),
        nombre: real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        texto: crate::secretos::redactar(&texto).into_owned(),
    })
}
// ---------- estado compartido y precalentado ----------

type Entrada = (Instant, Arc<Resultado>);
/// Diseño ya serializado: (versión del índice del que salió, variante del recorte, JSON).
type Diseno = (u64, String, Arc<String>);

fn version_nueva() -> u64 {
    static VERSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    VERSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Los índices ya calculados, por raíz (RAM), y los diseños ya armados. Responder desde aquí es lo que da milisegundos.
#[derive(Default)]
pub struct Estado {
    pub indices: Mutex<HashMap<String, Entrada>>,
    pub calentando: Mutex<HashSet<String>>,
    pub disenos: Mutex<HashMap<(String, bool), Diseno>>,
    /// Resumen de los grafos de Graphify por raíz, ya serializado: buscar los `graphify-out` recorre muchas carpetas.
    pub grafos: Mutex<HashMap<String, (Instant, Arc<String>)>>,
    /// Raíces usadas, la más reciente al final (para desalojar la que lleva más sin usarse).
    recientes: Mutex<Vec<String>>,
}

/// Los índices se consideran frescos 30 s; pasado eso se sirven igual (mientras se refrescan en segundo plano).
pub const FRESCO: Duration = Duration::from_secs(30);

fn llave(raiz: &Path) -> String {
    clave(raiz)
}

impl Estado {
    pub fn indice(&self, raiz: &Path) -> Option<Entrada> {
        let k = llave(raiz);
        let e = self.indices.lock().unwrap_or_else(PoisonError::into_inner).get(&k).cloned();
        if e.is_some() {
            self.usar(&k);
        }
        e
    }

    /// ¿Se está indexando ahora mismo esta raíz?
    pub fn ocupado(&self, raiz: &Path) -> bool {
        self.calentando.lock().unwrap_or_else(PoisonError::into_inner).contains(&llave(raiz))
    }

    fn usar(&self, k: &str) {
        let mut r = self.recientes.lock().unwrap_or_else(PoisonError::into_inner);
        r.retain(|x| x != k);
        r.push(k.to_string());
    }

    /// Guarda un índice y desaloja los de las carpetas que llevan más sin usarse (nunca el de la bóveda por defecto).
    fn guardar(&self, raiz: &Path, e: Entrada, defecto: &Path) {
        let (k, fija) = (llave(raiz), llave(defecto));
        self.indices.lock().unwrap_or_else(PoisonError::into_inner).insert(k.clone(), e);
        self.usar(&k);
        let mut r = self.recientes.lock().unwrap_or_else(PoisonError::into_inner);
        while r.iter().filter(|x| **x != fija).count() > MAX_INDICES {
            let Some(i) = r.iter().position(|x| *x != fija) else { break };
            let fuera = r.remove(i);
            self.indices.lock().unwrap_or_else(PoisonError::into_inner).remove(&fuera);
            self.disenos.lock().unwrap_or_else(PoisonError::into_inner).retain(|(c, _), _| llave(Path::new(c)) != fuera);
            self.grafos.lock().unwrap_or_else(PoisonError::into_inner).retain(|c, _| llave(Path::new(c)) != fuera);
        }
    }
}

/// Carpetas que nunca se recorren para esta raíz: Lince y sus datos, salvo que se pida explícitamente la propia carpeta de Lince
/// (entonces solo se excluye `memoria/` y los datos).
pub fn excluidas(est: &crate::Estado, raiz: &Path) -> Vec<PathBuf> {
    let datos = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Lince"));
    let orq = crate::fs::normalizar(&est.orq).unwrap_or_else(|| est.orq.clone());
    let r = crate::fs::normalizar(raiz).unwrap_or_else(|| raiz.to_path_buf());
    let dentro_de_lince = clave(&r) == clave(&orq) || clave(&r).starts_with(&format!("{}\\", clave(&orq)));
    let base: Vec<PathBuf> = if dentro_de_lince { vec![orq.join("memoria")] } else { vec![orq] };
    base.into_iter().chain(datos).map(|p| crate::fs::normalizar(&p).unwrap_or(p)).collect()
}

/// Opciones de la bóveda por defecto: sin Lince ni sus datos.
pub fn opciones_para(est: &crate::Estado, raiz: &Path) -> Opciones {
    Opciones::nueva(raiz.to_path_buf(), excluidas(est, raiz))
}

/// Recalcula el índice de una raíz en un hilo bloqueante y lo deja en RAM. Si ya hay otro en marcha, devuelve lo que hay.
pub async fn refrescar(est: &Arc<crate::Estado>, raiz: &Path) -> Result<Arc<Resultado>, String> {
    let k = llave(raiz);
    if !est.constelacion.calentando.lock().unwrap_or_else(PoisonError::into_inner).insert(k.clone()) {
        return est.constelacion.indice(raiz).map(|e| e.1).ok_or_else(|| "calentando".to_string());
    }
    // En una tarea propia: si el navegador cancela el pedido (cambió de pestaña), axum descarta este futuro, pero la
    // indexación termina igual, guarda el índice y suelta la marca. Si no, la raíz quedaba «indexando» para siempre.
    let (est, raiz) = (est.clone(), raiz.to_path_buf());
    tokio::spawn(async move {
        let (db, op) = (est.orq.join("memoria").join("lince.db"), opciones_para(&est, &raiz));
        let r = tokio::task::spawn_blocking(move || indexar(&db, &op)).await.map_err(|e| e.to_string()).and_then(|r| r);
        let r = r.map(|r| {
            // Si no cambió nada se conserva el índice anterior: así el diseño ya armado sigue valiendo.
            let r = match est.constelacion.indice(&raiz) {
                Some((_, p)) if r.leidos == 0 && r.borrados == 0 && p.recortados == r.recortados && p.sin_acceso == r.sin_acceso && p.recortada == r.recortada && p.archivos.len() == r.archivos.len() => p,
                _ => Arc::new(r),
            };
            est.constelacion.guardar(&raiz, (Instant::now(), r.clone()), &est.carpeta_defecto);
            r
        });
        est.constelacion.calentando.lock().unwrap_or_else(PoisonError::into_inner).remove(&k);
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Lo último guardado en SQLite para esta raíz, sin recorrer el disco (para responder al instante tras reiniciar).
pub fn desde_cache(db: &Path, raiz: &Path) -> Option<Resultado> {
    let archivos = leer_archivos(&conectar(db).ok()?, &raiz.to_string_lossy()).ok()?;
    (!archivos.is_empty()).then(|| {
        let menciones = crate::menciones::detectar(&archivos);
        Resultado { archivos, version: version_nueva(), menciones, ..Default::default() }
    })
}

/// En segundo plano (sin tocar el tiempo de arranque): primero deja listo lo guardado en SQLite y, dos segundos después, lo pone
/// al día con el disco. En ambos casos el diseño de la bóveda queda armado para el primer clic.
pub fn iniciar(est: Arc<crate::Estado>) {
    tokio::spawn(async move {
        let raiz = est.carpeta_defecto.clone();
        let (db, r2) = (est.orq.join("memoria").join("lince.db"), raiz.clone());
        if let Ok(Some(c)) = tokio::task::spawn_blocking(move || desde_cache(&db, &r2)).await {
            let c = Arc::new(c);
            est.constelacion.indices.lock().unwrap_or_else(PoisonError::into_inner).entry(llave(&raiz)).or_insert((Instant::now(), c.clone()));
            crate::apiconst::armar(&est, &raiz, c, false, false, Default::default()).await;
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
        let t0 = Instant::now();
        match refrescar(&est, &raiz).await {
            Ok(r) => {
                crate::registro(&format!("constelación: {} .md al día en {} ms{}", r.archivos.len(), t0.elapsed().as_millis(), if r.recortada { " (bóveda recortada)" } else { "" }));
                crate::apiconst::armar(&est, &raiz, r, false, false, Default::default()).await;
            }
            Err(e) => crate::registro(&format!("constelación: no se pudo indexar: {e}")),
        }
    });
}
#[cfg(test)]
#[path = "constelacion_tests.rs"]
mod tests;
