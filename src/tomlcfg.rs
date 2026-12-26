//! Edición de `lince.toml` conservando comentarios (`toml_edit`) y validación de agentes.
//! Todas las funciones de texto devuelven el TOML nuevo SIN escribirlo: quien llama lo valida como `Config` y lo guarda.
use crate::config::{AgenteCfg, Entrada, Formato, ModeloCfg, NivelCosto};
use serde::{Deserialize, Serialize};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, Value, value};

pub const PLANTILLAS: [&str; 4] = ["orq", "sesion", "archivo", "pedido_corto"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct ModeloEdit {
    pub id: String,
    pub nombre: String,
    pub etiqueta: String,
    pub comando: Vec<String>,
    /// "claude-stream" | "agy-stream" | "texto"
    pub formato: String,
    /// "stdin" | "archivo"
    pub entrada: String,
    pub reanudar: Vec<String>,
    pub env_permitidas: Vec<String>,
    /// "gratis" | "cuota" | "pago"
    pub costo: String,
    pub tiene_terminal: bool,
    pub puede_editar: bool,
    pub puede_dirigir: bool,
    pub nota_tecnica: String,
    pub color: String,
    pub timeout_s: u64,
    /// Niveles elegibles (el comando lleva `{nivel}`); vacío = sin niveles.
    pub niveles: Vec<String>,
    pub nivel_defecto: String,
}

impl From<&ModeloCfg> for ModeloEdit {
    fn from(m: &ModeloCfg) -> Self {
        Self {
            id: m.id.clone(),
            nombre: m.nombre.clone(),
            etiqueta: m.etiqueta.clone(),
            comando: m.comando.clone(),
            formato: formato_str(m.formato).into(),
            entrada: if m.entrada == Entrada::Archivo { "archivo" } else { "stdin" }.into(),
            reanudar: m.reanudar.clone(),
            env_permitidas: m.env_permitidas.clone(),
            costo: match m.costo {
                NivelCosto::Gratis => "gratis",
                NivelCosto::Cuota => "cuota",
                NivelCosto::Pago => "pago",
            }
            .into(),
            tiene_terminal: m.tiene_terminal,
            puede_editar: m.puede_editar,
            puede_dirigir: m.puede_dirigir,
            nota_tecnica: m.nota_tecnica.clone(),
            color: m.color.clone(),
            timeout_s: m.timeout_s,
            niveles: m.niveles.clone(),
            nivel_defecto: m.nivel_defecto.clone(),
        }
    }
}

fn formato_str(f: Formato) -> &'static str {
    match f {
        Formato::ClaudeStream => "claude-stream",
        Formato::AgyStream => "agy-stream",
        Formato::Texto => "texto",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct AgenteEdit {
    pub id: String,
    pub nombre: String,
    pub modelo: String,
    /// Si se indica, hereda la mecánica técnica desde `[[modelos]]`.
    pub modelo_id: Option<String>,
    /// Modelo de respaldo (`id` en `[[modelos]]`) si falla o se queda sin cuota/llave.
    pub respaldo_id: Option<String>,
    pub rol: String,
    pub color: String,
    pub activo: bool,
    pub solo_lectura: bool,
    pub critico: bool,
    pub economico: bool,
    pub gratis: bool,
    pub tiene_terminal: bool,
    pub nota_tecnica: String,
    pub prompt_agente: String,
    pub env_permitidas: Vec<String>,
    pub timeout_s: u64,
    pub comando: Vec<String>,
    /// "stdin" | "archivo"
    pub entrada: String,
    /// "claude-stream" | "agy-stream" | "texto"
    pub formato: String,
    pub reanudar: Vec<String>,
    pub mcp: Vec<String>,
    /// Solo el director: texto extra del system prompt.
    pub prompt_extra: String,
}

impl From<&AgenteCfg> for AgenteEdit {
    fn from(a: &AgenteCfg) -> Self {
        Self {
            id: a.id.clone(),
            nombre: a.nombre.clone(),
            modelo: a.modelo.clone(),
            modelo_id: a.modelo_id.clone(),
            respaldo_id: a.respaldo_id.clone(),
            rol: a.rol.clone(),
            color: a.color.clone(),
            activo: a.activo,
            solo_lectura: a.solo_lectura,
            critico: a.critico,
            economico: a.economico,
            gratis: a.gratis,
            tiene_terminal: a.tiene_terminal,
            nota_tecnica: a.nota_tecnica.clone(),
            prompt_agente: a.prompt_agente.clone(),
            env_permitidas: a.env_permitidas.clone(),
            timeout_s: a.timeout_s,
            comando: a.comando.clone(),
            entrada: if a.entrada == Entrada::Archivo { "archivo" } else { "stdin" }.into(),
            formato: formato_str(a.formato).into(),
            reanudar: a.reanudar.clone(),
            mcp: a.mcp.clone(),
            prompt_extra: a.prompt_extra.clone(),
        }
    }
}

/// Todas las `{plantilla}` de un argumento deben ser conocidas y las llaves estar balanceadas.
pub fn validar_plantillas(arg: &str) -> Result<(), String> {
    let mut resto = arg;
    while let Some(i) = resto.find(['{', '}']) {
        if resto.as_bytes()[i] == b'}' {
            return Err(format!("llave de cierre sin abrir en «{arg}»"));
        }
        let Some(f) = resto[i + 1..].find('}') else { return Err(format!("llave sin cerrar en «{arg}»")) };
        let nombre = &resto[i + 1..i + 1 + f];
        if !PLANTILLAS.contains(&nombre) {
            return Err(format!("plantilla desconocida {{{nombre}}} (válidas: {{orq}}, {{sesion}}, {{archivo}}, {{pedido_corto}})"));
        }
        resto = &resto[i + 1 + f + 1..];
    }
    Ok(())
}

pub fn id_agente_valido(id: &str) -> bool {
    let mut c = id.chars();
    id.len() <= 32 && c.next().is_some_and(|x| x.is_ascii_lowercase()) && c.all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_' || x == '-')
}

/// `otros_ids`: los ids de los demás agentes (sin el propio) para detectar repetidos.
pub fn validar_agente(a: &AgenteEdit, otros_ids: &[String], es_director: bool) -> Result<(), String> {
    if !id_agente_valido(&a.id) {
        return Err("id: minúsculas, dígitos, «-» o «_», empieza con letra, máx. 32".into());
    }
    if otros_ids.iter().any(|o| o == &a.id) {
        return Err(format!("id «{}» repetido", a.id));
    }
    if a.nombre.trim().is_empty() || a.nombre.chars().count() > 40 {
        return Err("nombre: entre 1 y 40 caracteres".into());
    }
    if a.modelo.chars().count() > 60 {
        return Err("modelo: máx. 60 caracteres".into());
    }
    if a.rol.chars().count() > 600 {
        return Err("rol: máx. 600 caracteres".into());
    }
    if a.prompt_extra.chars().count() > 4000 {
        return Err("prompt extra: máx. 4000 caracteres".into());
    }
    if a.prompt_agente.chars().count() > 4000 {
        return Err("prompt del puesto: máx. 4000 caracteres".into());
    }
    if a.nota_tecnica.chars().count() > 600 {
        return Err("nota técnica: máx. 600 caracteres".into());
    }
    if !crate::prefs::color_valido(&a.color) {
        return Err("color: debe ser #RRGGBB".into());
    }
    if !(10..=7200).contains(&a.timeout_s) {
        return Err("timeout_s: entre 10 y 7200".into());
    }
    let usa_catalogo = a.modelo_id.as_deref().is_some_and(|s| !s.trim().is_empty());
    if !usa_catalogo {
        if !matches!(a.entrada.as_str(), "stdin" | "archivo") {
            return Err("entrada: «stdin» o «archivo»".into());
        }
        if !matches!(a.formato.as_str(), "claude-stream" | "agy-stream" | "texto") {
            return Err("formato: «claude-stream», «agy-stream» o «texto»".into());
        }
        if a.comando.is_empty() || a.comando[0].trim().is_empty() {
            return Err("comando: falta el programa".into());
        }
        for arg in a.comando.iter().chain(&a.reanudar) {
            if arg.chars().count() > 2000 || arg.contains('\0') {
                return Err("comando: argumento demasiado largo o con caracteres no válidos".into());
            }
            validar_plantillas(arg)?;
        }
        if a.entrada == "archivo" && !a.comando.iter().any(|x| x.contains("{pedido_corto}") || x.contains("{archivo}")) {
            return Err("entrada «archivo»: el comando debe incluir {pedido_corto} o {archivo}".into());
        }
    }
    if es_director && a.id != "director" {
        return Err("el id del director es «director»".into());
    }
    Ok(())
}

pub fn validar_modelo(m: &ModeloEdit, otros_ids: &[String]) -> Result<(), String> {
    if !id_agente_valido(&m.id) {
        return Err("id: minúsculas, dígitos, «-» o «_», empieza con letra, máx. 32".into());
    }
    if otros_ids.iter().any(|o| o == &m.id) {
        return Err(format!("id de modelo «{}» repetido", m.id));
    }
    if m.nombre.trim().is_empty() || m.nombre.chars().count() > 40 {
        return Err("nombre: entre 1 y 40 caracteres".into());
    }
    if m.etiqueta.chars().count() > 60 {
        return Err("etiqueta: máx. 60 caracteres".into());
    }
    if m.nota_tecnica.chars().count() > 600 {
        return Err("nota técnica: máx. 600 caracteres".into());
    }
    if !crate::prefs::color_valido(&m.color) {
        return Err("color: debe ser #RRGGBB".into());
    }
    if !(10..=7200).contains(&m.timeout_s) {
        return Err("timeout_s: entre 10 y 7200".into());
    }
    if !matches!(m.entrada.as_str(), "stdin" | "archivo") {
        return Err("entrada: «stdin» o «archivo»".into());
    }
    if !matches!(m.formato.as_str(), "claude-stream" | "agy-stream" | "texto") {
        return Err("formato: «claude-stream», «agy-stream» o «texto»".into());
    }
    if !matches!(m.costo.as_str(), "gratis" | "cuota" | "pago") {
        return Err("costo: «gratis», «cuota» o «pago»".into());
    }
    if m.comando.is_empty() || m.comando[0].trim().is_empty() {
        return Err("comando: falta el programa".into());
    }
    for arg in m.comando.iter().chain(&m.reanudar) {
        if arg.chars().count() > 2000 || arg.contains('\0') {
            return Err("comando: argumento demasiado largo o con caracteres no válidos".into());
        }
        validar_plantillas(arg)?;
    }
    if m.entrada == "archivo" && !m.comando.iter().any(|x| x.contains("{pedido_corto}") || x.contains("{archivo}")) {
        return Err("entrada «archivo»: el comando debe incluir {pedido_corto} o {archivo}".into());
    }
    Ok(())
}

fn doc(texto: &str) -> Result<DocumentMut, String> {
    texto.parse::<DocumentMut>().map_err(|e| format!("lince.toml no es TOML válido: {e}"))
}

/// Cambia un valor conservando el comentario y los espacios de su línea.
fn poner(t: &mut Table, k: &str, v: Value) {
    if let Some(viejo) = t.get_mut(k).and_then(Item::as_value_mut) {
        let dec = viejo.decor().clone();
        *viejo = v;
        *viejo.decor_mut() = dec;
    } else {
        t[k] = value(v);
    }
}

fn lista(v: &[String]) -> Value {
    let mut a = Array::new();
    v.iter().for_each(|x| a.push(x.as_str()));
    Value::Array(a)
}

fn volcar(t: &mut Table, a: &AgenteEdit, director: bool) {
    poner(t, "nombre", a.nombre.trim().into());
    poner(t, "rol", a.rol.trim().into());
    poner(t, "color", a.color.trim().into());
    poner(t, "timeout_s", i64::try_from(a.timeout_s).unwrap_or(600).into());
    let mid = a.modelo_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
    if let Some(id) = mid {
        poner(t, "modelo_id", id.into());
        for k in ["modelo", "comando", "formato", "entrada", "reanudar", "env_permitidas"] {
            t.remove(k);
        }
    } else {
        t.remove("modelo_id");
        poner(t, "modelo", a.modelo.trim().into());
        poner(t, "comando", lista(&a.comando));
        poner(t, "formato", a.formato.as_str().into());
        poner(t, "entrada", a.entrada.as_str().into());
        poner(t, "reanudar", lista(&a.reanudar));
        if !a.env_permitidas.is_empty() {
            poner(t, "env_permitidas", lista(&a.env_permitidas));
        }
    }
    match a.respaldo_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(r) => poner(t, "respaldo_id", r.into()),
        None => {
            t.remove("respaldo_id");
        }
    }
    if director {
        poner(t, "prompt_extra", a.prompt_extra.as_str().into());
    } else {
        poner(t, "activo", a.activo.into());
        poner(t, "solo_lectura", a.solo_lectura.into());
        poner(t, "critico", a.critico.into());
        poner(t, "economico", a.economico.into());
        if mid.is_none() {
            if a.gratis {
                poner(t, "gratis", true.into());
            } else {
                t.remove("gratis");
            }
            if a.tiene_terminal {
                poner(t, "tiene_terminal", true.into());
            } else {
                t.remove("tiene_terminal");
            }
        } else {
            t.remove("gratis");
            t.remove("tiene_terminal");
        }
        if a.nota_tecnica.trim().is_empty() {
            t.remove("nota_tecnica");
        } else {
            poner(t, "nota_tecnica", a.nota_tecnica.trim().into());
        }
        if a.prompt_agente.trim().is_empty() {
            t.remove("prompt_agente");
        } else {
            poner(t, "prompt_agente", a.prompt_agente.trim().into());
        }
        poner(t, "mcp", lista(&a.mcp));
    }
}

fn volcar_modelo(t: &mut Table, m: &ModeloEdit) {
    poner(t, "nombre", m.nombre.trim().into());
    poner(t, "etiqueta", m.etiqueta.trim().into());
    poner(t, "comando", lista(&m.comando));
    poner(t, "formato", m.formato.as_str().into());
    poner(t, "entrada", m.entrada.as_str().into());
    if m.reanudar.is_empty() {
        t.remove("reanudar");
    } else {
        poner(t, "reanudar", lista(&m.reanudar));
    }
    if m.env_permitidas.is_empty() {
        t.remove("env_permitidas");
    } else {
        poner(t, "env_permitidas", lista(&m.env_permitidas));
    }
    poner(t, "costo", m.costo.as_str().into());
    poner(t, "tiene_terminal", m.tiene_terminal.into());
    poner(t, "puede_editar", m.puede_editar.into());
    poner(t, "puede_dirigir", m.puede_dirigir.into());
    if m.nota_tecnica.trim().is_empty() {
        t.remove("nota_tecnica");
    } else {
        poner(t, "nota_tecnica", m.nota_tecnica.trim().into());
    }
    poner(t, "color", m.color.trim().into());
    poner(t, "timeout_s", i64::try_from(m.timeout_s).unwrap_or(600).into());
    // Solo se escriben si vienen: un editor que no conoce los niveles no los borra.
    if !m.niveles.is_empty() {
        poner(t, "niveles", lista(&m.niveles));
    }
    if !m.nivel_defecto.trim().is_empty() {
        poner(t, "nivel_defecto", m.nivel_defecto.trim().into());
    }
}

/// Quita de un `respaldo_id` (lista separada por comas) los eslabones del modelo `id` (con o sin `#nivel`).
fn quitar_de_respaldos(t: &mut Table, id: &str) {
    let Some(actual) = t.get("respaldo_id").and_then(Item::as_str).map(str::to_string) else { return };
    let resto: Vec<&str> = crate::config::lista_ids(Some(&actual)).into_iter().filter(|r| crate::config::partir_ref(r).0 != id).collect();
    if resto.is_empty() {
        t.remove("respaldo_id");
    } else {
        poner(t, "respaldo_id", resto.join(", ").into());
    }
}

/// Crea o actualiza una entrada en `[[modelos]]` conservando comentarios.
pub fn aplicar_modelo(texto: &str, m: &ModeloEdit, nuevo: bool) -> Result<String, String> {
    let mut d = doc(texto)?;
    let mods = d.entry("modelos").or_insert(Item::ArrayOfTables(ArrayOfTables::new())).as_array_of_tables_mut().ok_or("«modelos» no es una lista de tablas")?;
    let pos = mods.iter().position(|t| t.get("id").and_then(Item::as_str) == Some(m.id.as_str()));
    match (pos, nuevo) {
        (Some(_), true) => return Err(format!("ya existe el modelo «{}»", m.id)),
        (Some(i), false) => volcar_modelo(mods.get_mut(i).ok_or("modelo no encontrado")?, m),
        (None, true) => {
            let mut t = Table::new();
            t["id"] = value(m.id.as_str());
            volcar_modelo(&mut t, m);
            mods.push(t);
        }
        (None, false) => return Err(format!("no existe el modelo «{}»", m.id)),
    }
    Ok(d.to_string())
}

pub fn borrar_modelo(texto: &str, id: &str) -> Result<String, String> {
    let mut d = doc(texto)?;
    let en_uso = |t: &Table| t.get("modelo_id").and_then(Item::as_str).map(|m| crate::config::partir_ref(m).0) == Some(id);
    if d.get("director").and_then(Item::as_table).is_some_and(en_uso) {
        return Err(format!("el Director usa el modelo «{id}»: cambia el Director antes de borrarlo"));
    }
    if let Some(ag) = d.get("agentes").and_then(Item::as_array_of_tables)
        && let Some(p) = ag.iter().find(|t| en_uso(t))
    {
        let pid = p.get("id").and_then(Item::as_str).unwrap_or("?");
        return Err(format!("el puesto «{pid}» usa el modelo «{id}»: reasígnalo antes de borrarlo"));
    }
    // Si algún puesto lo tenía solo como respaldo, limpiamos ese respaldo automáticamente.
    if let Some(dir) = d.get_mut("director").and_then(Item::as_table_mut) {
        quitar_de_respaldos(dir, id);
    }
    if let Some(ag) = d.get_mut("agentes").and_then(Item::as_array_of_tables_mut) {
        for t in ag.iter_mut() {
            quitar_de_respaldos(t, id);
        }
    }
    let mods = d.get_mut("modelos").and_then(Item::as_array_of_tables_mut).ok_or("no hay modelos")?;
    let i = mods.iter().position(|t| t.get("id").and_then(Item::as_str) == Some(id)).ok_or_else(|| format!("no existe el modelo «{id}»"))?;
    mods.remove(i);
    Ok(d.to_string())
}

/// Cambia en 1 clic el `modelo_id` (y opcionalmente el `respaldo_id`) de `[director]` o de un puesto en `[[agentes]]`.
pub fn fijar_modelo_puesto(texto: &str, puesto_id: &str, modelo_id: Option<&str>, respaldo_id: Option<Option<&str>>) -> Result<String, String> {
    let mut d = doc(texto)?;
    let tabla: &mut Table = if puesto_id == "director" {
        d.entry("director").or_insert(Item::Table(Table::new())).as_table_mut().ok_or("[director] no es una tabla")?
    } else {
        let ag = d.get_mut("agentes").and_then(Item::as_array_of_tables_mut).ok_or("no hay agentes")?;
        ag.iter_mut()
            .find(|t| t.get("id").and_then(Item::as_str) == Some(puesto_id))
            .ok_or_else(|| format!("no existe el puesto «{puesto_id}»"))?
    };
    if let Some(mid) = modelo_id.map(str::trim).filter(|s| !s.is_empty()) {
        poner(tabla, "modelo_id", mid.into());
        for k in ["modelo", "comando", "formato", "entrada", "reanudar", "env_permitidas"] {
            tabla.remove(k);
        }
    }
    if let Some(resp) = respaldo_id {
        match resp.map(str::trim).filter(|s| !s.is_empty()) {
            Some(r) => poner(tabla, "respaldo_id", r.into()),
            None => {
                tabla.remove("respaldo_id");
            }
        }
    }
    Ok(d.to_string())
}

/// Enciende o apaga un puesto de `[[agentes]]` (`activo`) sin tocar nada más.
pub fn fijar_activo(texto: &str, puesto_id: &str, activo: bool) -> Result<String, String> {
    let mut d = doc(texto)?;
    let ag = d.get_mut("agentes").and_then(Item::as_array_of_tables_mut).ok_or("no hay agentes")?;
    let t = ag
        .iter_mut()
        .find(|t| t.get("id").and_then(Item::as_str) == Some(puesto_id))
        .ok_or_else(|| format!("no existe el puesto «{puesto_id}»"))?;
    poner(t, "activo", activo.into());
    Ok(d.to_string())
}

/// Actualiza el director o un agente existente (por `a.id`); con `nuevo` lo agrega al final.
pub fn aplicar_agente(texto: &str, a: &AgenteEdit, nuevo: bool) -> Result<String, String> {
    let mut d = doc(texto)?;
    if a.id == "director" && !nuevo {
        let t = d.entry("director").or_insert(Item::Table(Table::new())).as_table_mut().ok_or("[director] no es una tabla")?;
        volcar(t, a, true);
        return Ok(d.to_string());
    }
    let ag = d.entry("agentes").or_insert(Item::ArrayOfTables(ArrayOfTables::new())).as_array_of_tables_mut().ok_or("«agentes» no es una lista de tablas")?;
    let pos = ag.iter().position(|t| t.get("id").and_then(Item::as_str) == Some(a.id.as_str()));
    match (pos, nuevo) {
        (Some(_), true) => return Err(format!("ya existe el agente «{}»", a.id)),
        (Some(i), false) => volcar(ag.get_mut(i).ok_or("agente no encontrado")?, a, false),
        (None, true) => {
            let mut t = Table::new();
            t["id"] = value(a.id.as_str());
            volcar(&mut t, a, false);
            ag.push(t);
        }
        (None, false) => return Err(format!("no existe el agente «{}»", a.id)),
    }
    Ok(d.to_string())
}

pub fn borrar_agente(texto: &str, id: &str) -> Result<String, String> {
    let mut d = doc(texto)?;
    let ag = d.get_mut("agentes").and_then(Item::as_array_of_tables_mut).ok_or("no hay agentes")?;
    let i = ag.iter().position(|t| t.get("id").and_then(Item::as_str) == Some(id)).ok_or_else(|| format!("no existe el agente «{id}»"))?;
    ag.remove(i);
    Ok(d.to_string())
}

/// Reordena los `[[agentes]]` según `ids` (los que no aparezcan quedan al final, en su orden).
pub fn reordenar_agentes(texto: &str, ids: &[String]) -> Result<String, String> {
    let mut d = doc(texto)?;
    let ag = d.get_mut("agentes").and_then(Item::as_array_of_tables_mut).ok_or("no hay agentes")?;
    let mut previos: Vec<Table> = ag.iter().cloned().collect();
    // `toml_edit` escribe las tablas ordenadas por su `position()` original, no por su lugar en la lista:
    // se reasignan las mismas posiciones, en orden, a las tablas ya reordenadas.
    let mut posiciones: Vec<isize> = previos.iter().filter_map(Table::position).collect();
    posiciones.sort_unstable();
    let mut ordenadas: Vec<Table> = vec![];
    for id in ids {
        if let Some(p) = previos.iter().position(|t| t.get("id").and_then(Item::as_str) == Some(id.as_str())) {
            ordenadas.push(previos.remove(p));
        }
    }
    ordenadas.extend(previos);
    let mut nuevos = ArrayOfTables::new();
    for (k, mut t) in ordenadas.into_iter().enumerate() {
        if let Some(&p) = posiciones.get(k) {
            t.set_position(Some(p));
        }
        nuevos.push(t);
    }
    d["agentes"] = Item::ArrayOfTables(nuevos);
    Ok(d.to_string())
}

#[derive(Debug, Clone, PartialEq)]
pub enum Valor {
    Texto(String),
    Num(i64),
    Lista(Vec<String>),
    /// Borra la clave.
    Quitar,
}

/// Fija campos sueltos de una tabla (`servidor`, `proyecto`, `vista_previa`…), creándola si no existe.
pub fn fijar_campos(texto: &str, tabla: &str, campos: &[(&str, Valor)]) -> Result<String, String> {
    let mut d = doc(texto)?;
    let t = d.entry(tabla).or_insert(Item::Table(Table::new())).as_table_mut().ok_or_else(|| format!("[{tabla}] no es una tabla"))?;
    for (k, v) in campos {
        match v {
            Valor::Texto(s) => poner(t, k, s.as_str().into()),
            Valor::Num(n) => poner(t, k, (*n).into()),
            Valor::Lista(l) => poner(t, k, lista(l)),
            Valor::Quitar => {
                t.remove(k);
            }
        }
    }
    Ok(d.to_string())
}

#[cfg(test)]
#[path = "tomlcfg_tests.rs"]
mod tests;
