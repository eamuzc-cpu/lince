//! Cuotas y saldos de todas las IAs (plan v7): Claude (`claude -p /usage`), Gemini (`agy usage --json`) y
//! DeepSeek (`GET /user/balance`). Ninguna consulta gasta tokens. Una tarea de fondo refresca cada cuenta y publica
//! el resultado por el mismo SSE del monitor del sistema (una conexión menos que gastar del navegador).
//! La llave de DeepSeek vive en [`Llave`]: no se imprime, no se serializa y solo viaja a `api.deepseek.com`.
use crate::{
    Compartido,
    config::AgenteCfg,
    cuentas::{self, AjustesSaldos, Cuenta, CuentaApi, Datos, Estado as EstadoCta},
    memoria::{fecha, unix_secs},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    path::Path,
    process::Stdio,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

/// Tiempo máximo de cada consulta.
const LIMITE: Duration = Duration::from_secs(20);
/// Espera mínima entre dos consultas de la misma cuenta pedidas por órdenes que terminan.
const DEBOUNCE_S: u64 = 30;
const URL_SALDO: &str = "https://api.deepseek.com/user/balance";

// ---------- modelo ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Proveedor {
    Claude,
    Gemini,
    Deepseek,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EstadoSaldo {
    Ok,
    /// La última consulta falló: se muestra el dato anterior.
    #[default]
    Viejo,
    Error,
    /// Sin sesión iniciada o sin llave.
    SinSesion,
}

/// Color por presión: cian < 60 %, ámbar < 85 %, bermellón desde 85 %.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Nivel {
    Cian,
    Ambar,
    Berm,
}

pub fn nivel(usado: f64) -> Nivel {
    if usado >= 0.85 {
        Nivel::Berm
    } else if usado >= 0.60 {
        Nivel::Ambar
    } else {
        Nivel::Cian
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VentanaSaldo {
    /// Claude: `5h`, `semana`, `semana-<modelo>`; Gemini: el id del bucket; DeepSeek: `saldo`.
    pub id: String,
    /// 0.0–1.0
    pub usado: f64,
    /// Epoch de reinicio, si se pudo saber.
    pub reinicia: Option<u64>,
    /// El texto original del reinicio (por si no se pudo convertir).
    pub reinicia_texto: Option<String>,
    pub etiqueta: String,
    /// Grupo de modelos (Gemini).
    pub grupo: Option<String>,
    pub nivel: Nivel,
}

impl VentanaSaldo {
    fn nueva(id: impl Into<String>, usado: f64, etiqueta: impl Into<String>) -> Self {
        let usado = if usado.is_finite() { usado.clamp(0.0, 1.0) } else { 0.0 };
        Self { id: id.into(), usado, reinicia: None, reinicia_texto: None, etiqueta: etiqueta.into(), grupo: None, nivel: nivel(usado) }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Dinero {
    pub moneda: String,
    pub monto: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Saldo {
    pub cuenta_id: String,
    pub proveedor: Proveedor,
    pub nombre: String,
    pub ventanas: Vec<VentanaSaldo>,
    pub saldo_monetario: Option<Dinero>,
    pub estado: EstadoSaldo,
    /// Por qué no hay dato fresco («sin llave», «sin sesión»…).
    pub motivo: Option<String>,
    /// Epoch del último dato bueno.
    pub actualizado: Option<u64>,
    /// DeepSeek `is_available`; en los demás siempre `true`.
    pub disponible: bool,
}

impl Saldo {
    fn vacio(proveedor: Proveedor, cuenta_id: &str, nombre: &str) -> Self {
        Self {
            cuenta_id: cuenta_id.into(),
            proveedor,
            nombre: nombre.into(),
            ventanas: vec![],
            saldo_monetario: None,
            estado: EstadoSaldo::Viejo,
            motivo: Some("consultando…".into()),
            actualizado: None,
            disponible: true,
        }
    }
}

// ---------- llave ----------

/// Una llave de API. Sin `Serialize` ni `Display`, y su `Debug` no muestra nada.
#[derive(Clone, PartialEq)]
pub struct Llave(String);

impl Llave {
    /// `None` si está vacía, es enorme o lleva caracteres que no van en una cabecera HTTP.
    pub fn nueva(texto: &str) -> Option<Self> {
        let t = texto.trim();
        (!t.is_empty() && t.len() <= 512 && t.chars().all(|c| c.is_ascii_graphic())).then(|| Self(t.to_string()))
    }

    /// Solo para cifrarla o ponerla en la cabecera de la petición a DeepSeek.
    pub fn secreto(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Llave {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Llave(***)")
    }
}

/// La entrada `deepseek` (tipo `api`) del `auth.json` de opencode. Ninguna otra entrada vale:
/// mandar la llave de otro proveedor a DeepSeek sería filtrarla.
pub fn llave_de_auth(texto: &str) -> Option<Llave> {
    let v: Value = serde_json::from_str(texto).ok()?;
    let e = v.get("deepseek")?;
    if e.get("type")?.as_str()? != "api" {
        return None;
    }
    Llave::nueva(e.get("key")?.as_str()?)
}

fn llave_de(c: &CuentaApi, raiz: &Path, home: &Path) -> Option<Llave> {
    let de_env = |n: &str| std::env::var(n).ok().and_then(|v| Llave::nueva(&v));
    match c.fuente.as_str() {
        "opencode" => crate::llaves::valor("DEEPSEEK_API_KEY") // la de Configuración, o la variable de Windows
            .or_else(|| std::fs::read_to_string(home.join(".local/share/opencode/auth.json")).ok().and_then(|t| llave_de_auth(&t))),
        "dpapi" if cuentas::id_valido(&c.id) => std::fs::read(raiz.join(&c.id).join("llave.bin"))
            .ok()
            .and_then(|b| crate::dpapi::descifrar(&b))
            .and_then(|b| String::from_utf8(b).ok())
            .and_then(|t| Llave::nueva(&t)),
        f => f.strip_prefix("env:").and_then(de_env),
    }
}

// ---------- fechas ----------

/// Días desde 1970-01-01 de una fecha civil (inversa de `memoria::fecha`, algoritmo de Howard Hinnant).
fn dias(anio: i64, mes: i64, dia: i64) -> i64 {
    let a = if mes <= 2 { anio - 1 } else { anio };
    let era = a.div_euclid(400);
    let yoe = a - era * 400;
    let doy = (153 * (if mes > 2 { mes - 3 } else { mes + 9 }) + 2) / 5 + dia - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `2026-12-08T12:20:50Z` (con o sin fracción de segundo) → epoch. `None` para 1970 («sin reinicio») o formato raro.
/// shortcut: solo UTC (`Z`), que es lo que da `agy`; si llega con `+hh:mm`, restar ese desfase.
pub fn iso_a_epoch(s: &str) -> Option<u64> {
    let (f, h) = s.strip_suffix('Z')?.split_once('T')?;
    let mut f = f.split('-').map(|x| x.parse::<i64>().ok());
    let mut h = h.split('.').next()?.split(':').map(|x| x.parse::<i64>().ok());
    let (a, m, d) = (f.next()??, f.next()??, f.next()??);
    let (hh, mm, ss) = (h.next()??, h.next()??, h.next()??);
    if !(1970..=9999).contains(&a) || !(1..=12).contains(&m) || !(1..=31).contains(&d) || !(0..24).contains(&hh) || !(0..60).contains(&mm) || !(0..61).contains(&ss) {
        return None;
    }
    u64::try_from(dias(a, m, d) * 86_400 + hh * 3600 + mm * 60 + ss).ok().filter(|e| *e > 0)
}

/// Reinicio tal como lo imprime `/usage`: «Dec 4, 6:49pm (America/Santiago)», «Dec 10, 10am», «Dec 10» o «6:50pm».
/// `offset_s` es el de esta PC: Claude imprime la hora en la zona del equipo.
/// shortcut: se usa el desfase de hoy; un reinicio al otro lado del cambio de horario queda corrido 1 h.
pub fn fecha_reinicio(texto: &str, ahora: u64, offset_s: i64) -> Option<u64> {
    const MESES: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let t = texto.split('(').next()?.trim().to_lowercase();
    let mes = t.get(..3).and_then(|p| MESES.iter().position(|m| *m == p));
    let Some(mes) = mes else { return cuentas::reinicio(&format!("reset {t}"), ahora, offset_s) };
    let resto = t.trim_start_matches(|c: char| c.is_ascii_alphabetic()).trim_start();
    let fin = resto.find(|c: char| !c.is_ascii_digit()).unwrap_or(resto.len());
    let dia: i64 = resto[..fin].parse().ok().filter(|d| (1..=31).contains(d))?;
    let hora = resto[fin..].trim_start_matches([',', ' ']);
    let hora = hora.strip_prefix("at ").unwrap_or(hora);
    let (h, m) = if hora.chars().any(|c| c.is_ascii_digit()) { cuentas::hora_en(hora)? } else { (0, 0) };
    let anio: i64 = fecha(u64::try_from(ahora as i64 + offset_s).ok()?).get(..4)?.parse().ok()?;
    let epoch = |a: i64| dias(a, mes as i64 + 1, dia) * 86_400 + i64::from(h) * 3600 + i64::from(m) * 60 - offset_s;
    let mut e = epoch(anio);
    if e + 86_400 < ahora as i64 {
        e = epoch(anio + 1); // «Jan 2» leído en diciembre
    }
    u64::try_from(e).ok()
}

// ---------- parseo de cada proveedor ----------

/// Líneas `Current session: 13% used · resets …` y `Current week (…): …` de `claude -p "/usage"`.
pub fn parsear_usage_claude(texto: &str, ahora: u64, offset_s: i64) -> Vec<VentanaSaldo> {
    let mut v = vec![];
    for linea in texto.lines().map(str::trim) {
        let Some((cabeza, resto)) = linea.split_once(':') else { continue };
        let (id, etiqueta) = if cabeza == "Current session" {
            ("5h".to_string(), "Sesión 5 h".to_string())
        } else if let Some(modelo) = cabeza.strip_prefix("Current week (").and_then(|m| m.strip_suffix(')')) {
            if modelo == "all models" {
                ("semana".to_string(), "Semana".to_string())
            } else {
                (format!("semana-{}", modelo.to_lowercase().replace(' ', "-")), format!("Semana · {modelo}"))
            }
        } else {
            continue;
        };
        let Some((pct, cola)) = resto.split_once("% used") else { continue };
        let Ok(pct) = pct.trim().parse::<f64>() else { continue };
        let mut w = VentanaSaldo::nueva(id, pct / 100.0, etiqueta);
        if let Some((_, r)) = cola.split_once("resets ") {
            w.reinicia = fecha_reinicio(r, ahora, offset_s);
            w.reinicia_texto = Some(r.trim().to_string());
        }
        v.push(w);
    }
    v
}

/// `agy usage --json`: `command.data.groups[].buckets[]`.
pub fn parsear_agy(texto: &str) -> Result<Vec<VentanaSaldo>, String> {
    let json = texto.find('{').map(|i| &texto[i..]).ok_or("agy no devolvió JSON")?;
    let v: Value = serde_json::Deserializer::from_str(json).into_iter().next().ok_or("agy no devolvió JSON")?.map_err(|_| "agy no devolvió JSON válido")?;
    let grupos = v.pointer("/command/data/groups").and_then(Value::as_array).ok_or("agy no informó cuotas (¿sesión iniciada?)")?;
    let mut out = vec![];
    for g in grupos {
        let grupo = g["name"].as_str().unwrap_or("Gemini");
        for b in g["buckets"].as_array().into_iter().flatten() {
            let (Some(id), Some(queda)) = (b["id"].as_str(), b["remaining_fraction"].as_f64()) else { continue };
            let ventana = match b["window"].as_str() {
                Some("weekly") => "Semana",
                Some("5h") => "5 h",
                Some(o) => o,
                None => id,
            };
            let mut w = VentanaSaldo::nueva(id, 1.0 - queda, format!("{ventana} · {}", grupo.trim_end_matches(" models").trim_end_matches(" Models")));
            w.reinicia = b["reset_time"].as_str().and_then(iso_a_epoch);
            w.grupo = Some(grupo.to_string());
            out.push(w);
        }
    }
    if out.is_empty() { Err("agy no informó cuotas".into()) } else { Ok(out) }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Balance {
    pub disponible: bool,
    pub moneda: String,
    pub monto: f64,
}

/// `GET /user/balance`. Si hay varias monedas se prefiere USD.
pub fn parsear_balance(texto: &str) -> Result<Balance, String> {
    let v: Value = serde_json::from_str(texto).map_err(|_| "DeepSeek no devolvió JSON válido")?;
    let disponible = v["is_available"].as_bool().ok_or("respuesta de DeepSeek sin is_available")?;
    let infos = v["balance_infos"].as_array().ok_or("respuesta de DeepSeek sin balance_infos")?;
    let info = infos.iter().find(|i| i["currency"] == "USD").or_else(|| infos.first()).ok_or("DeepSeek no informó ningún saldo")?;
    let monto = info["total_balance"].as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| info["total_balance"].as_f64());
    Ok(Balance {
        disponible,
        moneda: info["currency"].as_str().unwrap_or("?").to_string(),
        monto: monto.filter(|m| m.is_finite()).ok_or("saldo de DeepSeek ilegible")?,
    })
}

/// DeepSeek no tiene límite: el anillo se mide contra la recarga que indicó el usuario, o el mayor saldo visto.
pub fn referencia_deepseek(usuario: Option<f64>, max_visto: f64, saldo: f64) -> f64 {
    usuario.filter(|r| r.is_finite() && *r > 0.0).unwrap_or_else(|| max_visto.max(saldo))
}

/// `1 - saldo/referencia`, acotado a 0–1. Sin referencia (nunca hubo saldo) está todo gastado.
pub fn usado_deepseek(saldo: f64, referencia: f64) -> f64 {
    if referencia > 0.0 { (1.0 - saldo / referencia).clamp(0.0, 1.0) } else { 1.0 }
}

// ---------- umbrales ----------

/// La ventana que ya pasó el umbral de rotación preventiva (en %) y todavía no se reinicia.
/// Si son varias, la que se reinicia más tarde.
pub fn cruza_umbral<'a>(ventanas: impl IntoIterator<Item = &'a VentanaSaldo>, umbral_pct: u32, ahora: u64) -> Option<&'a VentanaSaldo> {
    let tope = f64::from(umbral_pct) / 100.0 - 1e-9;
    ventanas.into_iter().filter(|w| w.usado >= tope && w.reinicia.is_none_or(|r| r > ahora)).max_by_key(|w| w.reinicia)
}

/// Por qué esta cuenta no sirve ahora, o `None`. Para Gemini, `de_terceros` mira el grupo «Claude and GPT».
pub fn sin_cuota(s: &Saldo, a: &AjustesSaldos, de_terceros: bool, ahora: u64) -> Option<String> {
    match s.proveedor {
        // Con un dato viejo no se bloquea: tras recargar saldo no habría cómo salir.
        Proveedor::Deepseek if s.estado != EstadoSaldo::Ok => None,
        Proveedor::Deepseek => {
            let d = s.saldo_monetario.as_ref()?;
            if !s.disponible {
                Some(format!("DeepSeek: sin saldo disponible ({:.2} {})", d.monto, d.moneda))
            } else if d.monto < a.umbral_saldo {
                Some(format!("DeepSeek: saldo {:.2} {} bajo el mínimo de {:.2}", d.monto, d.moneda, a.umbral_saldo))
            } else {
                None
            }
        }
        Proveedor::Gemini => {
            let del_grupo = s.ventanas.iter().filter(|w| w.id.starts_with("3p") == de_terceros);
            cruza_umbral(del_grupo, a.umbral_pct, ahora).map(|w| format!("Gemini: {} al {:.0} %", w.etiqueta, w.usado * 100.0))
        }
        Proveedor::Claude => None, // las cuentas de Claude ya se marcan agotadas en `cuentas`
    }
}

/// Comprueba si a un agente le falta alguna llave declarada en `env_permitidas` (p. ej. `NVIDIA_API_KEY`).
/// `DEEPSEEK_API_KEY` se omite aquí porque opencode puede leerla de su propio `auth.json` y el saldo ya la vigila.
pub fn falta_llave(a: &AgenteCfg) -> Option<String> {
    let dir = crate::llaves::dir();
    for var in &a.env_permitidas {
        let norm = crate::llaves::nombre_normal(var);
        if norm == "DEEPSEEK_API_KEY" || !crate::llaves::nombre_valido(&norm) {
            continue;
        }
        if crate::llaves::efectiva(dir.as_deref(), &norm).1.is_none() {
            return Some(format!("falta la llave {norm} (Configuración → Llaves de API)"));
        }
    }
    None
}

/// Agente → por qué su proveedor no tiene cuota o llave. Vacío si todos pueden trabajar.
pub fn agentes_sin_cuota<'a>(est: &Compartido, agentes: impl IntoIterator<Item = &'a AgenteCfg>) -> BTreeMap<String, String> {
    let (ahora, datos) = (unix_secs(), est.cuentas.datos());
    let saldos = est.saldos.lista();
    let mut out = BTreeMap::new();
    for a in agentes {
        if let Some(m) = falta_llave(a) {
            out.insert(a.id.clone(), m);
            continue;
        }
        let Some(p) = a.proveedor() else { continue };
        let motivo = if p == Proveedor::Claude && std::env::var("LINCE_FORZAR_SIN_CUOTA").is_ok_and(|v| v.eq_ignore_ascii_case("claude")) {
            // Solo para probar el respaldo de punta a punta sin gastar la cuota real.
            Some("Claude: cuota agotada (forzada por LINCE_FORZAR_SIN_CUOTA)".to_string())
        } else if p == Proveedor::Claude {
            datos.elegir(&a.id, &[], ahora, 0).is_none().then(|| format!("Claude: {}", datos.motivo_sin_cuentas(ahora, cuentas::offset_local_s())))
        } else {
            // Solo se bloquea si TODAS las cuentas del proveedor con dato están sin cuota.
            let mut motivos = saldos.iter().filter(|s| s.proveedor == p && s.actualizado.is_some()).map(|s| sin_cuota(s, &datos.saldos, a.usa_modelo_de_terceros(), ahora));
            motivos.next().flatten().filter(|_| motivos.all(|m| m.is_some()))
        };
        if let Some(m) = motivo {
            out.insert(a.id.clone(), m);
        }
    }
    out
}

// ---------- estado compartido ----------

/// (proveedor, id de la cuenta).
type Clave = (Proveedor, String);

#[derive(Debug, Clone)]
struct Entrada {
    saldo: Saldo,
    /// Cuándo se lanzó la última consulta.
    consultado: u64,
    /// Una orden terminó en esta cuenta: consultar en cuanto pase el debounce.
    pedido: bool,
    en_curso: bool,
}

#[derive(Debug, Clone)]
enum Objetivo {
    Claude(Box<Cuenta>),
    Gemini,
    Deepseek(CuentaApi),
}

#[derive(Default)]
pub struct SaldosEstado {
    entradas: Mutex<BTreeMap<Clave, Entrada>>,
    despertar: tokio::sync::Notify,
}

/// Las cuentas que hay que vigilar ahora mismo.
fn objetivos(d: &Datos, raiz: &Path, home: &Path) -> Vec<(Clave, String, Objetivo)> {
    let mut v: Vec<_> = d.cuentas.iter().map(|c| ((Proveedor::Claude, c.id.clone()), c.nombre.clone(), Objetivo::Claude(Box::new(c.clone())))).collect();
    v.push(((Proveedor::Gemini, "agy".into()), "Gemini".into(), Objetivo::Gemini));
    let ds = d.cuentas_deepseek();
    let otras = ds.len() > 1;
    for c in ds {
        // La de opencode sin llave solo se muestra («sin llave») cuando no hay ninguna otra.
        if otras && c.fuente == "opencode" && llave_de(&c, raiz, home).is_none() {
            continue;
        }
        v.push(((Proveedor::Deepseek, c.id.clone()), c.nombre.clone(), Objetivo::Deepseek(c)));
    }
    v
}

impl SaldosEstado {
    fn bloquear(&self) -> MutexGuard<'_, BTreeMap<Clave, Entrada>> {
        self.entradas.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn lista(&self) -> Vec<Saldo> {
        self.bloquear().values().map(|e| e.saldo.clone()).collect()
    }

    /// Una orden terminó: volver a consultar esa cuenta (`None` = todas las del proveedor), con debounce.
    pub fn tocar(&self, p: Proveedor, cuenta: Option<&str>) {
        for ((pr, id), e) in self.bloquear().iter_mut() {
            if *pr == p && cuenta.is_none_or(|c| c == id) {
                e.pedido = true;
            }
        }
    }

    /// Consultar todo ya (botón «Refrescar» o cambio de cuentas).
    pub fn refrescar_todo(&self) {
        for e in self.bloquear().values_mut() {
            e.consultado = 0;
        }
        self.despertar.notify_one();
    }

    /// Sincroniza con la lista de cuentas y devuelve las que toca consultar. `true` si cambió la lista.
    fn pendientes(&self, d: &Datos, raiz: &Path, home: &Path, ahora: u64) -> (Vec<(Clave, Objetivo)>, bool) {
        let obj = objetivos(d, raiz, home);
        let mut m = self.bloquear();
        let antes = m.len();
        m.retain(|k, _| obj.iter().any(|o| o.0 == *k));
        let mut cambio = m.len() != antes;
        let mut v = vec![];
        for (clave, nombre, o) in obj {
            let e = m.entry(clave.clone()).or_insert_with(|| {
                cambio = true;
                Entrada { saldo: Saldo::vacio(clave.0, &clave.1, &nombre), consultado: 0, pedido: false, en_curso: false }
            });
            if e.saldo.nombre != nombre {
                e.saldo.nombre = nombre;
                cambio = true;
            }
            let minutos = if clave.0 == Proveedor::Deepseek { d.saldos.refresco_deepseek_min } else { d.saldos.refresco_min };
            let espera = if e.pedido { DEBOUNCE_S } else { u64::from(minutos) * 60 };
            if !e.en_curso && ahora >= e.consultado + espera {
                (e.en_curso, e.pedido, e.consultado) = (true, false, ahora);
                v.push((clave, o));
            }
        }
        (v, cambio)
    }

    fn anotar(&self, clave: &Clave, l: Lectura, ahora: u64) {
        let mut m = self.bloquear();
        let Some(e) = m.get_mut(clave) else { return }; // la quitaron mientras se consultaba
        e.en_curso = false;
        aplicar(&mut e.saldo, l, ahora);
    }
}

#[derive(Debug)]
enum Lectura {
    Bien { ventanas: Vec<VentanaSaldo>, dinero: Option<Dinero>, disponible: bool },
    SinSesion(String),
    Fallo(String),
}

/// Aplica el resultado de una consulta: si falló, se conserva el último dato con la marca «viejo».
fn aplicar(s: &mut Saldo, l: Lectura, ahora: u64) {
    match l {
        Lectura::Bien { ventanas, dinero, disponible } => {
            (s.ventanas, s.saldo_monetario, s.disponible) = (ventanas, dinero, disponible);
            (s.estado, s.motivo, s.actualizado) = (EstadoSaldo::Ok, None, Some(ahora));
        }
        Lectura::SinSesion(m) => {
            (s.ventanas, s.saldo_monetario, s.disponible) = (vec![], None, true);
            (s.estado, s.motivo, s.actualizado) = (EstadoSaldo::SinSesion, Some(m), None);
        }
        Lectura::Fallo(m) => {
            s.estado = if s.actualizado.is_some() { EstadoSaldo::Viejo } else { EstadoSaldo::Error };
            s.motivo = Some(m);
        }
    }
}

// ---------- consultas ----------

async fn leer_claude(est: &Compartido, c: &Cuenta) -> Lectura {
    // Aislada (sin plugins ni MCP) y sin guardar sesión. `--disable-slash-commands` anularía el propio /usage.
    let ajustes = est.orq.join("claude-aislado.json").to_string_lossy().into_owned();
    let args = ["-p", "/usage", "--settings", &ajustes, "--strict-mcp-config", "--no-session-persistence"];
    let Some((_, salida)) = crate::apicuentas::claude(c, &args, LIMITE).await else {
        return Lectura::Fallo("`claude -p /usage` no respondió a tiempo".into());
    };
    let (ahora, off) = (unix_secs(), cuentas::offset_local_s());
    let ventanas = parsear_usage_claude(&salida, ahora, off);
    if !ventanas.is_empty() {
        Lectura::Bien { ventanas, dinero: None, disponible: true }
    } else if cuentas::clasificar(&salida, ahora, off) == cuentas::Fallo::SinSesion {
        Lectura::SinSesion("sin sesión".into())
    } else {
        Lectura::Fallo("/usage no informó cuotas".into())
    }
}

async fn leer_gemini() -> Lectura {
    let mut cmd = tokio::process::Command::new(crate::robustez::resolver_programa("agy"));
    cmd.args(["usage", "--json"]).current_dir(std::env::temp_dir()).stdin(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    match tokio::time::timeout(LIMITE, cmd.output()).await {
        Err(_) => Lectura::Fallo("`agy usage` no respondió a tiempo".into()),
        Ok(Err(e)) => Lectura::Fallo(format!("no se pudo ejecutar agy: {}", e.kind())),
        Ok(Ok(o)) => match parsear_agy(&String::from_utf8_lossy(&o.stdout)) {
            Ok(ventanas) => Lectura::Bien { ventanas, dinero: None, disponible: true },
            Err(m) => Lectura::Fallo(m),
        },
    }
}

/// La petición del saldo. Los errores nunca incluyen la cabecera con la llave.
async fn pedir_saldo(llave: &Llave) -> Result<Balance, Lectura> {
    let fallo = |m: &str| Lectura::Fallo(m.to_string());
    let cliente = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(LIMITE)
        .build()
        .map_err(|_| fallo("no se pudo preparar la conexión TLS"))?;
    let r = cliente.get(URL_SALDO).bearer_auth(llave.secreto()).send().await.map_err(|_| fallo("sin conexión con api.deepseek.com"))?;
    let codigo = r.status().as_u16();
    if codigo == 401 || codigo == 403 {
        return Err(Lectura::SinSesion("llave rechazada".into()));
    }
    if !r.status().is_success() {
        return Err(fallo(&format!("DeepSeek respondió {codigo}")));
    }
    let texto = r.text().await.map_err(|_| fallo("respuesta de DeepSeek cortada"))?;
    parsear_balance(&texto).map_err(|m| fallo(&m))
}

async fn leer_deepseek(est: &Compartido, c: &CuentaApi) -> Lectura {
    let Some(llave) = llave_de(c, &est.cuentas.raiz, &est.home) else { return Lectura::SinSesion("sin llave".into()) };
    let b = match pedir_saldo(&llave).await {
        Ok(b) => b,
        Err(l) => return l,
    };
    if b.monto > c.max_visto {
        est.cuentas.mutar(|d| d.cuenta_deepseek_mut(&c.id).map(|x| x.max_visto = x.max_visto.max(b.monto)));
    }
    let referencia = referencia_deepseek(c.referencia, c.max_visto, b.monto);
    let etiqueta = format!("Saldo sobre {referencia:.2} {}", b.moneda);
    Lectura::Bien {
        ventanas: vec![VentanaSaldo::nueva("saldo", usado_deepseek(b.monto, referencia), etiqueta)],
        dinero: Some(Dinero { moneda: b.moneda, monto: b.monto }),
        disponible: b.disponible,
    }
}

/// Rotación preventiva: la cuenta de Claude que pasó el umbral se marca agotada antes de fallar.
/// Nunca la devuelve a «lista»: eso lo hace `cuentas` cuando llega la hora.
fn rotar_antes_de_fallar(est: &Compartido, id: &str, ventanas: &[VentanaSaldo]) {
    let (ahora, d) = (unix_secs(), est.cuentas.datos());
    if d.por_id(id).is_none_or(|c| c.estado != EstadoCta::Lista) {
        return;
    }
    let decisivas = ventanas.iter().filter(|w| w.id == "5h" || w.id == "semana");
    let Some(w) = cruza_umbral(decisivas, d.saldos.umbral_pct, ahora) else { return };
    let hasta = w.reinicia.unwrap_or(ahora + d.horas_reinicio * 3600);
    if est.cuentas.marcar(id, EstadoCta::Agotada, Some(hasta))
        && let Some(ev) = est.cuentas.evento_estado(id)
    {
        crate::registro(&format!("cuenta {id}: {} al {:.0} %, se rota antes de fallar", w.etiqueta, w.usado * 100.0));
        est.emitir_todas(ev);
    }
}

async fn consultar(est: Compartido, clave: Clave, o: Objetivo) {
    let l = match &o {
        Objetivo::Claude(c) => leer_claude(&est, c).await,
        Objetivo::Gemini => leer_gemini().await,
        Objetivo::Deepseek(c) => leer_deepseek(&est, c).await,
    };
    if let (Objetivo::Claude(c), Lectura::Bien { ventanas, .. }) = (&o, &l) {
        rotar_antes_de_fallar(&est, &c.id, ventanas);
    }
    est.saldos.anotar(&clave, l, unix_secs());
    publicar(&est);
}

// ---------- publicación y bucle ----------

/// Lo que ve la UI (SSE y `GET /api/saldos`). Nunca lleva llaves.
pub fn vista(est: &Compartido) -> Value {
    let cfg = est.config_fresca();
    let sin = agentes_sin_cuota(est, std::iter::once(&cfg.director).chain(cfg.activos()));
    json!({"t": "saldos", "lista": est.saldos.lista(), "sin_cuota": sin, "ahora": unix_secs()})
}

pub fn publicar(est: &Compartido) {
    // Sin suscriptores `send` falla; es normal.
    let _ = est.sistema.tx.send(vista(est));
}

pub fn iniciar(est: Compartido) {
    tokio::spawn(async move {
        let mut cada = tokio::time::interval(Duration::from_secs(5));
        loop {
            tokio::select! {
                _ = cada.tick() => {}
                () = est.saldos.despertar.notified() => {}
            }
            let (lanzar, cambio) = est.saldos.pendientes(&est.cuentas.datos(), &est.cuentas.raiz, &est.home, unix_secs());
            if cambio {
                publicar(&est);
            }
            for (clave, o) in lanzar {
                tokio::spawn(consultar(est.clone(), clave, o));
            }
        }
    });
}

#[cfg(test)]
#[path = "saldos_tests.rs"]
mod tests;
