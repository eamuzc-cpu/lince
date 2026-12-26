//! Acceso móvil: dispositivos emparejados (solo se guarda el SHA-256 del token) y la puerta que separa lo local de lo
//! que llega por `tailscale serve`.
use crate::tailscale::{Cli, Diagnostico};
use axum::{
    extract::{MatchedPath, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{Html, IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

const VIGENCIA_CODIGO: Duration = Duration::from_secs(120);
pub const COOKIE: &str = "lince_disp";
/// Un token que no se usa en 90 días deja de valer (cada uso lo renueva); la cookie dura lo mismo.
pub const CADUCA_S: u64 = 90 * 24 * 3600;
/// Emparejar: tras 5 códigos malos en un minuto no se prueba otro hasta que pase la ventana.
const MAX_FALLOS: u32 = 5;
const VENTANA_FALLOS: Duration = Duration::from_secs(60);

/// La cookie del dispositivo: `HttpOnly; Secure; SameSite=Strict`, con la misma vida que el token.
pub fn cookie_de(token: &str) -> String {
    format!("{COOKIE}={token}; Path=/; Max-Age={CADUCA_S}; HttpOnly; Secure; SameSite=Strict")
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Dispositivo {
    pub id: String,
    pub nombre: String,
    pub modelo: String,
    /// SHA-256 del token, en hexadecimal. El token no se guarda en ninguna parte del PC.
    pub hash: String,
    pub creado: u64,
    pub visto: u64,
    /// «Editar código desde este teléfono»: apagado de fábrica (y en un archivo antiguo, que no trae la clave). Solo se enciende en el PC.
    #[serde(default)]
    pub editar: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Datos {
    pub activo: bool,
    pub quitar_serve_al_cerrar: bool,
    pub dispositivos: Vec<Dispositivo>,
    /// «Permitir leer notas desde el teléfono» viene encendido: se guarda al revés para que un archivo sin la clave lo permita.
    pub bloquear_notas: bool,
}

/// Quién hace la petición, cuando viene de fuera y trae un token válido.
#[derive(Debug, Clone)]
pub struct ClienteRemoto(pub String);

pub struct Remoto {
    ruta: PathBuf,
    datos: Mutex<Datos>,
    codigo: Mutex<Option<(String, Instant)>>,
    /// Inicio de la ventana y cuántos códigos malos van en ella.
    fallos: Mutex<(Option<Instant>, u32)>,
    pub diag: Mutex<Diagnostico>,
    pub cli: Cli,
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// `n` bytes del generador criptográfico de Windows, en hexadecimal.
pub fn aleatorio(n: usize) -> Result<String, String> {
    let mut b = vec![0u8; n];
    #[cfg(windows)]
    {
        use windows_sys::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
        let largo = u32::try_from(n).map_err(|e| e.to_string())?;
        // SAFETY: el búfer es nuestro y mide `largo`; sin algoritmo, con la marca del generador del sistema.
        let r = unsafe { BCryptGenRandom(std::ptr::null_mut(), b.as_mut_ptr(), largo, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
        if r != 0 {
            return Err(format!("sin generador aleatorio ({r:#x})"));
        }
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(|e| e.to_string())?;
    }
    Ok(hex(&b))
}

pub fn huella(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn limpio(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(60).collect::<String>().trim().to_string()
}

/// Compara dos textos sin cortar en el primer byte distinto: el tiempo no dice cuánto se acertó.
fn igual_en_tiempo_constante(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut distinto = 0u8;
    for (x, y) in a.iter().zip(b) {
        distinto |= x ^ y;
    }
    distinto == 0
}

impl Remoto {
    pub fn cargar(ruta: PathBuf, cli: Cli) -> Self {
        let datos = match std::fs::read_to_string(&ruta) {
            Ok(t) => serde_json::from_str(&t).unwrap_or_else(|e| {
                // Falla cerrada (sin acceso móvil), pero sin perder el archivo.
                crate::registro(&format!("dispositivos.json ilegible ({e}): lo aparto y el acceso móvil queda desactivado"));
                let _ = std::fs::rename(&ruta, ruta.with_extension("json.roto"));
                Datos::default()
            }),
            Err(_) => Datos::default(), // aún no existe
        };
        Self { ruta, datos: Mutex::new(datos), codigo: Mutex::default(), fallos: Mutex::default(), diag: Mutex::default(), cli }
    }

    pub fn datos(&self) -> Datos {
        self.datos.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn activo(&self) -> bool {
        self.datos.lock().unwrap_or_else(PoisonError::into_inner).activo
    }

    /// Nombre MagicDNS de este PC (vacío si aún no se sabe).
    pub fn dns(&self) -> String {
        self.diag.lock().unwrap_or_else(PoisonError::into_inner).dns.clone()
    }

    /// Cambia y guarda con el candado tomado. Si no se puede guardar, no cambia nada.
    fn cambiar<T>(&self, f: impl FnOnce(&mut Datos) -> T) -> Result<T, String> {
        let mut d = self.datos.lock().unwrap_or_else(PoisonError::into_inner);
        let mut nuevo = d.clone();
        let r = f(&mut nuevo);
        let texto = serde_json::to_string_pretty(&nuevo).map_err(|e| e.to_string())?;
        if let Some(p) = self.ruta.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let tmp = self.ruta.with_extension("json.tmp");
        std::fs::write(&tmp, texto).and_then(|()| std::fs::rename(&tmp, &self.ruta)).map_err(|e| format!("no se pudo guardar dispositivos.json: {e}"))?;
        *d = nuevo;
        Ok(r)
    }

    pub fn ajustar(&self, activo: bool, quitar_serve_al_cerrar: bool) -> Result<(), String> {
        if !activo {
            *self.codigo.lock().unwrap_or_else(PoisonError::into_inner) = None;
        }
        self.cambiar(|d| (d.activo, d.quitar_serve_al_cerrar) = (activo, quitar_serve_al_cerrar))
    }

    pub fn leer_notas(&self) -> bool {
        !self.datos.lock().unwrap_or_else(PoisonError::into_inner).bloquear_notas
    }

    pub fn permitir_notas(&self, permitir: bool) -> Result<(), String> {
        self.cambiar(|d| d.bloquear_notas = !permitir)
    }

    /// Código de emparejamiento: uno a la vez, de un solo uso.
    pub fn nuevo_codigo(&self) -> Result<String, String> {
        self.codigo_que_dura(VIGENCIA_CODIGO)
    }

    pub fn codigo_que_dura(&self, vigencia: Duration) -> Result<String, String> {
        let c = aleatorio(16)?;
        *self.codigo.lock().unwrap_or_else(PoisonError::into_inner) = Some((c.clone(), Instant::now() + vigencia));
        Ok(c)
    }

    /// ¿Se gastaron los intentos de emparejar de este minuto? (Todos los intentos vienen de la tailnet: la cuenta es global.)
    pub fn bloqueado(&self) -> bool {
        let f = self.fallos.lock().unwrap_or_else(PoisonError::into_inner);
        f.1 >= MAX_FALLOS && f.0.is_some_and(|t| t.elapsed() < VENTANA_FALLOS)
    }

    fn anotar_fallo(&self) {
        let mut f = self.fallos.lock().unwrap_or_else(PoisonError::into_inner);
        if f.0.is_none_or(|t| t.elapsed() >= VENTANA_FALLOS) {
            *f = (Some(Instant::now()), 0);
        }
        f.1 += 1;
    }

    /// Cambia un código vigente por un token nuevo. `None`: código equivocado, usado o vencido.
    pub fn canjear(&self, codigo: &str, nombre: &str, modelo: &str) -> Option<String> {
        if self.bloqueado() {
            return None;
        }
        {
            let mut c = self.codigo.lock().unwrap_or_else(PoisonError::into_inner);
            let sirve = c.as_ref().is_some_and(|(v, hasta)| igual_en_tiempo_constante(v, codigo) && Instant::now() < *hasta);
            if !sirve {
                drop(c);
                self.anotar_fallo();
                return None;
            }
            *c = None;
        }
        *self.fallos.lock().unwrap_or_else(PoisonError::into_inner) = (None, 0);
        let (token, id) = (aleatorio(32).ok()?, aleatorio(6).ok()?);
        let ahora = crate::memoria::unix_secs();
        let nombre = Some(limpio(nombre)).filter(|n| !n.is_empty()).unwrap_or_else(|| "Teléfono".into());
        let d = Dispositivo { id, nombre, modelo: limpio(modelo), hash: huella(&token), creado: ahora, visto: ahora, editar: false };
        match self.cambiar(|x| x.dispositivos.push(d)) {
            Ok(()) => Some(token),
            Err(e) => {
                crate::registro(&e);
                None
            }
        }
    }

    /// El id del dispositivo dueño del token.
    pub fn valido(&self, token: &str) -> Option<String> {
        let h = huella(token);
        let (id, visto) = self.datos.lock().unwrap_or_else(PoisonError::into_inner).dispositivos.iter().find(|d| d.hash == h).map(|d| (d.id.clone(), d.visto))?;
        let ahora = crate::memoria::unix_secs();
        if ahora.saturating_sub(visto) > CADUCA_S {
            return None; // sin usar en 90 días: hay que volver a vincular
        }
        if ahora.saturating_sub(visto) > 60
            && let Err(e) = self.cambiar(|x| x.dispositivos.iter_mut().filter(|d| d.id == id).for_each(|d| d.visto = ahora))
        {
            crate::registro(&e);
        }
        Some(id)
    }

    /// Sigue emparejado y con el acceso encendido (los flujos abiertos se cortan cuando deja de ser así).
    pub fn vigente(&self, id: &str) -> bool {
        let d = self.datos.lock().unwrap_or_else(PoisonError::into_inner);
        d.activo && d.dispositivos.iter().any(|x| x.id == id)
    }

    pub fn puede_editar(&self, id: &str) -> bool {
        self.datos.lock().unwrap_or_else(PoisonError::into_inner).dispositivos.iter().any(|d| d.id == id && d.editar)
    }

    pub fn permitir_edicion(&self, id: &str, permitir: bool) -> Result<bool, String> {
        self.cambiar(|d| d.dispositivos.iter_mut().find(|x| x.id == id).map(|x| x.editar = permitir).is_some())
    }

    pub fn revocar(&self, id: &str) -> Result<bool, String> {
        self.cambiar(|d| {
            let antes = d.dispositivos.len();
            d.dispositivos.retain(|x| x.id != id);
            d.dispositivos.len() != antes
        })
    }
}

// ---------- la puerta ----------

#[derive(Clone)]
pub struct Puerta {
    pub puerto: u16,
    pub remoto: Arc<Remoto>,
}

fn cabecera<'a>(h: &'a HeaderMap, n: &str) -> &'a str {
    h.get(n).and_then(|v| v.to_str().ok()).unwrap_or("")
}

/// Puerto del túnel SSH desde el PC (`LINCE_PUERTO_TUNEL`, solo en el servidor): llega por loopback y vale como local.
fn puerto_tunel() -> Option<u16> {
    static P: std::sync::OnceLock<Option<u16>> = std::sync::OnceLock::new();
    *P.get_or_init(|| std::env::var("LINCE_PUERTO_TUNEL").ok().and_then(|v| v.parse().ok()))
}

/// `127.0.0.1` o `localhost` con el puerto de Lince o con el del túnel.
pub fn es_loopback_con(host: &str, puerto: u16, tunel: Option<u16>) -> bool {
    [Some(puerto), tunel].into_iter().flatten().any(|p| host == format!("127.0.0.1:{p}") || host == format!("localhost:{p}"))
}

fn es_loopback(host: &str, puerto: u16) -> bool {
    es_loopback_con(host, puerto, puerto_tunel())
}

/// El Origin de la propia UI (también la que llega por el túnel).
pub fn origen_local(origen: &str, puerto: u16) -> bool {
    origen.strip_prefix("http://").is_some_and(|h| es_loopback(h, puerto))
}

/// Remota si la trae un proxy (`tailscale serve` pone `X-Forwarded-*` siempre e identidad salvo en equipos con
/// etiquetas) o si el Host no es loopback. Falsificar estas cabeceras desde el PC solo la vuelve más estricta.
pub fn es_remota(h: &HeaderMap, puerto: u16) -> bool {
    ["tailscale-user-login", "x-forwarded-for", "x-forwarded-host", "x-forwarded-proto"].iter().any(|n| h.contains_key(*n)) || !es_loopback(cabecera(h, "host"), puerto)
}

/// Sin token: solo lo que hace falta para emparejar y para saber si Lince está.
pub fn es_publica(metodo: &Method, patron: &str) -> bool {
    matches!(
        (metodo.as_str(), patron),
        ("GET", "/movil/ping" | "/movil/emparejar" | "/movil/manifest.webmanifest" | "/movil/icono-192.png" | "/movil/icono-512.png" | "/.well-known/assetlinks.json")
            // El visor: su permiso (en la URL) lo da `POST /api/movil/vista/{id}` a un dispositivo vinculado.
            | ("GET", "/movil/vista/{permiso}/{*ruta}") | ("POST", "/movil/emparejar")
    )
}

/// Lo que un dispositivo emparejado puede hacer. Todo lo demás (abrir programas en el PC, editar comandos o
/// configuración, importar, borrar cuentas, cambiar el acceso móvil, arrancar dev servers…) responde 403.
const REMOTAS: &[(&str, &str)] = &[
    ("GET", "/movil"),
    ("GET", "/api/movil/yo"), // el propio dispositivo: verlo y desvincularse
    ("DELETE", "/api/movil/yo"),
    // v21: los cerebros, solo lectura (`movil_cerebros`). Las rutas de constelación del PC siguen fuera.
    ("GET", "/api/movil/cerebro/{sector}"),
    ("GET", "/api/movil/nota"),
    ("GET", "/movil/{archivo}"),
    ("GET", "/md.js"),
    // v2.1: los módulos 3D del escritorio (solo código que dibuja) y el cielo: el teléfono monta la misma escena.
    ("GET", "/sistema-solar.js"),
    ("GET", "/hijos.js"),
    ("GET", "/sonda.js"),
    ("GET", "/lanzamiento.js"),
    ("GET", "/asteroides.js"),
    ("GET", "/motas3d.js"),
    ("GET", "/assets/espacio/cielo.webp"),
    ("GET", "/vendor/{*ruta}"),
    ("GET", "/assets/favicon.svg"),
    ("GET", "/assets/favicon-32x32.png"),
    ("GET", "/assets/logo.svg"),
    ("GET", "/favicon.ico"),
    ("GET", "/api/agentes"),
    ("GET", "/api/sesiones"),
    ("GET", "/api/eventos"),
    ("GET", "/api/sistema/eventos"),
    ("GET", "/api/saldos"),
    ("POST", "/api/saldos/refrescar"),
    ("GET", "/api/cuentas"),
    ("POST", "/api/cuentas/{id}/preferir"),
    ("GET", "/api/gasto"),
    ("GET", "/api/historial"),
    ("GET", "/api/historial/{id}"),
    ("POST", "/api/historial/{id}/abrir"),
    ("GET", "/api/sesiones/{id}/anteriores"),
    ("GET", "/api/sesiones/{id}/gasto"),
    ("GET", "/api/sesiones/{id}/cambios"),
    ("GET", "/api/sesiones/{id}/diff"),
    ("GET", "/api/sesiones/{id}/checkpoints"),
    ("GET", "/api/sesiones/{id}/checkpoints/{n}"),
    ("POST", "/api/sesiones/{id}/checkpoints/{n}"),
    ("GET", "/api/sesiones/{id}/checkpoints/{n}/diff"),
    ("POST", "/api/sesiones/{id}/mensaje"),
    ("POST", "/api/sesiones/{id}/cancelar"),
    ("POST", "/api/sesiones/{id}/cola"),
    ("PUT", "/api/sesiones/{id}/cola/{n}"),
    ("DELETE", "/api/sesiones/{id}/cola/{n}"),
    ("POST", "/api/sesiones/{id}/presupuesto/decidir"),
    ("POST", "/api/sesiones/{id}/tests"),
    ("POST", "/api/sesiones/{id}/tests/cancelar"),
    ("POST", "/api/sesiones/{id}/reanudar"),
    ("POST", "/api/sesiones/{id}/descartar"),
    ("POST", "/api/sesiones/{id}/conversacion"),
    ("PUT", "/api/config/puestos/{id}/activo"), // apagar o encender un agente es seguro
    ("PUT", "/api/director/modelo"),
    ("PUT", "/api/sesiones/{id}/director"),
    // v28: los sistemas, por rutas propias (resumen recortado, y solo estas acciones). `/api/sistemas/{id}/{accion}` sigue fuera:
    // ese patrón es uno solo y abriría «revertir», «archivar» y las ediciones de definición.
    ("GET", "/api/movil/sistemas"),
    ("GET", "/api/movil/sistemas/{id}"),
    ("POST", "/api/movil/sistemas/{id}/{accion}"),
    // v2.3: el código de la sesión. Guardar pide además el permiso del dispositivo (`ESCRIBEN`).
    ("GET", "/api/movil/codigo/{id}"),
    ("GET", "/api/movil/codigo/{id}/buscar"),
    ("GET", "/api/movil/codigo/{id}/archivo"),
    ("GET", "/api/movil/codigo/{id}/anterior"),
    ("PUT", "/api/movil/codigo/{id}/archivo"),
    // v2.2: el visor de páginas (`vista_movil`): solo entrega un permiso de lectura de UN archivo de la sesión y su carpeta.
    ("POST", "/api/movil/vista/{id}"),
];

/// Las que cambian archivos: solo con «Editar código desde este teléfono» encendido para ese dispositivo.
const ESCRIBEN: &[(&str, &str)] = &[("PUT", "/api/movil/codigo/{id}/archivo")];

/// Lo que el teléfono puede pedirle a un sistema. «Revertir», «archivar», borrar y editar su definición se quedan en el PC.
pub const ACCIONES_SISTEMA: [&str; 6] = ["pausar", "reanudar", "apagar", "aprobar", "rechazar", "tarea"];

pub fn accion_sistema_permitida(accion: &str) -> bool {
    ACCIONES_SISTEMA.contains(&accion)
}

#[cfg(test)]
pub fn patrones_remotos(metodo: &str) -> Vec<&'static str> {
    REMOTAS.iter().filter(|(m, _)| *m == metodo).map(|(_, p)| *p).collect()
}

pub fn permitida_remota(metodo: &Method, patron: &str) -> bool {
    REMOTAS.iter().any(|(m, p)| metodo.as_str() == *m && *p == patron)
}

/// `Authorization: Bearer` o la cookie del emparejamiento.
pub fn token_de(h: &HeaderMap) -> Option<&str> {
    if let Some(t) = cabecera(h, "authorization").strip_prefix("Bearer ") {
        return Some(t.trim());
    }
    h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|p| p.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

const SIN_VINCULAR: &str = "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>Lince</title>\
<body style='background:#0b0d0e;color:#eae6df;font:16px system-ui;padding:32px'><h1>Dispositivo sin vincular</h1>\
<p>En el PC abre Lince → Configuración → App móvil → «Vincular dispositivo» y escanea el QR.</p>\
<p id='app' hidden><button id='vincular' style='min-height:48px;padding:0 24px;border:0;border-radius:8px;background:#e59a38;color:#0b0d0e;font:600 16px system-ui'>Escanear el QR con la app</button></p>\
<script>const L=window.Capacitor&&window.Capacitor.Plugins&&window.Capacitor.Plugins.Lince;\
if(L&&L.vincular){document.getElementById('app').hidden=false;document.getElementById('vincular').onclick=()=>L.vincular()}</script>";

fn prohibido(motivo: &'static str) -> Response {
    (StatusCode::FORBIDDEN, motivo).into_response()
}

/// Local: igual que siempre (anti DNS-rebinding y solo la propia UI cambia cosas). Remota: acceso móvil encendido,
/// Host y Origin de la tailnet, token de dispositivo y ruta permitida.
pub async fn puerta(State(p): State<Puerta>, mut req: Request, next: Next) -> Response {
    let h = req.headers();
    let (host, origen) = (cabecera(h, "host").to_ascii_lowercase(), h.get(header::ORIGIN).map(|o| o.to_str().unwrap_or("?").to_ascii_lowercase()));
    let local = es_loopback(&host, p.puerto);
    let cambia = req.method() != Method::GET;
    let mut renovar: Option<String> = None;
    if !es_remota(h, p.puerto) {
        // El JS de la app en la vista previa (otro origen) no puede mandar mensajes ni arrancar procesos.
        if cambia && origen.as_deref().is_some_and(|o| !origen_local(o, p.puerto)) {
            return prohibido("origen no permitido");
        }
    } else {
        if !p.remoto.activo() {
            // 503 y no 403: la app distingue «apagado desde el PC» (reintenta) de «revocado» (401).
            return (StatusCode::SERVICE_UNAVAILABLE, "acceso móvil apagado").into_response();
        }
        let dns = p.remoto.dns();
        let tailnet = !dns.is_empty() && (host == dns || host == format!("{dns}:443"));
        if !local && !tailnet {
            return prohibido("host no permitido");
        }
        if cambia && origen.is_some_and(|o| !(!dns.is_empty() && o == format!("https://{dns}")) && !(local && o == format!("http://{host}"))) {
            return prohibido("origen no permitido");
        }
        let patron = req.extensions().get::<MatchedPath>().map(|m| m.as_str().to_string()).unwrap_or_default();
        if !es_publica(req.method(), &patron) {
            let Some(id) = token_de(req.headers()).and_then(|t| p.remoto.valido(t)) else {
                return if patron == "/movil" { (StatusCode::UNAUTHORIZED, Html(SIN_VINCULAR)).into_response() } else { (StatusCode::UNAUTHORIZED, "falta el token de dispositivo").into_response() };
            };
            if !permitida_remota(req.method(), &patron) {
                return prohibido("no disponible desde el móvil");
            }
            if ESCRIBEN.iter().any(|(m, r)| req.method().as_str() == *m && *r == patron) && !p.remoto.puede_editar(&id) {
                return prohibido("Editar está apagado para este teléfono. Se enciende en el PC: Configuración → App móvil.");
            }
            // Caducidad deslizante: abrir la app renueva la cookie otros 90 días.
            if patron == "/movil" {
                renovar = token_de(req.headers()).map(cookie_de);
            }
            req.extensions_mut().insert(ClienteRemoto(id));
        }
    }
    let mut r = next.run(req).await;
    if let Some(c) = renovar.and_then(|c| HeaderValue::from_str(&c).ok()) {
        r.headers_mut().append(header::SET_COOKIE, c);
    }
    // La UI se edita a menudo y va embebida: que el navegador no la guarde.
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

#[cfg(test)]
#[path = "remoto_tests.rs"]
mod tests;
