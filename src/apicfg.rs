//! API de Configuración: `lince.toml` (con `toml_edit`, conservando comentarios) y `memoria/config.json` (preferencias).
//! Cada escritura de `lince.toml` se valida COMPLETA como `Config` antes de tocar el disco y deja una copia `.bak`.
use crate::{
    Compartido, agente,
    config::{Config, NivelCosto},
    memoria::unix_secs,
    remoto::ClienteRemoto,
    prefs::{self, Prefs},
    sesiones::Sesion,
    tomlcfg::{self, AgenteEdit, ModeloEdit, Valor},
};
use axum::{
    Extension, Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{path::PathBuf, time::Instant};

fn err(c: StatusCode, m: impl Into<String>) -> Response {
    (c, m.into()).into_response()
}

fn ok(extra: Value) -> Response {
    Json(extra).into_response()
}

/// Lee lince.toml, aplica `f`, valida el resultado como `Config`, guarda `.bak` y escribe. Serializado con `cfg_lock`.
pub async fn editar_toml(est: &Compartido, f: impl FnOnce(&str) -> Result<String, String>) -> Result<(), Response> {
    let _g = est.cfg_lock.lock().await;
    if est.viva.cambiada_fuera() {
        return Err(err(StatusCode::CONFLICT, "lince.toml cambió fuera de Lince: elige «Aplicar» o «Ignorar» antes de guardar"));
    }
    let actual = est.viva.texto();
    let nuevo = f(&actual).map_err(|e| err(StatusCode::BAD_REQUEST, e))?;
    Config::desde_texto(&nuevo).map_err(|e| err(StatusCode::BAD_REQUEST, format!("{e:#}")))?;
    let _ = tokio::fs::write(est.orq.join("memoria").join("lince.toml.bak"), &actual).await; // la copia es de cortesía
    est.viva.escribir(nuevo).map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")))
}

/// ¿Alguien cambió lince.toml sin pasar por Lince? No se aplica hasta que el usuario lo diga.
pub async fn externa(State(est): State<Compartido>) -> Response {
    ok(json!({"cambiada": est.viva.cambiada_fuera()}))
}

#[derive(Deserialize)]
pub struct Resolver {
    aplicar: bool,
}

pub async fn externa_resolver(State(est): State<Compartido>, Json(r): Json<Resolver>) -> Response {
    let _g = est.cfg_lock.lock().await;
    if !r.aplicar {
        est.viva.ignorar();
        return ok(json!({}));
    }
    match est.viva.aplicar() {
        Ok(()) => ok(json!({})),
        Err(e) => err(StatusCode::BAD_REQUEST, format!("no se aplicó: {e:#}")),
    }
}

async fn editar_prefs(est: &Compartido, f: impl FnOnce(&mut Prefs)) -> Result<Prefs, Response> {
    let mut p = est.prefs();
    f(&mut p);
    est.guardar_prefs(p.clone()).await.map_err(|e| err(StatusCode::BAD_REQUEST, e))?;
    Ok(p)
}

// ---------- inicio con Windows ----------

fn ruta_inicio() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Microsoft").join("Windows").join("Start Menu").join("Programs").join("Startup").join("Lince.lnk"))
}

pub fn inicio_activo() -> bool {
    ruta_inicio().is_some_and(|p| p.is_file())
}

fn poner_inicio(on: bool, orq: &std::path::Path) -> Result<(), String> {
    let lnk = ruta_inicio().ok_or("no se encontró la carpeta Inicio de Windows")?;
    if !on {
        if lnk.is_file() {
            std::fs::remove_file(&lnk).map_err(|e| format!("no se pudo quitar el acceso directo: {e}"))?;
        }
        return Ok(());
    }
    let mut exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let release = orq.join("target").join("release").join("lince.exe");
    if exe.to_string_lossy().contains("debug") && release.is_file() {
        exe = release;
    }
    let q = |p: &std::path::Path| p.to_string_lossy().replace('\'', "''");
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}'); $s.TargetPath='{}'; $s.WorkingDirectory='{}'; $s.Description='Lince'; $s.Save()",
        q(&lnk),
        q(&exe),
        q(orq)
    );
    let mut c = std::process::Command::new("powershell");
    c.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let o = c.output().map_err(|e| format!("no se pudo ejecutar PowerShell: {e}"))?;
    if o.status.success() && lnk.is_file() { Ok(()) } else { Err(format!("no se pudo crear el acceso directo: {}", String::from_utf8_lossy(&o.stderr).trim())) }
}

// ---------- lectura ----------

/// Para «Seguir a Windows»: la UI lo vuelve a pedir al recuperar el foco, por si se cambió con Lince abierto.
pub async fn windows_reduce() -> Response {
    ok(json!({"reduce": crate::ventana::windows_sin_animaciones()}))
}

pub async fn leer(State(est): State<Compartido>) -> Response {
    let cfg = est.config_fresca();
    let p = est.prefs();
    let agentes: Vec<AgenteEdit> = cfg.agentes.iter().map(AgenteEdit::from).collect();
    let modelos: Vec<ModeloEdit> = cfg.modelos.iter().map(ModeloEdit::from).collect();
    let efectivos = p.atajos_efectivos();
    let sin_garantia: Vec<&str> = cfg.agentes.iter().filter(|a| a.vista().lectura_sin_garantia).map(|a| a.id.as_str()).collect();
    ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "rutas": {
            "orquestador": est.orq.to_string_lossy(),
            "memoria": est.orq.join("memoria").to_string_lossy(),
            "log": est.orq.join("memoria").join("lince.log").to_string_lossy(),
            "toml": est.viva.ruta().to_string_lossy(),
            "config_json": est.orq.join("memoria").join("config.json").to_string_lossy(),
        },
        "prefs": p,
        "windows_reduce": crate::ventana::windows_sin_animaciones(),
        "lectura_sin_garantia": sin_garantia,
        "atajos_efectivos": efectivos,
        "conflictos": prefs::conflictos(&efectivos, &p.rsvp.atajo),
        "toml": {
            "servidor": {"puerto": cfg.servidor.puerto, "max_rondas": cfg.servidor.max_rondas, "max_chars_resultado": cfg.servidor.max_chars_resultado},
            "proyecto": {"carpeta": cfg.proyecto.carpeta.clone().unwrap_or_else(|| est.carpeta_defecto.to_string_lossy().into_owned()), "contiene_lince": crate::aislamiento::ve_orquestador(&est.carpeta_defecto, &est.orq)},
            "vista_previa": {"comando": cfg.vista_previa.comando.join(" "), "url": cfg.vista_previa.url.clone().unwrap_or_default()},
            "modelos": modelos,
            "director": AgenteEdit::from(&cfg.director),
            "agentes": agentes,
        },
        "inicio_windows": inicio_activo(),
    }))
}

pub async fn leer_seccion(State(est): State<Compartido>, Path(s): Path<String>) -> Response {
    let p = est.prefs();
    match s.as_str() {
        "rsvp" => ok(json!(p.rsvp)),
        "apariencia" => ok(json!(p.apariencia)),
        "sistema" => ok(json!(p.sistema)),
        "atajos" => ok(json!(p.atajos_efectivos())),
        "general" => ok(json!(p.general)),
        "memoria" => ok(json!(p.memoria)),
        "equipo" => ok(json!(p.equipo)),
        "prompts" => ok(json!(p.prompts)),
        "vista_previa" => ok(json!(p.vista_previa)),
        _ => err(StatusCode::NOT_FOUND, "sección desconocida"),
    }
}

// ---------- diagnóstico de las CLIs ----------

/// Comprueba cada agente sin lanzar modelos y avisa a la UI.
pub async fn diagnosticar_todos(est: &Compartido) -> Vec<crate::robustez::Diag> {
    let cfg = est.config_fresca();
    let mut set = tokio::task::JoinSet::new();
    for (i, a) in std::iter::once(cfg.director.clone()).chain(cfg.agentes.iter().cloned()).enumerate() {
        let orq = est.orq.clone();
        set.spawn(async move { (i, crate::robustez::diagnosticar(&a, &orq).await) });
    }
    let mut v = set.join_all().await;
    v.sort_by_key(|(i, _)| *i);
    let v: Vec<_> = v.into_iter().map(|(_, d)| d).collect();
    for d in v.iter().filter(|d| !d.existe) {
        crate::registro(&format!("diagnóstico: {} sin CLI ({})", d.id, d.ruta));
    }
    *est.diag.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = v.clone();
    est.emitir_todas(json!({"t": "diagnostico"}));
    v
}

pub async fn diagnostico(State(est): State<Compartido>) -> Response {
    ok(json!(*est.diag.lock().unwrap_or_else(std::sync::PoisonError::into_inner)))
}

pub async fn diagnostico_nuevo(State(est): State<Compartido>) -> Response {
    ok(json!(diagnosticar_todos(&est).await))
}

// ---------- escritura por sección ----------

#[derive(Deserialize)]
pub struct GeneralIn {
    carpeta: Option<String>,
    abrir_al_iniciar: String,
    idioma: String,
    iniciar_con_windows: bool,
}

async fn general(est: &Compartido, g: GeneralIn) -> Response {
    let mut reinicio = false;
    if let Some(c) = g.carpeta.filter(|c| !c.trim().is_empty()) {
        let Some(real) = crate::fs::normalizar(std::path::Path::new(c.trim())).filter(|p| p.is_dir()) else { return err(StatusCode::BAD_REQUEST, "esa carpeta no existe") };
        let nuevo = real.to_string_lossy().into_owned();
        if real != est.carpeta_defecto {
            if let Err(r) = editar_toml(est, |t| tomlcfg::fijar_campos(t, "proyecto", &[("carpeta", Valor::Texto(nuevo))])).await {
                return r;
            }
            reinicio = true; // `carpeta_defecto` se fija al arrancar
        }
    }
    if g.iniciar_con_windows != inicio_activo()
        && let Err(e) = poner_inicio(g.iniciar_con_windows, &est.orq) {
            return err(StatusCode::BAD_REQUEST, e);
        }
    match editar_prefs(est, |p| p.general = prefs::General { abrir_al_iniciar: g.abrir_al_iniciar, idioma: g.idioma, iniciar_con_windows: g.iniciar_con_windows }).await {
        Ok(_) => ok(json!({"requiere_reinicio": reinicio})),
        Err(r) => r,
    }
}

#[derive(Deserialize)]
pub struct DirectorIn {
    max_rondas: i64,
    max_chars_resultado: i64,
    #[serde(default)]
    prompt_extra: String,
}

async fn director(est: &Compartido, d: DirectorIn) -> Response {
    if !(1..=20).contains(&d.max_rondas) {
        return err(StatusCode::BAD_REQUEST, "max_rondas: entre 1 y 20");
    }
    if !(500..=50_000).contains(&d.max_chars_resultado) {
        return err(StatusCode::BAD_REQUEST, "max_chars_resultado: entre 500 y 50000");
    }
    if d.prompt_extra.chars().count() > 4000 {
        return err(StatusCode::BAD_REQUEST, "prompt extra: máx. 4000 caracteres");
    }
    let r = editar_toml(est, |t| {
        let t = tomlcfg::fijar_campos(t, "servidor", &[("max_rondas", Valor::Num(d.max_rondas)), ("max_chars_resultado", Valor::Num(d.max_chars_resultado))])?;
        tomlcfg::fijar_campos(&t, "director", &[("prompt_extra", Valor::Texto(d.prompt_extra.clone()))])
    })
    .await;
    match r {
        Ok(()) => ok(json!({"requiere_reinicio": false})),
        Err(r) => r,
    }
}

#[derive(Deserialize)]
pub struct VistaPreviaIn {
    comando: String,
    url: String,
    dispositivo: String,
    recarga_auto: bool,
}

async fn vista_previa(est: &Compartido, v: VistaPreviaIn) -> Response {
    let url = v.url.trim().to_string();
    if !url.is_empty()
        && let Err(e) = crate::preview::destino_valido(&url, &[est.cfg.servidor.puerto]) {
            return err(StatusCode::BAD_REQUEST, e);
        }
    let cmd: Vec<String> = v.comando.split_whitespace().map(str::to_string).collect();
    let r = editar_toml(est, |t| {
        let t = tomlcfg::fijar_campos(t, "vista_previa", &[("comando", if cmd.is_empty() { Valor::Quitar } else { Valor::Lista(cmd.clone()) })])?;
        tomlcfg::fijar_campos(&t, "vista_previa", &[("url", if url.is_empty() { Valor::Quitar } else { Valor::Texto(url.clone()) })])
    })
    .await;
    if let Err(r) = r {
        return r;
    }
    match editar_prefs(est, |p| p.vista_previa = prefs::VistaPreviaPrefs { dispositivo: v.dispositivo, recarga_auto: v.recarga_auto }).await {
        Ok(_) => ok(json!({"requiere_reinicio": false})),
        Err(r) => r,
    }
}

pub async fn guardar(State(est): State<Compartido>, Path(s): Path<String>, Json(cuerpo): Json<Value>) -> Response {
    fn de<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, Response> {
        serde_json::from_value(v).map_err(|e| err(StatusCode::BAD_REQUEST, format!("datos no válidos: {e}")))
    }
    macro_rules! o {
        ($e:expr) => {
            match $e {
                Ok(v) => v,
                Err(r) => return r,
            }
        };
    }
    match s.as_str() {
        "general" => general(&est, o!(de(cuerpo))).await,
        "director" => director(&est, o!(de(cuerpo))).await,
        "vista_previa" => vista_previa(&est, o!(de(cuerpo))).await,
        "memoria" => {
            let m: prefs::Memoria = o!(de(cuerpo));
            match editar_prefs(&est, |p| p.memoria = m).await {
                Ok(_) => ok(json!({"requiere_reinicio": false})),
                Err(r) => r,
            }
        }
        "equipo" => {
            let e: prefs::Equipo = o!(de(cuerpo));
            match editar_prefs(&est, |p| p.equipo = e).await {
                Ok(_) => ok(json!({"requiere_reinicio": false})),
                Err(r) => r,
            }
        }
        "prompts" => {
            let pr: crate::prompts::PromptsCfg = o!(de(cuerpo));
            match editar_prefs(&est, |p| p.prompts = pr).await {
                Ok(_) => ok(json!({"requiere_reinicio": false})),
                Err(r) => r,
            }
        }
        "apariencia" => {
            let a: prefs::Apariencia = o!(de(cuerpo));
            match editar_prefs(&est, |p| p.apariencia = a).await {
                Ok(_) => ok(json!({"requiere_reinicio": false})),
                Err(r) => r,
            }
        }
        "sistema" => {
            let a: prefs::Sistema = o!(de(cuerpo));
            match editar_prefs(&est, |p| p.sistema = a).await {
                Ok(_) => ok(json!({"requiere_reinicio": false})),
                Err(r) => r,
            }
        }
        "atajos" => {
            let a: std::collections::BTreeMap<String, String> = o!(de(cuerpo));
            match editar_prefs(&est, |p| p.atajos = a).await {
                Ok(_) => ok(json!({"requiere_reinicio": false})),
                Err(r) => r,
            }
        }
        "rsvp" => {
            let r: prefs::Rsvp = o!(de(cuerpo));
            match editar_prefs(&est, |p| p.rsvp = r).await {
                Ok(p) => {
                    crate::rsvp::reconfigurar(&est, &p.rsvp.atajo);
                    ok(json!({"requiere_reinicio": false}))
                }
                Err(r) => r,
            }
        }
        _ => err(StatusCode::NOT_FOUND, "sección desconocida"),
    }
}

/// Vuelve una sección a sus valores de fábrica.
pub async fn restablecer(State(est): State<Compartido>, Path(s): Path<String>) -> Response {
    let d = Prefs::default();
    let r = match s.as_str() {
        "general" => {
            let r = poner_inicio(false, &est.orq);
            if let Err(e) = r {
                return err(StatusCode::BAD_REQUEST, e);
            }
            editar_prefs(&est, |p| p.general = d.general).await.map(|_| ())
        }
        "memoria" => editar_prefs(&est, |p| p.memoria = d.memoria).await.map(|_| ()),
        "equipo" => editar_prefs(&est, |p| p.equipo = d.equipo).await.map(|_| ()),
        "prompts" => editar_prefs(&est, |p| p.prompts = d.prompts).await.map(|_| ()),
        "apariencia" => editar_prefs(&est, |p| p.apariencia = d.apariencia).await.map(|_| ()),
        "sistema" => editar_prefs(&est, |p| p.sistema = d.sistema).await.map(|_| ()),
        "atajos" => editar_prefs(&est, |p| p.atajos = Default::default()).await.map(|_| ()),
        "rsvp" => match editar_prefs(&est, |p| p.rsvp = d.rsvp).await {
            Ok(p) => {
                crate::rsvp::reconfigurar(&est, &p.rsvp.atajo);
                Ok(())
            }
            Err(r) => Err(r),
        },
        "director" => editar_toml(&est, |t| {
            let t = tomlcfg::fijar_campos(t, "servidor", &[("max_rondas", Valor::Num(6)), ("max_chars_resultado", Valor::Num(4000))])?;
            tomlcfg::fijar_campos(&t, "director", &[("prompt_extra", Valor::Quitar)])
        })
        .await,
        "vista_previa" => {
            let t = editar_toml(&est, |t| tomlcfg::fijar_campos(t, "vista_previa", &[("comando", Valor::Quitar), ("url", Valor::Quitar)])).await;
            match t {
                Ok(()) => editar_prefs(&est, |p| p.vista_previa = d.vista_previa).await.map(|_| ()),
                Err(r) => Err(r),
            }
        }
        _ => return err(StatusCode::NOT_FOUND, "esta sección no se puede restablecer"),
    };
    match r {
        Ok(()) => ok(json!({"requiere_reinicio": false})),
        Err(r) => r,
    }
}

// ---------- agentes ----------

fn otros_ids(cfg: &Config, excepto: &str) -> Vec<String> {
    std::iter::once(&cfg.director).chain(&cfg.agentes).map(|a| a.id.clone()).filter(|i| i != excepto).collect()
}

pub async fn agente_crear(State(est): State<Compartido>, Json(a): Json<AgenteEdit>) -> Response {
    let cfg = est.config_fresca();
    if let Err(e) = tomlcfg::validar_agente(&a, &otros_ids(&cfg, ""), false) {
        return err(StatusCode::BAD_REQUEST, e);
    }
    match editar_toml(&est, |t| tomlcfg::aplicar_agente(t, &a, true)).await {
        Ok(()) => {
            est.emitir_todas(json!({"t": "equipo_actualizado"}));
            ok(json!({"id": a.id}))
        }
        Err(r) => r,
    }
}

pub async fn agente_actualizar(State(est): State<Compartido>, Path(id): Path<String>, Json(mut a): Json<AgenteEdit>) -> Response {
    let cfg = est.config_fresca();
    a.id = id.clone(); // el id no se renombra: otros archivos (memoria, eventos) lo referencian
    let es_dir = id == "director";
    if !es_dir && !cfg.agentes.iter().any(|x| x.id == id) {
        return err(StatusCode::NOT_FOUND, "agente desconocido");
    }
    if let Err(e) = tomlcfg::validar_agente(&a, &otros_ids(&cfg, &id), es_dir) {
        return err(StatusCode::BAD_REQUEST, e);
    }
    match editar_toml(&est, |t| tomlcfg::aplicar_agente(t, &a, false)).await {
        Ok(()) => {
            est.emitir_todas(json!({"t": if es_dir { "director_cambiado" } else { "equipo_actualizado" }, "puesto": id}));
            crate::saldos::publicar(&est);
            ok(json!({"id": id}))
        }
        Err(r) => r,
    }
}

pub async fn agente_borrar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    if id == "director" {
        return err(StatusCode::BAD_REQUEST, "el director no se puede borrar");
    }
    match editar_toml(&est, |t| tomlcfg::borrar_agente(t, &id)).await {
        Ok(()) => {
            est.emitir_todas(json!({"t": "equipo_actualizado"}));
            ok(json!({"id": id}))
        }
        Err(r) => r,
    }
}

#[derive(Deserialize)]
pub struct Orden {
    ids: Vec<String>,
}

pub async fn agentes_orden(State(est): State<Compartido>, Json(o): Json<Orden>) -> Response {
    match editar_toml(&est, |t| tomlcfg::reordenar_agentes(t, &o.ids)).await {
        Ok(()) => {
            est.emitir_todas(json!({"t": "equipo_actualizado"}));
            ok(json!({}))
        }
        Err(r) => r,
    }
}

// ---------- catálogo de modelos y asignación rápida ----------

fn otros_modelos(cfg: &Config, excepto: &str) -> Vec<String> {
    cfg.modelos.iter().map(|m| m.id.clone()).filter(|i| i != excepto).collect()
}

pub async fn modelo_crear(State(est): State<Compartido>, Json(m): Json<ModeloEdit>) -> Response {
    let cfg = est.config_fresca();
    if let Err(e) = tomlcfg::validar_modelo(&m, &otros_modelos(&cfg, "")) {
        return err(StatusCode::BAD_REQUEST, e);
    }
    match editar_toml(&est, |t| tomlcfg::aplicar_modelo(t, &m, true)).await {
        Ok(()) => {
            est.emitir_todas(json!({"t": "equipo_actualizado"}));
            ok(json!({"id": m.id}))
        }
        Err(r) => r,
    }
}

pub async fn modelo_actualizar(State(est): State<Compartido>, Path(id): Path<String>, Json(mut m): Json<ModeloEdit>) -> Response {
    let cfg = est.config_fresca();
    m.id = id.clone();
    if cfg.modelo(&id).is_none() {
        return err(StatusCode::NOT_FOUND, "modelo desconocido");
    }
    if let Err(e) = tomlcfg::validar_modelo(&m, &otros_modelos(&cfg, &id)) {
        return err(StatusCode::BAD_REQUEST, e);
    }
    match editar_toml(&est, |t| tomlcfg::aplicar_modelo(t, &m, false)).await {
        Ok(()) => {
            est.emitir_todas(json!({"t": "equipo_actualizado"}));
            crate::saldos::publicar(&est);
            ok(json!({"id": id}))
        }
        Err(r) => r,
    }
}

pub async fn modelo_borrar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    // Una pestaña con este modelo como Director propio volvería en silencio al global: se dice cuál.
    let pestanas: Vec<String> = est
        .lista()
        .iter()
        .filter(|s| s.director_modelo().as_deref() == Some(id.as_str()))
        .map(|s| s.nombre.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone())
        .collect();
    if !pestanas.is_empty() {
        return err(StatusCode::CONFLICT, format!("no se puede borrar: lo usa como Director la pestaña «{}». Ponla en «Seguir al Director global» primero.", pestanas.join("», «")));
    }
    match editar_toml(&est, |t| tomlcfg::borrar_modelo(t, &id)).await {
        Ok(()) => {
            est.emitir_todas(json!({"t": "equipo_actualizado"}));
            ok(json!({"id": id}))
        }
        Err(r) => r,
    }
}

/// Prueba un modelo del catálogo con «Responde solo OK» (en modo solo lectura).
pub async fn modelo_probar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let cfg = est.config_fresca();
    let Some(m) = cfg.modelo_para(&id) else {
        return err(StatusCode::NOT_FOUND, "modelo desconocido");
    };
    let m = &m;
    let mut a = crate::config::AgenteCfg {
        id: format!("prueba-{}", m.id),
        nombre: m.nombre.clone(),
        solo_lectura: true,
        timeout_s: m.timeout_s.min(90),
        ..Default::default()
    };
    a.aplicar_modelo(m, false);
    a.timeout_s = a.timeout_s.min(90);
    probar_cfg(&est, a).await
}

/// Consulta `agy models` (sin gastar tokens) para poder importar modelos de Antigravity en 1 clic.
pub async fn modelos_agy() -> Response {
    let mut cmd = tokio::process::Command::new(crate::robustez::resolver_programa("agy"));
    cmd.arg("models").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = match tokio::time::timeout(std::time::Duration::from_secs(15), cmd.output()).await {
        Ok(Ok(o)) if o.status.success() => String::from_utf8_lossy(&o.stdout).into_owned(),
        Ok(Ok(o)) => return err(StatusCode::BAD_GATEWAY, format!("`agy models` falló: {}", String::from_utf8_lossy(&o.stderr).trim())),
        Ok(Err(e)) => return err(StatusCode::BAD_GATEWAY, format!("no se pudo ejecutar `agy`: {e}")),
        Err(_) => return err(StatusCode::GATEWAY_TIMEOUT, "`agy models` no respondió en 15 s"),
    };
    let lista: Vec<Value> = out
        .lines()
        .filter_map(|l| {
            let (id, etiqueta) = l.split_once('\t')?;
            let (id, etiqueta) = (id.trim(), etiqueta.trim());
            (!id.is_empty() && !id.contains(' ')).then(|| json!({"id": id, "etiqueta": etiqueta}))
        })
        .collect();
    ok(json!({"modelos": lista}))
}

#[derive(Deserialize)]
pub struct AsignarModelo {
    #[serde(default)]
    modelo_id: Option<String>,
    /// `None` = no tocar; `Some("")` = quitar respaldo; `Some(id)` = fijar respaldo.
    #[serde(default)]
    respaldo_id: Option<String>,
}

#[derive(Deserialize)]
pub struct ActivoIn {
    activo: bool,
    /// Confirma que se apaga aunque haya un turno en curso (la orden que ya corre termina; no recibirá más).
    #[serde(default)]
    forzar: bool,
}

/// Apaga o enciende un puesto («cerebro») sin borrarlo. El Director no se apaga y el equipo no puede quedarse sin quien edite.
pub async fn puesto_activo(State(est): State<Compartido>, Path(id): Path<String>, Json(b): Json<ActivoIn>) -> Response {
    if id == "director" {
        return err(StatusCode::BAD_REQUEST, "el Director no se puede apagar");
    }
    let cfg = est.config_fresca();
    let Some(a) = cfg.agentes.iter().find(|a| a.id == id) else {
        return err(StatusCode::NOT_FOUND, "puesto desconocido");
    };
    if !b.activo && a.activo {
        if !a.solo_lectura && !cfg.agentes.iter().any(|x| x.id != id && x.activo && !x.solo_lectura) {
            return err(StatusCode::BAD_REQUEST, "no se puede apagar: el equipo se quedaría sin ningún agente que edite");
        }
        if !b.forzar && est.lista().iter().any(|s| s.ocupado()) {
            let msg = format!("Hay un turno en curso: si «{}» está trabajando termina su orden actual y no recibirá más. ¿Apagarlo?", a.nombre);
            return (StatusCode::CONFLICT, Json(json!({"confirmar": true, "error": msg}))).into_response();
        }
    }
    match editar_toml(&est, |t| tomlcfg::fijar_activo(t, &id, b.activo)).await {
        Ok(()) => {
            est.emitir_todas(json!({"t": "equipo_actualizado", "puesto": id}));
            ok(json!({"id": id, "activo": b.activo}))
        }
        Err(r) => r,
    }
}

/// Un modelo solo puede dirigir si el catálogo lo dice, y desde el móvil no se pone uno de pago (se elige en el PC).
fn comprobar_director(cfg: &Config, mid: &str, remoto: bool) -> Result<(), Response> {
    let Some(m) = cfg.modelo(mid) else {
        return Err(err(StatusCode::BAD_REQUEST, format!("modelo desconocido: «{mid}»")));
    };
    if !m.puede_dirigir {
        return Err(err(StatusCode::BAD_REQUEST, format!("«{}» no puede ser Director", m.nombre)));
    }
    if remoto && m.costo == NivelCosto::Pago {
        return Err(err(StatusCode::FORBIDDEN, format!("«{}» es de pago: elígelo desde el PC", m.nombre)));
    }
    Ok(())
}

async fn aplicar_modelo_a_puesto(est: &Compartido, puesto_id: &str, m: AsignarModelo, remoto: bool) -> Response {
    let cfg = est.config_fresca();
    if puesto_id != "director" && !cfg.agentes.iter().any(|a| a.id == puesto_id) {
        return err(StatusCode::NOT_FOUND, "puesto desconocido");
    }
    if let Some(ref mid) = m.modelo_id.as_deref().map(str::trim).filter(|s| !s.is_empty())
        && cfg.modelo_para(mid).is_none()
    {
        return err(StatusCode::BAD_REQUEST, format!("modelo desconocido (o nivel que no tiene): «{mid}»"));
    }
    let respaldos = crate::config::lista_ids(m.respaldo_id.as_deref());
    if let Some(rid) = respaldos.iter().find(|r| cfg.modelo_para(r).is_none()) {
        return err(StatusCode::BAD_REQUEST, format!("modelo de respaldo desconocido (o nivel que no tiene): «{rid}»"));
    }
    if puesto_id == "director" {
        let ids = m.modelo_id.as_deref().into_iter().chain(respaldos.iter().copied());
        for mid in ids.map(str::trim).filter(|s| !s.is_empty()) {
            if let Err(r) = comprobar_director(&cfg, mid, remoto) {
                return r;
            }
        }
    }
    let resp_arg = m.respaldo_id.as_deref().map(|s| {
        let t = s.trim();
        (!t.is_empty()).then_some(t)
    });
    match editar_toml(est, |t| tomlcfg::fijar_modelo_puesto(t, puesto_id, m.modelo_id.as_deref(), resp_arg)).await {
        Ok(()) => {
            let nuevo = est.config_fresca();
            let ev = if puesto_id == "director" {
                json!({"t": "director_cambiado", "global": true, "modelo_id": nuevo.director.modelo_id, "modelo": nuevo.director.modelo, "color": nuevo.director.color})
            } else {
                json!({"t": "equipo_actualizado", "puesto": puesto_id})
            };
            est.emitir_todas(ev);
            crate::saldos::publicar(est);
            ok(json!({"puesto": puesto_id, "modelo_id": m.modelo_id, "requiere_reinicio": false}))
        }
        Err(r) => r,
    }
}

pub async fn puesto_modelo(State(est): State<Compartido>, Path(id): Path<String>, remoto: Option<Extension<ClienteRemoto>>, Json(m): Json<AsignarModelo>) -> Response {
    aplicar_modelo_a_puesto(&est, &id, m, remoto.is_some()).await
}

pub async fn director_modelo(State(est): State<Compartido>, remoto: Option<Extension<ClienteRemoto>>, Json(m): Json<AsignarModelo>) -> Response {
    aplicar_modelo_a_puesto(&est, "director", m, remoto.is_some()).await
}

#[derive(Deserialize)]
pub struct SesionDirectorIn {
    /// `None` o vacío = seguir al Director global.
    modelo_id: Option<String>,
}

/// Fija (o quita) un modelo de Director exclusivo para una pestaña/proyecto sin afectar las demás.
pub async fn sesion_director(State(est): State<Compartido>, Path(id): Path<String>, remoto: Option<Extension<ClienteRemoto>>, Json(body): Json<SesionDirectorIn>) -> Response {
    let Some(s) = est.sesion(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let cfg = est.config_fresca();
    let mid = body.modelo_id.map(|x| x.trim().to_string()).filter(|x| !x.is_empty());
    if let Some(ref m) = mid
        && let Err(r) = comprobar_director(&cfg, m, remoto.is_some())
    {
        return r;
    }
    s.fijar_director_modelo(mid.clone());
    est.persistir_sesiones().await;
    let efectivo = cfg.director_para(mid.as_deref());
    s.bus.emitir(json!({
        "t": "director_cambiado",
        "sesion": id,
        "global": false,
        "modelo_id": efectivo.modelo_id,
        "override": mid,
        "modelo": efectivo.modelo,
        "color": efectivo.color,
    }));
    ok(json!({"sesion": id, "override": mid, "modelo": efectivo.modelo}))
}

/// Lanza «responde solo OK» con el comando del agente (cuesta una llamada real). La sesión es temporal y no se registra.
pub async fn agente_probar(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let cfg = est.config_fresca();
    let Some(mut a) = (if id == "director" { Some(cfg.director.clone()) } else { cfg.agentes.iter().find(|x| x.id == id).cloned() }) else {
        return err(StatusCode::NOT_FOUND, "agente desconocido");
    };
    a.timeout_s = a.timeout_s.min(90);
    probar_cfg(&est, a).await
}

async fn probar_cfg(est: &Compartido, a: crate::config::AgenteCfg) -> Response {
    let ses = Sesion::nueva(&est.orq, "sprueba".into(), "prueba".into(), est.carpeta_defecto.clone(), Default::default());
    let prompt = format!("Responde solo con la palabra OK.{}", crate::permisos::nota_solo_lectura(&a));
    let tmp = std::env::temp_dir().join(format!("lince-prueba-{}-{}", unix_secs(), std::process::id()));
    let pedido = if agente::por_archivo(&a) {
        if let Err(e) = tokio::fs::create_dir_all(&tmp).await {
            return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
        }
        let ruta = tmp.join(format!("{}-pedido.md", a.id));
        if let Err(e) = tokio::fs::write(&ruta, crate::secretos::redactar(&prompt).as_bytes()).await {
            return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
        }
        Some(ruta)
    } else {
        None
    };
    let args = agente::armar(&a, &est.orq, None, pedido.as_deref());
    let t0 = Instant::now();
    let r = crate::director::correr_rotando(est, &ses, &a, args, pedido.is_none().then_some(prompt), None).await;
    let _ = tokio::fs::remove_dir_all(&tmp).await;
    ok(json!({"ok": r.ok, "texto": agente::recortar(&r.texto, 600), "motivo": agente::recortar(&r.motivo, 600), "ms": t0.elapsed().as_millis() as u64, "ayuda": r.ayuda}))
}

// ---------- memoria, abrir, exportar ----------

#[derive(Deserialize)]
pub struct Limpiar {
    dias: u64,
    #[serde(default)]
    simular: bool,
}

/// Borra (o cuenta, con `simular`) las carpetas `memoria/sesiones/*/tareas/*` sin modificar desde hace `dias`.
pub async fn limpiar_memoria(State(est): State<Compartido>, Json(l): Json<Limpiar>) -> Response {
    if !(1..=3650).contains(&l.dias) {
        return err(StatusCode::BAD_REQUEST, "dias: entre 1 y 3650");
    }
    let raiz = est.orq.join("memoria").join("sesiones");
    let r = tokio::task::spawn_blocking(move || {
        let limite = std::time::Duration::from_secs(l.dias * 86_400);
        let (mut n, mut bytes, mut nombres) = (0u64, 0u64, vec![]);
        for ses in std::fs::read_dir(&raiz).into_iter().flatten().flatten() {
            for t in std::fs::read_dir(ses.path().join("tareas")).into_iter().flatten().flatten() {
                let Ok(meta) = t.metadata() else { continue };
                if !meta.is_dir() || meta.modified().ok().and_then(|m| m.elapsed().ok()).is_none_or(|e| e < limite) {
                    continue;
                }
                let tam: u64 = std::fs::read_dir(t.path()).into_iter().flatten().flatten().filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
                if !l.simular && std::fs::remove_dir_all(t.path()).is_err() {
                    continue;
                }
                n += 1;
                bytes += tam;
                if nombres.len() < 20 {
                    nombres.push(format!("{}/{}", ses.file_name().to_string_lossy(), t.file_name().to_string_lossy()));
                }
            }
        }
        json!({"carpetas": n, "bytes": bytes, "ejemplos": nombres, "simulado": l.simular})
    })
    .await;
    match r {
        Ok(v) => ok(v),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
pub struct Abrir {
    que: String,
}

/// Abre en el Explorador / Bloc de notas una ruta FIJA del orquestador (nunca una ruta del cliente).
pub async fn abrir(State(est): State<Compartido>, Json(a): Json<Abrir>) -> Response {
    let (programa, ruta) = match a.que.as_str() {
        "memoria" => ("explorer.exe", est.orq.join("memoria")),
        "orquestador" => ("explorer.exe", est.orq.clone()),
        "log" => ("notepad.exe", est.orq.join("memoria").join("lince.log")),
        _ => return err(StatusCode::BAD_REQUEST, "no se puede abrir eso"),
    };
    match std::process::Command::new(programa).arg(&ruta).spawn() {
        Ok(_) => ok(json!({})),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("no se pudo abrir: {e}")),
    }
}

pub async fn exportar(State(est): State<Compartido>) -> Response {
    ok(json!({"lince": env!("CARGO_PKG_VERSION"), "prefs": est.prefs(), "lince_toml": est.viva.texto()}))
}

#[derive(Deserialize)]
pub struct Importar {
    prefs: Option<Prefs>,
    lince_toml: Option<String>,
}

pub async fn importar(State(est): State<Compartido>, Json(i): Json<Importar>) -> Response {
    if let Some(t) = i.lince_toml
        && let Err(r) = editar_toml(&est, |_| Ok(t)).await {
            return r;
        }
    if let Some(p) = i.prefs {
        if let Err(e) = est.guardar_prefs(p.clone()).await {
            return err(StatusCode::BAD_REQUEST, e);
        }
        crate::rsvp::reconfigurar(&est, &p.rsvp.atajo);
    }
    ok(json!({"requiere_reinicio": true}))
}

/// Devuelve el system prompt ensamblado en tiempo real (más el bloque de protocolo protegido y tokens estimados).
pub async fn prompts_preview(State(est): State<Compartido>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Response {
    let cfg = est.config_fresca();
    let prefs = est.prefs();
    let ses = q.get("sesion").and_then(|id| est.sesion(id));
    let (carpeta, dir_override, mem) = match &ses {
        Some(s) => (s.carpeta.clone(), s.director_modelo(), s.memoria.proyecto_max(prefs.memoria.limite_proyecto).await),
        None => (est.carpeta_defecto.clone(), None, String::new()),
    };
    let dir_cfg = cfg.director_para(dir_override.as_deref());
    let prompt = crate::prompts::ensamblar_director(&cfg, &dir_cfg, &prefs.prompts, &carpeta, &mem, "");
    let protocolo = crate::prompts::protocolo_protegido(cfg.servidor.max_rondas);
    let caracteres = prompt.chars().count();
    ok(json!({
        "prompt": prompt,
        "protocolo": protocolo,
        "caracteres": caracteres,
        "tokens": caracteres.div_ceil(4),
        "director_modelo": dir_cfg.modelo,
        "director_modelo_id": dir_cfg.modelo_id,
    }))
}

/// Borra el session_id del director de una sesión: su próxima llamada empieza de cero.
pub async fn olvidar_director(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Some(s) = est.sesion(&id) else { return StatusCode::NOT_FOUND.into_response() };
    s.director.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
    *s.ultima_cuenta.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    s.memoria.borrar_sesion().await;
    est.persistir_sesiones().await;
    ok(json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> Config {
        Config::desde_texto(
            r##"
            [[modelos]]
            id = "neon"
            nombre = "Neon"
            comando = ["agy"]
            formato = "agy-stream"
            costo = "cuota"
            puede_dirigir = true
            [[modelos]]
            id = "opus"
            nombre = "Opus"
            comando = ["claude"]
            formato = "claude-stream"
            costo = "pago"
            puede_dirigir = true
            [[modelos]]
            id = "haiku"
            nombre = "Haiku"
            comando = ["claude"]
            formato = "claude-stream"
            costo = "pago"
            [director]
            id = "director"
            nombre = "D"
            modelo_id = "neon"
            "##,
        )
        .unwrap()
    }

    #[test]
    fn el_servidor_valida_quien_puede_dirigir() {
        let c = cfg();
        assert!(comprobar_director(&c, "neon", false).is_ok());
        assert!(comprobar_director(&c, "neon", true).is_ok(), "gratis/cuota sí desde el móvil");
        assert_eq!(comprobar_director(&c, "haiku", false).unwrap_err().status(), StatusCode::BAD_REQUEST);
        assert_eq!(comprobar_director(&c, "nope", false).unwrap_err().status(), StatusCode::BAD_REQUEST);
        assert!(comprobar_director(&c, "opus", false).is_ok(), "en el PC un modelo de pago sí");
        assert_eq!(comprobar_director(&c, "opus", true).unwrap_err().status(), StatusCode::FORBIDDEN, "desde el móvil no");
    }
}