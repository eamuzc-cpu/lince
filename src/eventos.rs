//! Bus de eventos: broadcast en vivo + historial para quien se conecta tarde.
use crate::db::{Db, Destino};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::broadcast;

const ANILLO: usize = 500;
/// Tope del historial de chat y estado por sesión.
const FIJOS: usize = 2000;

#[derive(Default)]
struct Historial {
    n: u64,
    /// Cambia al arrancar Lince y al cambiar de conversación: un cursor de otra vuelta no se puede reanudar.
    vuelta: u64,
    /// El mayor `n` que ya se descartó: reanudar desde antes dejaría un hueco.
    perdido: u64,
    /// chat, orden, resultado, memoria, estado: los últimos 2000.
    fijos: VecDeque<Value>,
    /// log y herramienta: anillo de 500.
    anillo: VecDeque<Value>,
}

impl Historial {
    fn meter(&mut self, ev: Value) {
        let (cola, tope) = if matches!(ev["t"].as_str(), Some("log" | "herramienta" | "tests_avance" | "tocado")) {
            (&mut self.anillo, ANILLO)
        } else {
            (&mut self.fijos, FIJOS)
        };
        if cola.len() == tope && let Some(viejo) = cola.pop_front() {
            self.perdido = self.perdido.max(viejo["n"].as_u64().unwrap_or(0));
        }
        cola.push_back(ev);
    }
}

/// Solo se ven en vivo: quien se conecta tarde no los necesita (o ya tiene lo que los reemplaza).
// `aviso_movil` también: el teléfono reconecta sin cursor y repetiría la notificación desde la foto.
// shortcut: un aviso emitido mientras el teléfono está desconectado se pierde; guardar y usar `Last-Event-ID` si molesta.
const EFIMEROS: [&str; 3] = ["chat_delta", "reinicio", "aviso_movil"];

pub fn ahora_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// Dónde va cada sesión en el flujo único: sesión → (vuelta, último `n`). Es el `id:` del SSE.
pub type Cursor = std::collections::BTreeMap<String, (u64, u64)>;

/// `sesion:vuelta:n,sesion:vuelta:n`. Lo mal escrito se ignora: esa sesión recibe la foto completa.
pub fn leer_cursor(texto: &str) -> Cursor {
    texto
        .split(',')
        .filter_map(|p| {
            let mut v = p.split(':');
            let (s, g, n) = (v.next()?, v.next()?.parse().ok()?, v.next()?.parse().ok()?);
            (!s.is_empty() && v.next().is_none()).then(|| (s.to_string(), (g, n)))
        })
        .collect()
}

pub fn escribir_cursor(c: &Cursor) -> String {
    c.iter().map(|(s, (g, n))| format!("{s}:{g}:{n}")).collect::<Vec<_>>().join(",")
}

/// Lo que recibe quien se conecta: `completo` = foto entera (la UI parte de cero); si no, solo lo perdido.
pub struct Suscripcion {
    pub completo: bool,
    pub vuelta: u64,
    pub foto: Vec<Value>,
    pub rx: broadcast::Receiver<Value>,
}

pub struct Bus {
    sesion: String,
    tx: broadcast::Sender<Value>,
    hist: Mutex<Historial>,
    /// Dónde se guardan los eventos de la conversación en curso (`None` en tests y en la prueba de un agente).
    disco: Mutex<Option<(Arc<Db>, Destino)>>,
}

impl Bus {
    pub fn new(sesion: &str) -> Self {
        let hist = Historial { vuelta: ahora_ms(), ..Default::default() };
        Self { sesion: sesion.to_string(), tx: broadcast::channel(2048).0, hist: Mutex::new(hist), disco: Mutex::default() }
    }

    /// Desde ahora los eventos se guardan en `db`, en la conversación de `destino`.
    pub fn guardar_en(&self, db: Arc<Db>, destino: Destino) {
        *self.disco.lock().unwrap_or_else(PoisonError::into_inner) = Some((db, destino));
    }

    pub fn emitir(&self, mut ev: Value) {
        // Antes de todo: ni la UI, ni el historial, ni la base ven un secreto.
        crate::secretos::redactar_json(&mut ev);
        let mut h = self.hist.lock().unwrap_or_else(PoisonError::into_inner);
        let vivo_solo = ev["t"].as_str().is_some_and(|t| EFIMEROS.contains(&t));
        if !vivo_solo {
            h.n += 1;
            ev["n"] = json!(h.n);
        }
        ev["sesion"] = json!(self.sesion);
        // ms Unix: la UI ubica en el tiempo la bitácora y distingue lo histórico de lo en vivo.
        ev["ts"] = json!(ahora_ms());
        if !vivo_solo {
            // Solo deja el evento en un canal: no bloquea.
            if let Some((db, destino)) = self.disco.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
                db.evento(destino, &ev);
            }
            h.meter(ev.clone());
        }
        // Se envía con el candado tomado: así `suscribir` ve foto y vivo sin huecos ni duplicados.
        // Sin suscriptores `send` falla; es normal.
        let _ = self.tx.send(ev);
    }

    /// Repone lo leído de la base (sin volver a guardarlo ni avisar a nadie). La numeración sigue desde `n`.
    pub fn hidratar(&self, eventos: Vec<Value>, n: u64) {
        let mut h = self.hist.lock().unwrap_or_else(PoisonError::into_inner);
        h.fijos.clear();
        h.anillo.clear();
        h.vuelta += 1;
        h.perdido = 0;
        h.n = h.n.max(n);
        for mut ev in eventos {
            ev["sesion"] = json!(self.sesion);
            h.n = h.n.max(ev["n"].as_u64().unwrap_or(0));
            h.meter(ev);
        }
    }

    /// Cambió la conversación de la pestaña: la UI tiene que volver a leer el historial.
    pub fn reiniciar_vista(&self) {
        self.emitir(json!({"t":"reinicio"}));
    }

    /// El `n` del evento más viejo que queda en memoria (para pedir los anteriores).
    pub fn primero(&self) -> Option<u64> {
        let h = self.hist.lock().unwrap_or_else(PoisonError::into_inner);
        h.fijos.iter().chain(&h.anillo).filter_map(|e| e["n"].as_u64()).min()
    }

    /// Los últimos `n` mensajes del chat como (de, texto), del más viejo al más nuevo.
    pub fn ultimos_chat(&self, n: usize) -> Vec<(String, String)> {
        let h = self.hist.lock().unwrap_or_else(PoisonError::into_inner);
        let mut v: Vec<(String, String)> = h
            .fijos
            .iter()
            .rev()
            .filter(|e| e["t"] == "chat")
            .take(n)
            .map(|e| (e["de"].as_str().unwrap_or("?").to_string(), e["texto"].as_str().unwrap_or("").to_string()))
            .collect();
        v.reverse();
        v
    }

    /// Suscribe y toma la foto del historial de forma atómica.
    pub fn suscribir(&self) -> (Vec<Value>, broadcast::Receiver<Value>) {
        let s = self.suscribir_desde(None);
        (s.foto, s.rx)
    }

    /// Como `suscribir`, pero `desde` = (vuelta, último `n` recibido) pide solo lo posterior.
    pub fn suscribir_desde(&self, desde: Option<(u64, u64)>) -> Suscripcion {
        let h = self.hist.lock().unwrap_or_else(PoisonError::into_inner);
        let rx = self.tx.subscribe();
        let ultimo = desde.filter(|&(g, n)| g == h.vuelta && n >= h.perdido && n <= h.n).map(|(_, n)| n);
        let mut foto: Vec<Value> = h.fijos.iter().chain(h.anillo.iter()).filter(|e| ultimo.is_none_or(|u| e["n"].as_u64().is_some_and(|n| n > u))).cloned().collect();
        foto.sort_by_key(|e| e["n"].as_u64());
        Suscripcion { completo: ultimo.is_none(), vuelta: h.vuelta, foto, rx }
    }
}
#[cfg(test)]
#[path = "eventos_sse_tests.rs"]
mod sse_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn historial_fijo_acotado_a_los_ultimos() {
        let bus = Bus::new("s");
        for i in 0..(FIJOS + 5) {
            bus.emitir(json!({"t":"chat","de":"usuario","texto":i.to_string()}));
        }
        let (foto, _rx) = bus.suscribir();
        assert_eq!(foto.len(), FIJOS);
        assert_eq!(foto.first().map(|e| e["texto"].clone()), Some(json!("5")));
    }

    #[test]
    fn foto_ordenada_y_anillo_acotado() {
        let bus = Bus::new("s");
        for i in 0..(ANILLO + 10) {
            bus.emitir(json!({"t":"log","texto":i}));
        }
        bus.emitir(json!({"t":"chat","texto":"x"}));
        let (foto, _rx) = bus.suscribir();
        assert_eq!(foto.len(), ANILLO + 1);
        assert!(foto.windows(2).all(|w| w[0]["n"].as_u64() < w[1]["n"].as_u64()));
        assert_eq!(foto.last().map(|e| e["t"].clone()), Some(json!("chat")));
    }
}
