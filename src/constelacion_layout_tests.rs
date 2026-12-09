//! Tests del layout de la constelación de Archivos.
use super::*;
use std::collections::HashSet;

fn arch(ruta: &str, wl: &[&str]) -> Archivo {
    let partes: Vec<&str> = ruta.split('/').collect();
    let (nombre, carpeta) = (partes[partes.len() - 1].to_string(), partes[..partes.len() - 1].join("/"));
    Archivo {
        ruta: format!("C:/b/{ruta}"), raiz: "C:/b".into(), proyecto: if partes.len() > 1 { partes[0].into() } else { "(raíz)".into() },
        carpeta, nombre, mtime_ns: 1, size: 1, palabras: 10, titulo: "T".into(), extracto: String::new(),
        wikilinks: wl.iter().map(|s| s.to_string()).collect(), tags: vec![], vendored: ruta.contains("externos/"), ..Default::default()
    }
}

fn muestra() -> Vec<Archivo> {
    let mut v = vec![];
    for i in 0..120 {
        v.push(arch(&format!("QA/docs/a{}/n{i}.md", i % 5), &[&format!("n{}", (i + 1) % 120)]));
    }
    for i in 0..40 {
        v.push(arch(&format!("Tienda/p{}/m{i}.md", i % 3), &["n3"]));
    }
    for p in ["delta", "repos", "nodo", "calc", "web"] {
        for i in 0..8 {
            v.push(arch(&format!("{p}/x{i}.md"), &[]));
        }
    }
    for i in 0..6 {
        v.push(arch(&format!("solo{i}/uno.md"), &[]));
    }
    v.push(arch("externos/lib/CHANGELOG.md", &[]));
    v
}

/// Bóveda sintética de `n` notas: un proyecto grande, cuatro medianos y una cola de proyectos chicos (la forma real).
fn boveda(n: usize) -> Vec<Archivo> {
    let mut v = Vec::with_capacity(n);
    let mut p = 0;
    while v.len() < n {
        let tam = match p {
            0 => n / 2,
            1..=4 => n / 12,
            _ => 6,
        }
        .clamp(1, n - v.len());
        for k in 0..tam {
            let i = v.len();
            v.push(arch(&format!("P{p:02}/c{}/s{}/n{i}.md", k % 5, k % 3), &[&format!("n{}", i + 1)]));
        }
        p += 1;
    }
    v
}

fn estrellas(d: &Disposicion) -> Vec<V3> {
    d.nodos.iter().filter(|n| n[3] == 2.0).map(|n| [n[0], n[1], n[2]]).collect()
}

fn distancia(a: V3, b: V3) -> f32 {
    let d = suma(a, mul(b, -1.0));
    dot(d, d).sqrt()
}

// ---------- cobertura de la rejilla ----------

/// Lado de celda de la rejilla de cobertura, en unidades de `paso`. Medido sobre el layout actual (FISURA 15): con 1.25
/// N=40 se queda en 78%, con 1.5 el control de 5 bolas se dispara (73%) y 1.35 da 93.3% (N=40) y 98.5% (N=2378) con
/// controles de 40% y 0.9%. Si cambia el volumen del cerebro hay que volver a medirlo.
const K_CELDA: f32 = 1.35;

/// Caja del volumen: `CAJA` usa u ≥ FISURA y el muestreo abarca ±(U0+AU) en X.
const CAJA_MUNDO: [[f32; 2]; 3] = [[-CAJA[0][1], CAJA[0][1]], [CAJA[1][0], CAJA[1][1]], [CAJA[2][0], CAJA[2][1]]];

/// Fracción de celdas de lado `lado` cuyo centro cae dentro del cerebro y que tienen al menos un punto.
fn cobertura(puntos: &[V3], lado: f32) -> f32 {
    let celda = |p: V3| {
        [
            ((p[0] - CAJA_MUNDO[0][0]) / lado).floor() as i32,
            ((p[1] - CAJA_MUNDO[1][0]) / lado).floor() as i32,
            ((p[2] - CAJA_MUNDO[2][0]) / lado).floor() as i32,
        ]
    };
    let ocupadas: HashSet<[i32; 3]> = puntos.iter().map(|&p| celda(p)).collect();
    let (mut interiores, mut llenas) = (0usize, 0usize);
    let rango = |e: usize| 0..(((CAJA_MUNDO[e][1] - CAJA_MUNDO[e][0]) / lado).ceil() as i32);
    for i in rango(0) {
        for j in rango(1) {
            for k in rango(2) {
                let c = [
                    CAJA_MUNDO[0][0] + (i as f32 + 0.5) * lado,
                    CAJA_MUNDO[1][0] + (j as f32 + 0.5) * lado,
                    CAJA_MUNDO[2][0] + (k as f32 + 0.5) * lado,
                ];
                if !dentro(c) {
                    continue;
                }
                interiores += 1;
                if ocupadas.contains(&[i, j, k]) {
                    llenas += 1;
                }
            }
        }
    }
    assert!(interiores > 0, "la rejilla no tiene celdas interiores");
    llenas as f32 / interiores as f32
}

/// Control: `n` puntos metidos en 5 bolas pequeñas (radio 0.2·paso) dentro del cerebro.
fn bolas(n: usize, paso: f32) -> Vec<V3> {
    let centros: [V3; 5] = [[-92.0, 6.0, -58.0], [-118.0, 34.0, 72.0], [-52.0, -34.0, 118.0], [84.0, 2.0, -96.0], [112.0, 44.0, 38.0]];
    let r = 0.2 * paso;
    let por_bola = (n / 5).max(1) as f32;
    (0..n)
        .map(|k| {
            let c = centros[k % 5];
            let i = (k / 5) as f32;
            let y = 1.0 - 2.0 * ((i + 0.5) / por_bola);
            let anillo = (1.0 - y * y).max(0.0).sqrt();
            let t = i * 2.399_963;
            [c[0] + r * anillo * t.cos(), c[1] + r * y, c[2] + r * anillo * t.sin()]
        })
        .collect()
}

#[test]
fn es_determinista_y_deja_fuera_los_de_terceros_salvo_que_se_pidan() {
    let v = muestra();
    let (a, b) = (disponer(&v, false), disponer(&v, false));
    assert_eq!(a.nodos, b.nodos, "mismas posiciones en cada recarga");
    assert_eq!(a.archivos.len(), v.len() - 1);
    assert_eq!(disponer(&v, true).archivos.len(), v.len());
}

#[test]
fn cada_estrella_cabe_dentro_del_cerebro() {
    let d = disponer(&muestra(), false);
    for n in d.nodos.iter().filter(|n| n[3] == 2.0) {
        let p = [n[0], n[1], n[2]];
        // Los nodos van redondeados a 0.1: se prueba el punto encogido 0.1 hacia el centro (±U0, 0, 0).
        let lado = if p[0] < 0.0 { -1.0 } else { 1.0 };
        let hacia = [lado * U0 - p[0], -p[1], -p[2]];
        let l = dot(hacia, hacia).sqrt().max(1e-6);
        let q = suma(p, mul(hacia, 0.1 / l));
        assert!(dentro(q), "estrella fuera del volumen ni 0.1 adentro: {p:?}");
    }
}

#[test]
fn las_estrellas_llenan_el_volumen() {
    for n in [2378usize, 40] {
        let d = disponer(&boveda(n), false);
        let est = estrellas(&d);
        assert_eq!(est.len(), n);
        let lado = K_CELDA * d.paso;
        let lleno = cobertura(&est, lado);
        let control = cobertura(&bolas(n, d.paso), lado);
        eprintln!("cobertura N={n}: {:.1}% · control en 5 bolas: {:.1}%", lleno * 100.0, control * 100.0);
        assert!(lleno >= 0.90, "cobertura {:.1}% (N={n}, celda {K_CELDA}·paso)", lleno * 100.0);
        assert!(control < 0.60, "el control de 5 bolas da {:.1}% (N={n}): la rejilla no distingue", control * 100.0);
    }
}

#[test]
fn cada_proyecto_ocupa_una_sola_region_contigua() {
    let d = disponer(&boveda(2378), false);
    let est: Vec<(V3, usize)> = d.nodos.iter().filter(|n| n[3] == 2.0).map(|n| ([n[0], n[1], n[2]], n[4] as usize)).collect();
    let umbral = 1.8 * d.paso;
    let (mut peor, mut peor_nombre) = (1.0f32, String::new());
    let mut fallos: Vec<String> = vec![];
    for (pi, p) in d.proyectos.iter().enumerate() {
        let suyos: Vec<usize> = (0..est.len()).filter(|&k| est[k].1 == pi).collect();
        assert!(!suyos.is_empty(), "{} no tiene estrellas", p.nombre);
        let mut visto = HashSet::new();
        let mut mayor = 0usize;
        for &s in &suyos {
            if visto.contains(&s) {
                continue;
            }
            let (mut cola, mut comp) = (vec![s], 0usize);
            visto.insert(s);
            while let Some(a) = cola.pop() {
                comp += 1;
                for &b in &suyos {
                    if !visto.contains(&b) && distancia(est[a].0, est[b].0) < umbral {
                        visto.insert(b);
                        cola.push(b);
                    }
                }
            }
            mayor = mayor.max(comp);
        }
        let frac = mayor as f32 / suyos.len() as f32;
        if frac < peor {
            peor = frac;
            peor_nombre = p.nombre.clone();
        }
        if frac < 0.95 {
            fallos.push(format!("{} {mayor}/{} ({:.0}%)", p.nombre, suyos.len(), frac * 100.0));
        }
    }
    eprintln!("proyectos partidos a < 1.8·paso: {} de {} · {fallos:?}", fallos.len(), d.proyectos.len());
    assert!(peor >= 0.95, "«{peor_nombre}» solo une {:.1}% de sus estrellas a < 1.8·paso; fallan {fallos:?}", peor * 100.0);
}

#[test]
fn las_estrellas_no_se_solapan() {
    for n in [2378usize, 40] {
        let d = disponer(&boveda(n), false);
        let est = estrellas(&d);
        let mut minima = f32::INFINITY;
        for (i, a) in est.iter().enumerate() {
            for b in &est[i + 1..] {
                minima = minima.min(distancia(*a, *b));
            }
        }
        eprintln!("N={n}: distancia mínima {:.3}·paso", minima / d.paso);
        assert!(minima >= 0.4 * d.paso, "dos estrellas a {minima:.3} (< 0.4·{:.3}) con N={n}", d.paso);
    }
}

#[test]
fn los_hemisferios_quedan_balanceados() {
    let d = disponer(&muestra(), false);
    let (i, r) = (d.nodos.iter().filter(|n| n[3] == 2.0 && n[0] < 0.0).count(), d.nodos.iter().filter(|n| n[3] == 2.0 && n[0] > 0.0).count());
    assert!((i as f32 - r as f32).abs() / ((i + r) as f32) < 0.35, "izq {i} · der {r}");
}

#[test]
fn agregar_notas_apenas_mueve_las_existentes() {
    let base = boveda(1200);
    let d0 = disponer(&base, false);
    let antes: HashMap<String, V3> = d0
        .nodos
        .iter()
        .filter(|n| n[3] == 2.0)
        .map(|n| (base[d0.archivos[n[6] as usize]].ruta.clone(), [n[0], n[1], n[2]]))
        .collect();
    let medir = |nuevas: Vec<Archivo>, cuantas: &str| {
        let mut v = base.clone();
        v.extend(nuevas);
        let d = disponer(&v, false);
        let mut ds: Vec<f32> = d
            .nodos
            .iter()
            .filter(|n| n[3] == 2.0)
            .filter_map(|n| antes.get(&v[d.archivos[n[6] as usize]].ruta).map(|&p| distancia(p, [n[0], n[1], n[2]])))
            .collect();
        ds.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mediana = ds[ds.len() / 2];
        let p95 = ds[((ds.len() as f32 * 0.95).ceil() as usize - 1).min(ds.len() - 1)];
        eprintln!("con {cuantas}: mediana {:.2}·paso · p95 {:.2}·paso", mediana / d0.paso, p95 / d0.paso);
        assert!(mediana <= 1.5 * d0.paso, "con {cuantas} la mediana sube a {mediana:.2} (> 1.5·{:.2})", d0.paso);
        assert!(p95 <= 3.0 * d0.paso, "con {cuantas} el p95 sube a {p95:.2} (> 3·{:.2})", d0.paso);
    };
    medir(vec![arch("P03/c1/s1/zzz-una.md", &[])], "1 nota");
    medir((0..20).map(|k| arch(&format!("P03/c1/s1/zzz-{k}.md"), &[])).collect(), "20 notas");
}

#[test]
fn cada_estrella_cuelga_del_arbol_y_cada_enlace_apunta_a_nodos_reales() {
    let v = muestra();
    let d = disponer(&v, false);
    let estrellas = d.nodos.iter().filter(|n| n[3] == 2.0).count();
    assert_eq!(estrellas, d.archivos.len());
    assert!(d.arbol.len() >= estrellas, "cada estrella tiene su arista de árbol");
    for [a, b] in d.arbol.iter().chain(&d.enlaces) {
        assert!((*a as usize) < d.nodos.len() && (*b as usize) < d.nodos.len());
    }
    assert!(!d.enlaces.is_empty());
    // Los wikilinks entre proyectos se agregan en fibras callosas (QA ↔ Tienda por «n3»).
    assert!(d.calloso.iter().any(|(a, b, n)| *n >= 40 && a != b), "{:?}", d.calloso);
    for n in &d.nodos {
        assert!(n.iter().all(|x| x.is_finite()), "{n:?}");
    }
}

#[test]
fn las_etiquetas_se_agregan_en_un_solo_hub_y_los_enlaces_resuelven_por_nombre_y_ruta() {
    let mut v = vec![arch("A/uno.md", &["dos", "B/tres", "../nada"]), arch("A/dos.md", &[]), arch("B/tres.md", &[])];
    v[0].tags = vec!["idea".into()];
    v[1].tags = vec!["idea".into()];
    v[2].tags = vec!["raro".into()];
    let d = disponer(&v, false);
    assert_eq!(d.enlaces.len(), 2, "dos por nombre y B/tres por ruta; «../nada» no existe");
    assert_eq!(d.tags.len(), 1, "solo «idea» la comparten ≥2 notas");
    assert_eq!(d.tags[0].1.len(), 2);
}

#[test]
fn el_json_redacta_extractos_con_llaves() {
    let mut v = vec![arch("A/n.md", &[])];
    v[0].extracto = "mi llave nvapi-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH sirve".into();
    let j = a_json(&disponer(&v, false), &v, "C:/b");
    let x = j["archivos"][0]["x"].as_str().unwrap();
    assert!(!x.contains("abcdefghijklmnop"), "{x}");
}

#[test]
fn medir_el_layout_de_2400_notas() {
    let v = boveda(2400);
    let t = std::time::Instant::now();
    let d = disponer(&v, false);
    let con_layout = t.elapsed().as_millis();
    let j = a_json(&d, &v, "C:/b").to_string();
    let ms = t.elapsed().as_millis();
    eprintln!("layout de {} notas: {ms} ms (disposición {con_layout} ms), JSON {} KB", v.len(), j.len() / 1024);
    // El presupuesto es para el binario que se usa (release: ~100 ms); sin optimizar tarda unas seis veces más.
    assert!(ms < if cfg!(debug_assertions) { 2000 } else { 500 }, "{ms} ms");
}

#[test]
#[ignore]
fn medir_el_layout_de_8000_notas() {
    let v = boveda(8000);
    let t = std::time::Instant::now();
    let d = disponer(&v, false);
    let con_layout = t.elapsed().as_millis();
    let t2 = std::time::Instant::now();
    let j = a_json(&d, &v, "C:/b").to_string();
    let est = estrellas(&d);
    eprintln!(
        "layout de {} notas: {con_layout} ms (JSON {} KB en {} ms, total {} ms)",
        v.len(),
        j.len() / 1024,
        t2.elapsed().as_millis(),
        t.elapsed().as_millis()
    );
    eprintln!("paso {:.2} · cobertura {:.1}%", d.paso, cobertura(&est, K_CELDA * d.paso) * 100.0);
}

/// Movimiento (en pasos: mediana y p95) de las notas que ya estaban, al añadir `nuevas`.
fn movimiento(base: &[Archivo], nuevas: Vec<Archivo>) -> (f32, f32) {
    let posiciones = |v: &[Archivo]| -> (HashMap<String, V3>, f32) {
        let d = disponer(v, false);
        (d.nodos.iter().filter(|n| n[3] == 2.0).map(|n| (v[d.archivos[n[6] as usize]].ruta.clone(), [n[0], n[1], n[2]])).collect(), d.paso)
    };
    let (antes, paso) = posiciones(base);
    let mut v = base.to_vec();
    v.extend(nuevas);
    let (despues, _) = posiciones(&v);
    let mut ds: Vec<f32> = antes.iter().map(|(r, &p)| distancia(p, despues[r]) / paso).collect();
    ds.sort_by(f32::total_cmp);
    (ds[ds.len() / 2], ds[ds.len() * 95 / 100])
}

#[test]
fn un_proyecto_o_una_carpeta_nueva_mueven_poco() {
    let base = boveda(2378);
    let nuevas = |prefijo: &str, n: usize| (0..n).map(|k| arch(&format!("{prefijo}/z{k}.md"), &[])).collect::<Vec<_>>();
    for (caso, v) in [("proyecto nuevo de 6", nuevas("P02x/c0", 6)), ("proyecto nuevo de 40", nuevas("P02x/c0", 40)), ("carpeta nueva de 10", nuevas("P01/c9", 10)), ("carpeta nueva en medio", nuevas("P01/c2a", 10)), ("carpeta nueva al principio", nuevas("P01/a0", 10))] {
        let (mediana, p95) = movimiento(&base, v);
        eprintln!("{caso}: mediana {mediana:.2}·paso · p95 {p95:.2}·paso");
        assert!(mediana <= 1.5, "{caso}: mediana {mediana}");
        assert!(p95 <= 3.0, "{caso}: p95 {p95}");
    }
}

/// Para cada estrella del grupo (todas de un mismo proyecto): distancia a la más cercana de su misma carpeta y a la más
/// cercana de otra carpeta. Devuelve los pares de las estrellas que tienen vecinas en ambos lados.
fn racimos(grupo: &[(V3, &str)]) -> Vec<(f32, f32)> {
    let mut pares = Vec::new();
    for (i, (a, ca)) in grupo.iter().enumerate() {
        let (mut misma, mut otra) = (f32::INFINITY, f32::INFINITY);
        for (j, (b, cb)) in grupo.iter().enumerate() {
            if i == j {
                continue;
            }
            let d = distancia(*a, *b);
            if ca == cb {
                misma = misma.min(d);
            } else {
                otra = otra.min(d);
            }
        }
        if misma.is_finite() && otra.is_finite() {
            pares.push((misma, otra));
        }
    }
    pares
}

/// El surco entre carpetas hermanas: el 10 % de las notas más pegadas a otra carpeta, frente a lo normal dentro de la propia.
/// Sin surco da ~1 (en la frontera, la vecina de al lado está tan cerca como las propias).
fn surco(pares: &[(f32, f32)]) -> (f32, f32, f32) {
    let mut misma: Vec<f32> = pares.iter().map(|p| p.0).collect();
    let mut otra: Vec<f32> = pares.iter().map(|p| p.1).collect();
    misma.sort_by(f32::total_cmp);
    otra.sort_by(f32::total_cmp);
    (otra[otra.len() / 10] / misma[misma.len() / 2], otra[otra.len() / 10], misma[misma.len() / 2])
}

#[test]
fn las_carpetas_hermanas_forman_racimos() {
    let v = boveda(2378);
    let d = disponer(&v, false);
    // El proyecto mayor (5 carpetas de ~240 notas) y los cuatro siguientes (carpetas de ~40).
    let mut surcos: Vec<f32> = vec![];
    for pi in 0..5 {
        let grupo: Vec<(V3, &str)> = d
            .nodos
            .iter()
            .filter(|n| n[3] == 2.0 && n[4] as usize == pi)
            .map(|n| ([n[0], n[1], n[2]], v[d.archivos[n[6] as usize]].carpeta.split('/').nth(1).unwrap_or("")))
            .collect();
        let (s, otra, misma) = surco(&racimos(&grupo));
        eprintln!("surco de «{}»: {s:.2} (p10 a otra carpeta {:.2}·paso, mediana a la propia {:.2}·paso)", d.proyectos[pi].nombre, otra / d.paso, misma / d.paso);
        surcos.push(s);
    }
    // Se exige en el proyecto grande y en la mediana de los cinco. Con carpetas de ~40 notas alguna queda entrelazada con su
    // vecina: es el precio de repartir por una curva, que es lo que da la estabilidad al crear carpetas.
    assert!(surcos[0] > 1.2, "{surcos:?}");
    surcos.sort_by(f32::total_cmp);
    assert!(surcos[2] > 1.2, "{surcos:?}");
}
#[test]
fn el_jitter_es_estable() {
    let base = boveda(1200);
    let (a, b) = (disponer(&base, false), disponer(&base, false));
    assert_eq!(a.nodos, b.nodos, "dos disposiciones de la misma bóveda difieren");
    assert_eq!(a.paso, b.paso);
    let (mediana, p95) = movimiento(&base, vec![arch("P99x/c0/zzz-otra.md", &[])]);
    eprintln!("con 1 nota en otro proyecto: mediana {mediana:.2}·paso · p95 {p95:.2}·paso");
    assert!(mediana <= 1.5, "una nota en otro proyecto mueve la mediana a {mediana:.2}·paso (> 1.5)");
}

#[test]
fn un_proyecto_gigante_se_parte_entre_hemisferios_sin_romper_el_reparto() {
    let v: Vec<Archivo> = (0..1000).map(|i| arch(&if i < 700 { format!("Gigante/c{}/n{i}.md", i % 4) } else { format!("Otro{}/n{i}.md", i % 5) }, &[])).collect();
    let d = disponer(&v, false);
    let est: Vec<(V3, usize)> = d.nodos.iter().filter(|n| n[3] == 2.0).map(|n| ([n[0], n[1], n[2]], n[4] as usize)).collect();
    let izquierda = est.iter().filter(|(p, _)| p[0] < 0.0).count();
    assert!(izquierda.abs_diff(500) <= 100, "hemisferios equilibrados: {izquierda} / {}", 1000 - izquierda);
    // En cada hemisferio, la parte de cada proyecto es una sola región.
    for (pi, p) in d.proyectos.iter().enumerate() {
        for lado in [-1.0f32, 1.0] {
            let mut faltan: Vec<V3> = est.iter().filter(|(q, i)| *i == pi && q[0] * lado > 0.0).map(|(q, _)| *q).collect();
            let (total, mut mayor) = (faltan.len(), 0);
            while let Some(semilla) = faltan.pop() {
                let (mut cola, mut n) = (vec![semilla], 0);
                while let Some(a) = cola.pop() {
                    n += 1;
                    let (cerca, lejos): (Vec<V3>, Vec<V3>) = faltan.into_iter().partition(|&b| distancia(a, b) < 1.8 * d.paso);
                    cola.extend(cerca);
                    faltan = lejos;
                }
                mayor = mayor.max(n);
            }
            assert!(mayor * 100 >= total * 95, "{} (lado {lado}): {mayor}/{total}", p.nombre);
        }
    }
}
#[test]
fn con_maximo_quedan_las_relevantes_y_el_cerebro_sigue_lleno() {
    let mut v = boveda(2378);
    for (i, a) in v.iter_mut().enumerate() {
        a.mtime_ns = i as i64;
    }
    assert_eq!(recortar(&v, false, &Recorte::default()).0.len(), v.len(), "sin máximo entran todas");
    let ruta = |a: &Archivo| format!("{}/{}", a.carpeta, a.nombre).to_lowercase();
    // La 0 es la más antigua y la 1 casi: sin tocarlas ni pedirlas quedan fuera.
    let r = Recorte { max: 500, tocadas: [clave_abs(&v[0].ruta)].into(), fijas: [ruta(&v[1])].into(), proyecto: Some(v[2000].proyecto.to_uppercase()) };
    let (visibles, ocultas) = recortar(&v, false, &r);
    assert_eq!((visibles.len(), visibles.len() + ocultas.len()), (500, v.len()));
    assert!(visibles.contains(&0) && visibles.contains(&1), "la tocada y la pedida entran siempre");
    assert!((1990..2010).all(|i| v[i].proyecto != v[2000].proyecto || visibles.contains(&i)), "el proyecto de la pestaña pesa");
    assert!(visibles.contains(&(v.len() - 2)) && ocultas.contains(&2), "con los mismos enlaces, lo reciente antes que lo viejo");
    let d = disponer_de(&v, &visibles, &[]);
    let est: Vec<V3> = d.nodos.iter().filter(|n| n[3] == 2.0).map(|n| [n[0], n[1], n[2]]).collect();
    assert_eq!(est.len(), 500);
    let c = cobertura(&est, K_CELDA * d.paso);
    assert!(c >= 0.85, "cobertura {c}");
    assert_eq!(ocultas_json(&v, &ocultas).as_array().unwrap().len(), ocultas.len());
}