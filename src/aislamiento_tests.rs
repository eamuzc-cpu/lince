use super::*;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Carpeta temporal única por test, bajo `std::env::temp_dir()`.
fn temp_dir(test: &str) -> PathBuf {
    static N: AtomicU32 = AtomicU32::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let p = std::env::temp_dir().join(format!("lince-aislamiento-{test}-{}-{nanos}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn deny(v: &Value) -> Vec<String> {
    v["permissions"]["deny"].as_array().expect("permissions.deny debe ser una lista").iter().map(|x| x.as_str().expect("cada regla deny es texto").to_string()).collect()
}

#[test]
fn ruta_regla_usa_letra_minuscula_y_barras() {
    assert_eq!(ruta_regla(Path::new(r"C:\Users\x\orq")), "//c/Users/x/orq");
    // Solo baja la letra de unidad: el resto del texto conserva su caja.
    assert_eq!(ruta_regla(Path::new(r"D:\Datos\Proyecto")), "//d/Datos/Proyecto");
}

#[test]
fn generar_aislado_agrega_reglas_y_conserva_las_claves() {
    let tmp = temp_dir("generar-conserva");
    let orq = tmp.join("orq");
    let datos = tmp.join("datos");
    std::fs::create_dir_all(&orq).unwrap();
    std::fs::create_dir_all(&datos).unwrap();

    let original = json!({
        "disableAllHooks": true,
        "enabledPlugins": {"x@y": false},
        "permissions": {"allow": ["Bash(ls)"], "deny": ["Read(vieja-regla)"]},
        "otra": {"n": 5},
    });
    std::fs::write(orq.join("claude-aislado.json"), original.to_string()).unwrap();

    let generado = generar_aislado(&orq, &datos).unwrap();
    assert_eq!(generado, orq.join("memoria").join("claude-aislado.gen.json"));
    assert!(generado.is_file(), "debe escribir el JSON generado");

    let v: Value = serde_json::from_str(&std::fs::read_to_string(&generado).unwrap()).unwrap();
    // Las claves originales quedan intactas.
    assert_eq!(v["disableAllHooks"], json!(true));
    assert_eq!(v["enabledPlugins"]["x@y"], json!(false));
    assert_eq!(v["otra"]["n"], json!(5));
    assert_eq!(v["permissions"]["allow"], json!(["Bash(ls)", "WebSearch", "WebFetch"]), "conserva las allow previas y suma la web");

    // Y se suman las reglas de cada carpeta, conservando las deny previas.
    let reglas = deny(&v);
    assert!(reglas.contains(&"Read(vieja-regla)".to_string()), "conserva las reglas deny previas: {reglas:?}");
    for carpeta in [&orq, &datos] {
        let r = ruta_regla(carpeta);
        for regla in [format!("Read({r}/**)"), format!("Edit({r}/**)")] {
            assert!(reglas.contains(&regla), "falta {regla} en {reglas:?}");
        }
    }

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn generar_aislado_crea_memoria_y_permissions_si_faltan() {
    let tmp = temp_dir("generar-minimo");
    let orq = tmp.join("orq");
    let datos = tmp.join("datos");
    std::fs::create_dir_all(&orq).unwrap();
    std::fs::create_dir_all(&datos).unwrap();
    std::fs::write(orq.join("claude-aislado.json"), r#"{"a": 1}"#).unwrap();

    let generado = generar_aislado(&orq, &datos).unwrap();
    assert!(orq.join("memoria").is_dir(), "debe crear <orq>/memoria");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&generado).unwrap()).unwrap();
    assert_eq!(v["a"], json!(1));
    assert_eq!(v["permissions"]["allow"], json!(["WebSearch", "WebFetch"]), "la web (solo lectura) no queda pidiendo permiso");

    let reglas = deny(&v);
    // Cuatro de las carpetas (Read y Edit por cada una) y seis de shell (Bash y PowerShell por cada patrón).
    assert_eq!(reglas.len(), 10, "Read/Edit de las dos carpetas y shell de sus nombres: {reglas:?}");
    for carpeta in [&orq, &datos] {
        let r = ruta_regla(carpeta);
        for regla in [format!("Read({r}/**)"), format!("Edit({r}/**)")] {
            assert!(reglas.contains(&regla), "falta {regla} en {reglas:?}");
        }
    }

    // Un comando de shell que nombre la carpeta del orquestador también queda fuera.
    for regla in ["Bash(*orq*)", "PowerShell(*orq*)"] {
        assert!(reglas.contains(&regla.to_string()), "falta {regla} en {reglas:?}");
    }
    // Y la de datos se bloquea nombrada solo por el último tramo, con ambas barras.
    let padre = tmp.file_name().expect("la carpeta temporal tiene nombre").to_string_lossy().into_owned();
    for patron in [format!("{padre}\\datos"), format!("{padre}/datos")] {
        for herramienta in ["Bash", "PowerShell"] {
            let regla = format!("{herramienta}(*{patron}*)");
            assert!(reglas.contains(&regla), "falta {regla} en {reglas:?}");
        }
    }

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn generar_aislado_falla_sin_archivo_o_sin_objeto() {
    let tmp = temp_dir("generar-falla");
    let orq = tmp.join("orq");
    let datos = tmp.join("datos");
    std::fs::create_dir_all(&orq).unwrap();
    let entrada = orq.join("claude-aislado.json");

    assert!(generar_aislado(&orq, &datos).is_err(), "sin claude-aislado.json debe fallar");

    for contenido in ["[1, 2, 3]", "\"texto\"", "42", "{ roto"] {
        std::fs::write(&entrada, contenido).unwrap();
        assert!(generar_aislado(&orq, &datos).is_err(), "{contenido:?} no es un objeto JSON válido");
    }
    assert!(!orq.join("memoria").join("claude-aislado.gen.json").exists(), "un fallo no deja el generado");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn migrar_cuentas_renombra_y_crea_el_padre() {
    let tmp = temp_dir("migrar-renombra");
    let viejo = tmp.join("viejo");
    std::fs::create_dir_all(&viejo).unwrap();
    std::fs::write(viejo.join("cuenta.json"), "ana").unwrap();

    let nuevo = tmp.join("nuevo").join("padre").join("cuentas");
    let res = migrar_cuentas(&viejo, &nuevo);

    assert_eq!(res, nuevo);
    assert!(!viejo.exists(), "el viejo se renombra");
    assert_eq!(std::fs::read_to_string(nuevo.join("cuenta.json")).unwrap(), "ana");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn migrar_cuentas_usa_un_destino_vacio() {
    let tmp = temp_dir("migrar-vacio");
    let viejo = tmp.join("viejo");
    std::fs::create_dir_all(&viejo).unwrap();
    std::fs::write(viejo.join("cuenta.json"), "ana").unwrap();
    let nuevo = tmp.join("cuentas");
    std::fs::create_dir_all(&nuevo).unwrap();

    let res = migrar_cuentas(&viejo, &nuevo);

    assert_eq!(res, nuevo);
    assert!(!viejo.exists(), "el viejo se mueve al destino vacío");
    assert!(nuevo.join("cuenta.json").is_file());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn migrar_cuentas_no_pisa_un_destino_con_contenido() {
    let tmp = temp_dir("migrar-ocupado");
    let viejo = tmp.join("viejo");
    std::fs::create_dir_all(&viejo).unwrap();
    std::fs::write(viejo.join("viejo.txt"), "viejo").unwrap();
    let nuevo = tmp.join("cuentas");
    std::fs::create_dir_all(&nuevo).unwrap();
    std::fs::write(nuevo.join("actual.txt"), "actual").unwrap();

    let res = migrar_cuentas(&viejo, &nuevo);

    assert_eq!(res, nuevo);
    assert_eq!(std::fs::read_to_string(nuevo.join("actual.txt")).unwrap(), "actual", "el contenido del destino no se toca");
    assert!(!nuevo.join("viejo.txt").exists(), "no se mezcla el viejo en el destino");
    assert_eq!(std::fs::read_to_string(viejo.join("viejo.txt")).unwrap(), "viejo", "el viejo queda intacto");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn migrar_cuentas_sin_origenes_devuelve_el_destino() {
    let tmp = temp_dir("migrar-ninguno");
    let viejo = tmp.join("viejo");
    let nuevo = tmp.join("a").join("b");

    assert_eq!(migrar_cuentas(&viejo, &nuevo), nuevo);
    assert!(!viejo.exists());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn ve_orquestador_compara_por_componentes() {
    let tmp = temp_dir("ve-orq");
    let carpeta = tmp.join("carpeta");
    let orq = carpeta.join("orq");
    std::fs::create_dir_all(orq.join("sub")).unwrap();
    let carpeta2 = tmp.join("carpeta2");
    std::fs::create_dir_all(&carpeta2).unwrap();

    assert!(ve_orquestador(&orq, &orq), "la propia carpeta se ve a sí misma");
    assert!(ve_orquestador(&carpeta, &orq), "el orquestador está dentro de su carpeta");
    assert!(ve_orquestador(&tmp, &orq), "un ancestro ve al orquestador");
    assert!(ve_orquestador(&orq.join("sub"), &orq), "una subcarpeta del orquestador");

    // Prefijos parecidos no cuentan: se compara por componentes.
    assert!(!ve_orquestador(&carpeta2, &orq), "carpeta2 no contiene a carpeta/orq");
    assert!(!ve_orquestador(&carpeta.join("orq2"), &orq), "orq2 no es orq");
    assert!(!ve_orquestador(&tmp.join("otra"), &orq), "una carpeta hermana no lo contiene");

    let _ = std::fs::remove_dir_all(&tmp);
}

// -------------------- variables de entorno sensibles --------------------

#[test]
fn sensible_bloquea_llaves_y_tokens_por_nombre() {
    let sin_permitidas: &[String] = &[];
    for nombre in ["DEEPSEEK_API_KEY", "GITHUB_TOKEN", "AWS_SECRET_ACCESS_KEY", "my_secret"] {
        assert!(crate::agente::sensible(nombre, sin_permitidas), "{nombre} no debe heredarse");
    }
    for nombre in ["PATH", "HOME", "TOKENIZER_PATH", "API_KEY_FILE"] {
        assert!(!crate::agente::sensible(nombre, sin_permitidas), "{nombre} no es sensible y debe heredarse");
    }
}

#[test]
fn sensible_respeta_las_permitidas_sin_distinguir_mayusculas() {
    let permitidas = vec!["mi_token".to_string()];
    assert!(!crate::agente::sensible("MI_TOKEN", &permitidas), "la permitida se compara sin distinguir mayúsculas");
    assert!(!crate::agente::sensible("mi_token", &permitidas));
    // Solo exime ese nombre exacto: otras llaves siguen fuera.
    assert!(crate::agente::sensible("OTRO_TOKEN", &permitidas));
    assert!(crate::agente::sensible("MI_SECRET", &permitidas));
}

#[test]
fn generar_agy_director_escribe_politica_restrictiva() {
    let tmp = temp_dir("agy-dir");
    let ruta = generar_agy_director(&tmp).unwrap();
    assert_eq!(ruta, ruta_agy_director(&tmp));
    assert!(ruta.is_file());
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&ruta).unwrap()).unwrap();
    assert_eq!(v["toolPermission"], json!("request-review"));
    let deny = deny(&v);
    for h in ["write_file", "replace_file_content", "run_command"] {
        assert!(deny.contains(&h.to_string()), "falta bloquear {h}: {deny:?}");
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
