//! Memoria en disco: largo plazo (proyecto.md), episódica (tareas/) y sesión del director.
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::fs;

const MAX_PROYECTO_CHARS: usize = 6000;

pub struct Memoria {
    dir: PathBuf,
    /// Hechos de la sesión (`<carpeta>/.lince/proyecto.md`).
    proyecto_md: PathBuf,
    /// Hechos globales (`memoria/global.md`), solo lectura.
    global_md: Option<PathBuf>,
    /// Un turno puede estar guardando un hecho mientras el usuario edita otro.
    edicion: tokio::sync::Mutex<()>,
}

pub fn unix_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Fecha civil (UTC) AAAA-MM-DD desde segundos Unix (algoritmo de Howard Hinnant).
pub fn fecha(secs: u64) -> String {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Últimos `n` caracteres de `s`.
fn cola(s: &str, n: usize) -> String {
    let total = s.chars().count();
    if total <= n { s.to_string() } else { s.chars().skip(total - n).collect() }
}

// ---------- hechos y sus metadatos ----------

/// Los metadatos van al final de la línea en un comentario HTML que nunca se inyecta al prompt.
const MARCA: &str = "<!-- lince:";

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Hecho {
    pub fecha: String,
    pub texto: String,
    pub quien: String,
    /// «AAAA-MM-DD HH:MM» local.
    pub cuando: String,
    pub sesion: String,
    pub turno: String,
    /// Se inyecta siempre, aunque la memoria no quepa entera.
    pub fijado: bool,
    /// Se conserva en el archivo pero no se inyecta.
    pub caducado: bool,
}

pub fn de_linea(l: &str) -> Option<Hecho> {
    let l = l.trim();
    let (fecha, resto) = l.strip_prefix("- [")?.split_once("] ")?;
    let mut h = Hecho { fecha: fecha.to_string(), ..Hecho::default() };
    let mut texto = resto;
    if let Some((antes, meta)) = resto.rsplit_once(MARCA)
        && let Some(meta) = meta.strip_suffix("-->")
    {
        texto = antes;
        for t in meta.split_whitespace() {
            match t {
                "fijado" => h.fijado = true,
                "caducado" => h.caducado = true,
                _ if t.starts_with("s=") => h.sesion = t[2..].to_string(),
                _ if t.starts_with("t=") => h.turno = t[2..].to_string(),
                _ if t.starts_with(|c: char| c.is_ascii_digit()) => {
                    if !h.cuando.is_empty() {
                        h.cuando.push(' ');
                    }
                    h.cuando.push_str(t);
                }
                _ => h.quien = t.to_string(),
            }
        }
    }
    h.texto = texto.trim().to_string();
    (!h.texto.is_empty()).then_some(h)
}

pub fn a_linea(h: &Hecho) -> String {
    let mut meta: Vec<String> = [&h.quien, &h.cuando].into_iter().filter(|s| !s.is_empty()).cloned().collect();
    for (clave, valor) in [("s", &h.sesion), ("t", &h.turno)] {
        if !valor.is_empty() {
            meta.push(format!("{clave}={valor}"));
        }
    }
    for (marca, puesta) in [("fijado", h.fijado), ("caducado", h.caducado)] {
        if puesta {
            meta.push(marca.to_string());
        }
    }
    let meta = if meta.is_empty() { String::new() } else { format!(" {MARCA} {} -->", meta.join(" ")) };
    format!("- [{}] {}{meta}", h.fecha, h.texto)
}

/// Lo que se inyecta al director: sin metadatos ni caducados; los fijados van primero y no se recortan.
/// Lo demás (texto libre incluido) se recorta a los últimos caracteres que quepan.
pub fn para_prompt(texto: &str, max: usize) -> String {
    let (mut fijados, mut resto) = (String::new(), String::new());
    for l in texto.split_inclusive('\n') {
        let fin = if l.ends_with('\n') { "\n" } else { "" };
        match de_linea(l) {
            Some(h) if h.caducado => {}
            Some(h) if h.fijado => fijados.push_str(&format!("- [{}] ⭐ {}\n", h.fecha, h.texto)),
            Some(h) => resto.push_str(&format!("- [{}] {}{fin}", h.fecha, h.texto)),
            None => resto.push_str(l),
        }
    }
    let libre = max.saturating_sub(fijados.chars().count());
    fijados + &cola(&resto, libre)
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Cambio {
    pub nuevo: Option<String>,
    pub borrar: bool,
    pub fijado: Option<bool>,
    pub caducado: Option<bool>,
}

/// Aplica `c` al hecho cuyo texto es `texto`; el resto del archivo queda igual. `None` si no está o el texto nuevo queda vacío.
pub fn aplicar(contenido: &str, texto: &str, c: &Cambio) -> Option<String> {
    let mut hecho = false;
    let mut out = String::with_capacity(contenido.len());
    for l in contenido.split_inclusive('\n') {
        match de_linea(l).filter(|h| !hecho && h.texto == texto) {
            None => out.push_str(l),
            Some(mut h) => {
                hecho = true;
                if c.borrar {
                    continue;
                }
                if let Some(n) = &c.nuevo {
                    // Una línea, y sin `<`: no puede cerrar el comentario de metadatos ni abrir etiquetas del protocolo.
                    h.texto = n.split_whitespace().collect::<Vec<_>>().join(" ").replace('<', "&lt;");
                    if h.texto.is_empty() {
                        return None;
                    }
                }
                h.fijado = c.fijado.unwrap_or(h.fijado);
                h.caducado = c.caducado.unwrap_or(h.caducado);
                out.push_str(&a_linea(&h));
                out.push('\n');
            }
        }
    }
    hecho.then_some(out)
}

/// Fecha y hora locales «AAAA-MM-DD HH:MM».
pub(crate) fn ahora_local() -> String {
    let s = (unix_secs() as i64 + crate::cuentas::offset_local_s()).max(0) as u64;
    format!("{} {:02}:{:02}", fecha(s), s % 86_400 / 3600, s % 3600 / 60)
}

impl Memoria {
    pub fn new(dir: PathBuf) -> Self {
        Self { proyecto_md: dir.join("proyecto.md"), global_md: None, dir, edicion: Default::default() }
    }

    pub fn con_rutas(dir: PathBuf, proyecto_md: PathBuf, global_md: PathBuf) -> Self {
        Self { dir, proyecto_md, global_md: Some(global_md), edicion: Default::default() }
    }

    fn proyecto_md(&self) -> &Path {
        &self.proyecto_md
    }

    /// Global + de la sesión, tal cual están en disco (para la línea de tiempo de la UI).
    pub async fn texto_hechos(&self) -> String {
        let g = match &self.global_md {
            Some(p) => fs::read_to_string(p).await.unwrap_or_default(),
            None => String::new(),
        };
        let p = fs::read_to_string(self.proyecto_md()).await.unwrap_or_default();
        if g.trim().is_empty() { p } else { format!("{}\n{p}", g.trim_end()) }
    }

    pub async fn iniciar(&self) -> Result<()> {
        fs::create_dir_all(self.dir.join("tareas")).await.context("no se pudo crear memoria/tareas")
    }

    /// proyecto.md recortado a los últimos 6000 caracteres (para inyectarlo en el prompt).
    pub async fn proyecto(&self) -> String {
        self.proyecto_max(MAX_PROYECTO_CHARS).await
    }

    /// Como proyecto, con el límite de caracteres de las preferencias.
    pub async fn proyecto_max(&self, max: usize) -> String {
        para_prompt(&self.texto_hechos().await, max)
    }

    /// Hechos del proyecto y globales (estos, de solo lectura), en el orden del archivo.
    pub async fn hechos(&self) -> (Vec<Hecho>, Vec<Hecho>) {
        let leer = |t: String| t.lines().filter_map(de_linea).collect::<Vec<_>>();
        let global = match &self.global_md {
            Some(p) => fs::read_to_string(p).await.unwrap_or_default(),
            None => String::new(),
        };
        (leer(fs::read_to_string(self.proyecto_md()).await.unwrap_or_default()), leer(global))
    }

    /// Agrega un hecho con fecha. `false` si ya existía uno con el mismo texto.
    pub async fn agregar(&self, hecho: &str) -> Result<bool> {
        self.agregar_de(hecho, "", "", "").await
    }

    /// Como `agregar`, anotando quién lo guardó, cuándo y en qué sesión y turno.
    pub async fn agregar_de(&self, hecho: &str, quien: &str, sesion: &str, turno: &str) -> Result<bool> {
        let texto = crate::secretos::redactar(&hecho.split_whitespace().collect::<Vec<_>>().join(" ")).into_owned();
        if texto.is_empty() {
            return Ok(false);
        }
        let _g = self.edicion.lock().await;
        if let Some(dir) = self.proyecto_md().parent() {
            fs::create_dir_all(dir).await.context("no se pudo crear la carpeta de memoria de la sesión")?;
        }
        let actual = fs::read_to_string(self.proyecto_md()).await.unwrap_or_default();
        if actual.lines().filter_map(de_linea).any(|h| h.texto == texto) {
            return Ok(false);
        }
        let cuando = if quien.is_empty() { String::new() } else { ahora_local() };
        let h = Hecho { fecha: fecha(unix_secs()), texto, quien: quien.into(), cuando, sesion: sesion.into(), turno: turno.into(), ..Hecho::default() };
        let mut nuevo = actual;
        if !nuevo.is_empty() && !nuevo.ends_with('\n') {
            nuevo.push('\n');
        }
        nuevo.push_str(&a_linea(&h));
        nuevo.push('\n');
        fs::write(self.proyecto_md(), nuevo).await.context("no se pudo escribir proyecto.md")?;
        Ok(true)
    }

    /// Edita, borra, fija o caduca un hecho del proyecto. `false` si ya no está.
    pub async fn cambiar(&self, texto: &str, c: &Cambio) -> Result<bool> {
        let _g = self.edicion.lock().await;
        let actual = fs::read_to_string(self.proyecto_md()).await.unwrap_or_default();
        let Some(nuevo) = aplicar(&actual, texto, c) else { return Ok(false) };
        fs::write(self.proyecto_md(), nuevo).await.context("no se pudo escribir proyecto.md")?;
        Ok(true)
    }

    /// Guarda `contenido` en memoria/tareas/<tarea>/<nombre> y devuelve la ruta.
    pub async fn guardar_tarea(&self, tarea: &str, nombre: &str, contenido: &str) -> Result<PathBuf> {
        let dir = self.dir.join("tareas").join(tarea);
        fs::create_dir_all(&dir).await.with_context(|| format!("no se pudo crear {}", dir.display()))?;
        let ruta = dir.join(nombre);
        // Pedidos para los agentes, sus respuestas y los registros de tests: todo pasa por el escudo antes de quedar en disco.
        fs::write(&ruta, crate::secretos::redactar(contenido).as_bytes()).await.with_context(|| format!("no se pudo escribir {}", ruta.display()))?;
        Ok(ruta)
    }

    pub async fn listar_tareas(&self) -> Value {
        let mut tareas = vec![];
        let Ok(mut d) = fs::read_dir(self.dir.join("tareas")).await else { return json!([]) };
        while let Ok(Some(e)) = d.next_entry().await {
            let id = e.file_name().to_string_lossy().into_owned();
            tareas.push((id, archivos(&e.path()).await));
        }
        tareas.sort_by(|a, b| a.0.cmp(&b.0));
        json!(tareas.into_iter().map(|(id, archivos)| json!({"id": id, "archivos": archivos})).collect::<Vec<_>>())
    }

    /// La sesión de la cuenta principal sigue en `sesion.txt` (como antes de las cuentas); las demás en `sesion-<clave>.txt`.
    fn archivo_sesion(&self, cuenta: &str) -> PathBuf {
        if cuenta == "principal" {
            return self.dir.join("sesion.txt");
        }
        let segura: String = cuenta.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
        self.dir.join(format!("sesion-{segura}.txt"))
    }

    pub async fn leer_sesion(&self, cuenta: &str) -> Option<String> {
        let s = fs::read_to_string(self.archivo_sesion(cuenta)).await.ok()?;
        let s = s.trim();
        (!s.is_empty()).then(|| s.to_string())
    }

    pub async fn guardar_sesion(&self, cuenta: &str, sesion: &str) {
        // La carpeta pudo no crearse nunca (pestaña que no pasó por `iniciar`) o borrarse con la pestaña abierta: sin ella se
        // perdía el id y el director olvidaba la conversación al siguiente mensaje (os error 3 en lince.log).
        let _ = fs::create_dir_all(&self.dir).await;
        if let Err(e) = fs::write(self.archivo_sesion(cuenta), sesion).await {
            crate::registro(&format!("no se pudo guardar la sesión del director: {e}"));
        }
    }

    pub async fn borrar_sesion_de(&self, cuenta: &str) {
        // Si no existía, no hay nada que borrar.
        let _ = fs::remove_file(self.archivo_sesion(cuenta)).await;
    }

    /// Borra la sesión del director de todas las cuentas.
    pub async fn borrar_sesion(&self) {
        let Ok(mut d) = fs::read_dir(&self.dir).await else { return };
        while let Ok(Some(e)) = d.next_entry().await {
            let n = e.file_name().to_string_lossy().into_owned();
            if n == "sesion.txt" || (n.starts_with("sesion-") && n.ends_with(".txt")) {
                // Si ya no estaba, no hay nada que borrar.
                let _ = fs::remove_file(e.path()).await;
            }
        }
    }
}

/// Archivos de una tarea como `{nombre, ruta}`, ordenados por nombre.
async fn archivos(dir: &Path) -> Vec<Value> {
    let mut v = vec![];
    if let Ok(mut d) = fs::read_dir(dir).await {
        while let Ok(Some(e)) = d.next_entry().await {
            v.push((e.file_name().to_string_lossy().into_owned(), e.path()));
        }
    }
    v.sort();
    v.into_iter().map(|(n, p)| json!({"nombre": n, "ruta": p.to_string_lossy()})).collect()
}

#[cfg(test)]
#[path = "memoria_tests.rs"]
mod tests_hechos;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fechas_conocidas() {
        assert_eq!(fecha(0), "1970-01-01");
        assert_eq!(fecha(951_782_400), "2000-02-29");
        assert_eq!(fecha(1_796_342_400), "2026-12-04");
    }

    #[test]
    fn cola_respeta_caracteres() {
        assert_eq!(cola("añoñoño", 3), "oño");
        assert_eq!(cola("ab", 5), "ab");
    }

    #[tokio::test]
    async fn agregar_no_duplica() {
        let dir = std::env::temp_dir().join(format!("lince-test-{}", unix_secs()));
        let m = Memoria::new(dir.clone());
        m.iniciar().await.unwrap();
        assert!(m.agregar("usa axum").await.unwrap());
        assert!(!m.agregar("usa axum").await.unwrap());
        assert!(m.agregar("otro").await.unwrap());
        assert_eq!(m.proyecto().await.lines().count(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }
}
