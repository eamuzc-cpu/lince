//! Chequeo previo de un sistema (v26-8): lo que haría fallar «Lanzar» se ve en su tarjeta, con la solución, antes de pulsarlo.
use crate::{Compartido, importados, sistemas::Sistema};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::path::{Path as Ruta, PathBuf};

fn item(nombre: &str, ok: bool, aviso: bool, detalle: impl Into<String>, solucion: &str) -> Value {
    json!({"nombre": nombre, "ok": ok, "aviso": aviso, "detalle": detalle.into(), "solucion": solucion})
}

/// ¿El programa existe (ruta o nombre en el PATH)?
fn hay(programa: &str) -> bool {
    Ruta::new(programa).is_file() || crate::robustez::resolver_programa(programa).is_file()
}

/// El `command` de un MCP según su archivo; nunca se leen sus argumentos ni su entorno. `None`: no está definido.
fn comando_mcp(archivo: &Ruta, nombre: &str) -> Option<String> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(archivo).ok()?).ok()?;
    let s = &v["mcpServers"][nombre];
    s.is_object().then(|| s["command"].as_str().unwrap_or_default().to_string())
}

/// Los MCP que pide el sistema y no se pueden arrancar.
fn mcp_caidos(orq: &Ruta, s: &Sistema) -> (Vec<String>, Vec<String>) {
    let mut pedidos: Vec<String> = s.equipo.iter().flat_map(|e| e.mcp.iter().cloned()).collect();
    pedidos.sort();
    pedidos.dedup();
    let del_plugin: Option<PathBuf> = s.importado.as_ref().and_then(|i| i.mcp_config.clone());
    let caidos = pedidos
        .iter()
        .filter(|m| {
            let archivo = del_plugin.clone().unwrap_or_else(|| orq.join("mcp").join(format!("{m}.json")));
            // Sin `command` es un MCP por URL: no hay programa que buscar.
            !comando_mcp(&archivo, m).is_some_and(|c| c.is_empty() || hay(&c))
        })
        .cloned()
        .collect();
    (pedidos, caidos)
}

pub async fn revisar(est: &Compartido, s: &Sistema) -> Value {
    let mut items = vec![];
    let carpeta = s.contrato.carpeta.clone();
    let existe = carpeta.is_dir() && !crate::vigilancia::prohibida(&carpeta, &est.protegidas());
    items.push(item("Carpeta", existe, false, carpeta.display().to_string(), "crea el sistema de nuevo con una carpeta que exista"));
    let c = carpeta.clone();
    let (binarios, bytes) = tokio::task::spawn_blocking(move || importados::pesar(&c)).await.unwrap_or_default();
    let medios = binarios > 200 || bytes > 500 * 1024 * 1024;
    let repo = crate::sombra::es_repo_real(&carpeta);
    let peso = format!("{binarios} archivos de medios ({:.1} GB)", bytes as f64 / 1e9);
    items.push(if medios && !s.en_carpeta && s.escribe {
        item("Tamaño", false, false, peso, "es una carpeta de medios: usa el modo «en tu carpeta» (impórtalo de nuevo)")
    } else {
        item("Tamaño", true, false, peso, "")
    });
    items.push(match (repo, s.en_carpeta, s.escribe) {
        (true, ..) => item("Git", true, false, "es un repo", ""),
        (false, true, _) => item("Git", true, true, "sin git: los checkpoints de texto van aparte, en la memoria de Lince", ""),
        (false, false, true) => item("Git", false, false, "la carpeta no es un repo git", "haz `git init` ahí o lánzalo en solo lectura"),
        (false, false, false) => item("Git", true, true, "sin git (trabaja en solo lectura)", ""),
    });
    if s.escribe && existe && crate::checkpoint::es_repo(&carpeta).await {
        // La foto de la carpeta y la de la raíz del repo (con la que se vigila lo que escriba fuera).
        let raiz = crate::sistemas_run::raiz_de(&carpeta).await.unwrap_or_else(|_| carpeta.clone());
        let mut dirs = vec![carpeta.clone()];
        if raiz != carpeta {
            dirs.push(raiz);
        }
        let (mut mal, mut cuenta) = (vec![], vec![]);
        for d in dirs {
            match crate::checkpoint::contar(&d).await {
                Ok(n) if n <= crate::checkpoint::MAX_ARCHIVOS => cuenta.push(n.to_string()),
                Ok(n) => mal.push(format!("{}: {n} archivos de texto sin seguir", d.display())),
                Err(e) => mal.push(format!("{}: {e}", d.display())),
            }
        }
        items.push(if mal.is_empty() {
            item("Foto", true, false, format!("{} archivos de texto sin seguir", cuenta.join(" y ")), "")
        } else {
            item("Foto", false, false, mal.join(" · "), "agrega a .gitignore lo que no sea trabajo tuyo")
        });
    }
    match crate::sistemas::configuracion(&est.config_fresca(), s) {
        None => items.push(item("Modelos", false, false, "uno de sus modelos ya no está en el catálogo", "cambia el modelo en su ficha")),
        Some(cfg) => {
            let puestos: Vec<_> = std::iter::once(&cfg.director).chain(&cfg.agentes).collect();
            let mut mal: Vec<String> = puestos.iter().filter_map(|a| a.comando.first()).filter(|p| !hay(&p.replace("{orq}", &est.orq.to_string_lossy()))).map(|p| format!("no encuentro «{p}»")).collect();
            mal.extend(crate::saldos::agentes_sin_cuota(est, puestos.iter().copied()).into_values());
            mal.sort();
            mal.dedup();
            let nombres: std::collections::BTreeSet<&str> = puestos.iter().map(|a| a.modelo.as_str()).collect();
            items.push(if mal.is_empty() {
                item("Modelos", true, false, nombres.into_iter().collect::<Vec<_>>().join(", "), "")
            } else {
                item("Modelos", false, false, mal.join(" · "), "instala la CLI, revisa la llave o espera a que se recupere la cuota")
            });
        }
    }
    let (pedidos, caidos) = mcp_caidos(&est.orq, s);
    if !pedidos.is_empty() {
        items.push(if caidos.is_empty() {
            item("MCP", true, false, pedidos.join(", "), "")
        } else {
            item("MCP", false, false, format!("no arrancan: {}", caidos.join(", ")), "revisa su definición en la constelación MCP o quítalo del equipo")
        });
    }
    let p = s.presupuesto.unwrap_or(crate::sistemas::DEFECTO);
    let corto = medios && p.minutos < importados::DE_MEDIOS.minutos;
    items.push(item("Presupuesto", true, corto, format!("{} rondas · {} k tokens · {} min por tarea", p.turnos, p.tokens / 1000, p.minutos), if corto { "producir video toma horas: amplíalo a 240 min" } else { "" }));
    let ok = items.iter().all(|i| i["ok"] == true);
    json!({"ok": ok, "modo": if s.en_carpeta { "carpeta" } else { "copia" }, "items": items})
}

/// Solo desde el PC: no está en `remoto::REMOTAS`.
pub async fn ruta(State(est): State<Compartido>, Path(id): Path<String>) -> Response {
    let Some(s) = crate::sistemas_run::copia_de(&est, &id) else { return StatusCode::NOT_FOUND.into_response() };
    Json(revisar(&est, &s).await).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sistemas::Sub;

    #[test]
    fn un_mcp_sin_definicion_o_con_programa_que_no_existe_cuenta_como_caido() {
        let orq = std::env::temp_dir().join(format!("lince-chequeo-{}-{}", std::process::id(), crate::eventos::ahora_ms()));
        std::fs::create_dir_all(orq.join("mcp")).unwrap();
        let def = |m: &str, cmd: &str| std::fs::write(orq.join("mcp").join(format!("{m}.json")), format!(r#"{{"mcpServers":{{"{m}":{{"command":"{cmd}"}}}}}}"#)).unwrap();
        def("vivo", "git");
        def("muerto", "programa-que-no-existe-xyz");
        let s = Sistema { equipo: vec![Sub { mcp: vec!["vivo".into(), "muerto".into(), "fantasma".into()], ..Sub::default() }], ..Sistema::default() };
        assert_eq!(mcp_caidos(&orq, &s).1, ["fantasma", "muerto"]);
        let _ = std::fs::remove_dir_all(&orq);
    }
}
