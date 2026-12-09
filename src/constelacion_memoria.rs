//! Constelación de la memoria: convierte lo que el panel de Memoria muestra (instrucciones de Claude, hechos, tareas y notas
//! de `~/.claude/projects/*/memory`) en pseudo-notas para reutilizar el layout de `constelacion_layout`.
//!
//! Solo se leen los archivos que `memclaude::listar` devuelve (y siempre a través de `memclaude::leer`), los hechos que trae
//! `Entrada` y los archivos de las tareas de `listar_tareas`. Nunca credenciales, `settings*.json` ni nada fuera de eso.
use crate::constelacion::Archivo;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// Tope de caracteres de cada `Item` (después de redactar).
pub const MAX_TEXTO: usize = 40_000;
/// Tope de menciones por `Item`.
pub const MAX_MENCIONES: usize = 20;
/// Extensiones que cuentan como «esto nombra un archivo».
const EXTENSIONES: [&str; 10] = [".md", ".rs", ".js", ".py", ".ts", ".json", ".toml", ".txt", ".html", ".css"];

/// Todo lo que hay que convertir en notas.
#[derive(Debug, Clone, Default)]
pub struct Entrada {
    pub home: PathBuf,
    /// Carpeta de la sesión.
    pub carpeta: PathBuf,
    pub orq: PathBuf,
    pub proyecto: Vec<crate::memoria::Hecho>,
    pub globales: Vec<crate::memoria::Hecho>,
    /// Lo que devuelve `Memoria::listar_tareas` (`[{id, archivos: [{nombre, ruta}]}]`).
    pub tareas: Value,
}

/// Una pieza de memoria ya redactada y lista para volverse nota.
#[derive(Debug, Clone, Default)]
pub struct Item {
    /// Global | Proyecto | Sesión | Claude: <nombre del proyecto>
    pub ambito: String,
    /// hecho | tarea | memoria | instrucciones
    pub clase: &'static str,
    /// Ruta absoluta; vacía para un hecho.
    pub ruta: String,
    /// Texto redactado (máx. `MAX_TEXTO` caracteres).
    pub texto: String,
    /// Solo hechos.
    pub sesion: String,
    /// Solo hechos: «AAAA-MM-DD HH:MM» local (o solo la fecha).
    pub cuando: String,
    /// Nombres o rutas de archivos que nombra, sin repetidos (máx. `MAX_MENCIONES`).
    pub menciona: Vec<String>,
}

/// ¿Este nombre de archivo está prohibido aunque aparezca en una lista?
fn prohibido(ruta: &Path) -> bool {
    let nombre = ruta.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let empieza = |x: &str| nombre.starts_with(x);
    let termina = |x: &str| nombre.ends_with(x);
    empieza(".credentials")
        || (empieza("settings") && termina(".json"))
        || nombre == "tokens"
        || empieza("tokens.")
        // Llaves, entornos y credenciales de otras herramientas.
        || empieza(".env")
        || termina(".pem")
        || termina(".key")
        || empieza("id_rsa")
        || empieza("id_ed25519")
        || empieza(".netrc")
        || empieza(".npmrc")
        || empieza(".pypirc")
        || empieza("secrets")
        || termina(".kdbx")
}

/// Redacta y recorta (redactar antes de recortar: una llave cortada en el borde dejaría escapar su principio).
fn limpio(texto: &str) -> String {
    crate::secretos::redactar(texto).chars().take(MAX_TEXTO).collect()
}

fn parece_archivo(t: &str) -> bool {
    let bajo = t.to_lowercase();
    EXTENSIONES.iter().any(|e| bajo.len() > e.len() && bajo.ends_with(e))
}

/// Tokens del texto que parecen archivos, sin repetidos (comparando sin mayúsculas) y como mucho `MAX_MENCIONES`.
/// Se corta por lo que no puede ir en una ruta (`[`, `(`, comas, comillas…), así `[nota](nota.md)` deja `nota.md`.
fn menciones(texto: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut vistos: HashSet<String> = HashSet::new();
    let mut resto = texto;
    loop {
        let inicio = resto.find(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '\\' | '~' | '+'));
        let Some(inicio) = inicio else { break };
        resto = &resto[inicio..];
        let fin = resto
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '\\' | '~' | '+' | ':')))
            .unwrap_or(resto.len());
        let bruto = &resto[..fin];
        resto = &resto[fin..];
        // Un punto final de frase no es parte del nombre.
        let t = bruto.trim_end_matches('.');
        if t.contains("://") || !parece_archivo(t) {
            continue;
        }
        if vistos.insert(t.to_lowercase()) {
            out.push(t.to_string());
            if out.len() >= MAX_MENCIONES {
                break;
            }
        }
    }
    out
}

fn item(ambito: String, clase: &'static str, ruta: String, texto: &str, sesion: String) -> Item {
    let texto = limpio(texto);
    let menciona = menciones(&texto);
    Item { ambito, clase, ruta, texto, sesion, menciona, ..Default::default() }
}

/// Ámbito y clase de un grupo de `memclaude::listar`, salvo el nombre legible de los de Claude.
fn grupo_ambito(grupo: &str) -> (String, &'static str) {
    match grupo {
        "Global" => ("Global".to_string(), "instrucciones"),
        "Carpeta del proyecto" => ("Proyecto".to_string(), "instrucciones"),
        _ => ("Claude".to_string(), "memoria"),
    }
}

/// Slug de un grupo de `memclaude::listar` (los de Claude; para el resto devuelve el mismo nombre).
fn slug_de(grupo: &str) -> &str {
    grupo.strip_prefix("Memoria de este proyecto (").and_then(|r| r.strip_suffix(')')).unwrap_or(grupo)
}

/// Último tramo visible de un slug (sin la ruta del PC). Vacío si no queda ninguno.
pub fn nombre_del_slug(slug: &str) -> String {
    slug.split('-').rfind(|t| !t.is_empty()).unwrap_or("").to_string()
}

/// ¿El nombre todavía parece el slug de una ruta? Claude Code convierte `C:\...` en `C--...` y `/home/...` en `-home-...`.
pub fn parece_slug_ruta(nombre: &str) -> bool {
    let b = nombre.as_bytes();
    nombre.starts_with('-') || (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b'-' && b[2] == b'-')
}

/// Nombre legible de un proyecto a partir del slug de su carpeta de Claude y su último tramo como padre.
/// El slug cambia cada carácter no alfanumérico por `-` y no se puede invertir del todo: si coincide con la carpeta de
/// trabajo conocida se usa su nombre real (con guiones y todo); si no, el último tramo del slug.
fn nombre_slug(slug: &str, carpeta: &Path) -> (String, String) {
    if !slug.is_empty() && crate::memclaude::slug_proyecto(carpeta).eq_ignore_ascii_case(slug)
        && let Some(nombre) = carpeta.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty()) {
            let padre = carpeta.parent().and_then(|p| p.file_name()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            return (nombre, padre);
        }
    let mut ultimo = String::new();
    let mut padre = String::new();
    for tramo in slug.split('-').filter(|t| !t.is_empty()) {
        padre = std::mem::take(&mut ultimo);
        ultimo = tramo.to_string();
    }
    (ultimo, padre)
}

/// Nombres legibles de varios slugs. Si dos terminan igual (p. ej. `...\Desktop\proyecto` y `...\Otro\proyecto`), se
/// antepone la carpeta padre para distinguirlos.
fn nombres_legibles(slugs: &[String], carpeta: &Path) -> Vec<String> {
    let partes: Vec<(String, String)> = slugs.iter().map(|s| nombre_slug(s, carpeta)).collect();
    let mut cuenta: HashMap<String, usize> = HashMap::new();
    for (base, _) in &partes {
        if !base.is_empty() {
            *cuenta.entry(base.to_lowercase()).or_default() += 1;
        }
    }
    partes
        .into_iter()
        .map(|(base, padre)| {
            let repetido = !base.is_empty() && cuenta.get(&base.to_lowercase()).copied().unwrap_or(0) > 1;
            if repetido && !padre.is_empty() { format!("{padre}/{base}") } else { base }
        })
        .collect()
}

/// Recolecta las notas de memoria de Claude, los hechos y las tareas. En ese orden.
pub fn recolectar(e: &Entrada) -> Vec<Item> {
    let mut out = vec![];

    // 1) Memoria de Claude: EXACTAMENTE lo que devuelve `listar`, leído con `leer`.
    let grupos = crate::memclaude::listar(&e.home, &e.carpeta);
    // Los slugs de Claude, con nombre legible y sin rutas del PC (los demás grupos no se tocan).
    let claude: Vec<(usize, String)> = grupos
        .iter()
        .enumerate()
        .filter_map(|(i, g)| {
            let nombre = g["grupo"].as_str().unwrap_or("");
            (!matches!(nombre, "Global" | "Carpeta del proyecto")).then(|| (i, slug_de(nombre).to_string()))
        })
        .collect();
    let slugs: Vec<String> = claude.iter().map(|(_, s)| s.clone()).collect();
    let nombres: HashMap<usize, String> = nombres_legibles(&slugs, &e.carpeta)
        .into_iter()
        .zip(&claude)
        .map(|(nombre, (i, _))| (*i, nombre))
        .collect();
    for (i, grupo) in grupos.iter().enumerate() {
        let nombre_grupo = grupo["grupo"].as_str().unwrap_or("");
        let (mut ambito, clase) = grupo_ambito(nombre_grupo);
        if clase == "memoria"
            && let Some(nombre) = nombres.get(&i).filter(|n| !n.is_empty()) {
                ambito = format!("Claude: {nombre}");
            }
        for archivo in grupo["archivos"].as_array().into_iter().flatten() {
            let ruta = archivo["ruta"].as_str().unwrap_or("");
            if ruta.is_empty() {
                continue;
            }
            let p = Path::new(ruta);
            if prohibido(p) {
                continue;
            }
            if let Some(texto) = crate::memclaude::leer(p, &e.home, &e.carpeta, &e.orq) {
                out.push(item(ambito.clone(), clase, ruta.to_string(), &texto, String::new()));
            }
        }
    }

    // 2) Hechos vigentes (los caducados no se inyectan ni se dibujan), globales primero como en el panel.
    let globales = e.globales.iter().map(|h| ("Global", h));
    for (ambito, h) in globales.chain(e.proyecto.iter().map(|h| ("Proyecto", h))).filter(|(_, h)| !h.caducado) {
        let cuando = if h.cuando.is_empty() { h.fecha.clone() } else { h.cuando.clone() };
        out.push(Item { cuando, ..item(ambito.to_string(), "hecho", String::new(), &h.texto, h.sesion.clone()) });
    }

    // 3) Tareas: cada archivo se abre con la misma función segura que usa la API (`memclaude::leer`).
    for tarea in e.tareas.as_array().into_iter().flatten() {
        for archivo in tarea["archivos"].as_array().into_iter().flatten() {
            let ruta = archivo["ruta"].as_str().unwrap_or("");
            if ruta.is_empty() {
                continue;
            }
            let p = Path::new(ruta);
            if prohibido(p) {
                continue;
            }
            if let Some(texto) = crate::memclaude::leer(p, &e.home, &e.carpeta, &e.orq) {
                out.push(item("Sesión".to_string(), "tarea", ruta.to_string(), &texto, String::new()));
            }
        }
    }

    out
}

fn plural(clase: &str) -> &'static str {
    match clase {
        "hecho" => "Hechos",
        "tarea" => "Tareas",
        "memoria" => "Memorias",
        _ => "Instrucciones",
    }
}

fn nombre_de(ruta: &str) -> String {
    Path::new(ruta).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "nota.md".to_string())
}

fn mtime_ns(ruta: &str) -> i64 {
    let Ok(meta) = std::fs::metadata(ruta) else { return 0 };
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX))
}

/// Convierte los `Item` en notas con la misma forma que las de la bóveda, en el mismo orden.
pub fn como_notas(items: &[Item]) -> Vec<Archivo> {
    items
        .iter()
        .enumerate()
        .map(|(i, it)| {
            let nombre = if it.clase == "hecho" { format!("hecho-{i}.md") } else { nombre_de(&it.ruta) };
            let p = crate::constelacion::parsear(&it.texto, &nombre);
            // Un hecho no tiene archivo: su «título» es el principio de su texto.
            let titulo = if it.clase == "hecho" { it.texto.chars().take(60).collect() } else { p.titulo };
            Archivo {
                ruta: it.ruta.clone(),
                raiz: String::new(),
                proyecto: it.ambito.clone(),
                carpeta: format!("{}/{}", it.ambito, plural(it.clase)),
                nombre,
                mtime_ns: if it.ruta.is_empty() { 0 } else { mtime_ns(&it.ruta) },
                size: i64::try_from(it.texto.len()).unwrap_or(i64::MAX),
                palabras: p.palabras,
                titulo,
                extracto: p.extracto,
                wikilinks: p.wikilinks,
                tags: p.tags,
                vendored: false,
                aliases: p.aliases,
                relacionados: p.relacionados,
                huella: p.huella,
            }
        })
        .collect()
}

/// Silueta más compacta que la del cerebro de Archivos.
pub const COMPACTO: f64 = 0.72;

/// El JSON para la UI: el mismo diseño cerebral que Archivos, encogido, más lo propio de la memoria. `conversaciones`:
/// `(sesión, id)` de la más antigua a la más reciente.
pub fn armar(items: &[Item], conversaciones: &[(String, String)], raiz: &str) -> Value {
    let notas = como_notas(items);
    let todos: Vec<usize> = (0..notas.len()).collect();
    let d = crate::constelacion_layout::disponer_de(&notas, &todos, &[]);
    let mut v = crate::constelacion_layout::a_json(&d, &notas, raiz);
    let escalar = |x: &mut Value| *x = json!(x.as_f64().unwrap_or(0.0) * COMPACTO);
    for n in v["nodos"].as_array_mut().into_iter().flatten() {
        n.as_array_mut().into_iter().flatten().take(3).for_each(escalar);
    }
    v["piel"].as_array_mut().into_iter().flatten().for_each(escalar);
    escalar(&mut v["paso"]);
    for (a, &i) in v["archivos"].as_array_mut().into_iter().flatten().zip(&d.archivos) {
        let it = &items[i];
        a["abs"] = json!(it.ruta);
        a["menciona"] = json!(it.menciona);
        if it.clase == "hecho" {
            a["texto"] = json!(it.texto);
            a["cuando"] = json!(it.cuando); // la UI saca de aquí la fecha (hora local): un hecho no tiene mtime
        }
        if let Some((_, id)) = conversaciones.iter().rev().find(|(s, _)| !it.sesion.is_empty() && *s == it.sesion) {
            a["conversacion"] = json!(id);
        }
    }
    v["raiz"] = json!(raiz);
    v["total"] = json!(d.archivos.len());
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memoria::Hecho;

    /// Carpeta temporal única por test, vacía al empezar.
    fn temporal(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lince-constelacion-memoria-{nombre}-{}", crate::memoria::unix_secs()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("crear carpeta temporal");
        dir
    }

    fn hecho(texto: &str, caducado: bool) -> Hecho {
        Hecho { fecha: "2026-12-01".into(), texto: texto.into(), sesion: "s1".into(), caducado, ..Hecho::default() }
    }

    /// Home falso con global, instrucciones de la carpeta, memoria del proyecto y archivos prohibidos.
    fn escenario(nombre: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
        let raiz = temporal(nombre);
        let home = raiz.join("home");
        let carpeta = raiz.join("proyecto");
        let orq = raiz.join("orq");
        std::fs::create_dir_all(home.join(".claude")).unwrap();
        std::fs::create_dir_all(&carpeta).unwrap();
        std::fs::create_dir_all(orq.join("memoria").join("tareas").join("t1")).unwrap();

        let slug = crate::memclaude::slug_proyecto(&carpeta);
        let memoria = home.join(".claude").join("projects").join(&slug).join("memory");
        std::fs::create_dir_all(&memoria).unwrap();

        std::fs::write(home.join(".claude").join("CLAUDE.md"), "# Global\nver src/app.rs\n").unwrap();
        std::fs::write(home.join(".claude").join(".credentials.json"), "PROHIBIDO_CREDENCIALES").unwrap();
        std::fs::write(home.join(".claude").join("settings.json"), "PROHIBIDO_SETTINGS").unwrap();
        std::fs::write(carpeta.join("AGENTS.md"), "# Reglas\nusa axum\n").unwrap();
        std::fs::write(
            memoria.join("MEMORY.md"),
            "# Índice\n- [nota](nota.md)\nclave nvapi-ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789abcdefghijkl\n",
        )
        .unwrap();
        std::fs::write(memoria.join("nota.md"), "# Nota\nalgo sobre lib.rs y otra cosa.md\n").unwrap();
        // Prohibidos dentro de la carpeta de memoria: no deben colarse.
        std::fs::write(memoria.join(".credentials.json"), "PROHIBIDO_MEMORIA").unwrap();
        std::fs::write(memoria.join("settings.json"), "PROHIBIDO_MEMORIA_SETTINGS").unwrap();
        std::fs::write(orq.join("memoria").join("tareas").join("t1").join("a.md"), "# Tarea\nrevisa web/app.js\n").unwrap();
        (home, carpeta, orq, memoria)
    }

    #[test]
    fn el_nombre_del_proyecto_es_legible_y_sin_ruta() {
        let conocida = Path::new(r"C:\Users\Nombre\Desktop\mi-proyecto");
        let slug = crate::memclaude::slug_proyecto(conocida);
        // La carpeta de trabajo conocida se usa tal cual (conserva los guiones del nombre real).
        assert_eq!(nombre_slug(&slug, conocida), ("mi-proyecto".to_string(), "Desktop".to_string()));
        // Un slug ajeno no se puede invertir: se usa su último tramo.
        assert_eq!(nombre_slug("C--Users-Nombre-Desktop-otro", Path::new(r"C:\x\y")), ("otro".to_string(), "Desktop".to_string()));
        // Dos proyectos con el mismo último tramo se distinguen con la carpeta padre.
        let slugs = vec!["C--Users-Nombre-Desktop-proyecto".to_string(), "D--Respaldos-proyecto".to_string()];
        assert_eq!(nombres_legibles(&slugs, Path::new(r"C:\x\y")), vec!["Desktop/proyecto".to_string(), "Respaldos/proyecto".to_string()]);
    }

    #[test]
    fn la_memoria_ajena_no_muestra_la_ruta_del_pc() {
        let (home, carpeta, orq, _) = escenario("nombre-ajeno");
        let ajeno = home.join(".claude").join("projects").join("C--Users-Nombre-Desktop-otro").join("memory");
        std::fs::create_dir_all(&ajeno).unwrap();
        std::fs::write(ajeno.join("MEMORY.md"), "# Otro\n").unwrap();
        let items = recolectar(&Entrada { home, carpeta, orq, ..Default::default() });
        let otro = items.iter().find(|i| i.texto.contains("Otro")).expect("se lee la memoria ajena");
        assert_eq!(otro.ambito, "Claude: otro");
        assert!(!otro.ambito.contains("C--") && !otro.ambito.contains("Users") && !otro.ambito.contains("Desktop"));
    }

    #[test]
    fn recolecta_lo_correcto_y_nada_prohibido() {
        let (home, carpeta, orq, _memoria) = escenario("recolecta");
        let tareas = json!([{ "id": "t1", "archivos": [{ "nombre": "a.md", "ruta": orq.join("memoria").join("tareas").join("t1").join("a.md").to_string_lossy() }] }]);
        let e = Entrada {
            home,
            carpeta,
            orq,
            proyecto: vec![hecho("usa axum", false), hecho("viejo caducado", true)],
            globales: vec![hecho("memoria global", false)],
            tareas,
        };
        let items = recolectar(&e);

        // Instrucciones y memorias de Claude.
        assert!(items.iter().any(|i| i.clase == "instrucciones" && i.ambito == "Global" && i.texto.contains("src/app.rs")));
        assert!(items.iter().any(|i| i.clase == "instrucciones" && i.ambito == "Proyecto" && i.texto.contains("axum")));
        assert!(items.iter().any(|i| i.clase == "memoria" && i.ambito.starts_with("Claude: ") && i.texto.contains("Índice")));
        assert!(items.iter().any(|i| i.clase == "memoria" && i.texto.contains("lib.rs")));

        // Hechos: el caducado se omite; globales y del proyecto quedan separados.
        assert!(items.iter().any(|i| i.clase == "hecho" && i.ambito == "Global" && i.texto == "memoria global"));
        assert!(items.iter().any(|i| i.clase == "hecho" && i.ambito == "Proyecto" && i.texto == "usa axum" && i.cuando == "2026-12-01"));
        assert!(!items.iter().any(|i| i.texto.contains("viejo caducado")));

        // Tareas.
        assert!(items.iter().any(|i| i.clase == "tarea" && i.ambito == "Sesión" && i.texto.contains("web/app.js")));

        // Nada prohibido.
        assert!(!items.iter().any(|i| i.texto.contains("PROHIBIDO_")));
        assert!(!items.iter().any(|i| i.ruta.contains(".credentials") || i.ruta.contains("settings.json")));

        // Menciones: rutas completas y destinos de enlaces Markdown, sin repetidos.
        let global = items.iter().find(|i| i.clase == "instrucciones" && i.texto.contains("src/app.rs")).unwrap();
        assert!(global.menciona.contains(&"src/app.rs".to_string()));
        let indice = items.iter().find(|i| i.clase == "memoria" && i.texto.contains("Índice")).unwrap();
        assert!(indice.menciona.contains(&"nota.md".to_string()));
        assert!(!indice.menciona.iter().any(|m| m.contains("](")), "no se cuela la sintaxis del enlace");
    }

    #[test]
    fn redacta_llaves() {
        let (home, carpeta, orq, _) = escenario("redacta");
        let items = recolectar(&Entrada { home, carpeta, orq, ..Default::default() });
        assert!(items.iter().any(|i| i.texto.contains("nvapi-[SECRETO-OCULTO]")), "la llave se redacta conservando el prefijo");
        assert!(!items.iter().any(|i| i.texto.contains("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789")));
    }

    #[test]
    fn prohibido_cubre_llaves_y_secretos_sin_distinguir_mayusculas() {
        for nombre in [
            ".env", ".env.local", "CLAVE.PEM", "server.Key", "ID_RSA", "id_rsa.pub", "ID_Ed25519", "id_ed25519.pub",
            ".netrc", ".NPMRC", ".pypirc", "secrets.yaml", "SECRETS", "algo.kdbx", "KDBX.KDBX",
        ] {
            assert!(prohibido(Path::new(&format!("C:\\x\\{nombre}"))), "{nombre} debería estar prohibido");
        }
        for nombre in ["environment.md", "notas.md", "settings.md", "mis-tokens.md","keychain.md", "secreto.md", "entorno.md"] {
            assert!(!prohibido(Path::new(&format!("C:\\x\\{nombre}"))), "{nombre} no debería estar prohibido");
        }
    }

    #[test]
    fn como_notas_y_layout_resuelven_el_enlace() {
        let (home, carpeta, orq, _) = escenario("layout");
        let items = recolectar(&Entrada { home, carpeta, orq, ..Default::default() });
        let notas = como_notas(&items);

        // Mismo orden y ámbitos.
        assert_eq!(notas.len(), items.len());
        for (n, it) in notas.iter().zip(&items) {
            assert_eq!(n.proyecto, it.ambito);
            assert_eq!(n.ruta, it.ruta);
            assert!(n.carpeta.contains(plural(it.clase)));
        }
        // Las notas con archivo tienen fecha; los hechos, 0.
        assert!(notas.iter().filter(|n| !n.ruta.is_empty()).all(|n| n.mtime_ns > 0));

        let incluidos: Vec<usize> = (0..notas.len()).collect();
        let d = crate::constelacion_layout::disponer_de(&notas, &incluidos, &[]);
        assert!(!d.enlaces.is_empty(), "el enlace MEMORY.md -> nota debe resolverse");

        let j = armar(&items, &[("s1".into(), "vieja".into()), ("s1".into(), "nueva".into())], "C:\\p");
        assert!(!j["enlaces"].as_array().map(Vec::is_empty).unwrap_or(true));
    }

    #[test]
    fn armar_pone_texto_y_conversacion_al_hecho_y_abs_a_la_nota() {
        let nota = Item { ambito: "Global".into(), clase: "instrucciones", ruta: r"C:\h\CLAUDE.md".into(), texto: "# G".into(), ..Default::default() };
        let h = item("Proyecto".into(), "hecho", String::new(), "usa axum en src/app.rs", "s1".into());
        let j = armar(&[nota, h], &[("s1".into(), "vieja".into()), ("s1".into(), "nueva".into())], "C:\\p");
        let archivos = j["archivos"].as_array().unwrap();
        let hecho = archivos.iter().find(|a| a["texto"].is_string()).unwrap();
        assert_eq!((hecho["abs"].as_str(), hecho["conversacion"].as_str(), hecho["menciona"][0].as_str()), (Some(""), Some("nueva"), Some("src/app.rs")));
        let nota = archivos.iter().find(|a| a["texto"].is_null()).unwrap();
        assert_eq!(nota["abs"], r"C:\h\CLAUDE.md");
        assert!(nota["conversacion"].is_null());
    }
}
