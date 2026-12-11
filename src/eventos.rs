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
// `aviso_movil` también: el teléfono reconecta sin cursor y repetiría la notificación desde la foto. Lo que se pierda sin
// conexión lo repone el anillo de abajo (`avisos_desde`), con su propio cursor (`vuelta:aid`).
const EFIMEROS: [&str; 3] = ["chat_delta", "reinicio", "aviso_movil"];

const AVISOS_MAX: usize = 200;
const AVISOS_VIDA_MS: u64 = 24 * 3600 * 1000;

/// Los últimos avisos del teléfono de todas las sesiones, con un número creciente (`aid`) puesto por el servidor: la app
/// compara números, no relojes. `vuelta` cambia al arrancar Lince (los números vuelven a empezar).
struct Anillo {
    vuelta: u64,
    ultimo: u64,
    cola: VecDeque<Value>,
}

static AVISOS: std::sync::LazyLock<Mutex<Anillo>> = std::sync::LazyLock::new(|| Mutex::new(Anillo { vuelta: ahora_ms(), ultimo: 0, cola: VecDeque::new() }));

/// Le pone `aid` y `vuelta` al aviso y lo guarda (24 h o 200, lo que llegue antes).
fn anotar_aviso(ev: &mut Value) {
    let mut a = AVISOS.lock().unwrap_or_else(PoisonError::into_inner);
    a.ultimo += 1;
    (ev["aid"], ev["vuelta"]) = (json!(a.ultimo), json!(a.vuelta));
    let limite = ahora_ms().saturating_sub(AVISOS_VIDA_MS);
    while a.cola.front().is_some_and(|e| e["ts"].as_u64().unwrap_or(0) < limite) || a.cola.len() >= AVISOS_MAX {
        a.cola.pop_front();
    }
    a.cola.push_back(ev.clone());
}

/// `vuelta:aid` del último aviso que la app recibió; `None` si no es un cursor.
pub fn leer_cursor_avisos(texto: &str) -> Option<(u64, u64)> {
    let (v, n) = texto.split_once(':')?;
    Some((v.parse().ok()?, n.parse().ok()?))
}

/// Lo que la app se perdió. Sin cursor (primera conexión) no se repite nada; con otra `vuelta` (Lince se reinició) va todo
/// el anillo, que solo tiene avisos de esta vuelta.
pub fn avisos_desde(cursor: Option<(u64, u64)>) -> Vec<Value> {
    let a = AVISOS.lock().unwrap_or_else(PoisonError::into_inner);
    let Some((vuelta, id)) = cursor else { return vec![] };
    a.cola.iter().filter(|e| vuelta != a.vuelta || e["aid"].as_u64().unwrap_or(0) > id).cloned().collect()
}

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
        if ev["t"] == "aviso_movil" {
            anotar_aviso(&mut ev);
        }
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

    /// El anillo de avisos es del proceso entero y los tests corren en paralelo: cada uno busca su `cuerpo` único.
    #[test]
    fn el_aviso_recibe_aid_y_vuelta_y_se_puede_retomar() {
        let bus = Bus::new("s");
        let uno_cuerpo = format!("aviso-anillo-uno-{}", std::process::id());
        let dos_cuerpo = format!("aviso-anillo-dos-{}", std::process::id());
        let (_foto, mut rx) = bus.suscribir();

        bus.emitir(json!({"t":"aviso_movil","tipo":"fallo","titulo":"x","cuerpo":uno_cuerpo.clone()}));
        let uno = rx.try_recv().expect("el primer aviso llega en vivo");
        let (aid_uno, vuelta) = (uno["aid"].as_u64().expect("el aviso trae aid"), uno["vuelta"].as_u64().expect("el aviso trae vuelta"));
        assert_eq!(uno["cuerpo"], json!(uno_cuerpo));

        bus.emitir(json!({"t":"aviso_movil","tipo":"fallo","titulo":"x","cuerpo":dos_cuerpo.clone()}));
        let dos = rx.try_recv().expect("el segundo aviso llega en vivo");
        let aid_dos = dos["aid"].as_u64().expect("el segundo también trae aid");
        assert!(aid_dos > aid_uno, "el segundo aviso lleva un aid mayor");
        assert_eq!(dos["vuelta"].as_u64(), Some(vuelta), "misma ejecución, misma vuelta");

        assert!(avisos_desde(None).is_empty(), "sin cursor no se repite nada");

        let desde_uno = avisos_desde(Some((vuelta, aid_uno)));
        assert!(desde_uno.iter().any(|e| e["cuerpo"] == json!(dos_cuerpo)), "el segundo está después del cursor");
        assert!(!desde_uno.iter().any(|e| e["cuerpo"] == json!(uno_cuerpo)), "el primero ya se había recibido");

        let otra_vuelta = avisos_desde(Some((vuelta + 1, 0)));
        assert!(otra_vuelta.iter().any(|e| e["cuerpo"] == json!(uno_cuerpo)), "otra vuelta: va todo el anillo (primero)");
        assert!(otra_vuelta.iter().any(|e| e["cuerpo"] == json!(dos_cuerpo)), "otra vuelta: va todo el anillo (segundo)");

        // Efímero: la foto de quien se conecta tarde no lo repite.
        let (foto, _rx) = bus.suscribir();
        assert!(foto.iter().all(|e| e["t"] != "aviso_movil"), "los avisos no viajan en la foto");
        assert!(!foto.iter().any(|e| e["cuerpo"] == json!(uno_cuerpo)));
    }

    #[test]
    fn el_cursor_de_avisos_se_lee_estricto() {
        assert_eq!(leer_cursor_avisos("5:7"), Some((5, 7)));
        for malo in ["x", "5", "5:x", "5:7:9", ""] {
            assert_eq!(leer_cursor_avisos(malo), None, "{malo:?} no es un cursor");
        }
    }
}
