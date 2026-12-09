//! Detección de agentes instalados (Claude y Antigravity/Agy) para importarlos a Lince.
//!
//! No ejecuta nada ni toca el HOME real: todo se deduce de archivos que recibe por parámetro.

use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Tope de tamaño para leer agentes y configuraciones.
const MAXIMO: u64 = 200 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Origen {
    Claude,
    Agy,
}

#[derive(Debug, Clone, Serialize)]
pub struct Definicion {
    pub nombre: String,
    pub descripcion: String,
    pub modelo: String,
    pub herramientas: Vec<String>,
    pub ruta: PathBuf,
    pub origen: Origen,
}

#[derive(Debug, Clone, Serialize)]
pub struct Importable {
    pub nombre: String,
    pub descripcion: String,
    pub claude: bool,
    pub agy: bool,
    pub subagentes: Vec<Definicion>,
    pub mcp: Vec<String>,
    pub skills: Vec<String>,
    pub mcp_config: Option<PathBuf>,
    pub director: Definicion,
}

/// Solo letras, números, `_` y `-`: el nombre acaba siendo ruta y clave.
fn nombre_valido(n: &str) -> bool {
    !n.is_empty() && n.len() <= 128 && n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

/// Quita espacios y comillas de un valor escalar.
fn limpiar(v: &str) -> String {
    let v = v.trim();
    let v = if v.len() >= 2 && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\''))) {
        &v[1..v.len() - 1]
    } else {
        v
    };
    v.trim().to_string()
}

/// Cabecera YAML simple entre `---` y el cuerpo que sigue.
///
/// Acepta `clave: valor`, valores entre comillas, listas `tools: A, B` o en
/// líneas `- A`, y bloques `|` / `>`. Las claves salen en minúsculas.
pub fn frontmatter(texto: &str) -> (BTreeMap<String, String>, &str) {
    let limpio = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let resto = match limpio.strip_prefix("---\r\n").or_else(|| limpio.strip_prefix("---\n")) {
        Some(r) => r,
        None => return (BTreeMap::new(), texto),
    };
    let mut pos = 0usize;
    let mut cierre = None;
    for linea in resto.split_inclusive('\n') {
        if linea.trim_end() == "---" || linea.trim_end() == "..." {
            cierre = Some((pos, pos + linea.len()));
            break;
        }
        pos += linea.len();
        if pos > 65_536 {
            break;
        }
    }
    let Some((fin, total)) = cierre else { return (BTreeMap::new(), texto) };

    let mut mapa: BTreeMap<String, String> = BTreeMap::new();
    let mut lista: Option<String> = None;
    let mut bloque: Option<(String, bool)> = None;
    for linea in resto[..fin].lines() {
        let sin = linea.trim_end();
        let recortada = sin.trim_start();
        if recortada.is_empty() || recortada.starts_with('#') {
            continue;
        }
        let sangrada = recortada.len() != sin.len();
        if let Some((clave, plegado)) = bloque.clone() {
            if sangrada {
                let trozo = recortada.trim();
                let actual = mapa.entry(clave).or_default();
                if !actual.is_empty() {
                    actual.push_str(if plegado { " " } else { "\n" });
                }
                actual.push_str(trozo);
                continue;
            }
            bloque = None;
        }
        if let Some(item) = recortada.strip_prefix("- ") {
            if let Some(clave) = &lista {
                let valor = limpiar(item);
                if !valor.is_empty() {
                    let actual = mapa.entry(clave.clone()).or_default();
                    if !actual.is_empty() {
                        actual.push_str(", ");
                    }
                    actual.push_str(&valor);
                }
            }
            continue;
        }
        let Some((k, v)) = recortada.split_once(':') else { continue };
        let clave = k.trim().to_lowercase();
        if clave.is_empty() {
            continue;
        }
        let valor = limpiar(v);
        lista = None;
        if valor == "|" || valor == ">" {
            mapa.insert(clave.clone(), String::new());
            bloque = Some((clave, valor == ">"));
            continue;
        }
        let entre_corchetes = valor.strip_prefix('[').and_then(|x| x.strip_suffix(']')).map(str::to_string);
        let valor = match entre_corchetes {
            Some(x) => limpiar(&x),
            None => valor,
        };
        if valor.is_empty() {
            lista = Some(clave.clone());
        }
        mapa.insert(clave, valor);
    }
    (mapa, &resto[total..])
}

/// Nombres de servidor de `{mcpServers: {nombre: {...}}}`.
///
/// Los valores se deserializan como `IgnoredAny`: `env`, `args` y tokens nunca
/// se materializan en memoria de Lince.
pub fn mcp_de(archivo: &Path) -> Vec<String> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Config {
        #[serde(default)]
        mcp_servers: BTreeMap<String, serde::de::IgnoredAny>,
    }
    let Ok(tam) = std::fs::metadata(archivo).map(|m| m.len()) else { return Vec::new() };
    if tam > MAXIMO {
        return Vec::new();
    }
    let Ok(txt) = std::fs::read_to_string(archivo) else { return Vec::new() };
    let Ok(cfg) = serde_json::from_str::<Config>(&txt) else { return Vec::new() };
    cfg.mcp_servers.into_keys().collect()
}

fn leer_definicion(ruta: &Path, nombre: &str, origen: Origen) -> Option<Definicion> {
    if std::fs::metadata(ruta).ok()?.len() > MAXIMO {
        return None;
    }
    let texto = std::fs::read_to_string(ruta).ok()?;
    let (cab, _) = frontmatter(&texto);
    let campo = |claves: &[&str]| claves.iter().find_map(|c| cab.get(*c)).cloned().unwrap_or_default();
    let herramientas = campo(&["tools", "herramientas"])
        .split(|c: char| c == ',' || c.is_whitespace())
        .map(|h| h.trim().trim_matches(['[', ']', '"', '\'']))
        .filter(|h| !h.is_empty())
        .map(str::to_string)
        .collect();
    Some(Definicion {
        nombre: nombre.to_string(),
        descripcion: campo(&["description", "descripcion", "desc"]),
        modelo: campo(&["model", "modelo", "model_name"]),
        herramientas,
        ruta: ruta.to_path_buf(),
        origen,
    })
}

fn agentes_en(dir: &Path, origen: Origen) -> Vec<Definicion> {
    let mut salida: Vec<Definicion> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let ruta = e.path();
            if !ruta.is_file() || ruta.extension().and_then(|x| x.to_str()) != Some("md") {
                return None;
            }
            let nombre = ruta.file_stem().and_then(|x| x.to_str())?;
            if !nombre_valido(nombre) {
                return None;
            }
            leer_definicion(&ruta, nombre, origen)
        })
        .collect();
    salida.sort_by(|a, b| a.nombre.cmp(&b.nombre));
    salida
}

fn skills_en(dir: &Path) -> Vec<String> {
    let mut salida: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| nombre_valido(n))
        .collect();
    salida.sort();
    salida.dedup();
    salida
}

/// Una entrada por plugin de Agy, fusionada con Claude por nombre, más los
/// agentes de Claude que no pertenecen a ningún plugin. Plugins primero.
pub fn detectar(home: &Path) -> Vec<Importable> {
    let mut claude: BTreeMap<String, Definicion> = agentes_en(&home.join(".claude").join("agents"), Origen::Claude)
        .into_iter()
        .map(|d| (d.nombre.clone(), d))
        .collect();

    let base = home.join(".gemini").join("config").join("plugins");
    let mut plugins: Vec<(String, PathBuf)> = std::fs::read_dir(&base)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let nombre = e.file_name().to_str()?.to_string();
            nombre_valido(&nombre).then(|| (nombre, e.path()))
        })
        .collect();
    plugins.sort();

    let mut salida: Vec<Importable> = Vec::new();
    for (nombre, dir) in plugins {
        let mut agentes = agentes_en(&dir.join("agents"), Origen::Agy);
        if agentes.is_empty() {
            continue;
        }
        let indice = agentes.iter().position(|d| d.nombre == nombre).unwrap_or(0);
        let mut director = agentes.remove(indice);
        let claude_director = match claude.remove(&nombre) {
            Some(d) => {
                director = d;
                true
            }
            None => false,
        };
        let subagentes: Vec<Definicion> = agentes
            .into_iter()
            .map(|d| claude.remove(&d.nombre).unwrap_or(d))
            .collect();
        let archivo_mcp = dir.join("mcp_config.json");
        let (mcp, mcp_config) = if archivo_mcp.is_file() {
            (mcp_de(&archivo_mcp), Some(archivo_mcp))
        } else {
            (Vec::new(), None)
        };
        salida.push(Importable {
            nombre: nombre.clone(),
            descripcion: director.descripcion.clone(),
            claude: claude_director,
            agy: true,
            subagentes,
            mcp,
            skills: skills_en(&dir.join("skills")),
            mcp_config,
            director,
        });
    }

    for (_, d) in claude {
        salida.push(Importable {
            nombre: d.nombre.clone(),
            descripcion: d.descripcion.clone(),
            claude: true,
            agy: false,
            subagentes: Vec::new(),
            mcp: Vec::new(),
            skills: Vec::new(),
            mcp_config: None,
            director: d,
        });
    }

    salida.sort_by(|a, b| {
        b.agy
            .cmp(&a.agy)
            .then_with(|| a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase()))
            .then_with(|| a.nombre.cmp(&b.nombre))
    });
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn temporal(etiqueta: &str) -> PathBuf {
        let nano = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let raiz = std::env::temp_dir().join(format!("lince-importar-{etiqueta}-{}-{nano}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        std::fs::create_dir_all(&raiz).expect("carpeta temporal");
        raiz
    }

    fn escribir(ruta: &Path, texto: &str) {
        if let Some(padre) = ruta.parent() {
            std::fs::create_dir_all(padre).expect("carpeta padre");
        }
        std::fs::write(ruta, texto).expect("escribir archivo de prueba");
    }

    fn nombres(d: &[Definicion]) -> Vec<String> {
        d.iter().map(|x| x.nombre.clone()).collect()
    }

    #[test]
    fn frontmatter_lee_cabecera_comillas_y_cuerpo() {
        let texto = "---\nname: beta\ndescription: \"Agente de prueba: hace cosas\"\nmodel: 'sonnet'\ntools: leer, escribir\n---\n# Cuerpo\nhola\n";
        let (cab, cuerpo) = frontmatter(texto);
        assert_eq!(cab.get("name").map(String::as_str), Some("beta"));
        assert_eq!(cab.get("description").map(String::as_str), Some("Agente de prueba: hace cosas"));
        assert_eq!(cab.get("model").map(String::as_str), Some("sonnet"));
        assert_eq!(cab.get("tools").map(String::as_str), Some("leer, escribir"));
        assert_eq!(cuerpo, "# Cuerpo\nhola\n");

        // Sin cabecera: todo es cuerpo y no hay claves.
        let (vacio, todo) = frontmatter("solo texto");
        assert!(vacio.is_empty());
        assert_eq!(todo, "solo texto");
    }

    #[test]
    fn frontmatter_acepta_listas_en_lineas_y_bloques() {
        let texto = "---\ntools:\n  - Buscar\n  - Leer\ndescription: >\n  linea uno\n  linea dos\n---\nfin";
        let (cab, cuerpo) = frontmatter(texto);
        assert_eq!(cab.get("tools").map(String::as_str), Some("Buscar, Leer"));
        assert_eq!(cab.get("description").map(String::as_str), Some("linea uno linea dos"));
        assert_eq!(cuerpo, "fin");
    }

    #[test]
    fn mcp_de_solo_devuelve_nombres_sin_tocar_env() {
        let raiz = temporal("mcp");
        let archivo = raiz.join("mcp_config.json");
        escribir(
            &archivo,
            r#"{"mcpServers":{"uno":{"command":"servidor","env":{"CLAVE_INVENTADA":"valor-secreto-123"},"args":["--token","abc"]},"dos":{"url":"https://ejemplo.invalido","env":{"OTRA":"no-debe-salir"}}}}"#,
        );
        let nombres = mcp_de(&archivo);
        assert_eq!(nombres, vec!["dos".to_string(), "uno".to_string()]);
        let volcado = format!("{nombres:?}");
        assert!(!volcado.contains("valor-secreto-123"), "no debe exponer env");
        assert!(!volcado.contains("no-debe-salir"), "no debe exponer env");
        assert!(!volcado.contains("--token"), "no debe exponer args");

        // Archivo inexistente o JSON roto: vacío, sin pánico.
        assert!(mcp_de(&raiz.join("no-existe.json")).is_empty());
        escribir(&raiz.join("roto.json"), "{no es json");
        assert!(mcp_de(&raiz.join("roto.json")).is_empty());
        let _ = std::fs::remove_dir_all(&raiz);
    }

    #[test]
    fn detectar_fusiona_plugin_con_claude_y_deja_sueltos() {
        let home = temporal("detectar");
        let claude_dir = home.join(".claude").join("agents");
        escribir(
            &claude_dir.join("beta.md"),
            "---\nname: beta\ndescription: Beta de Claude\nmodel: opus\ntools: Leer, Escribir\n---\ncuerpo\n",
        );
        escribir(&claude_dir.join("revisor.md"), "---\ndescription: Revisor de Claude\nmodel: sonnet\ntools:\n  - Leer\n---\n");
        escribir(&claude_dir.join("suelto.md"), "---\ndescription: Agente suelto\n---\n");
        escribir(&claude_dir.join("mal nombre.md"), "---\ndescription: no vale\n---\n");
        escribir(&claude_dir.join("grande.md"), &format!("---\ndescription: x\n---\n{}", "a".repeat(210 * 1024)));

        let plugin = home.join(".gemini").join("config").join("plugins").join("beta");
        escribir(&plugin.join("agents").join("beta.md"), "---\ndescription: Beta de Agy\nmodel: flash\n---\n");
        escribir(&plugin.join("agents").join("revisor.md"), "---\ndescription: Revisor de Agy\n---\n");
        escribir(&plugin.join("agents").join("studio.md"), "---\ndescription: Studio de Agy\n---\n");
        std::fs::create_dir_all(plugin.join("skills").join("repaso")).expect("skill");
        escribir(&plugin.join("skills").join("repaso").join("SKILL.md"), "# repaso\n");
        escribir(
            &plugin.join("mcp_config.json"),
            r#"{"mcpServers":{"local":{"command":"x","env":{"TOKEN":"inventado"}}}}"#,
        );

        let lista = detectar(&home);
        assert_eq!(lista.len(), 2, "un plugin y un agente suelto: {lista:?}");
        assert_eq!(lista[0].nombre, "beta");
        let beta = &lista[0];
        assert!(beta.agy && beta.claude);
        assert_eq!(beta.director.origen, Origen::Claude, "el director prefiere Claude");
        assert_eq!(beta.director.nombre, "beta");
        assert_eq!(beta.director.descripcion, "Beta de Claude");
        assert_eq!(beta.director.modelo, "opus");
        assert_eq!(beta.director.herramientas, vec!["Leer".to_string(), "Escribir".to_string()]);
        assert_eq!(nombres(&beta.subagentes), vec!["revisor".to_string(), "studio".to_string()]);
        assert_eq!(beta.subagentes[0].origen, Origen::Claude);
        assert_eq!(beta.subagentes[1].origen, Origen::Agy);
        assert_eq!(beta.mcp, vec!["local".to_string()]);
        assert_eq!(beta.skills, vec!["repaso".to_string()]);
        assert!(beta.mcp_config.as_ref().is_some_and(|p| p.ends_with("mcp_config.json")));

        assert_eq!(lista[1].nombre, "suelto");
        assert!(lista[1].claude && !lista[1].agy);
        assert!(lista[1].subagentes.is_empty());
        assert!(lista[1].mcp.is_empty());
        assert!(lista[1].skills.is_empty());
        assert!(lista[1].mcp_config.is_none());
        assert_eq!(lista[1].director.descripcion, "Agente suelto");

        let _ = std::fs::remove_dir_all(&home);
    }
}
