//! Preferencias de la UI y del sistema (`memoria/config.json`). Todo se valida en el servidor.
use crate::rsvp::normalizar_atajo;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// "ultima" (abre la última sesión) o "nueva" (abre el diálogo de nueva sesión).
    pub abrir_al_iniciar: String,
    pub idioma: String,
    pub iniciar_con_windows: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memoria {
    /// Caracteres de proyecto.md que se inyectan en el prompt del director.
    pub limite_proyecto: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VistaPreviaPrefs {
    pub dispositivo: String,
    pub recarga_auto: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Apariencia {
    pub velocidad_orbitas: f32,
    pub auto_rotacion: bool,
    pub densidad_estrellas: f32,
    pub mostrar_etiquetas: bool,
    /// Porcentaje del tamaño de la UI (90–130).
    pub tamano_fuente: u32,
    /// «animado» (por defecto), «reducido» o «sistema» (sigue `prefers-reduced-motion` de Windows).
    pub movimiento: String,
    /// Calidad de la constelación 3D (1 mínima … 5 máxima).
    pub constelacion_calidad: u32,
    /// Tope de nodos dibujados: 0 = todos; si no, 100–20000.
    pub constelacion_max_nodos: u32,
    /// Bajar la calidad sola cuando la constelación va por debajo de 40 fps.
    pub constelacion_auto: bool,
    /// La cámara gira sola, lento, alrededor del cerebro (Archivos e Historial).
    pub constelacion_girar: bool,
    /// Guardar las conversaciones como notas en la bóveda (solo las que crea Lince).
    pub constelacion_guardar_notas: bool,
    /// Carpeta, relativa a la bóveda, donde Lince deja y amplía sus notas (`_lince`).
    pub constelacion_carpeta_notas: String,
    /// Chip «US$ · tokens» de la pestaña en la barra de arriba (apagado por defecto).
    pub mostrar_gasto: bool,
    /// Tema del editor de código: «grafito» (por defecto), «obsidiana», «claro» o «contraste».
    pub tema_editor: String,
    /// Aspecto de los orbes en Órbitas: «orbes» (esferas, por defecto) o «planetas» (cada agente con su mundo).
    pub aspecto_orbes: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rsvp {
    pub wpm: u32,
    pub chunk: u32,
    pub ancho: u32,
    pub alto: u32,
    pub tam_fuente: u32,
    pub color_fuente: String,
    pub color_fondo: String,
    pub alineacion: String,
    pub atajo: String,
    pub color_orp: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sistema {
    pub intervalo_s: u32,
    pub umbral_cpu: u32,
    pub umbral_ram: u32,
    pub umbral_disco: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Prefs {
    pub general: General,
    pub memoria: Memoria,
    pub vista_previa: VistaPreviaPrefs,
    pub apariencia: Apariencia,
    pub atajos: BTreeMap<String, String>,
    pub rsvp: Rsvp,
    pub sistema: Sistema,
    pub equipo: Equipo,
    pub prompts: crate::prompts::PromptsCfg,
    /// Dónde quedó la ventana propia. No se valida: si algo no cuadra se corrige al abrir
    /// (un valor «inválido» aquí devolvería TODAS las preferencias a fábrica).
    pub ventana: Option<Geometria>,
}

/// Cómo trabaja el equipo. No se valida: un valor raro no debe devolver todas las preferencias a fábrica.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Equipo {
    /// Cuando un agente que edita termina con cambios, el revisor mira el diff.
    pub revision_auto: bool,
    pub revisor: String,
    /// Correr los tests del proyecto después de cada orden que cambie archivos.
    pub tests_tras_cambios: bool,
    /// Presupuesto por pestaña cuando ella no fija uno (0 = sin límite).
    pub presupuesto_tokens: u64,
    pub presupuesto_usd: f64,
    /// USD por millón de tokens, por etiqueta de modelo (los que no informan su costo).
    pub precios: BTreeMap<String, crate::gasto::Precio>,
}

impl Default for Equipo {
    fn default() -> Self {
        Self {
            revision_auto: true,
            revisor: "revisor".into(),
            tests_tras_cambios: false,
            presupuesto_tokens: 0,
            presupuesto_usd: 0.0,
            precios: crate::gasto::precios_defecto(),
        }
    }
}

/// Posición exterior y tamaño interior en píxeles físicos, de la ventana sin maximizar.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Geometria {
    pub x: i32,
    pub y: i32,
    pub ancho: u32,
    pub alto: u32,
    #[serde(default)]
    pub maximizada: bool,
}

impl Default for General {
    fn default() -> Self {
        Self { abrir_al_iniciar: "ultima".into(), idioma: "es".into(), iniciar_con_windows: false }
    }
}
impl Default for Memoria {
    fn default() -> Self {
        Self { limite_proyecto: 6000 }
    }
}
impl Default for VistaPreviaPrefs {
    fn default() -> Self {
        Self { dispositivo: "escritorio".into(), recarga_auto: true }
    }
}
impl Default for Apariencia {
    fn default() -> Self {
        Self {
            velocidad_orbitas: 1.0,
            auto_rotacion: true,
            densidad_estrellas: 1.0,
            mostrar_etiquetas: true,
            tamano_fuente: 100,
            movimiento: "animado".into(),
            constelacion_calidad: 3,
            constelacion_max_nodos: 0,
            constelacion_auto: false,
            constelacion_girar: true,
            constelacion_guardar_notas: false,
            constelacion_carpeta_notas: "_lince".into(),
            mostrar_gasto: false,
            tema_editor: "grafito".into(),
            aspecto_orbes: "orbes".into(),
        }
    }
}
impl Default for Rsvp {
    fn default() -> Self {
        Self {
            wpm: 350,
            chunk: 1,
            ancho: 800,
            alto: 240,
            tam_fuente: 56,
            color_fuente: "#EAE6DF".into(),
            color_fondo: "#0B0D0E".into(),
            alineacion: "center".into(),
            atajo: "Ctrl+Alt+R".into(),
            color_orp: "#E59A38".into(),
        }
    }
}
impl Default for Sistema {
    fn default() -> Self {
        Self { intervalo_s: 2, umbral_cpu: 85, umbral_ram: 90, umbral_disco: 90 }
    }
}

/// Atajos de la UI (id -> combinación). El de RSVP vive en `rsvp.atajo`.
pub fn atajos_por_defecto() -> BTreeMap<String, String> {
    [
        ("izq", "Ctrl+B"),
        ("abajo", "Ctrl+J"),
        ("der", "Ctrl+Alt+B"),
        ("solo3d", "Ctrl+."),
        ("nueva", "Ctrl+T"),
        ("cerrar", "Ctrl+W"),
        ("enviar", "Ctrl+Enter"),
        ("cine", "Ctrl+Alt+C"),
        ("rapido", "Ctrl+P"),
        ("buscar", "Ctrl+Shift+F"),
        ("terminal", "Ctrl+Ñ"),
        ("ia", "Ctrl+I"),
        ("ordenar", "Alt+Shift+F"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect()
}

pub fn color_valido(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit())
}

/// Carpeta de notas de la constelación: relativa a la bóveda y sin rutas peligrosas.
/// Ojo: si esta validación falla se pierden TODAS las preferencias, así que el
/// valor por defecto (`_lince`) tiene que cumplirla siempre.
pub fn carpeta_notas_valida(c: &str) -> Result<(), String> {
    const CAMPO: &str = "constelacion_carpeta_notas";
    if c.trim().is_empty() {
        return Err(format!("{CAMPO}: la carpeta no puede estar vacía"));
    }
    if c.chars().count() > 120 {
        return Err(format!("{CAMPO}: la carpeta no puede pasar de 120 caracteres"));
    }
    if c.starts_with('/') || c.starts_with('\\') {
        return Err(format!("{CAMPO}: la carpeta debe ser relativa (no empezar por «/» ni «\\»)"));
    }
    let mut it = c.chars();
    if matches!((it.next(), it.next()), (Some(d), Some(':')) if d.is_ascii_alphabetic()) {
        return Err(format!("{CAMPO}: la carpeta debe ser relativa (no «C:»)"));
    }
    if c.contains("..") {
        return Err(format!("{CAMPO}: la carpeta no puede contener «..»"));
    }
    for ch in c.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '|' | '?' | '*') {
            return Err(format!("{CAMPO}: la carpeta no puede llevar «{ch}»"));
        }
    }
    for parte in c.split(['/', '\\']).filter(|p| !p.is_empty()) {
        let baja = parte.to_lowercase();
        if parte == "." {
            return Err(format!("{CAMPO}: la carpeta no puede tener el componente «.»"));
        }
        if matches!(baja.as_str(), "memoria" | "orquestador" | ".git") {
            return Err(format!("{CAMPO}: «{parte}» es una carpeta reservada de Lince"));
        }
        if parte.ends_with('.') || parte.ends_with(' ') {
            return Err(format!("{CAMPO}: «{parte}» no puede terminar en punto ni en espacio"));
        }
    }
    Ok(())
}

fn rango<T: PartialOrd + std::fmt::Display>(campo: &str, v: T, min: T, max: T) -> Result<(), String> {
    if v < min || v > max { Err(format!("{campo}: {v} fuera de rango ({min}–{max})")) } else { Ok(()) }
}

fn finito(campo: &str, v: f32, min: f32, max: f32) -> Result<(), String> {
    if !v.is_finite() { return Err(format!("{campo}: valor no numérico")); }
    rango(campo, v, min, max)
}

impl Rsvp {
    pub fn validar(&self) -> Result<(), String> {
        rango("wpm", self.wpm, 100, 1500)?;
        rango("chunk", self.chunk, 1, 5)?;
        rango("ancho", self.ancho, 300, 1920)?;
        rango("alto", self.alto, 120, 1080)?;
        rango("tam_fuente", self.tam_fuente, 16, 160)?;
        for (n, c) in [("color_fuente", &self.color_fuente), ("color_fondo", &self.color_fondo), ("color_orp", &self.color_orp)] {
            if !color_valido(c) {
                return Err(format!("{n}: «{c}» no es un color #RRGGBB"));
            }
        }
        if !matches!(self.alineacion.as_str(), "left" | "center" | "right") {
            return Err("alineacion: debe ser left, center o right".into());
        }
        normalizar_atajo(&self.atajo).map_err(|e| format!("atajo: {e}"))?;
        Ok(())
    }
}

impl Prefs {
    pub fn validar(&self) -> Result<(), String> {
        if !matches!(self.general.abrir_al_iniciar.as_str(), "ultima" | "nueva") {
            return Err("abrir_al_iniciar: debe ser «ultima» o «nueva»".into());
        }
        if self.general.idioma != "es" {
            return Err("idioma: por ahora solo «es»".into());
        }
        rango("limite_proyecto", self.memoria.limite_proyecto, 1000, 50_000)?;
        if !matches!(self.vista_previa.dispositivo.as_str(), "escritorio" | "iphone15" | "pixel8" | "galaxy-s24" | "ipad-mini") {
            return Err("dispositivo: valor desconocido".into());
        }
        finito("velocidad_orbitas", self.apariencia.velocidad_orbitas, 0.0, 3.0)?;
        finito("densidad_estrellas", self.apariencia.densidad_estrellas, 0.0, 3.0)?;
        rango("tamano_fuente", self.apariencia.tamano_fuente, 90, 130)?;
        if !matches!(self.apariencia.tema_editor.as_str(), "grafito" | "obsidiana" | "claro" | "contraste") {
            return Err("tema_editor: debe ser «grafito», «obsidiana», «claro» o «contraste»".into());
        }
        if !matches!(self.apariencia.aspecto_orbes.as_str(), "orbes" | "planetas") {
            return Err("aspecto_orbes: debe ser «orbes» o «planetas»".into());
        }
        if !matches!(self.apariencia.movimiento.as_str(), "sistema" | "animado" | "reducido") {
            return Err("movimiento: debe ser «sistema», «animado» o «reducido»".into());
        }
        rango("constelacion_calidad", self.apariencia.constelacion_calidad, 1, 5)?;
        if self.apariencia.constelacion_max_nodos != 0 {
            rango("constelacion_max_nodos", self.apariencia.constelacion_max_nodos, 100, 20_000)?;
        }
        carpeta_notas_valida(&self.apariencia.constelacion_carpeta_notas)?;
        self.rsvp.validar()?;
        self.prompts.validar()?;
        rango("intervalo_s", self.sistema.intervalo_s, 1, 10)?;
        rango("umbral_cpu", self.sistema.umbral_cpu, 10, 100)?;
        rango("umbral_ram", self.sistema.umbral_ram, 10, 100)?;
        rango("umbral_disco", self.sistema.umbral_disco, 10, 100)?;
        let conocidos = atajos_por_defecto();
        for (k, v) in &self.atajos {
            if !conocidos.contains_key(k) {
                return Err(format!("atajo desconocido: «{k}»"));
            }
            normalizar_atajo(v).map_err(|e| format!("atajo «{k}»: {e}"))?;
        }
        if let Some(c) = conflictos(&self.atajos_efectivos(), &self.rsvp.atajo).into_iter().find(|c| c.tipo == "duplicado") {
            return Err(c.mensaje);
        }
        Ok(())
    }

    /// Atajos guardados completados con los de por defecto. Uno por defecto que choca con uno tuyo queda sin asignar:
    /// si contara como duplicado, al sumar un atajo nuevo a Lince se perderían todas tus preferencias.
    pub fn atajos_efectivos(&self) -> BTreeMap<String, String> {
        let tuyos: Vec<String> = self.atajos.values().chain([&self.rsvp.atajo]).filter_map(|v| normalizar_atajo(v).ok()).collect();
        let mut m = atajos_por_defecto();
        m.retain(|k, v| self.atajos.contains_key(k) || !normalizar_atajo(v).is_ok_and(|n| tuyos.contains(&n)));
        m.extend(self.atajos.clone());
        m
    }

    pub fn cargar(ruta: &Path) -> Self {
        let texto = std::fs::read_to_string(ruta).ok();
        let mut leido = texto.as_deref().and_then(|t| serde_json::from_str::<Prefs>(t).ok());
        // Migración v12.2: el viejo `reducir_movimiento: true` pasa a «reducido» (no existía `movimiento`).
        if let (Some(p), Some(t)) = (leido.as_mut(), texto.as_deref())
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(t)
            && v["apariencia"].get("movimiento").is_none()
            && v["apariencia"]["reducir_movimiento"] == true
        {
            p.apariencia.movimiento = "reducido".into();
        }
        match leido {
            Some(p) if p.validar().is_ok() => p,
            _ => Prefs::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Conflicto {
    /// "duplicado" (error), "reservado" (aviso: el navegador lo toma) o "altgr" (aviso: en teclado español AltGr = Ctrl+Alt).
    pub tipo: String,
    pub mensaje: String,
}

/// Combinaciones que Chromium no deja interceptar aunque se llame a `preventDefault`.
const RESERVADOS: [&str; 4] = ["Ctrl+Tab", "Ctrl+Shift+Tab", "Alt+F4", "Ctrl+F4"];

/// Detecta conflictos entre los atajos de la UI y el de RSVP (que es global).
pub fn conflictos(ui: &BTreeMap<String, String>, rsvp: &str) -> Vec<Conflicto> {
    let mut todos: Vec<(String, String)> = vec![];
    for (id, c) in ui {
        if let Ok(n) = normalizar_atajo(c) {
            todos.push((id.clone(), n));
        }
    }
    if let Ok(n) = normalizar_atajo(rsvp) {
        todos.push(("rsvp".into(), n));
    }
    let mut out = vec![];
    for (i, (a, ca)) in todos.iter().enumerate() {
        for (b, cb) in &todos[i + 1..] {
            if ca == cb {
                out.push(Conflicto { tipo: "duplicado".into(), mensaje: format!("«{ca}» está asignado a «{a}» y a «{b}»") });
            }
        }
    }
    for (id, c) in &todos {
        if id != "rsvp" && RESERVADOS.contains(&c.as_str()) {
            out.push(Conflicto { tipo: "reservado".into(), mensaje: format!("«{c}» ({id}) lo reserva el navegador: puede no funcionar en la ventana") });
        }
        if c.starts_with("Ctrl+Alt+") && !c.contains("Shift") && c.len() == "Ctrl+Alt+".len() + 1 && c.chars().last().is_some_and(|x| x.is_ascii_alphanumeric()) {
            out.push(Conflicto { tipo: "altgr".into(), mensaje: format!("«{c}» ({id}) equivale a AltGr+tecla en teclado español: puede romper la escritura de @, € o \\") });
        }
    }
    out
}

#[cfg(test)]
#[path = "prefs_tests.rs"]
mod tests;
