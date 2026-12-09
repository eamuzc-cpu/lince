//! Varias cuentas de Claude Code con rotación automática.
//! Cada cuenta es una carpeta de configuración propia (`memoria/cuentas/<id>/`) que se pasa a `claude` por
//! `CLAUDE_CONFIG_DIR`; la cuenta «principal» (carpeta vacía) usa la configuración normal del usuario.
//! Aquí solo hay metadatos (`memoria/cuentas.json`): nunca se lee ni se copia un archivo de credenciales.
use crate::{
    agente::Salida,
    memoria::unix_secs,
    saldos::Proveedor,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};

pub const PRINCIPAL: &str = "principal";
const PALETA: [&str; 5] = ["#E59A38", "#4CC9B0", "#8FB8DE", "#B79CF2", "#D9534F"];

// ---------- datos ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Estado {
    #[default]
    Lista,
    Agotada,
    SinSesion,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Politica {
    /// Usa la primera lista; pasa a la siguiente solo cuando se agota.
    #[default]
    Prioridad,
    /// Una cuenta por agente (o la de `"*"`), sin rotar.
    Fija,
    /// Round-robin entre las listas.
    Repartir,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsoDia {
    pub turnos: u64,
    pub tokens_in: u64,
    pub tokens_out: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsoModelo {
    pub turnos: u64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub costo_usd_estimado: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Uso {
    pub turnos: u64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub costo_usd_estimado: f64,
    pub por_modelo: BTreeMap<String, UsoModelo>,
    /// Formato anterior a lince.db (fecha local → uso): solo se lee para migrarlo.
    pub por_dia: BTreeMap<String, UsoDia>,
}

/// Última ventana de cupo que reportó la CLI (`rate_limit_event`): sirve de medidor.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Ventana {
    /// 0.0–1.0
    pub utilizacion: f64,
    pub reinicia: u64,
    pub ts: u64,
    /// Últimas lecturas de esta misma ventana (una por turno): de ahí sale el ritmo.
    #[serde(default)]
    pub lecturas: Vec<f64>,
}

impl Ventana {
    /// La ventana tras una lectura nueva; si se reinició, el ritmo empieza de cero.
    pub fn con_lectura(antes: Option<Ventana>, utilizacion: f64, reinicia: u64, ts: u64) -> Ventana {
        let mut lecturas = antes.filter(|v| v.reinicia == reinicia && utilizacion >= v.utilizacion).map(|v| v.lecturas).unwrap_or_default();
        lecturas.push(utilizacion);
        let sobran = lecturas.len().saturating_sub(8);
        lecturas.drain(..sobran);
        Ventana { utilizacion, reinicia, ts, lecturas }
    }

    /// Turnos que quedan al ritmo reciente; `None` mientras no haya ritmo.
    pub fn turnos_restantes(&self) -> Option<u32> {
        let (primera, ultima) = (*self.lecturas.first()?, *self.lecturas.last()?);
        let paso = (ultima - primera) / (self.lecturas.len() - 1) as f64;
        (paso > 0.0).then(|| ((1.0 - ultima).max(0.0) / paso) as u32)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cuenta {
    pub id: String,
    pub nombre: String,
    /// Carpeta de `CLAUDE_CONFIG_DIR`. Vacía = configuración normal de Claude (la cuenta principal).
    #[serde(default)]
    pub carpeta: String,
    /// Lo que reporte la CLI (`claude auth status`).
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub plan: String,
    #[serde(default)]
    pub color: String,
    #[serde(default = "si")]
    pub activa: bool,
    #[serde(default)]
    pub estado: Estado,
    #[serde(default)]
    pub agotada_hasta: Option<u64>,
    #[serde(default)]
    pub uso: Uso,
    #[serde(default)]
    pub ventana: Option<Ventana>,
    #[serde(default)]
    pub ultima_vez: Option<u64>,
}

fn si() -> bool {
    true
}
fn horas_defecto() -> u64 {
    5
}

impl Cuenta {
    pub fn nueva(id: &str, nombre: &str, carpeta: &str, color: &str) -> Self {
        Self {
            id: id.into(),
            nombre: nombre.into(),
            carpeta: carpeta.into(),
            email: String::new(),
            plan: String::new(),
            color: color.into(),
            activa: true,
            estado: Estado::Lista,
            agotada_hasta: None,
            uso: Uso::default(),
            ventana: None,
            ultima_vez: None,
        }
    }

    /// Carpeta de configuración a pasar por `CLAUDE_CONFIG_DIR`; `None` = la normal del usuario.
    pub fn dir_config(&self) -> Option<&Path> {
        (!self.carpeta.is_empty()).then(|| Path::new(&self.carpeta))
    }
}

/// Contenido de `memoria/cuentas.json`. El orden de `cuentas` ES la prioridad.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Datos {
    pub politica: Politica,
    /// Horas de espera si la CLI no dice cuándo se reinicia el cupo.
    pub horas_reinicio: u64,
    /// agente → cuenta (para la política «fija»); `"*"` vale para todos.
    pub asignacion: BTreeMap<String, String>,
    pub cuentas: Vec<Cuenta>,
    /// Cuentas de otros proveedores (hoy DeepSeek). Van aparte para que la rotación de Claude no las vea.
    pub apis: Vec<CuentaApi>,
    /// Umbrales y refresco del monitor de saldos.
    pub saldos: AjustesSaldos,
}

/// Una cuenta que se usa por llave de API. Aquí nunca va la llave: solo de dónde sale.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CuentaApi {
    pub id: String,
    pub nombre: String,
    pub proveedor: Proveedor,
    /// `opencode`, `env:NOMBRE` o `dpapi` (cifrada en `memoria/cuentas/<id>/llave.bin`).
    pub fuente: String,
    /// Monto de la última recarga, indicado por el usuario.
    #[serde(default)]
    pub referencia: Option<f64>,
    /// Mayor saldo visto: referencia cuando no hay otra.
    #[serde(default)]
    pub max_visto: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AjustesSaldos {
    /// % de uso desde el que una cuenta se da por agotada.
    pub umbral_pct: u32,
    /// Saldo mínimo de DeepSeek, en su moneda.
    pub umbral_saldo: f64,
    pub refresco_min: u32,
    pub refresco_deepseek_min: u32,
}

impl Default for AjustesSaldos {
    fn default() -> Self {
        Self { umbral_pct: 98, umbral_saldo: 0.10, refresco_min: 5, refresco_deepseek_min: 10 }
    }
}

impl AjustesSaldos {
    pub fn validar(&self) -> Result<(), &'static str> {
        if !(50..=100).contains(&self.umbral_pct) {
            return Err("umbral de rotación: entre 50 y 100 %");
        }
        if !(0.0..=1000.0).contains(&self.umbral_saldo) {
            return Err("saldo mínimo: entre 0 y 1000");
        }
        if !(1..=120).contains(&self.refresco_min) || !(1..=120).contains(&self.refresco_deepseek_min) {
            return Err("intervalo de refresco: entre 1 y 120 minutos");
        }
        Ok(())
    }
}

/// La cuenta de DeepSeek que siempre existe: su llave es la de `DEEPSEEK_API_KEY` o la de opencode.
pub const DEEPSEEK: &str = "deepseek";

fn deepseek_base() -> CuentaApi {
    CuentaApi { id: DEEPSEEK.into(), nombre: "DeepSeek".into(), proveedor: Proveedor::Deepseek, fuente: "opencode".into(), referencia: None, max_visto: 0.0 }
}

impl Default for Datos {
    fn default() -> Self {
        Self {
            politica: Politica::Prioridad,
            horas_reinicio: horas_defecto(),
            asignacion: BTreeMap::new(),
            cuentas: vec![Cuenta::nueva(PRINCIPAL, "Principal", "", PALETA[0])],
            apis: vec![],
            saldos: AjustesSaldos::default(),
        }
    }
}

impl Datos {
    /// Las cuentas de DeepSeek: la de opencode (esté o no guardada) y las agregadas por el usuario.
    pub fn cuentas_deepseek(&self) -> Vec<CuentaApi> {
        let mut v: Vec<CuentaApi> = self.apis.iter().filter(|c| c.proveedor == Proveedor::Deepseek).cloned().collect();
        if !v.iter().any(|c| c.id == DEEPSEEK) {
            v.insert(0, deepseek_base());
        }
        v
    }

    /// Todos los ids en uso (Claude y API) como cuentas, para `id_desde_nombre`: comparten `memoria/cuentas/`.
    pub fn con_ids_ocupados(&self) -> Vec<Cuenta> {
        let apis = self.cuentas_deepseek().into_iter().map(|c| Cuenta::nueva(&c.id, &c.nombre, "", PALETA[0]));
        self.cuentas.iter().cloned().chain(apis).collect()
    }

    /// Para cambiar una cuenta de DeepSeek; la de opencode se guarda la primera vez que se toca.
    pub fn cuenta_deepseek_mut(&mut self, id: &str) -> Option<&mut CuentaApi> {
        if id == DEEPSEEK && !self.apis.iter().any(|c| c.id == DEEPSEEK) {
            self.apis.insert(0, deepseek_base());
        }
        self.apis.iter_mut().find(|c| c.id == id)
    }

    fn utilizable(c: &Cuenta, ahora: u64) -> bool {
        c.activa
            && match c.estado {
                Estado::Lista => true,
                Estado::Agotada => c.agotada_hasta.is_some_and(|h| h <= ahora),
                Estado::SinSesion | Estado::Error => false,
            }
    }

    /// Las cuentas agotadas cuya hora ya pasó vuelven a `lista`. Devuelve sus ids.
    pub fn reactivar(&mut self, ahora: u64) -> Vec<String> {
        let mut ids = vec![];
        for c in &mut self.cuentas {
            if c.estado == Estado::Agotada && c.agotada_hasta.is_some_and(|h| h <= ahora) {
                c.estado = Estado::Lista;
                c.agotada_hasta = None;
                ids.push(c.id.clone());
            }
        }
        ids
    }

    /// La cuenta que toca para `agente`, sin las `excluidas` (ya probadas en esta orden). `rr` es el contador del reparto.
    pub fn elegir(&self, agente: &str, excluidas: &[String], ahora: u64, rr: usize) -> Option<&Cuenta> {
        let libre = |c: &&Cuenta| !excluidas.contains(&c.id) && Self::utilizable(c, ahora);
        if self.politica != Politica::Fija
            && let Some(c) = self.asignacion.get(agente).and_then(|id| self.por_id(id)).filter(libre)
        {
            return Some(c); // «el director siempre en la cuenta A»: si A no sirve, sigue la política normal
        }
        match self.politica {
            Politica::Prioridad => self.cuentas.iter().find(libre),
            Politica::Repartir => {
                let v: Vec<&Cuenta> = self.cuentas.iter().filter(libre).collect();
                (!v.is_empty()).then(|| v[rr % v.len()])
            }
            Politica::Fija => {
                let fija = self.asignacion.get(agente).or_else(|| self.asignacion.get("*"));
                let c = match fija {
                    Some(id) => self.cuentas.iter().find(|c| &c.id == id),
                    None => self.cuentas.iter().find(|c| c.activa),
                };
                c.filter(libre)
            }
        }
    }

    pub fn por_id(&self, id: &str) -> Option<&Cuenta> {
        self.cuentas.iter().find(|c| c.id == id)
    }

    /// Por qué no queda ninguna cuenta, en una frase para el usuario.
    pub fn motivo_sin_cuentas(&self, ahora: u64, offset_s: i64) -> String {
        let activas: Vec<&Cuenta> = self.cuentas.iter().filter(|c| c.activa).collect();
        if activas.is_empty() {
            return "no hay cuentas activas: activa una en Configuración → Cuentas".into();
        }
        let vuelve = activas.iter().filter(|c| c.estado == Estado::Agotada).filter_map(|c| c.agotada_hasta).filter(|h| *h > ahora).min();
        let sin_sesion: Vec<&str> = activas.iter().filter(|c| c.estado == Estado::SinSesion).map(|c| c.nombre.as_str()).collect();
        match (vuelve, sin_sesion.is_empty()) {
            (Some(h), true) => format!("todas las cuentas agotadas hasta {}", hora_local(h, offset_s)),
            (Some(h), false) => format!("todas las cuentas agotadas hasta {} (sin sesión: {})", hora_local(h, offset_s), sin_sesion.join(", ")),
            (None, false) => format!("ninguna cuenta con sesión iniciada (sin sesión: {}): inicia sesión en Configuración → Cuentas", sin_sesion.join(", ")),
            (None, true) => "ninguna cuenta disponible: revisa su estado en Configuración → Cuentas".into(),
        }
    }

    /// Suma el uso de una llamada a los totales de la cuenta `id` (por fecha, está en lince.db).
    pub fn sumar_uso(&mut self, id: &str, u: &UsoEvento) {
        let Some(c) = self.cuentas.iter_mut().find(|c| c.id == id) else { return };
        let uso = &mut c.uso;
        uso.turnos += 1;
        uso.tokens_in += u.tokens_in;
        uso.tokens_out += u.tokens_out;
        uso.costo_usd_estimado += u.costo_usd;
        for (modelo, tin, tout, costo) in &u.por_modelo {
            let m = uso.por_modelo.entry(modelo.clone()).or_default();
            m.turnos += 1;
            m.tokens_in += tin;
            m.tokens_out += tout;
            m.costo_usd_estimado += costo;
        }

    }

    /// Normaliza lo leído de disco: ids válidos y únicos, carpetas dentro de `raiz`, al menos una cuenta.
    fn sanear(&mut self, raiz: &Path) {
        let mut vistos: Vec<String> = vec![];
        self.cuentas.retain(|c| id_valido(&c.id) && !vistos.contains(&c.id) && {
            vistos.push(c.id.clone());
            true
        });
        for c in &mut self.cuentas {
            // La carpeta nunca se toma de lo escrito en el JSON: es siempre `raiz/<id>` o vacía (principal).
            c.carpeta = if c.carpeta.is_empty() { String::new() } else { raiz.join(&c.id).to_string_lossy().into_owned() };
            if c.color.is_empty() {
                c.color = PALETA[0].into();
            }
        }
        if self.cuentas.is_empty() {
            self.cuentas = Datos::default().cuentas;
        }
        self.horas_reinicio = self.horas_reinicio.clamp(1, 168);
        // El id de una cuenta de API también acaba en una ruta (`llave.bin`).
        let mut vistos: Vec<String> = vec![];
        self.apis.retain(|c| id_valido(&c.id) && !vistos.contains(&c.id) && {
            vistos.push(c.id.clone());
            true
        });
        if self.saldos.validar().is_err() {
            self.saldos = AjustesSaldos::default();
        }
    }
}

// ---------- lo que sale de la CLI ----------

/// Uso de una llamada (línea `result` del stream-json).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UsoEvento {
    /// Entrada total: tokens nuevos + escritura y lectura de caché.
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub costo_usd: f64,
    /// (modelo, tokens_in, tokens_out, costo)
    pub por_modelo: Vec<(String, u64, u64, f64)>,
}

/// Cupo que reporta la CLI en `rate_limit_event` (también sale cuando todo va bien).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cupo {
    /// Solo `status: "rejected"` cuenta como agotada.
    pub rechazado: bool,
    pub utilizacion: Option<f64>,
    pub reinicia: Option<u64>,
}

/// Se alcanzó el límite; `hasta` es el epoch de reinicio si la CLI lo dijo.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Limite {
    pub hasta: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub enum Fallo {
    Limite(Option<u64>),
    SinSesion,
    Otro,
}

/// Clasifica el texto de un fallo de `claude -p`. Solo debe llamarse sobre salidas que YA fallaron
/// (un resultado correcto puede mencionar «429» sin que sea un límite).
pub fn clasificar(texto: &str, ahora: u64, offset_s: i64) -> Fallo {
    let t = texto.to_lowercase();
    let tiene = |ps: &[&str]| ps.iter().any(|p| t.contains(p));
    if tiene(&["not logged in", "please run /login", "no_credential", "invalid api key", "oauth token has expired", "authentication_error", "authentication_failed"]) {
        return Fallo::SinSesion;
    }
    let es_limite = tiene(&["usage limit", "limit reached", "hit your limit", "weekly limit", "5-hour limit", "session limit", "rate_limit", "rate limit", "too many requests"])
        || (t.contains("429") && tiene(&["error", "rate", "limit"]));
    if es_limite { Fallo::Limite(reinicio(texto, ahora, offset_s)) } else { Fallo::Otro }
}

/// Epoch de reinicio dentro de un mensaje de límite: «…reached|1760000000» o «resets at 3:30pm» / «resets 15:30».
/// shortcut: la hora sin zona se toma como hora local de esta PC (la CLI imprime la del usuario); si hay que
/// respetar otra zona, interpretar el «(America/…)» del mensaje.
pub fn reinicio(texto: &str, ahora: u64, offset_s: i64) -> Option<u64> {
    if let Some((_, resto)) = texto.rsplit_once('|') {
        let digitos: String = resto.trim().chars().take_while(char::is_ascii_digit).collect();
        if let Ok(n) = digitos.parse::<u64>() {
            let n = if n > 100_000_000_000 { n / 1000 } else { n };
            if n > ahora {
                return Some(n);
            }
        }
    }
    let bajo = texto.to_lowercase();
    let desde = bajo.find("reset")? + 5;
    let resto: String = bajo[desde..].chars().take(40).collect();
    let (h, m) = hora_en(&resto)?;
    let local = ahora as i64 + offset_s;
    let mut c = local - local.rem_euclid(86_400) + i64::from(h) * 3600 + i64::from(m) * 60;
    if c <= local {
        c += 86_400;
    }
    u64::try_from(c - offset_s).ok()
}

/// Primera hora del texto: «3pm», «3:30 pm», «15:30». `None` si no hay o está fuera de rango.
pub(crate) fn hora_en(s: &str) -> Option<(u32, u32)> {
    let ini = s.find(|c: char| c.is_ascii_digit())?;
    let mut it = s[ini..].chars().peekable();
    let num = |it: &mut std::iter::Peekable<std::str::Chars>| {
        let mut n = String::new();
        while n.len() < 2 && it.peek().is_some_and(char::is_ascii_digit) {
            n.extend(it.next());
        }
        n.parse::<u32>().ok()
    };
    let mut h = num(&mut it)?;
    let mut m = 0;
    let con_minutos = it.peek() == Some(&':');
    if con_minutos {
        it.next();
        m = num(&mut it)?;
    }
    let resto: String = it.collect();
    let resto = resto.trim_start();
    let (pm, am) = (resto.starts_with("pm") || resto.starts_with("p.m"), resto.starts_with("am") || resto.starts_with("a.m"));
    if pm || am {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + if pm { 12 } else { 0 };
    }
    (h < 24 && m < 60).then_some((h, m))
}

// ---------- hora local ----------

/// Segundos que la hora local de esta PC se adelanta (o atrasa) respecto de UTC.
#[cfg(windows)]
pub fn offset_local_s() -> i64 {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    // SAFETY: `tz` es una estructura de salida válida y del tamaño que espera la API; la función solo la rellena.
    let (id, tz) = unsafe {
        let mut tz: TIME_ZONE_INFORMATION = std::mem::zeroed();
        (GetTimeZoneInformation(&mut tz), tz)
    };
    let extra = if id == 2 { tz.DaylightBias } else { tz.StandardBias }; // 2 = TIME_ZONE_ID_DAYLIGHT
    -(i64::from(tz.Bias) + i64::from(extra)) * 60
}

#[cfg(not(windows))]
pub fn offset_local_s() -> i64 {
    0
}

/// «HH:MM» local de un epoch.
pub fn hora_local(epoch: u64, offset_s: i64) -> String {
    let d = (epoch as i64 + offset_s).rem_euclid(86_400);
    format!("{:02}:{:02}", d / 3600, d % 3600 / 60)
}

// ---------- ids ----------

/// Los ids acaban siendo nombre de carpeta: solo `a-z 0-9 -`.
pub fn id_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 24 && !id.starts_with('-') && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Id libre a partir de un nombre: «Cuenta de Ana» → `cuenta-de-ana` (con `-2`, `-3`… si ya existe).
pub fn id_desde_nombre(nombre: &str, existentes: &[Cuenta]) -> String {
    let mut base: String = nombre
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    base.truncate(18);
    let base = base.trim_end_matches('-');
    let base = if base.is_empty() { "cuenta" } else { base };
    let libre = |id: &str| !existentes.iter().any(|c| c.id == id);
    if libre(base) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base}-{n}")).find(|id| libre(id)).unwrap_or_else(|| base.to_string())
}

// ---------- almacén compartido ----------

pub struct Cuentas {
    ruta: PathBuf,
    /// `%LOCALAPPDATA%\Lince\cuentas`: dentro viven las carpetas de cada cuenta.
    pub raiz: PathBuf,
    datos: Mutex<Datos>,
    rr: AtomicUsize,
}

impl Cuentas {
    #[cfg(test)]
    pub fn cargar(orq: &Path) -> Self {
        Self::cargar_en(orq, orq.join("memoria").join("cuentas"))
    }

    /// Lee `memoria/cuentas.json` (o crea el de por defecto con la cuenta principal). Las carpetas de las cuentas
    /// cuelgan de `raiz`.
    pub fn cargar_en(orq: &Path, raiz: PathBuf) -> Self {
        let ruta = orq.join("memoria").join("cuentas.json");
        let mut datos: Datos = std::fs::read_to_string(&ruta).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        datos.sanear(&raiz);
        let c = Self::nueva(ruta, raiz, datos);
        c.guardar(&c.bloquear());
        c
    }

    pub fn nueva(ruta: PathBuf, raiz: PathBuf, datos: Datos) -> Self {
        Self { ruta, raiz, datos: Mutex::new(datos), rr: AtomicUsize::new(0) }
    }

    fn bloquear(&self) -> MutexGuard<'_, Datos> {
        self.datos.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Escribe el JSON (a un temporal y renombrando: un corte a medias no deja el archivo roto).
    fn guardar(&self, d: &Datos) {
        let Ok(txt) = serde_json::to_string_pretty(d) else { return };
        if let Some(p) = self.ruta.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let tmp = self.ruta.with_extension("json.tmp");
        if std::fs::write(&tmp, txt).is_ok() && std::fs::rename(&tmp, &self.ruta).is_err() {
            crate::registro("no se pudo guardar cuentas.json");
        }
    }

    pub fn datos(&self) -> Datos {
        self.bloquear().clone()
    }

    /// Aplica `f` a los datos y los guarda. Sin `.await` dentro: el candado no se retiene entre esperas.
    pub fn mutar<R>(&self, f: impl FnOnce(&mut Datos) -> R) -> R {
        let mut d = self.bloquear();
        let r = f(&mut d);
        self.guardar(&d);
        r
    }

    /// Reactiva las vencidas y devuelve (id, nombre) de cada una.
    pub fn reactivar(&self, ahora: u64) -> Vec<(String, String)> {
        let mut d = self.bloquear();
        let ids = d.reactivar(ahora);
        if ids.is_empty() {
            return vec![];
        }
        self.guardar(&d);
        ids.into_iter()
            .map(|id| {
                let nombre = d.por_id(&id).map(|c| c.nombre.clone()).unwrap_or_default();
                (id, nombre)
            })
            .collect()
    }

    pub fn elegir(&self, agente: &str, excluidas: &[String]) -> Option<Cuenta> {
        let ahora = unix_secs();
        let mut d = self.bloquear();
        let cambio = !d.reactivar(ahora).is_empty();
        let rr = self.rr.load(Ordering::Relaxed);
        let c = d.elegir(agente, excluidas, ahora, rr).cloned();
        if c.is_some() {
            self.rr.fetch_add(1, Ordering::Relaxed);
        }
        if cambio {
            self.guardar(&d);
        }
        c
    }

    /// Cambia el estado de una cuenta. `true` si algo cambió.
    pub fn marcar(&self, id: &str, estado: Estado, hasta: Option<u64>) -> bool {
        self.mutar(|d| {
            let Some(c) = d.cuentas.iter_mut().find(|c| c.id == id) else { return false };
            let cambio = c.estado != estado || c.agotada_hasta != hasta;
            (c.estado, c.agotada_hasta) = (estado, hasta);
            cambio
        })
    }

    pub fn motivo_sin_cuentas(&self) -> String {
        self.bloquear().motivo_sin_cuentas(unix_secs(), offset_local_s())
    }

    pub fn horas_reinicio(&self) -> u64 {
        self.bloquear().horas_reinicio
    }

    pub fn evento_estado(&self, id: &str) -> Option<Value> {
        let d = self.bloquear();
        let c = d.por_id(id)?;
        Some(json!({"t":"cuenta","id":c.id,"nombre":c.nombre,"estado":c.estado,"hasta":c.agotada_hasta}))
    }
}

// ---------- una ronda de intentos para una misma orden ----------

/// Intentos de UNA orden. Cada cuenta se prueba una sola vez (`probadas`): así no hay bucle infinito.
///
/// ```ignore
/// let mut ronda = Ronda::nueva(&cuentas, &emitir, "director", None);
/// let r = loop {
///     let c = match ronda.siguiente() { Ok(c) => c, Err(r) => break r };
///     let r = correr(&c).await;
///     if let Some(r) = ronda.terminar(&c, r) { break r }
/// };
/// ```
pub struct Ronda<'a> {
    cuentas: &'a Cuentas,
    emitir: &'a (dyn Fn(Value) + Sync),
    agente: &'a str,
    orden: Option<u64>,
    probadas: Vec<String>,
    /// (nombre, motivo) de la cuenta que acaba de fallar: se anuncia al elegir la siguiente.
    de: Option<(String, &'static str)>,
}

impl<'a> Ronda<'a> {
    pub fn nueva(cuentas: &'a Cuentas, emitir: &'a (dyn Fn(Value) + Sync), agente: &'a str, orden: Option<u64>) -> Self {
        Self { cuentas, emitir, agente, orden, probadas: vec![], de: None }
    }

    /// La próxima cuenta a probar, o la salida de fallo si no queda ninguna («necesita ayuda»).
    #[expect(clippy::result_large_err, reason = "el Err es la Salida que se devuelve tal cual; ocurre una vez por orden")]
    pub fn siguiente(&mut self) -> Result<Cuenta, Salida> {
        let Some(c) = self.cuentas.elegir(self.agente, &self.probadas) else {
            return Err(Salida { ok: false, ayuda: true, motivo: self.cuentas.motivo_sin_cuentas(), ..Salida::default() });
        };
        self.probadas.push(c.id.clone());
        if let Some((de, motivo)) = self.de.take() {
            (self.emitir)(json!({"t":"rotacion","agente":self.agente,"de":de,"motivo":motivo,"a":c.nombre,"orden_id":self.orden}));
        }
        (self.emitir)(json!({"t":"cuenta_uso","agente":self.agente,"cuenta":c.id,"nombre":c.nombre,"orden_id":self.orden}));
        Ok(c)
    }

    /// Anota el resultado de la llamada hecha con `c`. `Some(salida)` si termina aquí; `None` si hay que reintentar
    /// la MISMA orden con otra cuenta (la de `c` se agotó o no tiene sesión).
    pub fn terminar(&mut self, c: &Cuenta, mut r: Salida) -> Option<Salida> {
        r.cuenta = Some(c.id.clone());
        let ahora = unix_secs();
        self.cuentas.mutar(|d| {
            if let Some(u) = &r.uso {
                d.sumar_uso(&c.id, u);
            }
            if let Some(cuenta) = d.cuentas.iter_mut().find(|x| x.id == c.id) {
                cuenta.ultima_vez = Some(ahora);
                if let Some(cu) = r.cupo.as_ref().filter(|q| q.utilizacion.is_some() && q.reinicia.is_some()) {
                    cuenta.ventana = Some(Ventana::con_lectura(cuenta.ventana.take(), cu.utilizacion.unwrap_or(0.0), cu.reinicia.unwrap_or(0), ahora));
                }
            }
        });
        let nuevo = if r.ok {
            Some((Estado::Lista, None))
        } else if let Some(l) = r.limite {
            Some((Estado::Agotada, Some(l.hasta.unwrap_or(ahora + self.cuentas.horas_reinicio() * 3600))))
        } else if r.sin_sesion {
            Some((Estado::SinSesion, None))
        } else {
            None
        };
        if let Some((estado, hasta)) = nuevo
            && self.cuentas.marcar(&c.id, estado, hasta)
            && let Some(ev) = self.cuentas.evento_estado(&c.id)
        {
            (self.emitir)(ev);
        }
        if !r.ok && (r.limite.is_some() || r.sin_sesion) {
            self.de = Some((c.nombre.clone(), if r.limite.is_some() { "agotada" } else { "sin_sesion" }));
            return None;
        }
        Some(r)
    }
}

#[cfg(test)]
#[path = "cuentas_tests.rs"]
mod tests;
