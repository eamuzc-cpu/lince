<p align="center">
  <img src="assets/logo.svg" alt="Logotipo de Lince" width="120">
</p>

<h1 align="center">LINCE</h1>

<p align="center"><strong>Dirige tu propio equipo de IA en 3D.</strong></p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-estable-b7410e" alt="Rust">
  <img src="https://img.shields.io/badge/Three.js-3D-111111" alt="Three.js">
  <img src="https://img.shields.io/badge/Windows-10_%7C_11-0078d4" alt="Windows 10 y 11">
  <img src="https://img.shields.io/badge/licencia-MIT-2ea44f" alt="Licencia MIT">
  <a href="#es-local"><img src="https://img.shields.io/badge/Lince_en_tu_PC-modelos_en_la_nube-6f42c1" alt="Lince corre en tu PC, sin telemetría; los modelos son de la nube de cada proveedor"></a>
</p>

<p align="center">
  <a href="docs/media/lince-promo.mp4"><img src="docs/media/lince-demo.gif" alt="Lince en acción: el Director repartiendo trabajo y la cámara volando al cerebro de archivos" width="880"></a>
</p>

<p align="center"><a href="docs/media/lince-promo.mp4">▶ Ver el video completo (28 s)</a> · <a href="docs/media/manual-lince.pdf">📘 Manual de usuario (PDF)</a></p>

<!-- GitHub no incrusta un .mp4 por ruta relativa. Para verlo dentro de la página, arrastra docs/media/lince-promo.mp4 al
     editor web de este README (o a una Release) y pega aquí la dirección que te genere. -->

## Qué es

Una aplicación de escritorio para Windows que dirige a los agentes de IA que ya usas por línea de comandos.
Un **Director** reparte el trabajo, otros exploran, implementan y revisan, y tú ves todo en un mapa 3D en vivo.
Corre en tu equipo: no hay servidor de Lince ni cuenta que crear. Los modelos, en cambio, son servicios de terceros: lee [¿Es local?](#es-local).

## ¿Es local?

**La aplicación sí; los modelos no.**

- **Lince corre 100 % en tu PC.** No tiene servidores propios ni telemetría: su configuración, tu memoria y tu historial se quedan en tu equipo.
- **Los modelos (Claude, Gemini, NVIDIA, DeepSeek…) se usan con tus propias cuentas y llaves.** Lo que les pides —tus mensajes y los archivos que los agentes leen— viaja a esos proveedores y queda sujeto a sus políticas de datos. Los servidores MCP que añadas pueden enviar datos a sus propios servicios.
- **No les des secretos.** El escudo de secretos tapa llaves y tokens en lo que Lince envía, pero no cubre lo que cada CLI lea por su cuenta.

Políticas de privacidad: [Anthropic (Claude)](https://www.anthropic.com/legal/privacy) · [Google (Gemini)](https://policies.google.com/privacy) · [NVIDIA](https://www.nvidia.com/en-us/about-nvidia/privacy-policy/) · [DeepSeek](https://cdn.deepseek.com/policies/en-US/deepseek-privacy-policy.html) · [OpenCode](https://opencode.ai/legal/privacy-policy) · [OpenAI](https://openai.com/policies/privacy-policy/)

## Lo que puedes hacer

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/observatorio.webp" alt="Observatorio con los agentes en órbita y la bitácora" width="100%">
      <h3>Observatorio de agentes</h3>
      Cada puesto en su órbita, con lo que está haciendo, su bitácora en el tiempo y cada orden con su resultado y «Deshacer».
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/selector-director.webp" alt="Menú para cambiar el modelo del Director en caliente" width="100%">
      <h3>Multi-LLM y Director en caliente</h3>
      Mezcla modelos de pago y gratuitos, y cambia quién dirige sin reiniciar, para todo Lince o solo para una pestaña.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/cerebro-archivos.webp" alt="Cerebro de Archivos: las notas como una constelación" width="100%">
      <h3>Cerebro de Archivos</h3>
      Tus notas <code>.md</code> como un cerebro navegable: enlaces, búsqueda y lectura sin salir de la app.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/cerebro-memoria.webp" alt="Cerebro de Memoria" width="100%">
      <h3>Cerebro de Memoria</h3>
      Los hechos que recuerda el equipo, las instrucciones y la memoria de tu proyecto, en un solo lugar.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/cristal-mcp.webp" alt="Cristal MCP con los servidores y sus herramientas" width="100%">
      <h3>Cristal MCP</h3>
      Qué servidores MCP hay, qué agente tiene cada uno y qué herramientas se han usado.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/historial.webp" alt="Historial de conversaciones como constelación" width="100%">
      <h3>Historial</h3>
      Tus conversaciones conectadas por proyecto y por los archivos que tocaron; vuelve a cualquiera con un clic.
    </td>
  </tr>
</table>

Además: vista previa de tu proyecto dentro de la app, puntos de restauración en git y seguimiento desde el teléfono por Tailscale.

<details>
<summary><strong>Más capturas</strong></summary>

<p align="center">
  <img src="docs/media/observatorio-3d.webp" alt="Observatorio a pantalla completa" width="49%">
  <img src="docs/media/cerebro-archivos-3d.webp" alt="Cerebro de Archivos a pantalla completa" width="49%">
</p>
<p align="center">
  <img src="docs/media/multi-llm.webp" alt="Configuración del equipo con distintos modelos por puesto" width="80%">
</p>
</details>

## Sistemas de agentes

Pídele al Director «crea un agente director que se encargue de…» (o usa la pestaña **Agentes**). El sistema queda propuesto con su
contrato —objetivo, carpeta, presupuesto y criterio de éxito— y **no hace nada hasta que lo lanzas**. Cada director es otro sistema
solar en la misma escena que el tuyo, con sus subagentes en órbita; la cámara viaja hasta él.

También puedes **importar** un agente que ya tengas en Claude Code o agy (con sus subagentes y MCP): queda listo para recibir
tareas, y tu Director puede reconformarlo (equipo, modelos, reglas y definiciones, con copia y «Deshacer»).

- Nunca tiene más permisos que tu equipo principal, no crea más sistemas y solo cambia archivos dentro de su carpeta (en un repo git).
- Escribe en una **copia aparte** del repo (`git worktree`): lo que hace en ella no llega a tu carpeta hasta que apruebas, y si tocaste lo mismo, no se pisa nada. Si un agente escribe directamente en tu carpeta, Lince te avisa y deja copia para recuperarlo.
- Se pausa solo al agotar turnos, tokens o tiempo; puedes apagarlo (o apagar todos) con un clic.
- Al terminar entrega resumen, diff y evidencia; tú apruebas (se integra, y se puede deshacer) o rechazas.

## Modelos soportados

De fábrica viene el equipo con Claude. Los demás motores están comentados en [`lince.ejemplo.toml`](lince.ejemplo.toml).

| Motor | Cómo se conecta | De fábrica |
|---|---|---|
| Claude (Claude Code) | CLI `claude` | Sí: Director, Implementador y Explorador |
| Gemini | CLI `agy` | No (ejemplo comentado) |
| API de NVIDIA | Script incluido (`agentes/agente-nvidia.ps1`) | No (ejemplo comentado) |
| DeepSeek y otros | CLI `opencode` | No (ejemplo comentado) |
| Cualquier otro | Un comando de consola declarado en el catálogo | No |

## Instalación

**Requisitos:** Windows 10 u 11, WebView2 (si falta, el instalador te da el enlace oficial) y la CLI `claude` para el equipo de fábrica.

**Con el instalador:** descarga `lince-setup.exe` de la sección **Releases** del repositorio y ejecútalo. Se instala para tu usuario, sin permisos de administrador. Tus datos van en
`%LOCALAPPDATA%\Lince` y al desinstalar **se conservan** (el desinstalador pregunta aparte si quieres borrarlos).

> El ejecutable **no está firmado**: Windows SmartScreen avisará la primera vez. «Más información» → «Ejecutar de todas formas».

<details>
<summary><strong>Compilar desde el código</strong></summary>

Con Rust estable:

```powershell
cargo build --release
```

El resultado queda en `target\release\lince.exe`. Para desarrollar, copia primero la configuración de ejemplo:

```powershell
copy lince.ejemplo.toml lince.toml
```

Para generar `dist\lince-setup.exe` (el instalador está en [`instalador/`](instalador/)):

```powershell
powershell -ExecutionPolicy Bypass -File herramientas\construir-instalador.ps1
```
</details>

## Primer uso

La primera vez se abre un asistente de cinco pasos, todos saltables: animaciones, carpeta de trabajo, equipo (detecta las CLI que
tengas), llaves de API y teléfono. Se vuelve a abrir en **Configuración → Acerca de**.

<p align="center"><img src="docs/media/asistente.png" alt="Asistente de primer uso" width="80%"></p>

## Seguridad

- **Los agentes ejecutan comandos y editan archivos** en la carpeta que elijas: trabaja con proyectos versionados y revisa lo que hacen.
- **Aislamiento:** reglas de bloqueo para que no entren en la configuración ni en los datos de Lince.
- **Escudo de secretos:** tapa llaves y tokens antes de enviar un pedido a un modelo y en lo que se guarda. No cubre lo que las CLI lean por su cuenta.
- **Llaves** cifradas con DPAPI, ligadas a tu usuario de Windows.
- **Sin telemetría:** Lince no envía datos de uso a nadie. Tus pedidos sí viajan al proveedor del modelo que elijas.
- El acceso desde el teléfono funciona **solo dentro de tu tailnet**, nunca en internet.

## Hoja de ruta

- Sistemas de agentes: plantillas, ensayo sin ejecutar, métricas, exportar e importar, y verlos desde el teléfono.
- Linux y macOS: **próximamente**. Hoy Lince depende de Windows para la ventana (WebView2), el cifrado de llaves (DPAPI) y los scripts de PowerShell.

## Comunidad y cómo contribuir

Lince es código abierto para que la comunidad lo mejore: ideas, errores y *pull requests* son bienvenidos. Lee [CONTRIBUTING.md](CONTRIBUTING.md).

**Uso bajo tu responsabilidad.** Lince dirige agentes que actúan sobre tu equipo y usan servicios de terceros con tus cuentas y sus costos.
Cada persona lo usa bajo su propia responsabilidad. El software se entrega **sin garantía** de ningún tipo.

## Licencia

MIT: ver [LICENSE](LICENSE). Copyright (c) 2026 Esteban A. Muñoz Cáceres y colaboradores de Lince.

El fondo estrellado usa la panorámica de la Vía Láctea de ESO/S. Brunier (Creative Commons Atribución 4.0), reducida y muy difuminada: ver [assets/espacio/LICENCIAS.md](assets/espacio/LICENCIAS.md).

<p align="center"><strong>Creado por Esteban A. Muñoz Cáceres (desarrollador principal)</strong></p>

---

## English

**Lince** — direct your own AI team in 3D. A Windows desktop app that orchestrates command-line AI agents: a Director splits the
work, others explore, implement and review, and you watch it live on a 3D map, with navigable "brains" for your notes, memory,
history and MCP servers. Per-user, unsigned installer; data in `%LOCALAPPDATA%\Lince`; keys encrypted with DPAPI.
**Is it local?** The app is: it runs entirely on your PC, with no Lince servers and no telemetry. The models are not: you use them
with your own accounts and keys, and your prompts and the files the agents read are sent to those providers under their data
policies (links above). Don't give them secrets. Linux and macOS are planned. MIT licensed, provided without warranty: use at
your own risk. Created by Esteban A. Muñoz Cáceres; contributions are welcome.
