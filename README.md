<p align="center">
  <img src="assets/logo.svg" alt="Logotipo de Lince" width="120">
</p>

<h1 align="center">LINCE</h1>

<p align="center"><strong>Orquestador de agentes e IDE para programar con IA.</strong><br>Dirige tu propio equipo de modelos en 3D y escribe código a su lado, en la misma ventana.</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-estable-b7410e" alt="Rust">
  <img src="https://img.shields.io/badge/Three.js-3D-111111" alt="Three.js">
  <img src="https://img.shields.io/badge/Windows-10_%7C_11-0078d4" alt="Windows 10 y 11">
  <img src="https://img.shields.io/badge/licencia-MIT-2ea44f" alt="Licencia MIT">
  <img src="https://img.shields.io/badge/versi%C3%B3n-2.2.0-e59a38" alt="Versión 2.2.0">
  <a href="#es-local"><img src="https://img.shields.io/badge/Lince_en_tu_PC-modelos_en_la_nube-6f42c1" alt="Lince corre en tu PC, sin telemetría; los modelos son de la nube de cada proveedor"></a>
</p>

https://github.com/user-attachments/assets/ec5df775-6a16-4508-b7e5-9172fc9de2ae

<p align="center"><a href="CHANGELOG.md"><strong>✨ Novedades de la 2.2</strong></a> · <a href="docs/media/lince-promo.mp4">▶ Video en alta calidad (1 min)</a> · <a href="docs/media/manual-lince.pdf">📘 Manual de usuario (PDF)</a></p>

> **Antes de usar Lince, instala primero al menos una de estas herramientas:** Claude Code (`claude`), Codex (`codex`) o Gemini (`agy`). Sin una de ellas, Lince no tiene con qué trabajar. Detalles en [Instalación](#instalación).

<!-- El reproductor de arriba es docs/media/lince-promo.mp4 comprimido a menos de 10 MB y subido con el editor web de GitHub. -->

## Qué es

Una aplicación de escritorio para Windows con dos mitades que trabajan juntas:

- **Orquestador:** dirige a los agentes de IA que ya usas por línea de comandos. Un **Director** reparte el trabajo, otros exploran, implementan y revisan, y tú ves todo en un mapa 3D en vivo.
- **Entorno de programación (IDE):** editor de código, comparador, buscador, formato automático y terminal. Abres lo que tocó un agente con un clic, ves qué cambió y le pides el siguiente arreglo sobre las líneas que seleccionas.

Corre en tu equipo: no hay servidor de Lince ni cuenta que crear. Los modelos, en cambio, son servicios de terceros: lee [¿Es local?](#es-local).

## ¿Es local?

**La aplicación sí; los modelos no.**

- **Lince corre 100 % en tu PC.** No tiene servidores propios ni telemetría: su configuración, tu memoria y tu historial se quedan en tu equipo.
- **Los modelos (Claude, Gemini, NVIDIA, DeepSeek…) se usan con tus propias cuentas y llaves.** Lo que les pides —tus mensajes y los archivos que los agentes leen— viaja a esos proveedores y queda sujeto a sus políticas de datos. Los servidores MCP que añadas pueden enviar datos a sus propios servicios.
- **No les des secretos.** El escudo de secretos tapa llaves y tokens en lo que Lince envía, pero no cubre lo que cada CLI lea por su cuenta.

Políticas de privacidad: [Anthropic (Claude)](https://www.anthropic.com/legal/privacy) · [Google (Gemini)](https://policies.google.com/privacy) · [NVIDIA](https://www.nvidia.com/en-us/about-nvidia/privacy-policy/) · [DeepSeek](https://cdn.deepseek.com/policies/en-US/deepseek-privacy-policy.html) · [OpenCode](https://opencode.ai/legal/privacy-policy) · [OpenAI](https://openai.com/policies/privacy-policy/)

## Programa en Lince

<p align="center"><img src="docs/media/lince-ide.gif" alt="Recorrido por el editor, la IA sobre la selección, el comparador, la búsqueda y la terminal" width="880"></p>

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/ide-editor.webp" alt="Editor de código con varias pestañas abiertas" width="100%">
      <h3>Editor de código</h3>
      El motor de VS Code (Monaco) en pestañas junto a tu proyecto. Si un agente cambia el archivo, lo ves al momento.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/ide-ia.webp" alt="Barra para pedir a la IA un cambio sobre las líneas seleccionadas" width="100%">
      <h3>Pedir a la IA sobre tu selección</h3>
      Marca unas líneas, pulsa <code>Ctrl+I</code> y escribe qué quieres. El Director recibe el archivo, las líneas y el código.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/ide-comparar.webp" alt="Comparación lado a lado del antes y el después de una orden" width="100%">
      <h3>Comparar antes y después</h3>
      Contra el último commit, o lo que hizo cada orden con el botón <code>±</code> del chat.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/ide-terminal.webp" alt="Terminal de PowerShell corriendo los tests del proyecto" width="100%">
      <h3>Terminal</h3>
      PowerShell de verdad en la carpeta del proyecto con <code>Ctrl+Ñ</code>. Solo desde tu PC.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/ide-buscar.webp" alt="Búsqueda de un texto en todos los archivos" width="100%">
      <h3>Buscar en todo el proyecto</h3>
      <code>Ctrl+Shift+F</code> encuentra el texto y salta a la línea.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/ide-abrir.webp" alt="Lista para abrir un archivo escribiendo parte de su nombre" width="100%">
      <h3>Abrir por el nombre</h3>
      <code>Ctrl+P</code> y unas letras bastan.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/ide-python.webp" alt="Aviso de Ruff sobre una variable que no existe en Python" width="100%">
      <h3>Errores y formato</h3>
      Ruff marca los errores de Python mientras escribes. <code>Alt+Shift+F</code> ordena el código con Prettier o Ruff.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/ide-autoria.webp" alt="Autor, fecha y commit de la línea del cursor" width="100%">
      <h3>Autoría por línea</h3>
      Quién cambió la línea, cuándo y en qué commit: tú o uno de tus agentes.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/ide-markdown.webp" alt="Texto Markdown con su vista previa al lado" width="100%">
      <h3>Markdown con vista previa</h3>
      Escribes a la izquierda y lo ves terminado a la derecha.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/ide-emmet.webp" alt="Sugerencia de Emmet al escribir una abreviatura en HTML" width="100%">
      <h3>Emmet</h3>
      Escribe <code>ul&gt;li*3</code>, pulsa <code>Tab</code> y aparece el HTML completo.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/ide-web.webp" alt="Página web del proyecto abierta en una pestaña" width="100%">
      <h3>Tu página, en una pestaña</h3>
      El HTML del proyecto a pantalla completa, sin cambiar de programa.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/atajos.webp" alt="Configuración de los atajos de teclado" width="100%">
      <h3>Atajos a tu gusto</h3>
      Cambia cualquier combinación en Configuración → Atajos; Lince avisa si se repite.
    </td>
  </tr>
</table>

## Dirige a tu equipo

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/observatorio-v2.webp" alt="Observatorio con los agentes en órbita y la bitácora" width="100%">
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
  <tr>
    <td width="50%" valign="top">
      <img src="docs/media/sistemas.webp" alt="Sistemas de agentes con su estado y sus informes" width="100%">
      <h3>Sistemas que trabajan solos</h3>
      Encarga una misión a otro equipo, prográmala cada día o cada semana y recibe el informe cuando termina.
    </td>
    <td width="50%" valign="top">
      <img src="docs/media/monitor.webp" alt="Monitor del sistema con procesador, memoria y red" width="100%">
      <h3>Monitor del sistema</h3>
      Procesador, memoria, red y discos a la vista mientras tus agentes trabajan.
    </td>
  </tr>
</table>

Además: vista previa de tu proyecto dentro de la app, puntos de restauración en git y seguimiento desde el teléfono por Tailscale.

**Lince en tu servidor** (opcional): una copia en un contenedor aislado de tu propio servidor Linux sigue trabajando con el PC apagado. La abres desde el botón «Servidor» de la barra (por un túnel SSH, sin abrir puertos) o desde el teléfono, y lo que crea vuelve solo a tu PC. Guía en [servidor/LEEME.md](servidor/LEEME.md).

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
| Codex | CLI `codex` (`npm install -g @openai/codex`) | En el catálogo (Codex 6.3 Astra), sin asignar a ningún puesto |
| Gemini | CLI `agy` | No (ejemplo comentado) |
| API de NVIDIA | Script incluido (`agentes/agente-nvidia.ps1`) | No (ejemplo comentado) |
| DeepSeek y otros | CLI `opencode` | No (ejemplo comentado) |
| Cualquier otro | Un comando de consola declarado en el catálogo | No |

## Instalación

**Requisitos:** Windows 10 u 11 y WebView2 (si falta, el instalador te da el enlace oficial).

> **Antes de empezar:** para usar Lince necesitas instalar primero al menos una de estas herramientas, con las que trabajan los agentes:
> - **Claude Code** (comando `claude`)
> - **Codex** (comando `codex`)
> - **Gemini** (comando `agy`)
>
> Instala una, abre tu terminal para que el PATH se actualice y después abre Lince.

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

El entorno de programación incluye [Monaco Editor](https://github.com/microsoft/monaco-editor), [Prettier](https://prettier.io), [Ruff](https://github.com/astral-sh/ruff), [emmet-monaco-es](https://github.com/troy351/emmet-monaco-es) y [xterm.js](https://xtermjs.org), todos con licencia MIT; cada una está junto a su código en `ui/vendor`.

El [video de presentación](docs/media/lince-promo.mp4) usa datos ficticios y una narración sintética hecha con OmniVoice (licencia Creative Commons BY-NC 4.0): el video no está cubierto por la licencia MIT y no admite uso comercial.

El fondo estrellado usa la panorámica de la Vía Láctea de ESO/S. Brunier (Creative Commons Atribución 4.0), reducida y muy difuminada: ver [assets/espacio/LICENCIAS.md](assets/espacio/LICENCIAS.md).

<p align="center"><strong>Creado por Esteban A. Muñoz Cáceres (desarrollador principal)</strong></p>

---

## English

**Lince** — an AI agent orchestrator and IDE. A Windows desktop app with a built-in code editor (ask AI about a selection, side-by-side diff, project search, formatting, terminal) that also orchestrates command-line AI agents: a Director splits the
work, others explore, implement and review, and you watch it live on a 3D map, with navigable "brains" for your notes, memory,
history and MCP servers. Per-user, unsigned installer; data in `%LOCALAPPDATA%\Lince`; keys encrypted with DPAPI.
**Is it local?** The app is: it runs entirely on your PC, with no Lince servers and no telemetry. The models are not: you use them
with your own accounts and keys, and your prompts and the files the agents read are sent to those providers under their data
policies (links above). Don't give them secrets. Linux and macOS are planned. MIT licensed, provided without warranty: use at
your own risk. Created by Esteban A. Muñoz Cáceres; contributions are welcome.
