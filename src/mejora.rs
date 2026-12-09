//! Mejora continua de un sistema de agentes: versiones, lecciones y métricas.
//! Las lecciones se guardan redactadas y acotadas para que quepan en un prompt.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

/// Una versión registrada del sistema de agentes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Version {
    pub n: u32,
    pub ts: u64,
    pub agente: String,
    pub nota: String,
    pub respaldo: String,
}

/// Resultado de una tarea en una versión concreta.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Metrica {
    pub version: u32,
    pub aprobada: Option<bool>,
    pub rondas: u32,
    pub tokens: u64,
    pub ms: u64,
}

/// Promedios por tarea de una versión.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Resumen {
    pub version: u32,
    pub tareas: u32,
    pub aprobadas: u32,
    pub revisadas: u32,
    pub rondas: f64,
    pub tokens: u64,
    pub minutos: f64,
}

/// Máximo de bytes de lecciones que se inyectan al prompt.
pub const MAX_INYECCION: usize = 4096;
/// Máximo de bytes que se conservan en el archivo de lecciones.
pub const MAX_ARCHIVO: usize = 16 * 1024;

/// Agrupa las métricas por versión y promedia por tarea, en orden de versión.
pub fn resumen(m: &[Metrica]) -> Vec<Resumen> {
    let mut por_version: BTreeMap<u32, Vec<&Metrica>> = BTreeMap::new();
    for x in m {
        por_version.entry(x.version).or_default().push(x);
    }
    por_version
        .into_iter()
        .map(|(version, xs)| {
            let tareas = xs.len() as u32;
            let n = f64::from(tareas);
            let aprobadas = xs.iter().filter(|x| x.aprobada == Some(true)).count() as u32;
            let revisadas = xs.iter().filter(|x| x.aprobada.is_some()).count() as u32;
            let rondas = xs.iter().map(|x| f64::from(x.rondas)).sum::<f64>() / n;
            let tokens_total: u64 = xs.iter().map(|x| x.tokens).sum();
            let ms_total: u64 = xs.iter().map(|x| x.ms).sum();
            Resumen {
                version,
                tareas,
                aprobadas,
                revisadas,
                rondas,
                tokens: (tokens_total as f64 / n).round() as u64,
                minutos: ms_total as f64 / n / 60_000.0,
            }
        })
        .collect()
}

/// Compara la última versión con la anterior y avisa si empeoró.
pub fn empeora(r: &[Resumen]) -> Option<String> {
    let nueva = r.last()?;
    let vieja = r.get(r.len().checked_sub(2)?)?;
    if nueva.tareas < 2 || vieja.tareas < 2 {
        return None;
    }
    let mut motivos = Vec::new();
    if nueva.revisadas > 0 && vieja.revisadas > 0 {
        let antes = f64::from(vieja.aprobadas) / f64::from(vieja.revisadas);
        let ahora = f64::from(nueva.aprobadas) / f64::from(nueva.revisadas);
        if ahora < antes {
            motivos.push(format!("la aprobación bajó de {:.0}% a {:.0}%", antes * 100.0, ahora * 100.0));
        }
    }
    if vieja.tokens > 0 && nueva.tokens as f64 > vieja.tokens as f64 * 1.25 {
        motivos.push(format!("los tokens por tarea subieron de {} a {}", vieja.tokens, nueva.tokens));
    }
    if motivos.is_empty() {
        return None;
    }
    Some(format!("La versión {} empeoró: {}; conviene volver a la versión {}.", nueva.version, motivos.join(" y "), vieja.version))
}

/// Lee las lecciones redactadas, quedándose con las líneas más nuevas que quepan.
pub fn leer_lecciones(ruta: &Path) -> String {
    let texto = std::fs::read_to_string(ruta).unwrap_or_default();
    let limpio = crate::secretos::redactar(&texto).into_owned();
    recortar_nuevas(&limpio, MAX_INYECCION)
}

/// Agrega una lección en una sola línea redactada y acotada a 300 caracteres.
pub fn agregar_leccion(ruta: &Path, texto: &str) -> Result<(), String> {
    let linea = linea_limpia(texto);
    if linea.is_empty() {
        return Err("la lección está vacía".into());
    }
    let mut contenido = std::fs::read_to_string(ruta).unwrap_or_default();
    if !contenido.is_empty() && !contenido.ends_with('\n') {
        contenido.push('\n');
    }
    contenido.push_str(&linea);
    contenido.push('\n');
    guardar(ruta, &recortar_nuevas(&contenido, MAX_ARCHIVO))
}

/// Reemplaza todo el archivo de lecciones, redactado y dentro del límite de inyección.
pub fn reemplazar_lecciones(ruta: &Path, texto: &str) -> Result<(), String> {
    let limpio = crate::secretos::redactar(texto).into_owned();
    if limpio.len() > MAX_INYECCION {
        return Err(format!("las lecciones superan los {MAX_INYECCION} bytes"));
    }
    guardar(ruta, &limpio)
}

/// Una línea: saltos a espacios, redactada y con 300 caracteres como máximo.
fn linea_limpia(texto: &str) -> String {
    let plano: String = texto.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
    let limpio = crate::secretos::redactar(&plano);
    let recortado: String = limpio.chars().take(300).collect();
    recortado.trim().to_string()
}

/// Se queda con el final del texto, sin pasar de `max` bytes ni cortar líneas ni caracteres.
fn recortar_nuevas(texto: &str, max: usize) -> String {
    if texto.len() <= max {
        return texto.to_string();
    }
    let mut corte = texto.len();
    for trozo in texto.split_inclusive('\n').rev() {
        let inicio = corte - trozo.len();
        if texto.len() - inicio > max {
            break;
        }
        corte = inicio;
    }
    texto[corte..].to_string()
}

/// Crea la carpeta padre y escribe el archivo completo.
fn guardar(ruta: &Path, texto: &str) -> Result<(), String> {
    if let Some(padre) = ruta.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(padre).map_err(|e| format!("no se pudo crear {}: {e}", padre.display()))?;
    }
    std::fs::write(ruta, texto).map_err(|e| format!("no se pudo escribir {}: {e}", ruta.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU32, Ordering},
    };

    fn dir_temporal(nombre: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let marca = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("lince-mejora-{nombre}-{marca}-{n}"));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn llave_falsa() -> String {
        format!("nvapi-{}", "Ab1".repeat(14))
    }

    fn r(version: u32, tareas: u32, aprobadas: u32, tokens: u64) -> Resumen {
        Resumen { version, tareas, aprobadas, revisadas: tareas, rondas: 1.0, tokens, minutos: 1.0 }
    }

    #[test]
    fn resumen_agrupa_promedia_y_ordena() {
        let m = vec![
            Metrica { version: 2, aprobada: Some(true), rondas: 2, tokens: 200, ms: 60_000 },
            Metrica { version: 1, aprobada: Some(false), rondas: 1, tokens: 100, ms: 30_000 },
            Metrica { version: 2, aprobada: Some(false), rondas: 4, tokens: 400, ms: 120_000 },
            Metrica { version: 1, aprobada: None, rondas: 3, tokens: 200, ms: 90_000 },
        ];
        let r = resumen(&m);
        assert_eq!(r.iter().map(|x| x.version).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!((r[0].tareas, r[0].aprobadas, r[0].revisadas), (2, 0, 1));
        assert!((r[0].rondas - 2.0).abs() < 1e-9);
        assert_eq!(r[0].tokens, 150);
        assert!((r[0].minutos - 1.0).abs() < 1e-9);
        assert_eq!((r[1].tareas, r[1].aprobadas), (2, 1));
        assert_eq!(r[1].tokens, 300);
        assert!((r[1].minutos - 1.5).abs() < 1e-9);
    }

    #[test]
    fn empeora_calla_si_no_hay_dos_versiones_o_mejora() {
        assert_eq!(empeora(&[]), None);
        assert_eq!(empeora(&[r(1, 4, 4, 100)]), None);
        assert_eq!(empeora(&[r(1, 4, 2, 100), r(2, 4, 3, 100)]), None);
    }

    #[test]
    fn empeora_avisa_por_aprobacion() {
        let frase = empeora(&[r(1, 4, 3, 100), r(2, 4, 1, 100)]).unwrap();
        assert!(frase.contains("aprobación"));
        assert!(frase.contains("versión 1"));
        assert!(frase.contains("volver"));
    }

    #[test]
    fn empeora_avisa_por_tokens() {
        assert_eq!(empeora(&[r(1, 4, 3, 100), r(2, 4, 3, 125)]), None);
        let frase = empeora(&[r(1, 4, 3, 100), r(2, 4, 3, 126)]).unwrap();
        assert!(frase.contains("tokens"));
        assert!(frase.contains("versión 1"));
    }

    #[test]
    fn empeora_exige_dos_tareas_en_ambas() {
        assert_eq!(empeora(&[r(1, 1, 1, 100), r(2, 1, 0, 999)]), None);
        assert_eq!(empeora(&[r(1, 4, 4, 100), r(2, 1, 0, 999)]), None);
    }

    #[test]
    fn leer_devuelve_vacio_si_no_existe() {
        let dir = dir_temporal("leer-vacio");
        assert_eq!(leer_lecciones(&dir.join("no-existe.md")), "");
    }

    #[test]
    fn leer_se_queda_con_las_lineas_mas_nuevas() {
        let dir = dir_temporal("leer-recorte");
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join("lecciones.md");
        let texto: String = (0..200).map(|i| format!("linea {i:04} {}\n", "x".repeat(30))).collect();
        std::fs::write(&ruta, texto).unwrap();
        let leido = leer_lecciones(&ruta);
        assert!(leido.len() <= MAX_INYECCION);
        assert!(leido.contains("linea 0199"));
        assert!(!leido.contains("linea 0000"));
        assert!(leido.ends_with('\n'));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn leer_redacta_los_secretos() {
        let dir = dir_temporal("leer-secreto");
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join("lecciones.md");
        let llave = llave_falsa();
        std::fs::write(&ruta, format!("ojo con {llave}\n")).unwrap();
        let leido = leer_lecciones(&ruta);
        assert!(!leido.contains(&llave));
        assert!(leido.contains(crate::secretos::MARCA));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn agregar_crea_carpeta_y_una_linea_por_leccion() {
        let dir = dir_temporal("agregar");
        let ruta = dir.join("sub").join("lecciones.md");
        agregar_leccion(&ruta, "primera").unwrap();
        agregar_leccion(&ruta, "segunda\ncon salto").unwrap();
        assert_eq!(std::fs::read_to_string(&ruta).unwrap(), "primera\nsegunda con salto\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn agregar_rechaza_texto_vacio() {
        let dir = dir_temporal("agregar-vacio");
        let ruta = dir.join("lecciones.md");
        assert!(agregar_leccion(&ruta, "").is_err());
        assert!(agregar_leccion(&ruta, " \n\t ").is_err());
        assert!(!ruta.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn agregar_acota_a_300_caracteres() {
        let dir = dir_temporal("agregar-300");
        let ruta = dir.join("lecciones.md");
        agregar_leccion(&ruta, &"a".repeat(400)).unwrap();
        let leido = std::fs::read_to_string(&ruta).unwrap();
        assert_eq!(leido.chars().filter(|c| *c == 'a').count(), 300);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn agregar_descarta_las_lineas_mas_viejas() {
        let dir = dir_temporal("agregar-poda");
        std::fs::create_dir_all(&dir).unwrap();
        let ruta = dir.join("lecciones.md");
        let viejo: String = (0..500).map(|i| format!("vieja {i:04} {}\n", "y".repeat(50))).collect();
        std::fs::write(&ruta, viejo).unwrap();
        agregar_leccion(&ruta, "la más nueva").unwrap();
        let leido = std::fs::read_to_string(&ruta).unwrap();
        assert!(leido.len() <= MAX_ARCHIVO);
        assert!(leido.contains("la más nueva"));
        assert!(!leido.contains("vieja 0000"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn agregar_redacta_la_llave() {
        let dir = dir_temporal("agregar-secreto");
        let ruta = dir.join("lecciones.md");
        let llave = llave_falsa();
        agregar_leccion(&ruta, &format!("no guardar {llave}")).unwrap();
        let leido = std::fs::read_to_string(&ruta).unwrap();
        assert!(!leido.contains(&llave));
        assert!(leido.contains(crate::secretos::MARCA));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reemplazar_guarda_redactado() {
        let dir = dir_temporal("reemplazar");
        let ruta = dir.join("lecciones.md");
        let llave = llave_falsa();
        reemplazar_lecciones(&ruta, &format!("limpio\n{llave}\n")).unwrap();
        let leido = std::fs::read_to_string(&ruta).unwrap();
        assert!(leido.starts_with("limpio\n"));
        assert!(!leido.contains(&llave));
        assert!(leido.contains(crate::secretos::MARCA));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn reemplazar_rechaza_texto_demasiado_largo() {
        let dir = dir_temporal("reemplazar-largo");
        let ruta = dir.join("lecciones.md");
        assert!(reemplazar_lecciones(&ruta, &"x".repeat(MAX_INYECCION + 1)).is_err());
        assert!(!ruta.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
