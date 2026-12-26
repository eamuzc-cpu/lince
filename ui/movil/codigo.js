// El código de la sesión en el teléfono: carpetas, búsqueda por nombre y por texto, y editor (CodeMirror 6) a pantalla completa.
// Guardar exige la versión que se abrió: si el archivo cambió en el PC se enseña la diferencia y no se pisa nada. Lo que
// escribes se copia a cada rato en el teléfono (borrador), así que cerrar la app o quedarse sin red no pierde texto.

export const nombreDe = r => r.split('/').pop();
/** Lo que se mira en el visor (página, imagen o video) en vez de abrirse en el editor. */
export const VISIBLE = /\.(html?|xhtml|svg|png|jpe?g|gif|webp|avif|mp4|webm)$/i;
const extension = r => nombreDe(r).toLowerCase().split('.').slice(1).pop() ?? '';
const LENGUAJES = {js: 'js', mjs: 'js', cjs: 'js', jsx: 'jsx', ts: 'ts', tsx: 'tsx', py: 'py', rs: 'rs', html: 'html', htm: 'html', vue: 'html', svelte: 'html', css: 'css', scss: 'css', json: 'json', webmanifest: 'json', md: 'md', mdx: 'md', markdown: 'md'};
export const lenguajeDe = r => LENGUAJES[extension(r)] ?? '';

/** Lo que hay directamente en `dir` ('' es la raíz): carpetas primero. `archivos` viene ordenado y con rutas relativas. */
export function rama(archivos, dir) {
  const pre = dir ? dir + '/' : '', carpetas = new Set(), sueltos = [];
  for (const r of archivos) {
    if (!r.startsWith(pre)) continue;
    const resto = r.slice(pre.length), i = resto.indexOf('/');
    if (i < 0) sueltos.push(r); else carpetas.add(resto.slice(0, i));
  }
  const orden = (a, b) => a.localeCompare(b, 'es', {sensitivity: 'base'});
  return {carpetas: [...carpetas].sort(orden), archivos: sueltos.sort(orden)};
}

/** Por nombre: primero lo que empieza así, después lo que lo contiene, y al final lo que calza en la ruta. Con espacios, todas las palabras. */
export function porNombre(archivos, q, tope = 60) {
  const partes = q.toLowerCase().split(/\s+/).filter(Boolean); if (!partes.length) return [];
  return archivos.flatMap(r => {
    const t = r.toLowerCase(), n = nombreDe(t);
    return partes.every(p => t.includes(p)) ? [[n.startsWith(partes[0]) ? 0 : n.includes(partes[0]) ? 1 : 2, r.length, r]] : [];
  }).sort((a, b) => a[0] - b[0] || a[1] - b[1]).slice(0, tope).map(x => x[2]);
}

/** El sangrado que ya usa el archivo. */
export function sangrado(texto) {
  const m = texto.match(/^(\t| {2,8})(?=\S)/m);
  return !m ? '  ' : m[1] === '\t' ? '\t' : m[1].length >= 8 ? '    ' : m[1].length % 4 === 0 ? '    ' : '  ';
}

/** El pedido que se manda al Director, igual que el del editor del PC. */
export function pedido(que, {ruta, desde, hasta, trozo, lenguaje}) {
  const donde = !desde ? 'todo el archivo' : desde === hasta ? `la línea ${desde}` : `las líneas ${desde}–${hasta}`;
  const cerca = '`'.repeat(Math.max(3, ...[...trozo.matchAll(/`+/g)].map(x => x[0].length + 1)));
  return `${que}\n\nArchivo \`${ruta}\`, ${donde}.` + (trozo && trozo.length < 6000 ? `\n\n${cerca}${lenguaje}\n${trozo}\n${cerca}` : '');
}

const normal = t => t.replaceAll('\r\n', '\n');

export function crearCodigo({h, api, toast, kv, vibrar, hoja, abrirHoja, sesion, pcVivo, contenedor}) {
  let archivos = [], editar = false, dir = '', modo = 'nombre', deSesion = null, pideLista = 0, pideTexto = 0, tTexto = 0;
  const base = id => `/api/movil/codigo/${id}`;

  /* ---------- borradores: lo que escribiste y aún no está en el PC ---------- */
  let borradores = {};
  const listos = kv('codigo').then(b => { borradores = b ?? {}; });
  const clave = d => d.sesion + '|' + d.ruta;
  const guardarBorradores = () => kv('codigo', {...borradores});

  /* ---------- la pestaña ---------- */
  const buscar = h('input', {type: 'search', placeholder: 'Nombre del archivo', 'aria-label': 'Buscar en el código', autocomplete: 'off', autocapitalize: 'none', enterkeyhint: 'search'});
  const botonModo = (id, t) => h('button', {type: 'button', 'data-m': id, 'aria-pressed': String(id === modo), text: t, onclick: () => {
    modo = id; buscar.placeholder = id === 'nombre' ? 'Nombre del archivo' : 'Texto dentro de los archivos';
    for (const b of modos.children) b.setAttribute('aria-pressed', String(b.dataset.m === id));
    pintarLista(); buscar.focus();
  }});
  const modos = h('div', {class: 'cod-modos', role: 'group', 'aria-label': 'Qué buscar'}, botonModo('nombre', 'Por nombre'), botonModo('texto', 'Por texto'));
  const pendientes = h('div', {class: 'cod-borradores'}), lista = h('div', {class: 'cod-lista'});
  contenedor.replaceChildren(h('div', {class: 'cod-buscar'}, buscar, modos), h('div', {class: 'desliza cod-cuerpo'}, pendientes, lista));
  buscar.addEventListener('input', () => { clearTimeout(tTexto); tTexto = setTimeout(pintarLista, modo === 'texto' ? 350 : 0); });

  const vacio = t => h('p', {class: 'vacio', text: t});
  const fila = (titulo, detalle, alTocar, clase = '') => h('button', {type: 'button', class: 'cod-fila ' + clase, onclick: alTocar}, h('span', {text: titulo}), detalle ? h('small', {text: detalle}) : null);

  function pintarBorradores() {
    const l = Object.values(borradores);
    pendientes.replaceChildren(...(l.length ? [h('h2', {text: 'Sin guardar en el PC'}), ...l.map(b => fila(nombreDe(b.ruta), b.ruta, () => abrir(b.ruta, 0, b.sesion), 'pend'))] : []));
  }
  async function pintarLista() {
    const q = buscar.value.trim(), turno = ++pideTexto;
    if (!q) {
      const r = rama(archivos, dir);
      lista.replaceChildren(
        dir ? fila('‹ ' + dir, 'Volver a la carpeta anterior', () => irA(dir.split('/').slice(0, -1).join('/')), 'sube') : '',
        ...r.carpetas.map(c => fila(c + '/', '', () => irA(dir ? `${dir}/${c}` : c), 'carpeta')), ...r.archivos.map(a => fila(nombreDe(a), '', () => abrirOVer(a), VISIBLE.test(a) ? 'ver' : '')),
        archivos.length ? '' : vacio('Esta carpeta no tiene archivos que se puedan abrir.'));
      return;
    }
    if (modo === 'nombre') {
      const l = porNombre(archivos, q);
      lista.replaceChildren(...(l.length ? l.map(r => fila(nombreDe(r), r, () => abrirOVer(r), VISIBLE.test(r) ? 'ver' : '')) : [vacio('Ningún archivo con ese nombre.')]));
      return;
    }
    if (q.length < 2) { lista.replaceChildren(vacio('Escribe al menos 2 letras.')); return; }
    lista.replaceChildren(vacio('Buscando…'));
    try {
      const r = await api(`/api/movil/codigo/${sesion()}/buscar?q=${encodeURIComponent(q)}`); if (turno !== pideTexto) return;
      if (!r.ok) throw new Error(await r.text());
      const {hallazgos, cortado} = await r.json(); if (turno !== pideTexto) return;
      lista.replaceChildren(...(hallazgos.length ? hallazgos.slice(0, 200).map(x => fila(x.texto.trim(), `${x.ruta}:${x.linea}`, () => abrir(x.ruta, x.linea), 'mono')) : [vacio('Sin resultados.')]),
        cortado || hallazgos.length > 200 ? vacio('Hay más: afina la búsqueda.') : '');
    } catch { if (turno === pideTexto) lista.replaceChildren(vacio('No se pudo buscar: tu PC no responde.')); }
  }
  function irA(d) { dir = d; pintarLista(); lista.parentElement.scrollTop = 0; }

  async function cargar() {
    const id = sesion(), turno = ++pideLista;
    await listos; pintarBorradores();
    if (id !== deSesion) { deSesion = id; dir = ''; archivos = []; buscar.value = ''; lista.replaceChildren(vacio('Cargando…')); }
    if (!id) { lista.replaceChildren(vacio('No hay ninguna sesión abierta.')); return; }
    try {
      const r = await api(`/api/movil/codigo/${id}`); if (!r.ok) throw new Error(await r.text());
      const d = await r.json(); if (turno !== pideLista) return;
      ({archivos, editar} = d);
      while (dir && !archivos.some(a => a.startsWith(dir + '/'))) dir = dir.split('/').slice(0, -1).join('/');
      pintarLista();
    } catch { if (turno === pideLista && !archivos.length) lista.replaceChildren(vacio('No se pudo leer la carpeta: tu PC no responde.'), h('button', {class: 'btn', type: 'button', text: 'Reintentar', onclick: cargar})); }
  }

  /* ---------- el editor ---------- */
  let cm = null, vista = null, doc = null, tBorr = 0, abriendo = 0, guardando = null;
  const titulo = h('b', {}), sub = h('small', {}), aviso = h('div', {class: 'ed-aviso', role: 'status', hidden: ''});
  const bCambios = h('button', {class: 'btn peq', type: 'button', text: 'Cambios', 'aria-pressed': 'false', onclick: () => comparar()});
  const bGuardar = h('button', {class: 'btn peq', type: 'button', text: 'Guardar', onclick: () => guardar()});
  // En una raíz aparte, CodeMirror pone sus estilos como hojas construidas: la CSP sigue sin permitir estilos en línea.
  const lienzo = h('div', {class: 'ed-lienzo'}), raiz = lienzo.attachShadow({mode: 'open'});
  const teclas = h('div', {class: 'ed-teclas', role: 'toolbar', 'aria-label': 'Teclas de código'});
  const capa = h('section', {class: 'editor', 'aria-label': 'Editor de código', hidden: ''},
    h('header', {class: 'ed-cab'}, h('button', {class: 'ed-atras', type: 'button', 'aria-label': 'Cerrar el archivo', text: '‹', onclick: () => salir()}), h('div', {class: 'ed-nom'}, titulo, sub), bCambios, bGuardar), aviso, lienzo, teclas);
  document.body.append(capa);

  const texto = () => vista.state.doc.toString();
  const sucio = () => !!doc && !!vista && texto() !== doc.disco;
  const escribible = () => doc.editar && !doc.motivo;

  async function cargarCM() {
    cm ??= await import('/vendor/codemirror/codemirror.mjs');
    return cm;
  }
  function lenguaje(id) {
    switch (id) {
      case 'js': return cm.javascript(); case 'jsx': return cm.javascript({jsx: true}); case 'ts': return cm.javascript({typescript: true}); case 'tsx': return cm.javascript({jsx: true, typescript: true});
      case 'py': return cm.python(); case 'rs': return cm.rust(); case 'html': return cm.html(); case 'css': return cm.css(); case 'json': return cm.json(); case 'md': return cm.markdown();
      default: return [];
    }
  }
  let fijas = null, mezcla = null;
  /** El tema Grafito del editor del PC. */
  function tema() {
    if (fijas) return fijas;
    const t = cm.tags, letra = CSS.supports('-webkit-touch-callout', 'none') ? '16px' : '14px'; // iOS acerca la página si lo enfocado mide menos de 16
    fijas = [
      cm.EditorView.theme({
        '&': {height: '100%', backgroundColor: '#1E2225', color: '#EAE6DF', fontSize: letra}, '&.cm-focused': {outline: 'none'},
        '.cm-scroller': {fontFamily: "'JetBrains Mono',monospace", lineHeight: '1.55', overscrollBehavior: 'contain'}, '.cm-content': {caretColor: '#E59A38', padding: '8px 0 40vh'},
        '.cm-gutters': {backgroundColor: '#1E2225', color: '#5C676B', border: '0'}, '.cm-activeLine, .cm-activeLineGutter': {backgroundColor: '#262B2F'}, '.cm-activeLineGutter': {color: '#E59A38'},
        '.cm-cursor': {borderLeftColor: '#E59A38', borderLeftWidth: '2px'}, '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground': {backgroundColor: '#E59A3840'},
        '.cm-matchingBracket': {outline: '1px solid #E59A3888', backgroundColor: 'transparent !important'},
        '.cm-changedLine': {backgroundColor: 'rgba(76,201,176,.12) !important'}, '.cm-deletedChunk': {backgroundColor: 'rgba(217,83,79,.14)'}, '.cm-changedText': {background: 'rgba(76,201,176,.28) !important'}, '.cm-deletedChunk .cm-deletedText': {background: 'rgba(217,83,79,.34) !important'},
        '.cm-deletedChunk .cm-chunkButtons': {position: 'static', display: 'flex', gap: '8px', padding: '4px 0'}, '.cm-chunkButtons button': {minHeight: '36px', margin: '0', padding: '0 12px', border: '1px solid #273033', borderRadius: '8px', background: '#14181A', color: '#EAE6DF', font: "400 13px 'IBM Plex Sans',system-ui,sans-serif"},
        '.cm-collapsedLines': {background: '#14181A', color: '#8E999C', padding: '8px 12px'},
      }, {dark: true}),
      cm.syntaxHighlighting(cm.HighlightStyle.define([
        {tag: [t.comment, t.meta], color: '#849297', fontStyle: 'italic'}, {tag: [t.keyword, t.tagName, t.heading, t.modifier], color: '#E8A35A'}, {tag: [t.string, t.attributeValue, t.special(t.string)], color: '#A6C98B'},
        {tag: [t.number, t.bool, t.null, t.regexp, t.atom], color: '#D49A6A'}, {tag: [t.typeName, t.className, t.attributeName, t.propertyName, t.namespace], color: '#86C4CC'}, {tag: [t.punctuation, t.bracket, t.operator], color: '#A7B0B3'}, {tag: t.link, color: '#4CC9B0'}])),
    ];
    return fijas;
  }
  function montar(contenido) {
    mezcla = new cm.Compartment(); doc.bloqueo = new cm.Compartment();
    const estado = cm.EditorState.create({doc: contenido, extensions: [
      cm.lineNumbers(), cm.highlightActiveLine(), cm.highlightActiveLineGutter(), cm.drawSelection(), cm.history(), cm.bracketMatching(), cm.closeBrackets(), cm.indentUnit.of(sangrado(contenido)),
      cm.keymap.of([...cm.closeBracketsKeymap, ...cm.defaultKeymap, ...cm.historyKeymap, cm.indentWithTab, {key: 'Mod-s', run: () => { guardar(); return true; }}]),
      cm.EditorView.lineWrapping, cm.EditorView.contentAttributes.of({'aria-label': `Código de ${nombreDe(doc.ruta)}`, autocapitalize: 'off', autocorrect: 'off', spellcheck: 'false'}),
      cm.EditorState.phrases.of({'$ unchanged lines': '$ líneas iguales', '$ more lines': '$ líneas más'}),
      tema(), lenguaje(lenguajeDe(doc.ruta)), mezcla.of([]), doc.bloqueo.of(cm.EditorState.readOnly.of(!escribible())),
      cm.EditorView.updateListener.of(c => { if (c.docChanged) { clearTimeout(tBorr); tBorr = setTimeout(anotarBorrador, 400); pintarCab(); } }),
    ]});
    vista?.destroy(); vista = new cm.EditorView({state: estado, parent: raiz, root: raiz});
  }

  function pintarCab() {
    if (!doc) return;
    const s = sucio();
    titulo.textContent = (s ? '● ' : '') + nombreDe(doc.ruta); sub.textContent = doc.ruta;
    bGuardar.hidden = !escribible(); bGuardar.classList.toggle('pri', s); bGuardar.disabled = !!guardando;
    bCambios.setAttribute('aria-pressed', String(doc.compara === 'commit' || doc.compara === 'orden')); bCambios.hidden = doc.compara === 'conflicto';
    teclas.classList.toggle('solo-lee', !escribible());
    const t = doc.compara === 'conflicto' ? 'Este archivo cambió en el PC. En rojo, lo que hay allá; en verde, lo tuyo. Elige en cada cambio y guarda.'
      : doc.motivo ? `Solo lectura: ${doc.motivo}.` : !doc.editar ? 'Solo lectura. Para editar, en el PC abre Configuración → App móvil y enciende «Editar código desde este teléfono».'
      : doc.nuevoEnPc ? 'Cambió en el PC mientras escribías: al guardar verás la diferencia.' : doc.compara === 'commit' ? 'Comparado con el último commit.' : doc.compara === 'orden' ? 'En verde, lo nuevo desde esa orden; en rojo, lo que había antes.' : '';
    aviso.textContent = t; aviso.hidden = !t; aviso.dataset.e = doc.compara === 'conflicto' || doc.nuevoEnPc ? 'ojo' : '';
  }

  function anotarBorrador() {
    clearTimeout(tBorr); if (!doc || !vista) return;
    if (sucio()) borradores[clave(doc)] = {sesion: doc.sesion, ruta: doc.ruta, texto: texto(), disco: doc.disco, version: doc.version, crlf: doc.crlf, ts: Date.now()};
    else if (borradores[clave(doc)]) delete borradores[clave(doc)]; else return;
    guardarBorradores();
  }

  /** Pone lo leído del PC como la base del documento abierto. */
  function asentar(d) { doc.disco = normal(d.texto); doc.crlf = d.texto.includes('\r\n'); doc.version = d.version; doc.motivo = d.motivo; doc.nuevoEnPc = false; }

  async function abrir(ruta, linea = 0, id = sesion()) {
    const turno = ++abriendo; await listos;
    const b = borradores[id + '|' + ruta];
    let d = null, falla = '';
    try {
      await cargarCM();
      const r = await api(`/api/movil/codigo/${id}/archivo?ruta=${encodeURIComponent(ruta)}`);
      if (r.ok) d = await r.json(); else falla = await r.text();
    } catch { falla = 'No se pudo abrir: tu PC no responde.'; }
    if (turno !== abriendo) return;
    if (!cm || (!d && !b)) { toast(falla); return; }
    if (!d) toast(falla + ' Abro tu borrador.');
    const estaba = !!doc;
    doc = {sesion: id, ruta, disco: b?.disco ?? '', crlf: b?.crlf ?? false, version: b?.version ?? '', motivo: null, editar: b ? true : editar, compara: null, nuevoEnPc: false};
    if (d) asentar(d);
    montar(b?.texto ?? doc.disco);
    capa.hidden = false; document.body.classList.add('con-editor');
    if (!estaba) window.history.pushState({editor: true}, '');
    if (b && d && b.version !== d.version) { if (b.texto === doc.disco) anotarBorrador(); else conflicto(); }
    if (linea > 0) {
      const l = vista.state.doc.line(Math.min(linea, vista.state.doc.lines));
      vista.dispatch({selection: {anchor: l.from}, effects: cm.EditorView.scrollIntoView(l.from, {y: 'center'})});
    }
    pintarCab();
  }

  const salir = () => window.history.back(); // lo cierra `popstate`: el botón Atrás del teléfono hace lo mismo
  function cerrar() {
    if (!doc) return;
    const queda = sucio(); anotarBorrador(); abriendo++;
    vista.destroy(); vista = null; doc = null; capa.hidden = true; document.body.classList.remove('con-editor');
    if (queda) toast('Sin guardar en el PC: quedó como borrador en el teléfono.');
    pintarBorradores();
  }
  addEventListener('popstate', () => { if (visto) cerrarVisor(); else cerrar(); });
  document.addEventListener('visibilitychange', () => { if (document.hidden) anotarBorrador(); });

  /** Devuelve si el PC quedó con lo que se ve. */
  function guardar() { return guardando ??= guardarYa().finally(() => { guardando = null; pintarCab(); }); }
  async function guardarYa() {
    const d = doc; if (!d || !escribible()) return false;
    if (!sucio()) { if (d.compara === 'conflicto') { anotarBorrador(); limpiar(); } toast('Igual que en el PC: no hay nada que guardar.'); return true; }
    const mio = texto(); anotarBorrador();
    let r;
    try { r = await api(`/api/movil/codigo/${d.sesion}/archivo`, 'PUT', {ruta: d.ruta, version: d.version, contenido: d.crlf ? mio.replaceAll('\n', '\r\n') : mio}); }
    catch { toast('Tu PC no responde. Quedó como borrador en el teléfono.'); return false; }
    if (r.status === 409) {
      const otro = await r.json(); if (doc !== d) return false;
      asentar(otro);
      if (!sucio()) { anotarBorrador(); limpiar(); return true; } // en el PC ya decía lo mismo
      conflicto(); toast('No guardé: el archivo cambió en el PC. Revisa la diferencia.'); return false;
    }
    if (!r.ok) { toast((await r.text()) || 'No se pudo guardar.'); return false; }
    const {version} = await r.json();
    d.disco = mio; d.version = version; d.nuevoEnPc = false; vibrar();
    if (doc === d) { anotarBorrador(); limpiar(); } else if (borradores[clave(d)]?.texto === mio) { delete borradores[clave(d)]; guardarBorradores(); pintarBorradores(); }
    toast(`«${nombreDe(d.ruta)}» guardado en el PC.`); return true;
  }

  /* ---------- comparar, en una columna ---------- */
  const limpiar = () => { doc.compara = null; vista.dispatch({effects: mezcla.reconfigure([])}); pintarCab(); };
  function contra(original, modoNuevo) {
    const textos = modoNuevo === 'conflicto' ? {accept: 'Dejar lo mío', reject: 'Usar lo del PC'} : {reject: 'Volver a como estaba'};
    doc.compara = modoNuevo;
    vista.dispatch({effects: mezcla.reconfigure(cm.unifiedMergeView({original, collapseUnchanged: {margin: 3, minSize: 6}, syntaxHighlightDeletions: true,
      mergeControls: escribible() ? (tipo, hacer) => textos[tipo] ? h('button', {type: 'button', text: textos[tipo], onmousedown: e => e.preventDefault(), onclick: hacer}) : h('span') : false}))});
    pintarCab();
  }
  const conflicto = () => contra(doc.disco, 'conflicto');
  /** Sin `orden`: contra el último commit. Con `orden` ({id, ck}): contra cómo estaba antes de esa orden del chat. */
  async function comparar(orden = null) {
    const d = doc; if (d.compara) { limpiar(); if (orden === null) return; }
    try {
      const r = await api(`/api/movil/codigo/${d.sesion}/anterior?ruta=${encodeURIComponent(d.ruta)}${orden === null ? '' : `&orden=${orden.id}${orden.ck ? `&ck=${orden.ck}` : ''}`}`);
      if (!r.ok) { toast(await r.text()); return; }
      const antes = normal((await r.json()).texto); if (doc !== d) return;
      if (antes === texto()) { toast(orden === null ? 'Igual que en el último commit.' : 'Hoy está igual que antes de esa orden.'); return; }
      contra(antes, orden === null ? 'commit' : 'orden');
    } catch { toast('No se pudo comparar: tu PC no responde.'); }
  }

  /* ---------- pedir a la IA sobre lo seleccionado ---------- */
  function pedirIA() {
    const d = doc, {from, to, empty} = vista.state.selection.main, l1 = vista.state.doc.lineAt(from);
    let l2 = vista.state.doc.lineAt(to); if (!empty && to === l2.from && l2.number > l1.number) l2 = vista.state.doc.line(l2.number - 1);
    const campo = h('textarea', {rows: '3', 'aria-label': 'Qué quieres que haga la IA', placeholder: 'Ej.: corrige el error, simplifica esto…'});
    const enviar = h('button', {class: 'btn pri', type: 'button', text: 'Enviar', onclick: async () => {
      const que = campo.value.trim(); if (!que) { campo.focus(); return; }
      enviar.disabled = true;
      try {
        if (sucio() && !(await guardar())) { hoja.close(); return; } // el agente lee del disco: tiene que ver lo mismo que tú
        const zona = empty ? {desde: 0, hasta: 0, trozo: ''} : {desde: l1.number, hasta: l2.number, trozo: vista.state.sliceDoc(l1.from, l2.to)};
        const r = await api(`/api/sesiones/${d.sesion}/mensaje`, 'POST', {texto: pedido(que, {ruta: d.ruta, lenguaje: lenguajeDe(d.ruta), ...zona}), modo: 'encolar'});
        if (!r.ok) { toast((await r.text()) || 'No se pudo enviar.'); return; }
        hoja.close(); toast('Enviado. Cuando el agente edite el archivo, lo verás cambiar aquí.');
      } catch { toast('No se pudo llegar a tu PC.'); } finally { enviar.disabled = false; }
    }});
    abrirHoja('Pedir a la IA', () => [h('p', {class: 'vacio', text: empty ? `Sobre todo ${nombreDe(d.ruta)}. Para algo puntual, selecciona primero el código.` : l1.number === l2.number ? `Sobre la línea ${l1.number}.` : `Sobre las líneas ${l1.number} a ${l2.number}.`}), campo, enviar]);
    campo.focus();
  }

  /* ---------- teclas que el teclado del teléfono esconde ---------- */
  const poner = t => { const {state} = vista; vista.dispatch(cm.insertBracket(state, t) ?? state.replaceSelection(t), {scrollIntoView: true, userEvent: 'input.type'}); };
  const tecla = (t, nombre, hacer, clase = '') => h('button', {type: 'button', class: clase, 'aria-label': nombre, text: t, onclick: () => { if (vista) hacer(); }});
  const edita = (t, nombre, hacer) => tecla(t, nombre, () => { if (escribible()) { hacer(); vista.focus(); } }, 'edita');
  teclas.append(tecla('✦ IA', 'Pedir a la IA', pedirIA, 'ia'), edita('⇥', 'Tabulador', () => vista.state.selection.main.empty ? vista.dispatch(vista.state.replaceSelection(vista.state.facet(cm.indentUnit))) : cm.indentMore(vista)),
    edita('↶', 'Deshacer', () => cm.undo(vista)), edita('↷', 'Rehacer', () => cm.redo(vista)), edita('←', 'Mover a la izquierda', () => cm.cursorCharLeft(vista)), edita('→', 'Mover a la derecha', () => cm.cursorCharRight(vista)),
    ...[['{', 'Llave'], ['}', 'Cierra llave'], ['(', 'Paréntesis'], [')', 'Cierra paréntesis'], ['[', 'Corchete'], [']', 'Cierra corchete'], ['"', 'Comillas'], ["'", 'Comilla simple'], ['`', 'Acento grave'], ['=', 'Igual'], [';', 'Punto y coma'], [':', 'Dos puntos'], ['<', 'Menor que'], ['>', 'Mayor que'], ['/', 'Barra'], ['_', 'Guion bajo']].map(([t, n]) => edita(t, n, () => poner(t))));
  // Sin esto, tocar una tecla de la barra quita el foco y cierra el teclado. El toque actúa al soltar, así que la barra se puede deslizar.
  teclas.addEventListener('mousedown', ev => ev.preventDefault());

  /* ---------- en vivo: si un agente cambia el archivo abierto, se trae sin pisar lo tuyo ---------- */
  setInterval(async () => {
    const d = doc; if (!d || document.hidden || !pcVivo() || guardando || d.compara === 'conflicto') return;
    try {
      const r = await api(`/api/movil/codigo/${d.sesion}/archivo?ruta=${encodeURIComponent(d.ruta)}&version=${d.version}`);
      if (r.status !== 200) return;
      const n = await r.json(); if (doc !== d || guardando || n.version === d.version) return;
      if (sucio()) { d.nuevoEnPc = true; pintarCab(); return; }
      const y = vista.scrollDOM.scrollTop, cursor = Math.min(vista.state.selection.main.head, normal(n.texto).length);
      asentar(n); vista.dispatch({changes: {from: 0, to: vista.state.doc.length, insert: d.disco}, selection: {anchor: cursor}, effects: d.bloqueo.reconfigure(cm.EditorState.readOnly.of(!escribible()))});
      vista.scrollDOM.scrollTop = y; pintarCab();
    } catch { /* sin PC: se sigue escribiendo en el borrador */ }
  }, 4000);

  /* ---------- visor: la página como va quedando, en un iframe aislado (origen opaco; ver `src/vista_movil.rs`) ---------- */
  const marco = h('iframe', {class: 'vis-marco', sandbox: 'allow-scripts allow-forms allow-modals', referrerpolicy: 'no-referrer', title: 'Vista de la página'});
  const visTit = h('b', {}), visSub = h('small', {});
  const bAncho = h('button', {class: 'btn peq', type: 'button', text: 'PC', 'aria-pressed': 'false', 'aria-label': 'Ver como en un computador (1280 px)', title: 'Ver como en un computador (1280 px)', onclick: () => { escritorio = !escritorio; medir(); }});
  const bCodigo = h('button', {class: 'btn peq', type: 'button', text: '</>', 'aria-label': 'Ver el código', onclick: () => { const v = visto; window.history.back(); setTimeout(() => abrir(v.ruta, 0, v.id), 60); }});
  const caja = h('div', {class: 'vis-caja'}, marco);
  const visor = h('section', {class: 'editor visor', 'aria-label': 'Visor de la página', hidden: ''},
    h('header', {class: 'ed-cab'}, h('button', {class: 'ed-atras', type: 'button', 'aria-label': 'Cerrar el visor', text: '‹', onclick: () => window.history.back()}),
      h('div', {class: 'ed-nom'}, visTit, visSub), bAncho, h('button', {class: 'btn peq', type: 'button', text: '↻', 'aria-label': 'Recargar', onclick: () => cargarVisor()}), bCodigo), caja);
  document.body.append(visor);
  let visto = null, escritorio = false;
  /** En «Escritorio» la página se dibuja a 1280 px y se encoge al ancho del teléfono. */
  function medir() {
    bAncho.setAttribute('aria-pressed', String(escritorio));
    const w = caja.clientWidth || 1, k = w / 1280;
    marco.style.width = escritorio ? '1280px' : '100%';
    marco.style.height = escritorio ? `${caja.clientHeight / k}px` : '100%';
    marco.style.transform = escritorio ? `scale(${k})` : '';
  }
  addEventListener('resize', () => { if (visto) medir(); });
  /** Pide un permiso nuevo (vencen en una hora) y carga la página. */
  async function cargarVisor() {
    const v = visto; if (!v) return;
    try {
      const r = await api(`/api/movil/vista/${v.id}`, 'POST', {ruta: v.ruta});
      if (!r.ok) { toast((await r.text()) || 'No se pudo abrir el visor.'); return false; }
      const d = await r.json(); if (visto !== v) return false;
      v.tipo = d.tipo; marco.src = d.url;
      return true;
    } catch { toast('No se pudo llegar al equipo.'); return false; }
  }
  async function ver(ruta, id = sesion()) {
    const v = {id, ruta, tipo: '', version: null};
    visto = v; visTit.textContent = nombreDe(ruta); visSub.textContent = ruta;
    if (!(await cargarVisor())) { if (visto === v) visto = null; return; }
    bCodigo.hidden = v.tipo !== 'html';
    visor.hidden = false; document.body.classList.add('con-editor');
    window.history.pushState({visor: true}, ''); medir();
  }
  function cerrarVisor() { visto = null; marco.src = 'about:blank'; visor.hidden = true; if (!doc) document.body.classList.remove('con-editor'); }
  function abrirOVer(ruta) { if (VISIBLE.test(ruta)) ver(ruta); else abrir(ruta); }
  // En vivo: si un agente cambia el HTML abierto, se recarga solo.
  setInterval(async () => {
    const v = visto; if (!v || v.tipo !== 'html' || document.hidden || !pcVivo()) return;
    try {
      const r = await api(`${base(v.id)}/archivo?ruta=${encodeURIComponent(v.ruta)}${v.version ? `&version=${v.version}` : ''}`);
      if (r.status !== 200) return;
      const n = await r.json(); if (visto !== v) return;
      if (v.version && n.version !== v.version) cargarVisor();
      v.version = n.version;
    } catch { /* sin equipo: queda lo último */ }
  }, 3000);

  /** Desde el chat: abre el archivo con lo que cambió la orden ({id, ck}) resaltado. */
  async function cambiosDe(ruta, orden, id = sesion()) { await abrir(ruta, 0, id); if (doc?.ruta === ruta && doc.sesion === id) await comparar(orden); }

  return {cargar, abrir, ver, cambiosDe, get vista() { return vista; }, get doc() { return doc; }, get visto() { return visto; }, get borradores() { return borradores; }};
}