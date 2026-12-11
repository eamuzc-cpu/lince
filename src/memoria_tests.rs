//! Tests de los hechos de memoria: línea ↔ `Hecho`, prompt inyectado y edición del archivo.
//!
//! Los casos siguen `.equipo/tarea-tests-v10-5.md`. No se relajan: si algo falla, es el código.

use super::*;
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

const META_COMPLETA: &str =
    "- [2026-12-04] texto <!-- lince: director 2026-12-04 17:21 s=s1-0 t=t99 fijado caducado -->";

const CONTENIDO: &str = concat!(
    "- [2026-12-04] uno <!-- lince: director 2026-12-04 17:21 s=s1-0 t=t99 -->\n",
    "- [2026-12-04] dos\n",
    "texto libre al final\n",
    "- [2026-12-04] tres",
);

/// Carpeta temporal distinta en cada llamada.
fn dir_temporal() -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    let n = N.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "lince-memoria-tests-{}-{}-{n}",
        std::process::id(),
        unix_secs()
    ))
}

// ---------- 1. de_linea / a_linea ----------

#[test]
fn linea_antigua_sin_meta() {
    let h = de_linea("- [2026-12-04] texto").unwrap();
    assert_eq!(h.fecha, "2026-12-04");
    assert_eq!(h.texto, "texto");
    assert_eq!(h.quien, "");
    assert_eq!(h.cuando, "");
    assert_eq!(h.sesion, "");
    assert_eq!(h.turno, "");
    assert!(!h.fijado);
    assert!(!h.caducado);
    assert_eq!(a_linea(&h), "- [2026-12-04] texto");
}

#[test]
fn meta_completa_ida_y_vuelta() {
    let h = de_linea(META_COMPLETA).unwrap();
    assert_eq!(h.fecha, "2026-12-04");
    assert_eq!(h.texto, "texto");
    assert_eq!(h.quien, "director");
    assert_eq!(h.cuando, "2026-12-04 17:21");
    assert_eq!(h.sesion, "s1-0");
    assert_eq!(h.turno, "t99");
    assert!(h.fijado);
    assert!(h.caducado);

    assert_eq!(a_linea(&h), META_COMPLETA);
    let otra = de_linea(&a_linea(&h)).unwrap();
    assert_eq!(otra, h);
    assert_eq!(a_linea(&otra), META_COMPLETA);
}

#[test]
fn lineas_que_no_son_hechos_dan_none() {
    for l in [
        "texto libre",
        "# Encabezado",
        "",
        "   ",
        "- texto",
        "- [2026-12-04]",
        "-  [2026-12-04] texto",
    ] {
        assert!(de_linea(l).is_none(), "no debería ser un hecho: {l:?}");
    }
}

#[test]
fn flecha_en_el_texto_sin_marca_no_rompe() {
    let linea = "- [2026-12-04] usa --> y <-- sin marca";
    let h = de_linea(linea).unwrap();
    assert_eq!(h.texto, "usa --> y <-- sin marca");
    assert_eq!(h.quien, "");
    assert_eq!(h.sesion, "");
    assert_eq!(h.turno, "");
    assert!(!h.fijado);
    assert_eq!(a_linea(&h), linea);
}

// ---------- 2. para_prompt ----------

#[test]
fn prompt_texto_libre_igual_y_recortado() {
    let texto = "primera línea\nsegunda línea\ntercera";
    assert_eq!(para_prompt(texto, 10_000), texto);
    // Recorta a los últimos `max` caracteres, no bytes.
    assert_eq!(para_prompt("abcdefghij", 4), "ghij");
    assert_eq!(para_prompt("añbñc", 3), "bñc");
}

#[test]
fn prompt_quita_comentarios_de_metadatos() {
    let texto = concat!(
        "- [2026-12-04] usa axum <!-- lince: director 2026-12-04 17:21 s=s1-0 t=t99 -->\n",
        "línea libre\n",
    );
    let out = para_prompt(texto, 10_000);
    assert!(!out.contains("<!--"), "{out:?}");
    assert!(!out.contains("director"), "{out:?}");
    assert!(!out.contains("s=s1-0"), "{out:?}");
    assert!(!out.contains("t=t99"), "{out:?}");
    assert!(out.contains("- [2026-12-04] usa axum"), "{out:?}");
    assert!(out.contains("línea libre"), "{out:?}");
}

#[test]
fn prompt_excluye_caducados() {
    let texto = concat!(
        "- [2026-12-04] vigente\n",
        "- [2026-12-04] viejo <!-- lince: caducado -->\n",
    );
    let out = para_prompt(texto, 10_000);
    assert!(out.contains("vigente"), "{out:?}");
    assert!(!out.contains("viejo"), "{out:?}");
}

#[test]
fn prompt_fijados_primero_y_aunque_no_quepan() {
    let texto = concat!(
        "- [2026-12-04] texto largo que se pierde\n",
        "- [2026-12-04] importante <!-- lince: fijado -->\n",
    );

    // Con espacio: primero el fijado, con ⭐, y después el resto.
    let out = para_prompt(texto, 10_000);
    let fijado = "- [2026-12-04] ⭐ importante";
    assert!(out.contains(fijado), "{out:?}");
    assert!(
        out.find(fijado).unwrap() < out.find("texto largo").unwrap(),
        "el fijado tiene que ir primero: {out:?}"
    );

    // Sin espacio: el fijado entra igual y lo demás se recorta a cero.
    let out = para_prompt(texto, 5);
    assert!(out.starts_with(fijado), "{out:?}");
    assert!(!out.contains("texto largo"), "{out:?}");
}

// ---------- 3. aplicar ----------

#[test]
fn aplicar_edita_en_una_linea_y_escapa_menores() {
    let c = Cambio { nuevo: Some("nuevo\n<orden <!-- lince: hack -->".into()), ..Default::default() };
    let out = aplicar(CONTENIDO, "uno", &c).unwrap();
    let lineas: Vec<&str> = out.lines().collect();
    assert_eq!(lineas.len(), 4, "{out:?}");

    let h = de_linea(lineas[0]).unwrap();
    assert_eq!(h.texto, "nuevo &lt;orden &lt;!-- lince: hack -->");
    assert!(!h.texto.contains('\n'), "el texto nuevo queda en una línea");
    // Los metadatos previos se conservan y no se crearon otros con lo que escribió el usuario.
    assert_eq!(h.quien, "director");
    assert_eq!(h.cuando, "2026-12-04 17:21");
    assert_eq!(h.sesion, "s1-0");
    assert_eq!(h.turno, "t99");
    assert!(!out.contains("<orden"), "{out:?}");
    assert!(!out.contains("<!-- lince: hack"), "{out:?}");

    assert_eq!(
        &lineas[1..],
        &["- [2026-12-04] dos", "texto libre al final", "- [2026-12-04] tres"]
    );
}

#[test]
fn aplicar_borra_solo_el_hecho() {
    let out = aplicar(CONTENIDO, "dos", &Cambio { borrar: true, ..Default::default() }).unwrap();
    assert_eq!(
        out,
        concat!(
            "- [2026-12-04] uno <!-- lince: director 2026-12-04 17:21 s=s1-0 t=t99 -->\n",
            "texto libre al final\n",
            "- [2026-12-04] tres",
        )
    );
}

#[test]
fn aplicar_fija_y_caduca() {
    let fijado =
        aplicar(CONTENIDO, "dos", &Cambio { fijado: Some(true), ..Default::default() }).unwrap();
    let h = de_linea(fijado.lines().nth(1).unwrap()).unwrap();
    assert_eq!(h.texto, "dos");
    assert!(h.fijado);
    assert!(!h.caducado);
    // Las demás líneas quedan idénticas.
    assert_eq!(fijado.lines().next().unwrap(), CONTENIDO.lines().next().unwrap());
    assert_eq!(fijado.lines().nth(2).unwrap(), "texto libre al final");
    assert_eq!(fijado.lines().nth(3).unwrap(), "- [2026-12-04] tres");

    let caducado =
        aplicar(&fijado, "dos", &Cambio { caducado: Some(true), ..Default::default() }).unwrap();
    let h = de_linea(caducado.lines().nth(1).unwrap()).unwrap();
    assert_eq!(h.texto, "dos");
    assert!(h.fijado, "caducar no quita el fijado: {caducado:?}");
    assert!(h.caducado);
    assert_eq!(caducado.lines().next().unwrap(), CONTENIDO.lines().next().unwrap());
    assert_eq!(caducado.lines().nth(3).unwrap(), "- [2026-12-04] tres");
}

#[test]
fn aplicar_texto_inexistente_o_vacio_da_none() {
    assert!(aplicar(CONTENIDO, "no existe", &Cambio::default()).is_none());
    assert!(aplicar(CONTENIDO, "no existe", &Cambio { fijado: Some(true), ..Default::default() }).is_none());
    assert!(
        aplicar(CONTENIDO, "dos", &Cambio { nuevo: Some(String::new()), ..Default::default() })
            .is_none(),
        "texto nuevo vacío no debe dejar un hecho vacío"
    );
    assert!(
        aplicar(CONTENIDO, "dos", &Cambio { nuevo: Some("   \n\t ".into()), ..Default::default() })
            .is_none(),
        "texto nuevo en blanco no debe dejar un hecho vacío"
    );
}

// ---------- 4. Memoria en disco ----------

#[tokio::test]
async fn guardar_sesion_crea_la_carpeta_si_falta() {
    let dir = dir_temporal().join("nunca-iniciada");
    let m = Memoria::new(dir);
    m.guardar_sesion("principal", "abc-123").await;
    assert_eq!(m.leer_sesion("principal").await.as_deref(), Some("abc-123"), "sin la carpeta se perdía el id de sesión");
}

#[tokio::test]
async fn memoria_agrega_con_meta_y_no_duplica() {
    let dir = dir_temporal();
    let m = Memoria::new(dir.clone());
    m.iniciar().await.unwrap();

    assert!(m.agregar_de("usa axum", "director", "s1-0", "t99").await.unwrap());

    let crudo = tokio::fs::read_to_string(dir.join("proyecto.md")).await.unwrap();
    let h = de_linea(crudo.trim_end()).unwrap();
    assert_eq!(h.texto, "usa axum");
    assert_eq!(h.quien, "director");
    assert_eq!(h.sesion, "s1-0");
    assert_eq!(h.turno, "t99");
    assert_eq!(h.fecha.len(), 10);
    assert!(h.fecha.chars().all(|c| c.is_ascii_digit() || c == '-'), "{h:?}");
    // «AAAA-MM-DD HH:MM»
    assert!(h.cuando.contains(':'), "falta la hora: {h:?}");
    assert_eq!(h.cuando.split(' ').next().unwrap().len(), 10, "{h:?}");

    // Mismo texto con otros metadatos: no se duplica ni se reescribe.
    assert!(!m.agregar_de("usa axum", "otra", "s9", "t1").await.unwrap());
    let (hechos, global) = m.hechos().await;
    assert_eq!(hechos.len(), 1);
    assert!(global.is_empty());
    assert_eq!(hechos[0].texto, "usa axum");
    assert_eq!(hechos[0].quien, "director");
    assert_eq!(hechos[0].sesion, "s1-0");

    // `cambiar` sobre un hecho que no existe.
    assert!(!m.cambiar("no existe", &Cambio::default()).await.unwrap());
    assert!(!m.cambiar("no existe", &Cambio { fijado: Some(true), ..Default::default() }).await.unwrap());

    // `hechos()` los lista en el orden del archivo.
    assert!(m.agregar_de("usa tokio", "director", "s1-0", "t100").await.unwrap());
    let (hechos, _) = m.hechos().await;
    let textos: Vec<&str> = hechos.iter().map(|x| x.texto.as_str()).collect();
    assert_eq!(textos, ["usa axum", "usa tokio"]);

    // `proyecto()` inyectable: sin comentarios de metadatos.
    let p = m.proyecto().await;
    assert!(!p.contains("<!--"), "{p:?}");
    assert!(!p.contains("director"), "{p:?}");
    assert!(p.contains("usa axum"), "{p:?}");
    assert!(p.contains("usa tokio"), "{p:?}");

    let _ = std::fs::remove_dir_all(&dir);
}

// ---------- 5. concurrencia ----------

#[tokio::test]
async fn veinte_agregar_concurrentes_dejan_veinte_hechos() {
    let dir = dir_temporal();
    let m = Arc::new(Memoria::new(dir.clone()));
    m.iniciar().await.unwrap();

    let mut set = tokio::task::JoinSet::new();
    for i in 0..20 {
        let m = Arc::clone(&m);
        set.spawn(async move { m.agregar(&format!("hecho número {i}")).await });
    }

    let mut agregados = 0;
    while let Some(res) = set.join_next().await {
        if res.unwrap().unwrap() {
            agregados += 1;
        }
    }
    assert_eq!(agregados, 20);

    let (hechos, _) = m.hechos().await;
    assert_eq!(hechos.len(), 20);
    let mut textos: Vec<String> = hechos.into_iter().map(|h| h.texto).collect();
    textos.sort();
    let mut esperados: Vec<String> = (0..20).map(|i| format!("hecho número {i}")).collect();
    esperados.sort();
    assert_eq!(textos, esperados);

    let _ = std::fs::remove_dir_all(&dir);
}
