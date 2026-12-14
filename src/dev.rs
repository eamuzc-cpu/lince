//! Dev server por sesión: autodetección, proceso (dentro del Job Object de Lince) y proxy de la vista previa.
use crate::{
    Compartido,
    agente::{limpiar_ansi, por_lineas, recortar},
    preview::{self, ProxyEstado, ahora_ms},
    sesiones::Sesion,
};
use anyhow::{Context, Result, bail};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    path::Path,
    process::Stdio,
    sync::{Arc, atomic::Ordering},
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    process::Command,
    sync::Notify,
    task::AbortHandle,
};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Deteccion {
    pub comando: Vec<String>,
    pub url: String,
    pub fuente: String,
}

/// Lo que hay corriendo en una sesión (se guarda en `Sesion.dev`).
#[derive(Default)]
pub struct DevSesion {
    pub proxy: Option<(Arc<ProxyEstado>, AbortHandle)>,
    pub parar: Option<Arc<Notify>>,
    pub estado: String,
    pub url: String,
}

// ---------- autodetección (funciones puras) ----------

/// Puerto por defecto según el framework que aparece en el script o en las dependencias.
fn puerto_tipico(texto: &str) -> (u16, &'static str) {
    let t = texto.to_ascii_lowercase();
    for (clave, puerto, nombre) in [("astro", 4321, "astro"), ("vite", 5173, "vite"), ("next", 3000, "next"), ("nuxt", 3000, "nuxt"), ("react-scripts", 3000, "react-scripts"),
        ("webpack", 8080, "webpack"), ("parcel", 1234, "parcel"), ("svelte-kit", 5173, "sveltekit")] {
        if t.contains(clave) {
            return (puerto, nombre);
        }
    }
    (3000, "genérico")
}

/// `--port 4000`, `--port=4000` o `-p 4000` dentro de un script.
fn puerto_en_script(script: &str) -> Option<u16> {
    let pal: Vec<&str> = script.split_whitespace().collect();
    for (i, p) in pal.iter().enumerate() {
        if let Some(v) = p.strip_prefix("--port=") {
            return v.parse().ok();
        }
        if matches!(*p, "--port" | "-p") {
            return pal.get(i + 1).and_then(|v| v.parse().ok());
        }
    }
    None
}

/// Lee un `package.json` y propone (comando, url, fuente). Prefiere el script `dev` y si no `start`.
pub fn detectar_package(json_texto: &str) -> Option<Deteccion> {
    let v: Value = serde_json::from_str(json_texto).ok()?;
    let scripts = v["scripts"].as_object()?;
    let (nombre, script) = ["dev", "start"].iter().find_map(|n| scripts.get(*n).and_then(Value::as_str).map(|s| (*n, s)))?;
    let deps: String = ["dependencies", "devDependencies"].iter().filter_map(|k| v[*k].as_object()).flat_map(|o| o.keys().cloned()).collect::<Vec<_>>().join(" ");
    let (tipico, framework) = puerto_tipico(&format!("{script} {deps}"));
    let puerto = puerto_en_script(script).unwrap_or(tipico);
    let comando = if nombre == "start" { vec!["npm".into(), "start".into()] } else { vec!["npm".into(), "run".into(), "dev".into()] };
    Some(Deteccion { comando, url: format!("http://localhost:{puerto}"), fuente: format!("package.json (script {nombre}, {framework})") })
}

/// `devUrl` (Tauri 2) o `devPath` si es una URL (Tauri 1) de un `tauri.conf.json`.
pub fn url_de_tauri(json_texto: &str) -> Option<String> {
    let v: Value = serde_json::from_str(json_texto).ok()?;
    let b = &v["build"];
    [&b["devUrl"], &b["devPath"], &v["devUrl"]].into_iter().filter_map(Value::as_str).find(|s| s.starts_with("http")).map(str::to_string)
}

/// Busca en un fragmento de log una URL de loopback con puerto y devuelve ese puerto.
pub fn puerto_en_log(linea: &str) -> Option<u16> {
    for pref in ["http://localhost:", "http://127.0.0.1:", "http://[::1]:"] {
        if let Some(i) = linea.find(pref) {
            let dig: String = linea[i + pref.len()..].chars().take_while(char::is_ascii_digit).collect();
            if let Ok(p) = dig.parse::<u16>() {
                return Some(p);
            }
        }
    }
    None
}

#[derive(serde::Deserialize, Default)]
struct ArchivoProyecto {
    #[serde(default)]
    vista_previa: crate::config::VistaPrevia,
}

/// Orden: `<carpeta>/.lince/proyecto.toml` > autodetección > `[vista_previa]` de lince.toml.
pub fn detectar(carpeta: &Path, por_defecto: &crate::config::VistaPrevia) -> Option<Deteccion> {
    let propio = std::fs::read_to_string(carpeta.join(".lince").join("proyecto.toml")).ok().and_then(|t| toml::from_str::<ArchivoProyecto>(&t).ok()).map(|a| a.vista_previa);
    let auto = std::fs::read_to_string(carpeta.join("package.json")).ok().and_then(|t| detectar_package(&t)).map(|mut d| {
        for r in ["src-tauri/tauri.conf.json", "tauri.conf.json"] {
            if let Some(u) = std::fs::read_to_string(carpeta.join(r)).ok().and_then(|t| url_de_tauri(&t)) {
                d.url = u;
                d.fuente = format!("{r} (devUrl) + package.json");
                break;
            }
        }
        d
    });
    let de = |v: &crate::config::VistaPrevia, fuente: &str, base: Option<&Deteccion>| -> Option<Deteccion> {
        let url = v.url.clone().or_else(|| base.map(|b| b.url.clone()))?;
        let comando = if v.comando.is_empty() { base.map(|b| b.comando.clone()).unwrap_or_default() } else { v.comando.clone() };
        Some(Deteccion { comando, url, fuente: fuente.to_string() })
    };
    if let Some(p) = propio.as_ref().filter(|p| p.url.is_some() || !p.comando.is_empty()) {
        return de(p, ".lince/proyecto.toml", auto.as_ref());
    }
    auto.or_else(|| de(por_defecto, "lince.toml [vista_previa]", None))
}

// ---------- proceso ----------

pub(crate) fn matar_arbol(pid: Option<u32>) {
    #[cfg(windows)]
    if let Some(pid) = pid {
        // Mata npm.cmd, node y todo lo que colgó de él (kill_on_drop solo mata al hijo directo).
        let mut c = std::process::Command::new("taskkill");
        c.args(["/PID", &pid.to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
        // Si el proceso ya había terminado, taskkill falla y no hay nada que hacer.
        let _ = c.status();
    }
    // El hijo nace en su propio grupo (`process_group(0)`): el número negativo alcanza a todos los que colgaron de él.
    // Por `sh` porque `kill` como programa no está en todas las imágenes de Linux.
    #[cfg(unix)]
    if let Some(pid) = pid.filter(|p| *p > 1) {
        let _ = std::process::Command::new("sh").args(["-c", &format!("kill -9 -{pid}")]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

fn emitir(ses: &Sesion, estado: &str, url: &str, proxy: Option<&ProxyEstado>, motivo: &str) {
    let proxy_url = proxy.map(|p| format!("http://127.0.0.1:{}", p.puerto));
    let inicio = reqwest::Url::parse(url).map(|u| format!("{}{}", u.path(), u.query().map(|q| format!("?{q}")).unwrap_or_default())).unwrap_or_else(|_| "/".into());
    ses.bus.emitir(json!({"t":"dev","estado":estado,"url":url,"proxy":proxy_url,"inicio":inicio,"motivo":motivo}));
}

async fn responde(cliente: &reqwest::Client, url: &str) -> bool {
    cliente.get(url).timeout(Duration::from_secs(2)).send().await.is_ok()
}

/// Arranca (o reinicia el proceso de) el dev server de la sesión y abre su proxy.
pub async fn iniciar(est: &Compartido, ses: &Arc<Sesion>, comando: Vec<String>, url: &str) -> Result<()> {
    let propios = [est.cfg.servidor.puerto];
    let destino = preview::destino_valido(url, &propios).map_err(anyhow::Error::msg)?;
    let mut dev = ses.dev.lock().await;
    if let Some(p) = dev.parar.take() {
        p.notify_one(); // el proceso anterior (si lo hay) se cierra
    }
    // El proxy sobrevive a los reinicios del proceso: así el puerto (y lo guardado en el iframe) no cambia.
    let proxy = match dev.proxy.clone() {
        Some((p, _)) => {
            *p.destino.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = destino.clone();
            p
        }
        None => {
            let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.context("no se pudo abrir el puerto del proxy")?;
            let puerto = listener.local_addr()?.port();
            let p = Arc::new(ProxyEstado::nuevo(puerto, destino.clone(), format!("http://127.0.0.1:{}", est.cfg.servidor.puerto))?);
            let app = preview::router(p.clone());
            let h = tokio::spawn(async move {
                if let Err(e) = axum::serve(listener, app).await {
                    crate::registro(&format!("proxy de vista previa: {e}"));
                }
            });
            dev.proxy = Some((p.clone(), h.abort_handle()));
            p
        }
    };
    let url_txt = destino.to_string();
    dev.url = url_txt.clone();
    dev.estado = "arrancando".into();
    emitir(ses, "arrancando", &url_txt, Some(&proxy), if comando.is_empty() { "sin comando: esperando a que responda el servidor" } else { "" });

    let parar = Arc::new(Notify::new());
    dev.parar = Some(parar.clone());
    drop(dev);

    let mut hijo = if comando.is_empty() {
        None
    } else {
        let mut cmd = Command::new(crate::robustez::resolver_programa(&comando[0]));
        cmd.args(&comando[1..]).current_dir(&ses.carpeta).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        crate::agente::sin_llaves(&mut cmd);
        #[cfg(unix)]
        cmd.process_group(0);
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        match cmd.spawn() {
            Ok(h) => Some(h),
            Err(e) => {
                let motivo = format!("no se pudo lanzar '{}': {e}", comando.join(" "));
                ses.log("dev", &motivo);
                ses.dev.lock().await.estado = "caido".into();
                emitir(ses, "caido", &url_txt, Some(&proxy), &motivo);
                bail!(motivo);
            }
        }
    };
    let pid = hijo.as_ref().and_then(|h| h.id());
    let registro_pid = crate::sistema::registrar(pid, &ses.id, "dev");
    let (ses2, est2, proxy2, parar2) = (ses.clone(), est.clone(), proxy.clone(), parar.clone());
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<u16>();
    if let Some(h) = hijo.as_mut() {
        if let Some(o) = h.stdout.take() {
            leer_lineas(o, ses.clone(), tx.clone());
        }
        if let Some(e) = h.stderr.take() {
            leer_lineas(e, ses.clone(), tx.clone());
        }
    }
    drop(tx);
    tokio::spawn(async move {
        let _registro_pid = registro_pid; // el PID se des-registra cuando el supervisor termina
        let _ = &est2;
        let cliente = reqwest::Client::builder().no_proxy().build().unwrap_or_default();
        let mut listo = false;
        let mut fallos = 0u32;
        let inicio = std::time::Instant::now();
        let mut espera = tokio::time::interval(Duration::from_millis(500));
        let hay_proceso = hijo.is_some();
        let mut ya_adoptado = false;
        loop {
            tokio::select! {
                _ = parar2.notified() => { matar_arbol(pid); if let Some(h) = hijo.as_mut() { let _ = h.kill().await; } break; }
                st = async { match hijo.as_mut() { Some(h) => h.wait().await.ok(), None => std::future::pending().await } } => {
                    let motivo = format!("el proceso terminó ({})", st.map(|s| s.to_string()).unwrap_or_default());
                    ses2.log("dev", &motivo);
                    ses2.dev.lock().await.estado = "caido".into();
                    emitir(&ses2, "caido", proxy2.destino().as_ref(), Some(&proxy2), &motivo);
                    break;
                }
                Some(puerto) = rx.recv(), if !ya_adoptado && !listo => {
                    // El dev server avisó en su log por qué puerto escucha (p. ej. 5173 estaba ocupado y usó 5174).
                    let actual = proxy2.destino();
                    if actual.port_or_known_default() != Some(puerto) && preview::destino_valido(&format!("http://localhost:{puerto}"), &[est2.cfg.servidor.puerto]).is_ok() {
                        let mut nuevo = actual.clone();
                        let _ = nuevo.set_port(Some(puerto));
                        *proxy2.destino.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = nuevo.clone();
                        ses2.log("dev", &format!("usando el puerto que anunció el dev server: {puerto}"));
                    }
                    ya_adoptado = true;
                }
                _ = espera.tick() => {
                    let url_actual = proxy2.destino().to_string();
                    // Con proceso propio se espera a que su log anuncie el puerto (hasta 10 s): si no, un servidor AJENO
                    // que ya ocupa el puerto típico se daría por "listo" antes de que el nuestro elija otro.
                    if hay_proceso && !listo && !ya_adoptado && inicio.elapsed() < Duration::from_secs(10) {
                        continue;
                    }
                    let ok = responde(&cliente, &url_actual).await;
                    if ok && !listo {
                        listo = true; fallos = 0;
                        ses2.dev.lock().await.estado = "listo".into();
                        emitir(&ses2, "listo", &url_actual, Some(&proxy2), "");
                    } else if !listo && inicio.elapsed() > Duration::from_secs(120) {
                        let m = "el servidor no respondió en 120 s".to_string();
                        ses2.dev.lock().await.estado = "caido".into();
                        emitir(&ses2, "caido", &url_actual, Some(&proxy2), &m);
                        break;
                    } else if !hay_proceso && listo {
                        // Servidor externo: se vigila y se avisa de las caídas y recuperaciones.
                        if ok { if fallos >= 3 { ses2.dev.lock().await.estado = "listo".into(); emitir(&ses2, "listo", &url_actual, Some(&proxy2), ""); } fallos = 0; }
                        else { fallos += 1; if fallos == 3 { ses2.dev.lock().await.estado = "caido".into(); emitir(&ses2, "caido", &url_actual, Some(&proxy2), "el servidor dejó de responder"); } }
                    }
                    if listo && hay_proceso { espera = tokio::time::interval(Duration::from_secs(3600)); }
                }
            }
        }
    });
    Ok(())
}

fn leer_lineas<R: AsyncReadExt + Unpin + Send + 'static>(r: R, ses: Arc<Sesion>, tx: tokio::sync::mpsc::UnboundedSender<u16>) {
    tokio::spawn(por_lineas(r, move |linea| {
        let l = limpiar_ansi(&linea);
        if l.trim().is_empty() {
            return;
        }
        if let Some(p) = puerto_en_log(&l) {
            let _ = tx.send(p); // sin receptor ya no hace falta
        }
        ses.log("dev", &recortar(&l, 500));
    }));
}

/// Detiene el proceso y cierra el proxy.
pub async fn detener(ses: &Arc<Sesion>) {
    let mut dev = ses.dev.lock().await;
    if let Some(p) = dev.parar.take() {
        p.notify_one();
    }
    let url = dev.url.clone();
    if let Some((_, h)) = dev.proxy.take() {
        h.abort();
    }
    dev.estado = "detenido".into();
    drop(dev);
    ses.bus.emitir(json!({"t":"dev","estado":"detenido","url":url,"proxy":null,"inicio":"/","motivo":""}));
}

/// Tras terminar un agente que escribe: si el dev server no mandó nada por HMR en 2 s, se pide recargar el iframe.
pub fn tras_edicion(est: Compartido, ses: Arc<Sesion>) {
    if !est.prefs().vista_previa.recarga_auto {
        return;
    }
    tokio::spawn(async move {
        let fin = ahora_ms();
        tokio::time::sleep(Duration::from_secs(2)).await;
        let proxy = { ses.dev.lock().await.proxy.as_ref().map(|(p, _)| p.clone()) };
        if let Some(p) = proxy
            && p.ws_ts.load(Ordering::Relaxed) < fin {
                ses.bus.emitir(json!({"t":"dev_recargar"}));
            }
    });
}

/// Mata el árbol del proceso si se suelta armado (tarea abortada): `kill_on_drop` solo mata al hijo directo.
pub(crate) struct Arbol(pub Option<u32>);
impl Drop for Arbol {
    fn drop(&mut self) {
        matar_arbol(self.0.take());
    }
}

#[cfg(test)]
#[path = "dev_tests.rs"]
mod tests;
