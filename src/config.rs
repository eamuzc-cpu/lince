//! Estructuras serde de `lince.toml`.
use crate::saldos::Proveedor;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, path::Path};

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub servidor: Servidor,
    #[serde(default)]
    pub proyecto: Proyecto,
    #[serde(default)]
    pub vista_previa: VistaPrevia,
    /// Catálogo reutilizable de motores/modelos LLM. Los puestos (`[director]` y `[[agentes]]`) pueden apuntar a uno vía `modelo_id`.
    #[serde(default)]
    pub modelos: Vec<ModeloCfg>,
    pub director: AgenteCfg,
    #[serde(default)]
    pub agentes: Vec<AgenteCfg>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Servidor {
    pub puerto: u16,
    pub max_rondas: u32,
    pub max_chars_resultado: usize,
    /// Alias SSH del servidor con Lince (botón «Servidor»). Vacío: el botón explica cómo configurarlo.
    pub remoto_ssh: Option<String>,
    /// Dónde deja el PC los proyectos que trae del servidor (botón ⇄). Vacío: `~/Lince-proyectos`.
    pub remoto_carpeta: Option<String>,
}

impl Default for Servidor {
    fn default() -> Self {
        Self { puerto: 7878, max_rondas: 6, max_chars_resultado: 4000, remoto_ssh: None, remoto_carpeta: None }
    }
}

/// Dev server por defecto de la vista previa (lo que no se autodetecta). Se puede pisar por proyecto con <carpeta>/.lince/proyecto.toml.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct VistaPrevia {
    #[serde(default)]
    pub comando: Vec<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Proyecto {
    /// Carpeta de trabajo de todos los agentes. Por defecto, la carpeta padre del orquestador.
    pub carpeta: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Formato {
    ClaudeStream,
    AgyStream,
    #[default]
    Texto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Entrada {
    /// El prompt entra por stdin (claude o agy-stream).
    #[default]
    Stdin,
    /// El prompt se escribe en un archivo y el comando recibe `{pedido_corto}` / `{archivo}`.
    Archivo,
}

/// Nivel económico del modelo para la política de enrutamiento («gratis primero»).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum NivelCosto {
    Gratis,
    Cuota,
    #[default]
    Pago,
}

/// Un motor/modelo LLM definido una sola vez en `[[modelos]]` y asignable a cualquier puesto.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct ModeloCfg {
    pub id: String,
    pub nombre: String,
    /// Etiqueta del modelo (para mostrar y buscar precio en `prefs.equipo.precios`).
    pub etiqueta: String,
    pub comando: Vec<String>,
    pub formato: Formato,
    pub entrada: Entrada,
    pub reanudar: Vec<String>,
    pub env_permitidas: Vec<String>,
    pub costo: NivelCosto,
    pub tiene_terminal: bool,
    pub puede_editar: bool,
    /// Se ofrece en el selector rápido de Director.
    pub puede_dirigir: bool,
    /// Nota técnica que entra al system prompt cuando un puesto usa este modelo (p. ej. cómo recibe archivos NVIDIA).
    pub nota_tecnica: String,
    #[serde(default = "color_defecto")]
    pub color: String,
    #[serde(default = "timeout_defecto")]
    pub timeout_s: u64,
    /// Niveles elegibles (p. ej. low/medium/high): el comando lleva `{nivel}` y cada puesto elige uno con
    /// `modelo_id = "id#nivel"`. Vacío: el modelo no tiene niveles.
    pub niveles: Vec<String>,
    /// Nivel cuando la referencia no trae `#nivel`; vacío = el primero de `niveles`.
    pub nivel_defecto: String,
}

/// `"neon#high"` → `("neon", Some("high"))`; sin `#`, el nivel es `None`.
pub fn partir_ref(r: &str) -> (&str, Option<&str>) {
    match r.split_once('#') {
        Some((a, b)) => (a.trim(), Some(b.trim()).filter(|s| !s.is_empty())),
        None => (r.trim(), None),
    }
}

/// Los ids de una lista separada por comas (`respaldo_id = "opus-agy#high, opus-5-5"`), en orden y sin vacíos.
pub fn lista_ids(s: Option<&str>) -> Vec<&str> {
    s.map(|s| s.split(',').map(str::trim).filter(|x| !x.is_empty()).collect()).unwrap_or_default()
}

/// El modelo del catálogo para una referencia `id` o `id#nivel`, ya resuelto con su nivel.
fn buscar_modelo(modelos: &[ModeloCfg], r: &str) -> Option<ModeloCfg> {
    let (base, nivel) = partir_ref(r);
    modelos.iter().find(|m| m.id == base)?.con_nivel(nivel)
}

impl Default for ModeloCfg {
    fn default() -> Self {
        Self {
            id: String::new(),
            nombre: String::new(),
            etiqueta: String::new(),
            comando: vec![],
            formato: Formato::Texto,
            entrada: Entrada::Stdin,
            reanudar: vec![],
            env_permitidas: vec![],
            costo: NivelCosto::Pago,
            tiene_terminal: false,
            puede_editar: true,
            puede_dirigir: false,
            nota_tecnica: String::new(),
            color: color_defecto(),
            timeout_s: timeout_defecto(),
            niveles: vec![],
            nivel_defecto: String::new(),
        }
    }
}

impl ModeloCfg {
    pub fn proveedor(&self) -> Option<Proveedor> {
        proveedor_de(self.formato, &self.comando)
    }

    /// El nivel que se usa si la referencia no lo dice (`None` si el modelo no tiene niveles).
    pub fn nivel_por_defecto(&self) -> Option<&str> {
        let d = self.nivel_defecto.trim();
        if d.is_empty() { self.niveles.first().map(String::as_str) } else { Some(d) }
    }

    /// Copia lista para un nivel: `{nivel}` reemplazado en el comando, id `base#nivel` y el nivel en nombre y etiqueta.
    /// `None` si el nivel no está en `niveles` (o si piden un nivel a un modelo que no tiene).
    pub fn con_nivel(&self, nivel: Option<&str>) -> Option<ModeloCfg> {
        if self.niveles.is_empty() {
            return nivel.is_none().then(|| self.clone());
        }
        let n = nivel.or_else(|| self.nivel_por_defecto())?;
        if !self.niveles.iter().any(|x| x == n) {
            return None;
        }
        let mut m = self.clone();
        for a in &mut m.comando {
            *a = a.replace("{nivel}", n);
        }
        let base = if self.etiqueta.is_empty() { &self.nombre } else { &self.etiqueta };
        m.etiqueta = format!("{base} · {n}");
        m.nombre = format!("{} · {n}", self.nombre);
        m.id = format!("{}#{n}", self.id);
        Some(m)
    }

    /// Una entrada por nivel (o el modelo tal cual si no tiene niveles): lo que ofrecen los selectores.
    pub fn variantes(&self) -> Vec<ModeloCfg> {
        if self.niveles.is_empty() {
            return vec![self.clone()];
        }
        self.niveles.iter().filter_map(|n| self.con_nivel(Some(n))).collect()
    }
}

pub fn proveedor_de(formato: Formato, comando: &[String]) -> Option<Proveedor> {
    if formato == Formato::ClaudeStream {
        Some(Proveedor::Claude)
    } else if formato == Formato::AgyStream || comando.iter().any(|a| Path::new(a).file_stem().is_some_and(|n| n.eq_ignore_ascii_case("agy"))) {
        Some(Proveedor::Gemini)
    } else if comando.iter().any(|a| a.to_lowercase().contains("deepseek")) {
        Some(Proveedor::Deepseek)
    } else {
        None
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AgenteCfg {
    pub id: String,
    pub nombre: String,
    #[serde(default)]
    pub modelo: String,
    /// Si se indica, hereda la configuración técnica (`comando`, `formato`, `entrada`, `reanudar`, `env_permitidas`, costo) desde `[[modelos]]`.
    #[serde(default)]
    pub modelo_id: Option<String>,
    /// Modelo de respaldo (`id` en `[[modelos]]`) o puesto alternativo si el principal falla o se queda sin cuota/llave.
    #[serde(default)]
    pub respaldo_id: Option<String>,
    #[serde(default)]
    pub rol: String,
    #[serde(default)]
    pub comando: Vec<String>,
    #[serde(default)]
    pub formato: Formato,
    #[serde(default)]
    pub entrada: Entrada,
    #[serde(default)]
    pub reanudar: Vec<String>,
    #[serde(default)]
    pub mcp: Vec<String>,
    #[serde(default = "color_defecto")]
    pub color: String,
    #[serde(default = "si")]
    pub activo: bool,
    #[serde(default)]
    pub critico: bool,
    /// Barato: el director le pasa lo que no requiere su juicio.
    #[serde(default)]
    pub economico: bool,
    /// Gratis (p. ej. API NVIDIA): prioridad máxima en enrutamiento «gratis primero».
    #[serde(default)]
    pub gratis: bool,
    /// Puede ejecutar comandos de terminal (compilar, tests, git...).
    #[serde(default)]
    pub tiene_terminal: bool,
    /// Nota técnica heredada del modelo o definida en el puesto.
    #[serde(default)]
    pub nota_tecnica: String,
    /// Plantilla de prompt propia del puesto (opcional; si está vacía usa la global).
    #[serde(default)]
    pub prompt_agente: String,
    /// Variables sensibles del entorno que este agente sí hereda (el resto de llaves y tokens se le quitan).
    #[serde(default)]
    pub env_permitidas: Vec<String>,
    #[serde(default)]
    pub solo_lectura: bool,
    #[serde(default = "timeout_defecto")]
    pub timeout_s: u64,
    /// Solo el director: texto que se agrega a su system prompt.
    #[serde(default)]
    pub prompt_extra: String,
    /// Dirige (reparte órdenes): va sin herramientas. Lo pone `aplicar_modelo`, no se lee del archivo.
    #[serde(skip)]
    pub es_director: bool,
}

impl Default for AgenteCfg {
    fn default() -> Self {
        Self {
            id: String::new(),
            nombre: String::new(),
            modelo: String::new(),
            modelo_id: None,
            respaldo_id: None,
            rol: String::new(),
            comando: vec![],
            formato: Formato::Texto,
            entrada: Entrada::Stdin,
            reanudar: vec![],
            mcp: vec![],
            color: color_defecto(),
            es_director: false,
            activo: true,
            critico: false,
            economico: false,
            gratis: false,
            tiene_terminal: false,
            nota_tecnica: String::new(),
            prompt_agente: String::new(),
            env_permitidas: vec![],
            solo_lectura: false,
            timeout_s: timeout_defecto(),
            prompt_extra: String::new(),
        }
    }
}

fn si() -> bool {
    true
}
fn timeout_defecto() -> u64 {
    600
}
fn color_defecto() -> String {
    "#9AA5A8".into()
}

/// Lo que expone `GET /api/agentes`: nada de comandos.
#[derive(Debug, Serialize)]
pub struct AgenteVista<'a> {
    pub id: &'a str,
    pub nombre: &'a str,
    pub modelo: &'a str,
    pub modelo_id: Option<&'a str>,
    pub respaldo_id: Option<&'a str>,
    pub rol: &'a str,
    pub color: &'a str,
    pub mcp: &'a [String],
    pub solo_lectura: bool,
    pub activo: bool,
    pub critico: bool,
    pub economico: bool,
    pub gratis: bool,
    pub tiene_terminal: bool,
    pub formato: Formato,
    /// Es un agente de Claude Code: usa la rotación de cuentas.
    pub claude: bool,
    /// De quién son las cuotas que gasta (para atenuar su halo si se agotan).
    pub proveedor: Option<Proveedor>,
    /// Es solo lectura pero su CLI no puede impedir que escriba.
    pub lectura_sin_garantia: bool,
}

/// Lo que expone `GET /api/agentes` para cada modelo del catálogo (sin comandos).
#[derive(Debug, Serialize)]
pub struct ModeloVista<'a> {
    pub id: &'a str,
    pub nombre: &'a str,
    pub etiqueta: &'a str,
    pub formato: Formato,
    pub costo: NivelCosto,
    pub tiene_terminal: bool,
    pub puede_editar: bool,
    pub puede_dirigir: bool,
    pub color: &'a str,
    pub proveedor: Option<Proveedor>,
}

impl ModeloCfg {
    pub fn vista(&self) -> ModeloVista<'_> {
        ModeloVista {
            id: &self.id,
            nombre: &self.nombre,
            etiqueta: if self.etiqueta.is_empty() { &self.nombre } else { &self.etiqueta },
            formato: self.formato,
            costo: self.costo,
            tiene_terminal: self.tiene_terminal,
            puede_editar: self.puede_editar,
            puede_dirigir: self.puede_dirigir,
            color: &self.color,
            proveedor: self.proveedor(),
        }
    }
}

fn quitar_flag(args: &mut Vec<String>, flag: &str) {
    while let Some(i) = args.iter().position(|a| a == flag) {
        args.remove(i);
        if i < args.len() {
            args.remove(i);
        }
    }
}

fn fijar_flag(args: &mut Vec<String>, flag: &str, valor: &str) {
    if let Some(i) = args.iter().position(|a| a == flag) {
        if i + 1 < args.len() {
            args[i + 1] = valor.into();
        } else {
            args.push(valor.into());
        }
    } else {
        args.extend([flag.into(), valor.into()]);
    }
}

impl AgenteCfg {
    /// Se deduce del formato y el comando: `claude-stream` es Claude; `agy-stream` / `agy`, Gemini; `deepseek…`, DeepSeek.
    pub fn proveedor(&self) -> Option<Proveedor> {
        proveedor_de(self.formato, &self.comando)
    }

    /// Clave corta de proveedor para identificar sesiones del director.
    pub fn proveedor_clave(&self) -> &'static str {
        match self.proveedor() {
            Some(Proveedor::Claude) => "claude",
            Some(Proveedor::Gemini) => "gemini",
            Some(Proveedor::Deepseek) => "deepseek",
            None => "externo",
        }
    }

    /// La cadena de respaldos en el orden en que se prueban (`respaldo_id` admite varios separados por comas).
    pub fn respaldos(&self) -> Vec<&str> {
        lista_ids(self.respaldo_id.as_deref())
    }

    /// Un agente de `agy` con un modelo de Claude o GPT gasta el otro grupo de cuotas.
    pub fn usa_modelo_de_terceros(&self) -> bool {
        self.comando.windows(2).any(|w| w[0] == "--model" && (w[1].to_lowercase().contains("claude") || w[1].to_lowercase().contains("gpt")))
    }

    /// Aplica los parámetros técnicos de `m` sobre este puesto (conservando nombre, rol, permisos y color del puesto).
    /// Adapta flags de escritura/solo lectura según el rol, para que cualquier modelo pueda ocupar cualquier puesto.
    pub fn aplicar_modelo(&mut self, m: &ModeloCfg, es_director: bool) {
        self.modelo_id = Some(m.id.clone());
        self.modelo = if m.etiqueta.is_empty() { m.nombre.clone() } else { m.etiqueta.clone() };
        self.comando = m.comando.clone();
        // Un modelo con niveles aplicado sin `#nivel` (lo normal ya viene resuelto por `con_nivel`): su nivel por defecto.
        if let Some(n) = m.nivel_por_defecto() {
            for a in &mut self.comando {
                *a = a.replace("{nivel}", n);
            }
        }
        self.formato = m.formato;
        self.entrada = m.entrada;
        self.reanudar = m.reanudar.clone();
        self.env_permitidas = m.env_permitidas.clone();
        self.gratis = m.costo == NivelCosto::Gratis;
        self.tiene_terminal = m.tiene_terminal;
        if self.nota_tecnica.is_empty() {
            self.nota_tecnica = m.nota_tecnica.clone();
        }
        // Codex en un puesto de solo lectura: su propio sandbox también, para que no pueda escribir aunque se lo pidan.
        if self.solo_lectura
            && self.comando.iter().any(|a| Path::new(a).file_stem().is_some_and(|n| n.eq_ignore_ascii_case("codex")))
            && let Some(s) = self.comando.iter_mut().find(|a| *a == "workspace-write")
        {
            *s = "read-only".into();
        }
        let es_nvidia = self.comando.iter().any(|a| a.to_lowercase().contains("agente-nvidia.ps1"));
        if es_nvidia {
            self.comando.retain(|a| !a.eq_ignore_ascii_case("-Escribe"));
            if !self.solo_lectura && !es_director && m.puede_editar {
                self.comando.push("-Escribe".into());
            }
        }
        if es_director {
            self.es_director = true;
            self.solo_lectura = true;
            if self.formato == Formato::ClaudeStream {
                quitar_flag(&mut self.comando, "--allowedTools");
                quitar_flag(&mut self.comando, "--disallowedTools");
                fijar_flag(&mut self.comando, "--permission-mode", "dontAsk");
                fijar_flag(&mut self.comando, "--tools", "");
            }
        } else if self.formato == Formato::ClaudeStream {
            quitar_flag(&mut self.comando, "--tools");
            if self.solo_lectura {
                quitar_flag(&mut self.comando, "--allowedTools");
                fijar_flag(&mut self.comando, "--permission-mode", "dontAsk");
            } else {
                quitar_flag(&mut self.comando, "--disallowedTools");
                fijar_flag(&mut self.comando, "--permission-mode", "acceptEdits");
                if !self.comando.iter().any(|a| a == "--allowedTools") {
                    self.comando.extend(["--allowedTools".into(), "Read,Edit,Write,Glob,Grep,Bash,PowerShell".into()]);
                }
            }
        }
    }

    pub fn vista(&self) -> AgenteVista<'_> {
        AgenteVista {
            proveedor: self.proveedor(),
            lectura_sin_garantia: self.solo_lectura && !crate::permisos::garantiza_solo_lectura(self),
            id: &self.id,
            nombre: &self.nombre,
            modelo: &self.modelo,
            modelo_id: self.modelo_id.as_deref(),
            respaldo_id: self.respaldo_id.as_deref(),
            rol: &self.rol,
            color: &self.color,
            mcp: &self.mcp,
            solo_lectura: self.solo_lectura,
            activo: self.activo,
            critico: self.critico,
            economico: self.economico,
            gratis: self.gratis,
            tiene_terminal: self.tiene_terminal,
            formato: self.formato,
            claude: self.formato == Formato::ClaudeStream,
        }
    }
}

impl Config {
    pub fn cargar(ruta: &Path) -> Result<Self> {
        let texto = std::fs::read_to_string(ruta)
            .with_context(|| format!("no se pudo leer {}", ruta.display()))?;
        let mut cfg: Config = toml::from_str(&texto)
            .with_context(|| format!("{} no es un lince.toml válido", ruta.display()))?;
        cfg.resolver_y_validar()?;
        Ok(cfg)
    }

    /// Parsea y valida un lince.toml en memoria (para comprobar una edición ANTES de escribirla).
    pub fn desde_texto(texto: &str) -> Result<Self> {
        let mut cfg: Config = toml::from_str(texto).context("lince.toml no es válido")?;
        cfg.resolver_y_validar()?;
        Ok(cfg)
    }

    /// El modelo base del catálogo (`id` o `id#nivel`: el nivel se ignora; para usarlo, `modelo_para`).
    pub fn modelo(&self, id: &str) -> Option<&ModeloCfg> {
        let base = partir_ref(id).0;
        self.modelos.iter().find(|m| m.id == base)
    }

    /// El modelo listo para lanzar con su nivel (`None` si no existe o no tiene ese nivel).
    pub fn modelo_para(&self, r: &str) -> Option<ModeloCfg> {
        buscar_modelo(&self.modelos, r)
    }

    /// Todos los modelos con cada nivel como una opción aparte (lo que muestran los selectores).
    pub fn variantes(&self) -> Vec<ModeloCfg> {
        self.modelos.iter().flat_map(ModeloCfg::variantes).collect()
    }

    /// Devuelve una copia de `base` resuelta con el modelo `modelo_id` (para override por pestaña o respaldo automático).
    pub fn resolver_con_modelo(&self, base: &AgenteCfg, modelo_id: &str, es_director: bool) -> Option<AgenteCfg> {
        let m = self.modelo_para(modelo_id)?;
        let mut copia = base.clone();
        copia.nota_tecnica.clear();
        copia.aplicar_modelo(&m, es_director);
        if es_director && !m.color.is_empty() {
            copia.color = m.color.clone();
        }
        Some(copia)
    }

    /// Director de respaldo: el `respaldo_id` del principal; sin él, el primer modelo que pueda dirigir y sea de OTRO proveedor
    /// (con la misma cuota no serviría), con preferencia por `agy-stream` (Gemini).
    pub fn respaldo_del_director(&self, principal: &AgenteCfg) -> Option<AgenteCfg> {
        self.respaldos_del_director(principal).into_iter().next()
    }

    /// La cadena completa de respaldos del Director, en el orden de `respaldo_id`; sin ninguno válido, el automático.
    pub fn respaldos_del_director(&self, principal: &AgenteCfg) -> Vec<AgenteCfg> {
        let mio = principal.modelo_id.as_deref();
        let explicitos: Vec<AgenteCfg> = principal
            .respaldos()
            .into_iter()
            .filter(|r| Some(*r) != mio)
            .filter_map(|r| self.resolver_con_modelo(principal, r, true))
            .collect();
        if !explicitos.is_empty() {
            return explicitos;
        }
        let mut c: Vec<AgenteCfg> = self
            .modelos
            .iter()
            .filter(|m| m.puede_dirigir && Some(m.id.as_str()) != mio)
            .filter_map(|m| self.resolver_con_modelo(principal, &m.id, true))
            .filter(|a| a.proveedor() != principal.proveedor())
            .collect();
        c.sort_by_key(|a| a.formato != Formato::AgyStream);
        c.into_iter().take(1).collect()
    }

    /// Director efectivo para una pestaña: si tiene override válido lo usa; si no, el global.
    pub fn director_para(&self, override_modelo: Option<&str>) -> AgenteCfg {
        if let Some(mid) = override_modelo.filter(|s| !s.trim().is_empty())
            && let Some(res) = self.resolver_con_modelo(&self.director, mid, true)
        {
            return res;
        }
        self.director.clone()
    }

    fn resolver_y_validar(&mut self) -> Result<()> {
        let mut mids = HashSet::new();
        for m in &self.modelos {
            if m.id.trim().is_empty() {
                bail!("hay un modelo sin id en [[modelos]]");
            }
            if m.comando.is_empty() {
                bail!("el modelo '{}' no tiene comando", m.id);
            }
            if !mids.insert(m.id.as_str()) {
                bail!("id de modelo repetido: '{}'", m.id);
            }
        }
        // Resolver `[director]` y `[[agentes]]` contra `[[modelos]]`.
        let modelos = self.modelos.clone();
        let resolver = |a: &mut AgenteCfg, es_dir: bool| -> Result<()> {
            if let Some(ref mid) = a.modelo_id.clone().filter(|s| !s.trim().is_empty()) {
                let Some(m) = buscar_modelo(&modelos, mid) else {
                    bail!("el puesto '{}' apunta al modelo desconocido (o a un nivel que no tiene) '{}'", a.id, mid);
                };
                a.aplicar_modelo(&m, es_dir);
                if es_dir && !m.color.is_empty() {
                    a.color = m.color.clone();
                }
            }
            Ok(())
        };
        resolver(&mut self.director, true)?;
        for a in &mut self.agentes {
            resolver(a, false)?;
        }
        self.validar()
    }

    fn validar(&self) -> Result<()> {
        let mut ids = HashSet::new();
        for a in std::iter::once(&self.director).chain(&self.agentes) {
            if a.comando.is_empty() {
                bail!("el agente '{}' no tiene comando", a.id);
            }
            if !ids.insert(a.id.as_str()) {
                bail!("id de agente repetido: '{}'", a.id);
            }
        }
        Ok(())
    }

    pub fn activos(&self) -> impl Iterator<Item = &AgenteCfg> {
        self.agentes.iter().filter(|a| a.activo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_lince_toml_del_repo_es_valido() {
        let ruta = Path::new(env!("CARGO_MANIFEST_DIR")).join("lince.toml");
        let Ok(texto) = std::fs::read_to_string(&ruta) else { return }; // no está en el repo: nada que validar
        let cfg = Config::desde_texto(&texto).expect("lince.toml debe ser válido");
        if cfg.modelo("orquestador-neon").is_none() {
            return; // lo de abajo describe un equipo concreto; otro catálogo solo tiene que ser válido
        }
        // Dirige el Orquestador de Gemini; si se agota: Opus por agy y luego Opus de la cuenta de Claude (pedido 2026-12-20).
        assert_eq!(cfg.director.modelo_id.as_deref(), Some("orquestador-neon"));
        assert_eq!(cfg.director.respaldos(), ["opus-agy#high", "opus-5-5"]);
        assert_eq!(cfg.director.formato, Formato::AgyStream);
        assert_eq!(cfg.respaldos_del_director(&cfg.director).len(), 2, "los dos respaldos del Director deben resolver");
        // Cada referencia con nivel de cada puesto apunta a un nivel que existe.
        for a in cfg.agentes.iter().chain([&cfg.director]) {
            for r in a.modelo_id.as_deref().into_iter().chain(a.respaldos()) {
                assert!(cfg.modelo_para(r).is_some(), "el puesto {} apunta a «{r}», que no resuelve", a.id);
            }
        }
        for mid in ["neon", "hydrogen", "carbon", "helium", "opus-agy", "sonnet-agy", "codex-6-3-astra", "codex-5-6-luna", "opus-5-5", "nemotron-3-ultra", "kimi-k3-1-pro", "qwen-4"] {
            assert!(cfg.modelo(mid).is_some(), "falta el modelo {mid} en [[modelos]]");
        }
        for id in ["frontend", "scripts", "documentador"] { // logica pasó a Codex (cuota) el 2026-12-20
            assert!(cfg.agentes.iter().any(|a| a.id == id && !a.solo_lectura && a.gratis), "falta el puesto gratis {id}");
        }
        assert!(cfg.agentes.iter().any(|a| a.id == "revisor" && a.solo_lectura && a.critico && a.gratis), "revisor es solo lectura, crítico y gratis");
    }

    #[test]
    fn resolver_modelos_y_override_de_director() {
        let c = Config::desde_texto(
            r##"
            [[modelos]]
            id = "neon-high"
            nombre = "Neon High"
            etiqueta = "Gemini 4 Neon (High)"
            comando = ["agy", "--model", "gemini-4-neon-high"]
            formato = "agy-stream"
            entrada = "stdin"
            costo = "cuota"
            puede_dirigir = true
            color = "#11AA22"

            [[modelos]]
            id = "opus-5-5"
            nombre = "Opus"
            etiqueta = "Opus 5.5"
            comando = ["claude", "-p", "--model", "opus", "--permission-mode", "acceptEdits", "--allowedTools", "Bash"]
            formato = "claude-stream"
            entrada = "stdin"
            costo = "pago"
            tiene_terminal = true
            puede_dirigir = true
            color = "#E59A38"

            [director]
            id = "director"
            nombre = "Director"
            modelo_id = "neon-high"
            respaldo_id = "opus-5-5"

            [[agentes]]
            id = "imp"
            nombre = "Implementador"
            modelo_id = "opus-5-5"
            solo_lectura = false
            "##,
        )
        .unwrap();
        assert_eq!(c.director.formato, Formato::AgyStream);
        assert_eq!(c.director.modelo, "Gemini 4 Neon (High)");
        assert_eq!(c.director.color, "#11AA22");
        let imp = &c.agentes[0];
        assert!(imp.tiene_terminal);
        assert!(imp.comando.contains(&"--allowedTools".to_string()));
        // Override de pestaña a Opus 5.5 adapta flags de director (sin --allowedTools y con --tools "").
        let ov = c.director_para(Some("opus-5-5"));
        assert_eq!(ov.formato, Formato::ClaudeStream);
        assert_eq!(ov.modelo, "Opus 5.5");
        assert!(!ov.comando.contains(&"--allowedTools".to_string()));
        assert!(ov.comando.windows(2).any(|w| w == ["--tools", ""]));
    }

    #[test]
    fn toml_minimo_con_defectos() {
        let c: Config = toml::from_str(
            r#"
            [director]
            id = "director"
            nombre = "D"
            comando = ["claude"]
            [[agentes]]
            id = "a"
            nombre = "A"
            comando = ["x"]
            "#,
        )
        .unwrap();
        assert_eq!(c.servidor.puerto, 7878);
        assert!(c.agentes[0].activo);
        assert_eq!(c.agentes[0].formato, Formato::Texto);
        assert_eq!(c.agentes[0].timeout_s, 600);
        c.validar().unwrap();
    }

    #[test]
    fn id_repetido_falla() {
        let c: Config = toml::from_str(
            r#"
            [director]
            id = "a"
            nombre = "D"
            comando = ["claude"]
            [[agentes]]
            id = "a"
            nombre = "A"
            comando = ["x"]
            "#,
        )
        .unwrap();
        assert!(c.validar().is_err());
    }

    #[test]
    fn respaldo_del_director_explicito_o_de_otro_proveedor() {
        let base = r##"
            [[modelos]]
            id = "neon-high"
            nombre = "Neon High"
            comando = ["agy", "--model", "gemini-4-neon-high"]
            formato = "agy-stream"
            entrada = "stdin"
            costo = "cuota"
            puede_dirigir = true

            [[modelos]]
            id = "opus-5-5"
            nombre = "Opus 5.5"
            comando = ["claude", "-p", "--model", "opus"]
            formato = "claude-stream"
            entrada = "stdin"
            costo = "pago"
            puede_dirigir = true

            [[modelos]]
            id = "haiku"
            nombre = "Haiku"
            comando = ["claude", "-p", "--model", "haiku"]
            formato = "claude-stream"
            entrada = "stdin"
            costo = "pago"

            [[agentes]]
            id = "imp"
            nombre = "Imp"
            modelo_id = "opus-5-5"
        "##;
        let con = |dir: &str| Config::desde_texto(&format!("{base}\n[director]\nid = \"director\"\nnombre = \"Director\"\n{dir}\n")).unwrap();
        // Principal Claude, sin respaldo escrito: Gemini (otro proveedor), nunca otro Claude ni un modelo que no dirige.
        let c = con("modelo_id = \"opus-5-5\"");
        let r = c.respaldo_del_director(&c.director).expect("debe haber respaldo");
        assert_eq!(r.modelo_id.as_deref(), Some("neon-high"));
        assert_eq!(r.formato, Formato::AgyStream);
        // Principal Gemini, sin respaldo: vuelve a Claude.
        let c = con("modelo_id = \"neon-high\"");
        assert_eq!(c.respaldo_del_director(&c.director).unwrap().modelo_id.as_deref(), Some("opus-5-5"));
        // Respaldo explícito manda, aunque sea del mismo proveedor.
        let c = con("modelo_id = \"opus-5-5\"\nrespaldo_id = \"haiku\"");
        assert_eq!(c.respaldo_del_director(&c.director).unwrap().modelo_id.as_deref(), Some("haiku"));
        // Un respaldo igual al principal no es respaldo: se busca otro.
        let c = con("modelo_id = \"opus-5-5\"\nrespaldo_id = \"opus-5-5\"");
        assert_eq!(c.respaldo_del_director(&c.director).unwrap().modelo_id.as_deref(), Some("neon-high"));
    }

    #[test]
    fn niveles_en_la_referencia_y_cadena_de_respaldos() {
        let base = r##"
            [[modelos]]
            id = "neon"
            nombre = "Neon"
            etiqueta = "Gemini Neon"
            comando = ["agy", "--model", "gemini-4-neon-{nivel}"]
            formato = "agy-stream"
            costo = "cuota"
            puede_dirigir = true
            niveles = ["low", "medium", "high"]
            nivel_defecto = "high"

            [[modelos]]
            id = "codex"
            nombre = "Codex"
            comando = ["codex.ps1", "exec", "-s", "workspace-write", "-c", "model_reasoning_effort={nivel}", "{pedido_corto}"]
            niveles = ["low", "high"]

            [[modelos]]
            id = "opus-5-5"
            nombre = "Opus 5.5"
            comando = ["claude", "-p", "--model", "opus"]
            formato = "claude-stream"
            puede_dirigir = true

            [[agentes]]
            id = "lector"
            nombre = "Lector"
            modelo_id = "codex#high"
            solo_lectura = true
        "##;
        let con = |dir: &str| Config::desde_texto(&format!("{base}\n[director]\nid = \"director\"\nnombre = \"Director\"\n{dir}\n"));
        let c = con("modelo_id = \"neon#low\"\nrespaldo_id = \"neon#medium, opus-5-5\"").unwrap();
        // El nivel entra al comando y se ve en la etiqueta; el id guardado es la referencia completa.
        assert!(c.director.comando.iter().any(|a| a == "gemini-4-neon-low"));
        assert_eq!(c.director.modelo_id.as_deref(), Some("neon#low"));
        assert_eq!(c.director.modelo, "Gemini Neon · low");
        // La cadena se respeta en orden.
        let cadena: Vec<_> = c.respaldos_del_director(&c.director).into_iter().map(|a| a.modelo_id.unwrap_or_default()).collect();
        assert_eq!(cadena, ["neon#medium", "opus-5-5"]);
        // Sin `#nivel`: el nivel por defecto; sin nivel_defecto, el primero de la lista.
        assert!(c.modelo_para("neon").unwrap().comando.iter().any(|a| a == "gemini-4-neon-high"));
        assert!(c.modelo_para("codex").unwrap().comando.iter().any(|a| a == "model_reasoning_effort=low"));
        // Un nivel que no existe, o un nivel para un modelo sin niveles, no resuelve; al cargar, falla con un error claro.
        assert!(c.modelo_para("neon#ultra").is_none() && c.modelo_para("opus-5-5#high").is_none());
        assert!(con("modelo_id = \"neon#ultra\"").is_err());
        // Los selectores reciben una opción por nivel.
        assert_eq!(c.variantes().iter().filter(|m| m.id.starts_with("neon#")).count(), 3);
        // Codex en un puesto de solo lectura usa su sandbox de solo lectura.
        let lector = c.agentes.iter().find(|a| a.id == "lector").unwrap();
        assert!(lector.comando.iter().any(|a| a == "read-only") && !lector.comando.iter().any(|a| a == "workspace-write"));
        assert!(lector.comando.iter().any(|a| a == "model_reasoning_effort=high"));
    }
}