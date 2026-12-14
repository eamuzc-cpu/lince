//! Costo por llamada, presupuesto por sesión e historial (tabla `uso_llamadas`).
use crate::{
    Estado,
    agente::Salida,
    config::{AgenteCfg, Formato},
    cuentas::{self, UsoEvento},
    db::Db,
    memoria::unix_secs,
    sesiones::Sesion,
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, sync::PoisonError};

/// USD por millón de tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Precio {
    #[serde(default)]
    pub entrada: f64,
    #[serde(default)]
    pub salida: f64,
}

/// Valores de referencia (editables en Configuración). Claude no está: su CLI informa el costo real.
pub fn precios_defecto() -> BTreeMap<String, Precio> {
    [
        ("DeepSeek V4 Flash", 0.14, 0.28),
        ("Gemini 4 Hydrogen", 1.25, 10.0),
        ("Gemini 4 Hydrogen (High)", 1.25, 10.0),
        ("Gemini 4 Neon", 0.30, 2.50),
        ("Gemini 4 Neon (Low)", 0.30, 2.50),
        ("Gemini 4 Neon (High)", 0.30, 2.50),
        ("Gemini 4 Neon (XHigh)", 0.30, 2.50),
        ("Nemotron 3 Ultra", 0.0, 0.0),
        ("Kimi K3.1 Pro", 0.0, 0.0),
        ("MiniMax M3.1 Flash", 0.0, 0.0),
        ("Mistral Large 4", 0.0, 0.0),
        ("GLM-5.3 Flash", 0.0, 0.0),
    ]
    .into_iter()
    .map(|(m, entrada, salida)| (m.to_string(), Precio { entrada, salida }))
    .collect()
}

/// Estimación cuando la CLI no informa tokens: 4 caracteres por token.
pub fn tokens_estimados(caracteres: usize) -> u64 {
    caracteres.div_ceil(4) as u64
}

pub fn uso_desde_tokens(tokens_in: u64, tokens_out: u64, precio: Precio) -> UsoEvento {
    let costo_usd = (tokens_in as f64 * precio.entrada.max(0.0) + tokens_out as f64 * precio.salida.max(0.0)) / 1e6;
    UsoEvento { tokens_in, tokens_out, costo_usd, por_modelo: vec![] }
}

pub fn uso_estimado(caracteres_in: usize, caracteres_out: usize, precio: Precio) -> UsoEvento {
    let (tokens_in, tokens_out) = (tokens_estimados(caracteres_in), tokens_estimados(caracteres_out));
    uso_desde_tokens(tokens_in, tokens_out, precio)
}

/// Lo que se muestra en la tarjeta. `estimado` («≈»): solo cuando la CLI no dio tokens reales.
pub fn uso_json(cfg: &AgenteCfg, u: &UsoEvento) -> Value {
    json!({"tokens_in": u.tokens_in, "tokens_out": u.tokens_out, "costo_usd": u.costo_usd, "estimado": cfg.formato == Formato::Texto})
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Presupuesto {
    /// 0 = sin límite.
    pub tokens: u64,
    pub usd: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cuenta {
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub usd: f64,
    /// Parte del total es estimada.
    pub estimado: bool,
    /// Presupuesto propio de la pestaña; sin él vale el de Configuración.
    pub propio: Option<Presupuesto>,
    /// Veces que se pulsó «Seguir (+50 %)».
    pub ampliado: u32,
    /// «Borrador gratis, revisión pro»: órdenes con borrador, tokens que hizo el modelo gratis y ahorro estimado en USD.
    pub borradores: u32,
    pub gratis_tokens: u64,
    pub ahorro_usd: f64,
    /// Tope de cada tarea (cada mensaje tuyo).
    pub tarea: TopeTarea,
}

/// 0 = sin límite. «Turnos» son las llamadas a modelos (director y agentes).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TopeTarea {
    pub tokens: u64,
    pub turnos: u32,
    pub minutos: u32,
}

impl TopeTarea {
    /// Fracción gastada del tope más apretado (`None`: sin tope).
    pub fn fraccion(&self, tokens: u64, turnos: u32, segundos: u64) -> Option<f64> {
        let parte = |usado: u64, tope: u64| (tope > 0).then(|| usado as f64 / tope as f64);
        [parte(tokens, self.tokens), parte(turnos.into(), self.turnos.into()), parte(segundos, u64::from(self.minutos) * 60)].into_iter().flatten().reduce(f64::max)
    }
}

/// Lo que lleva la tarea en curso; «Seguir» abre un tramo nuevo.
#[derive(Debug, Clone, Copy)]
pub struct Tramo {
    pub tokens_al_empezar: u64,
    pub turnos: u32,
    pub inicio: std::time::Instant,
    pub avisado: bool,
}

pub fn abrir_tramo(ses: &Sesion) {
    let tokens = {
        let c = ses.gasto.lock().unwrap_or_else(PoisonError::into_inner);
        c.tokens_in + c.tokens_out
    };
    *ses.tramo.lock().unwrap_or_else(PoisonError::into_inner) = Some(Tramo { tokens_al_empezar: tokens, turnos: 0, inicio: std::time::Instant::now(), avisado: false });
}

pub fn fraccion_tarea(ses: &Sesion) -> Option<f64> {
    let (tope, total) = {
        let c = ses.gasto.lock().unwrap_or_else(PoisonError::into_inner);
        (c.tarea, c.tokens_in + c.tokens_out)
    };
    let t = (*ses.tramo.lock().unwrap_or_else(PoisonError::into_inner))?;
    tope.fraccion(total.saturating_sub(t.tokens_al_empezar), t.turnos, t.inicio.elapsed().as_secs())
}

/// Cuenta la llamada en la tarea en curso; devuelve la fracción la primera vez que pasa del 80 %.
fn contar_turno(ses: &Sesion) -> Option<f64> {
    if let Some(t) = ses.tramo.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        t.turnos += 1;
    }
    let f = fraccion_tarea(ses).filter(|f| *f >= 0.8)?;
    let mut g = ses.tramo.lock().unwrap_or_else(PoisonError::into_inner);
    let t = g.as_mut().filter(|t| !t.avisado)?;
    t.avisado = true;
    Some(f)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Nivel {
    Ok,
    Aviso,
    Agotado,
}

impl Cuenta {
    pub fn sumar(&mut self, u: &UsoEvento, estimado: bool) {
        self.tokens_in += u.tokens_in;
        self.tokens_out += u.tokens_out;
        self.usd += u.costo_usd.max(0.0);
        self.estimado |= estimado;
    }

    /// Límite vigente, ya con las ampliaciones.
    pub fn limite(&self, defecto: Presupuesto) -> Presupuesto {
        let p = self.propio.unwrap_or(defecto);
        let factor = 1.0 + 0.5 * f64::from(self.ampliado);
        Presupuesto { tokens: (p.tokens as f64 * factor) as u64, usd: p.usd.max(0.0) * factor }
    }

    /// Fracción gastada del límite más apretado (`None`: sin presupuesto).
    pub fn fraccion(&self, defecto: Presupuesto) -> Option<f64> {
        let l = self.limite(defecto);
        let t = (l.tokens > 0).then(|| (self.tokens_in + self.tokens_out) as f64 / l.tokens as f64);
        let u = (l.usd > 0.0).then(|| self.usd / l.usd);
        t.into_iter().chain(u).reduce(f64::max)
    }

    pub fn nivel(&self, defecto: Presupuesto) -> Nivel {
        match self.fraccion(defecto) {
            Some(f) if f >= 1.0 => Nivel::Agotado,
            Some(f) if f >= 0.8 => Nivel::Aviso,
            _ => Nivel::Ok,
        }
    }
}

pub fn presupuesto_defecto(est: &Estado) -> Presupuesto {
    let e = est.prefs().equipo;
    Presupuesto { tokens: e.presupuesto_tokens, usd: e.presupuesto_usd }
}

pub fn resumen(est: &Estado, ses: &Sesion) -> Value {
    let c = ses.gasto.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let d = presupuesto_defecto(est);
    json!({"tokens_in": c.tokens_in, "tokens_out": c.tokens_out, "usd": c.usd, "estimado": c.estimado,
        "propio": c.propio, "limite": c.limite(d), "fraccion": c.fraccion(d), "nivel": c.nivel(d), "tarea": c.tarea})
}

/// Una línea del historial viejo (`memoria/gasto.jsonl`): solo se lee para migrarlo.
#[derive(Debug, Deserialize)]
struct Apunte {
    ts: u64,
    sesion: String,
    agente: String,
    tokens_in: u64,
    tokens_out: u64,
    usd: f64,
    #[serde(default)]
    estimado: bool,
}

fn entero(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// Suma la llamada a la sesión y al historial; avisa al cruzar el 80 % o el 100 %.
pub async fn registrar(est: &Estado, ses: &Sesion, cfg: &AgenteCfg, r: &Salida) {
    let Some(u) = &r.uso else { return };
    let estimado = cfg.formato == Formato::Texto;
    let defecto = presupuesto_defecto(est);
    let (antes, ahora) = {
        let mut c = ses.gasto.lock().unwrap_or_else(PoisonError::into_inner);
        let antes = c.nivel(defecto);
        c.sumar(u, estimado);
        (antes, c.nivel(defecto))
    };
    let destino = ses.destino();
    let orden = crate::sesiones::ORDEN.try_with(|n| *n).ok().map(entero);
    let proveedor = cfg.proveedor().and_then(|p| serde_json::to_value(p).ok()).and_then(|v| v.as_str().map(str::to_string));
    let (agente, modelo, cuenta, u2, ok) = (cfg.id.clone(), cfg.modelo.clone(), r.cuenta.clone(), u.clone(), r.ok);
    let latencia = r.ms.map(entero);
    est.db.escribir(false, move |t| {
        t.execute(
            "INSERT INTO uso_llamadas (sesion_id, conversacion_id, orden_id, agente, proveedor, cuenta_id, modelo, tokens_in, tokens_out, \
             costo_usd, estimado, latencia_ms, ok, ts) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            rusqlite::params![destino.sesion, destino.conversacion, orden, agente, proveedor, cuenta, modelo, entero(u2.tokens_in),
                entero(u2.tokens_out), u2.costo_usd, estimado, latencia, ok, entero(unix_secs())],
        )?;
        Ok(())
    });
    let r = resumen(est, ses);
    ses.bus.emitir(json!({"t":"gasto","gasto":r}));
    if antes == Nivel::Ok && ahora == Nivel::Aviso {
        ses.bus.emitir(json!({"t":"presupuesto_aviso","gasto":r}));
        ses.avisar_movil("presupuesto", "El presupuesto se está agotando", "Queda poco de lo que fijaste", "turno");
    }
    if let Some(f) = contar_turno(ses) {
        ses.bus.emitir(json!({"t":"presupuesto_aviso","gasto":r,"tarea":f}));
    }
    est.persistir_sesiones().await;
}

/// Trae a la base el historial anterior (una sola vez): `gasto.jsonl` (por agente) y los días de `cuentas.json` (por
/// cuenta). Son vistas distintas de las mismas llamadas: cada consulta usa solo las filas que traen su columna.
pub fn migrar_historico(db: &Db, orq: &Path, cuentas: &cuentas::Datos) {
    let hecho = db.leer(|c| c.query_row("SELECT COUNT(*) FROM meta WHERE clave = 'uso_migrado'", [], |r| r.get::<_, i64>(0)));
    if !matches!(hecho, Ok(0)) {
        return;
    }
    let ruta = orq.join("memoria").join("gasto.jsonl");
    let mut vieja = ruta.clone().into_os_string();
    vieja.push(".1");
    let texto = std::fs::read_to_string(vieja).unwrap_or_default() + &std::fs::read_to_string(ruta).unwrap_or_default();
    let apuntes: Vec<Apunte> = texto.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let dias: Vec<(String, String, cuentas::UsoDia)> =
        cuentas.cuentas.iter().flat_map(|c| c.uso.por_dia.iter().map(|(dia, u)| (c.id.clone(), dia.clone(), u.clone()))).collect();
    let desfase = cuentas::offset_local_s();
    db.escribir(true, move |t| {
        for a in apuntes {
            t.execute(
                "INSERT INTO uso_llamadas (sesion_id, agente, tokens_in, tokens_out, costo_usd, estimado, ts) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![a.sesion, a.agente, entero(a.tokens_in), entero(a.tokens_out), a.usd, a.estimado, entero(a.ts)],
            )?;
        }
        for (cuenta, dia, u) in dias {
            // Mediodía local de ese día.
            t.execute(
                "INSERT INTO uso_llamadas (cuenta_id, proveedor, tokens_in, tokens_out, costo_usd, turnos, ts) \
                 VALUES (?1, 'claude', ?2, ?3, 0, ?4, CAST(strftime('%s', ?5) AS INTEGER) + 43200 - ?6)",
                rusqlite::params![cuenta, entero(u.tokens_in), entero(u.tokens_out), entero(u.turnos), dia, desfase],
            )?;
        }
        t.execute("INSERT OR REPLACE INTO meta (clave, valor) VALUES ('uso_migrado', '1')", [])?;
        Ok(())
    });
}

#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Suma {
    pub llamadas: u32,
    pub tokens: u64,
    pub usd: f64,
    pub estimado: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct Periodo {
    pub total: Suma,
    pub por_agente: BTreeMap<String, Suma>,
    pub por_sesion: BTreeMap<String, Suma>,
}

#[derive(Debug, Default, Serialize)]
pub struct Informe {
    pub hoy: Periodo,
    /// Los últimos 7 días, contando hoy.
    pub semana: Periodo,
    /// Los últimos 30 días, contando hoy.
    pub mes: Periodo,
    pub total: Periodo,
}

/// Epoch en que empezó el día local de hace `atras` días. `desfase_s`: hora local menos UTC.
pub fn inicio_de_dia(ahora: u64, desfase_s: i64, atras: i64) -> i64 {
    ((entero(ahora) + desfase_s).div_euclid(86_400) - atras) * 86_400 - desfase_s
}

fn periodo(c: &rusqlite::Connection, desde: i64) -> rusqlite::Result<Periodo> {
    let mut q = c.prepare(
        "SELECT agente, IFNULL(sesion_id, ''), SUM(turnos), SUM(tokens_in + tokens_out), SUM(costo_usd), MAX(estimado) \
         FROM uso_llamadas WHERE agente IS NOT NULL AND ts >= ?1 GROUP BY agente, sesion_id",
    )?;
    let filas = q.query_map([desde], |r| {
        let s = Suma {
            llamadas: r.get(2)?,
            tokens: u64::try_from(r.get::<_, i64>(3)?).unwrap_or(0),
            usd: r.get(4)?,
            estimado: r.get(5)?,
        };
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, s))
    })?;
    let mut p = Periodo::default();
    for fila in filas {
        let (agente, sesion, s) = fila?;
        for t in [&mut p.total, p.por_agente.entry(agente).or_default(), p.por_sesion.entry(sesion).or_default()] {
            t.llamadas += s.llamadas;
            t.tokens += s.tokens;
            t.usd += s.usd;
            t.estimado |= s.estimado;
        }
    }
    Ok(p)
}

pub fn informe(db: &Db, ahora: u64, desfase_s: i64) -> Result<Informe> {
    let dia = |atras| inicio_de_dia(ahora, desfase_s, atras);
    db.leer(|c| Ok(Informe { hoy: periodo(c, dia(0))?, semana: periodo(c, dia(6))?, mes: periodo(c, dia(29))?, total: periodo(c, 0)? }))
}

/// Turnos y tokens de cada cuenta de Claude: cuenta → {hoy, semana, mes, total}.
pub fn uso_por_cuenta(db: &Db, ahora: u64, desfase_s: i64) -> BTreeMap<String, Value> {
    let desde = [("hoy", inicio_de_dia(ahora, desfase_s, 0)), ("semana", inicio_de_dia(ahora, desfase_s, 6)), ("mes", inicio_de_dia(ahora, desfase_s, 29)), ("total", 0)];
    let r = db.leer(|c| {
        let mut out: BTreeMap<String, Value> = BTreeMap::new();
        let mut q = c.prepare(
            "SELECT cuenta_id, SUM(turnos), SUM(tokens_in), SUM(tokens_out) FROM uso_llamadas WHERE cuenta_id IS NOT NULL AND ts >= ?1 GROUP BY cuenta_id",
        )?;
        for (periodo, desde) in desde {
            let filas = q.query_map([desde], |r| {
                Ok((r.get::<_, String>(0)?, json!({"turnos": r.get::<_, i64>(1)?, "tokens_in": r.get::<_, i64>(2)?, "tokens_out": r.get::<_, i64>(3)?})))
            })?;
            for f in filas {
                let (cuenta, v) = f?;
                out.entry(cuenta).or_insert_with(|| json!({}))[periodo] = v;
            }
        }
        Ok(out)
    });
    r.unwrap_or_else(|e| {
        crate::registro(&format!("{e:#}"));
        BTreeMap::new()
    })
}
#[cfg(test)]
#[path = "gasto_tests.rs"]
mod tests;
