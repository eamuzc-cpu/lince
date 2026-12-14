//! v23 «Agentes»: sistemas hijos (un director propio con sus subagentes). Aquí lo que NO ejecuta nada: qué se acepta de la
//! propuesta de un modelo, el contrato de misión, el presupuesto, el solapamiento de carpetas y el estado en disco.
//!
//! Regla de oro: una propuesta solo nombra ids del catálogo `[[modelos]]`. Nunca comandos, argumentos, variables ni prompts.
use crate::config::{AgenteCfg, Config, ModeloCfg, NivelCosto};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    path::{Component, Path, PathBuf},
};

pub const MAX_SUBAGENTES: usize = 6;
/// Sistemas trabajando a la vez.
pub const MAX_ACTIVOS: usize = 3;
/// Órdenes como mucho para un mismo subagente.
pub const MAX_ORDENES_SUB: u32 = 8;
/// Un sistema de medios (video) repite tomas y renders: necesita más, y respuestas largas.
pub const MAX_ORDENES_MEDIOS: u32 = 60;
pub const RESPUESTA_MEDIOS_S: u64 = 7200;
pub const EN_COLA: &str = "en cola";
const MAX_TEXTO: usize = 12_000; // el rol va en la línea de comandos: no puede crecer sin límite

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Presupuesto {
    /// Rondas del director hijo. Las órdenes a subagentes tienen su propio tope (`MAX_ORDENES_SUB`).
    pub turnos: u32,
    pub tokens: u64,
    pub minutos: u64,
}

pub const DEFECTO: Presupuesto = Presupuesto { turnos: 30, tokens: 1_500_000, minutos: 45 };
/// Los tokens cuentan también lo releído de la caché (unos 200.000 por minuto de trabajo): 5 M se iban en 25 minutos.
pub const TOPES: Presupuesto = Presupuesto { turnos: 400, tokens: 90_000_000, minutos: 2880 };

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PresupuestoPedido {
    pub turnos: Option<u32>,
    pub tokens: Option<u64>,
    pub minutos: Option<u64>,
}

/// Lo que escriben el director principal (dentro de `<sistema>`) o el formulario del panel.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Propuesta {
    pub nombre: String,
    pub objetivo: String,
    /// Reglas del director hijo.
    pub rol: String,
    /// Id de `[[modelos]]` para el director hijo (por defecto, el del principal).
    pub modelo: Option<String>,
    pub fuera_de_alcance: String,
    /// Carpeta del encargo, relativa a la de la pestaña (vacía = toda ella).
    pub carpeta: String,
    pub criterio_exito: String,
    pub escribe: bool,
    pub permanente: bool,
    pub presupuesto: Option<PresupuestoPedido>,
    /// Equipo elegido por ti: el director hijo no puede cambiarlo. Vacío: lo arma él.
    pub equipo: Vec<SubPropuesto>,
    /// MCP de `mcp/` que reciben todos sus subagentes (Lince comprueba que existan).
    pub mcp: Vec<String>,
    /// Relanzarlo solo cada tantas horas tras su primer «Lanzar» (0: nunca).
    pub cada_horas: u32,
    /// Programado y sin archivos: su entrega se aprueba y guarda sola (p. ej. un tutor diario que publica por MCP).
    pub auto_aprobar: bool,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SubPropuesto {
    pub nombre: String,
    pub rol: String,
    pub modelo: Option<String>,
    /// Modelo que lo releva si el suyo falla o se queda sin cuota (por defecto, otro barato).
    pub respaldo: Option<String>,
    pub escribe: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sub {
    pub id: String,
    pub nombre: String,
    pub rol: String,
    pub modelo: String,
    #[serde(default)]
    pub respaldo: Option<String>,
    pub escribe: bool,
    /// A quién rinde cuentas dentro del sistema (vacío: al director).
    #[serde(default)]
    pub reporta_a: Option<String>,
    /// MCP que usa (solo en sistemas importados).
    #[serde(default)]
    pub mcp: Vec<String>,
    /// Agente instalado con cuya definición corre (`claude --agent`/`agy --agent`).
    #[serde(default)]
    pub definicion: Option<String>,
}

/// Un sistema hecho a partir de un agente que ya tenías instalado: no expira y recibe tareas.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Importado {
    /// Nombre del agente director (en `~/.claude/agents` o en el plugin de agy).
    pub agente: String,
    pub claude: bool,
    pub agy: bool,
    pub mcp: Vec<String>,
    pub skills: Vec<String>,
    /// El `mcp_config.json` del plugin: se le pasa a la CLI tal cual; Lince solo conoce los nombres.
    pub mcp_config: Option<PathBuf>,
    /// id (o «director») → archivo .md de su definición.
    pub definiciones: BTreeMap<String, PathBuf>,
}

/// El contrato de misión. No hay forma de editarlo: un encargo distinto es un sistema nuevo.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Contrato {
    pub objetivo: String,
    pub fuera_de_alcance: String,
    /// Carpeta absoluta donde trabaja (y la única donde puede cambiar algo).
    pub carpeta: PathBuf,
    pub criterio_exito: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fase {
    #[default]
    Propuesto,
    Corriendo,
    Pausado,
    /// Lince se cerró a mitad: se puede reanudar o revertir.
    Interrumpido,
    /// Entregó y espera que alguien apruebe.
    Espera,
    Cumplido,
    Rechazado,
    Apagado,
    Error,
    Archivado,
    /// Importado ya lanzado, esperando tareas.
    Listo,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Entrega {
    pub resumen: String,
    /// Calculado por Lince con los checkpoints, no lo que diga el modelo.
    pub archivos: Vec<String>,
    /// Resultado de los tests; vacío = sin evidencia.
    pub evidencia: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sistema {
    pub id: String,
    pub nombre: String,
    pub rol: String,
    pub modelo: String,
    pub contrato: Contrato,
    /// Puede cambiar archivos (si el principal puede y la carpeta es un repo git).
    pub escribe: bool,
    pub permanente: bool,
    pub presupuesto: Option<Presupuesto>,
    pub equipo: Vec<Sub>,
    pub fase: Fase,
    pub motivo: String,
    pub turnos: u32,
    pub tokens: u64,
    pub activo_ms: u64,
    pub creado: u64,
    /// Pestaña que lo encargó: ahí llegan los reportes.
    pub origen: String,
    /// Checkpoints de sus órdenes, para revertir solo lo suyo.
    pub checkpoints: Vec<u64>,
    /// El de la orden en curso (si Lince se cierra a mitad, queda aquí y «Revertir» lo cierra).
    pub abierto: Option<u64>,
    pub archivos: Vec<String>,
    pub entrega: Option<Entrega>,
    pub ordenes_sub: BTreeMap<String, u32>,
    /// Huella del último resultado de cada subagente.
    pub huellas: BTreeMap<String, u64>,
    /// Subagentes detenidos por repetirse.
    pub detenidos: Vec<String>,
    /// El equipo lo elegiste tú.
    pub equipo_fijo: bool,
    /// Foto del primer lanzamiento que escribe: el diff de la entrega sale de aquí.
    pub base: String,
    /// Lo último que pasó dentro (para la tarjeta).
    pub bitacora: Vec<String>,
    /// La copia aparte del repo donde escribe (git worktree); vacía: trabaja sobre la carpeta real o solo lee.
    pub worktree: String,
    /// Dónde está en la escena de Órbitas (fijo desde que se crea).
    pub pos: Option<[f64; 3]>,
    pub importado: Option<Importado>,
    /// La tarea en curso de un sistema importado (su contrato fijo es qué es; esto, qué se le pide ahora).
    pub tarea: String,
    /// Ediciones de sus definiciones que se pueden deshacer: (id del respaldo, agente).
    pub respaldos: Vec<(String, String)>,
    /// Trabaja en la carpeta real (medios): sin copia aparte; solo el texto se puede revertir.
    pub en_carpeta: bool,
    /// Versión de sus definiciones (sube con cada cambio) y qué cambió en cada una.
    pub version: u32,
    pub versiones: Vec<crate::mejora::Version>,
    pub metricas: Vec<crate::mejora::Metrica>,
    /// MCP de tu carpeta `mcp/` que reciben todos sus subagentes (los que tú aprobaste al lanzarlo).
    pub mcp: Vec<String>,
    /// Se vuelve a lanzar solo cada tantas horas (0: nunca). Solo si terminó: nunca uno propuesto, en espera o pausado.
    pub cada_horas: u32,
    /// Cuándo toca el próximo lanzamiento automático (unix, segundos).
    pub proxima: u64,
    /// Ronda programada que no tocó archivos: se aprueba y va al historial sin esperarte.
    pub auto_aprobar: bool,
}

/// Lo más espaciado que se puede programar: 90 días.
pub const MAX_CADA_HORAS: u32 = 24 * 90;

fn recorte(s: &str) -> String {
    s.trim().chars().take(MAX_TEXTO).collect()
}

/// El id de un subagente a partir de su nombre; el mismo para las órdenes (`para="Diseñador"` → `disenador`).
pub fn slug(s: &str) -> String {
    let sin_tilde = |c| match c {
        'á' => 'a',
        'é' => 'e',
        'í' => 'i',
        'ó' => 'o',
        'ú' | 'ü' => 'u',
        'ñ' => 'n',
        c => c,
    };
    let t: String = s.to_lowercase().chars().map(sin_tilde).map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    t.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-").chars().take(24).collect()
}

fn minusculas(p: &Path) -> String {
    crate::fs::limpiar(p).to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// ¿Una carpeta está dentro de la otra (en cualquier sentido) o son la misma?
pub fn solapan(a: &Path, b: &Path) -> bool {
    let (a, b) = (minusculas(a), minusculas(b));
    a == b || a.starts_with(&format!("{b}\\")) || b.starts_with(&format!("{a}\\"))
}

/// La carpeta del encargo: dentro de `base`, existente, sin `..` y fuera de lo protegido.
fn carpeta_de(base: &Path, pedida: &str, protegidas: &[PathBuf]) -> Result<PathBuf, String> {
    let pedida = Path::new(pedida.trim());
    if pedida.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("la carpeta no puede llevar «..»".into());
    }
    let cruda = if pedida.as_os_str().is_empty() { base.to_path_buf() } else { base.join(pedida) };
    let real = crate::fs::normalizar(&cruda).filter(|p| p.is_dir()).ok_or("la carpeta del encargo no existe")?;
    let base = crate::fs::normalizar(base).unwrap_or_else(|| base.to_path_buf());
    let (r, b) = (minusculas(&real), minusculas(&base));
    if r != b && !r.starts_with(&format!("{b}\\")) {
        return Err("la carpeta del encargo tiene que estar dentro de la carpeta de la pestaña".into());
    }
    if crate::vigilancia::prohibida(&real, protegidas) {
        return Err("esa carpeta está protegida".into());
    }
    Ok(real)
}

/// ¿El equipo principal puede cambiar archivos? Un sistema hijo nunca puede más que él.
fn principal_escribe(cfg: &Config) -> bool {
    cfg.activos().any(|a| !a.solo_lectura)
}

/// Cambia en `texto` la ruta real por la de la copia (con `\\` o `/`, sin mirar mayúsculas): un modelo que repita la ruta
/// del encargo escribiría en tu carpeta y no en la suya.
pub fn reubicar(texto: &str, de: &Path, a: &Path) -> String {
    let normal = |p: &Path| crate::fs::limpiar(p).to_string_lossy().trim_end_matches(['\\', '/']).to_string();
    let (de, a) = (normal(de), normal(a));
    let mut out = texto.to_string();
    for (viejo, nuevo) in [(de.clone(), a.clone()), (de.replace('\\', "/"), a.replace('\\', "/"))] {
        // `to_ascii_lowercase` conserva las posiciones en bytes.
        let (bajo, buscado) = (out.to_ascii_lowercase(), viejo.to_ascii_lowercase());
        let (mut limpio, mut desde) = (String::new(), 0);
        while let Some(i) = bajo[desde..].find(&buscado).map(|i| i + desde).filter(|_| !buscado.is_empty()) {
            limpio.push_str(&out[desde..i]);
            limpio.push_str(&nuevo);
            desde = i + buscado.len();
        }
        limpio.push_str(&out[desde..]);
        out = limpio;
    }
    out
}

/// Los modelos suelen envolver el JSON en ``` o añadirle una frase: se toma desde el primer `[`/`{` hasta su cierre final.
pub fn json_de(texto: &str) -> &str {
    let t = texto.trim();
    let Some(ini) = t.find(['[', '{']) else { return t };
    let cierra = if t.as_bytes()[ini] == b'[' { ']' } else { '}' };
    t.rfind(cierra).filter(|fin| *fin > ini).map_or(t, |fin| &t[ini..=fin])
}

/// Valida lo que propuso un modelo. Lo desconocido se rechaza; lo que excede un límite se recorta y se informa.
pub fn validar(texto: &str, cfg: &Config, base: &Path, protegidas: &[PathBuf]) -> Result<(Sistema, Vec<String>), String> {
    let p: Propuesta = serde_json::from_str(json_de(texto)).map_err(|e| format!("propuesta de sistema no válida: {e}"))?;
    let (nombre, objetivo) = (p.nombre.trim().chars().take(40).collect::<String>(), recorte(&p.objetivo));
    if nombre.is_empty() || objetivo.is_empty() {
        return Err("un sistema necesita «nombre» y «objetivo»".into());
    }
    let modelo = p.modelo.filter(|m| !m.trim().is_empty()).or_else(|| cfg.director.modelo_id.clone()).ok_or("falta el modelo del director hijo")?;
    let m = cfg.modelo(&modelo).ok_or_else(|| format!("el modelo «{modelo}» no está en el catálogo"))?;
    if !m.puede_dirigir {
        return Err(format!("el modelo «{modelo}» no puede dirigir"));
    }
    let carpeta = carpeta_de(base, &p.carpeta, protegidas)?;
    let mut avisos = vec![];
    for (campo, texto) in [("objetivo", &p.objetivo), ("rol", &p.rol), ("fuera_de_alcance", &p.fuera_de_alcance), ("criterio_exito", &p.criterio_exito)] {
        if texto.trim().chars().count() > MAX_TEXTO {
            avisos.push(format!("«{campo}» pasaba de {MAX_TEXTO} caracteres y se cortó: deja el detalle en un archivo guía y cítalo"));
        }
    }
    let pedido = p.presupuesto.unwrap_or_default();
    let presupuesto = Presupuesto {
        turnos: pedido.turnos.unwrap_or(DEFECTO.turnos).clamp(1, TOPES.turnos),
        tokens: pedido.tokens.unwrap_or(DEFECTO.tokens).clamp(1000, TOPES.tokens),
        minutos: pedido.minutos.unwrap_or(DEFECTO.minutos).clamp(1, TOPES.minutos),
    };
    if pedido.turnos.is_some_and(|t| t > TOPES.turnos) || pedido.tokens.is_some_and(|t| t > TOPES.tokens) || pedido.minutos.is_some_and(|t| t > TOPES.minutos) {
        avisos.push("el presupuesto pedido se recortó al máximo".into());
    }
    let escribe = p.escribe && principal_escribe(cfg);
    if p.escribe && !escribe {
        avisos.push("el equipo principal es de solo lectura: el sistema también".into());
    }
    let equipo_fijo = !p.equipo.is_empty();
    let equipo = if equipo_fijo {
        let (equipo, mas) = equipo_de(p.equipo, cfg, escribe)?;
        avisos.extend(mas);
        equipo
    } else {
        vec![]
    };
    Ok((
        Sistema {
            nombre,
            rol: recorte(&p.rol),
            modelo,
            contrato: Contrato { objetivo, fuera_de_alcance: recorte(&p.fuera_de_alcance), carpeta, criterio_exito: recorte(&p.criterio_exito) },
            escribe,
            presupuesto: Some(presupuesto),
            equipo,
            equipo_fijo,
            mcp: p.mcp.iter().map(|m| m.trim().to_string()).filter(|m| !m.is_empty()).collect(),
            cada_horas: p.cada_horas.min(MAX_CADA_HORAS),
            permanente: p.permanente || p.cada_horas > 0,
            auto_aprobar: p.auto_aprobar,
            ..Sistema::default()
        },
        avisos,
    ))
}

/// El modelo por defecto de un subagente: uno gratis; sin ninguno, uno que no sea de dirigir (el barato).
fn modelo_barato(cfg: &Config) -> Option<&ModeloCfg> {
    cfg.modelos.iter().find(|m| m.costo == NivelCosto::Gratis).or_else(|| cfg.modelos.iter().find(|m| !m.puede_dirigir)).or_else(|| cfg.modelos.first())
}

/// El relevo por defecto: otro modelo barato distinto (gratis o que no dirija) que sirva para lo mismo.
fn relevo(cfg: &Config, de: &str, escribe: bool) -> Option<String> {
    cfg.modelos.iter().find(|m| m.id != de && (m.costo == NivelCosto::Gratis || !m.puede_dirigir) && (!escribe || m.puede_editar)).map(|m| m.id.clone())
}

/// Valida el equipo que propone el director hijo.
pub fn validar_equipo(texto: &str, cfg: &Config, escribe_sistema: bool) -> Result<(Vec<Sub>, Vec<String>), String> {
    let propuestos: Vec<SubPropuesto> = serde_json::from_str(json_de(texto)).map_err(|e| format!("equipo no válido: {e}"))?;
    equipo_de(propuestos, cfg, escribe_sistema)
}

fn equipo_de(propuestos: Vec<SubPropuesto>, cfg: &Config, escribe_sistema: bool) -> Result<(Vec<Sub>, Vec<String>), String> {
    if propuestos.is_empty() || propuestos.len() > MAX_SUBAGENTES {
        return Err(format!("un sistema lleva de 1 a {MAX_SUBAGENTES} subagentes (pediste {})", propuestos.len()));
    }
    let (mut equipo, mut avisos, mut ids): (Vec<Sub>, Vec<String>, HashSet<String>) = (vec![], vec![], HashSet::new());
    for p in propuestos {
        let nombre: String = p.nombre.trim().chars().take(32).collect();
        let id = slug(&nombre);
        if id.is_empty() || id == "tests" || id == "director" || !ids.insert(id.clone()) {
            return Err(format!("nombre de subagente no válido o repetido: «{nombre}»"));
        }
        let m = match p.modelo.filter(|m| !m.trim().is_empty()) {
            Some(pedido) => cfg.modelo(&pedido).ok_or_else(|| format!("el modelo «{pedido}» no está en el catálogo"))?,
            None => modelo_barato(cfg).ok_or("el catálogo está vacío")?,
        };
        let escribe = p.escribe && escribe_sistema && m.puede_editar;
        if p.escribe && !escribe {
            avisos.push(format!("«{nombre}» queda en solo lectura"));
        }
        let respaldo = match p.respaldo.filter(|r| !r.trim().is_empty()) {
            Some(r) => {
                let otro = cfg.modelo(&r).ok_or_else(|| format!("el modelo «{r}» no está en el catálogo"))?;
                (otro.id != m.id && (!escribe || otro.puede_editar)).then(|| otro.id.clone())
            }
            None => relevo(cfg, &m.id, escribe),
        };
        equipo.push(Sub { id, nombre, rol: recorte(&p.rol), modelo: m.id.clone(), respaldo, escribe, ..Sub::default() });
    }
    Ok((equipo, avisos))
}

/// Las variables sensibles que ya tiene el equipo principal: un hijo no puede recibir otras.
fn env_del_principal(cfg: &Config) -> HashSet<String> {
    cfg.activos().chain([&cfg.director]).flat_map(|a| a.env_permitidas.iter().map(|e| e.to_ascii_uppercase())).collect()
}

/// Lo que un puesto de un sistema nunca tiene de más: variables que el principal no usa, ni MCP. `aplicar_modelo` copia las
/// del catálogo, así que hay que volver a pasar por aquí cada vez que se resuelve un modelo (también los de respaldo).
pub fn acotar(principal: &Config, a: &mut AgenteCfg) {
    let permitidas = env_del_principal(principal);
    a.env_permitidas.retain(|e| permitidas.contains(&e.to_ascii_uppercase()));
    a.mcp.clear();
}

/// Herramientas de Claude que orquestan por su cuenta (subagentes, tareas programadas, mensajes): un puesto de un sistema
/// no las tiene, aunque su definición diga «todas». Las órdenes las reparte solo su director.
const ORQUESTAN: &str = "Task,Agent,CronCreate,CronDelete,RemoteTrigger,SendMessage,ScheduleWakeup,PushNotification,EnterWorktree,ExitWorktree";

fn puesto(principal: &Config, plantilla: AgenteCfg, modelo: &str, es_director: bool) -> Option<AgenteCfg> {
    let mut a = principal.resolver_con_modelo(&plantilla, modelo, es_director)?;
    acotar(principal, &mut a);
    a.respaldo_id = None;
    if !es_director && a.formato == crate::config::Formato::ClaudeStream {
        a.comando.extend(["--disallowedTools".into(), ORQUESTAN.into()]);
    }
    Some(a)
}

/// La configuración con la que corre un sistema: SU director y SU equipo, sobre el mismo catálogo.
pub fn configuracion(principal: &Config, s: &Sistema) -> Option<Config> {
    let base = AgenteCfg { id: format!("sis-{}", s.id), nombre: s.nombre.clone(), rol: s.rol.clone(), color: "#7C4DFF".into(), timeout_s: if s.en_carpeta { RESPUESTA_MEDIOS_S } else { 900 }, ..AgenteCfg::default() };
    let mut director = puesto(principal, base, &s.modelo, true)?;
    if let Some(i) = &s.importado {
        crate::importados::vestir(&mut director, i, "director", &i.agente, &[]);
    }
    let agentes = s
        .equipo
        .iter()
        .map(|sub| {
            let base = AgenteCfg { id: sub.id.clone(), nombre: sub.nombre.clone(), rol: sub.rol.clone(), solo_lectura: !(sub.escribe && s.escribe), color: "#2CE6F5".into(), timeout_s: if s.en_carpeta { RESPUESTA_MEDIOS_S } else { 600 }, ..AgenteCfg::default() };
            let mut a = puesto(principal, base, &sub.modelo, false)?;
            a.respaldo_id = sub.respaldo.clone();
            if let (Some(i), Some(def)) = (&s.importado, &sub.definicion) {
                // En solo lectura, ni un MCP que tu equipo no tenga (algunos escriben: notas, archivos).
                let mcp: Vec<String> = sub.mcp.iter().filter(|m| !a.solo_lectura || principal.activos().any(|p| p.mcp.contains(m))).cloned().collect();
                crate::importados::vestir(&mut a, i, &sub.id, def, &mcp);
            } else if s.importado.is_none() {
                crate::importados::dar_mcp(&mut a, &s.mcp);
            }
            Some(a)
        })
        .collect::<Option<Vec<_>>>()?;
    let mut cfg = principal.clone();
    cfg.director = director;
    cfg.agentes = agentes;
    cfg.servidor.max_rondas = s.presupuesto.unwrap_or(DEFECTO).turnos;
    Some(cfg)
}

/// El contrato tal como va en CADA mensaje al director hijo y a sus subagentes.
pub fn contrato_texto(s: &Sistema) -> String {
    let p = s.presupuesto.unwrap_or(DEFECTO);
    let escribir = if s.escribe { "Puedes cambiar archivos solo dentro de la carpeta del encargo." } else { "SOLO LECTURA: no cambies ningún archivo." };
    let max = s.max_ordenes();
    let usadas: Vec<String> = s.ordenes_sub.iter().map(|(sub, n)| format!("{sub} {n}/{max}")).collect();
    let usadas = if usadas.is_empty() { "ninguna todavía".to_string() } else { usadas.join(", ") };
    let tarea = if s.tarea.is_empty() { String::new() } else { format!("\nTarea actual: {}", s.tarea) };
    let mcp = if s.mcp.is_empty() || s.importado.is_some() {
        String::new()
    } else {
        format!("\nHerramientas MCP de cada subagente: {} (se llaman mcp__<nombre>__<herramienta>; lo que esas herramientas guarden por su cuenta está permitido).", s.mcp.join(", "))
    };
    let largos = if s.en_carpeta {
        "\nTrabajos largos: tómate el tiempo que pida la calidad. Cada respuesta puede durar hasta 2 horas; un render más largo va en segundo plano, con su avance en un archivo, para poder retomarlo. Informa siempre con una cifra que cambie (cuadro, % u hora): dos resultados idénticos detienen al subagente."
    } else {
        ""
    };
    format!(
        "<contrato_de_mision inmutable=\"si\">\nSistema: {}\nObjetivo: {}{tarea}\nFuera de alcance: {}\nCarpeta del encargo: {}\n{escribir}{mcp}\nCriterio de éxito: {}\nPresupuesto: {} rondas del director (usadas {}); aparte, hasta {max} órdenes por subagente (usadas: {usadas}); {} tokens y {} minutos en total.{largos}\n</contrato_de_mision>",
        s.nombre,
        s.contrato.objetivo,
        if s.contrato.fuera_de_alcance.is_empty() { "todo lo que no pida el objetivo" } else { &s.contrato.fuera_de_alcance },
        s.contrato.carpeta.display(),
        if s.contrato.criterio_exito.is_empty() { "el objetivo cumplido y verificado" } else { &s.contrato.criterio_exito },
        p.turnos,
        s.turnos,
        p.tokens,
        p.minutos
    )
}

impl Sistema {
    /// Órdenes como mucho para un mismo subagente en esta tarea.
    pub fn max_ordenes(&self) -> u32 {
        if self.en_carpeta { MAX_ORDENES_MEDIOS } else { MAX_ORDENES_SUB }
    }

    /// Por qué no puede abrir otra ronda (`None`: puede).
    pub fn agotado(&self) -> Option<String> {
        let p = self.presupuesto.unwrap_or(DEFECTO);
        if self.turnos >= p.turnos {
            Some(format!("presupuesto de rondas agotado ({})", p.turnos))
        } else {
            self.sin_fondos()
        }
    }

    /// Lo que corta también dentro de una ronda: tokens y tiempo.
    fn sin_fondos(&self) -> Option<String> {
        let p = self.presupuesto.unwrap_or(DEFECTO);
        if self.tokens >= p.tokens {
            Some(format!("presupuesto de tokens agotado ({})", p.tokens))
        } else if self.activo_ms >= p.minutos * 60_000 {
            Some(format!("presupuesto de tiempo agotado ({} min)", p.minutos))
        } else {
            None
        }
    }

    /// Cuenta una orden a `sub`; `Err` si no se puede dar.
    pub fn contar_orden(&mut self, sub: &str) -> Result<(), String> {
        if self.detenidos.iter().any(|d| d == sub) {
            return Err(format!("«{sub}» está detenido: repitió el mismo resultado"));
        }
        if let Some(m) = self.sin_fondos() {
            return Err(m);
        }
        let max = self.max_ordenes();
        let n = self.ordenes_sub.entry(sub.to_string()).or_default();
        if *n >= max {
            return Err(format!("«{sub}» ya recibió {max} órdenes (tope por subagente)"));
        }
        *n += 1;
        Ok(())
    }

    /// Anota el resultado de `sub`. `true` si es igual al anterior: queda detenido.
    pub fn repetido(&mut self, sub: &str, resultado: &str) -> bool {
        let normal: String = resultado.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ");
        let huella = crate::constelacion_layout::fnv(&normal);
        let igual = !normal.is_empty() && self.huellas.insert(sub.to_string(), huella) == Some(huella);
        if igual {
            self.detenidos.push(sub.to_string());
        }
        igual
    }

    /// ¿Ocupa un hueco de los activos?
    pub fn activo(&self) -> bool {
        self.fase == Fase::Corriendo
    }
}

fn archivo(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

/// Un nombre de sistema como se escribe en `<orden para="…">`.
pub fn mismo_nombre(sistema: &str, para: &str) -> bool {
    slug(sistema) == slug(para)
}

/// Un sitio fijo en el anillo alrededor del principal: ángulo por el id, a unas 7–10 veces el radio de un sistema, con
/// una altura propia y separado de los que ya hay.
pub fn posicion(id: &str, otras: &[[f64; 3]]) -> [f64; 3] {
    let h = crate::constelacion_layout::fnv(id);
    let radios = [2400.0, 2900.0, 3300.0];
    let mut p = [0.0; 3];
    for k in 0..48u64 {
        let angulo = ((h % 360) as f64 + k as f64 * 47.0).to_radians();
        let r = radios[((h / 360) as usize + (k / 8) as usize) % radios.len()];
        p = [r * angulo.cos(), ((h / 7 % 5) as f64 - 2.0) * 60.0, r * angulo.sin()];
        let lejos = |o: &[f64; 3]| ((o[0] - p[0]).powi(2) + (o[2] - p[2]).powi(2)).sqrt() > 1500.0;
        if otras.iter().all(lejos) {
            break;
        }
    }
    p
}

/// Los ids son nombres de archivo y de refs de git.
pub fn id_valido(id: &str) -> bool {
    id.len() > 3 && id.len() <= 40 && id.starts_with("x") && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

pub fn id_nuevo() -> String {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    format!("x{}-{}", crate::memoria::unix_secs(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
}

/// Escritura atómica: un corte a mitad no deja un sistema a medias.
pub fn guardar(dir: &Path, s: &Sistema) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let (destino, tmp) = (archivo(dir, &s.id), dir.join(format!("{}.tmp", s.id)));
    std::fs::write(&tmp, crate::secretos::redactar(&serde_json::to_string_pretty(s).unwrap_or_default()).as_bytes())?;
    std::fs::rename(tmp, destino)
}

pub fn borrar(dir: &Path, id: &str) {
    if id_valido(id) {
        let _ = std::fs::remove_file(archivo(dir, id));
    }
}

/// Al abrir Lince: lo que estaba «corriendo» quedó a medias.
pub fn cargar(dir: &Path) -> Vec<Sistema> {
    let Ok(entradas) = std::fs::read_dir(dir) else { return vec![] };
    let mut v: Vec<Sistema> = entradas
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_str::<Sistema>(&std::fs::read_to_string(e.path()).ok()?).ok())
        .filter(|s| id_valido(&s.id))
        .collect();
    for s in &mut v {
        if s.fase == Fase::Corriendo {
            s.fase = Fase::Interrumpido;
            s.motivo = "Lince se cerró mientras trabajaba".into();
        } else if s.motivo.starts_with(EN_COLA) {
            s.motivo.clear(); // la cola no sobrevive a un reinicio
        }
    }
    v.sort_by_key(|s| (s.creado, s.id.clone()));
    let mut puestas: Vec<[f64; 3]> = v.iter().filter_map(|s| s.pos).collect();
    for s in v.iter_mut().filter(|s| s.pos.is_none()) {
        let p = posicion(&s.id, &puestas);
        puestas.push(p);
        s.pos = Some(p);
    }
    v
}

#[cfg(test)]
#[path = "sistemas_tests.rs"]
mod tests;
