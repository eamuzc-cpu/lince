//! «Duelo de modelos» (v25): la misma petición corta a dos modelos gratis en paralelo, cada uno en su copia aparte (un
//! `git worktree` temporal). Tu carpeta no se toca hasta que eliges uno; entonces se integra con fusión de tres vías y queda
//! un checkpoint para «Deshacer». Las copias se quitan al terminar: del resultado solo se guarda su commit.
use crate::{Compartido, checkpoint, config::AgenteCfg, sesiones::Sesion};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::{Path as Ruta, PathBuf},
    sync::{Arc, LazyLock, Mutex, PoisonError},
    time::Instant,
};

const MAX_PEDIDO: usize = 2000;
const MAX_TEXTO: usize = 6000;
const MAX_DIFF: usize = 30_000;

struct Duelo {
    sesion: String,
    base: String,
    /// El commit con lo que dejó cada uno; `None` si falló o no cambió nada.
    fines: [Option<String>; 2],
}

/// Duelos esperando que elijas. En RAM: al cerrar Lince se pierden y no queda nada que limpiar.
static DUELOS: LazyLock<Mutex<HashMap<String, Duelo>>> = LazyLock::new(Mutex::default);

fn duelos() -> std::sync::MutexGuard<'static, HashMap<String, Duelo>> {
    DUELOS.lock().unwrap_or_else(PoisonError::into_inner)
}

fn err(c: StatusCode, m: impl Into<String>) -> Response {
    (c, Json(json!({"error": m.into()}))).into_response()
}

/// Los modelos que pueden competir: los mismos que sirven para el borrador gratis.
pub async fn modelos(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    if est.sesion(&id).is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let cfg = est.config_fresca();
    let v: Vec<Value> = crate::borrador::candidatos(&cfg, "")
        .iter()
        .map(|m| json!({"id": m.id, "nombre": if m.etiqueta.is_empty() { &m.nombre } else { &m.etiqueta }}))
        .collect();
    Json(json!({"modelos": v})).into_response()
}

#[derive(Deserialize)]
pub struct Reto {
    pedido: String,
    modelos: [String; 2],
}

pub async fn competir(State(est): State<Compartido>, Path(id): Path<String>, Json(q): Json<Reto>) -> Response {
    let Some(ses) = est.sesion(&id) else { return StatusCode::NOT_FOUND.into_response() };
    // En una tarea propia: si cierras la ventana, las copias se limpian igual.
    match tokio::spawn(correr(est, ses, q)).await {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => err(StatusCode::BAD_REQUEST, e),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn correr(est: Compartido, ses: Arc<Sesion>, q: Reto) -> Result<Value, String> {
    let pedido = q.pedido.trim().to_string();
    if pedido.is_empty() || pedido.chars().count() > MAX_PEDIDO {
        return Err(format!("la petición va de 1 a {MAX_PEDIDO} caracteres"));
    }
    if q.modelos[0] == q.modelos[1] {
        return Err("elige dos modelos distintos".into());
    }
    let cfg = est.config_fresca();
    let puesto = cfg.agentes.iter().find(|a| !a.solo_lectura).ok_or("ningún puesto de tu equipo puede editar")?;
    let gratis = crate::borrador::candidatos(&cfg, "");
    let rivales: Vec<AgenteCfg> = q
        .modelos
        .iter()
        .map(|m| {
            let m = gratis.iter().find(|x| x.id == *m).ok_or("solo compiten modelos gratis que puedan editar")?;
            let mut a = cfg.resolver_con_modelo(puesto, &m.id, false).ok_or("no se pudo preparar el modelo")?;
            a.respaldo_id = None;
            Ok::<_, String>(a)
        })
        .collect::<Result<_, _>>()?;
    if !checkpoint::es_repo(&ses.carpeta).await {
        return Err("el duelo necesita que la carpeta sea un repositorio git".into());
    }
    let raiz = crate::sistemas_run::raiz_de(&ses.carpeta).await?;
    let dentro = ses.carpeta.strip_prefix(&raiz).map_err(|_| "la carpeta no está dentro del repo")?.to_path_buf();
    let base = checkpoint::foto(&raiz, &est.temporales(), "base del duelo").await?;
    let id = format!("d{}", crate::eventos::ahora_ms());
    let rival = |i: usize| competidor(&est, &ses, &rivales[i], &pedido, &raiz, &dentro, &base, format!("{id}-{i}"));
    let (a, b) = tokio::join!(rival(0), rival(1));
    // Si algo escribió en tu carpeta por una ruta absoluta (o fuiste tú), que se sepa.
    if !ses.ocupado()
        && let Ok(despues) = checkpoint::foto(&raiz, &est.temporales(), "tras el duelo").await
        && checkpoint::cambios(&raiz, &base, &despues).await.is_ok_and(|v| !v.is_empty())
    {
        ses.bus.emitir(json!({"t":"chat","de":"sistema","texto":"Tu carpeta cambió mientras competían los modelos del duelo: revisa la pestaña Cambios."}));
    }
    duelos().insert(id.clone(), Duelo { sesion: ses.id.clone(), base: base.clone(), fines: [a.1, b.1] });
    Ok(json!({"id": id, "resultados": [a.0, b.0]}))
}

#[allow(clippy::too_many_arguments)]
async fn competidor(est: &Compartido, ses: &Arc<Sesion>, a: &AgenteCfg, pedido: &str, raiz: &Ruta, dentro: &Ruta, base: &str, sid: String) -> (Value, Option<String>) {
    let inicio = Instant::now();
    let copia = std::env::temp_dir().join("lince-wt").join(&sid);
    let r = en_la_copia(est, ses, a, pedido, raiz, &copia, dentro, base, &sid).await;
    crate::sistemas_run::quitar_copia(raiz.to_path_buf(), copia.to_string_lossy().into_owned()).await;
    let _ = std::fs::remove_dir_all(est.orq.join("memoria").join("sesiones").join(&sid));
    let (ok, motivo, texto, diff, archivos, fin) = match r {
        Ok(h) => (true, String::new(), h.texto, h.diff, h.archivos, h.fin),
        Err(e) => (false, e, String::new(), String::new(), vec![], None),
    };
    let limpio = |t: &str, tope: usize| crate::secretos::redactar(t).chars().take(tope).collect::<String>();
    let v = json!({"modelo": a.modelo_id, "nombre": a.modelo, "ok": ok, "motivo": limpio(&motivo, 400), "texto": limpio(&texto, MAX_TEXTO),
        "diff": limpio(&diff, MAX_DIFF), "archivos": archivos, "segundos": inicio.elapsed().as_secs()});
    (v, fin)
}

struct Hecho {
    texto: String,
    diff: String,
    archivos: Vec<String>,
    fin: Option<String>,
}

#[allow(clippy::too_many_arguments)]
async fn en_la_copia(est: &Compartido, ses: &Arc<Sesion>, a: &AgenteCfg, pedido: &str, raiz: &Ruta, copia: &Ruta, dentro: &Ruta, base: &str, sid: &str) -> Result<Hecho, String> {
    if crate::vigilancia::prohibida(copia, &est.protegidas()) {
        return Err("la carpeta temporal está protegida".into());
    }
    if let Some(m) = crate::saldos::agentes_sin_cuota(est, [a]).remove(&a.id) {
        return Err(m);
    }
    std::fs::create_dir_all(copia.parent().unwrap_or(copia)).map_err(|e| e.to_string())?;
    crate::git::git_env(raiz, &["worktree", "add", "--detach", &copia.to_string_lossy(), base], &[], 300).await?;
    let trabajo: PathBuf = copia.join(dentro);
    std::fs::create_dir_all(&trabajo).map_err(|e| e.to_string())?;
    let trabajo = crate::fs::normalizar(&trabajo).unwrap_or(trabajo);
    // Una sesión suelta: su registro no va a ninguna pestaña y el agente trabaja dentro de la copia.
    let aparte = Sesion::nueva(&est.orq, sid.to_string(), "duelo".into(), trabajo, Default::default());
    let prompt = crate::prompts::render_trabajador(&est.prefs().prompts, a, pedido);
    let archivo = if crate::agente::por_archivo(a) { Some(aparte.memoria.guardar_tarea("duelo", "pedido.md", &prompt).await.map_err(|e| format!("{e:#}"))?) } else { None };
    let args = crate::agente::armar(a, &est.orq, None, archivo.as_deref());
    let largo = prompt.chars().count();
    let mut r = crate::director::correr_rotando(est, &aparte, a, args, archivo.is_none().then_some(prompt), None).await;
    crate::director::contabilizar(est, ses, a, &mut r, largo).await;
    if !r.ok {
        return Err(r.motivo);
    }
    let fin = checkpoint::foto(copia, &est.temporales(), "resultado del duelo").await?;
    let archivos: Vec<String> = checkpoint::cambios(raiz, base, &fin).await?.into_iter().map(|x| x.ruta).collect();
    let diff = checkpoint::diff_texto(raiz, base, &fin, false, None).await?;
    Ok(Hecho { texto: r.texto, diff, fin: (!archivos.is_empty()).then_some(fin), archivos })
}

#[derive(Deserialize)]
pub struct Eleccion {
    indice: usize,
}

pub async fn aplicar(State(est): State<Compartido>, Path((id, duelo)): Path<(String, String)>, Json(q): Json<Eleccion>) -> Response {
    let Some(ses) = est.sesion(&id) else { return StatusCode::NOT_FOUND.into_response() };
    let elegido = duelos().get(&duelo).filter(|d| d.sesion == id).and_then(|d| Some((d.base.clone(), d.fines.get(q.indice)?.clone()?)));
    let Some((base, fin)) = elegido else { return err(StatusCode::CONFLICT, "ese resultado ya no está disponible") };
    match integrar(&est, &ses, &base, &fin).await {
        Ok(avisos) => {
            duelos().remove(&duelo);
            ses.bus.emitir(json!({"t":"chat","de":"sistema","texto":"Apliqué el resultado elegido del duelo; puedes deshacerlo en la pestaña Cambios."}));
            Json(json!({"avisos": avisos})).into_response()
        }
        Err(e) => err(StatusCode::CONFLICT, e),
    }
}

/// Fusión de tres vías entre la foto de partida, tu carpeta de ahora y el resultado elegido: todo o nada, sin tocar tu índice.
async fn integrar(est: &Compartido, ses: &Sesion, base: &str, fin: &str) -> Result<Vec<String>, String> {
    let raiz = crate::sistemas_run::raiz_de(&ses.carpeta).await?;
    let _exclusivo = est.sistemas.candado(&raiz).await.write_owned().await;
    let tmp = est.temporales();
    let ahora = checkpoint::foto(&raiz, &tmp, "antes de aplicar el duelo").await?;
    let comun = format!("--merge-base={base}");
    let arbol = crate::git::git_env(&raiz, &["merge-tree", "--write-tree", &comun, &ahora, fin], &[], 120)
        .await
        .map_err(|_| "conflicto: cambiaste lo mismo que el modelo; no apliqué nada".to_string())?;
    let arbol = arbol.lines().next().unwrap_or_default().to_string();
    let archivos = checkpoint::cambios(&raiz, &arbol, &ahora).await?;
    let punto = checkpoint::abrir(&ses.carpeta, &tmp, &ses.id, "duelo de modelos").await.ok();
    let r = checkpoint::devolver(&raiz, &arbol, &archivos).await?;
    if let Some(n) = punto {
        let _ = checkpoint::cerrar(&ses.carpeta, &tmp, &ses.id, n).await;
    }
    Ok(r.avisos)
}

pub async fn descartar(Path((id, duelo)): Path<(String, String)>) -> StatusCode {
    let mut d = duelos();
    if d.get(&duelo).is_some_and(|x| x.sesion == id) {
        d.remove(&duelo);
    }
    StatusCode::NO_CONTENT
}
