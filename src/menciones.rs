//! Enlaces implícitos (v20): «menciones sin enlazar», una nota que nombra el título o un alias de otra sin `[[ ]]`. Solo se
//! leen y se dibujan; nada se escribe. De cada nota se guarda una **huella** (hashes de sus palabras y pares de palabras
//! seguidas), así una nota nueva se encuentra mencionada en las viejas sin volver a leerlas.
use crate::constelacion::Archivo;
use std::collections::HashMap;

/// Menciones como mucho por nota y en toda la bóveda.
const POR_NOTA: usize = 12;
const TOTAL: usize = 20_000;
/// Un título que comparten más notas que esto («README», «Plan») no identifica a ninguna.
const MAX_HOMONIMAS: usize = 3;
/// Palabras demasiado comunes para ser, solas, el nombre de una nota.
const VACIAS: &[&str] = &[
    "about", "agents", "avance", "borrador", "changelog", "claude", "config", "configuracion", "contexto", "contributing", "design",
    "docs", "documentacion", "draft", "ejemplo", "estado", "guia", "ideas", "index", "indice", "informe", "inicio", "install",
    "license", "memoria", "memory", "notas", "notes", "overview", "pendientes", "plan", "prompt", "prompts", "proyecto",
    "readme", "referencias", "reporte", "resumen", "setup", "skill", "skills", "spec", "tareas", "template", "tests", "todo",
    "usage", "revision", "analisis", "prueba", "pruebas", "datos", "sistema", "video", "videos", "archivo", "archivos",
    "cambios", "historial", "general", "temas", "lista", "diseño", "objetivo", "resultado", "resultados",
    "development", "configuration", "notifications", "clipboard", "installation", "features", "architecture", "reference",
    "security", "performance", "troubleshooting", "deployment", "settings", "examples", "example", "workflow", "patterns",
    "typography", "animation", "scenes", "colors", "motion", "layout", "assets", "templates", "introduction", "getting",
];

/// Minúsculas y sin tildes (la ñ se conserva: «año» no es «ano»).
fn plegar(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        x => x,
    }
}

/// Las palabras de un texto, normalizadas: todo lo que no es letra o número separa (así «plano» no contiene «plan»).
pub fn palabras(texto: &str) -> Vec<String> {
    texto.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).map(|p| p.chars().map(plegar).collect()).collect()
}

const FNV: (u32, u32) = (0x811c_9dc5, 0x0100_0193);

/// Hash de una palabra ya en minúsculas o no (se pliega aquí): sin crear cadenas.
fn hash_palabra(p: &str) -> u32 {
    let mut h = FNV.0;
    let mut b = [0u8; 4];
    for c in p.chars() {
        for byte in plegar(c).encode_utf8(&mut b).bytes() {
            h = (h ^ u32::from(byte)).wrapping_mul(FNV.1);
        }
    }
    h
}

/// Hash de dos palabras seguidas, a partir de los de cada una.
fn par(a: u32, b: u32) -> u32 {
    (a.rotate_left(7) ^ b).wrapping_mul(FNV.1)
}

/// Acumula la huella de las líneas que cuentan (sin código, cabecera ni enlaces).
#[derive(Default)]
pub struct Huella {
    hashes: Vec<u32>,
    anterior: Option<u32>,
}

impl Huella {
    pub fn linea(&mut self, linea: &str) {
        let limpia = sin_enlaces(linea);
        let mut hubo = false;
        for w in limpia.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
            hubo = true;
            let h = hash_palabra(w);
            self.hashes.push(h);
            if let Some(a) = self.anterior {
                self.hashes.push(par(a, h));
            }
            self.anterior = Some(h);
        }
        if !hubo {
            self.anterior = None; // un renglón en blanco corta las parejas
        }
    }

    pub fn terminar(mut self) -> Vec<u32> {
        self.hashes.sort_unstable();
        self.hashes.dedup();
        self.hashes
    }
}
/// Quita `[[…]]`, `[texto](destino)` y las URL: lo que ya está enlazado no es una mención.
pub fn sin_enlaces(linea: &str) -> std::borrow::Cow<'_, str> {
    if !linea.contains('[') && !linea.contains("http") {
        return linea.into();
    }
    let (mut fuera, mut i) = (String::with_capacity(linea.len()), 0);
    while i < linea.len() {
        let resto = &linea[i..];
        if let Some(r) = resto.strip_prefix("[[")
            && let Some(f) = r.find("]]")
        {
            i += f + 4;
        } else if resto.starts_with('[')
            && let Some(f) = resto.find("](")
            && let Some(c) = resto[f + 2..].find(')')
        {
            i += f + 2 + c + 1;
        } else if resto.starts_with("http://") || resto.starts_with("https://") {
            i += resto.find(char::is_whitespace).unwrap_or(resto.len());
        } else {
            let c = resto.chars().next().unwrap_or(' ');
            fuera.push(c);
            i += c.len_utf8();
            continue;
        }
        fuera.push(' ');
    }
    fuera.into()
}

/// La clave de un título o alias que sirve para buscar menciones, o `None` si es demasiado genérico.
pub fn clave(titulo: &str) -> Option<Vec<String>> {
    let p = palabras(titulo);
    let largo: usize = p.iter().map(|w| w.chars().count()).sum::<usize>() + p.len().saturating_sub(1);
    let numero = |w: &String| w.chars().all(|c| c.is_ascii_digit());
    let comun = |w: &String| w.chars().count() < 4 || VACIAS.contains(&w.as_str()) || numero(w);
    let sirve = match p.len() {
        0 => false,
        1 => largo >= 5 && !comun(&p[0]),
        _ => largo >= 6 && !p.iter().all(comun),
    };
    (sirve && p.len() <= 12).then_some(p)
}

/// Los hashes que una nota debe tener para estar mencionando esa clave.
fn requisitos(p: &[String]) -> Vec<u32> {
    let h: Vec<u32> = p.iter().map(|w| hash_palabra(w)).collect();
    if h.len() == 1 { h } else { h.windows(2).map(|w| par(w[0], w[1])).collect() }
}

/// Un nombre buscado: sus requisitos, las notas que lo llevan, cuántas letras tiene y si es distintivo.
type Buscada<'a> = (Vec<u32>, &'a [usize], usize, bool);

/// `(quién menciona, a quién)` como índices de `archivos`. Prefiere notas del mismo proyecto; fuera de él solo con nombres
/// distintivos (dos palabras u ocho letras) y sin ambigüedad.
pub fn detectar(archivos: &[Archivo]) -> Vec<(u32, u32)> {
    let mut claves: HashMap<Vec<String>, Vec<usize>> = HashMap::new();
    for (i, a) in archivos.iter().enumerate().filter(|(_, a)| !a.vendored) {
        for nombre in std::iter::once(&a.titulo).chain(&a.aliases) {
            if let Some(k) = clave(nombre) {
                let v = claves.entry(k).or_default();
                if v.last() != Some(&i) {
                    v.push(i);
                }
            }
        }
    }
    // Índice invertido: primer requisito → claves que empiezan por él.
    let mut por_inicio: HashMap<u32, Vec<Buscada>> = HashMap::new();
    for (k, notas) in &claves {
        if notas.len() > MAX_HOMONIMAS {
            continue;
        }
        let req = requisitos(k);
        let letras: usize = k.iter().map(|w| w.chars().count()).sum();
        por_inicio.entry(req[0]).or_default().push((req, notas, letras, k.len() > 1 || letras >= 8));
    }
    // Primero se buscan todas las apariciones: un nombre que sale en demasiadas notas es una palabra corriente de esta
    // bóveda (da igual la lista fija) y no identifica a ninguna.
    let comun = (archivos.len() / 40).max(25);
    let mut apariciones: HashMap<*const usize, usize> = HashMap::new();
    let mut crudas: Vec<(usize, *const usize, usize, usize)> = vec![]; // (nota, clave, letras, destino)
    for (i, a) in archivos.iter().enumerate().filter(|(_, a)| !a.vendored) {
        for h in &a.huella {
            for (req, notas, letras, distintiva) in por_inicio.get(h).into_iter().flatten() {
                if !req.iter().all(|r| a.huella.binary_search(r).is_ok()) {
                    continue;
                }
                *apariciones.entry(notas.as_ptr()).or_default() += 1;
                let mias: Vec<usize> = notas.iter().copied().filter(|&n| archivos[n].proyecto == a.proyecto).collect();
                let destino = match mias.as_slice() {
                    [d] => Some(*d),
                    [] if *distintiva && notas.len() == 1 => Some(notas[0]),
                    _ => None,
                };
                if let Some(d) = destino.filter(|&d| d != i) {
                    crudas.push((i, notas.as_ptr(), *letras, d));
                }
            }
        }
    }
    crudas.retain(|c| apariciones[&c.1] <= comun);
    let mut out = vec![];
    for grupo in crudas.chunk_by(|a, b| a.0 == b.0) {
        // Primero las claves más específicas.
        let mut halladas: Vec<(usize, usize)> = grupo.iter().map(|c| (c.2, c.3)).collect();
        halladas.sort_unstable_by(|x, y| y.0.cmp(&x.0).then(x.1.cmp(&y.1)));
        let mut vistos = std::collections::HashSet::new();
        halladas.retain(|h| vistos.insert(h.1));
        out.extend(halladas.iter().take(POR_NOTA).map(|h| (grupo[0].0 as u32, h.1 as u32)));
        if out.len() >= TOTAL {
            out.truncate(TOTAL);
            break;
        }
    }    out
}

/// Las notas cuyo título o alias aparece en un texto suelto (para enlazar las notas de conversación).
pub fn en_texto(archivos: &[Archivo], texto: &str) -> Vec<usize> {
    let mut h = Huella::default();
    texto.lines().for_each(|l| h.linea(l));
    let h = h.terminar();
    let mut halladas: Vec<(usize, usize)> = archivos
        .iter()
        .enumerate()
        .filter(|(_, a)| !a.vendored)
        .filter_map(|(i, a)| {
            let k = std::iter::once(&a.titulo).chain(&a.aliases).filter_map(|n| clave(n)).find(|k| requisitos(k).iter().all(|r| h.binary_search(r).is_ok()))?;
            Some((k.iter().map(|w| w.len()).sum(), i))
        })
        .collect();
    halladas.sort_unstable_by(|x, y| y.0.cmp(&x.0).then(x.1.cmp(&y.1)));
    halladas.into_iter().take(POR_NOTA).map(|x| x.1).collect()
}

#[cfg(test)]
#[path = "menciones_tests.rs"]
mod tests;
