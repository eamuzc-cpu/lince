//! `/hub` de lince-ver: el equipo como terminal Matrix (100×36), con los mismos personajes que la pestaña «Hub» del PC.
//! Es un calco de `ui/hub.js`; los personajes vienen de `figuras.json` (lo genera `herramientas/hub-figuras.mjs`).
use serde_json::Value;
use std::{collections::HashMap, fmt::Write as _, sync::OnceLock};

pub const W: usize = 100;
pub const H: usize = 36;
const FONDO: u32 = 0x020805;
const VERDE: u32 = 0x3BCB64;
const CLARO: u32 = 0xEAE6DF;
const APAGADO: u32 = 0x5B6366;
const OSCURO: u32 = 0x3A4245;
const BORDE: u32 = 0x2E3538;
const DORADO: u32 = 0xE8C547;

fn trabaja(e: &str) -> bool {
    matches!(e, "pensando" | "trabajando" | "esperando" | "necesita_ayuda")
}

/// Sin códigos de control, en una línea y con `…` si se pasa: lo que escribe un agente no puede mover el cursor.
fn corto(s: &str, n: usize) -> String {
    let s = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > n { s.chars().take(n.saturating_sub(1)).collect::<String>() + "…" } else { s }
}

fn hex(s: &str) -> u32 {
    u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0)
}

#[derive(Clone, Copy)]
pub struct Celda {
    pub c: char,
    pub fg: u32,
    pub bg: Option<u32>,
}

pub struct Lienzo(pub Vec<Vec<Celda>>);

impl Lienzo {
    fn new() -> Self {
        Self(vec![vec![Celda { c: ' ', fg: OSCURO, bg: None }; W]; H])
    }
    fn put(&mut self, x: i32, y: i32, s: &str, fg: u32, bg: Option<u32>) {
        if y < 0 || y as usize >= H {
            return;
        }
        for (i, c) in s.chars().enumerate() {
            let xx = x + i as i32;
            if xx >= 0 && (xx as usize) < W {
                self.0[y as usize][xx as usize] = Celda { c, fg, bg };
            }
        }
    }
    /// Cambio de fase: corre algunas filas y siembra ruido verde (mismo generador que hub.js).
    fn glitch(&mut self, semilla: i64) {
        let mut s = semilla % 233280;
        let mut rnd = || {
            s = (s * 9301 + 49297) % 233280;
            s as f64 / 233280.0
        };
        for _ in 0..7 {
            let y = 1 + (rnd() * 32.0) as usize;
            let d = if rnd() < 0.5 { 1 } else { 2 };
            self.0[y].rotate_right(d);
            for _ in 0..6 {
                let x = (rnd() * W as f64) as usize;
                let c = ['0', '1', '#', '%'][(rnd() * 4.0) as usize];
                self.0[y][x] = Celda { c, fg: VERDE, bg: self.0[y][x].bg };
            }
        }
    }
}

struct Figuras {
    pal: HashMap<char, u32>,
    gris: HashMap<char, u32>,
    fig: HashMap<String, Vec<String>>,
}

fn figuras() -> &'static Figuras {
    static F: OnceLock<Figuras> = OnceLock::new();
    F.get_or_init(|| {
        let v: Value = serde_json::from_str(include_str!("figuras.json")).expect("figuras.json válido");
        let paleta = |k: &str| {
            v[k].as_object().map(|o| o.iter().filter_map(|(c, h)| Some((c.chars().next()?, hex(h.as_str()?)))).collect()).unwrap_or_default()
        };
        let fig = v["fig"]
            .as_object()
            .map(|o| o.iter().map(|(k, f)| (k.clone(), f.as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect())).collect())
            .unwrap_or_default();
        Figuras { pal: paleta("pal"), gris: paleta("gris"), fig }
    })
}

/// Pixel art con medios bloques: dos filas de píxeles por fila de texto.
fn sprite(l: &mut Lienzo, x: i32, y: i32, tipo: &str, accion: &str, k: u64) {
    let f = figuras();
    let Some(filas) = f.fig.get(&format!("{tipo}:{accion}:{}", k % 4)) else { return };
    let pal = if tipo == "generico" { &f.gris } else { &f.pal };
    let color = |c: char| pal.get(&c).copied().unwrap_or(APAGADO);
    for (r, par) in filas.chunks(2).enumerate() {
        let a: Vec<char> = par[0].chars().collect();
        let b: Vec<char> = par.get(1).map(|s| s.chars().collect()).unwrap_or_default();
        for (i, &p) in a.iter().enumerate() {
            let q = b.get(i).copied().unwrap_or('.');
            let (xx, yy) = (x + i as i32, y + r as i32);
            match (p, q) {
                ('.', '.') => {}
                ('.', q) => l.put(xx, yy, "▄", color(q), None),
                (p, q) if q == '.' => l.put(xx, yy, "▀", color(p), None),
                (p, q) if q == p => l.put(xx, yy, "█", color(p), None),
                (p, q) => l.put(xx, yy, "▀", color(p), Some(color(q))),
            }
        }
    }
}

pub fn tipo_de(texto: &str) -> &'static str {
    let s = texto.to_lowercase();
    let tiene = |ps: &[&str]| ps.iter().any(|p| s.contains(p));
    let palabra = |p: &str| s.split(|c: char| !c.is_alphanumeric()).any(|w| w == p);
    if tiene(&["haiku"]) {
        "haiku"
    } else if tiene(&["hydrogen"]) {
        "hydrogen"
    } else if tiene(&["gemini", "gemma"]) {
        "gemini"
    } else if tiene(&["deepseek"]) {
        "deepseek"
    } else if tiene(&["nemotron", "nvidia"]) {
        "nemotron"
    } else if tiene(&["mistral", "devstral", "codestral", "magistral"]) {
        "mistral"
    } else if tiene(&["llama"]) || palabra("meta") {
        "llama"
    } else if tiene(&["qwen"]) {
        "qwen"
    } else if tiene(&["kimi", "moonshot"]) {
        "kimi"
    } else if tiene(&["minimax"]) {
        "minimax"
    } else if tiene(&["glm", "z-ai", "zhipu"]) {
        "glm"
    } else if tiene(&["stepfun"]) || s.split(|c: char| !c.is_alphanumeric()).collect::<Vec<_>>().windows(2).any(|w| w[0] == "step" && w[1].starts_with(|c: char| c.is_ascii_digit())) {
        "step"
    } else if tiene(&["laguna", "poolside"]) {
        "laguna"
    } else if tiene(&["hermes"]) {
        "hermes"
    } else if tiene(&["claude", "sonnet", "opus"]) {
        "sonnet"
    } else {
        "generico"
    }
}

fn color_de(tipo: &str) -> u32 {
    match tipo {
        "opus" | "haiku" | "sonnet" => 0xD97757,
        "hydrogen" => 0x8E999C,
        "gemini" => 0x6FA8DC,
        "deepseek" => 0x4D6BFE,
        "nemotron" => 0x76B900,
        "mistral" => 0xFF8205,
        "llama" => 0x0668E1,
        "qwen" => 0x7B76F5,
        "kimi" => 0x1783FF,
        "minimax" => 0xE73562,
        "glm" => 0xC9CDD2,
        "step" => 0x4C6FFF,
        "laguna" => 0x2BB5C9,
        "hermes" => 0xC9A227,
        _ => VERDE,
    }
}

fn accion_de(tipo: &str, estado: &str) -> &'static str {
    if !trabaja(estado) {
        return "espera";
    }
    match tipo {
        "haiku" => "lee",
        "deepseek" => "prueba",
        "gemini" | "hydrogen" => "critica",
        _ => "escribe",
    }
}

fn ruta(pts: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut out = vec![];
    for par in pts.windows(2) {
        let ((mut x, mut y), (x2, y2)) = (par[0], par[1]);
        while (x, y) != (x2, y2) {
            out.push((x, y));
            x += (x2 - x).signum();
            y += (y2 - y).signum();
        }
    }
    out.extend(pts.last());
    out
}

fn traza(l: &mut Lienzo, p: &[(i32, i32)], c: u32) {
    let dir = |a: (i32, i32), b: (i32, i32)| {
        if b.0 > a.0 {
            'R'
        } else if b.0 < a.0 {
            'L'
        } else if b.1 > a.1 {
            'D'
        } else {
            'U'
        }
    };
    for i in 0..p.len() {
        let (a, b) = (i.checked_sub(1).map(|j| p[j]), p.get(i + 1).copied());
        let din = a.map(|a| dir(a, p[i])).or(b.map(|b| dir(p[i], b))).unwrap_or('D');
        let dout = b.map(|b| dir(p[i], b)).unwrap_or(din);
        let s = if din == dout {
            if matches!(din, 'R' | 'L') { "─" } else { "│" }
        } else {
            match (din, dout) {
                ('R', 'D') | ('U', 'L') => "┐",
                ('R', 'U') | ('D', 'L') => "┘",
                ('L', 'D') | ('U', 'R') => "┌",
                _ => "└",
            }
        };
        l.put(p[i].0, p[i].1, s, c, None);
    }
}

fn paquete(l: &mut Lienzo, p: &[(i32, i32)], pos: f64, c: u32, al_reves: bool) {
    let n = p.len();
    let i = (pos as usize).min(n - 1);
    for k in (0..=3).rev() {
        let Some(j) = i.checked_sub(k) else { continue };
        let q = if al_reves { p[n - 1 - j] } else { p[j] };
        let s = if k == 0 { "●" } else if (i + k) % 2 == 1 { "1" } else { "0" };
        l.put(q.0, q.1, s, if k == 0 { CLARO } else if k == 1 { c } else { APAGADO }, None);
    }
}

fn panel(l: &mut Lienzo, x: i32, y: i32, w: usize, h: usize, nombre: &str, c: u32, activo: bool) {
    let barra = if activo { c } else { BORDE };
    let titulo: String = format!(" {nombre}").chars().take(w - 4).collect();
    l.put(x, y, &format!("{titulo:<w$}"), FONDO, Some(barra));
    l.put(x + w as i32 - 3, y, if activo { "●" } else { "○" }, FONDO, Some(barra));
    for r in 1..h - 1 {
        l.put(x, y + r as i32, &format!("│{}│", " ".repeat(w - 2)), BORDE, None);
    }
    l.put(x, y + h as i32 - 1, &format!("└{}┘", "─".repeat(w - 2)), BORDE, None);
}

fn lluvia(l: &mut Lienzo, t: i64, nivel: f64) {
    const S: &[u8] = b"01<>{}/=+*#$%&";
    for x in (1..W as i64).step_by(3) {
        let vel = (0.25 + ((x * 7) % 5) as f64 * 0.08) * (0.6 + nivel);
        let cab = ((t as f64 * vel + (x * 13) as f64) % 48.0) as i64;
        for j in 0..10 {
            let y = cab - j;
            if !(1..=32).contains(&y) {
                continue;
            }
            let ch = S[((x * 3 + y * 7 + t / 3) % S.len() as i64) as usize] as char;
            let c = match j {
                0 => 0xCFFFD8,
                1 | 2 => VERDE,
                3..=5 => 0x1F7A3A,
                _ => 0x0F3D1D,
            };
            l.put(x as i32, y as i32, &ch.to_string(), c, None);
        }
    }
}

#[derive(Clone, Default)]
pub struct Agente {
    pub id: String,
    pub nombre: String,
    pub modelo: String,
}

impl Agente {
    fn tipo(&self) -> &'static str {
        tipo_de(&format!("{} {} {}", self.id, self.modelo, self.nombre))
    }
}

struct Ficha {
    a: Agente,
    tipo: &'static str,
    c: u32,
    x: i32,
    y: i32,
    ruta: Vec<(i32, i32)>,
}

pub struct Motor {
    t: i64,
    agentes: Vec<Agente>,
    director: Agente,
    sesion: String,
    est: HashMap<String, String>,
    textos: HashMap<String, (String, i64)>,
    /// (agente, sale del director, desde)
    vuelos: Vec<(String, bool, i64)>,
    destellos: HashMap<String, i64>,
    log: (String, i64),
    linea: String,
    glitch: i64,
    reparte: i64,
    celebra: i64,
    ayuda: Option<String>,
}

impl Motor {
    pub fn new() -> Self {
        Self {
            t: 0,
            agentes: vec![],
            director: Agente { nombre: "Director".into(), ..Agente::default() },
            sesion: String::new(),
            est: HashMap::new(),
            textos: HashMap::new(),
            vuelos: vec![],
            destellos: HashMap::new(),
            log: (String::new(), 0),
            linea: String::new(),
            glitch: -99,
            reparte: -99,
            celebra: -99,
            ayuda: None,
        }
    }

    pub fn tick(&mut self) {
        self.t += 1;
    }

    /// El equipo tal como lo da `GET /api/agentes`.
    pub fn equipo(&mut self, v: &Value) {
        let txt = |a: &Value, k: &str| corto(a[k].as_str().unwrap_or(""), 60);
        let dir = v["director"].as_str().unwrap_or("");
        let todos: Vec<&Value> = v["agentes"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
        let a = |x: &Value| Agente { id: txt(x, "id"), nombre: txt(x, "nombre"), modelo: txt(x, "modelo") };
        self.director = todos.iter().find(|x| x["id"] == dir).map(|x| a(x)).unwrap_or(Agente { id: dir.into(), nombre: "Director".into(), ..Agente::default() });
        self.agentes = todos.iter().filter(|x| x["id"] != dir && x["activo"] != false).map(|x| a(x)).collect();
    }

    pub fn reiniciar(&mut self, sesion: &str) {
        let (t, agentes, director) = (self.t, std::mem::take(&mut self.agentes), std::mem::take(&mut self.director));
        *self = Self { t, agentes, director, sesion: corto(sesion, 40), ..Self::new() };
    }

    fn nombre(&self, id: &str) -> String {
        if id == self.director.id {
            return "director".into();
        }
        self.agentes.iter().find(|a| a.id == id).map_or(id, |a| &a.nombre).to_lowercase()
    }

    fn decir(&mut self, id: &str, s: &str) {
        self.textos.insert(id.to_string(), (corto(s, 40), self.t));
    }

    fn anotar(&mut self, s: &str) {
        self.log = (corto(&format!("› {s}"), W - 2), self.t);
    }

    /// `vivo`: el evento acaba de pasar (no viene del historial); solo entonces hay paquetes y destellos.
    pub fn evento(&mut self, e: &Value, vivo: bool) {
        let s = |k: &str| e[k].as_str().unwrap_or("").to_string();
        match e["t"].as_str().unwrap_or("") {
            "historial" if e["completo"] == true => {
                let ses = self.sesion.clone();
                self.reiniciar(&ses);
            }
            "estado" => {
                let (ag, es) = (s("agente"), s("estado"));
                if es == "necesita_ayuda" {
                    self.ayuda = Some(ag.clone());
                } else if self.ayuda.as_deref() == Some(&ag) {
                    self.ayuda = None;
                }
                match es.as_str() {
                    "fallo" => self.decir(&ag, "falló ✖"),
                    "pensando" => self.decir(&ag, "pensando"),
                    _ => {}
                }
                self.est.insert(ag, es);
            }
            "orden" => {
                let (para, texto) = (s("para"), s("texto"));
                let de = if e["de"].is_string() { s("de") } else { self.director.id.clone() };
                self.decir(&para, &texto);
                self.anotar(&format!("{} → {}: {texto}", self.nombre(&de), self.nombre(&para)));
                if vivo {
                    if self.t - self.reparte > 20 {
                        self.glitch = self.t;
                    }
                    self.reparte = self.t;
                    self.vuelos.push((para, true, self.t));
                }
            }
            "resultado" => {
                let (de, ok, resumen) = (s("de"), e["ok"] == true, s("resumen"));
                self.decir(&de, &format!("{} {resumen}", if ok { "listo ✔" } else { "falló ✖" }));
                self.anotar(&format!("{} {} {resumen}", self.nombre(&de), if ok { "✔" } else { "✖" }));
                if vivo {
                    self.vuelos.push((de, false, self.t));
                }
            }
            "herramienta" => {
                let (ag, nom, det) = (s("agente"), s("nombre"), s("detalle"));
                let archivo = det.rsplit(['/', '\\']).next().unwrap_or("").to_string();
                self.decir(&ag, &format!("{nom} {archivo}"));
                self.anotar(&format!("{} {nom} {det}", self.nombre(&ag)));
            }
            "chat" => {
                let texto = s("texto");
                if texto.is_empty() {
                    return;
                }
                match e["de"].as_str() {
                    Some("director") => {
                        self.linea = corto(&texto, W);
                        if vivo && e["ordenes"].as_array().is_none_or(|o| o.is_empty()) {
                            self.celebra = self.t;
                        }
                    }
                    Some("usuario") => self.linea = corto(&format!("tú: {texto}"), W),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub fn cuadro(&mut self) -> Lienzo {
        let mut l = Lienzo::new();
        let (t, k) = (self.t, (self.t / 4) as u64);
        let giro = ['|', '/', '-', '\\'][(t % 4) as usize];
        let estado = |m: &Self, id: &str| m.est.get(id).cloned().unwrap_or_else(|| "inactivo".into());
        // shortcut: en la terminal caben 8 cajas; con más, van primero los que trabajan y el resto en una línea (fila 32).
        let mut vis = self.agentes.clone();
        let mut resto = vec![];
        if vis.len() > 8 {
            vis.sort_by_key(|a| !trabaja(&estado(self, &a.id)));
            resto = vis.split_off(8);
        }
        let a_lay = vis.len() <= 6;
        let (xs, gw, gh, gtop, gbot): (&[i32], usize, usize, i32, i32) = if a_lay { (&[0, 33, 66], 33, 8, 1, 24) } else { (&[0, 25, 50, 75], 24, 10, 1, 22) };
        let (dx, dy, dw, dh) = if a_lay { (38, 11, 25, 11) } else { (38, 12, 25, 9) };
        let cx = dx + 12;
        let n_top = vis.len().div_ceil(2);
        let activos = vis.iter().filter(|a| trabaja(&estado(self, &a.id))).count();
        lluvia(&mut l, t, if vis.is_empty() { 0.0 } else { activos as f64 / vis.len() as f64 });
        self.vuelos.retain(|v| vis.iter().any(|a| a.id == v.0));

        let mut fichas: Vec<Ficha> = vec![];
        let mut lado = [[0; 2]; 2]; // [fila][izquierda, derecha]
        for (fila, lista) in [(0usize, &vis[..n_top]), (1, &vis[n_top..])] {
            let slots: &[usize] = match (a_lay, lista.len()) {
                (true, 1) => &[1],
                (true, 2) => &[0, 2],
                (true, _) => &[0, 1, 2],
                (false, 3) => &[0, 1, 3],
                (false, _) => &[0, 1, 2, 3],
            };
            for (i, a) in lista.iter().enumerate() {
                let x = xs[slots[i]];
                let y = if fila == 0 { gtop } else { gbot };
                let centro = x + gw as i32 / 2;
                let pts = if centro >= dx - 2 && centro <= dx + dw + 1 {
                    let vx = centro.clamp(dx + 2, dx + dw - 3);
                    if fila == 0 { vec![(vx, dy - 1), (vx, y + gh as i32)] } else { vec![(vx, dy + dh), (vx, y - 1)] }
                } else {
                    let s = usize::from(centro >= cx);
                    let n = lado[fila][s];
                    lado[fila][s] += 1;
                    let sx = if s == 0 { dx - 1 } else { dx + dw };
                    let r = if fila == 0 { dy + 2 + n } else { dy + dh - 3 - n };
                    vec![(sx, r), (centro, r), (centro, if fila == 0 { y + gh as i32 } else { y - 1 })]
                };
                let tipo = a.tipo();
                fichas.push(Ficha { a: a.clone(), tipo, c: color_de(tipo), x, y, ruta: ruta(&pts) });
            }
        }
        // pistas, paquetes en vuelo y destellos al llegar
        for f in &fichas {
            let viva = self.vuelos.iter().any(|v| v.0 == f.a.id) || trabaja(&estado(self, &f.a.id));
            traza(&mut l, &f.ruta, if viva { f.c } else { 0x262C2E });
        }
        let mut llegan = vec![];
        self.vuelos.retain(|(id, sale, t0)| {
            let Some(f) = fichas.iter().find(|f| &f.a.id == id) else { return false };
            let pos = (t - t0) as f64 * 0.7;
            if pos >= f.ruta.len() as f64 {
                llegan.push(if *sale { id.clone() } else { String::new() });
                return false;
            }
            paquete(&mut l, &f.ruta, pos, f.c, !sale);
            true
        });
        for id in llegan {
            let id = if id.is_empty() { self.director.id.clone() } else { id };
            self.destellos.insert(id, t);
        }
        let brilla = |m: &Self, id: &str| m.destellos.get(id).is_some_and(|d| t - d < 4);
        for f in &fichas {
            let e = estado(self, &f.a.id);
            let activo = trabaja(&e);
            let mut s = self.textos.get(&f.a.id).map(|x| x.0.clone()).unwrap_or_else(|| (if activo { "trabajando" } else { "en espera" }).into());
            if let (true, Some((_, t0))) = (activo, self.textos.get(&f.a.id)) {
                let n = ((t - t0) as f64 * 0.9).max(0.0) as usize;
                let total = s.chars().count();
                s = s.chars().take(n).collect::<String>() + if n < total || t % 8 < 4 { "▌" } else { " " };
            }
            let luz = brilla(self, &f.a.id);
            panel(&mut l, f.x, f.y, gw, gh, &f.a.nombre.to_uppercase(), if luz { 0xEAFFEA } else if activo { f.c } else { OSCURO }, activo || luz);
            sprite(&mut l, f.x + 2, f.y + 1, f.tipo, accion_de(f.tipo, &e), k);
            let ancho = if a_lay { gw - 21 } else { gw - 4 };
            let color = if e == "fallo" { 0xE26D5A } else if activo { CLARO } else { APAGADO };
            let (mx, my, sy) = if a_lay { (f.x + 19, f.y + 2, f.y + 4) } else { (f.x + 2, f.y + 7, f.y + 8) };
            l.put(mx, my, &corto(&f.a.modelo, ancho), APAGADO, None);
            let estado_txt: String = format!("{}{s}", if activo { format!("{giro} ") } else { "  ".into() }).chars().take(ancho).collect();
            l.put(mx, sy, &estado_txt, color, None);
            if a_lay && activo {
                let n = (k % 6) as usize + 1;
                l.put(f.x + 19, f.y + 6, &("▰".repeat(n) + &"▱".repeat(6 - n)), f.c, None);
            }
        }
        // director
        let de = estado(self, &self.director.id);
        let d_acc = if de == "pensando" {
            "piensa"
        } else if t - self.reparte < 30 {
            "reparte"
        } else if t - self.celebra < 40 {
            "celebra"
        } else if activos > 0 || trabaja(&de) {
            "vigila"
        } else {
            "espera"
        };
        let d_tipo = match self.director.tipo() {
            "haiku" | "sonnet" => "opus",
            otro => otro,
        };
        let titulo = format!("DIRECTOR · {}", if self.director.modelo.is_empty() { &self.director.nombre } else { &self.director.modelo });
        let dc = if brilla(self, &self.director.id) {
            0xEAFFEA
        } else if d_acc == "celebra" {
            DORADO
        } else if t % 14 < 7 {
            0xD97757
        } else {
            0x8A4A33
        };
        panel(&mut l, dx, dy, dw as usize, dh as usize, &titulo, dc, true);
        sprite(&mut l, dx + 4, dy + 1, d_tipo, d_acc, k);
        if d_acc == "piensa" {
            l.put(dx + 19, dy + 1, if t % 12 < 6 { "?" } else { "¿" }, DORADO, None);
        }
        if d_acc == "celebra" {
            for (i, (x, y)) in [(dx + 2, dy + 1), (dx + 21, dy + 1), (dx + 20, dy + 5), (dx + 2, dy + 6)].into_iter().enumerate() {
                l.put(x, y, if (t + i as i64 * 3) % 8 < 4 { "✦" } else { "·" }, DORADO, None);
            }
        }
        let palabra = match d_acc {
            "piensa" => "planifica",
            "reparte" => "reparte",
            "vigila" => "vigila",
            "celebra" => "listo",
            _ => "en espera",
        };
        let d_est = format!("{} {palabra}", if d_acc == "espera" { ' ' } else { giro });
        l.put(cx - d_est.chars().count() as i32 / 2, dy + 7 + i32::from(a_lay), &d_est, CLARO, None);
        if !resto.is_empty() {
            let lista: Vec<String> = resto.iter().map(|a| format!("{} {}", a.nombre, if trabaja(&estado(self, &a.id)) { giro } else { '·' })).collect();
            l.put(0, 32, &corto(&format!("+ también en el equipo: {}", lista.join("  ")), W), APAGADO, None);
        }
        if vis.is_empty() {
            l.put(cx - 15, dy + dh + 1, "sin subagentes activos en el equipo", APAGADO, None);
        }
        // aviso: un agente espera tu respuesta
        if let Some(id) = &self.ayuda {
            let (x, y, w) = (65, 12, 34usize);
            let c = if t % 8 < 4 { DORADO } else { 0x8A6F1E };
            l.put(x, y, &format!("┌{}┐", "─".repeat(w - 2)), c, None);
            for r in 1..=3 {
                l.put(x, y + r, &format!("│{}│", " ".repeat(w - 2)), c, None);
            }
            l.put(x, y + 4, &format!("└{}┘", "─".repeat(w - 2)), c, None);
            l.put(x + 2, y, " ESPERA TU RESPUESTA ", FONDO, Some(DORADO));
            l.put(x + 2, y + 1, &corto(&format!("{} necesita ayuda", self.nombre(id)), w - 4), CLARO, None);
            l.put(x + 2, y + 2, "escribe tu respuesta y Enter", VERDE, None);
        }
        // cabecera y pie
        l.put(0, 0, "LINCE · hub del equipo", 0x8E999C, None);
        l.put(W as i32 - 26, 0, "Enter sin texto: volver", APAGADO, None);
        let n = ((t - self.log.1) as f64 * 1.3) as usize;
        let log: String = self.log.0.chars().take(n).collect::<String>() + if t % 8 < 4 { "▌" } else { "" };
        l.put(0, 33, &log, VERDE, None);
        l.put(0, 34, &self.linea, CLARO, None);
        let izq: String = corto(&format!("[lince] {}", if self.sesion.is_empty() { "sesión" } else { &self.sesion }), 60);
        l.put(0, 35, &format!(" {izq:<w$}", w = W - 1), FONDO, Some(VERDE));
        let der = format!("activos {activos}/{} ", vis.len());
        l.put((W - der.chars().count()) as i32, 35, &der, FONDO, Some(VERDE));
        if t - self.glitch < 4 {
            l.glitch(t * 7 + 3);
        }
        l
    }
}

/// El cuadro en códigos ANSI de 24 bits, listo para escribir tras `\x1b[H`.
pub fn ansi(l: &Lienzo) -> String {
    let mut out = String::with_capacity(W * H * 8);
    let rgb = |c: u32| (c >> 16, (c >> 8) & 255, c & 255);
    for (y, fila) in l.0.iter().enumerate() {
        let mut previo: Option<(u32, u32)> = None;
        for c in fila {
            let par = (c.fg, c.bg.unwrap_or(FONDO));
            if previo != Some(par) {
                let ((r, g, b), (br, bg, bb)) = (rgb(par.0), rgb(par.1));
                let _ = write!(out, "\x1b[38;2;{r};{g};{b};48;2;{br};{bg};{bb}m");
                previo = Some(par);
            }
            out.push(c.c);
        }
        out.push_str("\x1b[0m");
        if y + 1 < H {
            out.push_str("\r\n");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn equipo(n: usize) -> Value {
        let modelos = ["haiku", "deepseek-v4", "gemini-4", "qwen3", "mistral", "llama-4", "nemotron", "gpt-x", "sonnet"];
        let mut ag = vec![json!({"id": "dir", "nombre": "Director", "modelo": "claude-opus-5-5"})];
        ag.extend((0..n).map(|i| json!({"id": format!("a{i}"), "nombre": format!("Agente{i}"), "modelo": modelos[i % 9]})));
        json!({"director": "dir", "agentes": ag})
    }

    #[test]
    fn con_0_a_10_subagentes_el_cuadro_mide_100_por_36() {
        for n in 0..=10 {
            let mut m = Motor::new();
            m.equipo(&equipo(n));
            for i in 0..n {
                m.evento(&json!({"t": "estado", "agente": format!("a{i}"), "estado": if i % 2 == 1 { "trabajando" } else { "inactivo" }}), true);
            }
            m.evento(&json!({"t": "orden", "de": "dir", "para": "a0", "texto": "lee el código"}), true);
            m.evento(&json!({"t": "estado", "agente": "a1", "estado": "necesita_ayuda"}), true);
            for _ in 0..120 {
                m.tick();
                let l = m.cuadro();
                assert_eq!(l.0.len(), H);
                assert!(l.0.iter().all(|f| f.len() == W));
            }
        }
    }

    #[test]
    fn una_orden_viaja_y_queda_en_el_registro() {
        let mut m = Motor::new();
        m.equipo(&equipo(3));
        m.evento(&json!({"t": "orden", "de": "dir", "para": "a0", "texto": "revisa movil.js"}), true);
        let mut vio = false;
        for _ in 0..80 {
            m.tick();
            vio |= m.cuadro().0.iter().any(|f| f.iter().any(|c| c.c == '●'));
        }
        assert!(vio, "el paquete no apareció");
        let fila: String = m.cuadro().0[33].iter().map(|c| c.c).collect();
        assert!(fila.starts_with("› director → agente0: revisa movil.js"), "{fila}");
    }

    #[test]
    fn un_agente_no_puede_mandar_codigos_a_la_terminal() {
        let mut m = Motor::new();
        m.equipo(&equipo(2));
        m.evento(&json!({"t": "herramienta", "agente": "a0", "nombre": "Bash", "detalle": "echo \u{1b}[31mrojo\u{7}"}), true);
        m.tick();
        let salida = ansi(&m.cuadro());
        assert!(!salida.contains('\u{7}'));
        assert!(!salida.contains("\u{1b}[31m"), "el código del agente llegó a la terminal");
    }

    #[test]
    fn todos_los_personajes_existen() {
        for tipo in ["opus", "haiku", "sonnet", "gemini", "hydrogen", "deepseek", "nemotron", "mistral", "llama", "qwen", "generico"] {
            assert!(figuras().fig.contains_key(&format!("{tipo}:espera:0")), "{tipo}");
        }
        assert_eq!(tipo_de("deepseek-v4.1-flash"), "deepseek");
        assert_eq!(tipo_de("metadatos"), "generico");
    }
}
