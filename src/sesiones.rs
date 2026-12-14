//! Sesiones: cada una es un director con todos sus agentes trabajando en una carpeta.
use crate::{
    agente::recortar,
    config::Config,
    db::{Db, Destino},
    director::Encolado,
    eventos::{Bus, ahora_ms},
    memoria::Memoria,
};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};
use tokio::task::AbortHandle;

/// Cuántos pedidos del usuario se reponen al abrir una conversación (los anteriores se piden al llegar arriba).
pub const TURNOS_A_LA_VISTA: u32 = 20;

pub fn conversacion_nueva() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    format!("c{}-{}", ahora_ms(), N.fetch_add(1, Ordering::Relaxed))
}

tokio::task_local! {
    /// Número de la orden que se está ejecutando en esta tarea: sus `log` y `herramienta` lo llevan.
    pub static ORDEN: u64;
}

pub struct Sesion {
    pub id: String,
    pub nombre: Mutex<String>,
    /// Carpeta de trabajo de todos los agentes de esta sesión.
    pub carpeta: PathBuf,
    /// La carpeta de trabajo contiene (o está dentro de) la del orquestador.
    pub ve_orq: bool,
    pub bus: Bus,
    pub memoria: Memoria,
    /// session_id de Claude del director por cuenta (para `--resume`): el `--resume` solo vale en la carpeta de su cuenta.
    pub director: Mutex<HashMap<String, String>>,
    /// Cuenta con la que el director habló por última vez en esta pestaña: solo con ella se reanuda; con otra se
    /// abre sesión nueva con traspaso (una sesión vieja de la otra cuenta no sabe lo que se hizo mientras tanto).
    pub ultima_cuenta: Mutex<Option<String>>,
    /// Override opcional del modelo del Director solo para esta pestaña (`None` = sigue al Director global de `lince.toml`).
    pub director_modelo: Mutex<Option<String>>,
    /// El último turno lo atendió el Director de respaldo (cuota del principal agotada). No se guarda: se recalcula en cada turno.
    pub respaldo_activo: AtomicBool,
    /// El aviso «tests sin configurar» se da una sola vez por pestaña.
    pub tests_sin_config_avisado: AtomicBool,
    /// «Borrador gratis, revisión pro» encendido para esta pestaña.
    pub borrador: AtomicBool,
    /// Consumo de la tarea en curso, para su tope propio.
    pub tramo: Mutex<Option<crate::gasto::Tramo>>,
    /// Nombre del modelo que atendió de verdad la última llamada del Director (puede ser el de respaldo).
    pub director_usado: Mutex<Option<String>>,
    /// Huella del último equipo/reglas que el Director vio en esta pestaña (si cambia en caliente, se le avisa en el próximo mensaje).
    pub huella_equipo: Mutex<Option<String>>,
    pub turno: Mutex<Option<AbortHandle>>,
    /// Los que escriben van de a uno (`write`). Los que se verifican tras ejecutar toman `read`: así lo que
    /// cambie mientras corren no es de un editor.
    pub escritura: tokio::sync::RwLock<()>,
    pub orden_n: AtomicU64,
    /// El aviso «sin checkpoint» se da una sola vez.
    pub sin_checkpoint_avisado: AtomicBool,
    /// Una sola corrida de tests a la vez.
    pub tests: tokio::sync::Mutex<()>,
    pub tests_cancelar: tokio::sync::Notify,
    /// Gasto acumulado y presupuesto de la pestaña (se guarda en sesiones.json).
    pub gasto: Mutex<crate::gasto::Cuenta>,
    /// Quien espera la decisión «Seguir / Detener» por presupuesto agotado.
    pub pausa: Mutex<Option<tokio::sync::oneshot::Sender<bool>>>,
    /// Archivos consultados, creados y modificados por los agentes (y su `tocados.json`).
    pub tocados: Mutex<crate::tocados::Mapa>,
    pub tocados_json: PathBuf,
    /// Carpetas de fuera que el usuario pegó en el mensaje del turno en curso (`--add-dir`).
    pub dirs_extra: Mutex<Vec<PathBuf>>,
    /// Dev server y proxy de la vista previa de esta sesión.
    pub dev: tokio::sync::Mutex<crate::dev::DevSesion>,
    /// Servidor aislado de la vista previa de archivos (imágenes, PDF, HTML suelto…).
    pub vista: tokio::sync::Mutex<crate::vista::Servidor>,
    /// Conversación que se ve en la pestaña: de «Nueva conversación» (o abrir la pestaña) hasta la siguiente.
    pub conversacion: Mutex<String>,
    pub db: OnceLock<Arc<Db>>,
    /// Tras «Reanudar»: agente → (session_id, cuenta) que le toca retomar.
    pub reanudables: Mutex<HashMap<String, (String, String)>>,
    /// Solo en las sesiones ocultas de un sistema hijo (v23).
    pub sistema: OnceLock<Arc<crate::sistemas_run::Vivo>>,
    /// Reportes de sistemas que el Director leerá con el próximo mensaje.
    pub reportes: Mutex<Vec<String>>,
    /// Mensajes que esperan a que termine el turno (se guardan con la conversación).
    pub cola: Mutex<VecDeque<Encolado>>,
    /// Notas «Guiar» para la próxima llamada al director del turno en curso.
    pub notas: Mutex<Vec<String>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Guardada {
    id: String,
    nombre: String,
    carpeta: String,
    /// Formato anterior a las cuentas: era la sesión de la cuenta principal.
    #[serde(default)]
    director_sesion: Option<String>,
    #[serde(default)]
    director_sesiones: HashMap<String, String>,
    #[serde(default)]
    ultima_cuenta: Option<String>,
    #[serde(default)]
    director_modelo: Option<String>,
    #[serde(default)]
    borrador: bool,
    #[serde(default)]
    gasto: crate::gasto::Cuenta,
    #[serde(default)]
    conversacion: Option<String>,
}

/// Los ids acaban siendo nombre de carpeta en `memoria/sesiones/`.
pub fn id_valido(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.starts_with('s') && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn id_nuevo() -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("s{ms}-{}", N.fetch_add(1, Ordering::Relaxed))
}

/// Nombre por defecto de una pestaña: el de la carpeta.
pub fn nombre_de(carpeta: &Path) -> String {
    carpeta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| carpeta.to_string_lossy().into_owned())
}

impl Sesion {
    pub fn nueva(orq: &Path, id: String, nombre: String, carpeta: PathBuf, director: HashMap<String, String>) -> Arc<Self> {
        let dir = orq.join("memoria").join("sesiones").join(&id);
        let tocados_json = dir.join("tocados.json");
        let memoria = Memoria::con_rutas(dir, carpeta.join(".lince").join("proyecto.md"), orq.join("memoria").join("global.md"));
        Arc::new(Self {
            bus: Bus::new(&id),
            id,
            nombre: Mutex::new(nombre),
            ve_orq: crate::aislamiento::ve_orquestador(&carpeta, orq),
            carpeta,
            memoria,
            director: Mutex::new(director),
            ultima_cuenta: Mutex::new(None),
            director_modelo: Mutex::new(None),
            respaldo_activo: AtomicBool::new(false),
            tests_sin_config_avisado: AtomicBool::new(false),
            borrador: AtomicBool::new(false),
            tramo: Mutex::new(None),
            director_usado: Mutex::new(None),
            huella_equipo: Mutex::new(None),
            turno: Mutex::new(None),
            escritura: tokio::sync::RwLock::new(()),
            orden_n: AtomicU64::new(0),
            sin_checkpoint_avisado: AtomicBool::new(false),
            tests: tokio::sync::Mutex::default(),
            tests_cancelar: tokio::sync::Notify::new(),
            gasto: Mutex::default(),
            pausa: Mutex::default(),
            tocados: Mutex::new(crate::tocados::cargar(&tocados_json)),
            tocados_json,
            dirs_extra: Mutex::default(),
            dev: tokio::sync::Mutex::default(),
            vista: tokio::sync::Mutex::default(),
            conversacion: Mutex::new(conversacion_nueva()),
            db: OnceLock::new(),
            reanudables: Mutex::default(),
            sistema: OnceLock::new(),
            reportes: Mutex::default(),
            cola: Mutex::default(),
            notas: Mutex::default(),
        })
    }

    pub fn conversacion(&self) -> String {
        self.conversacion.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn destino(&self) -> Destino {
        Destino { conversacion: self.conversacion(), sesion: self.id.clone(), carpeta: self.carpeta.to_string_lossy().into_owned() }
    }

    /// Une la pestaña a la base: repone el historial de su conversación y desde ahora guarda lo que emita.
    pub fn conectar(&self, db: &Arc<Db>) {
        let _ = self.db.set(db.clone());
        self.hidratar();
    }

    /// Lee la conversación en curso de la base (una nueva queda vacía) y sigue su numeración.
    pub fn hidratar(&self) {
        let Some(db) = self.db.get() else { return };
        let destino = self.destino();
        let (n, orden) = db.maximos(&destino.conversacion);
        let eventos = db.cargar(&destino.conversacion, TURNOS_A_LA_VISTA, None).map(|(v, _)| v).unwrap_or_else(|e| {
            crate::registro(&format!("no se pudo reponer la conversación {}: {e:#}", destino.conversacion));
            vec![]
        });
        self.bus.hidratar(eventos, n);
        self.orden_n.fetch_max(orden, Ordering::Relaxed);
        self.bus.guardar_en(db.clone(), destino);
        let cola: VecDeque<Encolado> = db.cola(&self.conversacion()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let hay = !cola.is_empty();
        *self.cola.lock().unwrap_or_else(PoisonError::into_inner) = cola;
        self.notas.lock().unwrap_or_else(PoisonError::into_inner).clear();
        if hay {
            crate::director::publicar_cola(self);
        }
    }

    /// Lo de la conversación que no son eventos (gasto y sesiones del director).
    pub fn guardar_meta(&self) {
        let Some(db) = self.db.get() else { return };
        let gasto = self.gasto.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let director = self.director.lock().unwrap_or_else(PoisonError::into_inner).clone();
        db.guardar_meta(
            self.conversacion(),
            crate::db::Meta {
                costo_usd: gasto.usd,
                tokens: i64::try_from(gasto.tokens_in + gasto.tokens_out).unwrap_or(i64::MAX),
                gasto: serde_json::to_string(&gasto).unwrap_or_default(),
                director: serde_json::to_string(&director).unwrap_or_default(),
                ultima_cuenta: self.ultima_cuenta.lock().unwrap_or_else(PoisonError::into_inner).clone(),
            },
        );
    }

    /// Pestañas anteriores a las cuentas: no guardaban `ultima_cuenta` y su sesión es de la principal.
    pub fn migrar_ultima_cuenta(&self) {
        let tiene = self.director.lock().unwrap_or_else(PoisonError::into_inner).contains_key(crate::cuentas::PRINCIPAL);
        let mut u = self.ultima_cuenta.lock().unwrap_or_else(PoisonError::into_inner);
        if u.is_none() && tiene {
            *u = Some(crate::cuentas::PRINCIPAL.into());
        }
    }

    pub fn nombre(&self) -> String {
        self.nombre.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn ocupado(&self) -> bool {
        self.turno.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }

    pub fn estado(&self, agente: &str, estado: &str) {
        self.bus.emitir(json!({"t":"estado","agente":agente,"estado":estado}));
        match estado {
            "fallo" => self.avisar_movil("fallo", "Un agente falló", agente, &format!("agente:{agente}")),
            "necesita_ayuda" => self.avisar_movil("aprobacion", "Un agente te necesita", agente, &format!("agente:{agente}")),
            _ => {}
        }
    }

    /// Notificación para el teléfono vinculado (`termino`, `fallo`, `aprobacion` o `presupuesto`); la app decide cuáles muestra.
    /// `sobre` dice qué abre y qué botones lleva: `turno`, `presupuesto`, `agente:<id>`, `sistema:<id>` o `entrega:<id>` (por decidir).
    pub fn avisar_movil(&self, tipo: &str, titulo: &str, detalle: &str, sobre: &str) {
        let cuerpo = format!("{detalle} · {}", self.nombre());
        self.bus.emitir(json!({"t":"aviso_movil","tipo":tipo,"titulo":titulo,"cuerpo":cuerpo,"sobre":sobre}));
    }

    pub fn log(&self, agente: &str, texto: &str) {
        self.emitir_de_orden(json!({"t":"log","agente":agente,"texto":recortar(texto, 2000)}));
    }

    /// Emite un evento marcado con la orden en curso (así la UI no mezcla dos órdenes al mismo agente).
    pub fn emitir_de_orden(&self, mut ev: serde_json::Value) {
        if let Ok(n) = ORDEN.try_with(|n| *n) {
            ev["orden_id"] = json!(n);
        }
        self.bus.emitir(ev);
    }

    /// Todos en reposo (fin de turno, cancelación o arranque).
    pub fn reposo(&self, cfg: &Config) {
        for a in std::iter::once(&cfg.director).chain(cfg.activos()) {
            self.estado(&a.id, "inactivo");
        }
    }

    pub fn director_modelo(&self) -> Option<String> {
        self.director_modelo.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn fijar_director_modelo(&self, modelo: Option<String>) {
        *self.director_modelo.lock().unwrap_or_else(PoisonError::into_inner) = modelo.filter(|s| !s.trim().is_empty());
    }

    pub fn vista(&self) -> serde_json::Value {
        json!({
            "id": self.id,
            "nombre": self.nombre(),
            "carpeta": self.carpeta.to_string_lossy(),
            "ocupado": self.ocupado(),
            "ve_orq": self.ve_orq,
            "conversacion": self.conversacion(),
            "director_modelo": self.director_modelo(),
        })
    }

    #[cfg(test)]
    pub fn para_tests() -> Arc<Self> {
        let dir = std::env::temp_dir();
        Self::nueva(&dir, "stest".into(), "prueba".into(), dir.clone(), HashMap::new())
    }
}

fn archivo(orq: &Path) -> PathBuf {
    orq.join("memoria").join("sesiones.json")
}

/// Restaura las sesiones de `memoria/sesiones.json` cuyas carpetas aún existen.
pub async fn cargar(orq: &Path) -> Vec<Arc<Sesion>> {
    let Ok(txt) = tokio::fs::read_to_string(archivo(orq)).await else { return vec![] };
    let Ok(lista) = serde_json::from_str::<Vec<Guardada>>(&txt) else { return vec![] };
    lista
        .into_iter()
        .filter(|g| id_valido(&g.id))
        .filter_map(|g| {
            let carpeta = crate::fs::normalizar(Path::new(&g.carpeta)).filter(|c| c.is_dir())?;
            let mut mapa = g.director_sesiones;
            if let Some(s) = g.director_sesion {
                mapa.entry(crate::cuentas::PRINCIPAL.into()).or_insert(s);
            }
            let s = Sesion::nueva(orq, g.id, g.nombre, carpeta, mapa);
            *s.ultima_cuenta.lock().unwrap_or_else(PoisonError::into_inner) = g.ultima_cuenta;
            *s.director_modelo.lock().unwrap_or_else(PoisonError::into_inner) = g.director_modelo;
            s.borrador.store(g.borrador, std::sync::atomic::Ordering::Relaxed);
            s.migrar_ultima_cuenta();
            *s.gasto.lock().unwrap_or_else(PoisonError::into_inner) = g.gasto;
            if let Some(c) = g.conversacion.filter(|c| !c.is_empty()) {
                *s.conversacion.lock().unwrap_or_else(PoisonError::into_inner) = c;
            }
            Some(s)
        })
        .collect()
}

pub async fn guardar(orq: &Path, sesiones: &[Arc<Sesion>]) -> Result<()> {
    let lista: Vec<Guardada> = sesiones
        .iter()
        .map(|s| Guardada {
            id: s.id.clone(),
            nombre: s.nombre(),
            carpeta: s.carpeta.to_string_lossy().into_owned(),
            director_sesion: None,
            director_sesiones: s.director.lock().unwrap_or_else(PoisonError::into_inner).clone(),
            ultima_cuenta: s.ultima_cuenta.lock().unwrap_or_else(PoisonError::into_inner).clone(),
            director_modelo: s.director_modelo(),
            borrador: s.borrador.load(std::sync::atomic::Ordering::Relaxed),
            gasto: s.gasto.lock().unwrap_or_else(PoisonError::into_inner).clone(),
            conversacion: Some(s.conversacion()),
        })
        .collect();
    let cuerpo = serde_json::to_string_pretty(&lista)?;
    tokio::fs::create_dir_all(orq.join("memoria")).await.context("no se pudo crear memoria/")?;
    tokio::fs::write(archivo(orq), cuerpo).await.context("no se pudo guardar sesiones.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_validos() {
        assert!(id_valido(&id_nuevo()));
        assert!(!id_valido(""));
        assert!(!id_valido("s../x"));
        assert!(!id_valido("x123"));
    }

    #[tokio::test]
    async fn formato_anterior_a_las_cuentas_se_reanuda_con_la_principal() {
        let orq = std::env::temp_dir().join(format!("lince-ses-{}", id_nuevo()));
        std::fs::create_dir_all(orq.join("memoria")).unwrap();
        let carpeta = serde_json::to_string(&orq).unwrap();
        std::fs::write(archivo(&orq), format!(r#"[{{"id":"s1","nombre":"x","carpeta":{carpeta},"director_sesion":"abc"}}]"#)).unwrap();
        let s = cargar(&orq).await.remove(0);
        assert_eq!(s.director.lock().unwrap().get("principal").map(String::as_str), Some("abc"));
        assert_eq!(s.ultima_cuenta.lock().unwrap().as_deref(), Some("principal"));
        let _ = std::fs::remove_dir_all(orq);
    }

    #[test]
    fn fallar_o_pedir_ayuda_avisa_al_telefono_en_vivo_y_no_queda_en_el_historial() {
        let orq = std::env::temp_dir().join(format!("lince-aviso-{}", id_nuevo()));
        let s = Sesion::nueva(&orq, "s1".into(), "Tienda".into(), orq.clone(), Default::default());
        let (_, mut rx) = s.bus.suscribir();
        s.estado("revisor", "fallo");
        s.estado("revisor", "listo");
        s.estado("revisor", "necesita_ayuda");
        let avisos: Vec<serde_json::Value> = std::iter::from_fn(|| rx.try_recv().ok()).filter(|e| e["t"] == "aviso_movil").collect();
        assert_eq!(avisos.iter().map(|e| e["tipo"].as_str().unwrap()).collect::<Vec<_>>(), ["fallo", "aprobacion"]);
        assert_eq!(avisos[0]["cuerpo"], "revisor · Tienda");
        assert_eq!(avisos[0]["sobre"], "agente:revisor");
        assert!(s.bus.suscribir().0.iter().all(|e| e["t"] != "aviso_movil"));
    }

    #[test]
    fn nombre_desde_carpeta() {
        assert_eq!(nombre_de(Path::new(r"C:\a\proyecto")), "proyecto");
    }
}
