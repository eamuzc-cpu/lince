//! `lince-ver`: Lince en texto, para cualquier terminal (SSH incluido). Es solo un cliente de la API local: cerrarlo no
//! detiene nada. Uso: `lince-ver [estado|hub] [http://127.0.0.1:7878]`.
mod hub;

use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use reqwest::Client;
use serde_json::{Value, json};
use std::{collections::HashMap, io::BufRead, time::Duration};
use tokio::{sync::mpsc, task::JoinHandle};

const GRIS: &str = "\x1b[90m";
const VERDE: &str = "\x1b[32m";
const ROJO: &str = "\x1b[31m";
const NARANJA: &str = "\x1b[33m";
const CELESTE: &str = "\x1b[36m";
const FIN: &str = "\x1b[0m";
/// Cuánto de lo anterior se muestra al entrar.
const ANTERIORES: usize = 12;

const AYUDA: &str = "\
Escribe un mensaje y Enter: va al Director.
  /panel         quién está trabajando y en qué
  /hub           el equipo dibujado en vivo (terminal de 100×36 o más)
  /sesiones      las carpetas abiertas
  /sesion N      cambiar a la número N
  /nueva RUTA    abrir otra carpeta del servidor
  /cancelar      detener la tarea en curso
  /salir         cerrar esta vista (Lince sigue trabajando)";

/// Sin códigos de control: lo que escribe un agente no puede mover el cursor ni mandar órdenes a tu terminal.
fn limpio(v: &Value) -> String {
    v.as_str().unwrap_or("").chars().filter(|c| *c == '\n' || !c.is_control()).collect()
}

fn corto(t: &str, max: usize) -> String {
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= max { t } else { t.chars().take(max).collect::<String>() + "…" }
}

/// Cómo se ve un evento. `None`: no aporta en una terminal.
fn pintar(ev: &Value) -> Option<String> {
    let c = |k: &str| limpio(&ev[k]);
    Some(match ev["t"].as_str()? {
        "chat" => match ev["de"].as_str() {
            Some("usuario") => format!("{CELESTE}tú ›{FIN} {}", c("texto")),
            Some("director") => format!("{NARANJA}Director ›{FIN} {}", c("texto")),
            _ => format!("{GRIS}{}{FIN}", c("texto")),
        },
        "orden" => format!("{GRIS}  → {} [{}]: {}{FIN}", c("para"), ev["orden_id"], corto(&c("texto"), 200)),
        "resultado" => {
            let (marca, color) = if ev["ok"] == true { ("✓", VERDE) } else { ("✗", ROJO) };
            format!("{color}  {marca} {} [{}]{FIN} {}", c("de"), ev["orden_id"], corto(&c("resumen"), 200))
        }
        "herramienta" => format!("{GRIS}    {} · {} {}{FIN}", c("agente"), c("nombre"), corto(&c("detalle"), 100)),
        "rotacion" => format!("{GRIS}  {} cambió de cuenta: {}{FIN}", c("agente"), c("motivo")),
        _ => return None,
    })
}

/// Junta los trozos que llegan por la red y entrega cada evento entero con su cursor.
#[derive(Default)]
struct LectorSse {
    resto: Vec<u8>,
    datos: Option<Value>,
    cursor: String,
}

impl LectorSse {
    fn sumar(&mut self, trozo: &[u8]) -> Vec<Value> {
        self.resto.extend_from_slice(trozo);
        let mut salida = vec![];
        while let Some(i) = self.resto.iter().position(|b| *b == b'\n') {
            let linea: Vec<u8> = self.resto.drain(..=i).collect();
            let linea = String::from_utf8_lossy(&linea);
            let linea = linea.trim_end_matches(['\r', '\n']);
            if let Some(d) = linea.strip_prefix("data:") {
                self.datos = serde_json::from_str(d.trim()).ok();
            } else if let Some(id) = linea.strip_prefix("id:") {
                self.cursor = id.trim().to_string();
            } else if linea.is_empty() {
                salida.extend(self.datos.take());
            }
        }
        salida
    }
}

struct Vista {
    http: Client,
    url: String,
    sesion: String,
    /// agente → (estado, última orden)
    agentes: HashMap<String, (String, String)>,
    hub: hub::Motor,
    en_hub: bool,
}

impl Vista {
    async fn pedir(&self, ruta: &str) -> Result<Value> {
        let r = self.http.get(format!("{}{ruta}", self.url)).timeout(Duration::from_secs(15)).send().await;
        let r = r.with_context(|| format!("Lince no responde en {}", self.url))?.error_for_status()?;
        Ok(serde_json::from_slice(&r.bytes().await?)?)
    }

    async fn mandar(&self, ruta: &str, cuerpo: Value) -> Result<(u16, String)> {
        let r = self.http.post(format!("{}{ruta}", self.url)).header("content-type", "application/json").body(cuerpo.to_string());
        let r = r.timeout(Duration::from_secs(30)).send().await.with_context(|| format!("Lince no responde en {}", self.url))?;
        Ok((r.status().as_u16(), r.text().await.unwrap_or_default()))
    }

    /// El hub parte de cero con el equipo y el nombre de la sesión actual.
    async fn preparar_hub(&mut self) {
        let nombre = self.sesiones().await.ok().and_then(|l| l.into_iter().find(|x| x["id"] == self.sesion.as_str())).map(|x| limpio(&x["nombre"]));
        self.hub.reiniciar(&nombre.unwrap_or_default());
        if let Ok(equipo) = self.pedir("/api/agentes").await {
            self.hub.equipo(&equipo);
        }
    }

    /// Pantalla alterna sin cursor: al salir, la terminal queda como estaba.
    fn entrar_hub(&mut self) {
        self.en_hub = true;
        print!("\x1b[?1049h\x1b[?25l\x1b[2J");
    }

    fn salir_hub(&mut self) {
        if std::mem::take(&mut self.en_hub) {
            println!("\x1b[0m\x1b[?25h\x1b[?1049l{GRIS}Volviste a la vista de mensajes. /hub para abrirlo de nuevo.{FIN}");
        }
    }

    async fn sesiones(&self) -> Result<Vec<Value>> {
        Ok(self.pedir("/api/sesiones").await?.as_array().cloned().unwrap_or_default())
    }

    /// Lo que cambia el dibujo del equipo.
    fn anotar(&mut self, ev: &Value) {
        match ev["t"].as_str() {
            Some("estado") => self.agentes.entry(limpio(&ev["agente"])).or_default().0 = limpio(&ev["estado"]),
            Some("orden") => self.agentes.entry(limpio(&ev["para"])).or_default().1 = corto(&limpio(&ev["texto"]), 60),
            Some("historial") => self.agentes.clear(),
            _ => {}
        }
    }

    fn fila(&self, rama: &str, a: &Value, director: bool) -> String {
        let (estado, orden) = self.agentes.get(&limpio(&a["id"])).cloned().unwrap_or_default();
        let quieto = matches!(estado.as_str(), "" | "inactivo");
        let punto = if quieto { format!("{GRIS}○{FIN}") } else { format!("{VERDE}●{FIN}") };
        let que = if quieto || director { String::new() } else { format!("  {GRIS}{orden}{FIN}") };
        let modelo = limpio(&a["modelo"]);
        let nombre = limpio(&a["nombre"]) + &if modelo.is_empty() { modelo } else { format!(" ({modelo})") };
        format!("{rama}{punto} {nombre:<40} {}{que}", if estado.is_empty() { "inactivo" } else { &estado })
    }

    async fn panel(&self) -> Result<String> {
        let (equipo, sesiones, sistemas) = (self.pedir("/api/agentes").await?, self.sesiones().await?, self.pedir("/api/sistemas").await?);
        let mut s = format!("\n{NARANJA}LINCE{FIN} {GRIS}{}{FIN}\n", self.url);
        if let Some((i, x)) = sesiones.iter().enumerate().find(|(_, x)| x["id"] == self.sesion.as_str()) {
            let estado = if x["ocupado"] == true { format!("{VERDE}trabajando{FIN}") } else { "en espera".into() };
            s += &format!("Sesión {} de {}: {} {GRIS}{}{FIN} — {estado}\n", i + 1, sesiones.len(), limpio(&x["nombre"]), limpio(&x["carpeta"]));
        }
        let vacio = vec![];
        let todos = equipo["agentes"].as_array().unwrap_or(&vacio);
        let (jefe, resto): (Vec<&Value>, Vec<&Value>) = todos.iter().filter(|a| a["activo"] != false).partition(|a| a["id"] == equipo["director"]);
        for a in &jefe {
            s += &(self.fila("", a, true) + "\n");
        }
        for (i, a) in resto.iter().enumerate() {
            s += &(self.fila(if i + 1 == resto.len() { "└─ " } else { "├─ " }, a, false) + "\n");
        }
        let sistemas = sistemas["sistemas"].as_array().cloned().unwrap_or_default();
        if !sistemas.is_empty() {
            s += "Sistemas\n";
            for x in &sistemas {
                s += &format!("   {:<24} {} {GRIS}turnos: {}{FIN}\n", limpio(&x["nombre"]), limpio(&x["fase"]), x["turnos"]);
            }
        }
        Ok(s)
    }
}

/// Escucha una sesión y reconecta sola desde donde quedó.
fn escuchar(http: Client, url: String, sesion: String, tx: mpsc::Sender<Value>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let (mut lector, mut avisado) = (LectorSse::default(), false);
        loop {
            (lector.resto, lector.datos) = (vec![], None);
            let r = http.get(format!("{url}/api/eventos?sesiones={sesion}&desde={}", lector.cursor)).send().await;
            if let Ok(r) = r.and_then(|r| r.error_for_status()) {
                avisado = false;
                let mut flujo = r.bytes_stream();
                while let Some(Ok(trozo)) = flujo.next().await {
                    for ev in lector.sumar(&trozo) {
                        if tx.send(ev).await.is_err() {
                            return;
                        }
                    }
                }
            }
            if !avisado {
                avisado = true;
                let _ = tx.send(json!({"t":"chat","de":"sistema","texto":"Sin conexión con Lince: reintento cada 3 s."})).await;
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    })
}

fn leer_teclado() -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel(16);
    std::thread::spawn(move || {
        for linea in std::io::stdin().lock().lines() {
            let Ok(linea) = linea else { break };
            if tx.blocking_send(linea).is_err() {
                break;
            }
        }
    });
    rx
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(raro) = args.iter().find(|a| *a != "estado" && *a != "hub" && !a.starts_with("http://")) {
        bail!("no entiendo «{raro}». Uso: lince-ver [estado|hub] [http://127.0.0.1:7878]\n{AYUDA}");
    }
    let url = args.iter().find(|a| a.starts_with("http://")).map_or("http://127.0.0.1:7878", |u| u.trim_end_matches('/')).to_string();
    let mut v = Vista { http: Client::builder().connect_timeout(Duration::from_secs(5)).build()?, url, sesion: String::new(), agentes: HashMap::new(), hub: hub::Motor::new(), en_hub: false };
    v.sesion = limpio(&v.sesiones().await?.first().context("Lince no tiene ninguna sesión abierta")?["id"]);

    let (tx, mut rx) = mpsc::channel(256);
    let mut oyente = escuchar(v.http.clone(), v.url.clone(), v.sesion.clone(), tx.clone());
    let solo_estado = args.iter().any(|a| a == "estado");
    let mut teclado = if solo_estado { mpsc::channel(1).1 } else { leer_teclado() };
    // Mientras llega lo anterior se guarda; a los 600 ms se muestra el final y se sigue en vivo.
    let mut antes: Option<Vec<String>> = Some(vec![]);
    let espera = || tokio::time::Instant::now() + Duration::from_millis(600);
    let mut mostrar = espera();
    let pedir_hub = args.iter().any(|a| a == "hub");
    v.preparar_hub().await;
    let mut reloj = tokio::time::interval(Duration::from_millis(120));
    loop {
        tokio::select! {
            Some(ev) = rx.recv() => {
                v.anotar(&ev);
                v.hub.evento(&ev, antes.is_none());
                if ev["t"] == "historial" {
                    (antes, mostrar) = (Some(vec![]), espera());
                } else if let Some(linea) = pintar(&ev) {
                    match antes.as_mut() {
                        Some(a) => a.push(linea),
                        None if !v.en_hub => println!("{linea}"),
                        None => {}
                    }
                }
            }
            () = tokio::time::sleep_until(mostrar), if antes.is_some() => {
                let lineas = antes.take().unwrap_or_default();
                if !solo_estado {
                    lineas[lineas.len().saturating_sub(ANTERIORES)..].iter().for_each(|l| println!("{l}"));
                }
                println!("{}", v.panel().await?);
                if solo_estado {
                    return Ok(());
                }
                println!("{GRIS}Escribe un mensaje, o /ayuda.{FIN}");
                if pedir_hub && !v.en_hub {
                    v.entrar_hub();
                }
            }
            _ = reloj.tick(), if v.en_hub => {
                v.hub.tick();
                print!("\x1b[H{}", hub::ansi(&v.hub.cuadro()));
                let _ = std::io::Write::flush(&mut std::io::stdout());
            }
            linea = teclado.recv(), if !solo_estado => {
                let Some(linea) = linea else { v.salir_hub(); return Ok(()) };
                if v.en_hub && linea.trim().is_empty() {
                    v.salir_hub();
                    continue;
                }
                match orden(&mut v, linea.trim()).await {
                    Ok(Seguir::Igual) => {}
                    Ok(Seguir::Salir) => { v.salir_hub(); return Ok(()) }
                    Ok(Seguir::Hub) => v.entrar_hub(),
                    Ok(Seguir::OtraSesion) => {
                        oyente.abort();
                        while rx.try_recv().is_ok() {} // lo de la sesión anterior
                        v.agentes.clear();
                        v.preparar_hub().await;
                        (antes, mostrar) = (Some(vec![]), espera());
                        oyente = escuchar(v.http.clone(), v.url.clone(), v.sesion.clone(), tx.clone());
                    }
                    Err(e) if v.en_hub => { v.salir_hub(); println!("{ROJO}{e:#}{FIN}") }
                    Err(e) => println!("{ROJO}{e:#}{FIN}"),
                }
            }
        }
    }
}

enum Seguir {
    Igual,
    Salir,
    Hub,
    OtraSesion,
}

async fn orden(v: &mut Vista, linea: &str) -> Result<Seguir> {
    let (palabra, resto) = linea.split_once(' ').unwrap_or((linea, ""));
    match palabra {
        "" => {}
        "/ayuda" => println!("{AYUDA}"),
        "/salir" => return Ok(Seguir::Salir),
        "/panel" => println!("{}", v.panel().await?),
        "/hub" => return Ok(Seguir::Hub),
        "/sesiones" => {
            for (i, s) in v.sesiones().await?.iter().enumerate() {
                let aqui = if s["id"] == v.sesion.as_str() { "*" } else { " " };
                println!("{aqui} {} {} {GRIS}{}{FIN}", i + 1, limpio(&s["nombre"]), limpio(&s["carpeta"]));
            }
        }
        "/sesion" => {
            let n: usize = resto.trim().parse().context("falta el número: /sesion 2")?;
            let lista = v.sesiones().await?;
            v.sesion = limpio(&n.checked_sub(1).and_then(|i| lista.get(i)).context("no hay una sesión con ese número")?["id"]);
            return Ok(Seguir::OtraSesion);
        }
        "/nueva" => {
            let (codigo, texto) = v.mandar("/api/sesiones", json!({"carpeta": resto.trim()})).await?;
            if codigo >= 300 {
                bail!("{texto}");
            }
            v.sesion = limpio(&serde_json::from_str::<Value>(&texto)?["id"]);
            return Ok(Seguir::OtraSesion);
        }
        "/cancelar" => match v.mandar(&format!("/api/sesiones/{}/cancelar", v.sesion), json!({})).await?.0 {
            409 => println!("No había nada en curso."),
            c if c >= 300 => bail!("no se pudo cancelar (código {c})"),
            _ => {}
        },
        p if p.starts_with('/') => println!("No conozco {p}. Prueba /ayuda."),
        _ => {
            let (codigo, texto) = v.mandar(&format!("/api/sesiones/{}/mensaje", v.sesion), json!({"texto": linea})).await?;
            if codigo >= 300 {
                bail!("el mensaje no se envió (código {codigo}) {texto}");
            }
        }
    }
    Ok(Seguir::Igual)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_evento_partido_en_trozos_llega_entero() {
        let texto = "id: s:1:7\ndata: {\"t\":\"chat\",\"texto\":\"ñandú\"}\n\n: vivo\n\n";
        let corte = texto.find('ñ').unwrap() + 1; // en medio de la ñ
        let mut l = LectorSse::default();
        assert!(l.sumar(&texto.as_bytes()[..corte]).is_empty());
        let evs = l.sumar(&texto.as_bytes()[corte..]);
        assert_eq!(evs.len(), 1);
        assert_eq!((evs[0]["texto"].as_str(), l.cursor.as_str()), (Some("ñandú"), "s:1:7"));
    }

    #[test]
    fn un_agente_no_puede_mandar_codigos_a_la_terminal() {
        let p = pintar(&json!({"t":"chat","de":"otro","texto":"hola\u{1b}[2J\u{7}\u{9b}31m"})).unwrap();
        assert_eq!(p, format!("{GRIS}hola[2J31m{FIN}"));
    }

    #[test]
    fn lo_que_no_aporta_no_se_pinta() {
        assert!(pintar(&json!({"t":"gasto"})).is_none() && pintar(&json!({})).is_none());
        assert!(pintar(&json!({"t":"resultado","de":"x","orden_id":3,"ok":false,"resumen":"falló"})).unwrap().contains("✗ x [3]"));
    }
}
