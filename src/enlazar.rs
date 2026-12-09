//! Enlazar (v20): la primera mención de una nota destino —su título o uno de sus alias— pasa a ser un `[[wikilink]]`.
//! Solo se toca esa aparición: BOM, finales de línea (CRLF/LF) y el final sin salto quedan byte a byte iguales.
//! Nunca se enlaza dentro de la cabecera YAML, del código (cercos o en línea), de un enlace que ya existe, de una URL,
//! de una etiqueta HTML ni en la línea del primer encabezado.
#![allow(dead_code)]

use crate::menciones::palabras;

/// La nota tal como queda tras enlazar su primera mención.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cambio {
    /// El texto completo, ya modificado.
    pub nuevo: String,
    /// Número de línea (desde 1) donde estaba la mención.
    pub linea: usize,
    /// La línea original, sin el salto.
    pub antes: String,
    /// Esa misma línea, con el enlace.
    pub despues: String,
}

type Zona = (usize, usize); // rango de bytes [inicio, fin) que no se toca

/// La primera mención de `nombres` (el primero es el título; el resto, alias) pasa a `[[enlace|texto]]`.
/// `None` si no aparece fuera de lo prohibido o si el destino ya está enlazado en la nota.
pub fn enlazar(texto: &str, nombres: &[String], enlace: &str) -> Option<Cambio> {
    let enlace = enlace.trim();
    if enlace.is_empty() {
        return None;
    }
    let claves: Vec<Vec<String>> = nombres.iter().map(|n| palabras(n)).filter(|p| !p.is_empty()).collect();
    if claves.is_empty() {
        return None;
    }
    if ya_enlazado(texto, enlace, nombres, &zonas_codigo(texto)) {
        return None;
    }
    let zonas = zonas(texto);
    let trozos = trozos(texto);

    // La aparición más temprana; a igual inicio, la mención más larga.
    let mut mejor: Option<(usize, usize)> = None;
    for i in 0..trozos.len() {
        for clave in &claves {
            let ultimo = i + clave.len();
            if ultimo > trozos.len() {
                continue;
            }
            if trozos[i..ultimo].iter().zip(clave).any(|(t, c)| t.clave != c.as_str()) {
                continue;
            }
            if (1..clave.len()).any(|k| !separador(&texto[trozos[i + k - 1].fin..trozos[i + k].ini])) {
                continue;
            }
            let (ini, fin) = (trozos[i].ini, trozos[ultimo - 1].fin);
            if zonas.iter().any(|&(a, b)| ini < b && a < fin) {
                continue;
            }
            if mejor.is_none_or(|(mi, mf)| ini < mi || (ini == mi && fin > mf)) {
                mejor = Some((ini, fin));
            }
        }
    }
    let (ini, fin) = mejor?;

    let original = &texto[ini..fin];
    let lineas = rangos_linea(texto);
    let fila = lineas.partition_point(|&(a, _, _)| a <= ini).saturating_sub(1);
    let (la, lb, _) = lineas[fila];
    let mut reemplazo = String::from("[[");
    if original == enlace {
        reemplazo.push_str(original);
    } else {
        reemplazo.push_str(enlace);
        // Dentro de una fila de tabla la barra del alias partiría la celda.
        reemplazo.push_str(if texto[la..lb].trim_start().starts_with('|') { "\\|" } else { "|" });
        reemplazo.push_str(original);
    }
    reemplazo.push_str("]]");

    let mut nuevo = String::with_capacity(texto.len() + reemplazo.len());
    nuevo.push_str(&texto[..ini]);
    nuevo.push_str(&reemplazo);
    nuevo.push_str(&texto[fin..]);
    Some(Cambio {
        nuevo,
        linea: texto[..ini].matches('\n').count() + 1,
        antes: texto[la..lb].to_string(),
        despues: format!("{}{}{}", &texto[la..ini], reemplazo, &texto[fin..lb]),
    })
}

// ---------- palabras ----------

/// Minúsculas y sin tildes, igual que en `menciones`: la ñ se conserva («año» no es «ano»).
fn plegar(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    match c.to_lowercase().next().unwrap_or(c) {
        'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        x => x,
    }
}

struct Trozo {
    ini: usize,
    fin: usize,
    clave: String,
}

/// Las palabras del texto como `menciones::palabras` (todo lo que no es alfanumérico separa), pero con sus posiciones.
fn trozos(texto: &str) -> Vec<Trozo> {
    let mut out = Vec::new();
    let mut ini: Option<usize> = None;
    let mut clave = String::new();
    for (i, c) in texto.char_indices() {
        if c.is_alphanumeric() {
            if ini.is_none() {
                ini = Some(i);
            }
            clave.push(plegar(c));
        } else if let Some(a) = ini.take() {
            out.push(Trozo { ini: a, fin: i, clave: std::mem::take(&mut clave) });
        }
    }
    if let Some(a) = ini {
        out.push(Trozo { ini: a, fin: texto.len(), clave });
    }
    out
}

/// Lo que puede haber entre las palabras de una mención: espacios o signos simples, nunca un salto ni algo que abra
/// otra estructura (corchetes, paréntesis, comillas invertidas, barras…).
fn separador(g: &str) -> bool {
    g.chars().all(|c| {
        !c.is_alphanumeric()
            && !matches!(c, '\n' | '\r' | '[' | ']' | '(' | ')' | '<' | '>' | '|' | '`' | '{' | '}' | '#' | '\\')
    })
}

// ---------- líneas ----------

/// `(inicio, fin sin el salto, fin con el salto)` de cada línea.
fn rangos_linea(t: &str) -> Vec<(usize, usize, usize)> {
    let mut v = Vec::new();
    let mut ini = 0;
    for (i, c) in t.char_indices() {
        if c == '\n' {
            let mut fin = i;
            if fin > ini && t.as_bytes()[fin - 1] == b'\r' {
                fin -= 1;
            }
            v.push((ini, fin, i + 1));
            ini = i + 1;
        }
    }
    v.push((ini, t.len(), t.len()));
    v
}

// ---------- zonas que no se tocan ----------

fn dentro(z: &[Zona], p: usize) -> bool {
    z.iter().any(|&(a, b)| p >= a && p < b)
}

/// La cabecera YAML: `---` en la primera línea hasta otra `---` o `...` (o el final).
fn yaml(t: &str, lineas: &[(usize, usize, usize)]) -> Option<Zona> {
    let &(a, b, _) = lineas.first()?;
    if t[a..b].trim_start_matches('\u{feff}').trim_end() != "---" {
        return None;
    }
    for &(a, b, fin) in lineas.iter().skip(1) {
        let l = t[a..b].trim_end();
        if l == "---" || l == "..." {
            return Some((0, fin));
        }
    }
    Some((0, t.len()))
}

/// Cercos de código (``` o ~~~ de tres o más) con su cierre, o hasta el final si no lo tienen.
fn cercos(t: &str, lineas: &[(usize, usize, usize)], z: &[Zona]) -> Vec<Zona> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lineas.len() {
        let (a, b, _) = lineas[i];
        if dentro(z, a) {
            i += 1;
            continue;
        }
        let Some((car, n)) = cerco(t[a..b].trim_start()) else {
            i += 1;
            continue;
        };
        let mut j = i + 1;
        let mut fin = t.len();
        let mut cerrada = false;
        while j < lineas.len() {
            let (a2, b2, fin2) = lineas[j];
            if cierra(t[a2..b2].trim_start(), car, n) {
                fin = fin2;
                cerrada = true;
                break;
            }
            j += 1;
        }
        out.push((a, fin));
        i = if cerrada { j + 1 } else { lineas.len() };
    }
    out
}

fn cerco(l: &str) -> Option<(char, usize)> {
    let car = l.chars().next()?;
    if car != '`' && car != '~' {
        return None;
    }
    let n = l.chars().take_while(|&c| c == car).count();
    (n >= 3).then_some((car, n))
}

fn cierra(l: &str, car: char, n: usize) -> bool {
    let k = l.chars().take_while(|&c| c == car).count();
    k >= n && l.chars().skip(k).all(|c| c == ' ' || c == '\t')
}

/// Código en línea: un tramo de comillas invertidas hasta otro del mismo largo.
fn codigo_en_linea(t: &str, z: &[Zona]) -> Vec<Zona> {
    let chars: Vec<(usize, char)> = t.char_indices().collect();
    let mut out = Vec::new();
    let mut k = 0;
    while k < chars.len() {
        let p = chars[k].0;
        if chars[k].1 != '`' || dentro(z, p) {
            k += 1;
            continue;
        }
        let n = chars[k..].iter().take_while(|x| x.1 == '`').count();
        if let Some(fin) = cierre_codigo(&chars, k + n, n, t.len(), z) {
            out.push((p, fin));
            k = indice_de(&chars, fin);
            continue;
        }
        k += n;
    }
    out
}

fn cierre_codigo(chars: &[(usize, char)], desde: usize, n: usize, largo: usize, z: &[Zona]) -> Option<usize> {
    let mut j = desde;
    while j < chars.len() {
        let (p, c) = chars[j];
        if dentro(z, p) {
            return None; // un cerco corta el código en línea
        }
        if c == '`' {
            let m = chars[j..].iter().take_while(|x| x.1 == '`').count();
            if m == n {
                return Some(chars.get(j + m).map_or(largo, |x| x.0));
            }
            j += m;
            continue;
        }
        if c == '\n' {
            // Un renglón en blanco corta el código en línea.
            let mut w = j + 1;
            let mut vacia = true;
            while w < chars.len() && chars[w].1 != '\n' {
                if !chars[w].1.is_whitespace() {
                    vacia = false;
                    break;
                }
                w += 1;
            }
            if vacia {
                return None;
            }
        }
        j += 1;
    }
    None
}

fn indice_de(chars: &[(usize, char)], pos: usize) -> usize {
    chars.partition_point(|&(p, _)| p < pos)
}

/// `[[wikilinks]]` y enlaces markdown `[texto](destino)`: no se toca ni el texto ni el destino.
fn enlaces(t: &str, z: &[Zona]) -> Vec<Zona> {
    let chars: Vec<(usize, char)> = t.char_indices().collect();
    let mut out = Vec::new();
    let mut k = 0;
    while k < chars.len() {
        let p = chars[k].0;
        if chars[k].1 != '[' || dentro(z, p) {
            k += 1;
            continue;
        }
        if chars.get(k + 1).is_some_and(|&(_, c)| c == '[') {
            if let Some(d) = t[p + 2..].find("]]") {
                let fin = p + 2 + d + 2;
                out.push((p, fin));
                k = indice_de(&chars, fin);
                continue;
            }
        } else if let Some(ci) = corchete_cierre(&chars, k) {
            let q = chars[ci].0;
            if t[q + 1..].starts_with('(')
                && let Some(pi) = parentesis_cierre(&chars, ci + 1)
            {
                let fin = chars[pi].0 + 1;
                out.push((p, fin));
                k = indice_de(&chars, fin);
                continue;
            }
        }
        k += 1;
    }
    out
}

fn corchete_cierre(chars: &[(usize, char)], desde: usize) -> Option<usize> {
    let mut nivel = 0i32;
    for (k, (_, c)) in chars.iter().enumerate().skip(desde) {
        match c {
            '[' => nivel += 1,
            ']' => {
                nivel -= 1;
                if nivel == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

fn parentesis_cierre(chars: &[(usize, char)], desde: usize) -> Option<usize> {
    let mut nivel = 0i32;
    for (k, (_, c)) in chars.iter().enumerate().skip(desde) {
        match c {
            '(' => nivel += 1,
            ')' => {
                nivel -= 1;
                if nivel == 0 {
                    return Some(k);
                }
            }
            _ => {}
        }
    }
    None
}

fn urls(t: &str, z: &[Zona]) -> Vec<Zona> {
    let chars: Vec<(usize, char)> = t.char_indices().collect();
    let mut out = Vec::new();
    let mut k = 0;
    while k < chars.len() {
        let p = chars[k].0;
        if !dentro(z, p) && (t[p..].starts_with("http://") || t[p..].starts_with("https://")) {
            let fin = chars[k..]
                .iter()
                .find(|(_, c)| c.is_whitespace() || matches!(c, ')' | ']' | '>' | '|' | '"'))
                .map_or(t.len(), |x| x.0);
            out.push((p, fin));
            k = indice_de(&chars, fin);
            continue;
        }
        k += 1;
    }
    out
}

/// Etiquetas HTML (`<…>`), con sus atributos, en la misma línea.
fn etiquetas(t: &str, z: &[Zona]) -> Vec<Zona> {
    let chars: Vec<(usize, char)> = t.char_indices().collect();
    let mut out = Vec::new();
    let mut k = 0;
    while k < chars.len() {
        let p = chars[k].0;
        if chars[k].1 == '<' && !dentro(z, p) {
            let abre = chars.get(k + 1).is_some_and(|&(_, c)| c.is_alphabetic() || matches!(c, '/' | '!' | '?'));
            if abre
                && let Some(fin) = chars[k + 1..].iter().find(|(_, c)| *c == '>' || *c == '\n').map(|x| x.0)
                && t[fin..].starts_with('>')
            {
                out.push((p, fin + 1));
                k = indice_de(&chars, fin + 1);
                continue;
            }
        }
        k += 1;
    }
    out
}

/// La línea del primer encabezado (`#`, `##`…) no se toca.
fn primer_encabezado(t: &str, lineas: &[(usize, usize, usize)]) -> Option<Zona> {
    lineas.iter().find(|&&(a, b, _)| es_encabezado(&t[a..b])).map(|&(a, b, _)| (a, b))
}

fn es_encabezado(l: &str) -> bool {
    let s = l.trim_start();
    let n = s.chars().take_while(|&c| c == '#').count();
    (1..=6).contains(&n) && s[n..].chars().next().is_none_or(|c| c == ' ' || c == '\t')
}

fn zonas_codigo(t: &str) -> Vec<Zona> {
    let lineas = rangos_linea(t);
    let mut z = Vec::new();
    if let Some(y) = yaml(t, &lineas) {
        z.push(y);
    }
    let f = cercos(t, &lineas, &z);
    z.extend(f);
    let c = codigo_en_linea(t, &z);
    z.extend(c);
    z
}

fn zonas(t: &str) -> Vec<Zona> {
    let mut z = zonas_codigo(t);
    let l = enlaces(t, &z);
    z.extend(l);
    let u = urls(t, &z);
    z.extend(u);
    let e = etiquetas(t, &z);
    z.extend(e);
    let lineas = rangos_linea(t);
    if let Some(h) = primer_encabezado(t, &lineas) {
        z.push(h);
    }
    z
}

// ---------- ¿ya está enlazado? ----------

fn normalizar(s: &str) -> String {
    let s = s.trim().replace('\\', "/");
    let s = s.trim_start_matches("./");
    let s = s.strip_suffix(".md").unwrap_or(s);
    s.trim().trim_end_matches('/').chars().map(plegar).collect()
}

fn enlaza_a(destino: &str, enlace: &str, nombres: &[String]) -> bool {
    let d = normalizar(destino);
    if d.is_empty() {
        return false;
    }
    let e = normalizar(enlace);
    if d == e {
        return true;
    }
    if let Some((_, base)) = e.rsplit_once('/')
        && !base.is_empty()
        && normalizar(base) == d
    {
        return true;
    }
    nombres.iter().any(|n| normalizar(n) == d)
}

/// ¿Algún `[[…]]` de la nota (fuera del código) apunta al destino o lleva uno de sus nombres?
fn ya_enlazado(t: &str, enlace: &str, nombres: &[String], codigo: &[Zona]) -> bool {
    let chars: Vec<(usize, char)> = t.char_indices().collect();
    let mut k = 0;
    while k + 1 < chars.len() {
        let p = chars[k].0;
        if chars[k].1 == '[' && chars[k + 1].1 == '[' && !dentro(codigo, p) {
            let Some(d) = t[p + 2..].find("]]") else { break };
            let contenido = &t[p + 2..p + 2 + d];
            let destino = contenido.split(['|', '#']).next().unwrap_or("").trim();
            if enlaza_a(destino, enlace, nombres) {
                return true;
            }
            k = indice_de(&chars, p + 2 + d + 2);
            continue;
        }
        k += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nombres(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn intento(texto: &str, nombres_: &[&str], enlace: &str) -> Option<Cambio> {
        enlazar(texto, &nombres(nombres_), enlace)
    }

    #[test]
    fn respeta_bom_crlf_y_da_linea_antes_y_despues() {
        let t = "\u{feff}# Diario\r\n\r\nHoy vi a Marta en el mercado.\r\nMarta otra vez.\r\n";
        let c = intento(t, &["Marta"], "Marta").unwrap();
        assert_eq!(c.linea, 3);
        assert_eq!(c.antes, "Hoy vi a Marta en el mercado.");
        assert_eq!(c.despues, "Hoy vi a [[Marta]] en el mercado.");
        assert_eq!(c.nuevo, "\u{feff}# Diario\r\n\r\nHoy vi a [[Marta]] en el mercado.\r\nMarta otra vez.\r\n");
    }

    #[test]
    fn conserva_lf_y_el_final_sin_salto() {
        let t = "una nota sobre Ana\nsin salto";
        let c = intento(t, &["Ana"], "Ana").unwrap();
        assert_eq!(c.nuevo, "una nota sobre [[Ana]]\nsin salto");
        assert!(!c.nuevo.ends_with('\n'));
        assert_eq!(c.linea, 1);
    }

    #[test]
    fn texto_igual_al_enlace_va_sin_alias() {
        let c = intento("ver Nota aqui", &["Nota"], "Nota").unwrap();
        assert_eq!(c.despues, "ver [[Nota]] aqui");
    }

    #[test]
    fn con_alias_conserva_el_texto_original() {
        let c = intento("la Reunión de equipo", &["Reunión"], "Junta").unwrap();
        assert_eq!(c.despues, "la [[Junta|Reunión]] de equipo");
        assert_eq!(c.antes, "la Reunión de equipo");
    }

    #[test]
    fn en_una_tabla_escapa_la_barra() {
        let t = "| Día | Qué |\n| --- | --- |\n| lunes | ver reunión |\n";
        let c = intento(t, &["Reunión"], "Junta").unwrap();
        assert_eq!(c.linea, 3);
        assert_eq!(c.despues, "| lunes | ver [[Junta\\|reunión]] |");
        assert!(c.nuevo.contains("[[Junta\\|reunión]]"));
    }

    #[test]
    fn solo_la_primera_mencion() {
        let t = "Marta llega. Luego Marta se va. Y Marta vuelve.\n";
        let c = intento(t, &["Marta"], "Marta").unwrap();
        assert_eq!(c.nuevo, "[[Marta]] llega. Luego Marta se va. Y Marta vuelve.\n");
    }

    #[test]
    fn nunca_dentro_de_codigo() {
        assert!(intento("Texto.\n\n```\nMarta\n```\n", &["Marta"], "Marta").is_none());
        assert!(intento("~~~\nMarta\n~~~\n", &["Marta"], "Marta").is_none());
        assert!(intento("Y `Marta` aqui.\n", &["Marta"], "Marta").is_none());
        // La primera aparición no cuenta: la segunda sí.
        let c = intento("`Marta` y luego Marta.\n", &["Marta"], "Marta").unwrap();
        assert_eq!(c.despues, "`Marta` y luego [[Marta]].");
    }

    #[test]
    fn nunca_dentro_de_una_palabra() {
        assert!(intento("el plano del planeador", &["plan"], "Plan").is_none());
        assert!(intento("Anabel llega", &["Ana"], "Ana").is_none());
        let c = intento("Anabel y Ana llegan", &["Ana"], "Ana").unwrap();
        assert_eq!(c.despues, "Anabel y [[Ana]] llegan");
    }

    #[test]
    fn ignora_tildes_y_mayusculas_pero_no_la_ene() {
        let c = intento("El ANALISIS del dia", &["Análisis"], "Análisis").unwrap();
        assert_eq!(c.despues, "El [[Análisis|ANALISIS]] del dia");
        assert!(intento("paso un ano", &["Año"], "Año").is_none());
        let c = intento("en el año 2024", &["Año"], "Año").unwrap();
        assert_eq!(c.despues, "en el [[Año|año]] 2024");
    }

    #[test]
    fn nunca_en_la_cabecera_yaml() {
        let t = "---\ntitulo: Marta\ntags:\n  - Marta\n---\n\nHola Marta.\n";
        let c = intento(t, &["Marta"], "Marta").unwrap();
        assert_eq!(c.linea, 7);
        assert_eq!(c.despues, "Hola [[Marta]].");
    }

    #[test]
    fn nunca_en_la_linea_del_primer_encabezado() {
        let t = "# Marta\n\nMarta escribe.\n";
        let c = intento(t, &["Marta"], "Marta").unwrap();
        assert_eq!(c.linea, 3);
        assert_eq!(c.despues, "[[Marta]] escribe.");
        // Un encabezado posterior sí cuenta.
        let t = "# Diario\n\n## Marta\n";
        let c = intento(t, &["Marta"], "Marta").unwrap();
        assert_eq!(c.despues, "## [[Marta]]");
    }

    #[test]
    fn nunca_dentro_de_lo_ya_enlazado() {
        assert!(intento("Ver [[Marta]].", &["Marta"], "Marta").is_none());
        assert!(intento("Ver [[Otra|Marta]].", &["Marta"], "Marta").is_none());
        assert!(intento("Ver [[Marta|la nota de Marta]].", &["Marta"], "Marta").is_none());
    }

    #[test]
    fn nunca_en_enlaces_markdown_ni_urls_ni_etiquetas() {
        assert!(intento("Ver [Marta](https://x.test/Marta).", &["Marta"], "Marta").is_none());
        assert!(intento("Ver [la nota](Marta.md).", &["Marta"], "Marta").is_none());
        assert!(intento("Ver https://x.test/Marta ahora.", &["Marta"], "Marta").is_none());
        assert!(intento("Un <img alt=\"Marta\"> aqui.", &["Marta"], "Marta").is_none());
        // El texto entre etiquetas sí se enlaza.
        let c = intento("Un <b>Marta</b> aqui.", &["Marta"], "Marta").unwrap();
        assert_eq!(c.despues, "Un <b>[[Marta]]</b> aqui.");
    }

    #[test]
    fn varias_palabras_con_signos_pero_sin_salto() {
        let c = intento("Segun Marta Ruiz, si.", &["Marta Ruiz"], "Marta").unwrap();
        assert_eq!(c.despues, "Segun [[Marta|Marta Ruiz]], si.");
        let c = intento("Segun Marta-Ruiz, si.", &["Marta Ruiz"], "Marta Ruiz").unwrap();
        assert_eq!(c.despues, "Segun [[Marta Ruiz|Marta-Ruiz]], si.");
        assert!(intento("Segun Marta\nRuiz, si.", &["Marta Ruiz"], "Marta Ruiz").is_none());
    }

    #[test]
    fn devuelve_none_si_no_aparece() {
        assert!(intento("nada que ver", &["Marta"], "Marta").is_none());
        assert!(enlazar("Marta", &[], "Marta").is_none());
        assert!(enlazar("Marta", &nombres(&["Marta"]), "  ").is_none());
    }

    #[test]
    fn destino_ya_enlazado_por_alias_o_por_ruta() {
        assert!(intento("Ver [[Martita]].", &["Marta", "Martita"], "Marta").is_none());
        assert!(intento("Ver [[nota/Marta]].", &["Marta"], "nota/Marta").is_none());
        assert!(intento("Ver [[Marta#Hoy]].", &["Marta"], "Marta").is_none());
    }

    #[test]
    fn enlaza_el_alias_y_no_solo_el_titulo() {
        let c = intento("Martita llega.", &["Marta", "Martita"], "Marta").unwrap();
        assert_eq!(c.despues, "[[Marta|Martita]] llega.");
    }
}
