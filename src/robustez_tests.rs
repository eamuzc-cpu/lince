use super::*;
use crate::{agente::Salida, cuentas::Limite};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Carpeta temporal única por test, bajo `std::env::temp_dir()`.
fn temp_dir(test: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-robustez-{test}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

/// Ninguna variable existe: lo que quede entre `%` se conserva tal cual.
fn sin_variables(_: &str) -> Option<String> {
    None
}

fn leer(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

fn args(partes: &[&str]) -> Vec<String> {
    partes.iter().map(|s| s.to_string()).collect()
}

// ---------- expandir_variables ----------

#[test]
fn expandir_variables_sustituye_todas_las_conocidas() {
    let var = |n: &str| match n {
        "LOCALAPPDATA" => Some(r"C:\Users\ana\AppData\Local".to_string()),
        "HOME" => Some(r"C:\Users\ana".to_string()),
        _ => None,
    };

    assert_eq!(
        expandir_variables(r"%LOCALAPPDATA%\Programs\agy.exe", &var),
        r"C:\Users\ana\AppData\Local\Programs\agy.exe"
    );
    assert_eq!(expandir_variables("%HOME%/%HOME%/x", &var), r"C:\Users\ana/C:\Users\ana/x");
}

#[test]
fn expandir_variables_deja_intactas_las_desconocidas() {
    let var = |n: &str| if n == "SI" { Some("va".to_string()) } else { None };

    assert_eq!(expandir_variables("%NO_EXISTE%", &var), "%NO_EXISTE%");
    assert_eq!(expandir_variables("%SI%-%NO_EXISTE%-%SI%", &var), "va-%NO_EXISTE%-va");
    assert_eq!(expandir_variables("%NO_EXISTE%suelto", &var), "%NO_EXISTE%suelto");
}

#[test]
fn expandir_variables_conserva_los_porcientos_sueltos() {
    assert_eq!(expandir_variables("100%", &sin_variables), "100%");
    assert_eq!(expandir_variables("a%b", &sin_variables), "a%b");
    assert_eq!(expandir_variables("termina en %", &sin_variables), "termina en %");
    assert_eq!(expandir_variables("%", &sin_variables), "%");
    assert_eq!(expandir_variables("%%", &sin_variables), "%%");
    assert_eq!(expandir_variables("sin nada", &sin_variables), "sin nada");
    assert_eq!(expandir_variables("", &sin_variables), "");
}

#[test]
fn expandir_variables_admite_valor_vacio_y_nombres_con_espacios() {
    let var = |n: &str| match n {
        "VACIA" => Some(String::new()),
        "MI VAR" => Some("ok".to_string()),
        _ => None,
    };

    assert_eq!(expandir_variables("[%VACIA%]", &var), "[]");
    assert_eq!(expandir_variables("%MI VAR%", &var), "ok");
}

#[test]
fn expandir_variables_es_sensible_a_mayusculas() {
    let var = |n: &str| if n == "USUARIO" { Some("ana".to_string()) } else { None };

    assert_eq!(expandir_variables("%USUARIO%", &var), "ana");
    assert_eq!(expandir_variables("%usuario%", &var), "%usuario%");
}

#[test]
fn expandir_variables_reemplaza_variables_pegadas() {
    let var = |n: &str| match n {
        "A" => Some("uno".to_string()),
        "B" => Some("dos".to_string()),
        _ => None,
    };

    assert_eq!(expandir_variables("%A%%B%", &var), "unodos");
}

// ---------- resolver_en ----------

#[test]
fn resolver_en_devuelve_tal_cual_si_trae_separador() {
    assert_eq!(resolver_en(r"C:\Windows\notepad.exe", "", &sin_variables), PathBuf::from(r"C:\Windows\notepad.exe"));
    assert_eq!(resolver_en(r"tools\agy", r"C:\otra", &sin_variables), PathBuf::from(r"tools\agy"));
    assert_eq!(resolver_en("sub/agy", "", &sin_variables), PathBuf::from("sub/agy"));
}

#[test]
fn resolver_en_prueba_extensiones_en_orden() {
    let d = temp_dir("resolver-prioridad");
    for n in ["prog.exe", "prog.cmd", "prog.bat"] {
        std::fs::write(d.join(n), b"").unwrap();
    }
    let path = d.display().to_string();

    assert_eq!(resolver_en("prog", &path, &sin_variables), d.join("prog.exe"));
    std::fs::remove_file(d.join("prog.exe")).unwrap();
    assert_eq!(resolver_en("prog", &path, &sin_variables), d.join("prog.cmd"));
    std::fs::remove_file(d.join("prog.cmd")).unwrap();
    assert_eq!(resolver_en("prog", &path, &sin_variables), d.join("prog.bat"));
    std::fs::remove_file(d.join("prog.bat")).unwrap();
    assert_eq!(resolver_en("prog", &path, &sin_variables), PathBuf::from("prog"));

    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn resolver_en_respeta_el_orden_de_las_carpetas() {
    let d = temp_dir("resolver-orden");
    let a = d.join("a");
    let b = d.join("b");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    std::fs::write(a.join("prog.bat"), b"").unwrap();
    std::fs::write(b.join("prog.exe"), b"").unwrap();
    let path = format!("{};{}", a.display(), b.display());

    assert_eq!(resolver_en("prog", &path, &sin_variables), a.join("prog.bat"), "gana la primera carpeta");
    assert_eq!(
        resolver_en("prog", &format!("{};{}", b.display(), a.display()), &sin_variables),
        b.join("prog.exe"),
        "dar la vuelta al PATH cambia el resultado"
    );

    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn resolver_en_salta_carpetas_inexistentes_y_vacias() {
    let d = temp_dir("resolver-vacias");
    let bin = d.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("prog.exe"), b"").unwrap();

    let path = format!(";;{};;{};;", d.join("no-existe").display(), bin.display());
    assert_eq!(resolver_en("prog", &path, &sin_variables), bin.join("prog.exe"));
    assert_eq!(resolver_en("prog", "", &sin_variables), PathBuf::from("prog"));
    assert_eq!(resolver_en("prog", ";;", &sin_variables), PathBuf::from("prog"));

    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn resolver_en_expande_variables_de_cada_carpeta() {
    let d = temp_dir("resolver-expande");
    let bin = d.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("agy.exe"), b"").unwrap();

    let base = d.display().to_string();
    let var = |n: &str| if n == "BASE" { Some(base.clone()) } else { None };
    let path = format!("%BASE%{}bin", std::path::MAIN_SEPARATOR);

    assert_eq!(resolver_en("agy", &path, &var), bin.join("agy.exe"));
    // Variable desconocida: la carpeta se queda literal y no se encuentra nada.
    assert_eq!(resolver_en("agy", &format!("%NADIE%{}bin", std::path::MAIN_SEPARATOR), &sin_variables), PathBuf::from("agy"));

    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn resolver_en_con_extension_busca_solo_ese_archivo() {
    let d = temp_dir("resolver-extension");
    std::fs::write(d.join("npm.exe"), b"").unwrap();
    let path = d.display().to_string();

    // `npm.exe` existe, pero se pidió `npm.cmd`: no se cambia la extensión pedida.
    assert_eq!(resolver_en("npm.cmd", &path, &sin_variables), PathBuf::from("npm.cmd"));

    std::fs::write(d.join("npm.cmd"), b"").unwrap();
    assert_eq!(resolver_en("npm.cmd", &path, &sin_variables), d.join("npm.cmd"));

    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn resolver_en_ignora_archivos_sin_extension() {
    let d = temp_dir("resolver-sin-extension");
    std::fs::write(d.join("prog"), b"").unwrap();
    let path = d.display().to_string();

    assert_eq!(resolver_en("prog", &path, &sin_variables), PathBuf::from("prog"), "sin extensión no se adivina");

    let _ = std::fs::remove_dir_all(&d);
}

// ---------- rotar_log ----------

#[test]
fn rotar_log_no_toca_un_archivo_pequeno() {
    let d = temp_dir("rotar-pequeno");
    let log = d.join("lince.log");
    std::fs::write(&log, "1234").unwrap();

    rotar_log(&log, 5);

    assert_eq!(leer(&log), "1234");
    assert!(!d.join("lince.log.1").exists());

    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn rotar_log_rota_al_llegar_al_maximo() {
    let d = temp_dir("rotar-maximo");
    let log = d.join("lince.log");
    std::fs::write(&log, "12345").unwrap();

    rotar_log(&log, 5);

    assert!(!log.exists(), "el original ya no está");
    assert_eq!(leer(&d.join("lince.log.1")), "12345");
    assert!(!d.join("lince.log.2").exists(), "nunca hay .2");

    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn rotar_log_pisa_el_uno_anterior_y_no_crea_dos() {
    let d = temp_dir("rotar-pisa");
    let log = d.join("lince.log");

    std::fs::write(&log, "aaa").unwrap();
    rotar_log(&log, 1);
    assert_eq!(leer(&d.join("lince.log.1")), "aaa");

    std::fs::write(&log, "bbbb").unwrap();
    rotar_log(&log, 1);

    assert!(!log.exists());
    assert_eq!(leer(&d.join("lince.log.1")), "bbbb", "el .1 viejo se pisa");
    assert!(!d.join("lince.log.2").exists(), "nunca hay .2");

    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn rotar_log_ignora_archivos_que_no_existen() {
    let d = temp_dir("rotar-inexistente");
    let log = d.join("lince.log");

    rotar_log(&log, 0);

    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "no se crea nada");
    assert!(!d.join("lince.log.1").exists());

    let _ = std::fs::remove_dir_all(&d);
}

// ---------- es_transitorio ----------

fn salida(texto: &str, motivo: &str, codigo: Option<i32>) -> Salida {
    Salida { ok: false, texto: texto.to_string(), motivo: motivo.to_string(), codigo, ..Salida::default() }
}

#[test]
fn es_transitorio_con_texto_vacio_y_codigo_si_lo_es() {
    assert!(es_transitorio(&salida("", "", Some(1))));
    assert!(es_transitorio(&salida("  \n\t ", "raro", Some(1))));
}

#[test]
fn es_transitorio_reconoce_errores_de_red() {
    for motivo in ["timed out", "ETIMEDOUT", "ECONNRESET", "ECONNREFUSED", "ENOTFOUND", "connection reset", "socket hang up", "503"] {
        assert!(es_transitorio(&salida("algo de salida", motivo, Some(1))), "motivo {motivo:?} debería ser transitorio");
        assert!(es_transitorio(&salida("algo de salida", &motivo.to_lowercase(), Some(1))), "minúsculas {motivo:?}");
    }

    // La pista también puede venir en el texto.
    assert!(es_transitorio(&salida("dial tcp: ECONNREFUSED 127.0.0.1:443", "", Some(1))));
    assert!(es_transitorio(&salida("recv ETIMEDOUT", "exit 1", Some(1))));
    assert!(es_transitorio(&salida("The request timed out.", "fallo", Some(1))));
}

#[test]
fn es_transitorio_nunca_cuando_la_salida_es_buena() {
    let mut r = salida("", "", Some(0));
    r.ok = true;
    assert!(!es_transitorio(&r));

    let mut r = salida("socket hang up", "timed out", Some(1));
    r.ok = true;
    assert!(!es_transitorio(&r));
}

#[test]
fn es_transitorio_nunca_si_falta_el_codigo_de_salida() {
    assert!(!es_transitorio(&salida("", "", None)), "ni siquiera arrancó");
    assert!(!es_transitorio(&salida("socket hang up", "timed out", None)), "nunca terminó");
}

#[test]
fn es_transitorio_nunca_por_limite_sesion_o_ayuda() {
    let mut r = salida("socket hang up", "timed out", Some(1));
    r.limite = Some(Limite { hasta: Some(1_700_000_000) });
    assert!(!es_transitorio(&r));

    let mut r = salida("socket hang up", "timed out", Some(1));
    r.sin_sesion = true;
    assert!(!es_transitorio(&r));

    let mut r = salida("socket hang up", "timed out", Some(1));
    r.ayuda = true;
    assert!(!es_transitorio(&r));
}

#[test]
fn es_transitorio_nunca_cuando_habla_de_cuota() {
    for pista in [
        "quota exceeded",
        "RESOURCE_EXHAUSTED",
        "Insufficient balance",
        "insufficient_quota",
        "rate limit reached",
        "HTTP 429",
        "usage limit reached",
    ] {
        assert!(!es_transitorio(&salida(pista, "exit 1", Some(1))), "texto {pista:?} no es transitorio");
        assert!(!es_transitorio(&salida("algo", pista, Some(1))), "motivo {pista:?} no es transitorio");
    }

    // La cuota gana aunque también haya una pista de red.
    assert!(!es_transitorio(&salida("429 Too Many Requests", "connection reset", Some(1))));
}

#[test]
fn es_transitorio_falso_para_un_fallo_normal() {
    assert!(!es_transitorio(&salida("error de sintaxis", "exit status 1", Some(1))));
    assert!(!es_transitorio(&salida("no such file or directory", "", Some(2))));
    assert!(!es_transitorio(&salida("permission denied", "salida 1", Some(1))));
}

// ---------- comando_version ----------

#[test]
fn comando_version_vacio() {
    assert!(comando_version(&[]).is_empty());
}

#[test]
fn comando_version_sin_powershell_usa_el_programa() {
    assert_eq!(comando_version(&args(&["claude"])), args(&["claude", "--version"]));
    assert_eq!(comando_version(&args(&["claude", "-p", "hola"])), args(&["claude", "--version"]));
    assert_eq!(comando_version(&args(&["cmd", "-File", "x.ps1"])), args(&["cmd", "--version"]));
    assert_eq!(comando_version(&args(&["cmd.exe", "-File", "x.ps1"])), args(&["cmd.exe", "--version"]));
}

#[test]
fn comando_version_con_powershell_y_file_apunta_al_script() {
    assert_eq!(
        comando_version(&args(&["powershell", "-NoProfile", "-File", r"C:\scripts\diag.ps1", "-Otro"])),
        args(&["powershell", "-NoProfile", "-File", r"C:\scripts\diag.ps1", "--version"])
    );
    assert_eq!(
        comando_version(&args(&["pwsh", "-file", "diag.ps1"])),
        args(&["pwsh", "-file", "diag.ps1", "--version"])
    );
    assert_eq!(
        comando_version(&args(&[r"C:\Program Files\PowerShell\7\pwsh.exe", "-File", "diag.ps1"])),
        args(&[r"C:\Program Files\PowerShell\7\pwsh.exe", "-File", "diag.ps1", "--version"])
    );
    assert_eq!(
        comando_version(&args(&["powershell.exe", "-FILE", "diag.ps1"])),
        args(&["powershell.exe", "-FILE", "diag.ps1", "--version"])
    );
}

#[test]
fn comando_version_con_powershell_sin_file_usa_el_programa() {
    assert_eq!(comando_version(&args(&["powershell"])), args(&["powershell", "--version"]));
    assert_eq!(comando_version(&args(&["pwsh.exe"])), args(&["pwsh.exe", "--version"]));
    assert_eq!(
        comando_version(&args(&["powershell", "-Command", "Get-Host"])),
        args(&["powershell", "--version"])
    );
    // `-File` sin script: no hay nada a lo que apuntar.
    assert_eq!(comando_version(&args(&["powershell", "-File"])), args(&["powershell", "--version"]));
}

#[test]
fn comando_version_usa_el_primer_file() {
    assert_eq!(
        comando_version(&args(&["powershell", "-File", "uno.ps1", "-File", "dos.ps1"])),
        args(&["powershell", "-File", "uno.ps1", "--version"])
    );
}

/// Regresión v18: el comando trae `{orq}/agentes/x.ps1`; sin expandir la plantilla el script «no existía» (falso «sin CLI»).
#[tokio::test]
async fn el_diagnostico_expande_orq_antes_de_buscar_el_script() {
    let dir = std::env::temp_dir().join(format!("lince-diag-orq-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("agentes")).unwrap();
    std::fs::write(dir.join("agentes").join("agente-x.ps1"), "'1.2.3'").unwrap();
    let a = AgenteCfg {
        id: "x".into(),
        comando: ["powershell", "-NoProfile", "-File", "{orq}/agentes/agente-x.ps1", "-Pedido", "{archivo}"].iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    let d = diagnosticar(&a, &dir).await;
    assert!(d.existe, "el script existe en {}: {d:?}", d.ruta);
    assert!(!d.ruta.contains("{orq}"), "la ruta no lleva la plantilla: {}", d.ruta);
    let b = AgenteCfg { comando: vec!["powershell".into(), "-File".into(), "{orq}/agentes/no-esta.ps1".into()], ..a };
    assert!(!diagnosticar(&b, &dir).await.existe, "uno que de verdad falta sigue dando sin CLI");
    let _ = std::fs::remove_dir_all(&dir);
}
/// v18: el código entre backticks (`a | b > c`, `<div>`) no es una ruta. Antes, `[IO.Path]::IsPathRooted` lanzaba una excepción en
/// PowerShell 5.1 y el agente NVIDIA moría sin llamar a la API. Con `-SoloPreparar` el script arma el pedido y sale (sin llave ni red).
#[cfg(windows)]
#[test]
fn el_agente_nvidia_no_se_cae_con_codigo_entre_backticks() {
    let dir = std::env::temp_dir().join(format!("lince-nvidia-bt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("real.txt"), "hola\n").unwrap();
    let pedido = dir.join("pedido.md");
    std::fs::write(&pedido, "Revisa `real.txt`; el CSS `a | b > c`, el HTML `<div class=\"x\">hola</div>`, el glob `x*y?` y `cargo test`.").unwrap();
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("agentes").join("agente-nvidia.ps1");
    let o = std::process::Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-Pedido")
        .arg(&pedido)
        .args(["-Modelo", "x", "-SoloPreparar"])
        .current_dir(&dir)
        .env_remove("NVIDIA_API_KEY")
        .output()
        .unwrap();
    let (out, err) = (String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(o.status.success(), "el script falló: {out} {err}");
    assert!(out.contains("PREPARADO adjuntos=1"), "adjunta solo el archivo real: {out}");
}