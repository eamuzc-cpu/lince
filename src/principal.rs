//! Ventana propia (tao + WebView2) sin marco: la barra de título la pinta la UI y le habla por `window.ipc`.
//! tao ocupa el hilo principal; el servidor sigue en los hilos de tokio.
//! La vista previa muestra contenido ajeno: solo se aceptan órdenes y navegación del origen exacto de Lince.
use crate::{Compartido, prefs::Geometria, registro};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{Mutex, PoisonError},
};
use tao::{
    dpi::{PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy},
    window::{Icon, ResizeDirection, Window, WindowBuilder},
};
use tokio::runtime::Runtime;
use url::Url;
use wry::{DragDropEvent, NewWindowResponse, WebContext, WebView, WebViewBuilder};

/// Id del recurso de ícono que incrusta `build.rs`.
#[cfg(windows)]
const ICONO: u16 = 1;
const FONDO: (u8, u8, u8, u8) = (11, 13, 14, 255); // #0B0D0E: sin destello blanco antes de cargar
const MINIMO: (u32, u32) = (900, 600);
const INICIAL: (u32, u32) = (1360, 860);

/// Lo que se le puede pedir al hilo de la ventana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orden {
    Minimizar,
    Maximizar,
    Cerrar,
    Arrastrar,
    Redimensionar(ResizeDirection),
    /// La UI recién cargó: decirle si está maximizada.
    Estado,
    /// Otra instancia de Lince pidió traer esta al frente.
    Enfocar,
    /// El servidor HTTP se detuvo.
    Salir,
    /// Hay un guion pendiente de ejecutar en la UI (archivos arrastrados).
    Guion,
    /// Llegó algo para ti (un informe): la barra de tareas parpadea si Lince no está al frente.
    Atencion,
}

static PROXY: Mutex<Option<EventLoopProxy<Orden>>> = Mutex::new(None);

/// Manda una orden a la ventana propia. `false` si no hay (modo Edge o `--sin-ventana`).
pub fn enviar(o: Orden) -> bool {
    PROXY.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(|p| p.send_event(o).is_ok())
}

static GUIONES: Mutex<Vec<String>> = Mutex::new(Vec::new());

const MAX_CONTENIDO: u64 = 200 * 1024;

// ---------- decisiones puras ----------

/// Llamada a `window.__soltar` con lo que se arrastra. Con Shift al soltar, un .md/.txt va además con su contenido.
pub fn guion_soltar(fase: &str, rutas: &[PathBuf], shift: bool) -> String {
    let rutas: Vec<Value> = rutas
        .iter()
        .map(|p| {
            let nombre = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let mut v = json!({"ruta": p.to_string_lossy(), "nombre": nombre, "dir": p.is_dir()});
            let texto = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("txt"));
            if fase == "suelta" && shift && texto && std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() <= MAX_CONTENIDO)
                && let Ok(c) = std::fs::read_to_string(p)
            {
                v["contenido"] = json!(c);
            }
            v
        })
        .collect();
    // JSON es un literal de JS válido: nada de la ruta puede salirse de él.
    format!("window.__soltar?.({})", json!({"fase": fase, "shift": shift, "rutas": rutas}))
}

fn shift_pulsado() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
        // SAFETY: sin punteros. El bit alto indica que la tecla está pulsada ahora, aunque el foco sea de otra ventana.
        unsafe { GetAsyncKeyState(i32::from(VK_SHIFT)) < 0 }
    }
    #[cfg(not(windows))]
    false
}

/// Mensajes que acepta el IPC; cualquier otro se ignora. Izquierda, derecha y abajo los redimensiona Windows
/// (quedan fuera del área cliente por la sombra); arriba el WebView tapa el borde, así que lo pide la UI.
pub fn orden_ipc(msg: &str) -> Option<Orden> {
    Some(match msg {
        "minimizar" => Orden::Minimizar,
        "maximizar" => Orden::Maximizar,
        "cerrar" => Orden::Cerrar,
        "arrastrar" => Orden::Arrastrar,
        "estado" => Orden::Estado,
        "borde:n" => Orden::Redimensionar(ResizeDirection::North),
        "borde:ne" => Orden::Redimensionar(ResizeDirection::NorthEast),
        "borde:no" => Orden::Redimensionar(ResizeDirection::NorthWest),
        _ => return None,
    })
}

/// `uri` es de la propia UI: mismo esquema, host loopback y puerto exacto.
pub fn origen_lince(uri: &str, puerto: u16) -> bool {
    Url::parse(uri).is_ok_and(|u| {
        u.scheme() == "http"
            && matches!(u.host_str(), Some("127.0.0.1" | "localhost"))
            && u.port_or_known_default() == Some(puerto)
            && u.username().is_empty()
            && u.password().is_none()
    })
}

/// La URL (normalizada) si se puede abrir en el navegador del usuario: solo http y https.
pub fn url_externa(uri: &str) -> Option<String> {
    Url::parse(uri).ok().filter(|u| matches!(u.scheme(), "http" | "https")).map(Into::into)
}

/// Área de un monitor: (x, y, ancho, alto) en píxeles físicos.
pub type Area = (i32, i32, u32, u32);

/// Dónde abrir: lo guardado si su barra de título se ve en algún monitor; si no, centrada en el primero.
pub fn colocar_ventana(guardada: Option<Geometria>, monitores: &[Area]) -> Geometria {
    let maximizada = guardada.is_some_and(|g| g.maximizada);
    if let Some(g) = guardada {
        let (ancho, alto) = (g.ancho.clamp(MINIMO.0, 16_000), g.alto.clamp(MINIMO.1, 16_000));
        // Al menos 100×20 px de la franja superior dentro de un monitor, para poder agarrarla.
        let visible = monitores.iter().any(|&(x, y, w, h)| {
            let solapa = |a: i64, la: i64, b: i64, lb: i64| (a + la).min(b + lb) - a.max(b);
            solapa(g.x.into(), ancho.into(), x.into(), w.into()) >= 100 && solapa(g.y.into(), 40, y.into(), h.into()) >= 20
        });
        if visible {
            return Geometria { ancho, alto, ..g };
        }
    }
    let (x, y, w, h) = monitores.first().copied().unwrap_or((0, 0, 1920, 1080));
    let (ancho, alto) = (INICIAL.0.min(w), INICIAL.1.min(h.saturating_sub(48)));
    Geometria { x: x + ((w - ancho) / 2) as i32, y: y + (h.saturating_sub(alto) / 2) as i32, ancho, alto, maximizada }
}

// ---------- ventana ----------

fn abrir_fuera(uri: &str) {
    let Some(url) = url_externa(uri) else { return };
    // `explorer.exe` pasa la URL al shell que ya corre: el navegador nace fuera del Job Object y no muere con Lince.
    // Sin cmd de por medio (un «&» no se vuelve otra orden). Va entre comillas para que no parta el query;
    // la URL normalizada nunca lleva una comilla.
    let mut orden = std::process::Command::new("explorer.exe");
    #[cfg(windows)]
    std::os::windows::process::CommandExt::raw_arg(&mut orden, format!("\"{url}\""));
    #[cfg(not(windows))]
    orden.arg(&url);
    if let Err(e) = orden.spawn() {
        registro(&format!("no se pudo abrir el navegador: {e}"));
    }
}

#[cfg(windows)]
fn con_estilo_windows(b: WindowBuilder) -> WindowBuilder {
    use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
    let icono = |lado| Icon::from_resource(ICONO, Some(PhysicalSize::new(lado, lado))).ok();
    b.with_undecorated_shadow(true).with_window_icon(icono(32)).with_taskbar_icon(icono(256))
}

#[cfg(not(windows))]
fn con_estilo_windows(b: WindowBuilder) -> WindowBuilder {
    b
}

pub struct Principal {
    bucle: EventLoop<Orden>,
    ventana: Window,
    web: WebView,
    contexto: WebContext,
    geometria: Geometria,
}

/// Crea la ventana y su WebView. Si falla (sin WebView2), quien llama vuelve al modo Edge.
pub fn crear(est: &Compartido, url: &str) -> Result<Principal> {
    let version = wry::webview_version().context("WebView2 no está instalado")?;
    let bucle = EventLoopBuilder::<Orden>::with_user_event().build();
    let primario = bucle.primary_monitor();
    let mut monitores: Vec<Area> = primario
        .into_iter()
        .chain(bucle.available_monitors())
        .map(|m| (m.position().x, m.position().y, m.size().width, m.size().height))
        .collect();
    monitores.dedup();
    let geometria = colocar_ventana(est.prefs().ventana, &monitores);
    let ventana = con_estilo_windows(
        WindowBuilder::new()
            .with_title("Lince")
            .with_decorations(false)
            .with_background_color(FONDO)
            .with_min_inner_size(PhysicalSize::new(MINIMO.0, MINIMO.1))
            .with_inner_size(PhysicalSize::new(geometria.ancho, geometria.alto))
            .with_position(PhysicalPosition::new(geometria.x, geometria.y))
            .with_maximized(geometria.maximizada),
    )
    .build(&bucle)
    .context("no se pudo crear la ventana")?;

    // Perfil propio: no comparte nada con el Edge del usuario.
    let mut contexto = WebContext::new(Some(est.orq.join("memoria").join("webview2")));
    let puerto = est.cfg.servidor.puerto;
    // El Lince del servidor (túnel SSH) se abre en esta misma ventana si hay un servidor configurado.
    let tunel = crate::tunel::destino(est).map(|_| crate::tunel::PUERTO);
    let es_servidor = move |uri: &str| tunel.is_some_and(|p| origen_lince(uri, p));
    let proxy = bucle.create_proxy();
    let proxy_soltar = bucle.create_proxy();
    let constructor = WebViewBuilder::new_with_web_context(&mut contexto)
        .with_url(url)
        .with_background_color(FONDO)
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |req| {
            // Solo mover, minimizar, maximizar y cerrar la ventana: también desde la página del servidor.
            let uri = req.uri().to_string();
            if (origen_lince(&uri, puerto) || es_servidor(&uri))
                && let Some(o) = orden_ipc(req.body())
            {
                // Falla solo si la ventana ya se está cerrando.
                let _ = proxy.send_event(o);
            }
        })
        .with_navigation_handler(move |uri| {
            let propia = uri == "about:blank" || origen_lince(&uri, puerto) || es_servidor(&uri);
            if !propia {
                abrir_fuera(&uri);
            }
            propia
        })
        .with_new_window_req_handler(|uri, _| {
            abrir_fuera(&uri);
            NewWindowResponse::Deny
        })
        // WebView2 no da la ruta de un archivo soltado: se recibe aquí. En Windows esto anula el drag & drop de HTML5,
        // por eso la UI reordena con eventos de puntero.
        .with_drag_drop_handler(move |e| {
            let guion = match e {
                DragDropEvent::Enter { paths, .. } if !paths.is_empty() => guion_soltar("entra", &[], false),
                // B7: con la posición (píxeles físicos) la UI sabe si soltaste sobre el panel de archivos.
                DragDropEvent::Drop { paths, position } => format!("window.__soltarEn=[{},{}];{}", position.0, position.1, guion_soltar("suelta", &paths, shift_pulsado())),
                DragDropEvent::Leave => guion_soltar("sale", &[], false),
                _ => return true,
            };
            GUIONES.lock().unwrap_or_else(PoisonError::into_inner).push(guion);
            // Falla solo si la ventana ya se está cerrando.
            let _ = proxy_soltar.send_event(Orden::Guion);
            true
        });
    // Sin atajos de navegador (F5, Ctrl+P, Ctrl+W…): quedan para Lince.
    #[cfg(windows)]
    let constructor = wry::WebViewBuilderExtWindows::with_browser_accelerator_keys(constructor, false);
    // Lince anima aunque Windows tenga apagados los «Efectos de animación» (la opción «Reducir movimiento» de Lince sigue mandando).
    // Las features deshabilitadas son las que wry pone por defecto: al fijar argumentos propios hay que repetirlas.
    #[cfg(windows)]
    let constructor = wry::WebViewBuilderExtWindows::with_additional_browser_args(
        constructor,
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --force-prefers-no-reduced-motion",
    );
    let web = constructor.build(&ventana).context("no se pudo crear el WebView2")?;
    *PROXY.lock().unwrap_or_else(PoisonError::into_inner) = Some(bucle.create_proxy());
    registro(&format!("ventana propia con WebView2 {version}"));
    Ok(Principal { bucle, ventana, web, contexto, geometria })
}

/// Recuerda tamaño y posición, cierra el WebView y sale: el Job Object se lleva a todos los hijos.
fn cerrar(rt: &Runtime, est: &Compartido, ventana: &Window, web: &mut Option<WebView>, geometria: Geometria, motivo: &str) -> ! {
    ventana.set_visible(false);
    let mut p = est.prefs();
    p.ventana = Some(geometria);
    if let Err(e) = rt.block_on(est.guardar_prefs(p)) {
        registro(&format!("no se pudo recordar la ventana: {e}"));
    }
    drop(web.take());
    // WebView2 guarda el localStorage al cerrarse: se le da un momento antes de que el Job lo mate.
    std::thread::sleep(std::time::Duration::from_millis(600));
    crate::salir(motivo)
}

impl Principal {
    /// Corre el bucle de eventos en este hilo (el principal) hasta que se cierra la ventana.
    pub fn correr(self, rt: Runtime, est: Compartido) -> ! {
        let Principal { bucle, ventana, web, contexto, mut geometria } = self;
        let mut web = Some(web);
        let mut maximizada = geometria.maximizada;
        bucle.run(move |evento, _, flujo| {
            let _vivo = &contexto; // el contexto debe vivir tanto como el WebView
            *flujo = ControlFlow::Wait;
            let avisar = |web: &Option<WebView>, max: bool| {
                if let Some(w) = web
                    && let Err(e) = w.evaluate_script(&format!("window.__ventana?.({max})"))
                {
                    registro(&format!("no se pudo avisar a la UI: {e}"));
                }
            };
            match evento {
                Event::WindowEvent { event: WindowEvent::CloseRequested, .. } | Event::UserEvent(Orden::Cerrar) => {
                    cerrar(&rt, &est, &ventana, &mut web, geometria, "se cerró la ventana")
                }
                Event::UserEvent(Orden::Salir) => cerrar(&rt, &est, &ventana, &mut web, geometria, "el servidor se detuvo"),
                Event::WindowEvent { event: WindowEvent::Moved(_) | WindowEvent::Resized(_), .. } => {
                    let (max, min) = (ventana.is_maximized(), ventana.is_minimized());
                    if min {
                        return; // minimizada da posiciones fuera de la pantalla
                    }
                    geometria.maximizada = max;
                    if !max && let Ok(p) = ventana.outer_position() {
                        let t = ventana.inner_size();
                        (geometria.x, geometria.y, geometria.ancho, geometria.alto) = (p.x, p.y, t.width, t.height);
                    }
                    if max != maximizada {
                        maximizada = max;
                        avisar(&web, max);
                    }
                }
                Event::UserEvent(o) => {
                    let arrastre = match o {
                        Orden::Minimizar => {
                            ventana.set_minimized(true);
                            Ok(())
                        }
                        Orden::Maximizar => {
                            ventana.set_maximized(!ventana.is_maximized());
                            Ok(())
                        }
                        Orden::Arrastrar => ventana.drag_window(),
                        Orden::Redimensionar(d) => ventana.drag_resize_window(d),
                        Orden::Estado => {
                            avisar(&web, maximizada);
                            Ok(())
                        }
                        Orden::Enfocar => {
                            ventana.set_minimized(false);
                            ventana.set_focus();
                            Ok(())
                        }
                        Orden::Guion => {
                            let guiones = std::mem::take(&mut *GUIONES.lock().unwrap_or_else(PoisonError::into_inner));
                            // Las rutas (y el texto) de lo que arrastras solo van a la página del PC, nunca a la del servidor.
                            if let Some(w) = &web
                                && w.url().is_ok_and(|u| origen_lince(&u, est.cfg.servidor.puerto))
                            {
                                for g in guiones {
                                    if let Err(e) = w.evaluate_script(&g) {
                                        registro(&format!("no se pudo entregar el arrastre a la UI: {e}"));
                                    }
                                }
                            }
                            Ok(())
                        }
                        Orden::Atencion => {
                            if !ventana.is_focused() {
                                ventana.request_user_attention(Some(tao::window::UserAttentionType::Informational));
                            }
                            Ok(())
                        }
                        Orden::Cerrar | Orden::Salir => Ok(()), // ya tratadas arriba
                    };
                    if let Err(e) = arrastre {
                        registro(&format!("la ventana no pudo cumplir {o:?}: {e}"));
                    }
                }
                _ => {}
            }
        })
    }
}

#[cfg(test)]
#[path = "principal_tests.rs"]
mod tests;
