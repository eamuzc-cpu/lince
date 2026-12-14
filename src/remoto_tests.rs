//! Pruebas de la puerta (`puerta`): fotografía de lo local (igual que siempre), lo remoto por la tailnet con token de
//! dispositivo y lo remoto bloqueado; y del emparejamiento (códigos de un solo uso y solo la huella en disco).
use super::*;
use axum::{Router, middleware, routing::any};
use std::path::Path;

/// Carpeta temporal única por test, bajo `std::env::temp_dir()`.
fn temp_dir(test: &str) -> PathBuf {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-remoto-{test}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// Sin Tailscale de verdad: la app móvil no lo necesita para emparejar.
fn sin_tailscale() -> Cli {
    Cli { exe: PathBuf::from("no-existe") }
}

/// Un `Remoto` con su carpeta propia (y su `dispositivos.json` dentro).
fn remoto_de_prueba(nombre: &str) -> (PathBuf, Arc<Remoto>) {
    let dir = temp_dir(nombre);
    let remoto = Arc::new(Remoto::cargar(dir.join("dispositivos.json"), sin_tailscale()));
    (dir, remoto)
}

/// Handlers dummy: la puerta responde antes; si pasa, esto es un 200 "ok".
async fn ok() -> &'static str {
    "ok"
}

/// Los MISMOS patrones de ruta que `src/main.rs` (los que prueban estas pruebas).
fn servidor(puerto: u16, remoto: Arc<Remoto>) -> Router {
    Router::new()
        .route("/", any(ok))
        .route("/movil", any(ok))
        .route("/movil/ping", any(ok))
        .route("/movil/emparejar", any(ok))
        .route("/movil/manifest.webmanifest", any(ok))
        .route("/.well-known/assetlinks.json", any(ok))
        .route("/api/sesiones", any(ok))
        .route("/api/sesiones/{id}", any(ok))
        .route("/api/sesiones/{id}/mensaje", any(ok))
        .route("/api/sesiones/{id}/dev/iniciar", any(ok))
        .route("/api/sesiones/{id}/dev/reiniciar", any(ok))
        .route("/api/config", any(ok))
        .route("/api/config/{seccion}", any(ok))
        .route("/api/config-reset/{seccion}", any(ok))
        .route("/api/config-externa", any(ok))
        .route("/api/config/agentes", any(ok))
        .route("/api/config/agentes/{id}", any(ok))
        .route("/api/config/agentes/{id}/probar", any(ok))
        .route("/api/config/agentes-orden", any(ok))
        .route("/api/config/acciones/abrir", any(ok))
        .route("/api/config/acciones/importar", any(ok))
        .route("/api/config/acciones/exportar", any(ok))
        .route("/api/rsvp/abrir", any(ok))
        .route("/api/rsvp/cerrar", any(ok))
        .route("/api/ventana/enfocar", any(ok))
        .route("/api/cuentas", any(ok))
        .route("/api/cuentas/{id}", any(ok))
        .route("/api/cuentas/{id}/iniciar-sesion", any(ok))
        .route("/api/saldos/deepseek", any(ok))
        .route("/api/saldos/deepseek/{id}", any(ok))
        .route("/api/mcp/asignar", any(ok))
        .route("/api/sesiones/{id}/constelacion/memoria", any(ok))
        .route("/api/constelacion/mcp", any(ok))
        .route("/api/constelacion/notas", any(ok))
        .route("/api/movil/cerebro/{sector}", any(ok))
        .route("/api/movil/nota", any(ok))
        .route("/api/movil/sistemas", any(ok))
        .route("/api/movil/sistemas/{id}", any(ok))
        .route("/api/movil/sistemas/{id}/{accion}", any(ok))
        .route("/api/constelacion/enlazar", any(ok))
        .route("/api/constelacion/obsidian", any(ok))
        .route("/api/sistemas", any(ok))
        .route("/api/sistemas/apagar", any(ok))
        .route("/api/sistemas/{id}", any(ok))
        .route("/api/sistemas/{id}/chequeo", any(ok))
        .route("/api/sistemas/{id}/diff", any(ok))
        .route("/api/sistemas/{id}/plan-revertir", any(ok))
        .route("/api/sistemas/importar", any(ok))
        .route("/api/importables", any(ok))
        .route("/api/sesiones/{id}/borrador", any(ok))
        .route("/api/sesiones/{id}/duelo", any(ok))
        .route("/api/sesiones/{id}/duelo/{duelo}", any(ok))
        .route("/api/sesiones/{id}/duelo/{duelo}/aplicar", any(ok))
        .route("/api/sistemas/{id}/{accion}", any(ok))
        .route("/api/fs/crear", any(ok))
        .route("/api/sesiones/{id}/ide/terminal", any(ok))
        .route("/api/ide/externo", any(ok))
        .route("/api/sesiones/{id}/ide/buscar", any(ok))
        .route("/api/sesiones/{id}/ide/version", any(ok))
        .route("/api/movil/estado", any(ok))
        .route("/api/movil/yo", any(ok))
        .route("/api/movil/ajustes", any(ok))
        .route("/api/movil/vincular", any(ok))
        .route("/api/movil/dispositivos/{id}", any(ok))
        .route("/api/movil/dispositivos/{id}/editar", any(ok))
        .route("/api/movil/codigo/{id}", any(ok))
        .route("/api/movil/codigo/{id}/buscar", any(ok))
        .route("/api/movil/codigo/{id}/archivo", any(ok))
        .route("/api/movil/codigo/{id}/anterior", any(ok))
        .route("/api/sesiones/{id}/archivos", any(ok))
        .route("/api/movil/tailscale/login", any(ok))
        .layer(middleware::from_fn_with_state(Puerta { puerto, remoto }, puerta))
}

/// Un Lince escuchando en `127.0.0.1:0` (el puerto real va en `Puerta`, como en `main.rs`).
struct Banco {
    base: String,
    puerto: u16,
    remoto: Arc<Remoto>,
    _dir: PathBuf,
}

impl Banco {
    fn url(&self, ruta: &str) -> String {
        format!("{}{ruta}", self.base)
    }

    fn encender(&self) {
        self.remoto.ajustar(true, false).unwrap();
    }

    /// Acceso encendido, MagicDNS puesto y un token recién emparejado. Devuelve `(token, id)`.
    fn tailnet(&self) -> (String, String) {
        self.remoto.diag.lock().unwrap().dns = "pc.tail.ts.net".into();
        self.encender();
        let token = self.remoto.canjear(&self.remoto.nuevo_codigo().unwrap(), "n", "m").unwrap();
        let id = self.remoto.valido(&token).unwrap();
        (token, id)
    }

    fn cabeceras_tailnet(&self, token: &str) -> Vec<(&'static str, String)> {
        vec![("host", "pc.tail.ts.net".to_string()), ("authorization", format!("Bearer {token}"))]
    }
}

async fn arrancar(nombre: &str) -> Banco {
    let (dir, remoto) = remoto_de_prueba(nombre);
    let escucha = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let puerto = escucha.local_addr().unwrap().port();
    let app = servidor(puerto, remoto.clone());
    tokio::spawn(async move { axum::serve(escucha, app).await.unwrap() });
    Banco { base: format!("http://127.0.0.1:{puerto}"), puerto, remoto, _dir: dir }
}

async fn pedir(metodo: Method, url: &str, cabeceras: &[(&str, String)]) -> reqwest::Response {
    let mut p = reqwest::Client::new().request(metodo, url);
    for (nombre, valor) in cabeceras {
        p = p.header(*nombre, valor);
    }
    p.send().await.expect("el servidor de prueba no respondió")
}

fn cache(r: &reqwest::Response) -> Option<String> {
    r.headers().get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok()).map(str::to_string)
}

// ---------- la puerta ----------

#[tokio::test]
async fn sin_token_desde_la_tailnet_da_401() {
    let b = arrancar("sin-token").await;
    b.encender();
    let login = [("tailscale-user-login", "ana@example.com".to_string())];
    for ruta in ["/movil", "/api/sesiones", "/no-existe"] {
        let r = pedir(Method::GET, &b.url(ruta), &login).await;
        assert_eq!(r.status().as_u16(), 401, "{ruta} sin token debería pedir el token");
    }
}

#[tokio::test]
async fn con_x_forwarded_for_y_host_loopback_sin_token_da_401() {
    // Un equipo con etiquetas no trae `Tailscale-User-Login`, pero sí `X-Forwarded-For`: es remoto igual.
    let b = arrancar("equipo-con-etiquetas").await;
    b.encender();
    let r = pedir(Method::GET, &b.url("/api/sesiones"), &[("x-forwarded-for", "100.64.0.9".to_string())]).await;
    assert_eq!(r.status().as_u16(), 401);
}

#[tokio::test]
async fn el_host_tiene_que_ser_el_de_la_tailnet() {
    let b = arrancar("host").await;
    let _ = b.tailnet();
    let tailnet = [("host", "pc.tail.ts.net".to_string())];

    let r = pedir(Method::GET, &b.url("/api/sesiones"), &tailnet).await;
    assert_eq!(r.status().as_u16(), 401, "el Host de la tailnet sin token: 401");

    let r = pedir(Method::GET, &b.url("/api/sesiones"), &[("host", "evil.com".to_string())]).await;
    assert_eq!(r.status().as_u16(), 403, "un Host ajeno es DNS-rebinding: 403");

    b.remoto.ajustar(false, false).unwrap();
    let r = pedir(Method::GET, &b.url("/api/sesiones"), &tailnet).await;
    assert_eq!(r.status().as_u16(), 503, "con el acceso móvil apagado: 503 (la app reintenta; 401 es lo que significa «revocado»)");
}

#[tokio::test]
async fn token_revocado_o_inventado_da_401() {
    let b = arrancar("revocado").await;
    let (token, id) = b.tailnet();
    let cab = b.cabeceras_tailnet(&token);

    let r = pedir(Method::GET, &b.url("/api/sesiones"), &cab).await;
    assert_eq!(r.status().as_u16(), 200, "el token recién emparejado vale");

    assert!(b.remoto.revocar(&id).unwrap());
    let r = pedir(Method::GET, &b.url("/api/sesiones"), &cab).await;
    assert_eq!(r.status().as_u16(), 401, "un token revocado ya no vale");

    let inventado = b.cabeceras_tailnet("token-que-nadie-emitio");
    let r = pedir(Method::GET, &b.url("/api/sesiones"), &inventado).await;
    assert_eq!(r.status().as_u16(), 401, "un token inventado no vale");
}

#[tokio::test]
async fn el_token_vale_por_cookie_y_por_bearer() {
    let b = arrancar("token").await;
    let (token, _) = b.tailnet();
    let formas = [("cookie", format!("{COOKIE}={token}")), ("authorization", format!("Bearer {token}"))];

    for (nombre, valor) in formas {
        let cab = [("host", "pc.tail.ts.net".to_string()), (nombre, valor)];
        let r = pedir(Method::GET, &b.url("/api/sesiones"), &cab).await;
        assert_eq!(r.status().as_u16(), 200, "GET /api/sesiones por {nombre}");
        let r = pedir(Method::POST, &b.url("/api/sesiones/s1/mensaje"), &cab).await;
        assert_eq!(r.status().as_u16(), 200, "POST /api/sesiones/{{id}}/mensaje por {nombre}");
    }
}

#[tokio::test]
async fn yo_pide_token_y_con_token_responde_get_y_delete() {
    let b = arrancar("yo").await;
    let (token, _) = b.tailnet();
    let url = b.url("/api/movil/yo");

    let sin_token = [("host", "pc.tail.ts.net".to_string())];
    for metodo in [Method::GET, Method::DELETE] {
        let r = pedir(metodo.clone(), &url, &sin_token).await;
        assert_eq!(r.status().as_u16(), 401, "{metodo} /api/movil/yo sin token debería pedir el token");
    }

    let con_token = b.cabeceras_tailnet(&token);
    for metodo in [Method::GET, Method::DELETE] {
        let r = pedir(metodo.clone(), &url, &con_token).await;
        assert_eq!(r.status().as_u16(), 200, "{metodo} /api/movil/yo con token debería responder");
    }
}

#[tokio::test]
async fn los_cerebros_piden_token_y_revocarlo_corta() {
    let b = arrancar("cerebros").await;
    let (token, id) = b.tailnet();
    let rutas = ["/api/movil/cerebro/archivos", "/api/movil/cerebro/memoria", "/api/movil/cerebro/historial", "/api/movil/cerebro/mcp", "/api/movil/nota"];
    let (sin, con) = ([("host", "pc.tail.ts.net".to_string())], b.cabeceras_tailnet(&token));
    for ruta in rutas {
        assert_eq!(pedir(Method::GET, &b.url(ruta), &sin).await.status().as_u16(), 401, "{ruta} sin token");
        assert_eq!(pedir(Method::GET, &b.url(ruta), &con).await.status().as_u16(), 200, "{ruta} con token");
    }
    assert!(b.remoto.revocar(&id).unwrap());
    for ruta in rutas {
        assert_eq!(pedir(Method::GET, &b.url(ruta), &con).await.status().as_u16(), 401, "{ruta} revocado");
    }
}

#[test]
fn leer_notas_viene_encendido_tambien_con_un_archivo_antiguo() {
    let viejo: crate::remoto::Datos = serde_json::from_str(r#"{"activo":true,"dispositivos":[]}"#).unwrap();
    assert!(!viejo.bloquear_notas);
    let (_, remoto) = remoto_de_prueba("notas");
    assert!(remoto.leer_notas(), "de fábrica, encendido");
    remoto.permitir_notas(false).unwrap();
    assert!(!remoto.leer_notas());
}

/// Los E2E móviles corren desde el PC (loopback), donde no se mira `REMOTAS`: aquí se comprueba que cada `/api/…` que pide la
/// app del teléfono esté permitida, o en el teléfono real daría 403.
#[test]
fn los_modulos_3d_del_escritorio_se_sirven_al_telefono() {
    let patrones = crate::remoto::patrones_remotos("GET");
    let fuentes = [include_str!("../ui/movil/escena.js"), include_str!("../ui/hijos.js"), include_str!("../ui/sistema-solar.js"), include_str!("../ui/lanzamiento.js"), include_str!("../ui/sonda.js"), include_str!("../ui/asteroides.js"), include_str!("../ui/motas3d.js")];
    let mut vistos = 0;
    for f in fuentes {
        for marca in ["from '/", "import('/"] {
            for (i, _) in f.match_indices(marca) {
                let ruta = f[i + marca.len() - 1..].split('\'').next().unwrap();
                if ruta.starts_with("/movil/") {
                    continue; // los propios de la app van por la ruta pública /movil
                }
                vistos += 1;
                assert!(patrones.iter().any(|p| *p == ruta), "«{ruta}» no está en REMOTAS");
                assert!(include_str!("../ui/movil/sw.js").contains(ruta), "«{ruta}» falta en la copia sin conexión");
            }
        }
    }
    assert!(vistos >= 6, "solo vi {vistos} módulos");
}
#[test]
fn todo_lo_que_pide_la_app_movil_esta_permitido() {
    let fuentes = [include_str!("../ui/movil/movil.js"), include_str!("../ui/movil/escena.js"), include_str!("../ui/movil/ajustes.js"), include_str!("../ui/movil/cerebros.js"), include_str!("../ui/movil/agentes.js"), include_str!("../ui/movil/codigo.js")];
    let patrones: Vec<&str> = ["GET", "POST", "PUT", "DELETE"].iter().flat_map(|m| crate::remoto::patrones_remotos(m)).collect();
    let casa = |ruta: &str, patron: &str| {
        let (r, p): (Vec<&str>, Vec<&str>) = (ruta.split('/').collect(), patron.split('/').collect());
        r.len() == p.len() && r.iter().zip(&p).all(|(a, b)| a == b || b.starts_with('{') || a.starts_with('$'))
    };
    let mut vistas = 0;
    for f in fuentes {
        for (i, _) in f.match_indices("/api/") {
            // Cada `${…}` se reduce a `$` (un segmento cualquiera) y el literal acaba en la comilla o en la consulta.
            let (mut literal, mut resto) = (String::new(), f[i..].chars());
            while let Some(c) = resto.next() {
                match c {
                    '\'' | '"' | '`' | '?' | ' ' | ')' => break,
                    '$' => {
                        let expresion: String = resto.by_ref().take_while(|&x| x != '}').collect();
                        // `url(resto)`: lo que se le pasa se ve en cada llamada.
                        literal.push_str(if expresion == "{resto" { "RESTO" } else { "$" });
                    }
                    c => literal.push(c),
                }
            }
            if literal.ends_with("RESTO") {
                continue;
            }
            vistas += 1;
            assert!(patrones.iter().any(|p| casa(&literal, p)), "«{literal}» no está en REMOTAS");
        }
    }
    assert!(vistas > 15, "solo vi {vistas} rutas: ¿cambió la forma de pedirlas?");
}

#[test]
fn un_dispositivo_de_antes_sigue_vinculado_y_sin_permiso_para_editar() {
    let dir = temp_dir("antiguo");
    let ruta = dir.join("dispositivos.json");
    let hash = huella("t");
    std::fs::write(&ruta, format!(r#"{{"activo":true,"dispositivos":[{{"id":"d1","nombre":"n","modelo":"m","hash":"{hash}","creado":1,"visto":{}}}]}}"#, crate::memoria::unix_secs())).unwrap();
    let r = Remoto::cargar(ruta, sin_tailscale());
    assert_eq!(r.valido("t").as_deref(), Some("d1"), "actualizar Lince no desvincula el teléfono");
    assert!(!r.puede_editar("d1"));
}

#[tokio::test]
async fn guardar_codigo_pide_el_permiso_de_ese_dispositivo() {
    let b = arrancar("editar").await;
    let (token, id) = b.tailnet();
    let (url, cab) = (b.url("/api/movil/codigo/s1/archivo"), b.cabeceras_tailnet(&token));
    let guarda = || async { pedir(Method::PUT, &url, &cab).await.status().as_u16() };
    for r in ["", "/buscar?q=ab", "/archivo?ruta=a", "/anterior?ruta=a"] {
        let u = b.url(&format!("/api/movil/codigo/s1{r}"));
        assert_eq!(pedir(Method::GET, &u, &cab).await.status().as_u16(), 200, "leer «{r}» no pide permiso");
        assert_eq!(pedir(Method::GET, &u, &[("host", "pc.tail.ts.net".to_string())]).await.status().as_u16(), 401, "«{r}» sin token");
    }
    assert_eq!(guarda().await, 403, "de fábrica, apagado");
    assert!(b.remoto.permitir_edicion(&id, true).unwrap());
    assert_eq!(guarda().await, 200);
    let otro = b.remoto.canjear(&b.remoto.nuevo_codigo().unwrap(), "otro", "m").unwrap();
    assert_eq!(pedir(Method::PUT, &url, &b.cabeceras_tailnet(&otro)).await.status().as_u16(), 403, "el permiso es de un solo dispositivo");
    b.remoto.permitir_edicion(&id, false).unwrap();
    assert_eq!(guarda().await, 403, "apagarlo en el PC corta al instante");
    assert!(!b.remoto.permitir_edicion("nadie", true).unwrap());
}

#[tokio::test]
async fn cada_ruta_bloqueada_responde_403() {
    let b = arrancar("bloqueadas").await;
    let (token, _) = b.tailnet();
    let cab = b.cabeceras_tailnet(&token);

    // (método, patrón de `main.rs`, ruta concreta para pegarle)
    let filas: Vec<(Method, &str, &str)> = vec![
        (Method::POST, "/api/config/acciones/abrir", "/api/config/acciones/abrir"),
        (Method::POST, "/api/config/acciones/importar", "/api/config/acciones/importar"),
        (Method::GET, "/api/config/acciones/exportar", "/api/config/acciones/exportar"),
        (Method::GET, "/api/config", "/api/config"),
        (Method::PUT, "/api/config/{seccion}", "/api/config/general"),
        (Method::POST, "/api/config-reset/{seccion}", "/api/config-reset/general"),
        (Method::POST, "/api/config-externa", "/api/config-externa"),
        (Method::POST, "/api/config/agentes", "/api/config/agentes"),
        (Method::PUT, "/api/config/agentes/{id}", "/api/config/agentes/a1"),
        (Method::DELETE, "/api/config/agentes/{id}", "/api/config/agentes/a1"),
        (Method::POST, "/api/config/agentes/{id}/probar", "/api/config/agentes/a1/probar"),
        (Method::PUT, "/api/config/agentes-orden", "/api/config/agentes-orden"),
        (Method::POST, "/api/rsvp/abrir", "/api/rsvp/abrir"),
        (Method::POST, "/api/rsvp/cerrar", "/api/rsvp/cerrar"),
        (Method::POST, "/api/ventana/enfocar", "/api/ventana/enfocar"),
        (Method::POST, "/api/cuentas", "/api/cuentas"),
        (Method::PUT, "/api/cuentas/{id}", "/api/cuentas/c1"),
        (Method::DELETE, "/api/cuentas/{id}", "/api/cuentas/c1"),
        (Method::POST, "/api/cuentas/{id}/iniciar-sesion", "/api/cuentas/c1/iniciar-sesion"),
        (Method::POST, "/api/saldos/deepseek", "/api/saldos/deepseek"),
        (Method::DELETE, "/api/saldos/deepseek/{id}", "/api/saldos/deepseek/d1"),
        (Method::POST, "/api/mcp/asignar", "/api/mcp/asignar"),
        // v20: la memoria y los usos de herramientas son solo del PC
        (Method::GET, "/api/sesiones/{id}/constelacion/memoria", "/api/sesiones/s1/constelacion/memoria"),
        (Method::GET, "/api/constelacion/mcp", "/api/constelacion/mcp"),
        (Method::GET, "/api/constelacion/notas", "/api/constelacion/notas?q=a"),
        // v21: en el prefijo móvil no hay nada que escriba, y lo que escribe en el PC sigue cerrado
        (Method::POST, "/api/movil/cerebro/{sector}", "/api/movil/cerebro/archivos"),
        (Method::PUT, "/api/movil/cerebro/{sector}", "/api/movil/cerebro/memoria"),
        (Method::DELETE, "/api/movil/cerebro/{sector}", "/api/movil/cerebro/mcp"),
        (Method::POST, "/api/movil/nota", "/api/movil/nota"),
        (Method::DELETE, "/api/movil/nota", "/api/movil/nota"),
        (Method::POST, "/api/constelacion/enlazar", "/api/constelacion/enlazar"),
        (Method::POST, "/api/constelacion/obsidian", "/api/constelacion/obsidian"),
        (Method::POST, "/api/fs/crear", "/api/fs/crear"),
        // v35: la terminal y las herramientas del editor son solo del PC
        (Method::GET, "/api/sesiones/{id}/ide/terminal", "/api/sesiones/s1/ide/terminal?cols=80&filas=24"),
        (Method::GET, "/api/ide/externo", "/api/ide/externo?ruta=C:/x.txt"),
        (Method::GET, "/api/sesiones/{id}/ide/buscar", "/api/sesiones/s1/ide/buscar?q=clave"),
        (Method::GET, "/api/sesiones/{id}/ide/version", "/api/sesiones/s1/ide/version?ruta=a"),
        (Method::POST, "/api/sesiones/{id}/dev/iniciar", "/api/sesiones/s1/dev/iniciar"),
        (Method::POST, "/api/sesiones/{id}/dev/reiniciar", "/api/sesiones/s1/dev/reiniciar"),
        // v15: las llaves de API (ver, cambiar, borrar, probar) son solo del PC
        (Method::GET, "/api/sistemas", "/api/sistemas"),
        (Method::POST, "/api/sistemas", "/api/sistemas"),
        (Method::POST, "/api/sistemas/apagar", "/api/sistemas/apagar"),
        (Method::DELETE, "/api/sistemas/{id}", "/api/sistemas/x1-0"),
        (Method::GET, "/api/sistemas/{id}/chequeo", "/api/sistemas/x1-0/chequeo"),
        (Method::GET, "/api/sistemas/{id}/diff", "/api/sistemas/x1-0/diff"),
        (Method::GET, "/api/sistemas/{id}/plan-revertir", "/api/sistemas/x1-0/plan-revertir"),
        (Method::GET, "/api/importables", "/api/importables"),
        (Method::POST, "/api/sistemas/importar", "/api/sistemas/importar"),
        (Method::PUT, "/api/sistemas/{id}", "/api/sistemas/x1-0"),
        (Method::PUT, "/api/sesiones/{id}/borrador", "/api/sesiones/s1/borrador"),
        (Method::POST, "/api/sesiones/{id}/duelo", "/api/sesiones/s1/duelo"),
        (Method::POST, "/api/sesiones/{id}/duelo/{duelo}/aplicar", "/api/sesiones/s1/duelo/d1/aplicar"),
        (Method::DELETE, "/api/sesiones/{id}/duelo/{duelo}", "/api/sesiones/s1/duelo/d1"),
        (Method::POST, "/api/sistemas/{id}/{accion}", "/api/sistemas/x1-0/lanzar"),
        (Method::GET, "/api/llaves", "/api/llaves"),
        (Method::PUT, "/api/llaves/{nombre}", "/api/llaves/NVIDIA_API_KEY"),
        (Method::DELETE, "/api/llaves/{nombre}", "/api/llaves/NVIDIA_API_KEY"),
        (Method::POST, "/api/llaves/{nombre}/probar", "/api/llaves/NVIDIA_API_KEY/probar"),
        (Method::POST, "/api/sesiones/{id}/vista", "/api/sesiones/s1/vista"),
        (Method::GET, "/api/movil/estado", "/api/movil/estado"),
        (Method::PUT, "/api/movil/ajustes", "/api/movil/ajustes"),
        (Method::POST, "/api/movil/vincular", "/api/movil/vincular"),
        (Method::DELETE, "/api/movil/dispositivos/{id}", "/api/movil/dispositivos/dv1"),
        (Method::POST, "/api/movil/tailscale/login", "/api/movil/tailscale/login"),
        // v2.3: el teléfono no se da permiso a sí mismo, ni borra o mueve archivos
        (Method::PUT, "/api/movil/dispositivos/{id}/editar", "/api/movil/dispositivos/dv1/editar"),
        (Method::PUT, "/api/movil/codigo/{id}/archivo", "/api/movil/codigo/s1/archivo"),
        (Method::POST, "/api/movil/codigo/{id}/archivo", "/api/movil/codigo/s1/archivo"),
        (Method::DELETE, "/api/movil/codigo/{id}/archivo", "/api/movil/codigo/s1/archivo"),
        (Method::POST, "/api/sesiones/{id}/archivos", "/api/sesiones/s1/archivos"),
        (Method::GET, "/", "/"),
        (Method::POST, "/api/sesiones", "/api/sesiones"),
        (Method::DELETE, "/api/sesiones/{id}", "/api/sesiones/s1"),
    ];

    for (metodo, patron, ruta) in filas {
        let r = pedir(metodo.clone(), &b.url(ruta), &cab).await;
        assert_eq!(r.status().as_u16(), 403, "{metodo} {patron} no debería estar disponible desde el móvil");
    }
}

#[tokio::test]
async fn las_rutas_publicas_pasan_sin_token() {
    let b = arrancar("publicas").await;
    let _ = b.tailnet();
    let host = [("host", "pc.tail.ts.net".to_string())];
    let publicas = [
        (Method::GET, "/movil/ping"),
        (Method::GET, "/movil/emparejar"),
        (Method::POST, "/movil/emparejar"),
        (Method::GET, "/movil/manifest.webmanifest"),
        (Method::GET, "/.well-known/assetlinks.json"),
    ];
    for (metodo, ruta) in publicas {
        let r = pedir(metodo, &b.url(ruta), &host).await;
        assert_eq!(r.status().as_u16(), 200, "{ruta} es pública: no pide token");
    }
}

#[tokio::test]
async fn el_origin_tiene_que_ser_el_de_la_tailnet() {
    let b = arrancar("origin").await;
    let (token, _) = b.tailnet();
    let url = b.url("/api/sesiones/s1/mensaje");

    let mut cab = b.cabeceras_tailnet(&token);
    cab.push(("origin", "https://pc.tail.ts.net".to_string()));
    let r = pedir(Method::POST, &url, &cab).await;
    assert_eq!(r.status().as_u16(), 200, "el Origin de la tailnet pasa");

    let mut cab = b.cabeceras_tailnet(&token);
    cab.push(("origin", "https://otro.ts.net".to_string()));
    let r = pedir(Method::POST, &url, &cab).await;
    assert_eq!(r.status().as_u16(), 403, "un Origin de otra tailnet no escribe nada");

    // Simulación local: `tailscale serve` pone la identidad pero el Host sigue siendo loopback.
    let mut cab = vec![("tailscale-user-login", "ana@example.com".to_string()), ("authorization", format!("Bearer {token}"))];
    cab.push(("origin", format!("http://127.0.0.1:{}", b.puerto)));
    let r = pedir(Method::POST, &url, &cab).await;
    assert_eq!(r.status().as_u16(), 200, "la simulación local con Origin loopback pasa");
}

#[tokio::test]
async fn en_local_todo_sigue_igual() {
    let b = arrancar("local").await;

    // Sin cabeceras de proxy y con Host loopback: ni token ni bloqueo de rutas, como siempre.
    let r = pedir(Method::POST, &b.url("/api/config/acciones/abrir"), &[]).await;
    assert_eq!(r.status().as_u16(), 200, "en local una ruta bloqueada en remoto pasa");
    assert_eq!(cache(&r).as_deref(), Some("no-store"), "las respuestas no se guardan");

    // El anti-CSRF de la vista previa sigue igual: un Origin ajeno no cambia nada.
    let r = pedir(Method::POST, &b.url("/api/config/acciones/abrir"), &[("origin", "https://evil.com".to_string())]).await;
    assert_eq!(r.status().as_u16(), 403, "un Origin ajeno no puede cambiar nada ni en local");

    // Host ajeno con el acceso apagado: 503 «apagado» (no 401 ni el handler). Con el acceso encendido, 403.
    b.remoto.ajustar(false, false).unwrap();
    let r = pedir(Method::GET, &b.url("/api/sesiones"), &[("host", "evil.com".to_string())]).await;
    assert_eq!(r.status().as_u16(), 503, "apagado: 503, y la app no lo toma por revocado");
    b.remoto.ajustar(true, false).unwrap();
    let r = pedir(Method::GET, &b.url("/api/sesiones"), &[("host", "evil.com".to_string())]).await;
    assert_eq!(r.status().as_u16(), 403, "un Host ajeno está prohibido siempre");
}

// ---------- emparejamiento y dispositivos ----------

#[test]
fn un_codigo_se_canjea_una_sola_vez() {
    let (_, remoto) = remoto_de_prueba("canje-unico");
    let codigo = remoto.nuevo_codigo().unwrap();
    assert!(remoto.canjear(&codigo, "n", "m").is_some(), "el primer canje vale");
    assert!(remoto.canjear(&codigo, "n", "m").is_none(), "el mismo código no vale dos veces");
}

#[test]
fn un_codigo_equivocado_no_consume_el_vigente() {
    let (_, remoto) = remoto_de_prueba("canje-malo");
    let codigo = remoto.nuevo_codigo().unwrap();
    assert!(remoto.canjear("no-es-el-codigo", "n", "m").is_none());
    assert!(remoto.canjear(&codigo, "n", "m").is_some(), "equivocarse no quema el código bueno");
}

#[test]
fn el_codigo_se_compara_en_tiempo_constante() {
    assert!(igual_en_tiempo_constante("a1b2c3d4e5f60718", "a1b2c3d4e5f60718"));
    assert!(!igual_en_tiempo_constante("a1b2c3d4e5f60718", "a1b2c3d4e5f60719"), "un byte distinto no vale");
    assert!(!igual_en_tiempo_constante("a1b2c3d4e5f60718", "a1b2c3d4e5f6071"), "otro largo no vale");
    assert!(igual_en_tiempo_constante("", ""));
    assert!(!igual_en_tiempo_constante("", "a"));
}

#[test]
fn un_codigo_vencido_no_sirve() {
    let (_, remoto) = remoto_de_prueba("canje-vencido");
    let codigo = remoto.codigo_que_dura(Duration::ZERO).unwrap();
    assert!(remoto.canjear(&codigo, "n", "m").is_none(), "un código de vigencia cero nace vencido");
}

#[test]
fn pedir_un_codigo_nuevo_invalida_el_anterior() {
    let (_, remoto) = remoto_de_prueba("canje-nuevo");
    let viejo = remoto.nuevo_codigo().unwrap();
    let nuevo = remoto.nuevo_codigo().unwrap();
    assert_ne!(viejo, nuevo);
    assert!(remoto.canjear(&viejo, "n", "m").is_none(), "el QR anterior deja de valer");
    assert!(remoto.canjear(&nuevo, "n", "m").is_some());
}

#[test]
fn apagar_el_acceso_invalida_el_codigo() {
    let (_, remoto) = remoto_de_prueba("canje-apagado");
    let codigo = remoto.nuevo_codigo().unwrap();
    remoto.ajustar(false, false).unwrap();
    assert!(remoto.canjear(&codigo, "n", "m").is_none(), "sin acceso móvil no se empareja");
}

#[test]
fn en_disco_solo_queda_la_huella_y_recargar_conserva_el_token() {
    let (dir, remoto) = remoto_de_prueba("huella");
    let token = remoto.canjear(&remoto.nuevo_codigo().unwrap(), "movil", "Pixel").unwrap();

    let ruta = dir.join("dispositivos.json");
    let texto = std::fs::read_to_string(&ruta).unwrap();
    assert!(texto.contains(&huella(&token)), "el archivo guarda el SHA-256 del token");
    assert!(!texto.contains(&token), "el token en claro no se guarda en el PC");

    let recargado = Remoto::cargar(ruta, sin_tailscale());
    assert!(recargado.valido(&token).is_some(), "recargar desde disco conserva el token");
    assert_eq!(recargado.datos().dispositivos.len(), 1);
}

#[test]
fn vigente_cae_al_revocar_o_desactivar() {
    let (_, remoto) = remoto_de_prueba("vigente");
    remoto.ajustar(true, false).unwrap();
    let token = remoto.canjear(&remoto.nuevo_codigo().unwrap(), "n", "m").unwrap();
    let id = remoto.valido(&token).unwrap();
    assert!(remoto.vigente(&id), "emparejado y con el acceso encendido");

    remoto.ajustar(false, false).unwrap();
    assert!(!remoto.vigente(&id), "con el acceso apagado deja de estar vigente");

    remoto.ajustar(true, false).unwrap();
    assert!(remoto.vigente(&id));
    assert!(remoto.revocar(&id).unwrap());
    assert!(!remoto.vigente(&id), "un dispositivo revocado deja de estar vigente");
    assert!(remoto.valido(&token).is_none());
}

#[test]
fn un_dispositivos_json_roto_apaga_el_acceso_y_se_aparta() {
    let dir = temp_dir("roto");
    let ruta = dir.join("dispositivos.json");
    std::fs::write(&ruta, "esto no es json").unwrap();

    let remoto = Remoto::cargar(ruta.clone(), sin_tailscale());
    assert!(!remoto.activo(), "un archivo ilegible falla cerrado");

    let apartado: &Path = &dir.join("dispositivos.json.roto");
    assert!(apartado.is_file(), "lo roto se aparta como `.json.roto`, no se borra");
    assert_eq!(std::fs::read_to_string(apartado).unwrap(), "esto no es json");
    assert!(!ruta.exists(), "el archivo ilegible se movió de sitio");
}

// ---------- v17: vínculo que persiste, App Links ----------

#[test]
fn assetlinks_lleva_la_huella_y_sin_huella_va_vacio() {
    let h = "14:6D:E9:83:C5:73:06:50:D8:EE:B9:95:2F:34:FC:64:16:A0:83:42:E6:1D:BE:A8:8A:04:96:B2:3F:CF:44:E5";
    let v = crate::apimovil::assetlinks(Some(&format!("  {}\r\n", h.to_lowercase())));
    assert_eq!(v[0]["target"]["package_name"], "cl.lince.movil");
    assert_eq!(v[0]["target"]["namespace"], "android_app");
    assert_eq!(v[0]["target"]["sha256_cert_fingerprints"][0], h, "se normaliza a mayúsculas y sin espacios");
    assert_eq!(v[0]["relation"][0], "delegate_permission/common.handle_all_urls");
    for malo in [None, Some(""), Some("no es una huella"), Some("AA:BB"), Some(&h.replace(':', "")[..]), Some(&format!("{h}:00")[..])] {
        assert_eq!(crate::apimovil::assetlinks(malo), serde_json::json!([]), "huella inválida: {malo:?}");
    }
}

/// La cookie del emparejamiento dura un año (si fuera de sesión, la app «olvidaría» el vínculo al cerrarse) y no la lee el JS.
#[tokio::test]
async fn la_cookie_del_emparejamiento_es_persistente_y_cerrada() {
    let (_dir, remoto) = remoto_de_prueba("cookie");
    remoto.ajustar(true, false).unwrap();
    let c: crate::apimovil::Canje = serde_json::from_value(serde_json::json!({"codigo": remoto.nuevo_codigo().unwrap(), "nombre": "Pixel", "modelo": "Pixel 8"})).unwrap();
    let r = crate::apimovil::canjear(&remoto, c).await;
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    let cookie = r.headers().get(header::SET_COOKIE).unwrap().to_str().unwrap().to_string();
    for parte in ["Max-Age=7776000", "HttpOnly", "Secure", "SameSite=Strict", "Path=/"] {
        assert!(cookie.contains(parte), "falta {parte} en {cookie}");
    }
    assert!(cookie.starts_with(&format!("{COOKIE}=")));
}

/// Emparejar → token → vale; revocar en el PC → 401 (la app vuelve a la pantalla de vincular).
#[tokio::test]
async fn emparejar_da_token_y_revocar_lo_deja_en_401() {
    let b = arrancar("flujo-revocar").await;
    b.remoto.diag.lock().unwrap().dns = "pc.tail.ts.net".into();
    b.encender();
    let c: crate::apimovil::Canje = serde_json::from_value(serde_json::json!({"codigo": b.remoto.nuevo_codigo().unwrap(), "nombre": "Pixel", "modelo": "Pixel 8"})).unwrap();
    let r = crate::apimovil::canjear(&b.remoto, c).await;
    let cookie = r.headers().get(header::SET_COOKIE).unwrap().to_str().unwrap().to_string();
    let token = cookie.strip_prefix(&format!("{COOKIE}=")).unwrap().split(';').next().unwrap().to_string();
    let cab = [("host", "pc.tail.ts.net".to_string()), ("cookie", format!("{COOKIE}={token}"))];
    assert_eq!(pedir(Method::GET, &b.url("/api/sesiones"), &cab).await.status().as_u16(), 200);
    // Un reinicio de Lince no lo pierde: solo se guardó la huella y se recarga.
    let otro = Remoto::cargar(b._dir.join("dispositivos.json"), sin_tailscale());
    assert!(otro.valido(&token).is_some());
    let id = b.remoto.valido(&token).unwrap();
    b.remoto.revocar(&id).unwrap();
    assert_eq!(pedir(Method::GET, &b.url("/api/sesiones"), &cab).await.status().as_u16(), 401);
}

// ---------- v28: sistemas desde el teléfono ----------

#[test]
fn la_lista_corta_de_acciones_del_movil_es_exacta() {
    for accion in ["pausar", "reanudar", "apagar", "aprobar", "rechazar", "tarea"] {
        assert!(accion_sistema_permitida(accion), "«{accion}» debería estar permitida");
    }
    for accion in ["revertir", "archivar", "lanzar", "ampliar", "volver-version", "deshacer-definicion", "", "PAUSAR"] {
        assert!(!accion_sistema_permitida(accion), "«{accion}» no debería estar permitida");
    }
}

#[test]
fn los_sistemas_del_movil_van_por_sus_propias_rutas() {
    let get = patrones_remotos("GET");
    let post = patrones_remotos("POST");
    assert!(get.contains(&"/api/movil/sistemas"), "GET falta la lista móvil: {get:?}");
    assert!(get.contains(&"/api/movil/sistemas/{id}"), "GET falta la ficha móvil: {get:?}");
    assert!(post.contains(&"/api/movil/sistemas/{id}/{accion}"), "POST falta la acción móvil: {post:?}");
    assert!(!post.contains(&"/api/sistemas/{id}/{accion}"), "la acción del PC no se puede abrir al móvil");
    assert!(!get.contains(&"/api/sistemas"), "la lista del PC no se puede abrir al móvil");
}

#[tokio::test]
async fn las_rutas_de_sistemas_del_movil_pasan_y_lo_del_pc_sigue_cerrado() {
    let b = arrancar("sistemas-movil").await;
    let (token, _) = b.tailnet();
    let sin_token = [("host", "pc.tail.ts.net".to_string())];
    let con_token = b.cabeceras_tailnet(&token);

    let r = pedir(Method::GET, &b.url("/api/movil/sistemas"), &sin_token).await;
    assert_eq!(r.status().as_u16(), 401, "sin token no se ven los sistemas");
    let r = pedir(Method::GET, &b.url("/api/movil/sistemas"), &con_token).await;
    assert_eq!(r.status().as_u16(), 200, "con token, la lista móvil responde");

    for ruta in ["/api/sistemas/x1-0/pausar", "/api/sistemas/x1-0/revertir"] {
        let r = pedir(Method::POST, &b.url(ruta), &con_token).await;
        assert_eq!(r.status().as_u16(), 403, "{ruta}: el prefijo del PC sigue cerrado al móvil");
    }

    let r = pedir(Method::POST, &b.url("/api/movil/sistemas/x1-0/pausar"), &con_token).await;
    assert_eq!(r.status().as_u16(), 200, "la acción por la ruta propia del móvil sí pasa");
}

#[test]
fn el_token_caduca_a_los_90_dias() {
    let (_, remoto) = remoto_de_prueba("caducidad");
    let token = remoto.canjear(&remoto.nuevo_codigo().unwrap(), "n", "m").unwrap();
    assert!(remoto.valido(&token).is_some(), "recién emparejado vale");

    remoto.cambiar(|d| d.dispositivos[0].visto = crate::memoria::unix_secs() - CADUCA_S - 10).unwrap();
    assert!(remoto.valido(&token).is_none(), "sin usarse más de CADUCA_S hay que volver a vincular");

    remoto.cambiar(|d| d.dispositivos[0].visto = crate::memoria::unix_secs() - 3600).unwrap();
    assert!(remoto.valido(&token).is_some(), "una hora sin usarse no lo caduca");
}

#[test]
fn cinco_fallos_bloquean_el_emparejamiento() {
    let (_, remoto) = remoto_de_prueba("limite-fallos");
    let codigo = remoto.nuevo_codigo().unwrap();
    for _ in 0..MAX_FALLOS {
        assert!(remoto.canjear("malo", "n", "m").is_none());
    }
    assert!(remoto.bloqueado(), "cinco fallos bloquean la ventana");
    assert!(remoto.canjear(&codigo, "n", "m").is_none(), "bloqueado, ni el código bueno vale");
}

#[test]
fn acertar_reinicia_la_cuenta_de_fallos() {
    let (_, remoto) = remoto_de_prueba("limite-reinicio");
    let codigo = remoto.nuevo_codigo().unwrap();
    for _ in 0..(MAX_FALLOS - 1) {
        assert!(remoto.canjear("malo", "n", "m").is_none());
    }
    assert!(!remoto.bloqueado(), "cuatro fallos todavía no bloquean");
    assert!(remoto.canjear(&codigo, "n", "m").is_some(), "el código bueno pasa antes del límite");
    assert!(!remoto.bloqueado(), "acertar reinicia la cuenta");
}

#[test]
fn la_cookie_lleva_el_token_y_los_atributos_cerrados() {
    let c = cookie_de("abc");
    for parte in ["lince_disp=abc", "Max-Age=7776000", "HttpOnly", "Secure", "SameSite=Strict"] {
        assert!(c.contains(parte), "falta «{parte}» en {c}");
    }
}

#[tokio::test]
async fn movil_renueva_la_cookie_y_la_api_no() {
    let b = arrancar("cookie-deslizante").await;
    let (token, _) = b.tailnet();
    let cab = b.cabeceras_tailnet(&token);

    let r = pedir(Method::GET, &b.url("/movil"), &cab).await;
    assert_eq!(r.status().as_u16(), 200);
    let set = r
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with(&format!("{COOKIE}=")))
        .unwrap_or_else(|| panic!("GET /movil debería renovar la cookie"))
        .to_string();
    assert!(set.starts_with("lince_disp="));
    assert!(set.contains("Max-Age=7776000"), "sin Max-Age sería de sesión y olvidaría el vínculo: {set}");

    let r = pedir(Method::GET, &b.url("/api/sesiones"), &cab).await;
    assert_eq!(r.status().as_u16(), 200);
    assert!(r.headers().get(header::SET_COOKIE).is_none(), "solo /movil renueva la cookie");
}