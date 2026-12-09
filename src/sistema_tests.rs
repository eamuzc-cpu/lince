use super::*;

#[test]
fn formatear_bytes_casos() {
    assert_eq!(formatear_bytes(0), "0 B");
    assert_eq!(formatear_bytes(1023), "1023 B");
    assert_eq!(formatear_bytes(1024), "1.0 KB");
    assert_eq!(formatear_bytes(1536), "1.5 KB");
    assert_eq!(formatear_bytes(1_048_576), "1.0 MB");
    assert_eq!(formatear_bytes(1_610_612_736), "1.5 GB");
    assert_eq!(formatear_bytes(1_099_511_627_776), "1.0 TB");

    let max = formatear_bytes(u64::MAX);
    assert!(max.ends_with("TB"), "u64::MAX -> {max}");
}

#[test]
fn formatear_tasa_casos() {
    assert_eq!(formatear_tasa(0.0), "0 B/s");
    assert_eq!(formatear_tasa(1_572_864.0), "1.5 MB/s");
    assert_eq!(formatear_tasa(-5.0), "0 B/s");
    assert_eq!(formatear_tasa(f64::NAN), "0 B/s");
    assert_eq!(formatear_tasa(f64::INFINITY), "0 B/s");
}

#[test]
fn porcentaje_casos() {
    assert_eq!(porcentaje(0, 0), 0.0);
    assert_eq!(porcentaje(50, 100), 50.0);
    assert!((porcentaje(1, 3) - 33.333_336).abs() < 1e-3);
    assert_eq!(porcentaje(200, 100), 100.0);
    assert_eq!(porcentaje(0, 100), 0.0);
}

#[test]
fn barra_bloques_casos() {
    assert_eq!(barra_bloques(0.5, 10), "█████░░░░░");
    assert_eq!(barra_bloques(0.0, 4), "░░░░");
    assert_eq!(barra_bloques(1.0, 4), "████");
    assert_eq!(barra_bloques(2.0, 4), "████");
    assert_eq!(barra_bloques(-1.0, 4), "░░░░");
    assert_eq!(barra_bloques(f32::NAN, 4), "░░░░");
    assert_eq!(barra_bloques(0.5, 0), "");

    for ancho in [0usize, 1, 5, 10, 50] {
        assert_eq!(barra_bloques(0.37, ancho).chars().count(), ancho);
    }
}

#[test]
fn medidor_casos() {
    assert_eq!(medidor(6, 10, 10), "[██████░░░░] 60% 6 B/10 B");

    let m = medidor(21_261_602_816, 34_359_738_368, 10);
    assert!(m.contains("62%"), "medidor: {m}");
    assert!(m.contains("19.8 GB/32.0 GB"), "medidor: {m}");
}

#[test]
fn nivel_bloque_casos() {
    assert_eq!(nivel_bloque(0.0), '▁');
    assert_eq!(nivel_bloque(1.0), '█');
    // Fuera de rango y NaN no entran en pánico.
    assert_eq!(nivel_bloque(-5.0), '▁');
    assert_eq!(nivel_bloque(5.0), '█');
    let _ = nivel_bloque(f32::NAN);
}

#[test]
fn nivel_bloque_mitad_especificada() {
    assert_eq!(nivel_bloque(0.5), '▄');
}

#[test]
fn tasa_casos() {
    assert_eq!(tasa(1000, 2.0), 500.0);
    assert_eq!(tasa(1000, 0.0), 0.0);
    assert_eq!(tasa(1000, -1.0), 0.0);
    assert_eq!(tasa(0, 5.0), 0.0);
    assert_eq!(tasa(1000, f64::NAN), 0.0);
}

#[test]
fn anillo_casos() {
    let mut a: Anillo<i32> = Anillo::new(3);
    assert_eq!(a.len(), 0);

    a.push(1);
    a.push(2);
    a.push(3);
    assert_eq!(a.to_vec(), vec![1, 2, 3]);

    a.push(4);
    assert_eq!(a.to_vec(), vec![2, 3, 4]);
    assert_eq!(a.len(), 3);

    // cap 0 se trata como 1.
    let mut z: Anillo<i32> = Anillo::new(0);
    z.push(1);
    z.push(2);
    assert_eq!(z.to_vec(), vec![2]);

    // to_vec es una copia.
    let mut c: Anillo<i32> = Anillo::new(3);
    c.push(7);
    let mut copia = c.to_vec();
    copia.push(99);
    assert_eq!(c.to_vec(), vec![7]);
    assert_eq!(c.len(), 1);

    // 1000 push con capacidad 120 conserva los últimos.
    let mut r: Anillo<i32> = Anillo::new(120);
    for i in 0..1000 {
        r.push(i);
    }
    assert_eq!(r.len(), 120);
    assert_eq!(r.to_vec().first().copied(), Some(880));
}
