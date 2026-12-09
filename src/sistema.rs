//! Monitor del sistema: formateo, medidores de bloques, tasas, anillo de historial (puro) y muestreo con `sysinfo`.
use std::collections::VecDeque;

const BLOQUES: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// `1536` -> `"1.5 KB"`. Base 1024; los bytes sin decimales.
pub fn formatear_bytes(n: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{n} B") } else { format!("{v:.1} {}", U[i]) }
}

/// `1_572_864.0` -> `"1.5 MB/s"`.
pub fn formatear_tasa(bytes_por_s: f64) -> String {
    format!("{}/s", formatear_bytes(if bytes_por_s.is_finite() && bytes_por_s > 0.0 { bytes_por_s as u64 } else { 0 }))
}

/// Porcentaje 0–100 de `usado` sobre `total` (0 si el total es 0; nunca pasa de 100).
pub fn porcentaje(usado: u64, total: u64) -> f32 {
    if total == 0 { 0.0 } else { ((usado as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32 }
}

/// Barra de bloques de `ancho` celdas: `0.5, 10` -> `"█████░░░░░"`.
pub fn barra_bloques(frac: f32, ancho: usize) -> String {
    let f = if frac.is_finite() { frac.clamp(0.0, 1.0) } else { 0.0 };
    let llenos = ((f * ancho as f32).round() as usize).min(ancho);
    "█".repeat(llenos) + &"░".repeat(ancho - llenos)
}

/// `[██████░░░░] 62% 19.8 GB/32.0 GB`.
pub fn medidor(usado: u64, total: u64, ancho: usize) -> String {
    let p = porcentaje(usado, total);
    format!("[{}] {:.0}% {}/{}", barra_bloques(p / 100.0, ancho), p, formatear_bytes(usado), formatear_bytes(total))
}

/// Un bloque `▁…█` según la carga (0.0–1.0), para las barras por núcleo.
pub fn nivel_bloque(frac: f32) -> char {
    let f = if frac.is_finite() { frac.clamp(0.0, 1.0) } else { 0.0 };
    BLOQUES[((f * 7.0).floor() as usize).min(7)]
}

/// Bytes por segundo a partir de la diferencia entre dos lecturas de contador.
pub fn tasa(delta_bytes: u64, dt_s: f64) -> f64 {
    if dt_s > 0.0 && dt_s.is_finite() { delta_bytes as f64 / dt_s } else { 0.0 }
}

/// Historial de capacidad fija: al llenarse descarta lo más viejo.
#[derive(Debug, Clone)]
pub struct Anillo<T> {
    cap: usize,
    datos: VecDeque<T>,
}

impl<T: Clone> Anillo<T> {
    pub fn new(cap: usize) -> Self {
        Self { cap: cap.max(1), datos: VecDeque::new() }
    }
    pub fn push(&mut self, v: T) {
        if self.datos.len() == self.cap {
            self.datos.pop_front();
        }
        self.datos.push_back(v);
    }
    pub fn to_vec(&self) -> Vec<T> {
        self.datos.iter().cloned().collect()
    }
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn len(&self) -> usize {
        self.datos.len()
    }
}

// ---------- registro de procesos de Lince (PID -> agente) ----------

use crate::Compartido;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
use sysinfo::{Disks, Networks, Pid, ProcessesToUpdate, System};
use tokio::sync::broadcast;

fn registro_pids() -> &'static Mutex<HashMap<u32, (String, String)>> {
    static R: OnceLock<Mutex<HashMap<u32, (String, String)>>> = OnceLock::new();
    R.get_or_init(Mutex::default)
}

/// Mientras viva, el PID cuenta como del agente `agente` de la sesión `sesion` (sus procesos hijos también).
pub struct Registro(Option<u32>);

pub fn registrar(pid: Option<u32>, sesion: &str, agente: &str) -> Registro {
    if let Some(p) = pid {
        registro_pids().lock().unwrap_or_else(PoisonError::into_inner).insert(p, (sesion.to_string(), agente.to_string()));
    }
    Registro(pid)
}

impl Drop for Registro {
    fn drop(&mut self) {
        if let Some(p) = self.0 {
            registro_pids().lock().unwrap_or_else(PoisonError::into_inner).remove(&p);
        }
    }
}

// ---------- muestreo ----------

pub struct SistemaEstado {
    pub tx: broadcast::Sender<Value>,
    /// Clientes conectados (la mini-barra siempre cuenta).
    pub suscriptores: AtomicUsize,
    /// Clientes con la pestaña Sistema a la vista: solo entonces se leen procesos y discos.
    pub detalle: AtomicUsize,
    historial: Mutex<Anillo<Value>>,
    ultima: Mutex<Option<Value>>,
}

impl SistemaEstado {
    pub fn nuevo() -> Self {
        Self { tx: broadcast::channel(32).0, suscriptores: AtomicUsize::new(0), detalle: AtomicUsize::new(0), historial: Mutex::new(Anillo::new(120)), ultima: Mutex::new(None) }
    }

    /// Historial (120 muestras) y última muestra, para el cliente que acaba de conectarse.
    pub fn repetir(&self) -> Vec<Value> {
        let mut v = vec![json!({"t": "sistema_hist", "muestras": self.historial.lock().unwrap_or_else(PoisonError::into_inner).to_vec()})];
        if let Some(u) = &*self.ultima.lock().unwrap_or_else(PoisonError::into_inner) {
            v.push(u.clone());
        }
        v
    }
}

/// CPU por núcleo con NtQuerySystemInformation. sysinfo usa contadores PDH, que en algunos equipos están dañados
/// (typeperf dice «contadores no válidos») y devuelve siempre 0 %.
#[cfg(windows)]
mod cpu_win {
    use windows_sys::Wdk::System::SystemInformation::NtQuerySystemInformation;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Sppi {
        idle: i64,
        kernel: i64,
        user: i64,
        dpc: i64,
        interrupt: i64,
        cuenta: u32,
    }

    /// Por núcleo: (tiempo ocioso, tiempo total). El tiempo de kernel ya incluye el ocioso.
    pub fn leer() -> Option<Vec<(i64, i64)>> {
        let mut buf = [Sppi::default(); 256];
        let mut devuelto = 0u32;
        // SAFETY: buffer local del tamaño indicado; la clase 8 (SystemProcessorPerformanceInformation) escribe un arreglo de Sppi.
        let r = unsafe { NtQuerySystemInformation(8, buf.as_mut_ptr().cast(), std::mem::size_of_val(&buf) as u32, &mut devuelto) };
        let n = devuelto as usize / std::mem::size_of::<Sppi>();
        (r == 0 && n > 0).then(|| buf[..n].iter().map(|s| (s.idle, s.kernel + s.user)).collect())
    }
}

/// Porcentaje de carga entre dos lecturas: (global, por núcleo).
pub fn carga(antes: &[(i64, i64)], ahora: &[(i64, i64)]) -> Option<(f32, Vec<f32>)> {
    if antes.len() != ahora.len() || ahora.is_empty() {
        return None;
    }
    let (mut idle_t, mut total_t) = (0i64, 0i64);
    let por_nucleo = antes
        .iter()
        .zip(ahora)
        .map(|(a, b)| {
            let (di, dt) = (b.0 - a.0, b.1 - a.1);
            idle_t += di;
            total_t += dt;
            if dt > 0 { (100.0 * (1.0 - di as f64 / dt as f64)).clamp(0.0, 100.0) as f32 } else { 0.0 }
        })
        .collect();
    Some((if total_t > 0 { (100.0 * (1.0 - idle_t as f64 / total_t as f64)).clamp(0.0, 100.0) as f32 } else { 0.0 }, por_nucleo))
}

struct Interno {
    cpu_prev: Vec<(i64, i64)>,
    sys: System,
    redes: Networks,
    discos: Disks,
    t_ant: Instant,
    rx_ant: u64,
    tx_ant: u64,
}

fn nombre_proceso(p: &sysinfo::Process) -> String {
    p.name().to_string_lossy().into_owned()
}

/// Arranca la tarea de muestreo: solo mide mientras haya clientes mirando.
pub fn iniciar(est: Compartido) {
    let (Ok(mut sys), Ok(redes), Ok(discos)) = (System::new(), Networks::new_with_refreshed_list(), Disks::new_with_refreshed_list()) else {
        crate::registro("monitor del sistema: no se pudo leer la información del equipo");
        return;
    };
    sys.refresh_cpu_all(); // lista de CPU + primera lectura: las siguientes ya dan carga real
    let interno = Arc::new(Mutex::new(Interno { cpu_prev: vec![], sys, redes, discos, t_ant: Instant::now(), rx_ant: 0, tx_ant: 0 }));
    tokio::spawn(async move {
        loop {
            let cfg = est.prefs().sistema;
            tokio::time::sleep(Duration::from_secs(u64::from(cfg.intervalo_s.clamp(1, 10)))).await;
            if est.sistema.suscriptores.load(Ordering::Relaxed) == 0 {
                continue;
            }
            let detalle = est.sistema.detalle.load(Ordering::Relaxed) > 0;
            let (i2, cfg2) = (interno.clone(), cfg.clone());
            let muestra = tokio::task::spawn_blocking(move || muestrear(&mut i2.lock().unwrap_or_else(PoisonError::into_inner), &cfg2, detalle)).await;
            let Ok(m) = muestra else { continue };
            let resumen = json!({"ts": m["ts"], "cpu": m["cpu_total"], "ram": m["ram"]["pct"], "rx": m["red"]["rx_s"], "tx": m["red"]["tx_s"]});
            est.sistema.historial.lock().unwrap_or_else(PoisonError::into_inner).push(resumen);
            *est.sistema.ultima.lock().unwrap_or_else(PoisonError::into_inner) = Some(m.clone());
            // Sin suscriptores `send` falla: es normal.
            let _ = est.sistema.tx.send(m);
        }
    });
}

fn muestrear(i: &mut Interno, cfg: &crate::prefs::Sistema, detalle: bool) -> Value {
    i.sys.refresh_cpu_usage();
    i.sys.refresh_memory();
    i.redes.refresh(true);
    let ahora = Instant::now();
    let dt = ahora.duration_since(i.t_ant).as_secs_f64();
    let (rx, tx): (u64, u64) = i.redes.iter().fold((0, 0), |(a, b), (_, d)| (a + d.total_received(), b + d.total_transmitted()));
    let (rx_s, tx_s) = if i.rx_ant == 0 && i.tx_ant == 0 { (0.0, 0.0) } else { (tasa(rx.saturating_sub(i.rx_ant), dt), tasa(tx.saturating_sub(i.tx_ant), dt)) };
    (i.rx_ant, i.tx_ant, i.t_ant) = (rx, tx, ahora);

    let mut cpu_total = i.sys.global_cpu_usage();
    let mut nucleos: Vec<f32> = i.sys.cpus().iter().map(sysinfo::Cpu::usage).collect();
    #[cfg(windows)]
    if let Some(ahora_cpu) = cpu_win::leer() {
        if let Some((g, n)) = carga(&i.cpu_prev, &ahora_cpu) {
            (cpu_total, nucleos) = (g, n);
        }
        i.cpu_prev = ahora_cpu;
    }
    let barras: String = nucleos.iter().map(|c| nivel_bloque(c / 100.0)).collect();
    let (ram_u, ram_t) = (i.sys.used_memory(), i.sys.total_memory());
    let (sw_u, sw_t) = (i.sys.used_swap(), i.sys.total_swap());
    let mut m = json!({
        "t": "sistema",
        "ts": crate::preview::ahora_ms(),
        "cpu_total": cpu_total,
        "cpu_nucleos": nucleos,
        "cpu_barras": barras,
        "ram": {"usada": ram_u, "total": ram_t, "pct": porcentaje(ram_u, ram_t), "txt": medidor(ram_u, ram_t, 20)},
        "swap": {"usada": sw_u, "total": sw_t, "pct": porcentaje(sw_u, sw_t), "txt": medidor(sw_u, sw_t, 20)},
        "red": {"rx_s": rx_s, "tx_s": tx_s, "rx_txt": formatear_tasa(rx_s), "tx_txt": formatear_tasa(tx_s)},
        "uptime_s": System::uptime().unwrap_or(0),
        "umbrales": {"cpu": cfg.umbral_cpu, "ram": cfg.umbral_ram, "disco": cfg.umbral_disco},
        "detalle": detalle,
    });
    let mut alerta_disco = false;
    if detalle {
        i.discos.refresh(true);
        let discos: Vec<Value> = i
            .discos
            .iter()
            .filter(|d| d.total_space() > 0)
            .map(|d| {
                let (t, u) = (d.total_space(), d.total_space().saturating_sub(d.available_space()));
                let pct = porcentaje(u, t);
                alerta_disco |= pct >= cfg.umbral_disco as f32;
                json!({"montaje": d.mount_point().to_string_lossy(), "usado": u, "total": t, "pct": pct, "txt": medidor(u, t, 16), "libre_txt": formatear_bytes(t - u)})
            })
            .collect();
        m["discos"] = json!(discos);
        let n_nucleos = i.sys.cpus().len().max(1);
        let (procs, lince) = procesos(&mut i.sys, n_nucleos);
        m["procesos_top"] = json!(procs);
        m["procesos_lince"] = json!(lince);
    }
    m["alertas"] = json!({"cpu": cpu_total >= cfg.umbral_cpu as f32, "ram": porcentaje(ram_u, ram_t) >= cfg.umbral_ram as f32, "disco": alerta_disco});
    m
}

/// Top 8 por CPU y los procesos que cuelgan de Lince (con su agente, si lo registró `agente::correr`).
fn procesos(sys: &mut System, nucleos: usize) -> (Vec<Value>, Vec<Value>) {
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let propio = std::process::id();
    let padre: HashMap<u32, u32> = sys.processes().iter().filter_map(|(p, pr)| pr.parent().map(|pp| (p.as_u32(), pp.as_u32()))).collect();
    let reg = registro_pids().lock().unwrap_or_else(PoisonError::into_inner).clone();
    let fila = |pid: &Pid, p: &sysinfo::Process| {
        json!({"pid": pid.as_u32(), "nombre": nombre_proceso(p), "cpu": p.cpu_usage() / nucleos as f32, "ram": p.memory(), "ram_txt": formatear_bytes(p.memory())})
    };
    let mut todos: Vec<(&Pid, &sysinfo::Process)> = sys.processes().iter().collect();
    todos.sort_by(|a, b| b.1.cpu_usage().total_cmp(&a.1.cpu_usage()));
    let top: Vec<Value> = todos.iter().take(8).map(|(p, pr)| fila(p, pr)).collect();
    let mut lince = vec![];
    for (pid, pr) in &todos {
        let (mut actual, mut agente, mut es_nuestro) = (pid.as_u32(), None, false);
        for _ in 0..24 {
            if agente.is_none() {
                agente = reg.get(&actual).cloned();
            }
            if actual == propio {
                es_nuestro = true;
                break;
            }
            match padre.get(&actual) {
                Some(&p) if p != actual => actual = p,
                _ => break,
            }
        }
        if es_nuestro && pid.as_u32() != propio {
            let mut f = fila(pid, pr);
            if let Some((ses, ag)) = agente {
                f["sesion"] = json!(ses);
                f["agente"] = json!(ag);
            }
            lince.push(f);
        }
    }
    lince.truncate(24);
    (top, lince)
}
#[cfg(test)]
#[path = "sistema_tests.rs"]
mod tests;
