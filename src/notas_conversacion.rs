//! Notas de conversación en la bóveda: una nota Markdown por conversación, pensada para que un agente futuro
//! la lea. Si la conversación vuelve, se añade una sección al final en vez de duplicar la nota.
//! Todo lo escrito pasa por `secretos::redactar`; nunca se escribe fuera de la bóveda ni dentro de una exclusión.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

/// Lo que hay que dejar escrito de una conversación.
pub struct Datos {
    pub id: String,
    pub titulo: String,
    pub pestana: String,
    pub proyecto: String,
    /// `2026-12-07`
    pub fecha: String,
    /// `10:30`
    pub hora: String,
    pub agentes: Vec<String>,
    /// Rutas relativas con `/`.
    pub archivos: Vec<String>,
    pub resumen: String,
    pub hechos: Vec<String>,
    /// Destinos de `[[ ]]`.
    pub enlaces: Vec<String>,
}

/// Carpetas que nunca reciben notas (la memoria del propio Lince).
const PROHIBIDAS: [&str; 3] = ["memoria", "orquestador", ".git"];
/// Nombres de dispositivo reservados por Windows.
const RESERVADOS: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3",
    "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];
/// `FILE_ATTRIBUTE_REPARSE_POINT`: uniones y enlaces simbólicos en Windows.
const REPARSE: u32 = 0x400;

/// Escribe (o amplía) la nota de `d` dentro de `boveda\carpeta`. Devuelve la ruta de la nota.
pub fn escribir(boveda: &Path, carpeta: &str, excluidas: &[PathBuf], d: &Datos) -> Result<PathBuf, String> {
    let partes = partes(carpeta)?;
    let boveda_real = limpiar(&std::fs::canonicalize(boveda).map_err(|e| format!("bóveda inaccesible: {e}"))?);
    let excluidas: Vec<PathBuf> =
        excluidas.iter().map(|e| std::fs::canonicalize(e).map_or_else(|_| limpiar(e), |c| limpiar(&c))).collect();

    // Antes de crear nada: ningún componente ya existente puede ser unión o enlace.
    let mut ruta = boveda.to_path_buf();
    for p in &partes {
        ruta.push(p);
        if es_union(&ruta) {
            return Err(format!("la ruta pasa por una unión o enlace simbólico: {}", ruta.display()));
        }
    }
    // Y la carpeta no puede caer dentro de una exclusión (se comprueba también tras canonicalizar).
    let candidato = partes.iter().fold(boveda_real.clone(), |acc, p| acc.join(p));
    for e in &excluidas {
        if dentro(&candidato, e) {
            return Err(format!("la carpeta está excluida: {}", e.display()));
        }
    }

    std::fs::create_dir_all(&ruta).map_err(|e| format!("no se pudo crear la carpeta: {e}"))?;

    let destino =
        limpiar(&std::fs::canonicalize(&ruta).map_err(|e| format!("no se pudo canonicalizar la carpeta: {e}"))?);
    if !dentro(&destino, &boveda_real) || clave(&destino) == clave(&boveda_real) {
        return Err("la carpeta queda fuera de la bóveda".into());
    }
    if es_union(&destino) {
        return Err(format!("la carpeta es una unión o enlace simbólico: {}", destino.display()));
    }
    for e in &excluidas {
        if dentro(&destino, e) {
            return Err(format!("la carpeta está excluida: {}", e.display()));
        }
    }

    // ¿La conversación ya tiene nota? Se amplía esa, nunca otra.
    if let Some(nota) = con_misma_conversacion(&destino, &d.id) {
        let actual = std::fs::read_to_string(&nota).map_err(|e| format!("no se pudo leer la nota: {e}"))?;
        let mut texto = actual;
        if !texto.ends_with('\n') {
            texto.push('\n');
        }
        if !texto.ends_with("\n\n") {
            texto.push('\n');
        }
        texto.push_str(&agregado(d));
        std::fs::write(&nota, texto.as_bytes()).map_err(|e| format!("no se pudo ampliar la nota: {e}"))?;
        return Ok(nota);
    }

    let contenido = nota(d);
    let base = nombre_base(d);
    let mut ultimo = String::new();
    for n in 1..=999u32 {
        let archivo = if n == 1 { format!("{base}.md") } else { format!("{base} {n}.md") };
        let ruta_nota = destino.join(&archivo);
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&ruta_nota) {
            Ok(mut f) => match f.write_all(contenido.as_bytes()) {
                Ok(()) => return Ok(ruta_nota),
                Err(e) => {
                    drop(f);
                    let _ = std::fs::remove_file(&ruta_nota);
                    return Err(format!("no se pudo escribir la nota: {e}"));
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                ultimo = archivo;
                continue;
            }
            Err(e) => return Err(format!("no se pudo crear la nota: {e}")),
        }
    }
    Err(format!("demasiados nombres ocupados (último intento: {ultimo})"))
}

/// Componentes de una carpeta relativa válida dentro de la bóveda.
fn partes(carpeta: &str) -> Result<Vec<String>, String> {
    if carpeta.trim().is_empty() {
        return Err("la carpeta no puede estar vacía".into());
    }
    let mut partes = Vec::new();
    for c in Path::new(carpeta).components() {
        match c {
            Component::Normal(n) => {
                let s = n.to_string_lossy().into_owned();
                if PROHIBIDAS.contains(&s.to_lowercase().as_str()) {
                    return Err(format!("componente no permitido en la carpeta: {s}"));
                }
                partes.push(s);
            }
            _ => return Err("la carpeta debe ser relativa, sin `..` ni raíz".into()),
        }
    }
    if partes.is_empty() {
        return Err("la carpeta no puede estar vacía".into());
    }
    Ok(partes)
}

/// `true` si la ruta (o cualquier componente final) es un enlace simbólico o una unión.
fn es_union(p: &Path) -> bool {
    let Ok(m) = std::fs::symlink_metadata(p) else { return false };
    if m.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & REPARSE != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Quita el prefijo `\\?\` que deja `canonicalize` en Windows.
fn limpiar(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s).to_string())
}

/// Clave comparable de una ruta (separadores `\`, minúsculas, con separador final).
fn clave(p: &Path) -> String {
    let s = p.to_string_lossy();
    let mut k = s.strip_prefix(r"\\?\").unwrap_or(&s).replace('/', "\\");
    while k.ends_with('\\') {
        k.pop();
    }
    let mut k = k.to_lowercase();
    k.push('\\');
    k
}

/// `true` si `ruta` es `base` o queda dentro de ella.
fn dentro(ruta: &Path, base: &Path) -> bool {
    let (r, b) = (clave(ruta), clave(base));
    r == b || r.starts_with(&b)
}

/// Texto entre comillas dobles, escapado para YAML.
fn yaml_valor(v: &str) -> String {
    let mut out = String::with_capacity(v.len() + 2);
    out.push('"');
    for c in v.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let n = c as u32;
                if n <= 0xFFFF {
                    out.push_str(&format!("\\u{n:04X}"));
                } else {
                    out.push_str(&format!("\\U{n:08X}"));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn yaml_lista(s: &mut String, clave: &str, valores: &[String]) {
    if valores.iter().all(|v| v.trim().is_empty()) {
        s.push_str(&format!("{clave}: []\n"));
        return;
    }
    s.push_str(&format!("{clave}:\n"));
    for v in valores.iter().filter(|v| !v.trim().is_empty()) {
        s.push_str("  - ");
        s.push_str(&yaml_valor(v.trim()));
        s.push('\n');
    }
}

/// Una nota completa, con su frontmatter.
fn nota(d: &Datos) -> String {
    let mut s = String::new();
    s.push_str("---\n");
    s.push_str(&format!("lince: {}\n", yaml_valor("conversacion")));
    s.push_str(&format!("conversacion: {}\n", yaml_valor(&d.id)));
    s.push_str(&format!("fecha: {}\n", yaml_valor(&d.fecha)));
    s.push_str(&format!("hora: {}\n", yaml_valor(&d.hora)));
    s.push_str(&format!("pestana: {}\n", yaml_valor(&d.pestana)));
    s.push_str(&format!("proyecto: {}\n", yaml_valor(&d.proyecto)));
    yaml_lista(&mut s, "agentes", &d.agentes);
    yaml_lista(&mut s, "archivos", &d.archivos);
    s.push_str("---\n\n");

    let titulo = una_linea(d.titulo.trim());
    let titulo = if titulo.is_empty() { "Conversación" } else { titulo.as_str() };
    s.push_str(&format!("# {titulo}\n\n"));
    s.push_str("> Para un agente futuro: resumen de una conversación de Lince; verifica antes de fiarte.\n\n");
    s.push_str(&secciones(d, "##"));
    crate::secretos::redactar(&s).into_owned()
}

/// Sección que se añade cuando la conversación vuelve.
fn agregado(d: &Datos) -> String {
    let s = format!("## {} {}\n\n{}", una_linea(d.fecha.trim()), una_linea(d.hora.trim()), secciones(d, "###"));
    crate::secretos::redactar(&s).into_owned()
}

/// Resumen, hechos, archivos y enlaces; las secciones vacías no se escriben.
fn secciones(d: &Datos, nivel: &str) -> String {
    let mut s = String::new();
    let resumen = una_linea(d.resumen.trim());
    if !resumen.is_empty() {
        s.push_str(&format!("{nivel} Resumen\n\n{resumen}\n\n"));
    }

    let hechos: Vec<String> =
        d.hechos.iter().map(|h| una_linea(h.trim())).filter(|h| !h.is_empty()).collect();
    if !hechos.is_empty() {
        s.push_str(&format!("{nivel} Decisiones y hechos\n\n"));
        for h in &hechos {
            s.push_str(&format!("- {h}\n"));
        }
        s.push('\n');
    }

    let archivos: Vec<String> = d
        .archivos
        .iter()
        .map(|a| una_linea(a.trim()).replace('\\', "/"))
        .filter(|a| !a.is_empty())
        .collect();
    if !archivos.is_empty() {
        s.push_str(&format!("{nivel} Archivos tocados\n\n"));
        for a in &archivos {
            s.push_str(&format!("- {a}\n"));
        }
        s.push('\n');
    }

    let enlaces: Vec<String> = d
        .enlaces
        .iter()
        .map(|e| una_linea(e.trim()).replace("[[", "").replace("]]", ""))
        .filter(|e| !e.is_empty())
        .collect();
    if !enlaces.is_empty() {
        s.push_str(&format!("{nivel} Enlaces\n\n"));
        for e in &enlaces {
            s.push_str(&format!("- [[{e}]]\n"));
        }
        s.push('\n');
    }
    s
}

fn una_linea(s: &str) -> String {
    s.replace(['\r', '\n'], " ").trim().to_string()
}

/// `<fecha> <titulo-seguro> (<8 del id>)`, sin extensión.
fn nombre_base(d: &Datos) -> String {
    let fecha = seguro(&una_linea(&d.fecha));
    let fecha = if fecha.is_empty() { "sin-fecha".to_string() } else { fecha };
    let titulo = titulo_seguro(&crate::secretos::redactar(&d.titulo));
    let id = id_corto(&d.id);
    format!("{fecha} {titulo} ({id})")
}

fn titulo_seguro(s: &str) -> String {
    let mut t: String = seguro(s).chars().take(60).collect();
    while t.ends_with('.') || t.ends_with(' ') {
        t.pop();
    }
    if t.is_empty() {
        t = "conversacion".into();
    }
    if reservado(&t) {
        t.push('_');
    }
    t
}

/// Sin caracteres prohibidos en Windows, sin espacios repetidos ni punto/espacio final.
fn seguro(s: &str) -> String {
    let mut out = String::new();
    let mut espacio = false;
    for c in s.chars() {
        if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            if !espacio {
                out.push(' ');
                espacio = true;
            }
        } else if c == ' ' && espacio {
            // ya hay un espacio puesto por un carácter prohibido
        } else {
            out.push(c);
            espacio = c == ' ';
        }
    }
    let mut out = out.trim().to_string();
    while out.ends_with('.') || out.ends_with(' ') {
        out.pop();
    }
    out
}

fn reservado(n: &str) -> bool {
    let base = n.split('.').next().unwrap_or(n).trim().to_uppercase();
    RESERVADOS.contains(&base.as_str())
}

fn id_corto(id: &str) -> String {
    let s: String = id
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | ' '))
        .take(8)
        .collect();
    if s.is_empty() { "sin-id".into() } else { s }
}

/// La nota de esta carpeta cuyo frontmatter dice `lince: conversacion` y `conversacion: <id>`.
fn con_misma_conversacion(dir: &Path, id: &str) -> Option<PathBuf> {
    let mut entradas: Vec<PathBuf> =
        std::fs::read_dir(dir).ok()?.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entradas.sort();
    for p in entradas {
        if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("md")) {
            continue;
        }
        if es_union(&p) {
            continue;
        }
        let Ok(f) = std::fs::File::open(&p) else { continue };
        let mut buf = Vec::new();
        if f.take(16 * 1024).read_to_end(&mut buf).is_err() {
            continue;
        }
        let texto = String::from_utf8_lossy(&buf);
        if id_de_nota(&texto).as_deref() == Some(id) {
            return Some(p);
        }
    }
    None
}

/// El `conversacion` de una nota, solo si su frontmatter trae `lince: conversacion`.
fn id_de_nota(texto: &str) -> Option<String> {
    let t = texto.strip_prefix('\u{feff}').unwrap_or(texto);
    let mut lineas = t.lines();
    if lineas.next()?.trim() != "---" {
        return None;
    }
    let (mut lince, mut conversacion) = (None, None);
    for l in lineas {
        let l = l.trim();
        if l == "---" {
            break;
        }
        if l.starts_with('-') {
            continue;
        }
        let Some((k, v)) = l.split_once(':') else { continue };
        let v = descomillar(v.trim());
        match k.trim() {
            "lince" => lince = Some(v),
            "conversacion" => conversacion = Some(v),
            _ => {}
        }
    }
    match (lince.as_deref(), conversacion) {
        (Some("conversacion"), Some(id)) => Some(id),
        _ => None,
    }
}

/// Valor YAML entre comillas, con los escapes que escribe `yaml_valor`.
fn descomillar(v: &str) -> String {
    let v = v.trim();
    let Some(interior) = v.strip_prefix('"').and_then(|x| x.strip_suffix('"')) else {
        return v.to_string();
    };
    let mut out = String::new();
    let mut it = interior.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('u') => {
                let hex: String = it.by_ref().take(4).collect();
                if let Ok(n) = u32::from_str_radix(&hex, 16)
                    && let Some(c) = char::from_u32(n)
                {
                    out.push(c);
                }
            }
            Some(c) => out.push(c),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp(test: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let p = std::env::temp_dir().join(format!("lince-notas-{test}-{}-{nanos}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn datos(id: &str) -> Datos {
        Datos {
            id: id.into(),
            titulo: "Arreglar el botón de guardar".into(),
            pestana: "Lince".into(),
            proyecto: "orquestador".into(),
            fecha: "2026-12-07".into(),
            hora: "10:30".into(),
            agentes: vec!["Claude".into()],
            archivos: vec!["src/notas_conversacion.rs".into()],
            resumen: "Se arregló el guardado.".into(),
            hechos: vec!["El botón ya guarda.".into()],
            enlaces: vec!["Otra nota".into()],
        }
    }

    #[test]
    fn crea_una_nota_y_anade_las_visitas_siguientes() {
        let base = temp("crear");
        let boveda = base.join("boveda");
        std::fs::create_dir_all(&boveda).unwrap();

        let mut d = datos("conv-1234567890");
        let ruta = escribir(&boveda, "Lince/conversaciones", &[], &d).unwrap();
        assert!(ruta.exists());
        assert_eq!(
            ruta.file_name().unwrap().to_string_lossy(),
            "2026-12-07 Arreglar el botón de guardar (conv-123).md"
        );
        let t = std::fs::read_to_string(&ruta).unwrap();
        assert!(t.starts_with("---\n"), "{t}");
        assert!(t.contains("lince: \"conversacion\""));
        assert!(t.contains("conversacion: \"conv-1234567890\""));
        assert!(t.contains("fecha: \"2026-12-07\""));
        assert!(t.contains("agentes:\n  - \"Claude\""));
        assert!(t.contains("\n# Arreglar el botón de guardar\n"));
        assert!(t.contains("> Para un agente futuro"));
        assert!(t.contains("## Resumen"));
        assert!(t.contains("## Decisiones y hechos"));
        assert!(t.contains("## Archivos tocados"));
        assert!(t.contains("- src/notas_conversacion.rs"));
        assert!(t.contains("## Enlaces"));
        assert!(t.contains("- [[Otra nota]]"));

        d.fecha = "2026-12-08".into();
        d.hora = "09:00".into();
        d.resumen = "Segunda visita.".into();
        d.hechos = vec!["Se añadió la prueba.".into()];
        d.archivos = vec!["src/main.rs".into()];
        d.enlaces = vec!["Otra nota".into()];
        let ruta2 = escribir(&boveda, "Lince/conversaciones", &[], &d).unwrap();
        assert_eq!(ruta, ruta2);
        let t2 = std::fs::read_to_string(&ruta2).unwrap();
        assert_eq!(t2.matches("lince: \"conversacion\"").count(), 1);
        assert_eq!(t2.matches("---\n").count(), 2, "un solo frontmatter");
        assert!(t2.contains("## 2026-12-08 09:00"));
        assert!(t2.contains("### Resumen"));
        assert!(t2.contains("Segunda visita."));
        assert!(t2.contains("- [[Otra nota]]"));
        assert!(t2.contains("Se arregló el guardado."), "lo anterior se conserva");
        assert!(t2.contains("2026-12-07"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn no_toca_una_nota_del_usuario_que_ocupa_el_nombre() {
        let base = temp("usuario");
        let boveda = base.join("boveda");
        let carpeta = boveda.join("c");
        std::fs::create_dir_all(&carpeta).unwrap();
        let d = datos("conv-abcdefgh");
        let original = "---\nlince: \"nota\"\nconversacion: \"conv-abcdefgh\"\n---\n\n# Nota mía\n\nNo me toques.\n";
        let del_usuario = carpeta.join("2026-12-07 Arreglar el botón de guardar (conv-abc).md");
        std::fs::write(&del_usuario, original).unwrap();

        let ruta = escribir(&boveda, "c", &[], &d).unwrap();
        assert_ne!(ruta, del_usuario);
        assert_eq!(
            ruta.file_name().unwrap().to_string_lossy(),
            "2026-12-07 Arreglar el botón de guardar (conv-abc) 2.md"
        );
        assert_eq!(std::fs::read_to_string(&del_usuario).unwrap(), original);

        // Una nota con el mismo id pero sin la marca tampoco se amplía: se usa la que sí la tiene.
        let otra = carpeta.join("otra.md");
        std::fs::write(&otra, "---\nlince: nota\nconversacion: conv-abcdefgh\n---\n# Otra\n").unwrap();
        let ruta2 = escribir(&boveda, "c", &[], &d).unwrap();
        assert_eq!(ruta2, ruta);
        assert_eq!(
            std::fs::read_to_string(&otra).unwrap(),
            "---\nlince: nota\nconversacion: conv-abcdefgh\n---\n# Otra\n"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn rechaza_carpetas_invalidas_o_prohibidas() {
        let base = temp("invalidas");
        let boveda = base.join("boveda");
        std::fs::create_dir_all(&boveda).unwrap();
        let d = datos("conv-aaaaaaaa");
        let absoluta = boveda.join("dentro").to_string_lossy().into_owned();
        let casos = [
            "",
            "   ",
            "..",
            "../fuera",
            "a/../b",
            "memoria",
            "Memoria/x",
            "orquestador",
            ".git",
            ".git/objects",
            "/absoluta",
            absoluta.as_str(),
            r"C:\otra", // en Linux es un nombre corriente
        ];
        for c in casos.into_iter().take(if cfg!(windows) { 13 } else { 12 }) {
            assert!(escribir(&boveda, c, &[], &d).is_err(), "debería rechazar {c:?}");
        }
        assert!(!boveda.join("memoria").exists());
        assert!(!boveda.join("orquestador").exists());
        assert!(!boveda.join(".git").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn rechaza_una_carpeta_excluida() {
        let base = temp("excluida");
        let boveda = base.join("boveda");
        let privada = boveda.join("privada");
        std::fs::create_dir_all(&privada).unwrap();
        let d = datos("conv-eeeeeeee");

        assert!(escribir(&boveda, "privada", std::slice::from_ref(&privada), &d).is_err());
        assert!(std::fs::read_dir(&privada).unwrap().next().is_none());

        assert!(escribir(&boveda, "privada/sub", std::slice::from_ref(&privada), &d).is_err());
        assert!(!privada.join("sub").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(windows)]
    #[test]
    fn rechaza_una_union_hacia_fuera_y_no_escribe_nada_fuera() {
        use std::os::windows::process::CommandExt;

        let base = temp("union");
        let boveda = base.join("boveda");
        let fuera = base.join("fuera");
        std::fs::create_dir_all(&boveda).unwrap();
        std::fs::create_dir_all(&fuera).unwrap();

        let enlace = boveda.join("enlace");
        let mut c = std::process::Command::new("cmd");
        c.arg("/C").raw_arg(format!("mklink /J \"{}\" \"{}\"", enlace.display(), fuera.display()));
        let creada = c.output().is_ok_and(|s| s.status.success()) && enlace.exists();
        if !creada {
            // Algunas máquinas no dejan crear uniones sin privilegios: se omite la prueba.
            let _ = std::fs::remove_dir(&enlace);
            let _ = std::fs::remove_dir_all(&base);
            return;
        }

        let r = escribir(&boveda, "enlace", &[], &datos("conv-zzzzzzzz"));
        assert!(r.is_err(), "una unión hacia fuera debe rechazarse");
        assert!(std::fs::read_dir(&fuera).unwrap().next().is_none(), "no debe escribir fuera de la bóveda");

        let r2 = escribir(&boveda, "enlace/sub", &[], &datos("conv-zzzzzzzz"));
        assert!(r2.is_err());
        assert!(!fuera.join("sub").exists());

        // Solo se quita la unión (nunca `remove_dir_all` sobre ella: borraría el destino).
        let _ = std::fs::remove_dir(&enlace);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn redacta_las_llaves_antes_de_escribir() {
        let base = temp("redactar");
        let boveda = base.join("boveda");
        std::fs::create_dir_all(&boveda).unwrap();
        let llave = format!("nvapi-{}", "A".repeat(54));
        let mut d = datos("conv-rrrrrrrr");
        d.resumen = format!("La llave era {llave} y no debe quedar.");
        d.hechos = vec![format!("Usé {llave} para probar.")];
        d.archivos = vec![format!("notas/{llave}.txt")];
        d.titulo = format!("Prueba {llave}");

        let ruta = escribir(&boveda, "c", &[], &d).unwrap();
        let t = std::fs::read_to_string(&ruta).unwrap();
        assert!(!t.contains(&llave), "la llave no debe quedar escrita");
        assert!(t.contains("nvapi-[SECRETO-OCULTO]"));
        assert!(!ruta.file_name().unwrap().to_string_lossy().contains(&llave));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn limpia_el_nombre_y_omite_secciones_vacias() {
        let base = temp("nombre");
        let boveda = base.join("boveda");
        std::fs::create_dir_all(&boveda).unwrap();
        let mut d = datos("id-1234567890");
        d.titulo = "CON: ¿qué?".into();
        d.resumen.clear();
        d.hechos.clear();
        d.archivos.clear();
        d.enlaces.clear();
        let ruta = escribir(&boveda, "c", &[], &d).unwrap();
        assert_eq!(ruta.file_name().unwrap().to_string_lossy(), "2026-12-07 CON ¿qué (id-12345).md");
        let t = std::fs::read_to_string(&ruta).unwrap();
        assert!(t.contains("# CON: ¿qué?"));
        assert!(!t.contains("## Resumen"));
        assert!(!t.contains("## Decisiones y hechos"));
        assert!(!t.contains("## Archivos tocados"));
        assert!(!t.contains("## Enlaces"));

        let mut r = datos("id-zzzzzzzz");
        r.titulo = "NUL".into();
        let ruta2 = escribir(&boveda, "c", &[], &r).unwrap();
        assert_eq!(ruta2.file_name().unwrap().to_string_lossy(), "2026-12-07 NUL_ (id-zzzzz).md");
        let _ = std::fs::remove_dir_all(&base);
    }
}
