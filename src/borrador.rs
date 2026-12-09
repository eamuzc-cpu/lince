//! «Borrador gratis, revisión pro» (v25): el primer borrador lo hace un modelo gratis y el puesto que pidió el Director solo
//! revisa su diff y corrige. Aquí lo que no ejecuta nada: a quién pedir el borrador, qué se le pide al pro y cuánto se ahorró.
use crate::config::{Config, ModeloCfg, NivelCosto};

/// ¿La orden es sobre todo de código?
fn es_codigo(orden: &str) -> bool {
    let t = orden.to_lowercase();
    [".rs", ".js", ".ts", ".py", ".go", ".java", ".kt", ".css", ".html", ".ps1", ".sql", ".toml", "función", "test", "compil"].iter().any(|x| t.contains(x))
}

/// Los modelos gratis que pueden editar, el más conveniente primero: para código, los más capaces (los que también pueden
/// dirigir); para texto, los demás. Dentro de cada grupo manda el orden de tu catálogo.
pub fn candidatos<'a>(cfg: &'a Config, orden: &str) -> Vec<&'a ModeloCfg> {
    let mut v: Vec<&ModeloCfg> = cfg.modelos.iter().filter(|m| m.costo == NivelCosto::Gratis && m.puede_editar).collect();
    let codigo = es_codigo(orden);
    v.sort_by_key(|m| m.puede_dirigir != codigo);
    v
}

/// Lo que recibe el puesto pro cuando ya hay borrador aplicado.
pub fn pedido_de_revision(orden: &str, modelo: &str, diff: &str) -> String {
    format!(
        "Ya hay un primer borrador aplicado en la carpeta (lo hizo {modelo}, un modelo gratuito). Revisa su diff contra el pedido y \
         corrige solo lo que esté mal, falte o sobre; si está bien, no cambies nada. Responde breve: qué corregiste y cómo quedó.\n\n\
         <pedido_original>\n{orden}\n</pedido_original>\n\n<diff_del_borrador>\n{diff}\n</diff_del_borrador>"
    )
}

/// Ahorro ESTIMADO: lo que habría costado generar el borrador al precio del pro (USD por millón) menos lo que gastó el pro
/// revisando. `None` si no conocemos su precio. Puede salir negativo: revisar también cuesta.
pub fn ahorro_usd(precio_entrada: f64, precio_salida: f64, borrador_in: u64, borrador_out: u64, usd_revision: f64) -> Option<f64> {
    if precio_entrada <= 0.0 && precio_salida <= 0.0 {
        return None;
    }
    Some((borrador_in as f64 * precio_entrada + borrador_out as f64 * precio_salida) / 1e6 - usd_revision)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOML: &str = r#"
[[modelos]]
id = "rapido"
nombre = "Rápido"
comando = ["x"]
costo = "gratis"
[[modelos]]
id = "capaz"
nombre = "Capaz"
comando = ["x"]
costo = "gratis"
puede_dirigir = true
[[modelos]]
id = "lee"
nombre = "Solo lee"
comando = ["x"]
costo = "gratis"
puede_editar = false
[[modelos]]
id = "pago"
nombre = "Pago"
comando = ["x"]
puede_dirigir = true
[director]
id = "director"
nombre = "D"
modelo_id = "pago"
[[agentes]]
id = "a"
nombre = "A"
modelo_id = "pago"
"#;

    #[test]
    fn solo_gratis_que_editan_y_segun_el_tipo() {
        let cfg = Config::desde_texto(TOML).unwrap();
        let ids = |o: &str| candidatos(&cfg, o).iter().map(|m| m.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids("arregla la función en src/main.rs"), ["capaz", "rapido"]);
        assert_eq!(ids("redacta la nota de la reunión"), ["rapido", "capaz"]);
    }

    #[test]
    fn el_ahorro_es_estimado_y_puede_ser_negativo() {
        assert_eq!(ahorro_usd(0.0, 0.0, 10, 10, 1.0), None);
        assert_eq!(ahorro_usd(3.0, 15.0, 1_000_000, 100_000, 0.5), Some(4.0));
        assert!(ahorro_usd(3.0, 15.0, 1000, 100, 1.0).unwrap() < 0.0);
    }
}
