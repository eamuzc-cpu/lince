//! Disposición «cerebral» de la constelación de Archivos (v19.1): las notas llenan de forma pareja el volumen de dos hemisferios;
//! cada proyecto ocupa una región contigua proporcional a sus notas, con aristas ya resueltas (árbol, wikilinks, callosas, etiquetas).
//! Todo es determinista (secuencia R3 + orden alfabético): nada cambia de lugar entre recargas. Sin dependencias de UI.
use crate::constelacion::Archivo;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

pub(crate) type V3 = [f32; 3];

const AUREO: f32 = 2.399_963;

pub fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.to_lowercase().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}
pub(crate) fn suma(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(crate) fn mul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[derive(Debug, Clone)]
pub struct Proyecto {
    pub nombre: String,
    pub n: usize,
    /// Hemisferio donde cae su centro (-1 izquierdo, +1 derecho).
    pub lado: f32,
}

#[derive(Debug, Default)]
pub struct Disposicion {
    pub proyectos: Vec<Proyecto>,
    /// x, y, z, tipo (0 hub de proyecto · 1 hub de carpeta · 2 estrella), proyecto, padre (-1), archivo (-1)
    pub nodos: Vec<[f32; 7]>,
    pub arbol: Vec<[u32; 2]>,
    pub enlaces: Vec<[u32; 2]>,
    /// Enlaces que nadie escribió: nodo, nodo y tipo (0 mención · 1 `related:` · 2 etiqueta compartida).
    pub implicitos: Vec<[u32; 3]>,
    pub calloso: Vec<(u16, u16, u32)>,
    pub tags: Vec<(String, Vec<u32>)>,
    /// Archivos incluidos, en el mismo orden que los índices de `archivo`.
    pub archivos: Vec<usize>,
    pub conexiones: Vec<u32>,
    /// Por archivo: está en la «corteza» (cerca de la superficie).
    pub corteza: Vec<bool>,
    /// Separación media entre estrellas (la UI dimensiona los puntos con ella).
    pub paso: f32,
}

// ---------- el volumen del cerebro ----------
// Cada hemisferio, en coordenadas locales (u = distancia a la línea media, y arriba, z hacia el frente): un elipsoide recortado
// por la fisura (u ≥ FISURA), más estrecho en el polo frontal, con la base plana y un lóbulo temporal que baja por el costado.

pub const FISURA: f32 = 15.0;
const U0: f32 = 66.0;
const AU: f32 = 100.0;
const BY: f32 = 128.0;
const LZ: f32 = 215.0;
/// Caja que contiene un hemisferio: u, y, z.
const CAJA: [[f32; 2]; 3] = [[FISURA, U0 + AU], [-112.0, BY], [-LZ, LZ]];

fn suelo(u: f32, z: f32) -> f32 {
    let temporal = (-((z / LZ - 0.16) / 0.3).powi(2)).exp() * ((u - 36.0) / 60.0).clamp(0.0, 1.0);
    -66.0 - 44.0 * temporal
}

/// Valor del elipsoide (≤1 dentro).
fn elipsoide(u: f32, y: f32, z: f32) -> f32 {
    let ancho = AU * (1.0 - 0.2 * (z / LZ).max(0.0).powi(2));
    ((u - U0) / ancho).powi(2) + (y / BY).powi(2) + (z / LZ).powi(2)
}

fn dentro_local(u: f32, y: f32, z: f32) -> bool {
    u >= FISURA && y >= suelo(u, z) && elipsoide(u, y, z) <= 1.0
}

/// ¿Está el punto dentro del cerebro (cualquiera de los dos hemisferios)?
#[cfg(test)]
fn dentro(p: V3) -> bool {
    dentro_local(p[0].abs(), p[1], p[2])
}

/// El punto o, si se salió, el más cercano en la línea hacia el centro de su hemisferio (`lado` ±1) que queda dentro.
fn meter(p: V3, lado: f32) -> V3 {
    let q = [p[0] * lado, p[1], p[2]];
    if dentro_local(q[0], q[1], q[2]) {
        return p;
    }
    let centro = [U0, 0.0, 0.0];
    let hacia = |m: f32| suma(centro, mul(suma(q, mul(centro, -1.0)), m));
    let (mut a, mut b) = (0.0f32, 1.0f32);
    for _ in 0..14 {
        let m = (a + b) / 2.0;
        let r = hacia(m);
        if dentro_local(r[0], r[1], r[2]) { a = m } else { b = m }
    }
    let r = hacia(a);
    [r[0] * lado, r[1], r[2]]
}

/// Desorden orgánico: cada nota se corre 0,3–0,5 pasos en una dirección que sale de su ruta (siempre la misma). `amplitud`
/// (0–1) recorta el tramo extra: con pocas notas el paso es enorme y más desorden dejaría huecos en el cerebro.
fn temblor(ruta: &str, paso: f32, amplitud: f32) -> V3 {
    let h = fnv(ruta);
    let tramo = |d: u32| ((h >> d) & 0xffff) as f32 / 65535.0;
    let (z, th) = (2.0 * tramo(0) - 1.0, std::f32::consts::TAU * tramo(24));
    let r = (1.0 - z * z).max(0.0).sqrt();
    mul([r * th.cos(), r * th.sin(), z], paso * (0.3 + 0.2 * tramo(44) * amplitud))
}

/// Separa solo las parejas que quedaron a menos de `minimo` (el desorden no puede dejar dos notas encimadas). La rejilla es
/// densa (listas enlazadas por celda): es la fase más pesada con miles de notas.
fn separar(v: &mut [V3], lados: &[f32], minimo: f32) {
    if v.is_empty() || minimo <= 0.0 {
        return;
    }
    let ancho = CAJA[0][1];
    let caja = [[-ancho, ancho], CAJA[1], CAJA[2]];
    let dims = caja.map(|c| ((c[1] - c[0]) / minimo) as usize + 1);
    let celda = |p: &V3| [0, 1, 2].map(|e| (((p[e] - caja[e][0]) / minimo).max(0.0) as usize).min(dims[e] - 1));
    let (mut cabeza, mut sigue) = (vec![u32::MAX; dims.iter().product()], vec![u32::MAX; v.len()]);
    for _ in 0..8 {
        cabeza.fill(u32::MAX);
        for (i, p) in v.iter().enumerate() {
            let c = celda(p);
            let k = (c[0] * dims[1] + c[1]) * dims[2] + c[2];
            sigue[i] = cabeza[k];
            cabeza[k] = i as u32;
        }
        let mut choques = 0usize;
        for i in 0..v.len() {
            let c = celda(&v[i]);
            let rango = |e: usize| c[e].saturating_sub(1)..(c[e] + 2).min(dims[e]);
            for x in rango(0) {
                for y in rango(1) {
                    for z in rango(2) {
                        let mut j = cabeza[(x * dims[1] + y) * dims[2] + z];
                        while j != u32::MAX {
                            let k = j as usize;
                            j = sigue[k];
                            if k <= i {
                                continue;
                            }
                            let d = suma(v[i], mul(v[k], -1.0));
                            let l2 = dot(d, d);
                            if l2 >= minimo * minimo {
                                continue;
                            }
                            // Encimadas del todo: se separan en una dirección fija.
                            let l = l2.sqrt();
                            let dir = if l > 1e-3 { mul(d, 1.0 / l) } else { [0.0, 1.0, 0.0] };
                            let empuje = mul(dir, (minimo - l) * 0.55);
                            v[i] = meter(suma(v[i], empuje), lados[i]);
                            v[k] = meter(suma(v[k], mul(empuje, -1.0)), lados[k]);
                            choques += 1;
                        }
                    }
                }
            }
        }
        if choques == 0 {
            break;
        }
    }
}

/// Posición sobre una curva de Hilbert fija en el espacio del cerebro (Skilling, 7 bits): puntos seguidos están juntos y, como
/// la curva no depende de las notas, al sumar unas cuantas las demás apenas se corren a lo largo de ella.
fn hilbert(p: &V3) -> u64 {
    let q = |x: f32, desde: f32| (((x - desde) / 4.0).max(0.0) as u32).min(127);
    let mut x = [q(p[0], -CAJA[0][1]), q(p[1], CAJA[1][0]), q(p[2], CAJA[2][0])];
    let mut b = 64u32;
    while b > 1 {
        let resto = b - 1;
        for i in 0..3 {
            if x[i] & b != 0 {
                x[0] ^= resto;
            } else {
                let t = (x[0] ^ x[i]) & resto;
                x[0] ^= t;
                x[i] ^= t;
            }
        }
        b >>= 1;
    }
    x[1] ^= x[0];
    x[2] ^= x[1];
    let mut t = 0;
    let mut b = 64u32;
    while b > 1 {
        if x[2] & b != 0 {
            t ^= b - 1;
        }
        b >>= 1;
    }
    (0..7).rev().fold(0u64, |h, bit| x.iter().fold(h, |h, v| (h << 1) | u64::from(((v ^ t) >> bit) & 1)))
}
/// `n` puntos repartidos de forma pareja por un hemisferio, siempre los mismos: secuencia de baja discrepancia R3 y unas pasadas
/// de repulsión entre vecinos. Devuelve coordenadas locales (u = distancia a la línea media) y el volumen del hemisferio.
fn muestrear(n: usize) -> (Vec<V3>, f32) {
    const G: f64 = 1.220_744_084_605_759_5;
    let alfa = [1.0 / G, 1.0 / (G * G), 1.0 / (G * G * G)];
    let en = |k: usize, eje: usize| CAJA[eje][0] + (0.5 + alfa[eje] * k as f64).fract() as f32 * (CAJA[eje][1] - CAJA[eje][0]);
    let (mut v, mut probados, mut hallados) = (Vec::with_capacity(n), 0usize, 0usize);
    // Al menos 4000 intentos: así el volumen estimado no depende de `n`.
    while v.len() < n || probados < 4000 {
        probados += 1;
        let p = [en(probados, 0), en(probados, 1), en(probados, 2)];
        if dentro_local(p[0], p[1], p[2]) {
            hallados += 1;
            if v.len() < n {
                v.push(p);
            }
        }
    }
    let volumen = hallados as f32 / probados as f32 * CAJA.iter().map(|c| c[1] - c[0]).product::<f32>();
    let radio = (volumen / n.max(1) as f32).cbrt() * 0.98;
    let vueltas = if n < 100 { 60 } else if n < 600 { 25 } else { 12 };
    let lados = CAJA.map(|c| ((c[1] - c[0]) / radio) as usize + 1);
    let celda = |p: &V3| [0, 1, 2].map(|e| (((p[e] - CAJA[e][0]) / radio).max(0.0) as usize).min(lados[e] - 1));
    for _ in 0..vueltas {
        let mut rejilla: Vec<Vec<V3>> = vec![vec![]; lados.iter().product()];
        for p in &v {
            let c = celda(p);
            rejilla[(c[0] * lados[1] + c[1]) * lados[2] + c[2]].push(*p);
        }
        let empujes: Vec<V3> = v
            .iter()
            .map(|p| {
                let c = celda(p);
                let rango = |e: usize| c[e].saturating_sub(1)..(c[e] + 2).min(lados[e]);
                let mut f = [0.0f32; 3];
                for x in rango(0) {
                    for y in rango(1) {
                        for z in rango(2) {
                            for &q in &rejilla[(x * lados[1] + y) * lados[2] + z] {
                                let d = suma(*p, mul(q, -1.0));
                                let l2 = dot(d, d);
                                if l2 < radio * radio && l2 > 1e-8 {
                                    let l = l2.sqrt();
                                    f = suma(f, mul(d, (radio - l) / l * 0.3));
                                }
                            }
                        }
                    }
                }
                f
            })
            .collect();
        for (p, f) in v.iter_mut().zip(empujes) {
            *p = meter(suma(*p, f), 1.0);
        }
    }
    (v, volumen)
}

/// Reparte `huecos` entre grupos consecutivos de tamaños `pesos` cortando una y otra vez por el eje más largo: cada grupo queda
/// en una caja compacta (una región contigua). Dónde se corta la lista se decide con los tamaños redondeados a escalones de
/// ×1,5: sumar unas notas a un grupo no cambia el árbol de cortes (que reordenaría las regiones vecinas), solo corre la frontera.
fn repartir(huecos: &mut [V3], pesos: &[usize]) {
    if pesos.len() < 2 {
        return;
    }
    let escalon = |p: usize| 1.5f32.powi((p.max(1) as f32).ln().div_euclid(1.5f32.ln()) as i32);
    let mitad: f32 = pesos.iter().map(|&p| escalon(p)).sum::<f32>() / 2.0;
    let (mut corte, mut mejor, mut suma_escalones) = (1, f32::MAX, 0.0);
    for k in 1..pesos.len() {
        suma_escalones += escalon(pesos[k - 1]);
        if (suma_escalones - mitad).abs() <= mejor {
            (corte, mejor) = (k, (suma_escalones - mitad).abs());
        }
    }
    let extension = |e: usize| {
        let (lo, hi) = huecos.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p[e]), hi.max(p[e])));
        hi - lo
    };
    let eje = (0..3).max_by(|&a, &b| extension(a).total_cmp(&extension(b))).unwrap_or(2);
    huecos.sort_by(|a, b| a[eje].total_cmp(&b[eje]).then(a[(eje + 1) % 3].total_cmp(&b[(eje + 1) % 3])));
    let (izq, der) = huecos.split_at_mut(pesos[..corte].iter().sum());
    repartir(izq, &pesos[..corte]);
    repartir(der, &pesos[corte..]);
}

/// Cuántas notas van al hemisferio izquierdo: hasta el límite de proyecto más cercano a la mitad (así ninguno cruza la fisura);
/// si un proyecto gigante lo desequilibra más de un 20 %, se parte por la mitad exacta.
fn corte_hemisferios(pesos: &[usize]) -> usize {
    let total: usize = pesos.iter().sum();
    let limite = pesos.iter().scan(0, |a, &p| { *a += p; Some(*a) }).chain([0]).min_by_key(|&a| a.abs_diff(total / 2)).unwrap_or(0);
    if limite.abs_diff(total / 2) * 10 > total { total / 2 } else { limite }
}
/// Puntos sobre la superficie de la envolvente (no son notas): la UI los dibuja tenues para que se lea un cerebro siempre. Se
/// quedan los que caen en los «surcos» (el cero de un giroide, que da líneas sinuosas como pliegues) y unos pocos sueltos.
pub fn piel() -> &'static [f32] {
    static PIEL: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    PIEL.get_or_init(calcular_piel)
}

fn calcular_piel() -> Vec<f32> {
    const N: usize = 11000;
    const K: f32 = std::f32::consts::TAU / 82.0;
    let c = [U0, -4.0, 0.0f32];
    let mut v = vec![];
    for k in 0..N {
        // Espiral de Fibonacci: direcciones parejas, sin bandas.
        let y = 1.0 - 2.0 * (k as f32 + 0.5) / N as f32;
        let (r, th) = ((1.0 - y * y).sqrt(), k as f32 * AUREO);
        let d = [r * th.cos() * AU, y * BY, r * th.sin() * LZ];
        let (mut lo, mut hi) = (0.0f32, 1.6f32);
        for _ in 0..18 {
            let m = (lo + hi) / 2.0;
            if dentro_local(c[0] + d[0] * m, c[1] + d[1] * m, c[2] + d[2] * m) { lo = m } else { hi = m }
        }
        let p = [c[0] + d[0] * lo, c[1] + d[1] * lo, c[2] + d[2] * lo].map(|x| (x * 10.0).round() / 10.0);
        for (lado, fase) in [(-1.0f32, 0.0f32), (1.0, 2.1)] {
            let (a, b, e) = (p[0] * K + fase, p[1] * K * 1.15 + fase, p[2] * K * 0.9);
            let giroide = a.sin() * b.cos() + b.sin() * e.cos() + e.sin() * a.cos();
            if giroide.abs() < 0.13 || k % 37 == 0 {
                v.extend([lado * p[0], p[1], p[2]]);
            }
        }
    }
    v
}
/// Carpeta y subcarpeta (dentro del proyecto) de una nota.
fn grupo_de(a: &Archivo) -> (String, String) {
    let mut it = a.carpeta.split('/').filter(|s| !s.is_empty()).skip(1);
    (it.next().unwrap_or("").to_string(), it.next().unwrap_or("").to_string())
}

/// Normaliza una referencia de enlace para buscarla: sin extensión, `/`, minúsculas.
fn clave_ref(s: &str) -> String {
    s.replace('\\', "/").trim_end_matches(".md").to_lowercase()
}

/// Las notas que participan: todas, salvo las de terceros si no se piden.
fn elegibles(archivos: &[Archivo], terceros: bool) -> Vec<usize> {
    (0..archivos.len()).filter(|&i| terceros || !archivos[i].vendored).collect()
}

/// Ruta de una nota dentro de la raíz, con `/`.
fn relativa(a: &Archivo) -> String {
    if a.carpeta.is_empty() { a.nombre.clone() } else { format!("{}/{}", a.carpeta, a.nombre) }
}

/// Referencias (`refs` de cada nota) resueltas entre las de `incluidos`: por ruta relativa y por nombre (prefiriendo el mismo
/// proyecto).
fn enlaces_de(archivos: &[Archivo], incluidos: &[usize], refs: fn(&Archivo) -> &[String]) -> Vec<(usize, usize)> {
    let mut por_nombre: HashMap<String, Vec<usize>> = HashMap::new();
    let mut por_ruta: HashMap<String, usize> = HashMap::new();
    for &i in incluidos {
        let a = &archivos[i];
        por_nombre.entry(a.nombre.trim_end_matches(".md").to_lowercase()).or_default().push(i);
        por_ruta.insert(clave_ref(&relativa(a)), i);
    }
    let resolver = |de: usize, destino: &str| -> Option<usize> {
        let d = clave_ref(destino);
        if let Some(&i) = por_ruta.get(&d) {
            return Some(i);
        }
        // Relativa a la carpeta del archivo que enlaza.
        let carpeta = &archivos[de].carpeta;
        if !carpeta.is_empty() && let Some(&i) = por_ruta.get(&clave_ref(&format!("{carpeta}/{d}"))) {
            return Some(i);
        }
        let stem = d.rsplit('/').next().unwrap_or(&d);
        let cands = por_nombre.get(stem)?;
        cands.iter().copied().filter(|&c| c != de).min_by_key(|&c| (archivos[c].proyecto != archivos[de].proyecto, archivos[c].carpeta.len()))
    };
    let mut pares = vec![];
    for &i in incluidos {
        for w in refs(&archivos[i]) {
            if let Some(j) = resolver(i, w) && i != j {
                pares.push((i, j));
            }
        }
    }
    pares
}

/// «Máximo de nodos»: qué notas importan más.
#[derive(Debug, Default, Clone)]
pub struct Recorte {
    /// 0 = sin límite.
    pub max: usize,
    /// Proyecto de la pestaña activa.
    pub proyecto: Option<String>,
    /// Rutas absolutas tocadas en la sesión (ver `clave_abs`).
    pub tocadas: HashSet<String>,
    /// Rutas relativas pedidas por el buscador: entran siempre.
    pub fijas: HashSet<String>,
}

/// Clave de una ruta absoluta para comparar en Windows.
pub fn clave_abs(ruta: &str) -> String {
    ruta.replace('\\', "/").to_lowercase()
}

/// (visibles, ocultas). Con más notas que el máximo quedan las fijadas, las tocadas y luego por puntaje: más enlaces, más
/// recientes y del proyecto de la pestaña.
pub fn recortar(archivos: &[Archivo], terceros: bool, r: &Recorte) -> (Vec<usize>, Vec<usize>) {
    let todas = elegibles(archivos, terceros);
    if r.max == 0 || todas.len() <= r.max {
        return (todas, vec![]);
    }
    let mut enlaces: HashMap<usize, u32> = HashMap::new();
    for (a, b) in enlaces_de(archivos, &todas, |a| &a.wikilinks) {
        *enlaces.entry(a).or_default() += 1;
        *enlaces.entry(b).or_default() += 1;
    }
    let mut por_fecha = todas.clone();
    por_fecha.sort_by_key(|&i| archivos[i].mtime_ns);
    let recencia: HashMap<usize, f32> = por_fecha.iter().enumerate().map(|(k, &i)| (i, k as f32 / todas.len() as f32)).collect();
    let puntaje = |i: usize| -> f32 {
        let a = &archivos[i];
        let mut p = (enlaces.get(&i).copied().unwrap_or(0) as f32).ln_1p() * 3.0 + recencia[&i] * 4.0;
        if r.proyecto.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(&a.proyecto)) {
            p += 3.0;
        }
        if r.tocadas.contains(&clave_abs(&a.ruta)) {
            p += 1.0e6;
        }
        if r.fijas.contains(&relativa(a).to_lowercase()) {
            p += 1.0e9;
        }
        p
    };
    let mut orden: Vec<(f32, usize)> = todas.iter().map(|&i| (puntaje(i), i)).collect();
    orden.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut visibles: Vec<usize> = orden.iter().take(r.max).map(|x| x.1).collect();
    let mut ocultas: Vec<usize> = orden.iter().skip(r.max).map(|x| x.1).collect();
    visibles.sort_unstable();
    ocultas.sort_unstable();
    (visibles, ocultas)
}

/// Lo que el buscador necesita de las notas que no se dibujan.
pub fn ocultas_json(archivos: &[Archivo], ocultas: &[usize]) -> Value {
    json!(ocultas.iter().map(|&i| json!({"r": relativa(&archivos[i]), "t": crate::secretos::redactar(&archivos[i].titulo)})).collect::<Vec<_>>())
}

#[cfg(test)]
pub fn disponer(archivos: &[Archivo], terceros: bool) -> Disposicion {
    disponer_de(archivos, &elegibles(archivos, terceros), &[])
}

/// `menciones`: (quién menciona, a quién) como índices de `archivos` (ver `menciones::detectar`).
pub fn disponer_de(archivos: &[Archivo], incluidos: &[usize], menciones: &[(u32, u32)]) -> Disposicion {
    let mut por_proy: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
    for &i in incluidos {
        let nombre = &archivos[i].proyecto;
        por_proy.entry((nombre.to_lowercase(), nombre.clone())).or_default().push(i);
    }
    let idx_proy: HashMap<&str, usize> = por_proy.keys().enumerate().map(|(i, k)| (k.1.as_str(), i)).collect();
    let pares = enlaces_de(archivos, incluidos, |a| &a.wikilinks);
    // Un hueco del volumen por nota. Se reparten por regiones: hemisferio → proyecto → carpeta → subcarpeta → nota, siempre en
    // orden alfabético, para que al sumar notas las demás se muevan poco.
    let pesos: Vec<usize> = por_proy.values().map(Vec::len).collect();
    let izquierda = corte_hemisferios(&pesos);
    // Los dos hemisferios son independientes: se muestrean a la vez.
    let derecha = incluidos.len() - izquierda;
    let ((mut izq, volumen), (mut der, _)) = std::thread::scope(|s| {
        let otro = s.spawn(move || muestrear(derecha));
        let este = muestrear(izquierda);
        (este, otro.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
    });
    // Los proyectos de cada lado (un gigante partido aporta una parte a cada uno).
    let (mut pesos_izq, mut pesos_der, mut antes) = (vec![], vec![], 0);
    for &p in &pesos {
        let a = izquierda.saturating_sub(antes).min(p);
        if a > 0 { pesos_izq.push(a) }
        if p > a { pesos_der.push(p - a) }
        antes += p;
    }
    repartir(&mut izq, &pesos_izq);
    repartir(&mut der, &pesos_der);
    let mut huecos: Vec<V3> = izq.iter().map(|p| [-p[0], p[1], p[2]]).chain(der).collect();
    let paso = if incluidos.is_empty() { 0.0 } else { (2.0 * volumen / incluidos.len() as f32).cbrt() };
    let mut d = Disposicion { paso, ..Default::default() };
    let mut nodo_de_archivo: HashMap<usize, u32> = HashMap::new();
    let mut libre = 0usize;
    let centro = |v: &[V3]| mul(v.iter().fold([0.0; 3], |a, &b| suma(a, b)), 1.0 / v.len().max(1) as f32);
    let mut lados: Vec<f32> = Vec::with_capacity(huecos.len());
    let mut ordenes: Vec<Vec<usize>> = vec![];
    let amplitud = (incluidos.len() as f32 / 400.0).min(1.0);
    for lista in por_proy.values() {
        let mut orden = lista.clone();
        orden.sort_by_cached_key(|&i| {
            let (g, sg) = grupo_de(&archivos[i]);
            (g.to_lowercase(), sg.to_lowercase(), archivos[i].ruta.to_lowercase())
        });
        let mis = &mut huecos[libre..libre + orden.len()];
        libre += orden.len();
        // Dentro de la región del proyecto: carpetas, subcarpetas y notas, cada una compacta.
        let claves: Vec<(String, String)> = orden.iter().map(|&i| grupo_de(&archivos[i])).collect();
        let tramos = |a: usize, b: usize, igual: &dyn Fn(usize, usize) -> bool| -> Vec<usize> {
            let mut v: Vec<usize> = vec![];
            for x in a..b {
                match v.last_mut() { Some(n) if igual(x - 1, x) => *n += 1, _ => v.push(1) }
            }
            v
        };
        let carpetas = tramos(0, orden.len(), &|x, y| claves[x].0 == claves[y].0);
        // Carpetas, subcarpetas y notas (en ese orden) toman tramos seguidos de una curva fija: cada una queda junta y, al crear
        // una carpeta, las demás solo se corren a lo largo de ella (con cortes por carpeta se reordenaba el proyecto entero).
        mis.sort_by_cached_key(hilbert);        // El lado de cada nota se anota ya reordenada y antes del desorden (que no debe cruzarla de hemisferio).
        lados.extend(mis.iter().map(|p| if p[0] < 0.0 { -1.0f32 } else { 1.0 }));
        // Racimos y desorden: cada carpeta se recoge un poco hacia su centro (como mucho ~0,5 pasos) y el desorden de cada nota
        // nunca la aleja de él, así entre carpetas hermanas queda un surco. Con una sola carpeta, solo desorden.
        let mut a = 0;
        for &n in &carpetas {
            let c = centro(&mis[a..a + n]);
            for (p, &i) in mis[a..a + n].iter_mut().zip(&orden[a..a + n]) {
                let mut desorden = temblor(&archivos[i].ruta, paso, amplitud);
                let v = suma(c, mul(*p, -1.0));
                let l = dot(v, v).sqrt();
                if carpetas.len() > 1 && l > 1e-3 {
                    let dentro = mul(v, 1.0 / l);
                    *p = suma(*p, mul(dentro, (l * 0.34).min(paso * 0.52 * amplitud)));
                    desorden = suma(desorden, mul(dentro, -dot(desorden, dentro).min(0.0) * amplitud));
                }
                *p = suma(*p, desorden);
            }
            a += n;
        }
        ordenes.push(orden);
    }
    for (p, &lado) in huecos.iter_mut().zip(&lados) {
        *p = meter(*p, lado);
    }
    separar(&mut huecos, &lados, paso * 0.46);
    let mut libre = 0usize;
    for (pi, (((_, nombre), _), orden)) in por_proy.iter().zip(&ordenes).enumerate() {
        let mis = &huecos[libre..libre + orden.len()];
        libre += orden.len();
        let medio = centro(mis);
        d.proyectos.push(Proyecto { nombre: nombre.clone(), n: orden.len(), lado: if medio[0] < 0.0 { -1.0 } else { 1.0 } });
        let nuevo = |d: &mut Disposicion, p: V3, tipo: f32, padre: i32, archivo: i32| -> u32 {
            let r = |x: f32| (x * 10.0).round() / 10.0;
            d.nodos.push([r(p[0]), r(p[1]), r(p[2]), tipo, pi as f32, padre as f32, archivo as f32]);
            u32::try_from(d.nodos.len() - 1).unwrap_or(u32::MAX)
        };
        let hub = nuevo(&mut d, medio, 0.0, -1, -1);
        // Hubs de carpeta (y de subcarpeta en proyectos grandes) en el centro de sus notas.
        let grupos: Vec<(String, String)> = orden.iter().map(|&i| grupo_de(&archivos[i])).collect();
        let tramo = |desde: usize, igual: &dyn Fn(usize) -> bool| (desde..orden.len()).take_while(|&k| igual(k)).count();
        let mut k = 0;
        while k < orden.len() {
            let g = &grupos[k].0;
            let n = tramo(k, &|x| &grupos[x].0 == g);
            let mut padre_g = hub;
            if !g.is_empty() && n >= 3 {
                padre_g = nuevo(&mut d, centro(&mis[k..k + n]), 1.0, hub as i32, -1);
                d.arbol.push([hub, padre_g]);
            }
            let fin = k + n;
            while k < fin {
                let sg = &grupos[k].1;
                let m = tramo(k, &|x| x < fin && &grupos[x].1 == sg);
                let mut padre = padre_g;
                if orden.len() > 30 && !sg.is_empty() && m >= 3 && padre_g != hub {
                    padre = nuevo(&mut d, centro(&mis[k..k + m]), 1.0, padre_g as i32, -1);
                    d.arbol.push([padre_g, padre]);
                }
                for x in k..k + m {
                    let i = orden[x];
                    let na = u32::try_from(d.archivos.len()).unwrap_or(u32::MAX);
                    d.archivos.push(i);
                    let p = mis[x];
                    d.corteza.push(elipsoide(p[0].abs(), p[1], p[2]) > 0.66 || p[1] < suelo(p[0].abs(), p[2]) + 14.0);
                    let id = nuevo(&mut d, p, 2.0, padre as i32, na as i32);
                    nodo_de_archivo.insert(i, id);
                    d.arbol.push([padre, id]);
                }
                k += m;
            }
        }
    }
    // Aristas de enlace ya resueltas a nodos, y fibras callosas agregadas por pareja de proyectos.
    let mut conex = vec![0u32; d.archivos.len()];
    let mut calloso: HashMap<(u16, u16), u32> = HashMap::new();
    for (i, j) in pares {
        let (Some(&a), Some(&b)) = (nodo_de_archivo.get(&i), nodo_de_archivo.get(&j)) else { continue };
        d.enlaces.push([a, b]);
        conex[d.nodos[a as usize][6] as usize] += 1;
        conex[d.nodos[b as usize][6] as usize] += 1;
        let (pa, pb) = (idx_proy[archivos[i].proyecto.as_str()] as u16, idx_proy[archivos[j].proyecto.as_str()] as u16);
        if pa != pb {
            *calloso.entry((pa.min(pb), pa.max(pb))).or_default() += 1;
        }
    }
    d.conexiones = conex;
    // Implícitos: sin repetir lo ya enlazado (en cualquier sentido). No suman a `conexiones`.
    let mut vistos: HashSet<(u32, u32)> = d.enlaces.iter().map(|&[a, b]| (a.min(b), a.max(b))).collect();
    let mut implicito = |d: &mut Disposicion, i: usize, j: usize, tipo: u32| {
        let (Some(&a), Some(&b)) = (nodo_de_archivo.get(&i), nodo_de_archivo.get(&j)) else { return };
        if a != b && vistos.insert((a.min(b), a.max(b))) {
            d.implicitos.push([a, b, tipo]);
        }
    };
    for &(i, j) in menciones {
        implicito(&mut d, i as usize, j as usize, 0);
    }
    for (i, j) in enlaces_de(archivos, incluidos, |a| &a.relacionados) {
        implicito(&mut d, i, j, 1);
    }
    // Etiquetas que comparten pocas notas (en cadena, nunca todas contra todas; las de cientos de notas no dicen nada).
    let mut por_etiqueta: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for &i in incluidos {
        for t in &archivos[i].tags {
            por_etiqueta.entry(t).or_default().push(i);
        }
    }
    for notas in por_etiqueta.values().filter(|v| (2..=6).contains(&v.len())) {
        for w in notas.windows(2) {
            implicito(&mut d, w[0], w[1], 2);
        }
    }
    let mut c: Vec<_> = calloso.into_iter().map(|((a, b), n)| (a, b, n)).collect();
    c.sort();
    d.calloso = c;
    // Etiquetas compartidas por ≥2 notas (la UI las dibuja como estrella hacia un centroide, nunca todos contra todos).
    let mut tags: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for &i in incluidos {
        if let Some(&n) = nodo_de_archivo.get(&i) {
            for t in &archivos[i].tags {
                tags.entry(t.clone()).or_default().push(n);
            }
        }
    }
    let mut tags: Vec<(String, Vec<u32>)> = tags.into_iter().filter(|(_, v)| v.len() >= 2).collect();
    tags.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
    tags.truncate(80);
    d.tags = tags;
    d
}
/// JSON compacto para la UI. Extractos y títulos pasan por `secretos::redactar`.
pub fn a_json(d: &Disposicion, archivos: &[Archivo], raiz: &str) -> Value {
    let rel = |a: &Archivo| if a.carpeta.is_empty() { a.nombre.clone() } else { format!("{}/{}", a.carpeta, a.nombre) };
    let _ = raiz;
    json!({
        "proyectos": d.proyectos.iter().map(|t| json!({
            "n": t.nombre, "c": t.n, "lado": t.lado, "hue": (fnv(&t.nombre) % 360) as u32,
        })).collect::<Vec<_>>(),
        "paso": d.paso,
        "piel": piel(),
        "nodos": d.nodos,
        "archivos": d.archivos.iter().enumerate().map(|(k, &i)| {
            let a = &archivos[i];
            json!({"r": rel(a), "t": crate::secretos::redactar(&a.titulo), "x": crate::secretos::redactar(&a.extracto), "p": a.palabras,
                   "m": a.mtime_ns / 1_000_000_000, "g": a.tags, "v": i32::from(a.vendored), "k": d.conexiones.get(k).copied().unwrap_or(0), "s": i32::from(d.corteza.get(k).copied().unwrap_or(false))})
        }).collect::<Vec<_>>(),
        "arbol": d.arbol, "enlaces": d.enlaces, "implicitos": d.implicitos, "calloso": d.calloso, "tags": d.tags,
    })
}

#[cfg(test)]
#[path = "constelacion_layout_tests.rs"]
mod tests;
