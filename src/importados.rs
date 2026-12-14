//! v26 §7: un agente que ya tienes instalado (Claude o agy) convertido en sistema persistente. Aquí lo que no ejecuta nada:
//! armar el sistema a partir de lo detectado y vestir cada puesto con su definición real y sus MCP.
use crate::{
    config::{AgenteCfg, Config, Formato, ModeloCfg},
    importar::{Definicion, Importable},
    sistemas::{self, Importado, Sistema, Sub},
};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Pedido {
    pub sesion: String,
    pub nombre: String,
    /// Id del catálogo para el director (y sus subagentes). Vacío: se elige según dónde esté definido.
    pub modelo: Option<String>,
    /// Carpeta donde trabaja (absoluta, o relativa a la de la pestaña). Vacía: la de la pestaña.
    pub carpeta: String,
    pub escribe: bool,
    /// Nombre del sistema; vacío: el del agente.
    pub titulo: String,
    /// MCP definidos en Lince (`mcp/*.json`), aunque ningún puesto tuyo los tenga asignados. No lo manda la UI.
    #[serde(skip)]
    pub mcp_definidos: Vec<String>,
}

/// El modelo por defecto según dónde esté definido: el del principal si es de la misma familia y dirige.
fn modelo_para<'a>(cfg: &'a Config, imp: &Importable, pedido: Option<&str>) -> Result<&'a ModeloCfg, String> {
    if let Some(p) = pedido.map(str::trim).filter(|p| !p.is_empty()) {
        let m = cfg.modelo(p).ok_or_else(|| format!("el modelo «{p}» no está en el catálogo"))?;
        return if m.puede_dirigir { Ok(m) } else { Err(format!("«{p}» no puede dirigir")) };
    }
    let familia = if imp.claude { Formato::ClaudeStream } else { Formato::AgyStream };
    let sirve = |m: &&ModeloCfg| m.puede_dirigir && m.formato == familia;
    cfg.director
        .modelo_id
        .as_deref()
        .and_then(|id| cfg.modelo(id))
        .filter(sirve)
        .or_else(|| cfg.modelos.iter().find(sirve))
        .or_else(|| cfg.modelos.iter().find(|m| m.puede_dirigir))
        .ok_or_else(|| "ningún modelo del catálogo puede dirigir".to_string())
}

/// ¿Su definición le deja escribir? (sin lista de herramientas, todas).
fn escribe_segun(d: &Definicion) -> bool {
    d.herramientas.is_empty() || d.herramientas.iter().any(|h| matches!(h.trim(), "Edit" | "Write" | "*"))
}

/// Producir video toma horas: el presupuesto de código (45 min) no alcanza para una pieza.
pub const DE_MEDIOS: sistemas::Presupuesto = sistemas::TOPES;

/// (binarios, bytes de binarios) de la carpeta, mirando como mucho 20.000 entradas.
pub fn pesar(carpeta: &Path) -> (usize, u64) {
    let (mut n, mut bytes, mut vistas) = (0, 0, 0);
    let mut pila = vec![carpeta.to_path_buf()];
    while let Some(d) = pila.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            vistas += 1;
            if vistas > 20_000 {
                return (n, bytes);
            }
            let ruta = e.path();
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                if !matches!(e.file_name().to_str(), Some(".git" | "node_modules" | ".venv" | "target")) {
                    pila.push(ruta);
                }
            } else if ruta.extension().and_then(|x| x.to_str()).is_some_and(|x| crate::checkpoint::BINARIOS.iter().any(|b| x.eq_ignore_ascii_case(b))) {
                n += 1;
                bytes += m.len();
            }
        }
    }
    (n, bytes)
}

/// ¿Carpeta de medios/producción? Muchos binarios: la copia aparte no los llevaría y la foto no puede guardarlos.
/// Una carpeta recién creada aún no tiene peso: se declara con un archivo `.lince-medios`.
pub fn de_medios(carpeta: &Path) -> bool {
    if carpeta.join(".lince-medios").is_file() {
        return true;
    }
    let (n, bytes) = pesar(carpeta);
    n > 200 || bytes > 500 * 1024 * 1024
}

/// Lo que va entre comillas invertidas.
fn citas(texto: &str) -> impl Iterator<Item = &str> {
    texto.split('`').skip(1).step_by(2).map(str::trim).filter(|c| !c.is_empty() && c.len() < 200 && !c.contains('\n'))
}

/// El flujo real de un agente: su definición y las guías `.md` que cita (y las que citan esas), dentro de la carpeta del
/// encargo o de su carpeta madre. Devuelve las guías que cita ÉL (las que hay que leer) y todo el texto junto.
fn flujo(definicion: &Path, carpeta: &Path) -> (Vec<PathBuf>, String) {
    let tope = carpeta.parent().unwrap_or(carpeta);
    let mut texto = std::fs::read_to_string(definicion).unwrap_or_default();
    let (mut guias, mut leidas): (Vec<PathBuf>, Vec<PathBuf>) = (vec![], vec![]);
    // Por niveles: primero lo que cita la definición.
    let mut cola: std::collections::VecDeque<(String, bool)> = citas(&texto).map(|c| (c.to_string(), true)).collect();
    while let Some((c, directa)) = cola.pop_front() {
        if leidas.len() >= 20 || !c.to_lowercase().ends_with(".md") {
            continue;
        }
        let rel = c.replace('\\', "/");
        let nombre = rel.rsplit('/').next().unwrap_or_default().to_string();
        let hallada = [carpeta.join(&rel), tope.join(&rel), carpeta.join(&nombre)]
            .into_iter()
            .filter_map(|r| crate::fs::normalizar(&r))
            .find(|r| r.is_file() && r.starts_with(tope) && r.metadata().is_ok_and(|m| m.len() <= 200 * 1024));
        let Some(r) = hallada else { continue };
        if leidas.contains(&r) {
            continue;
        }
        let t = std::fs::read_to_string(&r).unwrap_or_default();
        cola.extend(citas(&t).map(|c| (c.to_string(), false)));
        texto.push('\n');
        texto.push_str(&t);
        if directa {
            guias.push(r.clone());
        }
        leidas.push(r);
    }
    guias.sort();
    (guias, texto)
}

/// El sistema (sin id, posición ni pestaña) a partir de un agente instalado. `instalados`: de ahí salen los agentes que su
/// flujo nombra.
pub fn armar(cfg: &Config, imp: &Importable, instalados: &[Importable], p: &Pedido, base: &Path, protegidas: &[PathBuf]) -> Result<Sistema, String> {
    let pedida = Path::new(p.carpeta.trim());
    let cruda = if pedida.as_os_str().is_empty() { base.to_path_buf() } else { base.join(pedida) };
    let carpeta = crate::fs::normalizar(&cruda).filter(|c| c.is_dir()).ok_or("la carpeta no existe")?;
    if crate::vigilancia::prohibida(&carpeta, protegidas) {
        return Err("esa carpeta está protegida".into());
    }
    let m = modelo_para(cfg, imp, p.modelo.as_deref())?;
    let escribe = p.escribe && cfg.activos().any(|a| !a.solo_lectura);
    let mut definiciones = BTreeMap::from([("director".to_string(), imp.director.ruta.clone())]);
    let medios = de_medios(&carpeta);
    let (guias, texto) = flujo(&imp.director.ruta, &carpeta);
    // Sin subagentes propios, él mismo es quien hace el trabajo.
    let mut obreros: Vec<&Definicion> = if imp.subagentes.is_empty() { vec![&imp.director] } else { imp.subagentes.iter().collect() };
    // Y los agentes instalados que su flujo nombra (el revisor que no produce, el dueño de la GPU…).
    for d in instalados.iter().flat_map(|i| std::iter::once(&i.director).chain(&i.subagentes)) {
        if d.nombre != imp.director.nombre && citas(&texto).any(|c| c == d.nombre) && !obreros.iter().any(|o| o.nombre == d.nombre) {
            obreros.push(d);
        }
    }
    // MCP: los de su plugin; si no tiene, los de tu equipo que su flujo nombre.
    let minusculas = texto.to_lowercase();
    let mut del_equipo: Vec<String> = cfg.activos().flat_map(|a| a.mcp.iter().cloned()).chain(p.mcp_definidos.iter().cloned()).filter(|m| minusculas.contains(&m.to_lowercase())).collect();
    del_equipo.sort();
    del_equipo.dedup();
    let mut equipo = vec![];
    for d in obreros.into_iter().take(sistemas::MAX_SUBAGENTES) {
        let mut id = sistemas::slug(&d.nombre);
        if d.nombre == imp.director.nombre {
            // Las órdenes pasan el destinatario por `slug` (24 caracteres): un id más largo no recibiría nada.
            let obrero = format!("{id}-obrero");
            id = if sistemas::slug(&obrero) == obrero { obrero } else { "productor".to_string() };
        }
        if id.is_empty() || id == "director" || id == "tests" || equipo.iter().any(|e: &Sub| e.id == id) {
            continue;
        }
        definiciones.insert(id.clone(), d.ruta.clone());
        let puede = escribe && m.puede_editar && escribe_segun(d);
        // Los MCP de tu equipo solo a quien produce: la GPU tiene un solo dueño y el revisor no la toca.
        let mut mcp = if !imp.mcp.is_empty() { imp.mcp.clone() } else if escribe_segun(d) { del_equipo.clone() } else { vec![] };
        if !d.herramientas.is_empty() {
            mcp.retain(|m| d.herramientas.iter().any(|h| h == "*" || h.contains(&format!("mcp__{m}"))));
        }
        equipo.push(Sub {
            nombre: d.nombre.clone(),
            rol: d.descripcion.clone(),
            modelo: m.id.clone(),
            escribe: puede,
            mcp,
            definicion: Some(d.nombre.clone()),
            id,
            ..Sub::default()
        });
    }
    Ok(Sistema {
        nombre: if p.titulo.trim().is_empty() { &imp.nombre } else { p.titulo.trim() }.chars().take(40).collect(),
        modelo: m.id.clone(),
        contrato: sistemas::Contrato {
            objetivo: imp.descripcion.clone(),
            fuera_de_alcance: String::new(),
            carpeta,
            criterio_exito: if guias.is_empty() {
                "la tarea pedida, resuelta y comprobada".into()
            } else {
                format!("la tarea resuelta siguiendo su flujo, con sus puertas y entregables; quien produce no aprueba. Antes de producir, que lean: {}", guias.iter().map(|g| g.display().to_string()).collect::<Vec<_>>().join(" · "))
            },
        },
        escribe,
        permanente: true,
        presupuesto: Some(if medios { DE_MEDIOS } else { sistemas::DEFECTO }),
        en_carpeta: medios,
        equipo,
        equipo_fijo: true,
        importado: Some(Importado {
            agente: imp.director.nombre.clone(),
            claude: imp.claude,
            agy: imp.agy,
            mcp: if imp.mcp.is_empty() { del_equipo } else { imp.mcp.clone() },
            skills: imp.skills.clone(),
            mcp_config: imp.mcp_config.clone(),
            definiciones,
        }),
        ..Sistema::default()
    })
}

/// ¿La definición está donde `claude --agent <nombre>` la encuentra?
fn de_claude(ruta: &Path) -> bool {
    ruta.components().any(|c| c.as_os_str().eq_ignore_ascii_case(".claude"))
}

/// El cuerpo de una definición (sin cabecera), para CLIs sin `--agent`.
pub fn cuerpo(ruta: &Path) -> String {
    let texto = std::fs::read_to_string(ruta).unwrap_or_default();
    let (_, cuerpo) = crate::importar::frontmatter(&texto);
    crate::secretos::redactar(cuerpo).into_owned() // entero: el archivo ya viene acotado a 200 KB
}

/// ¿Esta CLI puede cargar la definición por su nombre?
pub fn usa_agente(formato: Formato, imp: &Importado, ruta: Option<&PathBuf>) -> bool {
    match formato {
        Formato::ClaudeStream => ruta.is_some_and(|r| de_claude(r)),
        Formato::AgyStream => imp.agy,
        Formato::Texto => false,
    }
}

/// Pone en `a` la definición real (`--agent`, o su texto como rol) y, si es Claude con herramientas, los MCP del plugin.
/// MCP de tu equipo (`mcp/<nombre>.json`) para un subagente Claude, con permiso para usarlos sin preguntar.
pub fn dar_mcp(a: &mut AgenteCfg, mcp: &[String]) {
    if a.formato != Formato::ClaudeStream || a.es_director || mcp.is_empty() {
        return;
    }
    a.mcp = mcp.to_vec();
    let permitidos: Vec<String> = mcp.iter().map(|m| format!("mcp__{m}")).collect();
    match a.comando.iter().position(|x| x == "--allowedTools").and_then(|i| a.comando.get_mut(i + 1)) {
        Some(lista) => {
            for p in permitidos {
                lista.push(',');
                lista.push_str(&p);
            }
        }
        None => a.comando.extend(["--allowedTools".into(), permitidos.join(",")]),
    }
}

/// Cambia los MCP de un sistema importado por otros registrados en Lince. Solo para quien produce: el revisor no recibe nuevos.
/// Los de un plugin vienen en su propio archivo y no se mezclan.
pub fn cambiar_mcp(s: &mut Sistema, mcp: &[String]) -> Result<bool, String> {
    let Some(imp) = s.importado.as_mut() else { return Ok(false) };
    if imp.mcp_config.is_some() {
        return Err("este sistema usa los MCP de su plugin: cámbialos por subagente".into());
    }
    if imp.mcp == mcp {
        return Ok(false);
    }
    imp.mcp = mcp.to_vec();
    for sub in &mut s.equipo {
        if sub.escribe {
            sub.mcp = mcp.to_vec();
        } else {
            sub.mcp.retain(|m| mcp.contains(m));
        }
    }
    Ok(true)
}

pub fn vestir(a: &mut AgenteCfg, imp: &Importado, clave: &str, nombre: &str, mcp: &[String]) {
    let ruta = imp.definiciones.get(clave);
    // Decisión del usuario: los importados usan sus skills y pueden trabajar en todo su usuario
    // (p. ej. video-studio). La carpeta de Lince y sus datos siguen negados por claude-aislado.gen.json.
    if a.formato == Formato::ClaudeStream {
        a.comando.retain(|x| x != "--disable-slash-commands");
        if let Some(casa) = std::env::var_os("USERPROFILE") {
            a.comando.extend(["--add-dir".into(), casa.to_string_lossy().into_owned()]);
        }
    }
    if usa_agente(a.formato, imp, ruta) {
        a.comando.extend(["--agent".into(), nombre.to_string()]);
    } else if let Some(r) = ruta
        && !a.es_director
    {
        a.rol = format!("{}\n\n{}", a.rol, cuerpo(r)).trim().to_string();
    }
    // Sin archivo de plugin, son MCP de tu equipo: la línea de comandos los toma de `mcp/<nombre>.json`.
    if imp.mcp_config.is_none() {
        dar_mcp(a, mcp);
    }
    // La CLI lee el archivo de MCP del plugin; Lince solo conoce los nombres. El director va sin herramientas.
    if a.formato == Formato::ClaudeStream
        && !a.es_director
        && !mcp.is_empty()
        && let Some(archivo) = &imp.mcp_config
    {
        // Los del plugin que no le tocan no solo se quedan sin permiso: ni se le muestran.
        let negados: Vec<String> = imp.mcp.iter().filter(|m| !mcp.contains(m)).map(|m| format!("mcp__{m}")).collect();
        if !negados.is_empty() {
            match a.comando.iter().position(|x| x == "--disallowedTools").and_then(|i| a.comando.get_mut(i + 1)) {
                Some(lista) => {
                    for n in negados {
                        lista.push(',');
                        lista.push_str(&n);
                    }
                }
                None => a.comando.extend(["--disallowedTools".into(), negados.join(",")]),
            }
        }
        a.comando.extend(["--mcp-config".into(), archivo.to_string_lossy().into_owned()]);
        let permitidos: Vec<String> = mcp.iter().filter(|m| imp.mcp.contains(m)).map(|m| format!("mcp__{m}")).collect();
        match a.comando.iter().position(|x| x == "--allowedTools").and_then(|i| a.comando.get_mut(i + 1)) {
            Some(lista) => {
                for p in permitidos {
                    lista.push(',');
                    lista.push_str(&p);
                }
            }
            None => a.comando.extend(["--allowedTools".into(), permitidos.join(",")]),
        }
    }
}

#[cfg(test)]
#[path = "importados_tests.rs"]
mod tests;
