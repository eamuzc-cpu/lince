//! API de la constelación de memoria (v19). Es LECTURA de toda la bóveda: nada de esto está en `remoto::REMOTAS` (el móvil no la ve).
use crate::{Compartido, constelacion, constelacion_graphify, constelacion_historial, constelacion_layout};
use constelacion_layout::Recorte;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;
use std::{path::PathBuf, sync::Arc};

fn err(c: StatusCode, m: impl Into<String>) -> Response {
    (c, m.into()).into_response()
}

#[derive(Deserialize, Default)]
pub struct ArchivosQ {
    /// `boveda` (la carpeta por defecto de Lince, sin Lince) o `pestana` (la carpeta de esta pestaña).
    alcance: Option<String>,
    /// Con `alcance=ruta`: la carpeta raíz que elegiste.
    ruta: Option<String>,
    /// `1`: incluir los `.md` de terceros (changelogs y docs vendored).
    terceros: Option<u8>,
    /// `1`: volver a leer el disco antes de responder (botón «Refrescar» o un archivo nuevo).
    refrescar: Option<u8>,
    /// Máximo de notas dibujadas (0 o ausente: todas).
    max: Option<usize>,
    /// Rutas relativas (una por línea) que deben entrar aunque haya máximo: las que se pidieron en el buscador.
    fijar: Option<String>,
}

/// La constelación de Archivos: el diseño cerebral completo, desde RAM (o `calentando: true` si aún no hay índice).
pub async fn archivos(State(est): State<Compartido>, Path(id): Path<String>, Query(q): Query<ArchivosQ>) -> Response {
    let Some(ses) = est.sesion(&id) else { return err(StatusCode::NOT_FOUND, "sesión desconocida") };
    let pestana = q.alcance.as_deref() != Some("boveda");
    let raiz = match raiz_de(&est, &ses, q.alcance.as_deref(), q.ruta.as_deref()) { Ok(r) => r, Err(e) => return e };
    let terceros = q.terceros == Some(1);
    if q.refrescar == Some(1) {
        // Un refresco pedido a mano no se conforma con uno que ya iba en marcha (pudo empezar antes del cambio): lo espera.
        for _ in 0..100 {
            if !est.constelacion.ocupado(&raiz) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        let _ = constelacion::refrescar(&est, &raiz).await;
    }
    let entrada = match est.constelacion.indice(&raiz) {
        Some((cuando, r)) => {
            if cuando.elapsed() > constelacion::FRESCO {
                // Se sirve lo que hay y se refresca detrás: nunca se hace esperar al usuario.
                let (e2, r2) = (est.clone(), raiz.clone());
                tokio::spawn(async move {
                    let _ = constelacion::refrescar(&e2, &r2).await;
                });
            }
            r
        }
        None => {
            // La primera vez: la bóveda por defecto ya viene calentándose; otra carpeta se indexa ahora.
            if !pestana {
                let (e2, r2) = (est.clone(), raiz.clone());
                tokio::spawn(async move {
                    let _ = constelacion::refrescar(&e2, &r2).await;
                });
                return Json(json!({"calentando": true, "alcance": "boveda"})).into_response();
            }
            match constelacion::refrescar(&est, &raiz).await {
                Ok(r) => r,
                // Otro pedido la está indexando ahora mismo: que vuelva a preguntar.
                Err(e) if e == "calentando" => return Json(json!({"calentando": true, "alcance": "pestana"})).into_response(),
                Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, e),
            }
        }
    };
    let recorte = recorte_de(&ses, &raiz, q.max.unwrap_or(0), q.fijar.as_deref().unwrap_or(""));
    let Some(cuerpo) = armar(&est, &raiz, entrada, terceros, pestana, recorte).await else { return err(StatusCode::INTERNAL_SERVER_ERROR, "no se pudo armar la constelación") };
    ([(header::CONTENT_TYPE, "application/json")], cuerpo.as_str().to_owned()).into_response()
}

/// Qué es relevante para esta pestaña: su proyecto dentro de la bóveda y lo que sus agentes tocaron.
fn recorte_de(ses: &crate::sesiones::Sesion, raiz: &std::path::Path, max: usize, fijar: &str) -> Recorte {
    if max == 0 {
        return Recorte::default();
    }
    let max = max.max(100);
    let proyecto = ses.carpeta.strip_prefix(raiz).ok().and_then(|r| r.components().next()).map(|c| c.as_os_str().to_string_lossy().into_owned());
    let tocadas = ses.tocados.lock().unwrap_or_else(std::sync::PoisonError::into_inner).keys().map(|r| constelacion_layout::clave_abs(&ses.carpeta.join(r).to_string_lossy())).collect();
    let fijas = fijar.lines().take(50).map(|l| l.trim().replace('\\', "/").to_lowercase()).filter(|l| !l.is_empty()).collect();
    Recorte { max, proyecto, tocadas, fijas }
}

/// El diseño ya serializado de un índice (de la caché en RAM si ese mismo índice ya se armó). Lo tocado no entra en la clave:
/// así una edición de un agente no reordena el cerebro hasta que cambie el índice.
pub async fn armar(est: &Compartido, raiz: &std::path::Path, entrada: Arc<constelacion::Resultado>, terceros: bool, pestana: bool, recorte: Recorte) -> Option<Arc<String>> {
    let llave = (raiz.to_string_lossy().to_lowercase(), terceros);
    let version = entrada.version;
    let mut fijas: Vec<&str> = recorte.fijas.iter().map(String::as_str).collect();
    fijas.sort_unstable();
    let variante = format!("{}|{}|{}", recorte.max, recorte.proyecto.as_deref().unwrap_or(""), fijas.join("|"));
    let cacheado = est.constelacion.disenos.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&llave).filter(|(p, v, _)| *p == version && *v == variante).map(|(_, _, s)| s.clone());
    if cacheado.is_some() {
        return cacheado;
    }
    let r2 = raiz.to_string_lossy().into_owned();
    let armado = tokio::task::spawn_blocking(move || {
        let (visibles, ocultas) = constelacion_layout::recortar(&entrada.archivos, terceros, &recorte);
        let d = constelacion_layout::disponer_de(&entrada.archivos, &visibles, &entrada.menciones);
        let mut v = constelacion_layout::a_json(&d, &entrada.archivos, &r2);
        v["ocultas"] = constelacion_layout::ocultas_json(&entrada.archivos, &ocultas);
        v["ok"] = json!(true);
        v["alcance"] = json!(if pestana { "pestana" } else { "boveda" });
        v["raiz"] = json!(r2);
        v["recortada"] = json!(entrada.recortada);
        v["recortados"] = json!(entrada.recortados.iter().map(|(p, n, hay)| json!({"p": p, "n": n, "hay": hay})).collect::<Vec<_>>());
        v["sin_acceso"] = json!(entrada.sin_acceso);
        v["total"] = json!(visibles.len() + ocultas.len());
        v["obsidian"] = json!(crate::obsidian::bovedas().iter().map(|b| b.to_string_lossy().into_owned()).collect::<Vec<_>>());
        v.to_string()
    })
    .await
    .ok()?;
    let s = Arc::new(armado);
    est.constelacion.disenos.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(llave, (version, variante, s.clone()));
    Some(s)
}

#[derive(Deserialize)]
pub struct DocQ {
    ruta: String,
}

/// Un documento de la bóveda tras pasar todas las barreras (`constelacion::leer_documento`).
async fn leer(est: &Compartido, ruta: String) -> Result<constelacion::Documento, Response> {
    let mut bases: Vec<PathBuf> = vec![est.carpeta_defecto.clone()];
    bases.extend(est.lista().iter().map(|s| s.carpeta.clone()));
    let datos = std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("Lince")).unwrap_or_default();
    let orq = crate::fs::normalizar(&est.orq).unwrap_or_else(|| est.orq.clone());
    let pestana_en_lince = est.lista().iter().any(|s| {
        let c = crate::fs::normalizar(&s.carpeta).unwrap_or_else(|| s.carpeta.clone());
        c == orq || c.starts_with(&orq)
    });
    match tokio::task::spawn_blocking(move || constelacion::leer_documento(&bases, &orq, &datos, pestana_en_lince, &ruta)).await {
        Ok(Ok(d)) => Ok(d),
        Ok(Err((c, m))) => Err(err(StatusCode::from_u16(c).unwrap_or(StatusCode::BAD_REQUEST), m)),
        Err(_) => Err(err(StatusCode::INTERNAL_SERVER_ERROR, "error leyendo")),
    }
}

/// Un `.md` entero para el lector (solo texto, ≤500 KB, redactado, dentro de la bóveda o de una pestaña abierta).
pub async fn archivo(State(est): State<Compartido>, Query(q): Query<DocQ>) -> Response {
    match leer(&est, q.ruta).await {
        Ok(d) => Json(d).into_response(),
        Err(r) => r,
    }
}

/// La raíz del cerebro: la bóveda, la carpeta de la pestaña o una carpeta que elegiste (`ruta`: debe existir y no ser la raíz de un disco).
fn raiz_de(est: &crate::Estado, ses: &crate::sesiones::Sesion, alcance: Option<&str>, ruta: Option<&str>) -> Result<std::path::PathBuf, Response> {
    match alcance {
        Some("pestana") => Ok(ses.carpeta.clone()),
        Some("ruta") => {
            let p = crate::fs::normalizar(std::path::Path::new(ruta.unwrap_or_default().trim())).filter(|p| p.is_dir());
            let p = p.ok_or_else(|| err(StatusCode::BAD_REQUEST, "esa carpeta no existe"))?;
            if p.parent().is_none() {
                return Err(err(StatusCode::BAD_REQUEST, "elige una carpeta, no un disco entero"));
            }
            Ok(p)
        }
        _ => Ok(est.carpeta_defecto.clone()),
    }
}

// ---------- Graphify ----------

#[derive(Deserialize, Default)]
pub struct GraphifyQ {
    alcance: Option<String>,
    ruta: Option<String>,
    /// Carpeta del grafo (relativa a la raíz): pide el detalle (nivel 1) de ese grafo.
    grafo: Option<String>,
}

/// Sin `grafo`: el resumen (nivel 0) de todos los grafos de la bóveda. Con `grafo`: sus comunidades y conceptos (nivel 1).
pub async fn graphify(State(est): State<Compartido>, Path(id): Path<String>, Query(q): Query<GraphifyQ>) -> Response {
    let Some(ses) = est.sesion(&id) else { return err(StatusCode::NOT_FOUND, "sesión desconocida") };
    let raiz = match raiz_de(&est, &ses, q.alcance.as_deref(), q.ruta.as_deref()) { Ok(r) => r, Err(e) => return e };
    let llave = raiz.to_string_lossy().to_lowercase();
    if q.grafo.is_none() {
        let cacheado = est.constelacion.grafos.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&llave).filter(|(t, _)| t.elapsed() < constelacion::FRESCO).map(|(_, s)| s.clone());
        if let Some(s) = cacheado {
            return ([(header::CONTENT_TYPE, "application/json")], s.as_str().to_owned()).into_response();
        }
    }
    let excluidas = constelacion::excluidas(&est, &raiz);
    let db = est.orq.join("memoria").join("lince.db");
    let resumen = q.grafo.is_none();
    let pedido = q.grafo;
    let r = tokio::task::spawn_blocking(move || -> Result<serde_json::Value, (StatusCode, String)> {
        let todos = constelacion_graphify::buscar(&raiz, &excluidas);
        let informe = |e: &constelacion_graphify::Encontrado| constelacion_graphify::informe(e).map(|r| r.to_string_lossy().into_owned());
        let carpeta_abs = |c: &str| if c.is_empty() { raiz.to_string_lossy().into_owned() } else { format!("{}\\{}", raiz.to_string_lossy().trim_end_matches('\\'), c.replace('/', "\\")) };
        if let Some(carpeta) = pedido {
            // Solo un grafo de los encontrados: la ruta nunca sale del cliente.
            let Some(e) = todos.iter().find(|e| e.carpeta == carpeta) else { return Err((StatusCode::NOT_FOUND, "ese grafo no existe".into())) };
            let bytes = std::fs::metadata(&e.grafo)
                .ok()
                .filter(|m| m.len() <= constelacion_graphify::MAX_GRAFO)
                .and_then(|_| std::fs::read(&e.grafo).ok())
                .ok_or((StatusCode::PAYLOAD_TOO_LARGE, "graph.json ilegible o de más de 64 MB".to_string()))?;
            let d = constelacion_graphify::detallar(&bytes).map_err(|x| (StatusCode::UNPROCESSABLE_ENTITY, x))?;
            return Ok(json!({"proyecto": e.proyecto, "carpeta": e.carpeta, "base": carpeta_abs(&e.carpeta), "informe": informe(e), "detalle": d}));
        }
        let mut grafos = vec![];
        let mut avisos = vec![];
        for e in &todos {
            match constelacion_graphify::resumen_cacheado(&db, e) {
                Ok((r, _)) => grafos.push(json!({"proyecto": e.proyecto, "carpeta": e.carpeta, "base": carpeta_abs(&e.carpeta), "informe": informe(e), "resumen": r})),
                Err(x) => avisos.push(format!("{}: {x}", e.carpeta)),
            }
        }
        Ok(json!({"grafos": grafos, "avisos": avisos}))
    })
    .await;
    match r {
        Ok(Ok(v)) => {
            if resumen {
                est.constelacion.grafos.lock().unwrap_or_else(std::sync::PoisonError::into_inner).insert(llave, (std::time::Instant::now(), Arc::new(v.to_string())));
            }
            Json(v).into_response()
        }
        Ok(Err((c, m))) => err(c, m),
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "error leyendo el grafo"),
    }
}

// ---------- Obsidian ----------

#[derive(Deserialize)]
pub struct AbrirIn {
    ruta: String,
}

/// Abre una nota en Obsidian (o con el programa por defecto). Solo desde el PC: no está en `remoto::REMOTAS`. La ruta pasa las
/// mismas barreras que la lectura y tiene que ser un `.md`.
pub async fn obsidian_abrir(State(est): State<Compartido>, Json(b): Json<AbrirIn>) -> Response {
    let real = match leer(&est, b.ruta).await {
        Ok(d) => PathBuf::from(d.ruta),
        Err(r) => return r,
    };
    if !real.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")) {
        return err(StatusCode::UNSUPPORTED_MEDIA_TYPE, "solo notas .md");
    }
    let (modo, argumento) = crate::obsidian::orden(&real, &crate::obsidian::bovedas());
    match crate::obsidian::abrir(&argumento) {
        Ok(()) => Json(json!({"modo": modo})).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, format!("no se pudo abrir: {e}")),
    }
}
// ---------- Memoria ----------

/// El cerebro de Memoria: lo mismo que lista el panel de Memoria (mismas rutas permitidas), ya redactado. Solo desde el PC.
pub async fn memoria(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Some(ses) = est.sesion(&id) else { return err(StatusCode::NOT_FOUND, "sesión desconocida") };
    let (propios, globales) = ses.memoria.hechos().await;
    let entrada = crate::constelacion_memoria::Entrada {
        home: est.home.clone(),
        carpeta: ses.carpeta.clone(),
        orq: est.orq.clone(),
        proyecto: propios,
        globales,
        tareas: ses.memoria.listar_tareas().await,
    };
    let db = est.orq.join("memoria").join("lince.db");
    let raiz = ses.carpeta.to_string_lossy().into_owned();
    let r = tokio::task::spawn_blocking(move || {
        // Sin base (o ilegible) el cerebro sale igual, sin el puente a la conversación.
        let mut convs = constelacion_historial::conversaciones(&db).unwrap_or_default();
        convs.sort_by_key(|c| c.actualizada);
        let convs: Vec<(String, String)> = convs.into_iter().map(|c| (c.sesion, c.id)).collect();
        crate::constelacion_memoria::armar(&crate::constelacion_memoria::recolectar(&entrada), &convs, &raiz)
    })
    .await;
    match r {
        Ok(v) => Json(v).into_response(),
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "error leyendo la memoria"),
    }
}

// ---------- Herramientas (MCP) ----------

/// Cuántas veces se usó cada herramienta MCP: `{servidor: [{nombre, usos}]}`. Solo nombres, nunca argumentos.
pub async fn mcp(State(est): State<Compartido>) -> Response {
    let db = est.orq.join("memoria").join("lince.db");
    let r = tokio::task::spawn_blocking(move || constelacion_historial::usos_mcp(&db).unwrap_or_default()).await;
    match r {
        Ok(v) => Json(json!({"herramientas": v})).into_response(),
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "error leyendo los usos"),
    }
}

// ---------- Historial ----------

/// La constelación de Historial: conversaciones de `lince.db` y hechos de cada proyecto. Solo desde el PC.
pub async fn historial(State(est): State<Compartido>) -> Response {
    let db = est.orq.join("memoria").join("lince.db");
    let global = est.orq.join("memoria").join("global.md");
    let abiertas: Vec<String> = est.lista().iter().map(|s| s.conversacion()).collect();
    let carpetas_abiertas: Vec<String> = est.lista().iter().map(|s| s.carpeta.to_string_lossy().into_owned()).collect();
    let e2 = est.clone();
    let r = tokio::task::spawn_blocking(move || -> Result<String, String> {
        e2.db.vaciar(); // lo último que se dijo también se ve (puede esperar al escritor: nunca en el hilo async)
        let convs = constelacion_historial::conversaciones(&db).map_err(|e| e.to_string())?;
        let mut carpetas: Vec<String> = convs.iter().map(|c| c.carpeta.clone()).chain(carpetas_abiertas).collect();
        carpetas.sort_by_key(|c| c.to_lowercase());
        carpetas.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        let hechos = constelacion_historial::hechos(&carpetas, &global);
        Ok(constelacion_historial::disponer(&convs, &hechos, &abiertas).to_string())
    })
    .await;
    match r {
        Ok(Ok(s)) => ([(header::CONTENT_TYPE, "application/json")], s).into_response(),
        Ok(Err(e)) => err(StatusCode::INTERNAL_SERVER_ERROR, e),
        Err(_) => err(StatusCode::INTERNAL_SERVER_ERROR, "error leyendo el historial"),
    }
}