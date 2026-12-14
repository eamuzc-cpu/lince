// Pestañas de documento al lado de la del proyecto: editor de código (Monaco, el de VS Code) y páginas web a pantalla completa.
// Con comparación lado a lado, pedidos a la IA, formato, autoría, búsqueda y terminal (ide.js).
// Monaco se carga recién la primera vez que se abre un archivo (son ~15 MB que viven en /vendor/monaco).
import {abrirPaleta, abrirTerminal as consola, activarEmmet, calce, formatear, revisarPython, seFormatea} from '/ide.js';
import {md} from '/md.js';

export function crearEditor({h, sesionActiva, avisoFlotante, iconoModulo, comboDe, atajos, abrirProyecto}) {
  const docs = [];
  let actual = null, monacoP = null, ed = null, edDif = null, deco = null;
  let enLinea = false, autoria = localStorage.getItem('lince.autoria') === 'true';
  const tira = document.getElementById('tabs-doc');
  const capa = h('section', {id: 'docs', 'aria-label': 'Documentos', hidden: ''});
  const barra = h('div', {class: 'doc-barra'});
  const lienzo = h('div', {class: 'doc-lienzo'});
  const zonaEd = h('div', {class: 'doc-ed', hidden: ''});
  const zonaDif = h('div', {class: 'doc-ed', hidden: ''}), zonaMd = h('div', {class: 'doc-md', hidden: ''}), ia = h('form', {class: 'doc-ia', hidden: ''});
  capa.append(barra, ia, lienzo); lienzo.append(zonaEd, zonaDif, zonaMd); document.body.append(capa);

  const api = (sid, p) => `/api/sesiones/${sid}${p}`;
  // Temas del editor (Configuración › Apariencia › Editor de código). Grafito es el de por defecto.
  const sintaxis = c => [
    {token: 'comment', foreground: c.com, fontStyle: 'italic'}, {token: 'keyword', foreground: c.key}, {token: 'string', foreground: c.str},
    {token: 'number', foreground: c.num}, {token: 'type', foreground: c.typ}, {token: 'tag', foreground: c.key}, {token: 'attribute.name', foreground: c.typ},
    {token: 'attribute.value', foreground: c.str}, {token: 'delimiter', foreground: c.del}, {token: 'regexp', foreground: c.num}];
  const oscuro = (fondo, linea, gutter) => ({'editor.background': fondo, 'editorGutter.background': fondo, 'minimap.background': fondo,
    'editor.lineHighlightBackground': linea, 'editor.lineHighlightBorder': '#00000000', 'editorLineNumber.foreground': gutter, 'editorLineNumber.activeForeground': '#E59A38',
    'editorCursor.foreground': '#E59A38', 'editor.selectionBackground': '#E59A3840', 'editor.inactiveSelectionBackground': '#E59A3822',
    'editor.findMatchHighlightBackground': '#E59A3833', 'editorIndentGuide.background1': '#ffffff10', 'editorIndentGuide.activeBackground1': '#ffffff2a',
    'editorWidget.background': linea, 'editorWidget.border': '#ffffff14', 'editorSuggestWidget.background': linea, 'editorSuggestWidget.selectedBackground': '#E59A3830',
    'scrollbarSlider.background': '#ffffff14', 'scrollbarSlider.hoverBackground': '#ffffff22', 'editorBracketMatch.border': '#E59A3888'});
  const TEMAS = {
    grafito: {base: 'vs-dark', inherit: true, colors: oscuro('#1E2225', '#262B2F', '#5C676B'),
      rules: sintaxis({com: '6F7C81', key: 'E8A35A', str: 'A6C98B', num: 'D49A6A', typ: '86C4CC', del: 'A7B0B3'})},
    obsidiana: {base: 'vs-dark', inherit: true, colors: oscuro('#0B0D0E', '#14181A', '#4A5558'),
      rules: sintaxis({com: '5F6B70', key: 'E59A38', str: '9CC48A', num: 'D19A66', typ: '7FC1C9', del: '9AA4A7'})},
    claro: {base: 'vs', inherit: true, colors: {'editor.background': '#F6F5F2', 'editorGutter.background': '#F6F5F2', 'minimap.background': '#F6F5F2',
      'editor.lineHighlightBackground': '#EDEBE6', 'editorLineNumber.activeForeground': '#B4691C', 'editorCursor.foreground': '#B4691C', 'editor.selectionBackground': '#E59A3844'},
      rules: sintaxis({com: '8A9396', key: 'B4691C', str: '4F7A3A', num: '9A5B2E', typ: '2D7A86', del: '5A6366'})},
    contraste: {base: 'hc-black', inherit: true, colors: {'editorCursor.foreground': '#FFB347', 'editorLineNumber.activeForeground': '#FFB347'}, rules: []},
  };
  const temaActual = () => TEMAS[document.documentElement.dataset.temaEditor] ? document.documentElement.dataset.temaEditor : 'grafito';
  const aplicarTema = () => { capa.dataset.tema = temaActual(); if (window.monaco && ed) window.monaco.editor.setTheme(temaActual()); };
  new MutationObserver(aplicarTema).observe(document.documentElement, {attributes: true, attributeFilter: ['data-tema-editor']});
  const nombreDe = ruta => ruta.split(/[\\/]/).pop();
  const esHtml = ruta => /\.html?$/i.test(ruta), esMd = ruta => /\.(md|mdx|markdown)$/i.test(ruta);
  const absoluta = (o, ruta) => (/^([A-Za-z]:)?[\\/]/.test(ruta) ? ruta : o.carpeta.replace(/[\\/]+$/, '') + '\\' + ruta.replace(/^\.[\\/]/, '')).replace(/\//g, '\\');
  const relativa = (o, ruta) => { const a = absoluta(o, ruta), b = o.carpeta.replace(/[\\/]+$/, '') + '\\'; return (a.toLowerCase().startsWith(b.toLowerCase()) ? a.slice(b.length) : a).replace(/\\/g, '/'); };

  function cargarMonaco() {
    monacoP ??= new Promise((ok, mal) => {
      const s = document.createElement('script'); s.src = '/vendor/monaco/vs/loader.js';
      s.onerror = () => mal(new Error('no se pudo cargar el editor'));
      s.onload = () => {
        window.require.config({paths: {vs: '/vendor/monaco/vs'}});
        window.require(['vs/editor/editor.main'], () => {
          const m = window.monaco;
          for (const [id, t] of Object.entries(TEMAS)) m.editor.defineTheme(id, t);
          ed = m.editor.create(zonaEd, {theme: temaActual(), automaticLayout: true, fontFamily: 'JetBrains Mono, Consolas, monospace', fontSize: 13.5,
            minimap: {enabled: true}, smoothScrolling: true, renderWhitespace: 'selection', tabSize: 2, wordWrap: 'off', model: null});
          ed.addCommand(m.KeyMod.CtrlCmd | m.KeyCode.KeyS, () => actual && guardar(actual));
          ed.addAction({id: 'lince.ia', label: 'Pedir a la IA sobre esto', contextMenuGroupId: '0_lince', run: () => pedirIA()});
          ed.addAction({id: 'lince.formato', label: 'Ordenar el código', contextMenuGroupId: '0_lince', run: () => ordenar(actual)});
          ed.addAction({id: 'lince.cambios', label: 'Comparar con el último commit', contextMenuGroupId: '0_lince', run: () => actual && abrirDiff({ruta: actual.ruta})});
          ed.onDidChangeCursorPosition(pintarAutoria);
          activarEmmet(m);
          ok(m);
        }, mal);
      };
      document.head.append(s);
    });
    return monacoP;
  }

  async function pedirTexto(direccion) {
    const r = await fetch(direccion);
    if (!r.ok) throw Object.assign(new Error((await r.text()) || `no se pudo abrir (${r.status})`), {estado: r.status});
    return r.text();
  }
  const leer = d => pedirTexto(d.fuera ? '/api/ide/externo?ruta=' + encodeURIComponent(d.ruta) : api(d.sid, '/archivo?ruta=' + encodeURIComponent(d.ruta)));

  /** Abre (o enfoca) un archivo de la sesión activa en el editor; con `linea`, la muestra centrada. */
  async function abrirArchivo(ruta, linea = 0, col = 1) {
    if (await abrirSinLinea(ruta) && linea > 0) { ed.revealLineInCenter(linea); ed.setPosition({lineNumber: linea, column: col}); ed.focus(); }
  }
  const abierto = (sid, ruta) => docs.find(d => d.tipo === 'codigo' && d.sid === sid && d.ruta.toLowerCase() === ruta.toLowerCase());
  async function abrirSinLinea(pedida) {
    const o = sesionActiva(); if (!o) return false;
    let ruta = absoluta(o, pedida), fuera = false; // «./app.py» del chat y «C:\…\app.py» del árbol son la misma pestaña
    let ya = abierto(o.id, ruta), texto;
    try {
      if (!ya) try { texto = await leer({sid: o.id, ruta}); } catch (e) {
        if (e.estado !== 403) throw e;
        const c = await localizar(o, pedida); if (!c) return false; // no está ahí: se busca por el nombre
        ({ruta, fuera} = c); ya = abierto(o.id, ruta);
        if (!ya) texto = await leer({sid: o.id, ruta, fuera});
      }
      if (ya) { mostrar(ya); return true; }
      const m = await cargarMonaco();
      const d = {id: crypto.randomUUID(), tipo: 'codigo', sid: o.id, carpeta: o.carpeta, ruta, fuera, nombre: nombreDe(ruta), disco: texto, sucio: false, vista: null, previa: false};
      const uri = m.Uri.file(ruta);
      d.modelo = m.editor.createModel(texto, undefined, m.editor.getModel(uri) ? uri.with({query: d.id}) : uri); // el mismo archivo desde otra sesión
      d.modelo.onDidChangeContent(() => {
        const s = d.modelo.getValue() !== d.disco; if (s !== d.sucio) { d.sucio = s; pintarTira(); pintarBarra(); pintarAutoria(); }
        if (d === actual && d.previa) pintarMd();
      });
      if (d.modelo.getLanguageId() === 'python') revisarPython(m, d.modelo);
      docs.push(d); mostrar(d); return true;
    } catch (e) { avisoFlotante(e.message, true); return false; }
  }
  /** Los agentes a veces escriben solo el nombre, o una ruta desde otra carpeta: se busca y, si hay varios, se elige. */
  async function localizar(o, ruta) {
    const {dentro, fuera} = JSON.parse(await pedirTexto(api(o.id, '/ide/localizar?ruta=' + encodeURIComponent(ruta))));
    const todos = [...dentro.map(r => ({ruta: absoluta(o, r), fuera: false})), ...fuera.map(r => ({ruta: r, fuera: true}))];
    if (!todos.length) { avisoFlotante(`No encontré «${ruta}»: puede que el agente aún no lo haya creado o que lo haya borrado.`, true); return null; }
    if (todos.length === 1) return todos[0];
    return new Promise(res => {
      const p = abrirPaleta(h, {etiqueta: `Hay ${todos.length} archivos con ese nombre`, marcador: `¿Cuál «${nombreDe(ruta)}»?`, elegir: f => res(f.c),
        buscar: async q => ({filas: todos.filter(c => calce(c.ruta.replace(/\\/g, '/'), q) >= 0).map(c => ({titulo: nombreDe(c.ruta), detalle: c.ruta, c}))})});
      const cerrar = p.cerrar; p.cerrar = () => { cerrar(); setTimeout(() => res(null)); };
    });
  }

  /** Abre una página web (o un HTML, imagen o video de la sesión, servido aparte de Lince) a pantalla completa. */
  async function abrirWeb(destino, titulo) {
    const o = sesionActiva();
    let src = destino, nombre = titulo;
    if (!/^https?:\/\//i.test(destino)) { // ruta de archivo: la sirve la vista previa, en otro origen que Lince
      if (!o) return;
      try { src = JSON.parse(await pedirTexto(api(o.id, '/vista?ruta=' + encodeURIComponent(destino)))).url; } catch (e) { avisoFlotante(e.message, true); return; }
      nombre ??= nombreDe(destino);
      const ya = docs.find(d => d.tipo === 'web' && d.sid === o.id && d.ruta === destino);
      if (ya) { ya.frame.src = src; mostrar(ya); return; }
    }
    const pagina = x => x.split('#')[0], abierta = docs.find(d => d.tipo === 'web' && !d.ruta && pagina(d.src) === pagina(src));
    if (abierta) { if (src.includes('#')) abierta.frame.src = abierta.src = src; mostrar(abierta); return; } // la misma página en otra sección: va a ella sin recargar
    nombre ??= (() => { try { return new URL(src).host; } catch { return src; } })();
    const d = {id: crypto.randomUUID(), tipo: 'web', sid: o?.id, ruta: /^https?:/i.test(destino) ? null : destino, src, nombre};
    d.frame = h('iframe', {class: 'doc-web', src, title: nombre, sandbox: 'allow-scripts allow-same-origin allow-forms allow-popups allow-modals allow-downloads'});
    d.frame.hidden = true; lienzo.append(d.frame);
    docs.push(d); mostrar(d);
  }

  /* ---------- comparar: antes y después lado a lado ---------- */
  /** Sin `ck`: el último commit contra lo que hay ahora. Con `ck`: lo que cambió la orden de ese checkpoint. */
  async function abrirDiff({ruta, ck = null}) {
    const o = sesionActiva(); if (!o) return;
    ruta = absoluta(o, ruta);
    const ya = docs.find(d => d.tipo === 'diff' && d.sid === o.id && d.ck === ck && d.ruta.toLowerCase() === ruta.toLowerCase());
    if (ya) cerrar(ya); // pudo cambiar desde entonces: se lee de nuevo
    const version = q => pedirTexto(api(o.id, `/ide/version?ruta=${encodeURIComponent(ruta)}${q}`));
    try {
      const abiertoAca = abierto(o.id, ruta);
      const [a, b] = await Promise.all(ck ? [version(`&ck=${ck}`), version(`&ck=${ck}&despues=true`)]
        : [version(''), abiertoAca ? abiertoAca.modelo.getValue() : leer({sid: o.id, ruta}).catch(e => { if (e.estado === 403) return ''; throw e; })]); // 403: ya no existe
      const m = await cargarMonaco();
      if (!edDif) {
        edDif = m.editor.createDiffEditor(zonaDif, {theme: temaActual(), automaticLayout: true, readOnly: true, originalEditable: false, fontFamily: 'JetBrains Mono, Consolas, monospace', fontSize: 13.5,
          renderSideBySide: !enLinea, hideUnchangedRegions: {enabled: true}, smoothScrolling: true, renderOverviewRuler: true});
        edDif.onDidUpdateDiff(() => pintarBarra());
      }
      const uri = lado => m.Uri.from({scheme: 'comparar', path: '/' + relativa(o, ruta), query: `${lado}-${crypto.randomUUID()}`}); // la extensión da el lenguaje
      const d = {id: crypto.randomUUID(), tipo: 'diff', sid: o.id, ruta, ck, nombre: nombreDe(ruta) + ' ±', igual: a.replace(/\r\n/g, '\n') === b.replace(/\r\n/g, '\n')};
      d.modelos = {original: m.editor.createModel(a, undefined, uri('antes')), modified: m.editor.createModel(b, undefined, uri('despues'))};
      docs.push(d); mostrar(d);
    } catch (e) { avisoFlotante(e.message, true); }
  }

  /* ---------- pedir cambios a la IA sobre lo seleccionado ---------- */
  function pedirIA() {
    const d = actual; if (d?.tipo !== 'codigo' || d.fuera) return;
    const s = ed.getSelection(), hay = !s.isEmpty();
    const [l1, l2] = hay ? [s.startLineNumber, s.endColumn === 1 && s.endLineNumber > s.startLineNumber ? s.endLineNumber - 1 : s.endLineNumber] : [0, 0];
    const donde = hay ? (l1 === l2 ? `la línea ${l1}` : `las líneas ${l1}–${l2}`) : 'todo el archivo';
    const campo = h('input', {type: 'text', 'aria-label': 'Qué quieres que haga la IA', placeholder: 'Ej.: corrige el error, simplifica esto, explícame qué hace…', autocomplete: 'off'});
    const salir = () => { ia.hidden = true; ed.focus(); };
    ia.replaceChildren(h('span', {class: 'doc-ia-donde', text: `Pedir a la IA sobre ${donde}`}), campo, h('button', {type: 'submit', class: 'btn peq pri', text: 'Enviar'}), h('button', {type: 'button', class: 'btn peq', text: 'Cancelar', onclick: salir}));
    ia.onkeydown = ev => { ev.stopPropagation(); if (ev.key === 'Escape') { ev.preventDefault(); salir(); } };
    ia.onsubmit = async ev => {
      ev.preventDefault();
      const que = campo.value.trim(); if (!que) return;
      if (d.sucio && !(await guardar(d))) return; // el agente lee del disco: tiene que ver lo mismo que tú
      const trozo = hay ? d.modelo.getValueInRange({startLineNumber: l1, startColumn: 1, endLineNumber: l2, endColumn: d.modelo.getLineMaxColumn(l2)}) : '';
      const cerca = '`'.repeat(Math.max(3, ...[...trozo.matchAll(/`+/g)].map(x => x[0].length + 1))); // el código puede traer sus propios ```
      const texto = `${que}\n\nArchivo \`${relativa({carpeta: d.carpeta}, d.ruta)}\`, ${donde}.` + (trozo && trozo.length < 6000 ? `\n\n${cerca}${d.modelo.getLanguageId()}\n${trozo}\n${cerca}` : '');
      try {
        const r = await fetch(api(d.sid, '/mensaje'), {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({texto, modo: 'encolar'})});
        if (!r.ok) { avisoFlotante(`No se pudo enviar (${r.status}).`, true); return; }
        salir(); avisoFlotante('Enviado al chat. Cuando el agente edite el archivo, lo verás cambiar aquí.');
      } catch { avisoFlotante('Sin conexión con Lince', true); }
    };
    ia.hidden = false; campo.focus();
  }

  /* ---------- ordenar el código ---------- */
  async function ordenar(d) {
    if (d?.tipo !== 'codigo' || d.fuera) return;
    if (!seFormatea(d.modelo.getLanguageId())) { ed.getAction('editor.action.formatDocument')?.run(); return; }
    let reglas = {};
    for (const n of ['.prettierrc', '.prettierrc.json']) try { reglas = JSON.parse(await leer({sid: d.sid, ruta: absoluta({carpeta: d.carpeta}, n)})); break; } catch { /* sin reglas propias (o en YAML): las de Prettier */ }
    try {
      const version = d.modelo.getVersionId(), nuevo = await formatear(d.modelo, reglas);
      if (d.modelo.isDisposed() || d.modelo.getVersionId() !== version) return; // seguiste escribiendo: no se pisa
      if (nuevo.replace(/\r\n/g, '\n') === d.modelo.getValue().replace(/\r\n/g, '\n')) { avisoFlotante('Ya estaba ordenado'); return; }
      const v = actual === d ? ed.saveViewState() : null;
      d.modelo.pushStackElement(); d.modelo.pushEditOperations([], [{range: d.modelo.getFullModelRange(), text: nuevo}], () => null); d.modelo.pushStackElement(); // Ctrl+Z lo deshace de una vez
      if (v && actual === d) ed.restoreViewState(v);
    } catch (e) { avisoFlotante('No se pudo ordenar: ' + String(e.message ?? e).split('\n')[0], true); }
  }

  /* ---------- autoría: quién cambió la línea del cursor ---------- */
  const hace = ts => { const s = Date.now() / 1000 - ts, f = new Intl.RelativeTimeFormat('es', {numeric: 'auto'}); for (const [u, n] of [['year', 31536e3], ['month', 2592e3], ['day', 86400], ['hour', 3600], ['minute', 60]]) if (s >= n) return f.format(-Math.floor(s / n), u); return 'recién'; };
  async function pintarAutoria() {
    const d = actual; deco?.clear();
    if (!autoria || d?.tipo !== 'codigo' || d.fuera || d.sucio) return; // con cambios sin guardar las líneas no calzan
    if (!d.culpa) { d.culpa = pedirTexto(api(d.sid, '/ide/culpa?ruta=' + encodeURIComponent(d.ruta))).then(JSON.parse, e => ({error: e.message})); }
    const c = await d.culpa; if (actual !== d || d.sucio || !autoria) return;
    const n = ed.getPosition()?.lineNumber ?? 1, id = c.lineas?.[n - 1], x = c.commits?.[id];
    const texto = c.error ?? (!x ? '' : /^0+$/.test(id) ? 'Sin commit todavía' : `${x.author}, ${hace(x.ts)} · ${x.summary} · ${id}`);
    if (!texto) return;
    deco ??= ed.createDecorationsCollection(); const col = d.modelo.getLineMaxColumn(n);
    deco.set([{range: {startLineNumber: n, startColumn: col, endLineNumber: n, endColumn: col}, options: {showIfCollapsed: true, after: {content: '    ' + texto, inlineClassName: 'ed-autoria'}}}]);
  }

  /* ---------- vista previa de Markdown, al lado ---------- */
  const pintarMd = () => { const y = zonaMd.scrollTop; zonaMd.replaceChildren(md(actual.modelo.getValue())); zonaMd.scrollTop = y; };

  /* ---------- abrir rápido, buscar en el proyecto y terminal ---------- */
  async function abrirRapido() {
    const o = sesionActiva(); if (!o) return;
    const lista = pedirTexto(api(o.id, '/ide/archivos')).then(t => JSON.parse(t).archivos);
    abrirPaleta(h, {etiqueta: 'Abrir archivo', marcador: 'Nombre del archivo… (agrega :42 para ir a la línea)', elegir: f => abrirArchivo(f.detalle, f.linea),
      buscar: async q => {
        const [, n, l] = q.trim().match(/^(.*?)(?::(\d+))?$/), todos = await lista;
        const recientes = docs.filter(d => d.tipo === 'codigo' && d.sid === o.id && !d.fuera).map(d => relativa(o, d.ruta)).reverse();
        const orden = n ? todos.map(r => [calce(r, n), r]).filter(x => x[0] >= 0).sort((a, b) => a[0] - b[0]).map(x => x[1]) : [...new Set([...recientes, ...todos])];
        return {filas: orden.slice(0, 60).map(r => ({titulo: nombreDe(r), detalle: r, marca: n, linea: Number(l) || 0})), nota: orden.length ? `${orden.length} archivo${orden.length === 1 ? '' : 's'}` : 'Ningún archivo con ese nombre'};
      }});
  }
  function buscarProyecto() {
    const o = sesionActiva(); if (!o) return;
    const s = actual?.tipo === 'codigo' && ed ? actual.modelo.getValueInRange(ed.getSelection()) : '';
    const mayus = h('button', {type: 'button', class: 'btn peq', 'aria-pressed': 'false', title: 'Distinguir mayúsculas', 'aria-label': 'Distinguir mayúsculas', text: 'Aa'});
    const p = abrirPaleta(h, {etiqueta: 'Buscar en el proyecto', marcador: 'Texto a buscar en todos los archivos…', inicial: /\n/.test(s) ? '' : s, espera: 250, botones: [mayus], elegir: f => abrirArchivo(f.ruta, f.linea, f.col),
      buscar: async q => {
        if (q.trim().length < 2) return {filas: [], nota: 'Escribe al menos 2 letras'};
        const {hallazgos, cortado} = JSON.parse(await pedirTexto(api(o.id, `/ide/buscar?q=${encodeURIComponent(q)}&mayus=${mayus.getAttribute('aria-pressed')}`)));
        return {filas: hallazgos.map(x => ({titulo: x.texto.trim(), detalle: `${x.ruta}:${x.linea}`, marca: q, ruta: x.ruta, linea: x.linea, col: x.col})),
          nota: cortado ? `Muestro los primeros ${hallazgos.length}: afina la búsqueda` : hallazgos.length ? `${hallazgos.length} línea${hallazgos.length === 1 ? '' : 's'}` : 'Sin resultados'};
      }});
    mayus.addEventListener('click', () => { mayus.setAttribute('aria-pressed', String(mayus.getAttribute('aria-pressed') !== 'true')); p.correr(); p.querySelector('input').focus(); });
  }
  async function abrirTerminal() {
    const o = sesionActiva(); if (!o) return;
    const d = {id: crypto.randomUUID(), tipo: 'terminal', sid: o.id, ruta: o.carpeta, nombre: 'Terminal', el: h('div', {class: 'doc-term'})};
    lienzo.append(d.el); docs.push(d); mostrar(d);
    try {
      const t = await consola(d.el, o.id, {libre: ev => !!accionDe(ev), alSalir: () => cerrar(d)});
      if (!docs.includes(d)) { t.cerrar(); return; } // la cerraste mientras cargaba
      d.term = t; if (actual === d) t.enfocar();
    } catch (e) { cerrar(d); avisoFlotante('No se pudo abrir la terminal: ' + e.message, true); }
  }

  /** Devuelve si quedó guardado. */
  async function guardar(d) {
    if (d.tipo !== 'codigo' || d.fuera) return false;
    const contenido = d.modelo.getValue();
    try {
      const r = await fetch(api(d.sid, '/archivos'), {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({accion: 'guardar', ruta: d.ruta, contenido})});
      if (!r.ok) { avisoFlotante(await r.text(), true); return false; }
      d.disco = contenido; d.sucio = d.modelo.getValue() !== contenido; d.culpa = null; pintarTira(); pintarBarra(); pintarAutoria(); avisoFlotante(`«${d.nombre}» guardado`); return true;
    } catch { avisoFlotante('Sin conexión con Lince', true); return false; }
  }

  function mostrar(d) {
    if (actual?.tipo === 'codigo' && ed) actual.vista = ed.saveViewState();
    actual = d; ia.hidden = true;
    capa.hidden = !d; document.body.classList.toggle('ver-doc', !!d);
    for (const x of docs) { if (x.frame) x.frame.hidden = x !== d; if (x.el) x.el.hidden = x !== d; }
    zonaEd.hidden = d?.tipo !== 'codigo'; zonaDif.hidden = d?.tipo !== 'diff';
    zonaMd.hidden = !(d?.tipo === 'codigo' && d.previa); lienzo.classList.toggle('con-previa', !zonaMd.hidden);
    if (d?.tipo === 'codigo' && ed) { ed.setModel(d.modelo); ed.updateOptions({readOnly: !!d.fuera}); if (d.vista) ed.restoreViewState(d.vista); if (d.previa) pintarMd(); ed.focus(); pintarAutoria(); }
    if (d?.tipo === 'diff') { edDif.setModel(d.modelos); edDif.getModifiedEditor().focus(); }
    if (d?.tipo === 'terminal') d.term?.enfocar();
    pintarTira(); pintarBarra();
  }

  function cerrar(d) {
    if (!docs.includes(d) || (d.sucio && !confirmarDescarte(d))) return;
    const i = docs.indexOf(d); docs.splice(i, 1);
    d.frame?.remove(); d.term?.cerrar(); d.el?.remove();
    if (actual === d) { actual = null; mostrar(docs[i] ?? docs[i - 1] ?? null); }
    if (d.modelo) { if (ed?.getModel() === d.modelo) ed.setModel(null); d.modelo.dispose(); }
    if (d.modelos) { if (edDif.getModel()?.original === d.modelos.original) edDif.setModel(null); d.modelos.original.dispose(); d.modelos.modified.dispose(); }
    pintarTira();
  }
  // shortcut: confirm() nativo para no perder cambios; si molesta, pasar a un modal de Lince.
  const confirmarDescarte = d => window.confirm(`«${d.nombre}» tiene cambios sin guardar. ¿Cerrar igual?`);

  const ICONO = {web: 'prev', codigo: 'arch', diff: 'camb', terminal: 'term'};
  function pintarTira() {
    tira.replaceChildren(...docs.map(d => {
      const t = h('div', {class: 'tab doc', role: 'tab', tabindex: '0', 'aria-selected': String(d === actual), title: d.ruta ?? d.src},
        iconoModulo(ICONO[d.tipo]), h('span', {class: 'nom', text: d.nombre}),
        d.sucio ? h('i', {class: 'doc-sucio', 'aria-label': 'sin guardar'}) : '',
        h('button', {type: 'button', class: 'x', 'aria-label': `Cerrar ${d.nombre}`, text: '×', onclick: ev => { ev.stopPropagation(); cerrar(d); }}));
      t.addEventListener('click', () => mostrar(d));
      t.addEventListener('keydown', ev => { if (ev.target === t && (ev.key === 'Enter' || ev.key === ' ')) { ev.preventDefault(); mostrar(d); } });
      t.addEventListener('auxclick', ev => { if (ev.button === 1) cerrar(d); });
      return t;
    }));
    tira.querySelector('[aria-selected=true]')?.scrollIntoView({block: 'nearest', inline: 'nearest'});
  }

  function pintarBarra() {
    const d = actual; if (!d) { barra.replaceChildren(); return; }
    const btn = (texto, f, cls = '', mas = {}) => h('button', {type: 'button', class: `btn peq ${cls}`, text: texto, onclick: f, ...mas});
    const ruta = h('span', {class: 'doc-ruta', title: d.ruta ?? '', text: '\u200E' + d.ruta});
    if (d.tipo === 'codigo') {
      barra.replaceChildren(ruta, h('span', {class: 'doc-leng', text: d.modelo.getLanguageId()}),
        d.disco_cambio ? h('span', {class: 'doc-aviso'}, 'Cambió en el disco. ', btn('Recargar', () => recargar(d, true)), btn('Mantener el mío', () => { d.disco_cambio = false; d.disco = d.disco_nuevo; d.sucio = d.modelo.getValue() !== d.disco; pintarBarra(); pintarTira(); })) : '',
        esMd(d.ruta) ? btn('Vista previa', () => { d.previa = !d.previa; mostrar(d); }, '', {'aria-pressed': String(d.previa)}) : '',
        ...(d.fuera ? [h('span', {class: 'doc-aviso', text: 'Fuera de este proyecto: solo lectura'}), btn('Abrir su carpeta para editar', async () => {
          const r = d.ruta; try { await abrirProyecto(r.replace(/[\\/][^\\/]+$/, '')); await abrirArchivo(r); } catch (e) { avisoFlotante(e.message, true); } }, 'pri')]
        : [esHtml(d.ruta) ? btn('Ver página', () => abrirWeb(d.ruta)) : '',
          btn('Pedir a la IA', pedirIA, '', {title: `Selecciona código y pide un cambio (${atajos().ia ?? 'sin atajo'})`}),
          btn('Cambios', () => abrirDiff({ruta: d.ruta}), '', {title: 'Comparar con el último commit'}),
          btn('Ordenar', () => ordenar(d), '', {title: `Dar formato al código (${atajos().ordenar ?? 'sin atajo'})`}),
          btn('Autoría', () => { autoria = !autoria; localStorage.setItem('lince.autoria', String(autoria)); pintarBarra(); pintarAutoria(); }, '', {'aria-pressed': String(autoria), title: 'Quién cambió la línea del cursor, cuándo y en qué commit'}),
          btn('Guardar (Ctrl+S)', () => guardar(d), d.sucio ? 'pri' : '')]));
    } else if (d.tipo === 'diff') {
      const n = edDif?.getModel()?.original === d.modelos.original ? edDif.getLineChanges()?.length : null;
      barra.replaceChildren(ruta, h('span', {class: 'doc-leng', text: d.ck ? `antes y después de la orden ${d.ck}` : 'último commit y ahora'}),
        h('span', {class: 'doc-aviso', role: 'status', text: d.igual ? 'Sin diferencias' : n ? `${n} cambio${n === 1 ? '' : 's'}` : ''}),
        btn('↑', () => edDif.goToDiff('previous'), '', {'aria-label': 'Cambio anterior', title: 'Cambio anterior'}), btn('↓', () => edDif.goToDiff('next'), '', {'aria-label': 'Cambio siguiente', title: 'Cambio siguiente'}),
        btn(enLinea ? 'Lado a lado' : 'En una columna', () => { enLinea = !enLinea; edDif.updateOptions({renderSideBySide: !enLinea}); pintarBarra(); }), btn('Editar código', () => abrirArchivo(d.ruta)));
    } else if (d.tipo === 'terminal') {
      barra.replaceChildren(ruta, h('span', {class: 'doc-leng', text: 'PowerShell'}), btn('Otra terminal', abrirTerminal));
    } else {
      const campo = h('input', {type: 'url', class: 'doc-url', value: d.src, spellcheck: 'false', 'aria-label': 'Dirección'});
      campo.addEventListener('keydown', ev => { if (ev.key === 'Enter') { let v = campo.value.trim(); if (!/^https?:\/\//i.test(v)) v = 'https://' + v; d.src = v; d.frame.src = v; } });
      barra.replaceChildren(campo, btn('Recargar', () => { d.frame.src = d.src; }), d.ruta && esHtml(d.ruta) ? btn('Editar código', () => abrirArchivo(d.ruta)) : '');
    }
  }

  /** En vivo: si un agente cambia el archivo abierto, el editor lo trae (sin pisar lo que tú tengas sin guardar). */
  async function recargar(d, forzar = false) {
    let t; try { t = await leer(d); } catch { return; }
    if (d.modelo.isDisposed() || (t === d.disco && !forzar)) return;
    if (d.sucio && !forzar) { if (d.disco_nuevo !== t || !d.disco_cambio) { d.disco_cambio = true; d.disco_nuevo = t; pintarBarra(); } return; }
    const v = ed?.getModel() === d.modelo ? ed.saveViewState() : null;
    d.disco = t; d.modelo.setValue(t); d.sucio = false; d.disco_cambio = false; d.culpa = null;
    if (v) ed.restoreViewState(v);
    pintarTira(); pintarBarra(); pintarAutoria();
  }
  setInterval(() => { if (actual?.tipo === 'codigo' && !document.hidden) recargar(actual); }, 2000);

  /* ---------- atajos: se cambian en Configuración › Atajos. Ctrl+` también abre la terminal si no lo usas para otra cosa. ---------- */
  const ACCIONES = {rapido: abrirRapido, buscar: buscarProyecto, terminal: abrirTerminal}, EN_CODIGO = {ia: pedirIA, ordenar: () => ordenar(actual)};
  const accionDe = ev => {
    const c = comboDe(ev), id = Object.entries(atajos()).find(([, v]) => v === c)?.[0] ?? (c === 'Ctrl+`' ? 'terminal' : '');
    return ACCIONES[id] ?? (zonaEd.contains(document.activeElement) ? EN_CODIGO[id] : null);
  };
  addEventListener('keydown', ev => {
    const f = accionDe(ev); if (!f || document.querySelector('.velo')) return;
    ev.preventDefault(); ev.stopImmediatePropagation(); f();
  }, true);

  addEventListener('beforeunload', ev => { if (docs.some(d => d.sucio)) ev.preventDefault(); });
  // Volver a la pestaña del proyecto oculta los documentos (siguen abiertos arriba).
  document.getElementById('tabs').addEventListener('click', () => { if (actual) mostrar(null); }, true);

  aplicarTema();
  return {abrirArchivo, abrirWeb, abrirDiff, abrirRapido, buscarProyecto, abrirTerminal, docs};
}