//! API de cuentas de Claude Code: agregar, quitar, ordenar, activar, comprobar y política de rotación.
//! Nunca se lee ni se devuelve un archivo de credenciales: solo metadatos y la carpeta que se pasa por `CLAUDE_CONFIG_DIR`.
use crate::{
    Compartido,
    cuentas::{self, Cuenta, Datos, Estado, Fallo, PRINCIPAL, Politica},
    db::Db,
    memoria::{fecha, unix_secs},
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{path::Path as Ruta, process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command};

const MAX_CUENTAS: usize = 8;
const PALETA: [&str; 5] = ["#E59A38", "#4CC9B0", "#8FB8DE", "#B79CF2", "#D9534F"];

fn err(c: StatusCode, m: impl Into<String>) -> Response {
    (c, m.into()).into_response()
}

fn ok(v: Value) -> Response {
    Json(v).into_response()
}

// ---------- vista ----------

fn vista(c: &Cuenta, pos: usize, off: i64, uso: Option<&Value>) -> Value {
    // Un periodo sin llamadas no sale de la consulta: son ceros.
    let periodo = |p: &str| uso.and_then(|u| u.get(p)).cloned().unwrap_or_else(|| json!({"turnos": 0, "tokens_in": 0, "tokens_out": 0}));
    json!({
        "id": c.id, "nombre": c.nombre, "principal": c.carpeta.is_empty(), "email": c.email, "plan": c.plan, "color": c.color,
        "activa": c.activa, "estado": c.estado, "prioridad": pos + 1,
        "agotada_hasta": c.agotada_hasta, "agotada_hora": c.agotada_hasta.map(|h| cuentas::hora_local(h, off)),
        "uso": c.uso, "hoy": periodo("hoy"), "semana": periodo("semana"), "mes": periodo("mes"), "total": periodo("total"),
        "ventana": c.ventana.as_ref().map(|v| json!({"utilizacion": v.utilizacion, "reinicia": v.reinicia, "reinicia_hora": cuentas::hora_local(v.reinicia, off), "turnos_restantes": v.turnos_restantes()})),
        "ultima_vez": c.ultima_vez,
    })
}

fn todo(d: &Datos, db: &Db) -> Value {
    let (ahora, off) = (unix_secs(), cuentas::offset_local_s());
    let uso = crate::gasto::uso_por_cuenta(db, ahora, off);
    json!({
        "politica": d.politica, "horas_reinicio": d.horas_reinicio, "asignacion": d.asignacion,
        "cuentas": d.cuentas.iter().enumerate().map(|(i, c)| vista(c, i, off, uso.get(&c.id))).collect::<Vec<_>>(),
        "simulando": cfg!(debug_assertions) && std::env::var_os("LINCE_SIMULAR_LIMITE").is_some(),
    })
}

pub async fn leer(State(est): State<Compartido>) -> Response {
    ok(todo(&est.cuentas.datos(), &est.db))
}

/// Aviso a todas las pestañas: la lista de cuentas cambió (solo ante cambios hechos por el usuario).
fn avisar_lista(est: &Compartido) {
    est.emitir_todas(json!({"t": "cuentas"}));
}

fn avisar_cuenta(est: &Compartido, id: &str) {
    if let Some(ev) = est.cuentas.evento_estado(id) {
        est.emitir_todas(ev);
    }
}

// ---------- agregar / quitar / editar ----------

#[derive(Deserialize)]
pub struct Nueva {
    nombre: String,
}

/// Terminal visible con `CLAUDE_CONFIG_DIR` puesto para que el usuario haga `/login`.
/// La orden va en un .ps1 aparte: `wt` toma el `;` de la línea de comandos como separador de sus propias órdenes.
fn abrir_login(id: &str, carpeta: &Ruta) -> Result<(), String> {
    let q = carpeta.to_string_lossy().replace('\'', "''");
    let guion = std::env::temp_dir().join(format!("lince-login-{id}.ps1"));
    let cuerpo = format!(
        "$env:CLAUDE_CONFIG_DIR = '{q}'\r\nWrite-Host 'Cuenta de Lince: escribe /login, entra en el navegador y cierra esta ventana al terminar.'\r\nclaude\r\n"
    );
    std::fs::write(&guion, cuerpo).map_err(|e| format!("no se pudo preparar el inicio de sesión: {e}"))?;
    let g = guion.to_string_lossy().into_owned();
    let con_wt = std::process::Command::new("wt.exe").args(["powershell", "-NoExit", "-ExecutionPolicy", "Bypass", "-File", &g]).spawn();
    if con_wt.is_ok() {
        return Ok(());
    }
    std::process::Command::new("cmd")
        .args(["/C", "start", "", "powershell", "-NoExit", "-ExecutionPolicy", "Bypass", "-File", &g])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("no se pudo abrir una terminal: {e}"))
}

pub async fn crear(State(est): State<Compartido>, Json(n): Json<Nueva>) -> Response {
    let nombre = n.nombre.trim();
    if nombre.is_empty() || nombre.chars().count() > 40 {
        return err(StatusCode::BAD_REQUEST, "nombre vacío o de más de 40 caracteres");
    }
    let r = est.cuentas.mutar(|d| {
        if d.cuentas.len() >= MAX_CUENTAS {
            return Err(format!("máximo {MAX_CUENTAS} cuentas"));
        }
        let id = cuentas::id_desde_nombre(nombre, &d.con_ids_ocupados());
        let carpeta = est.cuentas.raiz.join(&id);
        std::fs::create_dir_all(&carpeta).map_err(|e| format!("no se pudo crear la carpeta de la cuenta: {e}"))?;
        let color = PALETA[d.cuentas.len() % PALETA.len()];
        let mut c = Cuenta::nueva(&id, nombre, &carpeta.to_string_lossy(), color);
        c.estado = Estado::SinSesion; // hasta que el usuario inicie sesión y la compruebe
        d.cuentas.push(c);
        Ok((id, carpeta))
    });
    let (id, carpeta) = match r {
        Ok(x) => x,
        Err(e) => return err(StatusCode::BAD_REQUEST, e),
    };
    let aviso = abrir_login(&id, &carpeta).err();
    avisar_lista(&est);
    ok(json!({"id": id, "aviso": aviso}))
}

pub async fn iniciar_sesion(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Some(c) = est.cuentas.datos().por_id(&id).cloned() else { return err(StatusCode::NOT_FOUND, "cuenta desconocida") };
    if c.carpeta.is_empty() {
        return err(StatusCode::BAD_REQUEST, "la cuenta principal usa la sesión normal de Claude: inicia sesión con `claude` en una terminal");
    }
    match abrir_login(&id, Ruta::new(&c.carpeta)) {
        Ok(()) => ok(json!({})),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[derive(Deserialize)]
pub struct Cambios {
    nombre: Option<String>,
    activa: Option<bool>,
}

pub async fn actualizar(State(est): State<Compartido>, Path(id): Path<String>, Json(c): Json<Cambios>) -> Response {
    if let Some(n) = &c.nombre
        && (n.trim().is_empty() || n.trim().chars().count() > 40)
    {
        return err(StatusCode::BAD_REQUEST, "nombre vacío o de más de 40 caracteres");
    }
    let r = est.cuentas.mutar(|d| {
        if c.activa == Some(false) && d.cuentas.iter().filter(|x| x.activa && x.id != id).count() == 0 && d.por_id(&id).is_some_and(|x| x.activa) {
            return Err((StatusCode::BAD_REQUEST, "debe quedar al menos una cuenta activa"));
        }
        let Some(x) = d.cuentas.iter_mut().find(|x| x.id == id) else { return Err((StatusCode::NOT_FOUND, "cuenta desconocida")) };
        if let Some(n) = c.nombre {
            x.nombre = n.trim().to_string();
        }
        if let Some(a) = c.activa {
            x.activa = a;
        }
        Ok(())
    });
    match r {
        Ok(()) => {
            avisar_lista(&est);
            ok(json!({}))
        }
        Err((c, m)) => err(c, m),
    }
}

pub async fn borrar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let raiz = est.cuentas.raiz.clone();
    let r = est.cuentas.mutar(|d| {
        if d.cuentas.len() <= 1 {
            return Err((StatusCode::BAD_REQUEST, "no se puede quitar la única cuenta"));
        }
        let Some(pos) = d.cuentas.iter().position(|c| c.id == id) else { return Err((StatusCode::NOT_FOUND, "cuenta desconocida")) };
        let c = d.cuentas.remove(pos);
        d.asignacion.retain(|_, v| *v != id);
        Ok(c)
    });
    let c = match r {
        Ok(c) => c,
        Err((c, m)) => return err(c, m),
    };
    // Se borra la carpeta de esa cuenta (cierra su sesión local) solo si está de verdad dentro de `memoria/cuentas/`.
    // La principal no tiene carpeta propia (usa ~/.claude): nunca se toca.
    if !c.carpeta.is_empty() && cuentas::id_valido(&c.id) {
        let dir = raiz.join(&c.id);
        let dentro = std::fs::canonicalize(&dir).ok().zip(std::fs::canonicalize(&raiz).ok()).is_some_and(|(d, r)| d != r && d.starts_with(r));
        if dentro && let Err(e) = tokio::fs::remove_dir_all(&dir).await {
            crate::registro(&format!("no se pudo borrar la carpeta de la cuenta {}: {e}", c.id));
        }
    }
    for s in est.lista() {
        {
            s.director.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&c.id);
            let mut u = s.ultima_cuenta.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            if u.as_deref() == Some(c.id.as_str()) {
                *u = None;
            }
        }
        s.memoria.borrar_sesion_de(&c.id).await;
    }
    est.persistir_sesiones().await;
    avisar_lista(&est);
    ok(json!({}))
}

#[derive(Deserialize)]
pub struct Orden {
    ids: Vec<String>,
}

pub async fn orden(State(est): State<Compartido>, Json(o): Json<Orden>) -> Response {
    let r = est.cuentas.mutar(|d| {
        let mut ids = o.ids.clone();
        ids.sort();
        let mut actuales: Vec<String> = d.cuentas.iter().map(|c| c.id.clone()).collect();
        actuales.sort();
        if ids != actuales {
            return Err("la lista debe contener todas las cuentas, una vez cada una");
        }
        d.cuentas.sort_by_key(|c| o.ids.iter().position(|i| *i == c.id));
        Ok(())
    });
    match r {
        Ok(()) => {
            avisar_lista(&est);
            ok(json!({}))
        }
        Err(m) => err(StatusCode::BAD_REQUEST, m),
    }
}

#[derive(Deserialize)]
pub struct PoliticaIn {
    politica: Politica,
    horas_reinicio: u64,
    #[serde(default)]
    asignacion: std::collections::BTreeMap<String, String>,
}

pub async fn politica(State(est): State<Compartido>, Json(p): Json<PoliticaIn>) -> Response {
    if !(1..=168).contains(&p.horas_reinicio) {
        return err(StatusCode::BAD_REQUEST, "horas de reinicio: entre 1 y 168");
    }
    let cfg = est.config_fresca();
    let r = est.cuentas.mutar(|d| {
        for (agente, cuenta) in &p.asignacion {
            if agente != "*" && agente != &cfg.director.id && !cfg.agentes.iter().any(|a| &a.id == agente) {
                return Err(format!("agente desconocido: {agente}"));
            }
            if d.por_id(cuenta).is_none() {
                return Err(format!("cuenta desconocida: {cuenta}"));
            }
        }
        (d.politica, d.horas_reinicio, d.asignacion) = (p.politica, p.horas_reinicio, p.asignacion);
        Ok(())
    });
    match r {
        Ok(()) => {
            avisar_lista(&est);
            ok(json!({}))
        }
        Err(m) => err(StatusCode::BAD_REQUEST, m),
    }
}

/// «Usar esta cuenta»: pasa a ser la de mayor prioridad (y, con la política fija, la de todos los agentes).
pub async fn preferir(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let r = est.cuentas.mutar(|d| {
        let pos = d.cuentas.iter().position(|c| c.id == id)?;
        let c = d.cuentas.remove(pos);
        d.cuentas.insert(0, c);
        if d.politica == Politica::Fija {
            d.asignacion.insert("*".into(), id.clone());
        }
        Some(())
    });
    if r.is_none() {
        return err(StatusCode::NOT_FOUND, "cuenta desconocida");
    }
    avisar_lista(&est);
    ok(json!({}))
}

// ---------- comprobar ----------

/// `claude <args>` con la configuración de la cuenta, sin ventana, y su salida (stdout + stderr) o `None` si no terminó a tiempo.
pub(crate) async fn claude(c: &Cuenta, args: &[&str], limite: Duration) -> Option<(bool, String)> {
    let mut cmd = Command::new(crate::robustez::resolver_programa("claude"));
    cmd.args(args).current_dir(std::env::temp_dir()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    match c.dir_config() {
        Some(d) => cmd.env("CLAUDE_CONFIG_DIR", d),
        None => cmd.env_remove("CLAUDE_CONFIG_DIR"),
    };
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut hijo = cmd.spawn().ok()?;
    let (mut so, mut se) = (hijo.stdout.take()?, hijo.stderr.take()?);
    let leer = async {
        let (mut a, mut b) = (String::new(), String::new());
        let _ = tokio::join!(so.read_to_string(&mut a), se.read_to_string(&mut b));
        let st = hijo.wait().await.ok()?;
        Some((st.success(), format!("{a}\n{b}")))
    };
    tokio::time::timeout(limite, leer).await.ok().flatten()
}

/// Mira si la cuenta tiene sesión (`claude auth status`, sin gastar tokens) y, si la tiene, hace una llamada mínima a haiku.
pub async fn comprobar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Some(c) = est.cuentas.datos().por_id(&id).cloned() else { return err(StatusCode::NOT_FOUND, "cuenta desconocida") };
    let (nuevo, hasta, mensaje) = 'res: {
        let Some((_, salida)) = claude(&c, &["auth", "status"], Duration::from_secs(30)).await else {
            break 'res (Estado::Error, None, "no se pudo ejecutar `claude auth status` (¿está instalado y en el PATH?)".to_string());
        };
        // Solo el primer objeto JSON: detrás puede venir texto de stderr (p. ej. un aviso de actualización).
        let estado: Value = salida.find('{').and_then(|i| serde_json::Deserializer::from_str(&salida[i..]).into_iter::<Value>().next()?.ok()).unwrap_or(Value::Null);
        if estado["loggedIn"].as_bool() != Some(true) {
            break 'res (Estado::SinSesion, None, "sin sesión: usa «Iniciar sesión» y luego «Comprobar»".to_string());
        }
        let (email, plan) = (estado["email"].as_str().unwrap_or("").to_string(), estado["subscriptionType"].as_str().unwrap_or("").to_string());
        est.cuentas.mutar(|d| {
            if let Some(x) = d.cuentas.iter_mut().find(|x| x.id == id) {
                (x.email, x.plan) = (email, plan);
            }
        });
        // Aislada como los agentes (sin plugins ni MCP): la comprobación gasta mucho menos.
        let ajustes = est.orq.join("claude-aislado.json").to_string_lossy().into_owned();
        let prueba = ["-p", "responde solo OK", "--model", "haiku", "--settings", &ajustes, "--strict-mcp-config", "--disable-slash-commands"];
        match claude(&c, &prueba, Duration::from_secs(90)).await {
            None => (Estado::Error, None, "la llamada de prueba no terminó a tiempo".to_string()),
            Some((true, _)) => (Estado::Lista, None, "lista".to_string()),
            Some((false, texto)) => match cuentas::clasificar(&texto, unix_secs(), cuentas::offset_local_s()) {
                Fallo::Limite(h) => {
                    let h = h.unwrap_or(unix_secs() + est.cuentas.horas_reinicio() * 3600);
                    (Estado::Agotada, Some(h), format!("límite alcanzado: vuelve a las {}", cuentas::hora_local(h, cuentas::offset_local_s())))
                }
                Fallo::SinSesion => (Estado::SinSesion, None, "sin sesión".to_string()),
                Fallo::Otro => (Estado::Error, None, format!("falló la llamada de prueba: {}", crate::agente::recortar(texto.trim(), 300))),
            },
        }
    };
    est.cuentas.marcar(&id, nuevo, hasta);
    avisar_cuenta(&est, &id);
    avisar_lista(&est);
    ok(json!({"estado": nuevo, "mensaje": mensaje, "hoy": fecha(unix_secs()), "principal": id == PRINCIPAL}))
}

// ---------- reactivación por tiempo ----------

/// Cada minuto: las cuentas agotadas cuya hora ya pasó vuelven a `lista`.
pub fn vigilar_reinicios(est: Compartido) {
    tokio::spawn(async move {
        let mut cada = tokio::time::interval(Duration::from_secs(60));
        loop {
            cada.tick().await;
            for (id, _) in est.cuentas.reactivar(unix_secs()) {
                avisar_cuenta(&est, &id);
            }
        }
    });
}
