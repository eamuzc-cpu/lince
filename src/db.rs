//! Almacén durable en `memoria/lince.db` (SQLite, WAL). Un hilo propio escribe en lotes de 100 ms: quien emite un
//! evento solo lo deja en un canal. Las lecturas van por otra conexión, después de vaciar lo pendiente.
use anyhow::{Context, Result};
use std::sync::atomic::{AtomicU64, Ordering};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde_json::Value;
use std::{
    path::Path,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

const LOTE: Duration = Duration::from_millis(100);

/// Cada entrada es una migración; `PRAGMA user_version` guarda cuántas van aplicadas. Nunca editar una ya publicada.
const MIGRACIONES: [&str; 4] = ["
CREATE TABLE conversaciones (
  id TEXT PRIMARY KEY, sesion_id TEXT NOT NULL, titulo TEXT NOT NULL DEFAULT '', carpeta TEXT NOT NULL,
  creada INTEGER NOT NULL, actualizada INTEGER NOT NULL, estado TEXT NOT NULL DEFAULT 'ok',
  costo_usd REAL NOT NULL DEFAULT 0, tokens INTEGER NOT NULL DEFAULT 0,
  gasto TEXT, director TEXT, ultima_cuenta TEXT, cola TEXT, borrada INTEGER
);
CREATE TABLE eventos (
  id INTEGER PRIMARY KEY, conversacion_id TEXT NOT NULL, seq INTEGER NOT NULL, ts INTEGER NOT NULL,
  tipo TEXT NOT NULL, de TEXT, texto TEXT, payload_json TEXT NOT NULL
);
CREATE INDEX eventos_conv ON eventos (conversacion_id, seq);
CREATE TABLE uso_llamadas (
  id INTEGER PRIMARY KEY, sesion_id TEXT, conversacion_id TEXT, orden_id INTEGER, agente TEXT, proveedor TEXT,
  cuenta_id TEXT, modelo TEXT, tokens_in INTEGER NOT NULL, tokens_out INTEGER NOT NULL, costo_usd REAL NOT NULL,
  estimado INTEGER NOT NULL DEFAULT 0, latencia_ms INTEGER, ok INTEGER NOT NULL DEFAULT 1,
  turnos INTEGER NOT NULL DEFAULT 1, ts INTEGER NOT NULL
);
CREATE INDEX uso_ts ON uso_llamadas (ts);
CREATE TABLE meta (clave TEXT PRIMARY KEY, valor TEXT NOT NULL);
", "
-- v19 · Constelación de memoria. Índice parcial para armar el Historial sin recorrer todos los eventos del chat.
CREATE INDEX IF NOT EXISTS eventos_tipo_conv ON eventos (tipo, conversacion_id) WHERE tipo IN ('tocado', 'memoria', 'chat');
-- Caché incremental de los .md de la bóveda (se invalida por mtime_ns o size).
CREATE TABLE IF NOT EXISTS const_archivos (
  ruta TEXT PRIMARY KEY, raiz TEXT NOT NULL, proyecto TEXT NOT NULL, carpeta TEXT NOT NULL, nombre TEXT NOT NULL,
  mtime_ns INTEGER NOT NULL, size INTEGER NOT NULL, palabras INTEGER NOT NULL, titulo TEXT NOT NULL, extracto TEXT NOT NULL,
  wikilinks_json TEXT NOT NULL, tags_json TEXT NOT NULL, vendored INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS const_archivos_raiz ON const_archivos (raiz);
-- Caché de los resúmenes condensados de graphify-out/graph.json (evita re-parsear 32 MB).
CREATE TABLE IF NOT EXISTS const_graphify (
  ruta TEXT PRIMARY KEY, proyecto TEXT NOT NULL, mtime_ns INTEGER NOT NULL, size INTEGER NOT NULL, resumen_json TEXT NOT NULL
);
", "
-- v19.4 · Hasta aquí la caché guardaba títulos y extractos sin redactar: se borra (sobrescribiendo las páginas) y la próxima
-- indexación la rehace ya redactada. Es solo caché.
PRAGMA secure_delete = ON;
DELETE FROM const_archivos;
", "
-- v20 · Lo que hace falta para las menciones sin enlazar. Se vacía la caché: las filas viejas no se volverían a leer.
ALTER TABLE const_archivos ADD COLUMN aliases_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE const_archivos ADD COLUMN relacionados_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE const_archivos ADD COLUMN huella BLOB NOT NULL DEFAULT x'';
DELETE FROM const_archivos;
"];

/// Eventos que forman parte de una conversación. El resto (estados, dev server, cuentas, deltas) es de la ventana viva.
pub const PERSISTENTES: [&str; 15] = [
    "chat", "orden", "resultado", "log", "herramienta", "memoria", "tests", "tests_fin", "gasto", "presupuesto_pausa",
    "presupuesto_decidido", "cuenta_uso", "rotacion", "tocado", "sesion_agente",
];

type Trabajo = Box<dyn FnOnce(&Transaction) -> rusqlite::Result<()> + Send>;

enum Mensaje {
    /// `bool`: confirmar ya (chat, resultado, cambios de estado).
    Hacer(Trabajo, bool),
    Vaciar(Sender<()>),
}

pub struct Db {
    tx: Sender<Mensaje>,
    lector: Mutex<Connection>,
    /// Sube con cada lote confirmado que escribió algo: para saber si una caché sigue valiendo sin leer la base.
    version: Arc<AtomicU64>,
}

/// Para vaciar al salir (`process::exit` no corre destructores).
static ABIERTA: OnceLock<Arc<Db>> = OnceLock::new();

pub fn recordar_para_salir(db: &Arc<Db>) {
    let _ = ABIERTA.set(db.clone());
}

pub fn vaciar_al_salir() {
    if let Some(db) = ABIERTA.get() {
        db.vaciar();
    }
}

fn conectar(ruta: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(ruta)?;
    c.busy_timeout(Duration::from_secs(5))?;
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(c)
}

fn migrar(c: &mut Connection) -> rusqlite::Result<()> {
    let hechas = c.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))? as usize;
    for (i, sql) in MIGRACIONES.iter().enumerate().skip(hechas) {
        let t = c.transaction()?;
        t.execute_batch(sql)?;
        t.pragma_update(None, "user_version", u32::try_from(i + 1).unwrap_or(u32::MAX))?;
        t.commit()?;
    }
    // La 3 borra la caché sin redactar, pero los restos de filas antiguas siguen en páginas libres: una vez, se reescribe
    // el archivo entero y se vacía el WAL. Si no se puede ahora (otra conexión), no se impide abrir.
    if (1..3).contains(&hechas)
        && let Err(e) = c.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")
    {
        crate::registro(&format!("no se pudo compactar lince.db tras redactar la caché: {e}"));
    }
    Ok(())
}

fn escritor(mut c: Connection, rx: Receiver<Mensaje>, version: Arc<AtomicU64>) {
    while let Ok(primero) = rx.recv() {
        let limite = Instant::now() + LOTE;
        let (mut siguiente, mut avisos) = (Some(primero), vec![]);
        let mut escribio = false;
        let r = c.transaction().and_then(|t| {
            while let Some(m) = siguiente.take() {
                match m {
                    Mensaje::Hacer(f, urgente) => {
                        escribio = true;
                        // Un apunte que falla no puede llevarse el resto del lote.
                        if let Err(e) = f(&t) {
                            crate::registro(&format!("no se pudo escribir en lince.db: {e}"));
                        }
                        if urgente {
                            break;
                        }
                    }
                    Mensaje::Vaciar(aviso) => {
                        avisos.push(aviso);
                        break;
                    }
                }
                siguiente = rx.recv_timeout(limite.saturating_duration_since(Instant::now())).ok();
            }
            t.commit()
        });
        match r {
            Err(e) => crate::registro(&format!("lote perdido en lince.db: {e}")),
            Ok(()) if escribio => {
                version.fetch_add(1, Ordering::Release);
            }
            Ok(()) => {}
        }
        for a in avisos {
            let _ = a.send(()); // quien esperaba ya se fue: nada que hacer
        }
    }
}

/// Primeras ~8 palabras del primer mensaje: el título automático.
pub fn titulo_de(texto: &str) -> String {
    let palabras: Vec<&str> = texto.split_whitespace().collect();
    let t: String = palabras.iter().take(8).copied().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    if palabras.len() > 8 { format!("{t}…") } else { t }
}

/// A qué conversación pertenece lo que se escribe.
#[derive(Debug, Clone, Default)]
pub struct Destino {
    pub conversacion: String,
    pub sesion: String,
    pub carpeta: String,
}

fn asegurar(t: &Connection, d: &Destino, ts: i64) -> rusqlite::Result<()> {
    t.execute(
        "INSERT INTO conversaciones (id, sesion_id, carpeta, creada, actualizada) VALUES (?1, ?2, ?3, ?4, ?4) \
         ON CONFLICT(id) DO UPDATE SET sesion_id = ?2",
        params![d.conversacion, d.sesion, d.carpeta, ts],
    )?;
    Ok(())
}

impl Db {
    pub fn abrir(ruta: &Path) -> Result<Arc<Self>> {
        if let Some(p) = ruta.parent() {
            std::fs::create_dir_all(p).context("no se pudo crear memoria/")?;
        }
        let mut escribe = conectar(ruta).with_context(|| format!("no se pudo abrir {}", ruta.display()))?;
        migrar(&mut escribe).context("no se pudo migrar lince.db")?;
        let lector = conectar(ruta).context("no se pudo abrir lince.db para leer")?;
        let (tx, rx) = mpsc::channel();
        let version = Arc::new(AtomicU64::new(0));
        let suya = version.clone();
        std::thread::Builder::new().name("lince-db".into()).spawn(move || escritor(escribe, rx, suya)).context("sin hilo para lince.db")?;
        Ok(Arc::new(Self { tx, lector: Mutex::new(lector), version }))
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    fn enviar(&self, m: Mensaje) {
        if self.tx.send(m).is_err() {
            crate::registro("el hilo de lince.db ya no está: no se guardó un cambio");
        }
    }

    /// Escritura sin esperar. `urgente`: confirmarla sin esperar al resto del lote.
    pub fn escribir(&self, urgente: bool, f: impl FnOnce(&Transaction) -> rusqlite::Result<()> + Send + 'static) {
        self.enviar(Mensaje::Hacer(Box::new(f), urgente));
    }

    /// Bloquea hasta que lo pendiente está en disco (máximo 2 s). `false` si no se pudo confirmar.
    pub fn vaciar(&self) -> bool {
        let (tx, rx) = mpsc::channel();
        self.enviar(Mensaje::Vaciar(tx));
        rx.recv_timeout(Duration::from_secs(2)).is_ok()
    }

    /// Lectura que ve todo lo escrito hasta ahora.
    pub fn leer<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        self.vaciar();
        let c = self.lector.lock().unwrap_or_else(PoisonError::into_inner);
        f(&c).context("no se pudo leer lince.db")
    }

    /// Guarda un evento de la conversación (si es de los que se guardan).
    pub fn evento(&self, d: &Destino, ev: &Value) {
        let Some(tipo) = ev["t"].as_str().filter(|t| PERSISTENTES.contains(t)).map(str::to_string) else { return };
        let urgente = matches!(tipo.as_str(), "chat" | "resultado");
        let (d, ev) = (d.clone(), ev.clone());
        self.escribir(urgente, move |t| {
            let (seq, ts) = (ev["n"].as_i64().unwrap_or(0), ev["ts"].as_i64().unwrap_or(0));
            asegurar(t, &d, ts)?;
            let de = ev["de"].as_str().or_else(|| ev["agente"].as_str());
            let texto = matches!(tipo.as_str(), "chat" | "orden" | "resultado").then(|| ev["texto"].as_str()).flatten();
            t.execute(
                "INSERT INTO eventos (conversacion_id, seq, ts, tipo, de, texto, payload_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![d.conversacion, seq, ts, tipo, de, texto, ev.to_string()],
            )?;
            if matches!(tipo.as_str(), "chat" | "orden" | "resultado") {
                t.execute("UPDATE conversaciones SET actualizada = ?2 WHERE id = ?1", params![d.conversacion, ts])?;
            }
            if tipo == "chat" && de == Some("usuario") {
                let titulo = titulo_de(texto.unwrap_or(""));
                t.execute("UPDATE conversaciones SET titulo = ?2 WHERE id = ?1 AND titulo = ''", params![d.conversacion, titulo])?;
            }
            Ok(())
        });
    }

    /// `estado`: 'ok' | 'en_turno' | 'interrumpida'. Una conversación que arranca en `en_turno` se interrumpió.
    pub fn marcar_estado(&self, d: &Destino, estado: &'static str, ts: i64) {
        let d = d.clone();
        self.escribir(true, move |t| {
            asegurar(t, &d, ts)?;
            t.execute("UPDATE conversaciones SET estado = ?2 WHERE id = ?1", params![d.conversacion, estado])?;
            Ok(())
        });
    }

    pub fn estado_de(&self, conversacion: &str) -> Option<String> {
        self.leer(|c| c.query_row("SELECT estado FROM conversaciones WHERE id = ?1", [conversacion], |r| r.get(0)).optional()).ok().flatten()
    }

    pub fn guardar_cola(&self, d: &Destino, json: String, ts: i64) {
        let d = d.clone();
        self.escribir(true, move |t| {
            asegurar(t, &d, ts)?;
            t.execute("UPDATE conversaciones SET cola = ?2 WHERE id = ?1", params![d.conversacion, json])?;
            Ok(())
        });
    }

    pub fn cola(&self, conversacion: &str) -> Option<String> {
        self.leer(|c| c.query_row("SELECT cola FROM conversaciones WHERE id = ?1", [conversacion], |r| r.get::<_, Option<String>>(0)).optional()).ok().flatten().flatten()
    }

    /// Gasto y sesiones del director de una conversación que ya tiene eventos.
    pub fn guardar_meta(&self, conversacion: String, m: Meta) {
        self.escribir(false, move |t| {
            t.execute(
                "UPDATE conversaciones SET gasto = ?2, director = ?3, ultima_cuenta = ?4, costo_usd = ?5, tokens = ?6 WHERE id = ?1",
                params![conversacion, m.gasto, m.director, m.ultima_cuenta, m.costo_usd, m.tokens],
            )?;
            Ok(())
        });
    }

    /// Los eventos de los últimos `turnos` pedidos del usuario anteriores a `antes`, y si quedan más antiguos.
    /// El corte cae siempre en un mensaje del usuario: ninguna orden queda separada de su resultado.
    pub fn cargar(&self, conversacion: &str, turnos: u32, antes: Option<u64>) -> Result<(Vec<Value>, bool)> {
        let antes = antes.map_or(i64::MAX, |n| i64::try_from(n).unwrap_or(i64::MAX));
        self.leer(|c| {
            let desde: i64 = c
                .query_row(
                    "SELECT seq FROM eventos WHERE conversacion_id = ?1 AND tipo = 'chat' AND de = 'usuario' AND seq < ?2 \
                     AND json_extract(payload_json, '$.guia') IS NULL ORDER BY seq DESC LIMIT 1 OFFSET ?3",
                    params![conversacion, antes, turnos.saturating_sub(1)],
                    |r| r.get(0),
                )
                .optional()?
                .unwrap_or(0);
            let mut q = c.prepare("SELECT payload_json FROM eventos WHERE conversacion_id = ?1 AND seq >= ?2 AND seq < ?3 ORDER BY seq, id")?;
            let filas = q.query_map(params![conversacion, desde, antes], |r| r.get::<_, String>(0))?;
            let v: Vec<Value> = filas.filter_map(|f| f.ok().and_then(|t| serde_json::from_str(&t).ok())).collect();
            let mas: bool = c.query_row(
                "SELECT EXISTS (SELECT 1 FROM eventos WHERE conversacion_id = ?1 AND seq < ?2)",
                params![conversacion, desde],
                |r| r.get(0),
            )?;
            Ok((v, mas))
        })
    }

    pub fn hay_antes(&self, conversacion: &str, n: u64) -> bool {
        let n = i64::try_from(n).unwrap_or(i64::MAX);
        self.leer(|c| c.query_row("SELECT EXISTS (SELECT 1 FROM eventos WHERE conversacion_id = ?1 AND seq < ?2)", params![conversacion, n], |r| r.get(0)))
            .unwrap_or(false)
    }

    /// El número de evento y el de orden más altos de la conversación: los contadores siguen desde ahí.
    pub fn maximos(&self, conversacion: &str) -> (u64, u64) {
        self.leer(|c| {
            c.query_row(
                "SELECT IFNULL(MAX(seq), 0), IFNULL(MAX(MAX(IFNULL(json_extract(payload_json, '$.orden_id'), 0), \
                 IFNULL(json_extract(payload_json, '$.run'), 0))), 0) FROM eventos WHERE conversacion_id = ?1",
                [conversacion],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
        })
        .map(|(a, b)| (u64::try_from(a).unwrap_or(0), u64::try_from(b).unwrap_or(0)))
        .unwrap_or((0, 0))
    }
}

/// Lo de una conversación que no son eventos.
#[derive(Debug, Clone, Default)]
pub struct Meta {
    pub gasto: String,
    pub director: String,
    pub ultima_cuenta: Option<String>,
    pub costo_usd: f64,
    pub tokens: i64,
}

#[cfg(test)]
#[path = "db_tests.rs"]
mod tests;
