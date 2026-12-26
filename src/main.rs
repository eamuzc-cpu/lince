//! Lince: orquestador local de agentes IA (CLIs) con dashboard web.
#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]
mod adjuntos;
mod agente;
mod aislamiento;
mod como_usuario;
mod api;
mod apicfg;
mod apimovil;
mod apiconst;
mod avisos_win;
mod apinotas;
mod constelacion;
mod constelacion_graphify;
mod constelacion_historial;
mod obsidian;
mod constelacion_layout;
mod constelacion_memoria;
mod borrador;
mod chequeo;
mod mejora;
mod sombra;
mod duelo;
mod notas_chat;
mod movil_cerebros;
mod movil_codigo;
mod movil_sistemas;
mod primer_uso;
mod apimisc;
mod apiv10;
mod cfgviva;
mod checkpoint;
mod config;
mod conversaciones;
mod cuentas;
mod apicuentas;
mod db;
mod dev;
mod director;
mod eventos;
mod fs;
mod gasto;
mod git;
mod historial;
mod mcp;
mod permisos;
mod memclaude;
mod memoria;
mod enlazar;
mod menciones;
mod notas_conversacion;
mod prefs;
mod robustez;
mod preview;
#[cfg(windows)]
mod principal;
/// Sin ventana fuera de Windows: nadie atiende sus órdenes.
#[cfg(not(windows))]
mod principal {
    pub enum Orden {
        Enfocar,
        Atencion,
    }
    pub fn enviar(_: Orden) -> bool {
        false
    }
}
mod prompts;
mod pruebas;
mod remoto;
mod rsvp;
mod secretos;
mod dpapi;
mod saldos;
mod apisaldos;
mod seleccion;
mod sesiones;
mod sistema;
mod sistemas;
mod sistemas_run;
mod editar_sistema;
mod ide;
mod importados;
mod importar;
mod tailscale;
mod tunel;
mod vista_movil;
mod migrar;
mod terminal;
mod tocados;
mod tomlcfg;
mod ventana;
mod vigilancia;
mod vista;
mod llaves;
mod apillaves;

use anyhow::{Context, Result};
use axum::{
    Router,
    middleware,
    routing::{delete, get, post},
};
use config::Config;
use sesiones::Sesion;
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

static LOG: OnceLock<PathBuf> = OnceLock::new();
static ARRANQUE: OnceLock<Instant> = OnceLock::new();

pub fn desde_el_arranque() -> Duration {
    ARRANQUE.get_or_init(Instant::now).elapsed()
}

/// Registro a `memoria/lince.log` (en release no hay consola).
pub fn registro(msg: &str) {
    #[cfg(debug_assertions)]
    println!("{}", secretos::redactar(msg));
    let Some(ruta) = LOG.get() else { return };
    robustez::rotar_log(ruta, 5 * 1024 * 1024);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(ruta) {
        // Si no se puede escribir el log no hay dónde avisarlo.
        let _ = writeln!(f, "[{}] {}", memoria::unix_secs(), secretos::redactar(msg));
    }
}

#[derive(Default)]
pub struct McpEstado {
    pub lista: Vec<mcp::McpInfo>,
    pub cargando: bool,
    pub error: Option<String>,
    pub ts: u64,
}

pub struct Estado {
    pub cfg: Config,
    /// lince.toml vigente, congelado en memoria (ver `cfgviva`).
    pub viva: cfgviva::ConfigViva,
    /// Carpeta del orquestador (donde viven lince.toml, mcp/ y memoria/).
    pub orq: PathBuf,
    /// Carpeta personal del usuario (para ~/.claude y ~/.claude.json).
    pub home: PathBuf,
    /// Carpeta de `[proyecto]` del toml: sesión inicial y valor por defecto de "nuevo proyecto".
    pub carpeta_defecto: PathBuf,
    pub sesiones: Mutex<Vec<Arc<Sesion>>>,
    /// Conversaciones, eventos y uso (memoria/lince.db).
    pub db: Arc<db::Db>,
    /// Serializa las ediciones de lince.toml.
    pub cfg_lock: tokio::sync::Mutex<()>,
    pub mcp: Mutex<McpEstado>,
    /// Preferencias de memoria/config.json (validadas).
    pub prefs: Mutex<prefs::Prefs>,
    pub rsvp: rsvp::RsvpEstado,
    /// Último diagnóstico de las CLIs (¿existe el ejecutable?, versión).
    pub diag: Mutex<Vec<robustez::Diag>>,
    pub sistema: sistema::SistemaEstado,
    /// Cuentas de Claude Code (memoria/cuentas.json).
    pub cuentas: cuentas::Cuentas,
    /// Último saldo conocido de cada cuenta de IA.
    pub saldos: saldos::SaldosEstado,
    /// Acceso móvil: dispositivos emparejados y estado de Tailscale.
    pub remoto: Arc<remoto::Remoto>,
    /// Conexiones SSE abiertas (respaldo para cerrar Lince cuando se cierra la ventana).
    pub clientes: AtomicUsize,
    /// Índice de la constelación de memoria (v19): los `.md` de la bóveda, en RAM.
    pub constelacion: constelacion::Estado,
    /// Sistemas hijos (v23).
    pub sistemas: sistemas_run::Registro,
}

impl Estado {
    /// La configuración vigente: la del arranque o la última que se guardó o aplicó desde Lince. No toca el disco.
    pub fn config_fresca(&self) -> Config {
        self.viva.actual()
    }

    /// Carpetas que nunca se comparten con un agente: la del orquestador y la de datos de Lince.
    pub fn protegidas(&self) -> Vec<PathBuf> {
        let datos = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Lince"));
        std::iter::once(self.orq.clone()).chain(datos).collect()
    }

    /// Índices git temporales de los checkpoints (fuera de las carpetas de trabajo).
    pub fn temporales(&self) -> PathBuf {
        self.orq.join("memoria").join("tmp")
    }

    pub fn prefs(&self) -> prefs::Prefs {
        self.prefs.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Valida, guarda en memoria/config.json y reemplaza las preferencias.
    pub async fn guardar_prefs(&self, nuevas: prefs::Prefs) -> Result<(), String> {
        nuevas.validar()?;
        let texto = serde_json::to_string_pretty(&nuevas).map_err(|e| e.to_string())?;
        tokio::fs::write(self.orq.join("memoria").join("config.json"), texto).await.map_err(|e| format!("no se pudo guardar config.json: {e}"))?;
        *self.prefs.lock().unwrap_or_else(PoisonError::into_inner) = nuevas;
        Ok(())
    }

    pub fn lista(&self) -> Vec<Arc<Sesion>> {
        self.sesiones.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn sesion(&self, id: &str) -> Option<Arc<Sesion>> {
        self.lista().into_iter().find(|s| s.id == id)
    }

    /// Un evento que no es de una sesión (cuentas): llega al bus de todas. Solo emitir cuando algo cambia:
    /// ocupa sitio en el historial (acotado) de cada bus.
    pub fn emitir_todas(&self, ev: serde_json::Value) {
        for s in self.lista() {
            s.bus.emitir(ev.clone());
        }
    }

    pub async fn persistir_sesiones(&self) {
        let lista = self.lista();
        lista.iter().for_each(|s| s.guardar_meta());
        if let Err(e) = sesiones::guardar(&self.orq, &lista).await {
            registro(&format!("no se pudo guardar sesiones.json: {e:#}"));
        }
    }
}

pub type Compartido = Arc<Estado>;

// ---------- arranque ----------

fn salir(motivo: &str) -> ! {
    registro(&format!("saliendo: {motivo}"));
    // Antes de morir (y con ello el Job Object mate a los hijos): lo pendiente, al disco.
    db::vaciar_al_salir();
    apimovil::al_salir();
    std::process::exit(0)
}

/// Dónde vive Lince en esta ejecución, ya con lo imprescindible escrito si son los datos del usuario.
fn carpeta_base() -> Result<PathBuf> {
    let actual = std::env::current_dir().context("sin carpeta actual")?;
    let exe = std::env::current_exe().context("sin ruta del programa")?;
    let datos = llaves::dir().context("sin LOCALAPPDATA")?;
    let base = primer_uso::carpeta_base(&actual, &exe, &datos);
    if base == datos {
        primer_uso::sembrar(&base).with_context(|| format!("no se pudo preparar {}", base.display()))?;
    }
    if base != actual {
        std::env::set_current_dir(&base).with_context(|| format!("no se pudo entrar a {}", base.display()))?;
    }
    Ok(base)
}

/// `lince --redactar <archivo>`: deja el archivo sin secretos. Lo usa el script NVIDIA antes de mandar nada.
fn redactar_archivo(ruta: &str) -> Result<()> {
    conocer_entorno();
    let texto = std::fs::read_to_string(ruta).context("no se pudo leer")?;
    std::fs::write(ruta, secretos::redactar(&texto).as_bytes()).context("no se pudo escribir")
}

/// `lince --escanear <carpeta> <permitidos>`: falla si algún archivo de texto trae algo con forma de secreto. `permitidos`
/// tiene el SHA-256 de cada valor inventado que ya se revisó. Nunca imprime el valor.
fn escanear(carpeta: &str, permitidos: &str) -> Result<()> {
    use sha2::{Digest, Sha256};
    conocer_entorno();
    let permitidos = std::fs::read_to_string(permitidos).context("no se pudo leer la lista de permitidos")?;
    let (mut pendientes, mut hallazgos, mut leidos) = (vec![PathBuf::from(carpeta)], 0, 0);
    while let Some(dir) = pendientes.pop() {
        for e in std::fs::read_dir(&dir).with_context(|| format!("no se pudo leer {}", dir.display()))? {
            let ruta = e?.path();
            if ruta.is_dir() {
                if !ruta.file_name().is_some_and(|n| n == ".git" || n == "target") {
                    pendientes.push(ruta);
                }
                continue;
            }
            let Ok(texto) = std::fs::read_to_string(&ruta) else { continue };
            leidos += 1;
            for (desde, fin) in secretos::tramos(&texto) {
                let huella: String = Sha256::digest(&texto.as_bytes()[desde..fin]).iter().map(|b| format!("{b:02x}")).collect();
                if !permitidos.lines().any(|l| l.split_whitespace().next() == Some(huella.as_str())) {
                    let linea = texto[..desde].matches('\n').count() + 1;
                    println!("{huella} {}:{linea} ({} caracteres)", ruta.display(), fin - desde);
                    hallazgos += 1;
                }
            }
        }
    }
    println!("escaneados {leidos} archivos: {hallazgos} hallazgos");
    anyhow::ensure!(hallazgos == 0, "hay texto con forma de secreto");
    Ok(())
}

/// Lo que el escudo debe tapar sea cual sea su forma: las llaves guardadas y las del entorno de este proceso.
fn conocer_entorno() {
    if let Some(dir) = llaves::dir() {
        llaves::conocer_todas(&dir);
    }
    for (nombre, valor) in std::env::vars_os() {
        if let (Some(n), Some(v)) = (nombre.to_str(), valor.to_str())
            && agente::sensible(n, &[])
            && v.len() >= 12
            && v.bytes().any(|b| b.is_ascii_digit())
        {
            secretos::conocer(v);
        }
    }
}

fn main() -> Result<()> {
    ARRANQUE.get_or_init(Instant::now);
    let mut argumentos = std::env::args().skip(1);
    match argumentos.next().as_deref() {
        Some("--redactar") => return redactar_archivo(&argumentos.next().context("falta el archivo")?),
        Some("--como") => return como_usuario::correr(argumentos.collect()),
        Some("--escanear") => return escanear(&argumentos.next().context("falta la carpeta")?, &argumentos.next().context("falta la lista de permitidos")?),
        _ => {}
    }
    conocer_entorno();
    let orq = carpeta_base()?;
    let orq = fs::normalizar(&orq).unwrap_or(orq); // se compara con las carpetas de sesión
    let _ = std::fs::create_dir_all(orq.join("memoria"));
    let _ = LOG.set(orq.join("memoria").join("lince.log"));
    std::panic::set_hook(Box::new(|i| registro(&format!("PANIC: {i}"))));
    let r = arrancar(orq);
    if let Err(e) = &r {
        registro(&format!("ERROR: {e:#}"));
    }
    r
}

/// El servidor ya escuchando, listo para atender.
struct Servidor {
    est: Compartido,
    escucha: tokio::net::TcpListener,
    app: Router,
    url: String,
}

impl Servidor {
    async fn atender(escucha: tokio::net::TcpListener, app: Router) -> Result<()> {
        axum::serve(escucha, app).await.context("el servidor se detuvo")
    }
}

/// tokio corre en sus propios hilos y el principal queda libre para la ventana (tao lo exige).
fn arrancar(orq: PathBuf) -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let sin_ventana = cfg!(not(windows)) || args.iter().any(|a| a == "--sin-ventana");
    let ruta = args.iter().find(|a| !a.starts_with("--")).map(PathBuf::from).unwrap_or_else(|| orq.join("lince.toml"));
    let rt = tokio::runtime::Runtime::new().context("no se pudo iniciar tokio")?;
    let Some(s) = rt.block_on(preparar(orq, ruta, sin_ventana))? else { return Ok(()) };
    #[cfg(windows)]
    if !sin_ventana {
        return con_ventana(rt, s);
    }
    // Al parar el contenedor llega SIGTERM: sin esto se perdía lo que aún no estaba en el disco.
    #[cfg(unix)]
    rt.spawn(async {
        if let Ok(mut fin) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            fin.recv().await;
            salir("el sistema pidió cerrar");
        }
    });
    rt.block_on(Servidor::atender(s.escucha, s.app))
}

#[cfg(windows)]
fn con_ventana(rt: tokio::runtime::Runtime, s: Servidor) -> Result<()> {
    match principal::crear(&s.est, &s.url) {
        Ok(ventana) => {
            let (escucha, app) = (s.escucha, s.app);
            rt.spawn(async move {
                if let Err(e) = Servidor::atender(escucha, app).await {
                    registro(&format!("ERROR: {e:#}"));
                }
                principal::enviar(principal::Orden::Salir);
            });
            ventana.correr(rt, s.est)
        }
        Err(e) => {
            registro(&format!("sin ventana propia ({e:#}): uso Edge en modo app"));
            rt.block_on(async {
                vigilar_ventana(&s.est, &s.url, &s.est.orq.join("memoria").join("edge-perfil"));
                Servidor::atender(s.escucha, s.app).await
            })
        }
    }
}

/// Otra instancia: se le pide a la que ya corre que traiga su ventana. `false` si no tiene ventana propia.
async fn enfocar_la_otra(url: &str) -> bool {
    // Windows solo deja pasar al frente a quien el proceso en primer plano (este) autoriza.
    #[cfg(windows)]
    // SAFETY: llamada sin punteros; u32::MAX es ASFW_ANY.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX);
    }
    let Ok(cliente) = reqwest::Client::builder().timeout(Duration::from_secs(3)).build() else { return false };
    cliente.post(format!("{url}/api/ventana/enfocar")).send().await.is_ok_and(|r| r.status().is_success())
}

/// Carga todo y abre el puerto. `None` si ya había un Lince corriendo y solo había que mostrarlo.
async fn preparar(orq: PathBuf, ruta: PathBuf, sin_ventana: bool) -> Result<Option<Servidor>> {
    let viva = cfgviva::ConfigViva::cargar(ruta)?;
    let cfg = viva.actual();
    let carpeta_defecto = match &cfg.proyecto.carpeta {
        Some(c) => PathBuf::from(c),
        // Instalado no hay «carpeta padre» que valga: Documentos\Lince (el asistente deja cambiarla).
        None if llaves::dir().is_some_and(|d| fs::normalizar(&d).unwrap_or(d) == orq) => {
            let c = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Documents").join("Lince");
            let _ = std::fs::create_dir_all(&c);
            c
        }
        None => orq.parent().map(PathBuf::from).unwrap_or_else(|| orq.clone()),
    };
    let carpeta_defecto = fs::normalizar(&carpeta_defecto).filter(|p| p.is_dir()).with_context(|| format!("la carpeta del proyecto no existe: {}", carpeta_defecto.display()))?;
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default();
    let puerto = cfg.servidor.puerto;
    let url = format!("http://127.0.0.1:{puerto}");

    // Instancia única: si el puerto ya es de otro Lince, solo se abre la ventana.
    let escucha = match tokio::net::TcpListener::bind(("127.0.0.1", puerto)).await {
        Ok(l) => l,
        Err(e) if !sin_ventana && e.kind() == std::io::ErrorKind::AddrInUse => {
            if !enfocar_la_otra(&url).await {
                registro("ya hay un Lince corriendo: abro solo la ventana");
                ventana::abrir(&url, &orq.join("memoria").join("edge-perfil"));
            }
            return Ok(None);
        }
        Err(e) => return Err(e).with_context(|| format!("no se pudo abrir 127.0.0.1:{puerto} (¿ya hay un Lince corriendo?)")),
    };

    if let Err(e) = ventana::matar_hijos_al_salir() {
        registro(&format!("aviso: no se pudo crear el Job Object ({e:#}); los hijos podrían sobrevivir"));
    }

    let prefs_iniciales = prefs::Prefs::cargar(&orq.join("memoria").join("config.json"));
    // Las credenciales viven fuera del árbol de trabajo de los agentes.
    let datos = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Lince")).unwrap_or_else(|| orq.join("memoria"));
    let raiz = aislamiento::migrar_cuentas(&orq.join("memoria").join("cuentas"), &datos.join("cuentas"));
    if let Err(e) = aislamiento::generar_aislado(&orq, &datos) {
        // Falla cerrada: sin el archivo, `claude --settings` no arranca.
        registro(&format!("ERROR: no se pudo generar el aislamiento de Claude ({e:#}): los agentes Claude no podrán arrancar"));
        let _ = std::fs::remove_file(aislamiento::ruta_aislada(&orq));
    }
    if let Err(e) = aislamiento::generar_agy_director(&orq) {
        registro(&format!("aviso: no se pudo generar el aislamiento de agy ({e:#})"));
    }
    let cuentas = cuentas::Cuentas::cargar_en(&orq, raiz);
    let db = db::Db::abrir(&orq.join("memoria").join("lince.db"))?;
    db::recordar_para_salir(&db);
    gasto::migrar_historico(&db, &orq, &cuentas.datos());
    historial::purgar_borradas(&db); // el «deshacer» de un borrado dura hasta cerrar Lince
    // Las carpetas de las cuentas guardan credenciales: ninguna ruta HTTP puede listarlas ni leerlas.
    let _ = std::fs::create_dir_all(&cuentas.raiz);
    fs::proteger(&cuentas.raiz);
    let mut lista = sesiones::cargar(&orq).await;
    if lista.is_empty() {
        lista.push(Sesion::nueva(&orq, sesiones::id_nuevo(), sesiones::nombre_de(&carpeta_defecto), carpeta_defecto.clone(), Default::default()));
    }
    for s in &lista {
        s.memoria.iniciar().await?;
        for c in cuentas.datos().cuentas {
            let falta = !s.director.lock().unwrap_or_else(PoisonError::into_inner).contains_key(&c.id);
            if falta && let Some(sid) = s.memoria.leer_sesion(&c.id).await {
                s.director.lock().unwrap_or_else(PoisonError::into_inner).insert(c.id, sid);
            }
        }
        s.migrar_ultima_cuenta(); // también para la sesión leída del `sesion.txt` de antes
        s.conectar(&db);
        conversaciones::reponer(s); // antes del reposo: lo huérfano se cierra como interrumpido, no como cancelado
        s.reposo(&cfg);
    }
    let est: Compartido = Arc::new(Estado {
        cfg,
        viva,
        orq,
        home,
        carpeta_defecto,
        sesiones: Mutex::new(lista),
        db,
        cfg_lock: tokio::sync::Mutex::new(()),
        mcp: Mutex::default(),
        prefs: Mutex::new(prefs_iniciales),
        rsvp: rsvp::RsvpEstado::nuevo(),
        diag: Mutex::default(),
        sistema: sistema::SistemaEstado::nuevo(),
        cuentas,
        saldos: saldos::SaldosEstado::default(),
        remoto: Arc::new(remoto::Remoto::cargar(datos.join("dispositivos.json"), tailscale::Cli::localizar())),
        clientes: AtomicUsize::new(0),
        constelacion: constelacion::Estado::default(),
        sistemas: sistemas_run::Registro::default(),
    });
    est.sistemas.cargar(&est.orq);
    sistemas_run::iniciar_programados(est.clone());
    est.persistir_sesiones().await;
    api::refrescar_mcp(&est);
    let e = est.clone();
    tokio::spawn(async move { apicfg::diagnosticar_todos(&e).await });
    rsvp::iniciar(est.clone());
    sistema::iniciar(est.clone());
    apicuentas::vigilar_reinicios(est.clone());
    saldos::iniciar(est.clone());
    apimovil::iniciar(est.clone());
    constelacion::iniciar(est.clone());

    let app = Router::new()
        .route("/", get(api::indice))
        .route("/lince.css", get(api::css))
        .route("/lince.js", get(api::js))
        .route("/md.js", get(api::md_js))
        .route("/notas-chat.js", get(api::notas_chat_js))
        .route("/duelo.js", get(api::duelo_js))
        .route("/agentes.js", get(api::agentes_js))
        .route("/hijos.js", get(api::hijos_js))
        .route("/actividad.js", get(api::actividad_js))
        .route("/sesiones3d.js", get(api::sesiones3d_js))
        .route("/monitor.js", get(api::monitor_js))
        .route("/hub.js", get(api::hub_js))
        .route("/editor.js", get(api::editor_js))
        .route("/ide.js", get(api::ide_js))
        .route("/cuotas.js", get(api::cuotas_js))
        .route("/motas3d.js", get(api::motas3d_js))
        .route("/asteroides.js", get(api::asteroides_js))
        .route("/sonda.js", get(api::sonda_js))
        .route("/planetas3d.js", get(api::planetas3d_js))
        .route("/visuales.js", get(api::visuales_js))
        .route("/sistema-solar.js", get(api::sistema_solar_js))
        .route("/lanzamiento.js", get(api::lanzamiento_js))
        .route("/constelacion3d.js", get(api::constelacion_js))
        .route("/historial3d.js", get(api::historial3d_js))
        .route("/impulsos3d.js", get(api::impulsos_js))
        .route("/lista3d.js", get(api::lista3d_js))
        .route("/mcp3d.js", get(api::mcp3d_js))
        .route("/vendor/{*ruta}", get(api::vendor_archivo))
        .route("/api/agentes", get(api::agentes))
        .route("/api/sistemas", get(sistemas_run::listar).post(sistemas_run::crear))
        .route("/api/sistemas/apagar", post(sistemas_run::parar_todos))
        .route("/api/servidor-remoto/abrir", post(tunel::abrir))
        .route("/api/servidor-remoto/sesiones", get(tunel::sesiones))
        .route("/api/servidor-remoto/traer", post(migrar::traer))
        .route("/api/servidor-remoto/llevar", post(migrar::llevar))
        .route("/api/sistemas/{id}", delete(sistemas_run::borrar).put(sistemas_run::editar_http))
        .route("/api/sistemas/importar", post(sistemas_run::importar))
        .route("/api/importables", get(sistemas_run::importables))
        .route("/api/sistemas/{id}/chequeo", get(chequeo::ruta))
        .route("/api/sistemas/{id}/diff", get(sistemas_run::diff))
        .route("/api/sistemas/{id}/entregas", get(sistemas_run::entregas))
        .route("/api/entregas/buscar", get(sistemas_run::buscar))
        .route("/api/sistemas/{id}/plan-revertir", get(sistemas_run::plan_revertir))
        .route("/api/sistemas/{id}/{accion}", post(sistemas_run::accion))
        .route("/api/sesiones", get(api::sesiones_lista).post(api::sesion_crear))
        .route("/api/sesiones/{id}", delete(api::sesion_borrar).patch(api::sesion_renombrar))
        .route("/api/sesiones/{id}/mensaje", post(api::mensaje))
        .route("/api/sesiones/{id}/cancelar", post(api::cancelar))
        .route("/api/sesiones/{id}/cola", post(api::cola_enviar))
        .route("/api/sesiones/{id}/cola/{n}", axum::routing::put(api::cola_editar).delete(api::cola_quitar))
        .route("/api/eventos", get(api::eventos))
        .route("/movil", get(apimovil::pagina))
        .route("/movil/ping", get(apimovil::ping))
        .route("/movil/vista/{permiso}/{*ruta}", get(vista_movil::servir))
        .route("/api/movil/vista/{id}", post(vista_movil::pedir))
        .route("/movil/{archivo}", get(apimovil::archivo))
        .route("/movil/manifest.webmanifest", get(apimovil::manifest))
        .route("/movil/icono-192.png", get(apimovil::icono_192))
        .route("/movil/icono-512.png", get(apimovil::icono_512))
        .route("/movil/emparejar", get(apimovil::emparejar_pagina).post(apimovil::emparejar))
        .route("/.well-known/assetlinks.json", get(apimovil::assetlinks_json))
        .route("/api/movil/estado", get(apimovil::estado))
        .route("/api/movil/yo", get(apimovil::yo).delete(apimovil::desvincularme))
        .route("/api/movil/cerebro/{sector}", get(movil_cerebros::cerebro))
        .route("/api/movil/sistemas", get(movil_sistemas::listar))
        .route("/api/movil/sistemas/{id}", get(movil_sistemas::ficha))
        .route("/api/movil/sistemas/{id}/{accion}", post(movil_sistemas::accion))
        .route("/api/movil/codigo/{id}", get(movil_codigo::listar))
        .route("/api/movil/codigo/{id}/buscar", get(movil_codigo::buscar))
        .route("/api/movil/codigo/{id}/archivo", get(movil_codigo::leer).put(movil_codigo::guardar))
        .route("/api/movil/codigo/{id}/anterior", get(movil_codigo::anterior))
        .route("/api/movil/nota", get(movil_cerebros::nota))
        .route("/api/movil/ajustes", axum::routing::put(apimovil::ajustes))
        .route("/api/movil/diagnostico", post(apimovil::diagnostico))
        .route("/api/movil/vincular", post(apimovil::vincular))
        .route("/api/movil/dispositivos/{id}", delete(apimovil::revocar))
        .route("/api/movil/dispositivos/{id}/editar", axum::routing::put(apimovil::permitir_edicion))
        .route("/api/movil/tailscale/login", post(apimovil::tailscale_login))
        .route("/api/sesiones/{id}/memoria", get(api::memoria))
        .route("/api/sesiones/{id}/memoria/archivo", get(api::memoria_archivo))
        .route("/api/sesiones/{id}/archivos", get(api::archivos).post(api::archivos_op))
        .route("/api/sesiones/{id}/archivo", get(api::archivo))
        .route("/api/sesiones/{id}/cambios", get(api::cambios))
        .route("/api/sesiones/{id}/diff", get(api::diff))
        .route("/api/sesiones/{id}/ide/archivos", get(ide::archivos))
        .route("/api/sesiones/{id}/ide/localizar", get(ide::localizar))
        .route("/api/ide/externo", get(ide::externo))
        .route("/api/estudio", post(api::estudio_abrir))
        .route("/api/sesiones/{id}/ide/buscar", get(ide::buscar))
        .route("/api/sesiones/{id}/ide/version", get(ide::version))
        .route("/api/sesiones/{id}/ide/culpa", get(ide::culpa))
        .route("/api/sesiones/{id}/ide/terminal", get(ide::terminal))
        .route("/api/sesiones/{id}/director-olvidar", post(apicfg::olvidar_director))
        .route("/api/sesiones/{id}/borrador", get(api::borrador_estado).put(api::borrador_fijar))
        .route("/api/sesiones/{id}/duelo", get(duelo::modelos).post(duelo::competir))
        .route("/api/sesiones/{id}/duelo/{duelo}", axum::routing::delete(duelo::descartar))
        .route("/api/sesiones/{id}/duelo/{duelo}/aplicar", post(duelo::aplicar))
        .route("/api/sesiones/{id}/director", axum::routing::put(apicfg::sesion_director))
        .route("/api/director/modelo", axum::routing::put(apicfg::director_modelo))
        .route("/api/historial", get(historial::lista))
        .route("/api/historial/{id}", get(historial::ver).patch(historial::titular).delete(historial::quitar))
        .route("/api/historial/{id}/recuperar", post(historial::recuperar))
        .route("/api/historial/{id}/abrir", post(historial::abrir))
        .route("/api/historial/{id}/exportar", get(historial::exportar))
        .route("/api/sesiones/{id}/anteriores", get(historial::anteriores))
        .route("/api/sesiones/{id}/conversacion", post(historial::nueva))
        .route("/api/sesiones/{id}/reanudar", post(historial::reanudar))
        .route("/api/sesiones/{id}/descartar", post(historial::descartar))
        .route("/api/gasto", get(apiv10::gasto_informe))
        .route("/api/sesiones/{id}/tocados", get(apiv10::tocados))
        .route("/api/sesiones/{id}/memoria/hecho", axum::routing::put(apiv10::memoria_hecho))
        .route("/api/sesiones/{id}/gasto", get(apiv10::gasto_sesion).put(apiv10::presupuesto))
        .route("/api/sesiones/{id}/presupuesto/decidir", post(apiv10::presupuesto_decidir))
        .route("/api/sesiones/{id}/tests", post(apiv10::tests_iniciar))
        .route("/api/sesiones/{id}/tests/cancelar", post(apiv10::tests_cancelar))
        .route("/api/sesiones/{id}/checkpoints", get(apiv10::checkpoints))
        .route("/api/sesiones/{id}/checkpoints/activar", post(apiv10::checkpoints_activar))
        .route("/api/sesiones/{id}/checkpoints/{n}", get(apiv10::checkpoint_plan).post(apiv10::checkpoint_restaurar))
        .route("/api/sesiones/{id}/checkpoints/{n}/diff", get(apiv10::checkpoint_diff))
        .route("/api/llaves", get(apillaves::leer))
        .route("/api/llaves/{nombre}", axum::routing::put(apillaves::guardar).delete(apillaves::borrar))
        .route("/api/llaves/{nombre}/probar", post(apillaves::probar))
        .route("/api/sesiones/{id}/vista", get(api::vista_info).post(api::vista_abrir))
        .route("/api/sesiones/{id}/dev", get(api::dev_estado))
        .route("/api/sesiones/{id}/dev/iniciar", post(api::dev_iniciar))
        .route("/api/sesiones/{id}/dev/detener", post(api::dev_detener))
        .route("/api/sesiones/{id}/dev/reiniciar", post(api::dev_iniciar))
        .route("/api/sesiones/{id}/seleccion", post(api::seleccion))
        .route("/api/sesiones/{id}/tests-comando", axum::routing::put(apiv10::tests_comando))
        .route("/api/sesiones/{id}/constelacion/archivos", get(apiconst::archivos))
        .route("/api/constelacion/archivo", get(apiconst::archivo))
        .route("/api/constelacion/obsidian", post(apiconst::obsidian_abrir))
        .route("/api/constelacion/historial", get(apiconst::historial))
        .route("/api/sesiones/{id}/constelacion/memoria", get(apiconst::memoria))
        .route("/api/constelacion/mcp", get(apiconst::mcp))
        .route("/api/constelacion/notas", get(notas_chat::ruta_buscar))
        .route("/api/constelacion/menciones", get(apinotas::menciones))
        .route("/api/constelacion/enlazar", post(apinotas::enlazar_aplicar))
        .route("/api/constelacion/enlazar/deshacer", post(apinotas::enlazar_deshacer))
        .route("/api/sesiones/{id}/nota", post(apinotas::nota))
        .route("/api/sesiones/{id}/constelacion/graphify", get(apiconst::graphify))
        .route("/api/fs/listar", get(api::fs_listar))
        .route("/api/fs/crear", post(api::fs_crear))
        .route("/rsvp", get(apimisc::pagina_rsvp))
        .route("/config.js", get(apimisc::config_js))
        .route("/api/rsvp/eventos", get(apimisc::rsvp_eventos))
        .route("/api/rsvp/abrir", post(apimisc::rsvp_abrir))
        .route("/api/rsvp/cerrar", post(apimisc::rsvp_cerrar))
        .route("/api/rsvp/{id}", get(apimisc::rsvp_payload))
        .route("/api/sistema/eventos", get(apimisc::sistema_eventos))
        .route("/api/diagnostico", get(apicfg::diagnostico).post(apicfg::diagnostico_nuevo))
        .route("/api/config-externa", get(apicfg::externa).post(apicfg::externa_resolver))
        .route("/api/config", get(apicfg::leer))
        .route("/api/asistente", get(primer_uso::estado).post(primer_uso::listo))
        .route("/asistente.js", get(api::asistente_js))
        .route("/api/config/agentes", post(apicfg::agente_crear))
        .route("/api/config/agentes-orden", axum::routing::put(apicfg::agentes_orden))
        .route("/api/config/agentes/{id}", axum::routing::put(apicfg::agente_actualizar).delete(apicfg::agente_borrar))
        .route("/api/config/agentes/{id}/probar", post(apicfg::agente_probar))
        .route("/api/config/puestos/{id}/modelo", axum::routing::put(apicfg::puesto_modelo))
        .route("/api/config/puestos/{id}/activo", axum::routing::put(apicfg::puesto_activo))
        .route("/api/config/modelos", post(apicfg::modelo_crear))
        .route("/api/config/modelos-agy", get(apicfg::modelos_agy))
        .route("/api/config/modelos/{id}", axum::routing::put(apicfg::modelo_actualizar).delete(apicfg::modelo_borrar))
        .route("/api/config/modelos/{id}/probar", post(apicfg::modelo_probar))
        .route("/api/config/prompts/preview", get(apicfg::prompts_preview))
        .route("/api/config/acciones/limpiar-memoria", post(apicfg::limpiar_memoria))
        .route("/api/config/acciones/abrir", post(apicfg::abrir))
        .route("/api/config/acciones/exportar", get(apicfg::exportar))
        .route("/api/config/acciones/importar", post(apicfg::importar))
        .route("/api/config-reset/{seccion}", post(apicfg::restablecer))
        .route("/api/config/{seccion}", get(apicfg::leer_seccion).put(apicfg::guardar))
        .route("/api/cuentas", get(apicuentas::leer).post(apicuentas::crear))
        .route("/api/cuentas/{id}", axum::routing::put(apicuentas::actualizar).delete(apicuentas::borrar))
        .route("/api/cuentas/{id}/comprobar", post(apicuentas::comprobar))
        .route("/api/cuentas/{id}/iniciar-sesion", post(apicuentas::iniciar_sesion))
        .route("/api/cuentas/{id}/preferir", post(apicuentas::preferir))
        .route("/api/cuentas-orden", axum::routing::put(apicuentas::orden))
        .route("/api/cuentas-politica", axum::routing::put(apicuentas::politica))
        .route("/api/captura", post(api::guardar_captura).layer(axum::extract::DefaultBodyLimit::max(48 * 1024 * 1024))) // PNG del lienzo a 4K
        .route("/api/saldos", get(apisaldos::leer))
        .route("/api/saldos/refrescar", post(apisaldos::refrescar))
        .route("/api/saldos/ajustes", axum::routing::put(apisaldos::ajustes))
        .route("/api/saldos/deepseek", post(apisaldos::crear))
        .route("/api/saldos/deepseek/{id}", axum::routing::put(apisaldos::actualizar).delete(apisaldos::borrar))
        .route("/api/ventana/enfocar", post(apimisc::ventana_enfocar))
        .route("/api/ventana/medida", post(apimisc::ventana_medida))
        .route("/assets/favicon.svg", get(apimisc::favicon_svg))
        .route("/assets/espacio/cielo.webp", get(apimisc::cielo))
        .route("/assets/espacio/cielo-8k.webp", get(apimisc::cielo_8k))
        .route("/assets/favicon-32x32.png", get(apimisc::favicon_png))
        .route("/assets/logo.svg", get(apimisc::logo_svg))
        .route("/favicon.ico", get(apimisc::favicon_ico))
        .route("/api/windows-reduce", get(apicfg::windows_reduce))
        .route("/api/mcp", get(api::mcp_api))
        .route("/api/mcp/refrescar", post(api::mcp_refrescar))
        .route("/api/mcp/asignar", post(api::mcp_asignar))
        .layer(middleware::from_fn_with_state(remoto::Puerta { puerto, remoto: est.remoto.clone() }, remoto::puerta))
        .with_state(est.clone());

    registro(&format!("Lince en {url}  (carpeta por defecto: {})", est.carpeta_defecto.display()));
    Ok(Some(Servidor { est, escucha, app, url }))
}

/// Respaldo sin WebView2: abre Edge en modo app y cierra Lince cuando se cierra: al terminar el proceso de Edge, o (respaldo)
/// cuando pasan 20 s sin ninguna conexión SSE después de haber tenido alguna.
#[cfg(windows)]
fn vigilar_ventana(est: &Compartido, url: &str, perfil: &Path) {
    let hijo = ventana::abrir(url, perfil);
    if let Some(mut h) = hijo {
        tokio::spawn(async move {
            let t = Instant::now();
            let _ = h.wait().await; // un error al esperar equivale a que ya no esté
            if t.elapsed() > Duration::from_secs(3) {
                salir("se cerró la ventana");
            }
            registro("Edge terminó enseguida (probablemente cedió a otra instancia): me apoyo en el respaldo SSE");
        });
    }
    let est = est.clone();
    tokio::spawn(async move {
        let (mut visto, mut vacio) = (false, 0u32);
        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            if est.clientes.load(Ordering::Relaxed) > 0 {
                (visto, vacio) = (true, 0);
            } else if visto {
                vacio += 1;
                if vacio >= 20 {
                    salir("20 s sin ventana conectada");
                }
            }
        }
    });
}
