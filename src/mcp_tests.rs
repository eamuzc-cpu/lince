use super::*;

// Salida real de `claude mcp list`, con la cabecera que debe ignorarse.
const SALIDA_REAL: &str = r#"Checking MCP server health…

claude.ai Claude Docs: https://api.anthropic.com/v1/pages/mcp - ✔ Connected
plugin:figma:figma: https://mcp.figma.com/mcp (HTTP) - ! Needs authentication
comfyui: cmd /c npx -y comfyui-mcp - ✔ Connected
MCP_DOCKER: docker mcp gateway run - ✘ Failed to connect — CONNECTION_CLOSED: Connection closed
"#;

#[test]
fn parsear_lista_de_la_salida_real() {
    let lista = parsear_lista(SALIDA_REAL);
    assert_eq!(lista.len(), 4, "lista: {lista:#?}");

    let origenes: Vec<&str> = lista.iter().map(|m| m.origen.as_str()).collect();
    assert_eq!(origenes, vec!["claude.ai", "plugin", "usuario", "usuario"]);

    let estados: Vec<&str> = lista.iter().map(|m| m.estado.as_str()).collect();
    assert_eq!(estados, vec!["ok", "auth", "ok", "fallo"]);

    assert_eq!(lista[0].nombre, "claude.ai Claude Docs");
    assert_eq!(lista[0].destino, "https://api.anthropic.com/v1/pages/mcp");
    assert_eq!(lista[1].nombre, "plugin:figma:figma");
    assert_eq!(lista[2].nombre, "comfyui");
    assert_eq!(lista[2].destino, "cmd /c npx -y comfyui-mcp");
    assert_eq!(lista[3].nombre, "MCP_DOCKER");
    assert_eq!(lista[3].destino, "docker mcp gateway run");
}

#[test]
fn parsear_lista_ignora_lo_que_no_es_un_servidor() {
    assert!(parsear_lista("").is_empty());
    assert!(parsear_lista("una linea basura sin separador").is_empty());
    assert!(parsear_lista("Checking MCP server health…\n\nNo MCP servers configured.").is_empty());
    // Con ": " pero sin " - " tampoco es una línea de servidor.
    assert!(parsear_lista("algo: raro\n").is_empty());
}

#[test]
fn nombre_valido_solo_permite_nombres_seguros() {
    for bueno in ["comfyui", "MCP_DOCKER", "a.b-c"] {
        assert!(nombre_valido(bueno), "debería aceptar {bueno:?}");
    }
    let largo = "a".repeat(65);
    for malo in ["", ".oculto", "a/b", "a b", "..\\x", largo.as_str()] {
        assert!(!nombre_valido(malo), "debería rechazar {malo:?}");
    }
}

#[test]
fn definiciones_usuario_une_global_y_del_proyecto() {
    let home = std::env::temp_dir().join("mcp_tests_definiciones_usuario_home");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).expect("crear home temporal");
    let json = r#"{
        "mcpServers": {"a": {"command": "x"}},
        "projects": {
            "C:/proj": {"mcpServers": {"b": {"command": "y"}}},
            "D:/otro": {"mcpServers": {"c": {}}}
        }
    }"#;
    std::fs::write(home.join(".claude.json"), json).expect("escribir .claude.json");

    let defs = definiciones_usuario(&home, Path::new("C:\\proj"));
    assert!(defs.contains_key("a"), "falta el global: {defs:?}");
    assert!(defs.contains_key("b"), "falta el del proyecto: {defs:?}");
    assert!(!defs.contains_key("c"), "no debe traer otro proyecto: {defs:?}");
    assert_eq!(defs["a"]["command"], "x");
    assert_eq!(defs["b"]["command"], "y");

    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn asignar_en_texto_conserva_comentarios_y_agentes() {
    let original = r#"# nota importante

[director]
id = "d"

[[agentes]]
id = "uno"
mcp = []

[[agentes]]
id = "dos"
"#;
    let texto = asignar_en_texto(original, "uno", "web", true).expect("activar web");
    assert!(texto.contains("# nota importante"), "se perdió el comentario:\n{texto}");
    assert!(texto.contains(r#"mcp = ["web"]"#), "no se activó web:\n{texto}");

    let texto = asignar_en_texto(&texto, "uno", "db", true).expect("activar db");
    assert!(texto.contains(r#"mcp = ["web", "db"]"#), "no se activó db:\n{texto}");

    let texto = asignar_en_texto(&texto, "uno", "web", false).expect("desactivar web");
    assert!(texto.contains(r#"mcp = ["db"]"#), "no se desactivó web:\n{texto}");
    assert!(texto.contains("# nota importante"), "se perdió el comentario:\n{texto}");
    // El otro agente sigue en el archivo.
    assert!(texto.contains(r#"id = "dos""#), "se perdió el agente dos:\n{texto}");

    assert!(asignar_en_texto(&texto, "tres", "web", true).is_err(), "un agente inexistente debe devolver Err");
}
