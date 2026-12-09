//! Pruebas de `llaves.rs`: nunca se serializa la llave, prioridad Lince > Windows, inyección solo de lo declarado,
//! la prueba contra el proveedor (un servidor local) y el `--standalone` de opencode.
use super::*;
use serde_json::json;
use std::sync::atomic::{AtomicU32, Ordering};

const SECRETO: &str = "nvapi-Zq81mXk0TestSoloDePrueba_9fAbCdEfGhIjKlMnOpQrStUvWxYz0123";

struct Temporal(PathBuf);
impl Drop for Temporal {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn temporal() -> Temporal {
    static N: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-llaves-{}-{nanos}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir_all(&p).unwrap();
    Temporal(p)
}

fn agente(id: &str, env: &[&str], comando: &[&str]) -> AgenteCfg {
    serde_json::from_value(json!({"id": id, "nombre": id, "comando": comando, "env_permitidas": env})).unwrap()
}

#[test]
fn nombres_validos_e_invalidos() {
    for ok in ["NVIDIA_API_KEY", "DEEPSEEK_API_KEY", "MI_PROVEEDOR_TOKEN", "APP_SECRET_X"] {
        assert!(nombre_valido(ok), "{ok}");
    }
    for mal in ["", "PATH", "COMSPEC", "SystemRoot", "nvidia_api_key", "1_API_KEY", "KEY", "_TOKEN", "X Y_API_KEY", "A=B_API_KEY", &"A".repeat(65), "NVIDIA-API_KEY"] {
        assert!(!nombre_valido(mal), "{mal:?}");
    }
    assert_eq!(nombre_normal("  nvidia_api_key "), "NVIDIA_API_KEY");
}

#[test]
fn ultimos4_no_regala_llaves_cortas() {
    assert_eq!(ultimos4(&Llave::nueva(SECRETO).unwrap()), format!("…{}", &SECRETO[SECRETO.len() - 4..]));
    assert_eq!(ultimos4(&Llave::nueva("corta123").unwrap()), "…");
    assert!(!ultimos4(&Llave::nueva(SECRETO).unwrap()).contains("nvapi"));
}

#[cfg(windows)]
#[test]
fn guardar_leer_cambiar_y_borrar_sin_dejar_la_llave_en_claro() {
    let t = temporal();
    guardar(&t.0, "nvidia_api_key", SECRETO).unwrap();
    // En disco: cifrada. Ni la llave, ni un trozo largo de ella.
    let en_disco = std::fs::read_to_string(t.0.join("llaves.json")).unwrap();
    assert!(!en_disco.contains(SECRETO) && !en_disco.contains(&SECRETO[6..30]), "la llave quedó en claro: {en_disco}");
    assert_eq!(de_lince(&t.0, "NVIDIA_API_KEY").unwrap().secreto(), SECRETO);
    // Cambiar: la nueva reemplaza a la vieja.
    guardar(&t.0, "NVIDIA_API_KEY", "nvapi-otra-llave-distinta-0123456789").unwrap();
    assert_eq!(de_lince(&t.0, "NVIDIA_API_KEY").unwrap().secreto(), "nvapi-otra-llave-distinta-0123456789");
    // Borrar.
    assert!(borrar(&t.0, "NVIDIA_API_KEY").unwrap());
    assert!(de_lince(&t.0, "NVIDIA_API_KEY").is_none());
    assert!(!borrar(&t.0, "NVIDIA_API_KEY").unwrap(), "ya no había");
}

#[test]
fn guardar_rechaza_nombres_y_valores_malos() {
    let t = temporal();
    assert!(guardar(&t.0, "PATH", SECRETO).is_err(), "una variable que no es secreta no se guarda (inyectar PATH sería un ataque)");
    for v in ["", "   ", "con espacio dentro", "salto\nlinea", "ñandú-no-ascii", &"k".repeat(513)] {
        assert!(guardar(&t.0, "NVIDIA_API_KEY", v).is_err(), "{v:?}");
    }
    assert!(!t.0.join("llaves.json").exists(), "nada se guardó");
}

#[cfg(windows)]
#[test]
fn la_de_lince_gana_a_la_de_windows() {
    let t = temporal();
    let var = "LINCE_PRUEBA_PRIORIDAD_API_KEY";
    // SAFETY: nombre propio de este test; ningún otro test ni hilo lee esta variable.
    unsafe { std::env::set_var(var, "llave-de-windows-0123456789") };
    let (o, l) = efectiva(Some(&t.0), var);
    assert_eq!((o, l.unwrap().secreto()), (Origen::Windows, "llave-de-windows-0123456789"));
    guardar(&t.0, var, "llave-de-lince-0123456789").unwrap();
    let (o, l) = efectiva(Some(&t.0), var);
    assert_eq!((o, l.unwrap().secreto()), (Origen::Lince, "llave-de-lince-0123456789"), "Lince > Windows");
    borrar(&t.0, var).unwrap();
    assert_eq!(efectiva(Some(&t.0), var).0, Origen::Windows, "al borrar la de Lince vuelve la de Windows");
    // SAFETY: igual que arriba.
    unsafe { std::env::remove_var(var) };
    assert_eq!(efectiva(Some(&t.0), var).0, Origen::Falta);
}

#[cfg(windows)]
#[test]
fn la_lista_nunca_trae_la_llave_y_une_agentes_con_guardadas() {
    let t = temporal();
    guardar(&t.0, "NVIDIA_API_KEY", SECRETO).unwrap();
    guardar(&t.0, "OTRO_PROVEEDOR_API_KEY", "otra-llave-larga-0123456789").unwrap();
    let ags = [agente("nemotron", &["NVIDIA_API_KEY"], &["x"]), agente("kimi", &["nvidia_api_key"], &["x"]), agente("deepseek", &["DEEPSEEK_API_KEY", "PATH"], &["x"]), agente("sin", &[], &["x"])];
    let filas = filas(Some(&t.0), &ags);
    let nvidia = filas.iter().find(|f| f.nombre == "NVIDIA_API_KEY").unwrap();
    assert_eq!((nvidia.origen, nvidia.agentes.clone(), nvidia.probable), (Origen::Lince, vec!["nemotron".to_string(), "kimi".to_string()], true));
    assert_eq!(nvidia.ultimos4.as_deref(), Some(&*format!("…{}", &SECRETO[SECRETO.len() - 4..])));
    assert!(filas.iter().any(|f| f.nombre == "DEEPSEEK_API_KEY" && f.agentes == ["deepseek"]));
    assert!(filas.iter().any(|f| f.nombre == "OTRO_PROVEEDOR_API_KEY" && f.agentes.is_empty() && !f.probable), "las agregadas a mano también");
    assert!(!filas.iter().any(|f| f.nombre == "PATH"), "lo que no es una llave no aparece");
    // Lo que sale hacia la API: ni la llave, ni siquiera un trozo largo.
    for texto in [serde_json::to_string(&filas).unwrap(), format!("{filas:?}")] {
        assert!(!texto.contains(SECRETO) && !texto.contains(&SECRETO[6..24]) && !texto.contains("otra-llave-larga"), "salió la llave: {texto}");
    }
    // La llave tampoco se cuela por `Debug`.
    assert_eq!(format!("{:?}", Llave::nueva(SECRETO).unwrap()), "Llave(***)");
}

#[cfg(windows)]
#[test]
fn solo_se_inyecta_lo_que_el_agente_declara() {
    let t = temporal();
    guardar(&t.0, "NVIDIA_API_KEY", SECRETO).unwrap();
    guardar(&t.0, "DEEPSEEK_API_KEY", "ds-llave-larga-0123456789").unwrap();
    let nombres = |permitidas: &[&str]| para_agente(&t.0, &permitidas.iter().map(ToString::to_string).collect::<Vec<_>>()).into_iter().map(|(n, l)| (n, l.secreto().to_string())).collect::<Vec<_>>();
    assert_eq!(nombres(&["NVIDIA_API_KEY"]), vec![("NVIDIA_API_KEY".to_string(), SECRETO.to_string())]);
    assert_eq!(nombres(&["nvidia_api_key"]).len(), 1, "sin distinguir mayúsculas");
    assert!(nombres(&[]).is_empty(), "un agente sin env_permitidas no recibe nada");
    assert!(nombres(&["OTRA_API_KEY"]).is_empty(), "ni lo que no está guardado");
    assert_eq!(nombres(&["NVIDIA_API_KEY", "DEEPSEEK_API_KEY"]).len(), 2);
}

#[test]
fn mensajes_por_estado() {
    assert!(mensaje_de("NVIDIA", 200).0);
    for (s, frag) in [(401, "rechazó"), (403, "rechazó"), (429, "429"), (500, "por su lado"), (404, "404")] {
        let (ok, m) = mensaje_de("NVIDIA", s);
        assert!(!ok && m.contains(frag), "{s}: {m}");
    }
}

#[cfg(windows)]
#[tokio::test]
async fn probar_manda_la_llave_solo_a_su_proveedor_y_muestra_el_estado() {
    use axum::{Router, extract::Request, http::StatusCode, routing::any};
    use std::sync::{Arc, Mutex};
    let vistos: Arc<Mutex<Vec<(String, String, String)>>> = Arc::default();
    let v2 = vistos.clone();
    let app = Router::new().fallback(any(move |req: Request| {
        let v = v2.clone();
        async move {
            let auth = req.headers().get("authorization").and_then(|h| h.to_str().ok()).unwrap_or("").to_string();
            let ruta = req.uri().path().to_string();
            let cuerpo = String::from_utf8_lossy(&axum::body::to_bytes(req.into_body(), 1 << 16).await.unwrap()).into_owned();
            v.lock().unwrap().push((ruta, auth.clone(), cuerpo));
            if auth.ends_with("mala") { StatusCode::UNAUTHORIZED } else if auth.ends_with("limite") { StatusCode::TOO_MANY_REQUESTS } else { StatusCode::OK }
        }
    }));
    let l = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let url = format!("http://127.0.0.1:{}/v1", l.local_addr().unwrap().port());
    let h = tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    // SAFETY: solo este test toca LINCE_NVIDIA_BASE.
    unsafe { std::env::set_var("LINCE_NVIDIA_BASE", &url) };

    let p = probar("NVIDIA_API_KEY", &Llave::nueva("nvapi-buena-0123456789").unwrap()).await.unwrap();
    assert_eq!((p.ok, p.estado), (true, Some(200)));
    let p = probar("NVIDIA_API_KEY", &Llave::nueva("nvapi-0123456789-mala").unwrap()).await.unwrap();
    assert_eq!((p.ok, p.estado), (false, Some(401)));
    assert!(p.mensaje.contains("401") && p.mensaje.contains("rechazó"), "{}", p.mensaje);
    let p = probar("NVIDIA_API_KEY", &Llave::nueva("nvapi-0123456789-limite").unwrap()).await.unwrap();
    assert_eq!((p.ok, p.estado), (false, Some(429)));
    assert!(probar("OTRA_API_KEY", &Llave::nueva("x-0123456789-abc").unwrap()).await.is_err(), "sin prueba para variables desconocidas: la llave no se manda a ningún sitio");

    let v = vistos.lock().unwrap().clone();
    assert_eq!(v.len(), 3, "solo las 3 pruebas llegaron al servidor");
    assert!(v.iter().all(|(ruta, auth, cuerpo)| ruta == "/v1/chat/completions" && auth.starts_with("Bearer nvapi-") && !cuerpo.contains("nvapi")), "{v:?}");
    // Un proveedor caído no filtra la llave en el mensaje.
    h.abort();
    let p = probar("NVIDIA_API_KEY", &Llave::nueva("nvapi-0123456789-buena").unwrap()).await.unwrap();
    assert_eq!(p.estado, None);
    assert!(!p.ok && !p.mensaje.contains("nvapi-0123456789"), "{}", p.mensaje);
    // SAFETY: igual que arriba.
    unsafe { std::env::remove_var("LINCE_NVIDIA_BASE") };
}

#[test]
fn opencode_con_llaves_corre_con_su_propio_servidor() {
    use crate::agente::privado_si_hay_llave as privado;
    let comando = |a: &[&str]| a.iter().map(ToString::to_string).collect::<Vec<_>>();
    let con = agente("nemotron", &["NVIDIA_API_KEY"], &["x"]);
    let mut a = comando(&["powershell", "-File", "C:\\x\\opencode.ps1", "run", "-m", "nvidia/x", "--auto", "pedido"]);
    privado(&mut a, &con);
    assert_eq!(a[3..6], ["run", "--standalone", "-m"], "{a:?}");
    privado(&mut a, &con);
    assert_eq!(a.iter().filter(|x| *x == "--standalone").count(), 1, "una sola vez");
    let mut b = comando(&["opencode", "run", "--server", "http://x", "p"]);
    privado(&mut b, &con);
    assert!(!b.contains(&"--standalone".to_string()), "si ya elige servidor, no se toca");
    let mut c = comando(&["claude", "-p", "run"]);
    privado(&mut c, &con);
    assert_eq!(c, comando(&["claude", "-p", "run"]), "no es opencode");
    let mut d = comando(&["opencode", "run", "p"]);
    privado(&mut d, &agente("sin-llaves", &[], &["x"]));
    assert_eq!(d, comando(&["opencode", "run", "p"]), "sin llaves declaradas no hay nada que heredar");
}

#[test]
fn la_base_solo_se_anula_hacia_loopback() {
    let real = "https://integrate.api.nvidia.com/v1";
    assert_eq!(base_de(Proveedor::Nvidia, None), real);
    assert_eq!(base_de(Proveedor::Nvidia, Some("http://127.0.0.1:9000/v1/".into())), "http://127.0.0.1:9000/v1");
    assert_eq!(base_de(Proveedor::Nvidia, Some("http://localhost:9000/v1".into())), "http://localhost:9000/v1");
    for ajena in ["https://evil.example/v1", "http://evil.example/v1", "http://192.168.1.5:9000", "https://127.0.0.1:9000", "http://u:p@127.0.0.1:9000", "no es url", ""] {
        assert_eq!(base_de(Proveedor::Nvidia, Some(ajena.into())), real, "{ajena:?} no puede recibir la llave");
    }
    assert_eq!(base_de(Proveedor::Deepseek, Some("http://evil.example".into())), "https://api.deepseek.com");
}
