//! Pruebas del parser del protocolo: cercos sin cerrar, órdenes encadenadas, código en línea,
//! bloques dentro de cuerpos, avisos y bloques de resultado completados.
use super::*;

fn agentes(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| (*s).to_string()).collect()
}

// ---------- cerco de código sin cerrar ----------

#[test]
fn cerco_sin_cerrar_ignora_lo_de_dentro_y_avisa_con_la_cantidad() {
    let t = "<orden para=\"a\">antes</orden>\n```\ntexto\n<orden para=\"b\">dos</orden>\n<orden para=\"c\">tres</orden>\n";
    let p = parsear(t);
    assert_eq!(
        p.ordenes,
        vec![("a".to_string(), "antes".to_string())],
        "las de antes del cerco sí se ejecutan"
    );
    assert!(
        p.avisos
            .contains(&"había un bloque de código sin cerrar; 2 órdenes ignoradas".to_string()),
        "aviso exacto esperado, llegó: {:?}",
        p.avisos
    );
}

#[test]
fn cerco_sin_cerrar_desde_el_inicio_solo_avisa() {
    let t = "```\n<orden para=\"a\">no</orden>\n";
    let p = parsear(t);
    assert!(
        p.ordenes.is_empty(),
        "no debe ejecutarse nada: {:?}",
        p.ordenes
    );
    assert!(
        p.avisos
            .contains(&"había un bloque de código sin cerrar; 1 órdenes ignoradas".to_string()),
        "aviso exacto esperado, llegó: {:?}",
        p.avisos
    );
}

#[test]
fn cerco_sin_cerrar_sin_ordenes_dentro_no_avisa() {
    let p = parsear("texto\n```\nsolo código, sin etiquetas\n");
    assert!(p.avisos.is_empty(), "no hay nada ignorado: {:?}", p.avisos);
    assert!(p.limpio.contains("solo código"), "{:?}", p.limpio);
}

// ---------- órdenes sin cierre encadenadas ----------

#[test]
fn orden_sin_cierre_seguida_de_otra_conserva_las_dos() {
    let p = parsear("<orden para=\"a\">uno\n<orden para=\"b\">dos</orden>");
    assert_eq!(
        p.ordenes,
        vec![
            ("a".to_string(), "uno".to_string()),
            ("b".to_string(), "dos".to_string())
        ],
        "la segunda no se pierde ni queda dentro de la primera"
    );
    assert!(
        p.avisos.is_empty(),
        "no falta ningún cierre: {:?}",
        p.avisos
    );
}

#[test]
fn tres_ordenes_sin_cierre_seguidas_se_conservan_todas() {
    let p = parsear("<orden para=\"a\">uno <orden para=\"b\">dos <orden para=\"c\">tres</orden>");
    assert_eq!(
        p.ordenes,
        vec![
            ("a".to_string(), "uno".to_string()),
            ("b".to_string(), "dos".to_string()),
            ("c".to_string(), "tres".to_string()),
        ]
    );
    assert!(p.avisos.is_empty(), "{:?}", p.avisos);
}

#[test]
fn orden_sin_cierre_al_final_no_se_ejecuta_y_avisa() {
    let p = parsear("Listo.\n<orden para=\"a\">pendiente");
    assert!(p.ordenes.is_empty(), "no debe ejecutarse: {:?}", p.ordenes);
    assert!(
        p.avisos.iter().any(|a| a.contains("sin cierre")),
        "debe avisar que falta el cierre: {:?}",
        p.avisos
    );
    assert!(p.limpio.contains("Listo."), "{:?}", p.limpio);
}

// ---------- código en línea ----------

#[test]
fn orden_en_codigo_en_linea_se_ignora_y_queda_en_limpio() {
    let t = "Así se escribe: `<orden para=\"a\">x</orden>` y listo.";
    let p = parsear(t);
    assert!(p.ordenes.is_empty(), "no debe ejecutarse: {:?}", p.ordenes);
    assert!(
        p.limpio.contains("`<orden para=\"a\">x</orden>`"),
        "el código en línea se conserva tal cual: {:?}",
        p.limpio
    );
}

#[test]
fn orden_en_codigo_en_linea_dentro_del_cuerpo_no_corta_la_orden() {
    let t = "<orden para=\"impl\">revisa `<orden para=\"x\">y</orden>` y sigue</orden>";
    let p = parsear(t);
    assert_eq!(
        p.ordenes,
        vec![(
            "impl".to_string(),
            "revisa `<orden para=\"x\">y</orden>` y sigue".to_string()
        )]
    );
}

#[test]
fn cuerpo_con_comillas_invertidas_normales_se_conserva() {
    let p = parsear("<orden para=\"impl\">edita `main.rs` y `api.rs`, sin tocar `tests/`</orden>");
    assert_eq!(
        p.ordenes,
        vec![(
            "impl".to_string(),
            "edita `main.rs` y `api.rs`, sin tocar `tests/`".to_string()
        )]
    );
}

// ---------- bloque cerrado dentro de un cuerpo ----------

#[test]
fn cuerpo_con_bloque_cerrado_se_captura_entero() {
    let t = r#"<orden para="a">mira:
```
</orden>
<orden para="b">no</orden>
```
</orden>"#;
    let p = parsear(t);
    assert_eq!(
        p.ordenes.len(),
        1,
        "solo hay una orden real: {:?}",
        p.ordenes
    );
    assert_eq!(p.ordenes[0].0, "a");
    assert_eq!(
        p.ordenes[0].1, "mira:\n```\n</orden>\n<orden para=\"b\">no</orden>\n```",
        "el cuerpo incluye el bloque entero, incluso el </orden> de dentro"
    );
}

// ---------- recordar sigue las mismas reglas ----------

#[test]
fn recordar_dentro_de_cerco_se_ignora() {
    let t = "Ejemplo:\n```\n<recordar>usa antlr</recordar>\n```\n<recordar>usa axum 0.8</recordar>";
    let p = parsear(t);
    assert_eq!(p.recordar, vec!["usa axum 0.8".to_string()]);
    assert!(
        p.limpio.contains("<recordar>usa antlr</recordar>"),
        "{:?}",
        p.limpio
    );
}

#[test]
fn recordar_en_codigo_en_linea_se_ignora() {
    let t = "Se escribe `<recordar>no</recordar>` así.";
    let p = parsear(t);
    assert!(p.recordar.is_empty(), "no debe guardarse: {:?}", p.recordar);
    assert!(
        p.limpio.contains("`<recordar>no</recordar>`"),
        "{:?}",
        p.limpio
    );
}

#[test]
fn recordar_dentro_de_cerco_sin_cerrar_se_ignora() {
    let t = "```\n<recordar>no</recordar>\n";
    let p = parsear(t);
    assert!(p.recordar.is_empty(), "no debe guardarse: {:?}", p.recordar);
}

// ---------- texto con acentos y emojis ----------

#[test]
fn acentos_y_emojis_antes_y_entre_etiquetas_no_rompen() {
    let t = "¡Hola! 🚀 acción: ñandú\n<orden para=\"explorador\">revisá ✅ `código`</orden>\n¿seguimos? 🎉\n<recordar>preferencia: café ☕</recordar>\nfin 👋";
    let p = parsear(t);
    assert_eq!(
        p.ordenes,
        vec![("explorador".to_string(), "revisá ✅ `código`".to_string())]
    );
    assert_eq!(p.recordar, vec!["preferencia: café ☕".to_string()]);
    assert!(
        p.limpio.contains('🚀') && p.limpio.contains('🎉') && p.limpio.contains('👋'),
        "los emojis del texto quedan en limpio: {:?}",
        p.limpio
    );
}

// ---------- límite de rondas ----------

#[test]
fn aviso_rondas_dice_el_limite_y_cuantas_quedaron() {
    let a = aviso_rondas(4);
    assert!(a.contains("límite de rondas"), "{a}");
    assert!(a.contains('4'), "debe decir cuántas: {a}");
    assert!(a.contains("no se ejecutaron"), "{a}");
}

#[test]
fn aviso_rondas_con_una_sola_orden_menciona_el_uno() {
    let a = aviso_rondas(1);
    assert!(a.contains('1'), "{a}");
    assert!(a.contains("no se ejecutaron"), "{a}");
}

// ---------- completar_fallidos ----------

#[test]
fn completar_fallidos_rellena_los_abortados_y_conserva_los_demas() {
    let para = agentes(&["explorador", "neon", "implementador"]);
    let mut bloques = vec![(2usize, "ya estaba".to_string())];
    completar_fallidos(&para, &mut bloques);
    assert_eq!(bloques.len(), 3, "uno por agente: {:?}", bloques);
    assert_eq!(
        bloques[2],
        (2, "ya estaba".to_string()),
        "el existente no se toca"
    );
    assert_eq!(bloques[0].0, 0);
    assert_eq!(bloques[1].0, 1);
    assert!(bloques[0].1.contains("explorador"), "{}", bloques[0].1);
    assert!(bloques[1].1.contains("neon"), "{}", bloques[1].1);
    for (_, b) in bloques.iter().take(2) {
        assert!(b.contains("resultado"), "{b}");
        assert!(b.contains("fallo"), "{b}");
        assert!(b.contains("</resultado>"), "{b}");
    }
}

#[test]
fn completar_fallidos_deja_los_bloques_ordenados_por_indice() {
    let para = agentes(&["a", "b", "c"]);
    let mut bloques = vec![(2usize, "dos".to_string()), (0usize, "cero".to_string())];
    completar_fallidos(&para, &mut bloques);
    let indices: Vec<usize> = bloques.iter().map(|(i, _)| *i).collect();
    assert_eq!(indices, vec![0, 1, 2]);
    assert_eq!(bloques[0].1, "cero");
    assert_eq!(bloques[2].1, "dos");
    assert!(
        bloques[1].1.contains('b'),
        "falta el fallo de b: {}",
        bloques[1].1
    );
}

#[test]
fn completar_fallidos_sin_faltantes_no_agrega_nada() {
    let para = agentes(&["a", "b"]);
    let mut bloques = vec![(1usize, "uno".to_string()), (0usize, "cero".to_string())];
    completar_fallidos(&para, &mut bloques);
    assert_eq!(bloques.len(), 2, "no debe duplicar: {:?}", bloques);
    assert_eq!(bloques[0], (0, "cero".to_string()));
    assert_eq!(bloques[1], (1, "uno".to_string()));
}
