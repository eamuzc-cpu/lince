/* Panel de Configuración de Lince (se carga bajo demanda desde lince.js).
   Todo texto del servidor entra con textContent. Las secciones guardan por separado: PUT /api/config/{seccion}. */
export async function abrirConfig(ctx) {
  const {h, recortar, confirmar, aplicarPrefs, restablecerDisposicion, sesionActiva, capturarAtajo, rsvpDemo} = ctx;
  const json = (m, u, b) => fetch(u, {method: m, headers: {'content-type': 'application/json'}, body: b === undefined ? undefined : JSON.stringify(b)});
  const leer = async r => { const t = await r.text(); try { return JSON.parse(t); } catch (e) { return t; } };
  let C = null, seccion = ctx.seccion ?? 'general', recargar = false, reinicio = false;

  const velo = h('div', {class: 'velo'});
  const caja = h('div', {class: 'modal cfg', role: 'dialog', 'aria-modal': 'true', 'aria-label': 'Configuración'});
  const nav = h('nav', {class: 'cfg-nav', 'aria-label': 'Secciones'});
  const cuerpo = h('div', {class: 'cfg-cuerpo'});
  const aviso = h('div', {class: 'cfg-aviso', role: 'status'});
  const cerrar = () => { velo.remove(); document.removeEventListener('keydown', esc, true); if (recargar) location.reload(); };
  const esc = e => { if (e.key === 'Escape' && document.querySelectorAll('#modal-root .velo').length === 1) { e.stopPropagation(); cerrar(); } };
  document.addEventListener('keydown', esc, true);
  velo.addEventListener('mousedown', e => { if (e.target === velo) cerrar(); });
  caja.append(h('header', {}, h('h1', {text: 'Configuración'}), h('button', {class: 'x', type: 'button', 'aria-label': 'Cerrar', text: '×', onclick: cerrar})),
    h('div', {class: 'cfg-marco'}, nav, h('div', {class: 'cfg-der'}, aviso, cuerpo)));
  velo.append(caja); document.getElementById('modal-root').append(velo);

  const SECCIONES = [['general', 'General'], ['modelos', 'Modelos'], ['agentes', 'Equipo (Puestos)'], ['director', 'Orquestación y Prompts'], ['cuentas', 'Cuentas'], ['llaves', 'Llaves de API'], ['mcp', 'MCP'], ['memoria', 'Memoria'], ['vista_previa', 'Vista previa'],
    ['apariencia', 'Apariencia'], ['atajos', 'Atajos'], ['rsvp', 'Lector RSVP'], ['sistema', 'Monitor del sistema'], ['movil', 'App móvil'], ['acerca', 'Acerca de']];
  const avisar = (t, malo = false) => { aviso.textContent = t; aviso.dataset.e = malo ? 'no' : 'ok'; };
  const avisoReinicio = () => { reinicio = true; avisar('Guardado. Este cambio requiere reiniciar Lince.'); };

  /* ---------- componentes ---------- */
  const campo = (etq, input, ayuda) => h('div', {class: 'cfg-campo'}, h('label', {text: etq}), input, ayuda ? h('small', {text: ayuda}) : '');
  const txt = (v, extra = {}) => h('input', {type: 'text', value: v ?? '', spellcheck: 'false', autocomplete: 'off', ...extra});
  const num = (v, min, max, paso = 1) => h('input', {type: 'number', value: String(v), min: String(min), max: String(max), step: String(paso)});
  const chk = (etq, v) => { const i = h('input', {type: 'checkbox'}); i.checked = !!v; return {i, el: h('label', {class: 'chk'}, i, etq)}; };
  const sel = (v, opciones) => { const s = h('select', {}); for (const [k, t] of opciones) s.append(h('option', {value: k, text: t})); s.value = v; return s; };
  const color = v => {
    const t = txt(v), c = h('input', {type: 'color', value: /^#[0-9a-f]{6}$/i.test(v) ? v : '#888888', 'aria-label': 'Selector de color'});
    c.addEventListener('input', () => { t.value = c.value.toUpperCase(); t.dispatchEvent(new Event('input')); });
    t.addEventListener('input', () => { if (/^#[0-9a-f]{6}$/i.test(t.value)) c.value = t.value; });
    return {t, el: h('div', {class: 'cfg-color'}, c, t)};
  };
  const btn = (t, f, cls = '') => h('button', {type: 'button', class: 'btn ' + cls, text: t, onclick: f});
  const pie = (...b) => h('div', {class: 'cfg-pie'}, ...b);
  async function guardarSeccion(nombre, datos) {
    const r = await json('PUT', '/api/config/' + nombre, datos), d = await leer(r);
    if (!r.ok) { avisar(typeof d === 'string' ? d : 'No se pudo guardar', true); return null; }
    await cargar(); aplicarPrefs(C.prefs, C.atajos_efectivos);
    if (d.requiere_reinicio) avisoReinicio(); else avisar('Guardado.');
    return d;
  }
  async function restablecer(nombre) {
    if (!(await confirmar('Restablecer sección', 'Se vuelve a los valores de fábrica de esta sección.', 'Restablecer'))) return;
    const r = await json('POST', '/api/config-reset/' + nombre), d = await leer(r);
    if (!r.ok) { avisar(typeof d === 'string' ? d : 'No se pudo restablecer', true); return; }
    await cargar(); aplicarPrefs(C.prefs, C.atajos_efectivos); avisar('Sección restablecida.'); pintar();
  }
  const botonesSeccion = (nombre, guardar) => h('div', {class: 'cfg-pie cfg-acciones'}, btn('Restablecer sección', () => restablecer(nombre)), btn('Guardar', guardar, 'pri'));

  /* Reordenar con eventos de puntero: el arrastre nativo de archivos de la ventana anula el drag & drop de HTML5. */
  function reordenable(el, id, soltar) {
    el.dataset.reordenar = id;
    el.addEventListener('pointerdown', ev => {
      if (ev.button !== 0 || ev.target.closest('button,input,select,textarea,a,label')) return;
      const y0 = ev.clientY; let activo = false, destino = null;
      const mover = e => {
        if (!activo && Math.abs(e.clientY - y0) < 5) return;
        activo = true; el.classList.add('arr'); e.preventDefault();
        const d = document.elementFromPoint(e.clientX, e.clientY)?.closest('[data-reordenar]');
        destino = d && d !== el && d.parentElement === el.parentElement ? d : null;
      };
      const fin = e => {
        removeEventListener('pointermove', mover); removeEventListener('pointerup', fin); removeEventListener('pointercancel', fin);
        el.classList.remove('arr');
        if (e.type === 'pointerup' && activo && destino) soltar(id, destino.dataset.reordenar);
      };
      addEventListener('pointermove', mover); addEventListener('pointerup', fin); addEventListener('pointercancel', fin);
    });
  }

  /* ---------- secciones ---------- */
  const S = {};
  S.general = () => {
    const g = C.prefs.general, carpeta = txt(C.toml.proyecto.carpeta), ab = sel(g.abrir_al_iniciar, [['ultima', 'Última sesión'], ['nueva', 'Diálogo de nueva sesión']]);
    const idioma = sel(g.idioma, [['es', 'Español']]), win = chk('Iniciar Lince con Windows (acceso directo en la carpeta Inicio)', C.inicio_windows);
    return [campo('Carpeta por defecto de proyectos nuevos', carpeta, C.toml.proyecto.contiene_lince ? 'Requiere reiniciar Lince. ⚠ Esta carpeta CONTIENE a Lince: los agentes verían su código y Lince revertiría también lo que cambien otros programas ahí. Elige una subcarpeta (p. ej. la de un proyecto).' : 'Requiere reiniciar Lince.'), campo('Al iniciar', ab), campo('Idioma de la interfaz', idioma), win.el,
      botonesSeccion('general', () => guardarSeccion('general', {carpeta: carpeta.value, abrir_al_iniciar: ab.value, idioma: idioma.value, iniciar_con_windows: win.i.checked}))];
  };

  /* --- catálogo de modelos --- */
  const COSTO_ETQ = {gratis: 'gratis', cuota: 'cuota', pago: 'pago'};
  const PLANTILLAS_MOD = {
    agy: (id = 'gemini-4-neon-high', etq = 'Gemini 4 Neon (High)') => ({
      nombre: etq.replace(/^Gemini 4\s*/i, '').slice(0, 36) || id, etiqueta: etq, costo: 'cuota', formato: 'agy-stream', entrada: 'stdin',
      puede_dirigir: true, puede_editar: false, tiene_terminal: false, color: '#E59A38', timeout_s: 900, nota_tecnica: '',
      env_permitidas: [], reanudar: ['--resume', '{sesion}'],
      comando: ['agy', '--model', id, '--input-format', 'stream-json', '--output-format', 'stream-json'],
    }),
    claude: m => ({
      nombre: 'Claude ' + m, etiqueta: 'Claude ' + m, costo: 'pago', formato: 'claude-stream', entrada: 'stdin',
      puede_dirigir: m !== 'haiku', puede_editar: true, tiene_terminal: true, color: '#8FB8DE', timeout_s: 900, nota_tecnica: '',
      env_permitidas: [], reanudar: ['--resume', '{sesion}'],
      comando: ['claude', '-p', '--model', m, '--output-format', 'stream-json', '--verbose', '--settings', '{orq}/claude-aislado.json', '--strict-mcp-config', '--disable-slash-commands', '--permission-mode', 'dontAsk'],
    }),
    nvidia: () => ({
      nombre: 'Modelo NVIDIA', etiqueta: 'Modelo NVIDIA', costo: 'gratis', formato: 'texto', entrada: 'archivo',
      puede_dirigir: false, puede_editar: true, tiene_terminal: false, color: '#76B900', timeout_s: 900,
      nota_tecnica: 'API gratis de NVIDIA en UNA sola llamada y sin terminal: nombra TODOS los archivos entre `comillas invertidas` y da un paso acotado.',
      env_permitidas: ['NVIDIA_API_KEY'], reanudar: [],
      comando: ['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', '{orq}/agentes/agente-nvidia.ps1', '-Pedido', '{archivo}', '-Modelo', 'nvidia/nemotron-3-ultra-550b-a55b', '-Escribe'],
    }),
    opencode: () => {
      const base = (C.toml.modelos ?? []).find(m => m.comando.some(x => /opencode/i.test(x)))?.comando ?? [];
      const ps1 = base.find(x => /opencode\.ps1$/i.test(x)) ?? 'C:\\ruta\\a\\opencode.ps1';
      return {
        nombre: 'OpenCode', etiqueta: 'DeepSeek V4 Flash', costo: 'pago', formato: 'texto', entrada: 'archivo',
        puede_dirigir: false, puede_editar: true, tiene_terminal: true, color: '#7A8CF0', timeout_s: 600, nota_tecnica: '',
        env_permitidas: ['DEEPSEEK_API_KEY'], reanudar: [],
        comando: ['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', ps1, 'run', '-m', 'deepseek/deepseek-flash', '--auto', '{pedido_corto}'],
      };
    },
    personalizado: () => ({
      nombre: 'Personalizado', etiqueta: '', costo: 'gratis', formato: 'texto', entrada: 'archivo',
      puede_dirigir: false, puede_editar: false, tiene_terminal: false, color: '#9AA5A8', timeout_s: 600, nota_tecnica: '',
      env_permitidas: [], reanudar: [], comando: ['mi-programa', '{pedido_corto}'],
    }),
  };
  function editorModelo(m, nuevo, alGuardar) {
    const nombre = txt(m.nombre), etq = txt(m.etiqueta), col = color(m.color), tim = num(m.timeout_s || 600, 10, 7200);
    const costo = sel(m.costo || 'pago', [['gratis', 'Gratis (prioridad máxima)'], ['cuota', 'Cuota incluida (Gemini)'], ['pago', 'Pago / API']]);
    const ent = sel(m.entrada || 'stdin', [['stdin', 'stdin (claude, agy-stream)'], ['archivo', 'archivo (NVIDIA, opencode)']]);
    const fmt = sel(m.formato || 'texto', [['agy-stream', 'agy-stream (Antigravity / Gemini)'], ['claude-stream', 'claude-stream (Claude Code)'], ['texto', 'texto (NVIDIA, opencode, otros)']]);
    const dir = chk('Puede dirigir (aparece en el selector rápido de Director)', m.puede_dirigir);
    const ed = chk('Puede editar archivos', m.puede_editar);
    const term = chk('Tiene terminal (cargo/npm/shell)', m.tiene_terminal);
    const nota = h('textarea', {rows: '2'}); nota.value = m.nota_tecnica ?? '';
    const envs = txt((m.env_permitidas ?? []).join(', '), {placeholder: 'NVIDIA_API_KEY, DEEPSEEK_API_KEY'});
    const cmd = listaArgs(m.comando ?? [], 'Plantillas: {orq} {sesion} {archivo} {pedido_corto}.');
    const rea = listaArgs(m.reanudar ?? []);
    const res = h('div', {class: 'cfg-prueba'});
    const leerForm = () => ({
      id: m.id, nombre: nombre.value, etiqueta: etq.value, color: col.t.value, timeout_s: Number(tim.value),
      costo: costo.value, entrada: ent.value, formato: fmt.value,
      puede_dirigir: dir.i.checked, puede_editar: ed.i.checked, tiene_terminal: term.i.checked,
      nota_tecnica: nota.value,
      env_permitidas: envs.value.split(',').map(x => x.trim()).filter(Boolean),
      comando: cmd.valor(), reanudar: rea.valor(),
    });
    const guardar = async () => {
      const d = leerForm(), r = nuevo ? await json('POST', '/api/config/modelos', d) : await json('PUT', '/api/config/modelos/' + m.id, d), t = await leer(r);
      if (!r.ok) { avisar(typeof t === 'string' ? t : 'No se pudo guardar el modelo', true); return; }
      await cargar(); avisar(`Modelo «${d.nombre}» guardado en caliente.`); alGuardar();
    };
    const probar = async () => {
      if (nuevo) { res.textContent = 'Guarda el modelo antes de probarlo.'; return; }
      res.textContent = 'Probando… (una llamada real, hasta 90 s)'; res.dataset.e = '';
      const r = await json('POST', `/api/config/modelos/${m.id}/probar`), d = await leer(r);
      if (!r.ok) { res.textContent = String(d); res.dataset.e = 'no'; return; }
      res.dataset.e = d.ok ? 'ok' : 'no';
      res.textContent = d.ok ? `✓ ${d.ms} ms · ${recortar(d.texto, 300)}` : `✗ ${d.ms} ms · ${recortar(d.motivo || d.texto, 400)}`;
    };
    return h('div', {class: 'cfg-editor'},
      h('div', {class: 'cfg-fila'}, campo('Nombre corto', nombre), campo('Etiqueta (para precios y vista)', etq)),
      h('div', {class: 'cfg-fila'}, campo('Nivel de costo', costo), campo('Color', col.el), campo('Timeout (s; Claude Code no tiene)', tim)),
      h('div', {class: 'cfg-fila'}, dir.el, ed.el, term.el),
      h('div', {class: 'cfg-fila'}, campo('Entrada', ent), campo('Formato', fmt)),
      campo('Variables de entorno / llaves permitidas (separadas por coma)', envs),
      campo('Nota técnica para el Director (opcional)', nota, 'Se inyecta automáticamente en el system prompt cuando un puesto usa este modelo.'),
      campo('Comando', cmd.el), campo('Flags para reanudar sesión', rea.el),
      pie(btn('Probar', probar), btn('Guardar modelo', guardar, 'pri')), res);
  }
  S.modelos = () => {
    const lista = h('div', {class: 'cfg-agentes'}), agyBox = h('div', {class: 'cfg-agy-lista'});
    const mods = C.toml.modelos ?? [];
    const estado = new Map(), banner = h('p', {class: 'cfg-nota cfg-resp', text: 'Cargando el estado de cada modelo…'});
    const pintarLista = () => {
      lista.replaceChildren();
      for (const m of mods) {
        const usos = [C.toml.director, ...C.toml.agentes].filter(a => (a.modelo_id ?? '').split('#')[0] === m.id).map(a => a.nombre);
        const fila = h('div', {class: 'cfg-ag', 'data-id': m.id},
          h('span', {class: 'pt', style: `background:${/^#[0-9a-f]{6}$/i.test(m.color) ? m.color : '#888'}`}),
          h('b', {text: m.nombre}),
          h('span', {class: 'dir-badge ' + m.costo, text: COSTO_ETQ[m.costo] ?? m.costo}),
          h('span', {class: 'dir-badge ' + (estado.get(m.id) ? 'sc' : 'ok'), text: !estado.size ? '…' : estado.get(m.id) ? 'sin cuota' : 'disponible', title: estado.get(m.id) ?? 'Con cuota o llave ahora'}),
          h('span', {class: 'marcas', text: [m.formato, m.puede_dirigir ? 'director' : '', m.tiene_terminal ? 'terminal' : 'sin terminal', usos.length ? 'en: ' + usos.join(', ') : 'sin asignar'].filter(Boolean).join(' · ')}),
          h('span', {class: 'relleno'}),
          btn('Editar', () => {
            const ed = fila.nextElementSibling;
            if (ed?.classList.contains('cfg-editor-caja')) { ed.remove(); return; }
            fila.after(h('div', {class: 'cfg-editor-caja'}, editorModelo(m, false, () => pintar())));
          }, 'peq'),
          btn('Duplicar', () => nuevoModelo({...m, id: '', nombre: m.nombre + ' copia'}), 'peq'),
          btn('Borrar', async () => {
            if (!(await confirmar('Borrar modelo', `Se borra «${m.nombre}» del catálogo de modelos.`, 'Borrar'))) return;
            const r = await json('DELETE', '/api/config/modelos/' + m.id);
            if (!r.ok) { avisar(String(await leer(r)), true); return; }
            await cargar(); avisar('Modelo borrado.'); pintar();
          }, 'peq pel'));
        lista.append(fila);
      }
    };
    function nuevoModelo(base) {
      const caja = h('div', {class: 'cfg-editor-caja'});
      const nom = txt(base.nombre), alta = btn('Crear', async () => {
        const id = slug(nom.value); const d = {...base, id, nombre: nom.value};
        const r = await json('POST', '/api/config/modelos', d), t = await leer(r);
        if (!r.ok) { avisar(typeof t === 'string' ? t : 'No se pudo crear', true); return; }
        await cargar(); avisar(`Modelo «${id}» creado. Ya puedes asignarlo a cualquier puesto o al Director.`); pintar();
      }, 'pri');
      caja.append(campo('Nombre del modelo nuevo', nom, 'Se crea en [[modelos]] y queda disponible para cualquier puesto.'), pie(btn('Cancelar', () => caja.remove()), alta));
      lista.prepend(caja); nom.focus();
    }
    const importarAgy = btn('Importar desde `agy models`', async () => {
      agyBox.replaceChildren(h('span', {class: 'cfg-nota cargando', text: 'Consultando agy models…'}));
      const r = await json('GET', '/api/config/modelos-agy'), d = await leer(r);
      if (!r.ok) { agyBox.replaceChildren(h('span', {class: 'cfg-nota', text: String(d)})); return; }
      const existentes = new Set((C.toml.modelos ?? []).map(x => x.id));
      agyBox.replaceChildren(...(d.modelos ?? []).map(m => {
        const idSug = slug(m.id.replace(/^gemini-4-/, ''));
        const ya = existentes.has(idSug) || (C.toml.modelos ?? []).some(x => x.comando.includes(m.id));
        return btn((ya ? '✓ ' : '+ ') + m.etiqueta, async () => {
          if (ya) { avisar(`«${m.etiqueta}» ya está en tu catálogo.`); return; }
          const nuevo = {...PLANTILLAS_MOD.agy(m.id, m.etiqueta), id: idSug};
          const res = await json('POST', '/api/config/modelos', nuevo), t = await leer(res);
          if (!res.ok) { avisar(typeof t === 'string' ? t : 'No se pudo importar', true); return; }
          await cargar(); avisar(`Importado «${m.etiqueta}» como ${idSug}.`); pintar();
        }, 'peq');
      }));
    }, 'peq');
    pintarLista();
    // Estado en vivo de cada modelo (cuota o llave) y a quién releva el Director cuando se acaba la cuota.
    fetch('/api/agentes').then(r => r.json()).then(j => {
      for (const m of j.modelos ?? []) if (m.sin_cuota) estado.set(m.id, m.sin_cuota); else if (!estado.has(m.id)) estado.set(m.id, null);
      const d = (j.modelos ?? []).find(m => m.id === j.director_modelo);
      banner.textContent = j.director_respaldo ? `Director: ${d?.etiqueta || d?.nombre || j.director_modelo}. Si se acaba su cuota, Lince pasa solo a ${j.director_respaldo.modelo} y vuelve en cuanto se reponga.` : 'Sin Director de respaldo: si se acaba la cuota del Director el turno falla.';
      pintarLista();
    }).catch(() => { banner.textContent = 'No se pudo leer el estado de los modelos.'; });
    const plant = h('div', {class: 'cfg-plant'}, h('b', {text: 'Agregar modelo: '}),
      btn('Gemini (agy-stream)', () => nuevoModelo(PLANTILLAS_MOD.agy()), 'peq'),
      btn('Claude', () => nuevoModelo(PLANTILLAS_MOD.claude('sonnet')), 'peq'),
      btn('NVIDIA gratis', () => nuevoModelo(PLANTILLAS_MOD.nvidia()), 'peq'),
      btn('OpenCode', () => nuevoModelo(PLANTILLAS_MOD.opencode()), 'peq'),
      btn('Personalizado', () => nuevoModelo(PLANTILLAS_MOD.personalizado()), 'peq'),
      importarAgy);
    return [h('p', {class: 'cfg-nota', text: 'Cada modelo/LLM se define aquí una sola vez (CLI, formato, llaves, costo). Luego en «Equipo (Puestos)» asignas qué modelo hace de Director, Explorador, Implementador, Frontend, Revisor, etc.'}), banner, plant, agyBox, lista];
  };

  /* --- agentes / puestos --- */
  // Qué tan encerrado está cada agente de verdad.
  function chipAislamiento(a) {
    const [texto, ayuda] = a.formato === 'claude-stream' ? ['aislado', 'Claude Code con reglas que le prohíben leer o editar la carpeta de Lince; los comandos de shell que la nombran se rechazan en la medida de lo posible.']
      : a.formato === 'agy-stream' ? ['aislado agy', 'Antigravity CLI con --settings request-review y denegación de escritura/shell para el Director o solo lectura.']
      : a.solo_lectura ? ['verificado tras ejecutar', 'Su CLI no se puede restringir con reglas: tras cada orden, Lince revierte lo que haya cambiado (repos git).']
      : ['parcial', 'Escribe sin restricciones de CLI: solo se revierte lo que toque dentro de la carpeta de Lince (repos git).'];
    return h('span', {class: 'chip-ais ' + texto.split(' ')[0], title: ayuda, text: texto});
  }
  const PLANTILLAS = {
    puesto: () => {
      const m = (C.toml.modelos ?? [])[0];
      return {nombre: 'Nuevo puesto', modelo: m?.etiqueta ?? '', modelo_id: m?.id ?? null, respaldo_id: null, rol: 'Describe qué tareas debe resolver este puesto.', color: m?.color ?? '#4CC9B0', solo_lectura: false, timeout_s: 600, entrada: 'stdin', formato: 'texto', reanudar: [], comando: []};
    },
    claude: m => ({nombre: 'Claude ' + m, modelo: m, rol: 'Agente Claude.', color: '#8FB8DE', solo_lectura: true, timeout_s: 600, entrada: 'stdin', formato: 'claude-stream', reanudar: [],
      comando: ['claude', '-p', '--model', m, '--output-format', 'stream-json', '--verbose', '--settings', '{orq}/claude-aislado.json', '--strict-mcp-config', '--disable-slash-commands',
        '--permission-mode', 'dontAsk', '--disallowedTools', 'Edit,Write,NotebookEdit,Bash,PowerShell']}),
    gemini: () => ({nombre: 'Gemini', modelo: 'Gemini 4 Neon (High)', modelo_id: (C.toml.modelos ?? []).some(x => x.id === 'neon-high') ? 'neon-high' : null, rol: 'Segunda opinión.', color: '#B79CF2', solo_lectura: true, timeout_s: 600, entrada: 'stdin', formato: 'agy-stream', reanudar: ['--resume', '{sesion}'],
      comando: ['agy', '--model', 'gemini-4-neon-high', '--input-format', 'stream-json', '--output-format', 'stream-json']}),
    personalizado: () => ({nombre: 'Personalizado', modelo: '', rol: '', color: '#9AA5A8', solo_lectura: true, timeout_s: 600, entrada: 'archivo', formato: 'texto', reanudar: [], comando: ['mi-programa', '{pedido_corto}']}),
  };
  const slug = n => n.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').replace(/^[^a-z]+/, '').slice(0, 24) || 'agente';
  function listaArgs(valores, ayuda) {
    const caja = h('div', {class: 'cfg-args'});
    const fila = v => { const i = txt(v, {class: 'arg'}); return h('div', {class: 'cfg-arg'}, i, h('button', {type: 'button', class: 'x', 'aria-label': 'Quitar argumento', text: '×', onclick: e => e.currentTarget.parentElement.remove()})); };
    valores.forEach(v => caja.append(fila(v)));
    const todo = h('div', {}, caja, btn('+ argumento', () => caja.append(fila('')), 'peq'), ayuda ? h('small', {text: ayuda}) : '');
    return {el: todo, valor: () => [...caja.querySelectorAll('input.arg')].map(i => i.value).filter(v => v.trim() !== '')};
  }
  const opcionesModelos = (incluirInline = false) => [
    ...(incluirInline ? [['', '— Comando personalizado (sin catálogo) —']] : [['', '— Ninguno —']]),
    // Un modelo con niveles da una opción por nivel («neon#high»), la misma referencia que guarda el lince.toml.
    ...(C.toml.modelos ?? []).flatMap(m => {
      const base = m.etiqueta || m.nombre, costo = COSTO_ETQ[m.costo] ?? m.costo;
      return m.niveles?.length ? m.niveles.map(n => [`${m.id}#${n}`, `${base} · ${n} (${costo})`]) : [[m.id, `${base} (${costo})`]];
    }),
  ];
  /** `respaldo_id` es una cadena separada por comas: el 1.º y el 2.º respaldo. */
  const respaldosDe = r => (r ?? '').split(',').map(s => s.trim()).filter(Boolean);
  const unirRespaldos = (...sels) => sels.map(s => s.value).filter(Boolean).join(', ') || null;
  function editorAgente(a, nuevo, alGuardar) {
    const esDir = a.id === 'director';
    const [r1, r2] = respaldosDe(a.respaldo_id);
    const nombre = txt(a.nombre), modSel = sel(a.modelo_id ?? '', opcionesModelos(true)), respSel = sel(r1 ?? '', opcionesModelos(false)), respSel2 = sel(r2 ?? '', opcionesModelos(false));
    const modelo = txt(a.modelo), rol = h('textarea', {rows: '2'}), col = color(a.color), tim = num(a.timeout_s, 10, 7200);
    const promptPuesto = h('textarea', {rows: '2', placeholder: 'Opcional: si lo dejas vacío usa la plantilla global de trabajadores. Placeholders: {{nombre}}, {{modelo}}, {{rol}}, {{orden}}'});
    promptPuesto.value = a.prompt_agente ?? '';
    rol.value = a.rol; const act = chk('Activo', a.activo), lec = chk('Solo lectura (corre en paralelo)', a.solo_lectura), cri = chk('Crítico (órbita exterior)', a.critico), eco = chk('Económico (tareas de apoyo)', a.economico);
    const ent = sel(a.entrada, [['stdin', 'stdin (claude, agy-stream)'], ['archivo', 'archivo (NVIDIA, opencode)']]);
    const fmt = sel(a.formato, [['agy-stream', 'agy-stream'], ['claude-stream', 'claude-stream'], ['texto', 'texto']]);
    const cmd = listaArgs(a.comando, 'Plantillas válidas: {orq} {sesion} {archivo} {pedido_corto}. El prompt nunca va como argumento.'), rea = listaArgs(a.reanudar ?? []);
    const cajaInline = h('div', {}, campo('Modelo (etiqueta manual)', modelo), h('div', {class: 'cfg-fila'}, campo('Entrada', ent), campo('Formato', fmt)), campo('Comando', cmd.el), campo('Al reanudar la sesión', rea.el));
    const syncInline = () => { cajaInline.hidden = !!modSel.value; };
    modSel.addEventListener('change', syncInline); syncInline();
    const res = h('div', {class: 'cfg-prueba'});
    const leerForm = () => ({
      ...a, nombre: nombre.value, modelo_id: modSel.value || null, respaldo_id: unirRespaldos(respSel, respSel2),
      modelo: modelo.value, rol: rol.value, prompt_agente: promptPuesto.value,
      color: col.t.value, timeout_s: Number(tim.value), activo: act.i.checked, solo_lectura: lec.i.checked,
      critico: cri.i.checked, economico: eco.i.checked, entrada: ent.value, formato: fmt.value, comando: cmd.valor(), reanudar: rea.valor(),
    });
    const guardar = async () => {
      const d = leerForm(), r = nuevo ? await json('POST', '/api/config/agentes', d) : await json('PUT', '/api/config/agentes/' + a.id, d), t = await leer(r);
      if (!r.ok) { avisar(typeof t === 'string' ? t : 'No se pudo guardar', true); return; }
      await cargar(); avisar('Puesto guardado y aplicado en caliente.'); alGuardar();
    };
    const probar = async () => {
      if (nuevo) { res.textContent = 'Guarda el puesto antes de probarlo.'; return; }
      res.textContent = 'Probando… (una llamada real, hasta 90 s)'; res.dataset.e = '';
      const r = await json('POST', `/api/config/agentes/${a.id}/probar`), d = await leer(r);
      if (!r.ok) { res.textContent = String(d); res.dataset.e = 'no'; return; }
      res.dataset.e = d.ok ? 'ok' : 'no';
      res.textContent = d.ok ? `✓ ${d.ms} ms · ${recortar(d.texto, 300)}` : `✗ ${d.ms} ms · ${recortar(d.motivo || d.texto, 400)}`;
    };
    return h('div', {class: 'cfg-editor'},
      h('div', {class: 'cfg-fila'}, campo('Nombre del puesto', nombre), campo('Color', col.el), campo('Timeout (s; Claude Code no tiene)', tim)),
      h('div', {class: 'cfg-fila'}, campo('Modelo asignado', modSel), campo('Respaldo automático (si falla o sin cuota)', respSel), campo('2.º respaldo (si también falla)', respSel2)),
      campo('Rol (qué tareas recibe del Director)', rol),
      esDir ? '' : campo('Prompt propio del puesto (opcional)', promptPuesto),
      esDir ? '' : h('div', {class: 'cfg-fila'}, act.el, lec.el, cri.el, eco.el),
      cajaInline,
      pie(btn('Probar', probar), btn('Guardar puesto', guardar, 'pri')), res);
  }
  /* ¿Está cada CLI? No lanza modelos: solo busca el ejecutable y pide --version. */
  function diagnostico() {
    const salida = h('div', {class: 'cfg-diag'});
    const pintarDiag = lista => salida.replaceChildren(...lista.map(d => h('div', {class: 'cfg-nota', title: d.ruta,
      text: d.existe ? `✓ ${d.id} · ${d.version || 'sin versión'}` : `✗ ${d.id} · sin CLI (${d.ruta})`})));
    json('GET', '/api/diagnostico').then(leer).then(l => Array.isArray(l) && pintarDiag(l));
    const b = btn('Diagnosticar agentes', async () => {
      salida.replaceChildren(h('p', {class: 'cfg-nota cargando', text: 'Comprobando…'}));
      const r = await json('POST', '/api/diagnostico'), l = await leer(r);
      if (r.ok) pintarDiag(l); else avisar(String(l), true);
    });
    return h('div', {}, h('div', {class: 'cfg-fila'}, b), salida);
  }
  S.agentes = () => {
    const lista = h('div', {class: 'cfg-agentes'});
    const todos = [C.toml.director, ...C.toml.agentes];
    const pintarFilas = () => {
      lista.replaceChildren();
      for (const a of todos) {
        const esDir = a.id === 'director';
        const selRapido = sel(a.modelo_id ?? '', opcionesModelos(true));
        selRapido.className = 'cfg-mod-sel';
        selRapido.setAttribute('aria-label', `Modelo de ${a.nombre}`);
        selRapido.addEventListener('change', async () => {
          if (!selRapido.value) { avisar('Abre «Editar» para definir un comando personalizado.', false); return; }
          const r = await json('PUT', `/api/config/puestos/${a.id}/modelo`, {modelo_id: selRapido.value});
          if (!r.ok) { avisar(String(await leer(r)), true); return; }
          await cargar(); avisar(`«${a.nombre}» ahora usa ${selRapido.selectedOptions[0]?.textContent ?? selRapido.value}.`); pintar();
        });
        const fila = h('div', {class: 'cfg-ag' + (esDir ? '' : ' mueve'), 'data-id': a.id},
          h('span', {class: 'pt', style: `background:${/^#[0-9a-f]{6}$/i.test(a.color) ? a.color : '#888'}`}),
          h('b', {text: a.nombre}),
          (C.toml.modelos?.length ? selRapido : h('span', {class: 'mod', text: a.modelo})),
          a.gratis ? h('span', {class: 'dir-badge gratis', text: 'gratis'}) : '',
          h('span', {class: 'marcas', text: [a.activo ? '' : 'inactivo', a.critico ? 'crítico' : '', a.solo_lectura ? 'lectura' : esDir ? '' : 'escribe',
            C.lectura_sin_garantia?.includes(a.id) ? '⚠ solo lectura no garantizado' : ''].filter(Boolean).join(' · ')}),
          chipAislamiento(a),
          h('span', {class: 'relleno'}),
          btn('Editar', () => { const ed = fila.nextElementSibling; if (ed?.classList.contains('cfg-editor-caja')) { ed.remove(); return; } fila.after(h('div', {class: 'cfg-editor-caja'}, editorAgente(a, false, () => pintar()))); }, 'peq'),
          esDir ? '' : btn('Duplicar', () => nuevoAgente({...a, id: '', nombre: a.nombre + ' copia'}), 'peq'),
          esDir ? '' : btn('Borrar', async () => {
            if (!(await confirmar('Borrar puesto', `Se borra el puesto «${a.nombre}» de lince.toml. Sus resultados guardados no se tocan.`, 'Borrar'))) return;
            const r = await json('DELETE', '/api/config/agentes/' + a.id);
            if (!r.ok) { avisar(String(await leer(r)), true); return; }
            recargar = true; await cargar(); avisar('Puesto borrado.'); pintar();
          }, 'peq pel'));
        if (!esDir) reordenable(fila, a.id, async (mueve, destino) => {
          const ids = C.toml.agentes.map(x => x.id).filter(x => x !== mueve); ids.splice(ids.indexOf(destino), 0, mueve);
          const r = await json('PUT', '/api/config/agentes-orden', {ids});
          if (!r.ok) { avisar(String(await leer(r)), true); return; }
          recargar = true; await cargar(); avisar('Orden guardado: es el orden de los puestos en el mapa.'); pintar();
        });
        lista.append(fila);
      }
    };
    function nuevoAgente(base) {
      const caja = h('div', {class: 'cfg-editor-caja'});
      const nom = txt(base.nombre), mod = sel(base.modelo_id ?? '', opcionesModelos(true));
      const alta = btn('Crear puesto', async () => {
        const id = slug(nom.value);
        const d = {...base, id, nombre: nom.value, modelo_id: mod.value || null, activo: true, critico: !!base.critico, mcp: []};
        const r = await json('POST', '/api/config/agentes', d), t = await leer(r);
        if (!r.ok) { avisar(typeof t === 'string' ? t : 'No se pudo crear', true); return; }
        recargar = true; await cargar(); avisar(`Puesto «${id}» creado. Edítalo para ajustar rol, respaldo y permisos.`); pintar();
      }, 'pri');
      caja.append(campo('Nombre del puesto nuevo (ej. Auditor, Diseñador, QA)', nom), campo('Modelo inicial del catálogo', mod), pie(btn('Cancelar', () => caja.remove()), alta));
      lista.prepend(caja); nom.focus();
    }
    pintarFilas();
    const plant = h('div', {class: 'cfg-plant'}, h('b', {text: 'Agregar puesto: '}),
      btn('+ Nuevo puesto con modelo del catálogo', () => nuevoAgente(PLANTILLAS.puesto()), 'peq pri'),
      btn('Comando personalizado', () => nuevoAgente(PLANTILLAS.personalizado()), 'peq'),
      btn('Gestionar catálogo de modelos →', () => { seccion = 'modelos'; pintar(); }, 'peq'));
    return [h('p', {class: 'cfg-nota', text: 'Elige en cada desplegable qué modelo ocupa cada puesto (Director, Explorador, Implementador, Frontend, Revisor…). Los cambios valen al instante, sin reiniciar.'}), diagnostico(), plant, lista];
  };

  S.director = () => {
    const t = C.toml, rondas = num(t.servidor.max_rondas, 1, 20), chars = num(t.servidor.max_chars_resultado, 500, 50000, 100), extra = h('textarea', {rows: '3'});
    extra.value = t.director.prompt_extra ?? '';
    const dirMod = sel(t.director.modelo_id ?? '', opcionesModelos(false));
    const [d1, d2] = respaldosDe(t.director.respaldo_id);
    const dirResp = sel(d1 ?? '', opcionesModelos(false)), dirResp2 = sel(d2 ?? '', opcionesModelos(false));
    const guardarDirMod = async () => {
      if (!dirMod.value) return;
      const r = await json('PUT', '/api/director/modelo', {modelo_id: dirMod.value, respaldo_id: unirRespaldos(dirResp, dirResp2) ?? ''});
      if (!r.ok) { avisar(String(await leer(r)), true); return; }
      await cargar(); avisar('Director global y respaldo actualizados en caliente.'); pintar();
    };
    dirMod.addEventListener('change', guardarDirMod);
    dirResp.addEventListener('change', guardarDirMod);
    dirResp2.addEventListener('change', guardarDirMod);

    const olv = btn('Olvidar la sesión del director de esta pestaña', async () => {
      const a = sesionActiva(); if (!a) return;
      if (!(await confirmar('Olvidar sesión', `El director de «${a.nombre}» empezará de cero (pierde el contexto de la conversación).`, 'Olvidar'))) return;
      const r = await json('POST', `/api/sesiones/${a.id}/director-olvidar`); avisar(r.ok ? 'Sesión del director olvidada.' : String(await leer(r)), !r.ok);
    });

    /* --- Prompts y reglas de asignación --- */
    const pr = C.prefs.prompts ?? {};
    const enr = sel(pr.enrutamiento || 'gratis_primero', [
      ['gratis_primero', 'Gratis primero (priorizar modelos NVIDIA / gratuitos y cuidar cuota Gemini/Claude)'],
      ['equilibrado', 'Equilibrado (gratis para tareas acotadas; pago/terminal libre para lo complejo)'],
      ['calidad', 'Calidad máxima (elegir el puesto más capaz sin priorizar ahorro)'],
    ]);
    const ident = h('textarea', {rows: '3'}); ident.value = pr.identidad_director ?? '';
    const instrExtra = h('textarea', {rows: '3', placeholder: 'Reglas personales extra para el Director (tono, arquitectura, prohibiciones…)'}); instrExtra.value = pr.instrucciones_extra ?? '';
    const plTrab = h('textarea', {rows: '3'}); plTrab.value = pr.plantilla_trabajador ?? '';
    const plRev = h('textarea', {rows: '4'}); plRev.value = pr.plantilla_revisor ?? '';
    const puestosOps = (conVacio = false) => [...(conVacio ? [['', '— Sin respaldo —']] : []), ...C.toml.agentes.map(a => [a.id, `${a.nombre} (${a.id})`])];
    const cajaReglas = h('div', {class: 'cfg-reglas'});
    const filaRegla = r => {
      const act = h('input', {type: 'checkbox', title: 'Regla activa'}); act.checked = r.activa !== false;
      const cond = txt(r.condicion ?? '', {placeholder: 'Tipo de tarea (ej. Landing web / HTML)'});
      const pues = sel(r.puesto ?? '', puestosOps(false));
      const resp = sel(r.respaldo ?? '', puestosOps(true));
      const nota = txt(r.nota ?? '', {placeholder: 'Nota opcional'});
      return h('div', {class: 'cfg-regla', 'data-rid': r.id || ''}, act, cond, pues, resp, nota,
        h('button', {type: 'button', class: 'x', 'aria-label': 'Quitar regla', text: '×', onclick: ev => ev.currentTarget.parentElement.remove()}));
    };
    for (const r of pr.reglas_asignacion ?? []) cajaReglas.append(filaRegla(r));
    const leerReglas = () => [...cajaReglas.children].map((f, idx) => {
      const [act, cond, nota] = f.querySelectorAll('input');
      const [pues, resp] = f.querySelectorAll('select');
      return {id: f.dataset.rid || `regla-${idx + 1}`, activa: act.checked, condicion: cond.value.trim(), puesto: pues.value, respaldo: resp.value, nota: nota.value.trim()};
    }).filter(r => r.condicion && r.puesto);

    const prevCaja = h('div', {class: 'cfg-prompt-prev', hidden: ''});
    const verPreview = btn('Ver System Prompt exacto', async () => {
      prevCaja.hidden = false;
      prevCaja.replaceChildren(h('p', {class: 'cfg-nota cargando', text: 'Ensamblando prompt…'}));
      const a = sesionActiva();
      const r = await json('GET', '/api/config/prompts/preview' + (a ? `?sesion=${encodeURIComponent(a.id)}` : '')), d = await leer(r);
      if (!r.ok) { prevCaja.replaceChildren(h('p', {class: 'cfg-nota', text: String(d)})); return; }
      const proto = h('details', {class: 'cfg-proto'}, h('summary', {text: 'Ver protocolo técnico protegido (etiquetas <orden>, <resultado>, <vista>, seguridad)'}), h('pre', {text: d.protocolo}));
      prevCaja.replaceChildren(
        h('div', {class: 'cfg-fila'}, h('b', {text: `Prompt real para ${d.director_modelo}`}), h('span', {class: 'dir-badge cuota', text: `${d.caracteres} chars · ≈ ${d.tokens} tokens`}), h('span', {class: 'relleno'}), btn('Ocultar', () => { prevCaja.hidden = true; }, 'peq')),
        h('pre', {text: d.prompt}), proto);
    });

    const eq = C.prefs.equipo, rev = chk('Revisión automática: cuando un puesto edita, el revisor audita el diff', eq.revision_auto);
    const quien = sel(eq.revisor, C.toml.agentes.map(a => [a.id, `${a.nombre} (${a.modelo})`]));
    const auto = chk('Correr los tests después de cada orden que cambie archivos', eq.tests_tras_cambios);
    const lt = num(eq.presupuesto_tokens, 0, 1000000000, 1000), lu = num(eq.presupuesto_usd, 0, 100000, 0.1);
    const tablaPrecios = h('div', {class: 'cfg-precios'});
    const filaPrecio = (m, p) => h('div', {class: 'cfg-precio'}, txt(m, {'aria-label': 'Modelo (etiqueta del agente)'}), num(p.entrada, 0, 10000, 0.01), num(p.salida, 0, 10000, 0.01),
      h('button', {type: 'button', class: 'x', 'aria-label': 'Quitar modelo', text: '×', onclick: ev => ev.currentTarget.parentElement.remove()}));
    for (const [m, p] of Object.entries(eq.precios)) tablaPrecios.append(filaPrecio(m, p));
    const leerPrecios = () => Object.fromEntries([...tablaPrecios.children].map(f => { const [m, e, s] = f.querySelectorAll('input'); return [m.value.trim(), {entrada: Number(e.value), salida: Number(s.value)}]; }).filter(([m]) => m));

    return [
      h('h3', {class: 'cfg-apartado', text: 'Director activo'}),
      h('div', {class: 'cfg-fila'}, campo('Modelo del Director global', dirMod, 'También cambiable en 1 clic desde la barra superior (o por pestaña).'), campo('Respaldo automático del Director (si se agota cuota)', dirResp), campo('2.º respaldo del Director', dirResp2)),
      h('div', {class: 'cfg-fila'}, campo('Rondas máximas por mensaje', rondas), campo('Caracteres visibles por resultado', chars, 'El resto queda en disco.')),
      olv,
      botonesSeccion('director', () => guardarSeccion('director', {max_rondas: Number(rondas.value), max_chars_resultado: Number(chars.value), prompt_extra: extra.value})),

      h('h3', {class: 'cfg-apartado', text: 'Enrutamiento y Prompts editables'}),
      campo('Estrategia de prioridad y costos', enr),
      campo('Matriz de asignación (Tipo de tarea → Puesto principal → Respaldo → Nota)', cajaReglas, 'El Director usa esta matriz para elegir automáticamente a qué puesto mandar cada pedido. Los cambios aplican incluso en sesiones abiertas.'),
      btn('+ Agregar regla', () => cajaReglas.append(filaRegla({activa: true, condicion: '', puesto: C.toml.agentes[0]?.id ?? '', respaldo: '', nota: ''})), 'peq'),
      campo('Identidad y estilo del Director', ident),
      campo('Instrucciones adicionales del usuario', instrExtra),
      campo('Plantilla de prompt para trabajadores', plTrab, 'Placeholders: {{nombre}}, {{modelo}}, {{rol}}, {{orden}} (debe incluir {{orden}}). Cada puesto puede definir su propio prompt en Equipo.'),
      campo('Plantilla de prompt para el revisor', plRev, 'Placeholders: {{nombre}}, {{modelo}}, {{autor}}, {{orden}}, {{diff}} (debe incluir {{diff}}).'),
      pie(verPreview, btn('Restaurar prompts', () => restablecer('prompts')), btn('Guardar prompts y reglas', () => guardarSeccion('prompts', {
        identidad_director: ident.value, enrutamiento: enr.value, reglas_asignacion: leerReglas(),
        instrucciones_extra: instrExtra.value, plantilla_trabajador: plTrab.value, plantilla_revisor: plRev.value,
      }), 'pri')),
      prevCaja,

      h('h3', {class: 'cfg-apartado', text: 'Revisión y tests automáticos'}), rev.el, campo('Puesto revisor', quien, 'Por defecto «Revisor» (Mistral Large 4 gratis) para conservar tu cuota de Gemini en el Director.'),
      auto.el, h('p', {class: 'cfg-nota', text: 'Solo con comandos que ya aprobaste con ▶ Tests. Se puede fijar por proyecto en .lince/proyecto.toml: tests = "…".'}),
      h('h3', {class: 'cfg-apartado', text: 'Presupuesto y precios'}),
      h('div', {class: 'cfg-fila'}, campo('Presupuesto por pestaña (tokens)', lt, '0 = sin límite'), campo('Presupuesto por pestaña (USD)', lu, '0 = sin límite')),
      campo('USD por millón de tokens (modelo · entrada · salida)', tablaPrecios, 'Para los modelos cuya CLI no informa USD (Claude informa su costo real; los gratis NVIDIA van en 0).'),
      btn('+ modelo', () => tablaPrecios.append(filaPrecio('', {entrada: 0, salida: 0})), 'peq'),
      botonesSeccion('equipo', () => guardarSeccion('equipo', {revision_auto: rev.i.checked, revisor: quien.value, tests_tras_cambios: auto.i.checked,
        presupuesto_tokens: Math.max(0, Math.round(Number(lt.value) || 0)), presupuesto_usd: Math.max(0, Number(lu.value) || 0), precios: leerPrecios()}))];
  };

  /* --- cuentas por proveedor. Claude: cada una es una carpeta de configuración propia y Lince rota cuando se agota --- */
  S.cuentas = () => {
    const caja = h('div', {class: 'cfg-cuentas'}, h('p', {class: 'cfg-nota cargando', text: 'Cargando…'}));
    const ESTADO = {lista: 'lista', agotada: 'agotada', sin_sesion: 'sin sesión', error: 'error'};
    const POLITICAS = [['prioridad', 'Por prioridad (la primera lista; pasa a la siguiente solo si se agota)'], ['fija', 'Fija (una cuenta por agente, sin rotar)'], ['repartir', 'Repartir (por turnos entre las listas)']];
    const tok = n => n >= 1e6 ? (n / 1e6).toFixed(1) + ' M' : n >= 1e3 ? (n / 1e3).toFixed(1) + ' k' : String(n);
    let arrastrada = null;
    const llamar = async (m, u, b, ok) => {
      const r = await json(m, u, b), d = await leer(r);
      if (!r.ok) { avisar(typeof d === 'string' ? d : 'No se pudo completar', true); return null; }
      if (ok) avisar(ok); await refrescar(); return d;
    };
    const medidor = (frac, etiqueta, color) => h('span', {class: 'cta-med', title: etiqueta}, h('i', {style: `width:${Math.round(Math.min(1, Math.max(0, frac)) * 100)}%;background:${color}`}));
    function fila(c, d, maxSemana) {
      const nom = txt(c.nombre, {class: 'cta-nom', 'aria-label': 'Nombre de la cuenta', maxlength: '40'});
      nom.addEventListener('change', () => llamar('PUT', '/api/cuentas/' + c.id, {nombre: nom.value}, 'Nombre guardado.'));
      const act = chk('Activa', c.activa); act.i.addEventListener('change', () => llamar('PUT', '/api/cuentas/' + c.id, {activa: act.i.checked}));
      const res = h('span', {class: 'cta-res', role: 'status'});
      const cuando = c.estado === 'agotada' && c.agotada_hora ? ` · vuelve a estar disponible a las ${c.agotada_hora}` : '';
      const v = c.ventana, vig = v && v.reinicia * 1000 > Date.now();
      const el = h('div', {class: 'cta-fila', 'data-id': c.id},
        h('div', {class: 'cta-cab'},
          h('span', {class: 'cta-i', style: `background:${c.color}`, text: (c.nombre.trim()[0] ?? '?').toUpperCase()}), nom,
          h('span', {class: 'cta-pri', title: 'Prioridad: arrastra para reordenar', text: '#' + c.prioridad}),
          h('span', {class: 'cta-est', 'data-e': c.estado, text: ESTADO[c.estado] + cuando}), h('span', {class: 'relleno'}), act.el),
        h('div', {class: 'cta-datos'},
          h('small', {text: [c.principal ? 'Cuenta principal (configuración normal de Claude)' : 'Carpeta propia', c.email, c.plan].filter(Boolean).join(' · ')}),
          h('div', {class: 'cta-uso'},
            h('span', {text: `Hoy ${c.hoy.turnos} turnos · ${tok(c.hoy.tokens_in)} ent / ${tok(c.hoy.tokens_out)} sal`}),
            h('span', {text: `Semana ${c.semana.turnos} turnos · ${tok(c.semana.tokens_in)} ent / ${tok(c.semana.tokens_out)} sal`}),
            h('span', {text: `30 días ${c.mes.turnos} turnos · total ${c.total.turnos} turnos (${tok(c.total.tokens_in)} ent / ${tok(c.total.tokens_out)} sal)`}),
            medidor(maxSemana ? c.semana.turnos / maxSemana : 0, 'Turnos de la semana respecto de la cuenta que más usa', c.color),
            vig ? h('span', {text: `Ventana de 5 h: ${Math.round(v.utilizacion * 100)} % · se renueva a las ${v.reinicia_hora}`}) : '',
            vig ? medidor(v.utilizacion, 'Uso de la ventana de 5 horas que reporta Claude', v.utilizacion >= .85 ? 'var(--berm)' : v.utilizacion >= .6 ? 'var(--ambar)' : 'var(--cian)') : '')),
        h('div', {class: 'cfg-fila'},
          btn('Comprobar', async () => { res.textContent = 'Comprobando… (una llamada mínima a haiku)'; const r = await llamar('POST', `/api/cuentas/${c.id}/comprobar`); if (r) res.textContent = r.mensaje; }, 'peq'),
          c.principal ? '' : btn('Iniciar sesión', async () => { const r = await llamar('POST', `/api/cuentas/${c.id}/iniciar-sesion`, undefined, 'Terminal abierta: escribe /login, entra en el navegador y luego pulsa «Comprobar».'); return r; }, 'peq'),
          c.prioridad === 1 ? '' : btn('Usar esta primero', () => llamar('POST', `/api/cuentas/${c.id}/preferir`, undefined, 'Ahora es la de mayor prioridad.'), 'peq'),
          btn('Quitar', async () => {
            if (d.cuentas.length <= 1) { avisar('No se puede quitar la única cuenta.', true); return; }
            if (!(await confirmar('Quitar cuenta', c.principal ? `Se quita «${c.nombre}» de Lince. Tu sesión normal de Claude no se toca.` : `Se borra la carpeta de «${c.nombre}» y se cierra su sesión local en este equipo.`, 'Quitar'))) return;
            await llamar('DELETE', '/api/cuentas/' + c.id, undefined, 'Cuenta quitada.');
          }, 'peq pel'), res));
      reordenable(el, c.id, async (mueve, destino) => {
        const ids = d.cuentas.map(x => x.id).filter(x => x !== mueve); ids.splice(ids.indexOf(destino), 0, mueve);
        await llamar('PUT', '/api/cuentas-orden', {ids}, 'Prioridad guardada.');
      });
      return el;
    }
    function politica(d) {
      const pol = sel(d.politica, POLITICAS), hrs = num(d.horas_reinicio, 1, 168);
      const agentes = [C.toml.director, ...C.toml.agentes].filter(a => a.formato === 'claude-stream' && (a.id === 'director' || a.activo));
      const sels = agentes.map(a => ({a, s: sel(d.asignacion[a.id] ?? '', [['', 'según la política'], ...d.cuentas.map(c => [c.id, c.nombre])])}));
      return h('div', {class: 'cfg-sub'}, h('b', {text: 'Cómo se elige la cuenta'}), campo('Política', pol), campo('Si Claude no dice cuándo se reinicia el límite, esperar (horas)', hrs),
        h('b', {text: 'Cuenta fija por agente (opcional)'}), h('small', {text: 'Ej.: el director siempre en la cuenta A y los demás en la que toque. Si esa cuenta se agota, el agente rota solo con las políticas «prioridad» y «repartir».'}),
        ...sels.map(({a, s}) => campo(a.nombre, s)),
        pie(btn('Guardar política', () => {
          const asignacion = Object.fromEntries(sels.filter(({s}) => s.value).map(({a, s}) => [a.id, s.value]));
          if (d.asignacion['*'] && pol.value === 'fija') asignacion['*'] = d.asignacion['*'];
          llamar('PUT', '/api/cuentas-politica', {politica: pol.value, horas_reinicio: Number(hrs.value), asignacion}, 'Política guardada.');
        }, 'pri')));
    }
    function alta() {
      const nom = txt('', {placeholder: 'Nombre de la cuenta (p. ej. «Trabajo»)', maxlength: '40'});
      return h('div', {class: 'cfg-sub'}, h('b', {text: 'Agregar cuenta'}), campo('Nombre', nom, 'Crea una carpeta propia y abre una terminal para que inicies sesión con /login. Nunca se copian ni se muestran tus credenciales.'),
        pie(btn('Agregar y abrir terminal', async () => {
          if (!nom.value.trim()) { avisar('Escribe un nombre.', true); return; }
          const r = await llamar('POST', '/api/cuentas', {nombre: nom.value});
          if (r) avisar(r.aviso ? `Cuenta creada, pero ${r.aviso}` : 'Cuenta creada. En la terminal escribe /login, entra en el navegador y luego pulsa «Comprobar».', !!r.aviso);
        }, 'pri')));
    }
    const resumen = (s, id, prov) => {
      const c = s.lista.find(x => x.proveedor === prov && x.cuenta_id === id);
      if (!c) return 'sin datos todavía';
      const datos = c.saldo_monetario ? [`saldo ${c.saldo_monetario.monto.toFixed(2)} ${c.saldo_monetario.moneda}`] : c.ventanas.map(v => `${v.etiqueta}: ${Math.round(v.usado * 100)} %`);
      return [...datos, c.estado === 'ok' ? '' : c.motivo].filter(Boolean).join(' · ');
    };
    function deepseek(s) {
      const filaDs = c => {
        const ref = num(c.referencia ?? 0, 0, 1000000, 0.01);
        ref.addEventListener('change', () => llamar('PUT', '/api/saldos/deepseek/' + c.id, {referencia: Number(ref.value)}, 'Referencia guardada.'));
        const fuente = c.fuente === 'opencode' ? 'Llave de DEEPSEEK_API_KEY o de opencode' : c.fuente === 'dpapi' ? 'Llave cifrada con Windows (DPAPI)' : `Llave de la variable ${c.fuente.slice(4)}`;
        return h('div', {class: 'cfg-sub'}, h('b', {text: c.nombre}), h('small', {text: `${fuente} · ${resumen(s, c.id, 'deepseek')}`}),
          campo('Monto de la última recarga (referencia del anillo)', ref, '0 = usar el mayor saldo visto.'),
          c.base ? '' : pie(btn('Quitar', async () => {
            if (!(await confirmar('Quitar cuenta', `Se quita «${c.nombre}» y se borra su llave cifrada, si la tiene.`, 'Quitar'))) return;
            await llamar('DELETE', '/api/saldos/deepseek/' + c.id, undefined, 'Cuenta quitada.');
          }, 'peq pel')));
      };
      const nom = txt('', {placeholder: 'p. ej. «Personal»', maxlength: '40'});
      const llave = h('input', {type: 'password', autocomplete: 'off', spellcheck: 'false'});
      const variable = txt('', {placeholder: 'p. ej. DEEPSEEK_API_KEY_2', maxlength: '64'});
      return [...s.deepseek.map(filaDs), h('div', {class: 'cfg-sub'}, h('b', {text: 'Agregar llave de DeepSeek'}), campo('Nombre', nom),
        campo('Llave', llave, 'Se cifra con Windows (DPAPI) para tu usuario. Lince no la vuelve a mostrar.'), campo('O el nombre de una variable de entorno', variable),
        pie(btn('Agregar', async () => {
          const cuerpo = {nombre: nom.value, llave: llave.value, variable: variable.value};
          llave.value = '';
          await llamar('POST', '/api/saldos/deepseek', cuerpo, 'Cuenta agregada.');
        }, 'pri')))];
    }
    function monitor(s) {
      const a = s.ajustes, pct = num(a.umbral_pct, 50, 100), min = num(a.umbral_saldo, 0, 1000, 0.01), r = num(a.refresco_min, 1, 120), rd = num(a.refresco_deepseek_min, 1, 120);
      return h('div', {class: 'cfg-sub'}, h('b', {text: 'Monitor de saldos'}),
        campo('Rotar antes de fallar: dar por agotada una cuenta al llegar a (%)', pct), campo('Saldo mínimo de DeepSeek', min),
        campo('Refrescar Claude y Gemini cada (minutos)', r), campo('Refrescar DeepSeek cada (minutos)', rd),
        pie(btn('Guardar', () => llamar('PUT', '/api/saldos/ajustes', {umbral_pct: Number(pct.value), umbral_saldo: Number(min.value), refresco_min: Number(r.value), refresco_deepseek_min: Number(rd.value)}, 'Ajustes guardados.'), 'pri')));
    }
    async function refrescar() {
      const d = await leer(await fetch('/api/cuentas')), s = await leer(await fetch('/api/saldos'));
      if (typeof d === 'string' || typeof s === 'string') { caja.textContent = typeof d === 'string' ? d : s; return; }
      const maxSemana = Math.max(0, ...d.cuentas.map(c => c.semana.turnos));
      const grupo = t => h('h2', {class: 'cta-grupo', text: t});
      caja.replaceChildren(grupo('Claude'), h('p', {class: 'cfg-nota', text: 'Cada cuenta es una carpeta de configuración de Claude Code propia. Lince usa la primera que esté lista y, si se agota, repite la misma orden con la siguiente. Arrastra para cambiar la prioridad.'}),
        d.simulando ? h('p', {class: 'cfg-nota cta-sim', text: 'Modo de prueba: LINCE_SIMULAR_LIMITE está activo (solo en compilaciones de depuración).'}) : '',
        ...d.cuentas.map(c => fila(c, d, maxSemana)), alta(), politica(d),
        grupo('Gemini'), h('p', {class: 'cfg-nota', text: `Una sola cuenta: agy no permite perfiles. ${resumen(s, 'agy', 'gemini')}`}),
        grupo('DeepSeek'), ...deepseek(s), grupo('Todas'), monitor(s));
    }
    refrescar(); return [caja];
  };

  /* Llaves de API: pegar, cambiar, probar y borrar. La llave entra por PUT y nunca vuelve: solo su origen y los últimos 4 caracteres. */
  S.llaves = () => {
    const caja = h('div', {class: 'cfg-llaves'}), msj = h('p', {class: 'cfg-nota', role: 'status'});
    const ORIGEN = {lince: 'guardada en Lince (cifrada con Windows)', windows: 'tomada de la variable de Windows', falta: 'no está en Lince ni en Windows (opencode puede tenerla en su propio almacén)'};
    let datos = null;
    async function llamar(m, ruta, cuerpo, ok) {
      const r = await json(m, ruta, cuerpo), d = await leer(r);
      if (!r.ok) { avisar(typeof d === 'string' ? d : 'No se pudo', true); return null; }
      if (ok) avisar(ok);
      return d;
    }
    function fila(l) {
      const res = h('span', {class: 'llave-res', role: 'status'});
      const campoNuevo = h('input', {type: 'password', autocomplete: 'new-password', spellcheck: 'false', placeholder: 'Pega aquí la llave nueva', 'aria-label': 'Llave nueva de ' + l.nombre, maxlength: '512'});
      const editor = h('div', {class: 'llave-editor', hidden: ''}, campoNuevo,
        btn('Guardar llave', async () => {
          const v = campoNuevo.value; campoNuevo.value = ''; // nunca queda en el campo
          if (!v.trim()) { avisar('Pega la llave primero.', true); return; }
          const d = await llamar('PUT', '/api/llaves/' + encodeURIComponent(l.nombre), {valor: v}, `Llave de ${l.nombre} guardada (cifrada).`);
          if (d) { datos = d; pintar(); }
        }, 'pri peq'), btn('Cancelar', () => { campoNuevo.value = ''; editor.hidden = true; }, 'peq'));
      return h('div', {class: 'cfg-sub llave', 'data-nombre': l.nombre},
        h('b', {text: l.nombre}),
        h('small', {class: 'llave-estado', 'data-origen': l.origen, text: `${ORIGEN[l.origen]}${l.ultimos4 ? ` · termina en ${l.ultimos4}` : ''}`}),
        h('small', {text: l.agentes.length ? `La usan: ${l.agentes.join(', ')}` : 'Ningún agente la declara en env_permitidas (todavía).'}),
        editor,
        h('div', {class: 'cfg-pie llave-bot'},
          btn(l.origen === 'falta' ? 'Pegar llave' : 'Cambiar', () => { editor.hidden = !editor.hidden; if (!editor.hidden) campoNuevo.focus(); }),
          btn('Probar', async () => {
            res.textContent = 'Probando…'; res.dataset.e = '';
            const d = await llamar('POST', `/api/llaves/${encodeURIComponent(l.nombre)}/probar`);
            if (d) { res.textContent = d.mensaje; res.dataset.e = d.ok ? 'ok' : 'no'; } else res.textContent = '';
          }),
          l.origen === 'lince' ? btn('Borrar', async () => {
            if (!(await confirmar('Borrar llave', `Se borra la llave de ${l.nombre} guardada en Lince.${l.en_windows ? ' Volverá a valer la variable de Windows.' : ' Los agentes que la usan dejarán de poder conectarse hasta que pegues otra.'}`, 'Borrar'))) return;
            const d = await llamar('DELETE', '/api/llaves/' + encodeURIComponent(l.nombre), undefined, `Llave de ${l.nombre} borrada.`);
            if (d) { datos = d; pintar(); }
          }, 'pel') : Object.assign(btn('Borrar', () => {}, 'pel'), {disabled: true, title: 'Viene de una variable de Windows: bórrala en Configuración de Windows (Variables de entorno).'}),
          res));
    }
    function pintar() {
      const nom = txt('', {placeholder: 'p. ej. MI_PROVEEDOR_API_KEY', maxlength: '64', 'aria-label': 'Nombre de la variable'});
      const val = h('input', {type: 'password', autocomplete: 'new-password', spellcheck: 'false', 'aria-label': 'Llave', maxlength: '512'});
      caja.replaceChildren(
        h('p', {class: 'cfg-nota', text: 'Una fila por variable que algún agente pide en env_permitidas. La llave guardada aquí se cifra con Windows (DPAPI, solo tu usuario en este equipo), vale más que la variable de Windows y solo se le pasa a los agentes que la declaran. Lince nunca la vuelve a mostrar: solo cómo termina.'}),
        datos.cifrado ? '' : h('p', {class: 'cfg-nota llave-no', text: 'Este sistema no tiene DPAPI: no se puede guardar nada. Usa variables de entorno.'}),
        ...datos.llaves.map(fila),
        h('div', {class: 'cfg-sub llave-alta'}, h('b', {text: 'Agregar variable'}),
          campo('Nombre', nom, 'En MAYÚSCULAS y terminada en _API_KEY o _TOKEN (o con SECRET). Después declárala en env_permitidas del agente que la use.'), campo('Llave', val),
          pie(btn('Agregar', async () => {
            const v = val.value; val.value = '';
            const d = await llamar('PUT', '/api/llaves/' + encodeURIComponent(nom.value.trim().toUpperCase()), {valor: v}, 'Variable agregada.');
            if (d) { datos = d; pintar(); }
          }, 'pri'))),
        msj);
    }
    (async () => {
      const d = await leer(await fetch('/api/llaves'));
      if (typeof d === 'string') { caja.textContent = d; return; }
      datos = d; pintar();
    })();
    return [caja];
  };

  S.mcp = () => {
    const caja = h('div', {class: 'cfg-mcp'}, h('p', {class: 'cfg-nota cargando', text: 'Cargando…'}));
    const cargarMcp = async () => {
      const d = await leer(await fetch('/api/mcp')); caja.replaceChildren();
      caja.append(h('div', {class: 'cfg-fila'}, h('span', {class: 'cfg-nota', text: d.cargando ? 'consultando claude mcp list…' : `${d.mcp.length} servidores de Claude`}),
        btn('Refrescar lista', async () => { await json('POST', '/api/mcp/refrescar'); setTimeout(cargarMcp, 1500); }, 'peq')));
      for (const m of d.mcp) {
        const fila = h('div', {class: 'cfg-mcp-f'}, h('span', {class: 'pt', 'data-e': m.estado}), h('b', {text: m.nombre}), h('small', {text: `${m.origen} · ${m.destino || m.detalle}`}));
        if (m.asignable) {
          const chips = h('div', {class: 'chips-ag'});
          for (const id of d.destinos) { const on = m.agentes.includes(id);
            chips.append(h('button', {class: 'chipag', type: 'button', 'aria-pressed': String(on), text: id, onclick: async () => { await json('POST', '/api/mcp/asignar', {agente: id, mcp: m.nombre, activo: !on}); cargarMcp(); }})); }
          fila.append(chips);
        } else fila.append(h('small', {text: m.origen === 'usuario' ? 'Sin definición en ~/.claude.json.' : 'Solo disponible en sesión normal de Claude.'}));
        caja.append(fila);
      }
    };
    cargarMcp(); return [caja];
  };

  S.memoria = () => {
    const lim = num(C.prefs.memoria.limite_proyecto, 1000, 50000, 500), dias = num(30, 1, 3650), res = h('p', {class: 'cfg-nota'});
    const contar = async simular => { const r = await json('POST', '/api/config/acciones/limpiar-memoria', {dias: Number(dias.value), simular}), d = await leer(r);
      if (!r.ok) { res.textContent = String(d); return null; } return d; };
    return [campo('Caracteres de proyecto.md inyectados al director', lim, 'Entre 1000 y 50000 (hoy 6000 por defecto).'),
      h('div', {class: 'cfg-sub'}, h('b', {text: 'Tareas guardadas'}), campo('Borrar tareas sin tocar desde hace (días)', dias),
        pie(btn('Ver cuántas', async () => { const d = await contar(true); if (d) res.textContent = `${d.carpetas} carpetas (${(d.bytes / 1024).toFixed(0)} KB) se borrarían.`; }),
          btn('Borrar', async () => {
            const sim = await contar(true); if (!sim) return;
            if (!sim.carpetas) { res.textContent = 'No hay tareas tan viejas.'; return; }
            if (!(await confirmar('Borrar tareas viejas', `Se borran ${sim.carpetas} carpetas de tareas (${(sim.bytes / 1024).toFixed(0)} KB) de memoria/sesiones. No se puede deshacer.`, 'Borrar'))) return;
            const d = await contar(false); if (d) res.textContent = `Borradas ${d.carpetas} carpetas.`;
          }, 'pel')), res),
      pie(btn('Abrir carpeta de memoria', () => json('POST', '/api/config/acciones/abrir', {que: 'memoria'}))),
      botonesSeccion('memoria', () => guardarSeccion('memoria', {limite_proyecto: Number(lim.value)}))];
  };

  S.vista_previa = () => {
    const cmd = txt(C.toml.vista_previa.comando), url = txt(C.toml.vista_previa.url), disp = sel(C.prefs.vista_previa.dispositivo,
      [['escritorio', 'Escritorio'], ['iphone15', 'iPhone 15 (393×852)'], ['pixel8', 'Pixel 8 (412×915)'], ['galaxy-s24', 'Galaxy S24 (360×780)'], ['ipad-mini', 'iPad Mini (744×1133)']]);
    const rec = chk('Recargar la vista tras editar un agente (si el servidor no usa HMR)', C.prefs.vista_previa.recarga_auto);
    return [campo('Comando del dev server por defecto', cmd, 'Solo se usa si el proyecto no se autodetecta ni tiene .lince/proyecto.toml.'), campo('URL del dev server por defecto', url, 'Solo localhost.'),
      campo('Dispositivo por defecto', disp, 'Los marcos de móvil llegan en la fase 1B.'), rec.el,
      botonesSeccion('vista_previa', () => guardarSeccion('vista_previa', {comando: cmd.value, url: url.value, dispositivo: disp.value, recarga_auto: rec.i.checked}))];
  };

  S.apariencia = () => {
    const a = C.prefs.apariencia, v = num(a.velocidad_orbitas, 0, 3, 0.1), ar = chk('Auto-rotación de la cámara', a.auto_rotacion), est = num(a.densidad_estrellas, 0, 3, 0.1);
    const gasto = chk('Mostrar el gasto de la pestaña (US$ y tokens) en la barra de arriba', a.mostrar_gasto);
    const temaEd = sel(a.tema_editor ?? 'grafito', [['grafito', 'Grafito (gris, por defecto)'], ['obsidiana', 'Obsidiana (casi negro)'], ['claro', 'Claro'], ['contraste', 'Alto contraste']]);
    temaEd.addEventListener('change', () => guardarSeccion('apariencia', {...C.prefs.apariencia, tema_editor: temaEd.value}));
    gasto.i.addEventListener('change', () => guardarSeccion('apariencia', {...C.prefs.apariencia, mostrar_gasto: gasto.i.checked}));
    const aspecto = sel(a.aspecto_orbes ?? 'orbes', [['orbes', 'Orbes (esferas, como siempre)'], ['planetas', 'Planetas (cada agente con su mundo)']]);
    aspecto.addEventListener('change', () => guardarSeccion('apariencia', {...C.prefs.apariencia, aspecto_orbes: aspecto.value}));
    const et = chk('Mostrar etiquetas de estado en el mapa', a.mostrar_etiquetas), tam = num(a.tamano_fuente, 90, 130, 5);
    const mov = sel(a.movimiento, [['animado', 'Siempre animado'], ['sistema', 'Seguir a Windows'], ['reducido', 'Reducido']]);
    const winApagado = !!C.windows_reduce;
    const avisoMov = h('small', {role: 'status'});
    const pintarAviso = () => { avisoMov.textContent = mov.value === 'sistema' && winApagado ? 'Windows tiene las animaciones apagadas (Configuración › Accesibilidad › Efectos visuales): con esta opción Lince no se anima.' : ''; };
    mov.addEventListener('change', pintarAviso); pintarAviso();
    const movEl = h('div', {class: 'cfg-campo'}, h('label', {text: 'Movimiento'}), mov, avisoMov);

    /* --- constelación 3D: calidad, tope de nodos y ajuste automático --- */
    const NOMBRES_CAL = {1: 'Mínima', 2: 'Baja', 3: 'Normal', 4: 'Alta', 5: 'Máxima'};
    const cal = h('input', {type: 'range', min: '1', max: '5', step: '1', value: String(a.constelacion_calidad ?? 3)});
    const calVal = h('output', {class: 'cfg-rango-val', text: NOMBRES_CAL[cal.value] ?? ''});
    /* Gráficos Bajo / Medio / Alto: atajo sobre la misma calidad 1–5 (bajo 1–2, medio 3, alto 4–5). */
    const NIVELES = [
      ['bajo', 'Bajo', 2, 'Para equipos modestos o batería.', 'Órbitas, resultados, diff, faros y flechas. Sin túnel, palabras, ondas, huellas ni larga exposición.'],
      ['medio', 'Medio', 3, 'El equilibrio de siempre.', 'Todas las animaciones, con el salto entre vistas en versión ligera.'],
      ['alto', 'Alto', 4, 'Para una buena tarjeta de video.', 'Todo al máximo: túnel completo, cielo 8K, más detalle y nitidez.']];
    const nivelDe = n => n <= 2 ? 'bajo' : n >= 4 ? 'alto' : 'medio';
    const niveles = h('div', {class: 'cfg-niveles', role: 'radiogroup', 'aria-label': 'Nivel de gráficos'});
    const pintarNiveles = () => niveles.querySelectorAll('button').forEach(b => b.setAttribute('aria-checked', String(b.dataset.n === nivelDe(Number(cal.value)))));
    for (const [id, t, c, sub, que] of NIVELES) niveles.append(h('button', {type: 'button', role: 'radio', class: 'cfg-nivel', 'data-n': id, onclick: () => { cal.value = String(c); pintarCal(); cal.dispatchEvent(new Event('change')); }},
      h('i', {'aria-hidden': 'true'}), h('b', {text: t}), h('span', {text: sub}), h('small', {text: que})));
    const pintarCal = () => { calVal.textContent = NOMBRES_CAL[cal.value] ?? ''; pintarNiveles(); };
    cal.addEventListener('input', pintarCal); pintarNiveles();
    const nodosActual = Number(a.constelacion_max_nodos) || 0;
    const opcionesNodos = [[500, '500'], [1000, '1.000'], [2500, '2.500'], [5000, '5.000'], [0, 'Todos']].map(([k, t]) => [String(k), t]);
    if (!opcionesNodos.some(([k]) => Number(k) === nodosActual)) opcionesNodos.unshift([String(nodosActual), String(nodosActual)]);
    const maxNodos = sel(String(nodosActual), opcionesNodos);
    const auto = chk('Bajar la calidad sola si va lento (menos de 40 fps; 20 en calidades 1 y 2)', a.constelacion_auto);
    const girar = chk('Girar alrededor del cerebro', a.constelacion_girar ?? true);
    const guardarNotas = chk('Guardar conversaciones como notas en la bóveda', a.constelacion_guardar_notas);
    const carpetaNotas = txt(a.constelacion_carpeta_notas ?? '_lince', {maxlength: '120', placeholder: '_lince'});
    const indicador = h('p', {class: 'cfg-indicador', role: 'status'});
    const miles = n => Number(n).toLocaleString('es-CL');
    const medir = () => {
      let m = null;
      try { m = typeof ctx.constelacion === 'function' ? ctx.constelacion() : null; } catch { m = null; }
      if (!m) { indicador.dataset.e = ''; indicador.textContent = 'Abre Órbitas, Archivos o Historial para ver los fps.'; return; }
      if (m.orbitas) { indicador.dataset.e = 'ok'; indicador.textContent = [`${Math.round(Number(m.fps) || 0)} fps`, 'Órbitas', m.resolucion ? `resolución ×${m.resolucion}` : '', m.reposo ? 'en reposo (más lento a propósito)' : ''].filter(Boolean).join(' · '); return; }
      const partes = [`${Math.round(Number(m.fps) || 0)} fps`, `${miles(m.nodos ?? 0)} nodos`, `${miles(m.aristas ?? 0)} aristas`];
      if (Number.isFinite(m.mostrando) && Number.isFinite(m.total) && m.mostrando < m.total) partes.push(`mostrando ${miles(m.mostrando)} de ${miles(m.total)}`);
      indicador.dataset.e = 'ok'; indicador.textContent = partes.join(' · ');
    };
    const reloj = setInterval(() => { if (!indicador.isConnected) { clearInterval(reloj); return; } medir(); }, 1000);
    medir();

    const constelacion = () => ({constelacion_calidad: Number(cal.value), constelacion_max_nodos: Number(maxNodos.value), constelacion_auto: auto.i.checked, constelacion_girar: girar.i.checked,
      constelacion_guardar_notas: guardarNotas.i.checked, constelacion_carpeta_notas: carpetaNotas.value});
    const datos = () => ({velocidad_orbitas: Number(v.value), auto_rotacion: ar.i.checked, densidad_estrellas: Number(est.value), mostrar_etiquetas: et.i.checked,
      tamano_fuente: Number(tam.value), movimiento: mov.value, mostrar_gasto: gasto.i.checked, tema_editor: temaEd.value, aspecto_orbes: aspecto.value, ...constelacion()});
    // El PUT reemplaza Apariencia entera: se manda siempre el objeto completo. En el cambio
    // inmediato se parte de lo ya guardado para no arrastrar ediciones a medias de otros campos.
    for (const el of [cal, maxNodos, auto.i, girar.i, guardarNotas.i, carpetaNotas]) el.addEventListener('change', () => guardarSeccion('apariencia', {...C.prefs.apariencia, ...constelacion()}));

    return [h('h3', {class: 'cfg-apartado', text: 'Gráficos'}), niveles,
      h('div', {class: 'cfg-campo'}, h('label', {text: 'Ajuste fino de calidad'}), h('div', {class: 'cfg-rango'}, cal, calVal), h('small', {text: 'Se guarda al momento. «Máxima» sube aún más la nitidez.'})), auto.el, movEl,
      h('h3', {class: 'cfg-apartado', text: 'Barra de arriba'}), gasto.el,
      h('h3', {class: 'cfg-apartado', text: 'Editor de código'}), campo('Tema', temaEd, 'Colores de las pestañas de código. Se aplica al momento.'),
      h('h3', {class: 'cfg-apartado', text: 'Mapa'}),
      campo('Aspecto de los orbes', aspecto, 'Planetas: Lógica es una ciudad con naves, Mecánico un planeta de robots… Un agente sin diseño propio recibe un planeta de su color. Se aplica al momento.'),
      h('div', {class: 'cfg-fila'}, campo('Velocidad de las órbitas (0 = quietas, 1 = normal)', v), campo('Densidad de estrellas del fondo (0–3)', est, 'Se aplica al recargar la página.')), ar.el, et.el,
      campo('Tamaño de fuente de los cajones (%)', tam), h('h3', {class: 'cfg-apartado', text: 'Constelación'}),
      campo('Máximo de nodos', maxNodos, '«Todos» dibuja el grafo completo; un tope ayuda si el equipo va lento.'),
      girar.el, guardarNotas.el,
      campo('Carpeta de las notas', carpetaNotas, 'Dentro de la bóveda. Lince solo crea y amplía sus propias notas.'),
      indicador,
      pie(btn('Restablecer disposición de cajones', () => { restablecerDisposicion(); avisar('Disposición restablecida.'); })),
      botonesSeccion('apariencia', () => guardarSeccion('apariencia', datos()))];
  };

  S.atajos = () => {
    const GRUPOS_AT = [ // [id, nombre, por defecto]: los mismos de `atajos_por_defecto` (prefs.rs)
      ['Ventana', [['izq', 'Cajón izquierdo', 'Ctrl+B'], ['abajo', 'Cajón inferior', 'Ctrl+J'], ['der', 'Cajón derecho', 'Ctrl+Alt+B'], ['solo3d', 'Solo 3D', 'Ctrl+.'], ['nueva', 'Nueva sesión', 'Ctrl+T'],
        ['cerrar', 'Cerrar pestaña', 'Ctrl+W'], ['enviar', 'Enviar mensaje', 'Ctrl+Enter'], ['cine', 'Modo cine', 'Ctrl+Alt+C']]],
      ['Editor y archivos', [['rapido', 'Abrir un archivo por su nombre', 'Ctrl+P'], ['buscar', 'Buscar en todo el proyecto', 'Ctrl+Shift+F'], ['terminal', 'Abrir una terminal', 'Ctrl+Ñ'],
        ['ia', 'Pedir a la IA sobre lo seleccionado (en el código)', 'Ctrl+I'], ['ordenar', 'Ordenar el código (en el código)', 'Alt+Shift+F']]]];
    const FIJOS = [['Guardar el archivo', 'Ctrl+S'], ['Buscar dentro del archivo', 'Ctrl+F'], ['Buscar y reemplazar en el archivo', 'Ctrl+H'], ['Todas las órdenes del editor', 'F1'], ['Expandir Emmet (HTML y CSS)', 'Tab'],
      ['Cambiar de sesión', 'Ctrl+1…9'], ['Orientar al director en el turno en curso', 'Ctrl+Shift+Enter'], ['Órbitas · Archivos · Memoria · Historial · MCP · Agentes', 'Alt+1…6'], ['Volver a Órbitas', 'Esc']];
    const NOMBRES = {...Object.fromEntries(GRUPOS_AT.flatMap(([, v]) => v)), rsvp: 'Lector RSVP'};
    const efectivos = {...C.atajos_efectivos}; const filas = h('div', {class: 'cfg-atajos'}), conf = h('div', {class: 'cfg-conf'});
    const rsvp = {atajo: C.prefs.rsvp.atajo};
    const RESERVADOS = ['Ctrl+Tab', 'Ctrl+Shift+Tab', 'Alt+F4', 'Ctrl+F4'];
    const revisar = () => {
      conf.replaceChildren(); const todos = [...Object.entries(efectivos), ['rsvp', rsvp.atajo]];
      for (let i = 0; i < todos.length; i++) for (let j = i + 1; j < todos.length; j++) if (todos[i][1] === todos[j][1]) conf.append(h('p', {class: 'no', text: `«${todos[i][1]}» está en «${NOMBRES[todos[i][0]]}» y en «${NOMBRES[todos[j][0]]}».`}));
      for (const [id, c] of todos) {
        if (id !== 'rsvp' && RESERVADOS.includes(c)) conf.append(h('p', {class: 'av', text: `«${c}» (${NOMBRES[id]}) lo reserva el navegador: puede no funcionar en la ventana.`}));
        if (/^Ctrl\+Alt\+[A-Z0-9]$/.test(c)) conf.append(h('p', {class: 'av', text: `«${c}» (${NOMBRES[id]}) equivale a AltGr+tecla en teclado español: puede romper @, € o \\.`}));
      }
    };
    const pintarFilas = () => {
      filas.replaceChildren();
      const fila = (etq, id, valor, poner, defecto) => { const b = h('button', {type: 'button', class: 'btn peq kbd', text: valor ?? 'Sin asignar', 'aria-label': `Cambiar «${etq}»: ${valor ?? 'sin asignar'}`});
        b.addEventListener('click', async () => { b.textContent = 'Pulsa la combinación…'; const c = await capturarAtajo(); if (c) poner(c); pintarFilas(); });
        filas.append(h('div', {class: 'cfg-atajo'}, h('span', {text: etq}), b, btn('Restablecer', () => { poner(defecto); pintarFilas(); }, 'peq'))); };
      for (const [titulo, v] of GRUPOS_AT) { filas.append(h('h3', {class: 'cfg-apartado', text: titulo})); for (const [id, n, def] of v) fila(n, id, efectivos[id], c => { efectivos[id] = c; }, def); }
      filas.append(h('h3', {class: 'cfg-apartado', text: 'En todo Windows'}));
      fila('Lector RSVP (global, funciona en cualquier app)', 'rsvp', rsvp.atajo, c => { rsvp.atajo = c; }, 'Ctrl+Alt+R');
      revisar();
    };
    pintarFilas();
    return [h('p', {class: 'cfg-nota', text: 'Haz clic en una combinación y pulsa la nueva. Un duplicado no se puede guardar; los avisos amarillos sí.'}), filas, conf,
      h('h3', {class: 'cfg-apartado', text: 'Fijos (no se cambian)'}),
      h('div', {class: 'cfg-atajos'}, ...FIJOS.map(([n, c]) => h('div', {class: 'cfg-atajo fijo'}, h('span', {text: n}), h('kbd', {text: c})))),
      botonesSeccion('atajos', async () => {
        if (conf.querySelector('.no')) { avisar('Hay una combinación repetida: cámbiala antes de guardar.', true); return; }
        const r1 = await json('PUT', '/api/config/rsvp', {...C.prefs.rsvp, atajo: rsvp.atajo}), t1 = await leer(r1);
        if (!r1.ok) { avisar(typeof t1 === 'string' ? t1 : 'No se pudo guardar el atajo del lector', true); return; }
        await guardarSeccion('atajos', efectivos);
      })];
  };

  S.rsvp = () => {
    const r = C.prefs.rsvp, wpm = num(r.wpm, 100, 1500, 25), chunk = num(r.chunk, 1, 5), w = num(r.ancho, 300, 1920, 10), hh = num(r.alto, 120, 1080, 10), fs = num(r.tam_fuente, 16, 160, 2);
    const cf = color(r.color_fuente), cb = color(r.color_fondo), co = color(r.color_orp), al = sel(r.alineacion, [['left', 'Izquierda'], ['center', 'Centro'], ['right', 'Derecha']]);
    const aj = h('button', {type: 'button', class: 'btn peq kbd', text: r.atajo}); let atajo = r.atajo;
    aj.addEventListener('click', async () => { aj.textContent = 'Pulsa la combinación…'; const c = await capturarAtajo(); atajo = c || atajo; aj.textContent = atajo; });
    const estado = h('p', {class: 'cfg-nota'}); estado.textContent = {ok: `Atajo global activo: ${r.atajo}`, atajo_ocupado: '⚠ Otra aplicación usa ese atajo: elige otro.', atajo_invalido: '⚠ Atajo no válido.'}[ctx.estadoRsvp()] ?? '';
    const datos = () => ({wpm: Number(wpm.value), chunk: Number(chunk.value), ancho: Number(w.value), alto: Number(hh.value), tam_fuente: Number(fs.value), color_fuente: cf.t.value, color_fondo: cb.t.value,
      alineacion: al.value, atajo, color_orp: co.t.value});
    const demo = h('div', {class: 'cfg-rsvp-demo'}); const parar = rsvpDemo(demo, datos);
    for (const i of [wpm, chunk, fs, cf.t, cb.t, co.t, al]) i.addEventListener('input', () => parar.refrescar());
    return [estado, h('div', {class: 'cfg-fila'}, campo('Velocidad (palabras/min)', wpm), campo('Palabras por bloque', chunk), campo('Tamaño de fuente (px)', fs)),
      h('div', {class: 'cfg-fila'}, campo('Ancho de ventana (px)', w), campo('Alto de ventana (px)', hh), campo('Alineación', al)), h('div', {class: 'cfg-fila'}, campo('Color del texto', cf.el), campo('Color de fondo', cb.el), campo('Color del pivote', co.el)),
      campo('Atajo global', aj, 'Selecciona texto en cualquier app y pulsa el atajo.'), campo('Vista previa', demo),
      pie(btn('Restablecer sección', () => restablecer('rsvp')), btn('Probar', async () => {
        if (!(await guardarSeccion('rsvp', datos()))) return;
        await json('POST', '/api/rsvp/abrir', {texto: 'Así se verá el lector de lectura rápida. Selecciona texto en cualquier aplicación, pulsa el atajo y las palabras pasan al centro de la pantalla. Puedes ajustar velocidad, tamaño y colores.'});
      }), btn('Guardar', () => guardarSeccion('rsvp', datos()), 'pri'))];
  };

  S.sistema = () => {
    const s = C.prefs.sistema, iv = num(s.intervalo_s, 1, 10), cpu = num(s.umbral_cpu, 10, 100), ram = num(s.umbral_ram, 10, 100), dis = num(s.umbral_disco, 10, 100);
    return [campo('Intervalo de muestreo (s)', iv), h('div', {class: 'cfg-fila'}, campo('Alerta CPU (%)', cpu), campo('Alerta RAM (%)', ram), campo('Alerta disco (%)', dis)),
      botonesSeccion('sistema', () => guardarSeccion('sistema', {intervalo_s: Number(iv.value), umbral_cpu: Number(cpu.value), umbral_ram: Number(ram.value), umbral_disco: Number(dis.value)}))];
  };

  /* --- app móvil --- */
  S.movil = () => {
    const caja = h('div', {}, h('p', {class: 'cfg-nota', text: 'Consultando Tailscale…'}));
    const pedirMovil = async (m, u, b) => {
      const r = await json(m, u, b), d = await leer(r);
      if (!r.ok) { avisar(typeof d === 'string' && d ? d : 'No se pudo completar', true); return null; }
      return d;
    };
    const fecha = s => new Date(s * 1000).toLocaleString('es-CL', {day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false});
    const pintarMovil = d => {
      if (!d) return;
      const t = d.tailscale, act = chk('Activar acceso móvil (solo dentro de tu tailnet, nunca internet)', d.activo), quita = chk('Quitar «tailscale serve» al cerrar Lince', d.quitar_serve_al_cerrar);
      const notas = chk('Permitir leer notas desde el teléfono (si no, solo ve la forma y los títulos)', d.leer_notas);
      const ajustar = async () => { avisar('Aplicando…'); const n = await pedirMovil('PUT', '/api/movil/ajustes', {activo: act.i.checked, quitar_serve_al_cerrar: quita.i.checked, leer_notas: notas.i.checked}); if (n) { avisar('Guardado.'); pintarMovil(n); } };
      for (const c of [act, quita, notas]) c.i.addEventListener('change', ajustar);
      const SERVE = {activo: 'sirviendo Lince por HTTPS', libre: 'sin configurar', ocupado: 'el puerto 443 ya sirve otra cosa', funnel: 'el 443 está en funnel (internet): no se usa', desconocido: '—'};
      const fila = (k, v) => h('div', {class: 'cfg-ruta'}, h('b', {text: k}), h('code', {text: v}));
      const diag = [fila('Tailscale', !t.instalado ? 'no instalado' : ({Running: 'conectado', Stopped: 'apagado', NeedsLogin: 'sin sesión iniciada'}[t.backend] ?? (t.backend || 'sin comprobar'))),
        fila('Nombre MagicDNS', t.dns || '—'), fila('Certificado HTTPS', t.https_ok ? 'correcto' : t.certificados ? 'activado, sin respuesta aún' : 'no activado en la tailnet'),
        fila('Serve', SERVE[t.serve] ?? t.serve), fila('Latencia', t.latencia_ms == null ? '—' : `${t.latencia_ms} ms`)];
      if (t.error) diag.push(h('p', {class: 'cfg-nota', role: 'status', text: t.error}));
      const qr = h('div', {class: 'cfg-qr', 'aria-live': 'polite'});
      const vincular = async () => {
        const v = await pedirMovil('POST', '/api/movil/vincular');
        if (!v) return;
        const img = h('img', {alt: 'Código QR para vincular el teléfono', width: '240', height: '240', src: 'data:image/svg+xml,' + encodeURIComponent(v.svg)});
        const reloj = h('p', {class: 'cfg-nota'});
        qr.replaceChildren(img, reloj, h('code', {class: 'cfg-qr-url', text: v.url}), v.aviso ? h('p', {class: 'cfg-nota', text: v.aviso}) : '');
        const fin = Date.now() + v.expira_s * 1000, antes = d.dispositivos.length;
        const tic = setInterval(async () => {
          if (!qr.isConnected) { clearInterval(tic); return; }
          const quedan = Math.round((fin - Date.now()) / 1000);
          if (quedan <= 0) { clearInterval(tic); qr.replaceChildren(h('p', {class: 'cfg-nota', text: 'El código venció. Pulsa «Vincular dispositivo» otra vez.'})); return; }
          reloj.textContent = `Un solo uso · vence en ${quedan} s`;
          if (quedan % 3 === 0) { const n = await (await fetch('/api/movil/estado')).json(); if (n.dispositivos.length > antes) { clearInterval(tic); avisar('Dispositivo vinculado.'); pintarMovil(n); } }
        }, 1000);
      };
      const editarDe = x => {
        const c = chk('Editar código desde este teléfono', x.editar);
        c.i.addEventListener('change', async () => {
          const n = await pedirMovil('PUT', `/api/movil/dispositivos/${x.id}/editar`, {permitir: c.i.checked});
          if (n) { avisar(c.i.checked ? 'Ese teléfono ya puede guardar cambios.' : 'Ese teléfono queda en solo lectura.'); pintarMovil(n); } else c.i.checked = !c.i.checked;
        });
        return c.el;
      };
      const lista = d.dispositivos.length ? d.dispositivos.map(x => h('div', {class: 'cfg-disp'},
        h('span', {}, h('b', {text: x.nombre}), h('small', {text: `${x.modelo || 'sin modelo'} · vinculado ${fecha(x.creado)} · visto ${fecha(x.visto)}`})),
        editarDe(x), btn('Revocar', async () => {
          if (!(await confirmar('Revocar dispositivo', `«${x.nombre}» dejará de poder entrar a Lince.`, 'Revocar'))) return;
          pintarMovil(await pedirMovil('DELETE', '/api/movil/dispositivos/' + x.id));
        }, 'peq'))) : [h('p', {class: 'cfg-nota', text: 'Ningún dispositivo vinculado.'})];
      const botones = [btn('Diagnosticar', async () => { avisar('Revisando Tailscale…'); const n = await pedirMovil('POST', '/api/movil/diagnostico'); if (n) { avisar('Diagnóstico actualizado.'); pintarMovil(n); } })];
      if (t.backend === 'NeedsLogin') botones.push(btn('Iniciar sesión en Tailscale', () => pedirMovil('POST', '/api/movil/tailscale/login')));
      const v = btn('Vincular dispositivo', vincular, 'pri'); v.disabled = !d.activo || !t.dns;
      caja.replaceChildren(act.el, quita.el, notas.el, h('div', {class: 'cfg-sub'}, h('b', {text: 'Diagnóstico'}), ...diag, pie(...botones)),
        h('div', {class: 'cfg-sub'}, h('b', {text: 'Vincular'}), pie(v), qr), h('div', {class: 'cfg-sub'}, h('b', {text: 'Dispositivos vinculados'}), ...lista));
    };
    pedirMovil('GET', '/api/movil/estado').then(d => {
      pintarMovil(d);
      if (ctx.qr) { ctx.qr = false; [...caja.querySelectorAll('button')].find(b => b.textContent === 'Vincular dispositivo' && !b.disabled)?.click(); } // «Mostrar QR» del chip
    });
    return [caja];
  };

  S.acerca = () => {    const r = C.rutas, fila = (k, v) => h('div', {class: 'cfg-ruta'}, h('b', {text: k}), h('code', {text: v}));
    const archivo = h('input', {type: 'file', accept: 'application/json,.json', hidden: ''});
    archivo.addEventListener('change', async () => {
      const f = archivo.files[0]; if (!f) return;
      let d; try { d = JSON.parse(await f.text()); } catch (e) { avisar('El archivo no es JSON.', true); return; }
      if (!(await confirmar('Importar configuración', 'Se reemplazan lince.toml (queda una copia .bak) y las preferencias por las del archivo.', 'Importar'))) return;
      const rr = await json('POST', '/api/config/acciones/importar', {prefs: d.prefs, lince_toml: d.lince_toml}), t = await leer(rr);
      if (!rr.ok) { avisar(typeof t === 'string' ? t : 'No se pudo importar', true); return; }
      avisoReinicio(); await cargar();
    });
    return [h('p', {}, h('b', {text: 'Lince '}), `v${C.version}`), pie(btn('Asistente de primer uso', () => ctx.asistente())), fila('Orquestador', r.orquestador), fila('Memoria', r.memoria), fila('Log', r.log), fila('lince.toml', r.toml), fila('Preferencias', r.config_json),
      pie(btn('Abrir log', () => json('POST', '/api/config/acciones/abrir', {que: 'log'})), btn('Abrir carpeta del orquestador', () => json('POST', '/api/config/acciones/abrir', {que: 'orquestador'}))),
      h('div', {class: 'cfg-sub'}, h('b', {text: 'Exportar / importar'}), pie(btn('Exportar configuración', async () => {
        const d = await leer(await fetch('/api/config/acciones/exportar')), a = h('a', {href: URL.createObjectURL(new Blob([JSON.stringify(d, null, 2)], {type: 'application/json'})), download: 'lince-config.json'});
        document.body.append(a); a.click(); a.remove();
      }), btn('Importar…', () => archivo.click()), archivo))];
  };

  /* ---------- navegación ---------- */
  async function cargar() { C = await leer(await fetch('/api/config')); }
  const GRUPOS = [['Lince', ['general', 'apariencia', 'atajos', 'rsvp', 'sistema']], ['Equipo', ['modelos', 'agentes', 'director', 'cuentas', 'llaves', 'mcp']],
    ['Proyecto', ['memoria', 'vista_previa']], ['Conexión', ['movil', 'acerca']]];
  const DESC = {general: 'Carpeta de trabajo, arranque e idioma.', modelos: 'Los LLM que Lince sabe usar: comando, formato, costo y color.', agentes: 'Qué modelo ocupa cada puesto del equipo.',
    director: 'Cómo reparte el trabajo el director, sus límites y sus prompts.', cuentas: 'Las cuentas de cada proveedor y cómo se rota entre ellas.', llaves: 'Variables secretas que reciben los agentes.',
    mcp: 'Servidores MCP que ven los agentes de Claude.', memoria: 'Qué recuerda Lince entre sesiones.', vista_previa: 'El servidor de desarrollo que se muestra junto al chat.',
    apariencia: 'Nivel de gráficos, animaciones, mapa y constelación.', atajos: 'Combinaciones de teclas de la ventana.', rsvp: 'Lectura rápida palabra a palabra de cualquier texto.',
    sistema: 'El monitor de CPU, memoria y red.', movil: 'Usar Lince desde el teléfono dentro de tu tailnet.', acerca: 'Versión, archivos y respaldo de la configuración.'};
  /** Agrupa lo suelto en tarjetas: cada «apartado» abre una nueva; las cajas propias y la barra de Guardar quedan fuera. */
  function enTarjetas(items) {
    const out = []; let t = null;
    for (const el of items) {
      if (!(el instanceof Element)) { if (el) (t ??= out[out.push(h('section', {class: 'cfg-tarjeta'})) - 1]).append(el); continue; }
      if (!el.matches('.cfg-sub') && el.querySelector('.cfg-sub')) el.classList.add('cfg-pila');
      if (el.matches('.cfg-acciones, .cfg-sub, .cta-grupo, .cfg-pila') || (!t && el.matches('p.cfg-nota'))) { out.push(el); t = null; continue; }
      if (el.matches('.cfg-apartado') || !t) out.push(t = h('section', {class: 'cfg-tarjeta'}));
      t.append(el);
    }
    return out;
  }
  function pintar() {
    const ir = k => h('button', {type: 'button', class: 'cfg-nav-b', 'aria-current': String(k === seccion), text: SECCIONES.find(s => s[0] === k)[1], onclick: () => { seccion = k; avisar(reinicio ? 'Hay cambios que requieren reiniciar Lince.' : ''); pintar(); }});
    nav.replaceChildren(...GRUPOS.flatMap(([g, ks]) => [h('p', {class: 'cfg-nav-g', text: g}), ...ks.map(ir)]));
    cuerpo.replaceChildren(h('header', {class: 'cfg-cab'}, h('h2', {class: 'cfg-tit', text: SECCIONES.find(s => s[0] === seccion)[1]}), h('p', {text: DESC[seccion] ?? ''})), ...enTarjetas([S[seccion]()].flat()));
    cuerpo.scrollTop = 0;
  }
  try { await cargar(); pintar(); } catch (e) { cuerpo.append(h('p', {class: 'cfg-nota', text: 'No se pudo leer la configuración: ' + e.message})); }
  return {cerrar, ir: s => { seccion = s; pintar(); }};
}
