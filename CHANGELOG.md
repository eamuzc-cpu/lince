# Novedades

## 2.2.0 · 26 de diciembre de 2026

### Instalación

- **El `.exe` ya no pide el runtime de Visual C++** (`VCRUNTIME140.dll`). Antes, en un PC sin ese runtime, Lince no abría. Ahora el runtime va dentro del programa.
- **Antes de empezar:** instala al menos una herramienta de agentes: Claude Code (`claude`), Codex (`codex`) o Gemini (`agy`). Está en el README.
- **Codex 6.3 Astra en el catálogo de fábrica.** Para usarlo, instala la CLI con `npm install -g @openai/codex`. Lince lo llama con `agentes/agente-codex.ps1`, que encuentra el `codex.ps1` de npm sin rutas fijas.

### Teléfono y servidor

- **Visor de páginas en el teléfono**, aislado y con permiso, y botón ⇄ para mover un proyecto entre el PC y el servidor.
- **Chat móvil con archivos en vivo:** acceso directo a los archivos que tocó cada orden, con sus cambios resaltados. Las carpetas sin Git también tienen copia del antes.
- **Sesiones del servidor en Sistemas** y cambio de equipo en la misma ventana. El móvil pasa a 5 pestañas y el Hub es un botón.

### Escena y agentes

- **Pieles de planeta para los orbes:** cada agente puede verse como un mundo propio según su oficio. Se activa en Configuración › Apariencia › «Aspecto de los orbes».
- **Cuadro «Actividad» en el chat:** qué hace ahora cada sistema hijo, con su plan y su bitácora.
- **Visor:** botones compactos y etiquetas 3D aisladas en su propio mapa.
- **Cron** sin zona horaria propia.

## 2.1.0 · 14 de diciembre de 2026

### Lince en tu servidor

- **Versión para servidor Linux** en un contenedor aislado (3 GB, 1 núcleo, sin puertos publicados) que trabaja con el PC apagado. Guía en `servidor/LEEME.md`.
- **Botón «Servidor»** en la barra: abre el Lince del servidor, con 3D, en otra ventana, por un túnel SSH. Son las mismas sesiones que ves en el teléfono.
- **Los archivos vuelven solos al PC:** espejo de lo nuevo o cambiado cada 10 minutos, sin pisar lo que editaste en el PC.
- **Limpieza diaria y protección:** borra lo regenerable sin uso, entrega al PC lo de sesiones cerradas y detiene a los agentes si al servidor le falta RAM o disco. Nunca borra algo sin entregar.
- Gemini, DeepSeek y los modelos de NVIDIA también funcionan en el servidor.

### Equipo y teléfono

- **Tres agentes nuevos** de NVIDIA: Visión y UI (Nemotron 3.5 Super VL), Analista (Step 5) y Código Rápido (Laguna XS 2.1).
- **Hub** con todos los agentes (en filas de 4) y un logo propio para cada modelo.
- **App del teléfono renovada:** íconos dibujados, una sola barra con indicador, tarjetas de agentes cortas y títulos claros.
## 2.0.0 · 12 de diciembre de 2026

Lince ya no solo dirige agentes: ahora también es un **entorno de programación (IDE)**. Lees, escribes, comparas, buscas y ejecutas
sin salir de la ventana, al lado de los agentes que trabajan contigo. Todo lo de abajo llegó entre el 9 y el 12 de diciembre.

### Entorno de programación

- **Editor de código** en pestañas junto al proyecto (Monaco, el motor de VS Code): guardado, recarga en vivo cuando un agente cambia el archivo y aviso si los dos tocaron lo mismo.
- **Pedir a la IA** sobre lo que seleccionas: el pedido va al Director con el archivo, las líneas y el código (`Ctrl+I`).
- **Comparar lado a lado** con el último commit, o el antes y el después de cada orden desde el botón `±` del chat.
- **Abrir un archivo por su nombre** (`Ctrl+P`) y **buscar en todo el proyecto** (`Ctrl+Shift+F`).
- **Ordenar el código** con Prettier (JavaScript, TypeScript, HTML, CSS, JSON, YAML y Markdown) y Ruff (Python), que además marca errores mientras escribes (`Alt+Shift+F`).
- **Emmet** en HTML y CSS: `ul>li*3` y `Tab`.
- **Autoría por línea:** quién la cambió, cuándo y en qué commit.
- **Vista previa de Markdown** al lado del texto.
- **Terminal** real de PowerShell en la carpeta del proyecto (`Ctrl+Ñ`). Solo desde tu PC: ni el teléfono ni otra página pueden abrirla.
- **Páginas web** y HTML del proyecto a pantalla completa, en su propia pestaña.
- **Rutas clicables en el chat:** un clic abre el archivo, aunque esté en otra carpeta (en ese caso, en solo lectura).
- **Cuatro temas** del editor: grafito, obsidiana, claro y alto contraste.
- **Atajos configurables** para todo lo anterior en Configuración → Atajos.

### Sistemas de agentes

- **Informes automáticos:** un sistema puede repetirse cada día, cada 3 días, cada semana, cada 2 semanas o cada mes, y aprobarse solo si no toca archivos.
- **Entregas con la Voyager:** cada informe llega como una sonda que orbita hasta que la abres, con historial, archivo y buscador.
- **Grupos** con su nebulosa de color; arrastra una tarjeta para meterla o sacarla.
- **Un sistema director por chat**, y la cámara viaja al suyo cuando cambias de pestaña.
- **Servidores MCP por sistema**, y relanzar o editar uno ya cumplido.
- **Puesto aislado opcional:** un agente puede correr con otro usuario de Windows, sin acceso a tus archivos.

### Interfaz y escena 3D

- Rediseño de paneles, monitor del sistema, explorador, barra y configuración: texto más legible y una sola acción principal por tarjeta.
- **Explorador de archivos** con crear, renombrar, mover y papelera; también puedes soltar archivos desde Windows.
- Gráficos en tres niveles (Bajo, Medio y Alto) y modo cine que recorre todas las vistas.
- Viaje entre vistas por un túnel de estrellas, cielo real más nítido, e historial como galaxia espiral.
- Señales útiles en el mapa: quién espera tu permiso, qué archivo cambió, cuánta cuota queda.
- Cambia el modelo de un agente desde su propio orbe.

### Teléfono

- Pestaña Agentes: ver, aprobar con confirmación y encargar tareas.
- Informes en el celular y avisos que no se repiten ni se pierden.
- Si Tailscale no está conectado al arrancar, Lince abre su aplicación y espera.

### Arreglos

- La conversación del Director ya no se pierde si falta su carpeta.
- El explorador ya no revierte los cambios que haces tú.
- La calidad gráfica ya no baja por error, con tope de 60 fps (30 sin foco).
- Añadir un atajo nuevo a Lince nunca descarta tus preferencias, aunque ya usaras esa combinación.

## 1.0.0 · 9 de diciembre de 2026

Primera versión pública: Director y equipo de agentes en 3D, varios modelos a la vez, cerebros de Archivos y Memoria, cristal MCP,
Historial, sistemas de agentes, escudo de secretos, instalador y acceso desde el teléfono por Tailscale.
