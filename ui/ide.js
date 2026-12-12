// Herramientas del editor (v35): formato (Prettier y Ruff), revisión de Python (Ruff), abreviaturas (Emmet), la lista para
// abrir y buscar, y la terminal (xterm.js). Cada librería se carga recién cuando se usa; todas viven en /vendor.

/* ---------- formato ---------- */
// Lenguaje de Monaco → [parser de Prettier, plugins que necesita]. HTML y Markdown traen CSS y JS adentro.
const JS = ['babel', 'estree'];
const PRETTIER = {
  javascript: ['babel', JS], typescript: ['typescript', ['typescript', 'estree']], json: ['json', JS],
  css: ['css', ['postcss']], scss: ['scss', ['postcss']], less: ['less', ['postcss']],
  html: ['html', ['html', 'postcss', ...JS]], markdown: ['markdown', ['markdown', 'postcss', 'html', ...JS]], yaml: ['yaml', ['yaml']],
};
export const seFormatea = leng => leng === 'python' || leng in PRETTIER;

/** Devuelve el texto ordenado. `reglas`: el .prettierrc del proyecto, si hay. Lanza un error legible si el código está roto. */
export async function formatear(modelo, reglas = {}) {
  const leng = modelo.getLanguageId(), texto = modelo.getValue();
  if (leng === 'python') return (await ruff()).format(texto);
  const [parser, plugins] = PRETTIER[leng], {tabSize, insertSpaces} = modelo.getOptions();
  const [prettier, ...mods] = await Promise.all(['standalone', ...plugins].map(p => import(`/vendor/prettier/${p}.mjs`)));
  return prettier.format(texto, {tabWidth: tabSize, useTabs: !insertSpaces, endOfLine: 'auto', ...reglas, parser, plugins: mods});
}

/* ---------- Python: errores mientras se escribe ---------- */
let ruffP = null;
const ruff = () => ruffP ??= import('/vendor/ruff/ruff_wasm.js').then(async r => { await r.default(); return new r.Workspace(r.Workspace.defaultSettings(), r.PositionEncoding.Utf16); })
  .catch(e => { ruffP = null; throw e; });

export function revisarPython(m, modelo) {
  let t = 0;
  const pasar = async () => {
    let avisos; try { avisos = (await ruff()).check(modelo.getValue()); } catch (e) { console.warn('ruff', e); return; }
    if (modelo.isDisposed()) return;
    m.editor.setModelMarkers(modelo, 'ruff', avisos.map(a => ({
      severity: !a.code || a.code === 'invalid-syntax' ? m.MarkerSeverity.Error : m.MarkerSeverity.Warning, message: a.message, code: a.code ?? undefined, source: 'Ruff',
      startLineNumber: a.start_location.row, startColumn: a.start_location.column, endLineNumber: a.end_location.row, endColumn: a.end_location.column,
      tags: a.tags?.includes('unnecessary') ? [m.MarkerTag.Unnecessary] : []})));
  };
  modelo.onDidChangeContent(() => { clearTimeout(t); t = setTimeout(pasar, 400); });
  pasar();
}

/** Emmet: `ul>li*3` y Tab. Un fallo al cargarlo no impide editar. Con 'standard' usa la API pública de Monaco (el otro modo mira
    piezas internas que cambian en cada versión). En JS no: sin distinguir JSX sugeriría etiquetas en cualquier línea. */
export const activarEmmet = m => import('/vendor/emmet/emmet-monaco.esm.min.js')
  .then(e => { const o = {tokenizer: 'standard'}; e.emmetHTML(m, ['html', 'php'], o); e.emmetCSS(m, ['css', 'scss', 'less'], o); }).catch(e => console.warn('emmet', e));
/* ---------- lista flotante: abrir un archivo (Ctrl+P) y buscar en el proyecto (Ctrl+Mayús+F) ---------- */
/** `buscar(q)` → {filas: [{titulo, detalle, marca?, ...}], nota}. `elegir(fila)`. `botones`: controles extra junto al campo. */
export function abrirPaleta(h, {etiqueta, marcador = '', inicial = '', espera = 0, botones = [], buscar, elegir}) {
  document.querySelector('.paleta')?.cerrar();
  const antes = document.activeElement;
  const campo = h('input', {type: 'text', class: 'paleta-q', role: 'combobox', 'aria-expanded': 'true', 'aria-controls': 'paleta-lista', 'aria-label': etiqueta, placeholder: marcador, spellcheck: 'false', autocomplete: 'off'});
  const lista = h('ul', {id: 'paleta-lista', role: 'listbox', 'aria-label': etiqueta}), nota = h('p', {class: 'paleta-nota', role: 'status'});
  const caja = h('div', {class: 'paleta', role: 'dialog', 'aria-label': etiqueta}, h('div', {class: 'paleta-cab'}, campo, ...botones), lista, nota);
  let filas = [], sel = 0, turno = 0, tm = 0;
  const fuera = ev => { if (!caja.contains(ev.target)) caja.cerrar(); };
  caja.cerrar = () => { turno++; clearTimeout(tm); caja.remove(); removeEventListener('pointerdown', fuera, true); antes?.focus?.(); };
  const marcar = n => {
    if (!filas.length) return;
    sel = (n + filas.length) % filas.length;
    [...lista.children].forEach((li, i) => li.setAttribute('aria-selected', String(i === sel)));
    campo.setAttribute('aria-activedescendant', `paleta-${sel}`); lista.children[sel].scrollIntoView({block: 'nearest'});
  };
  const usar = i => { const f = filas[i]; if (!f) return; caja.cerrar(); elegir(f); };
  const correr = caja.correr = async () => {
    const mio = ++turno; let r;
    try { r = await buscar(campo.value); } catch (e) { r = {filas: [], nota: e.message}; }
    if (mio !== turno) return;
    filas = r.filas; nota.textContent = r.nota ?? '';
    lista.replaceChildren(...filas.map((f, i) => h('li', {id: `paleta-${i}`, role: 'option', 'aria-selected': 'false', title: f.detalle ?? '', onclick: () => usar(i)},
      h('span', {class: 'pt'}, ...resaltar(h, f.titulo, f.marca)), f.detalle ? h('span', {class: 'pd', text: '‎' + f.detalle}) : '')));
    marcar(0);
  };
  campo.addEventListener('input', () => { clearTimeout(tm); tm = setTimeout(correr, espera); });
  caja.addEventListener('keydown', ev => {
    ev.stopPropagation(); // los atajos de Lince no deben actuar mientras se busca
    if (ev.key === 'Escape') { ev.preventDefault(); caja.cerrar(); }
    else if (ev.key === 'ArrowDown') { ev.preventDefault(); marcar(sel + 1); } else if (ev.key === 'ArrowUp') { ev.preventDefault(); marcar(sel - 1); }
    else if (ev.key === 'Enter' && ev.target === campo) { ev.preventDefault(); usar(sel); }
  });
  document.body.append(caja); addEventListener('pointerdown', fuera, true);
  campo.value = inicial; campo.focus(); campo.select(); correr();
  return caja;
}
function resaltar(h, texto, marca) {
  const i = marca ? texto.toLowerCase().indexOf(marca.toLowerCase()) : -1;
  return i < 0 ? [texto] : [texto.slice(0, i), h('mark', {text: texto.slice(i, i + marca.length)}), texto.slice(i + marca.length)];
}
/** Qué tan bien calza `q` con una ruta (menor es mejor); -1 si no calza. Primero el nombre, después la ruta, al final letras salteadas. */
export function calce(ruta, q) {
  const r = ruta.toLowerCase(), n = r.slice(r.lastIndexOf('/') + 1); q = q.toLowerCase().replace(/\\/g, '/');
  if (n === q) return 0;
  if (n.startsWith(q)) return 1 + n.length / 1000;
  if (n.includes(q)) return 2 + n.length / 1000;
  if (r.includes(q)) return 3 + r.length / 1000;
  let i = 0; for (const c of r) if (c === q[i]) i++;
  return i === q.length ? 4 + r.length / 1000 : -1;
}

/* ---------- terminal ---------- */
/** PowerShell en la carpeta de la sesión, dentro de `caja`. `alSalir` corre cuando la consola termina. */
export async function abrirTerminal(caja, sid, {libre, alSalir}) {
  if (!document.querySelector('link[data-xterm]')) {
    const css = document.createElement('link'); css.rel = 'stylesheet'; css.href = '/vendor/xterm/xterm.css'; css.dataset.xterm = '';
    await new Promise(ok => { css.onload = css.onerror = ok; document.head.append(css); });
  }
  const [{Terminal}, {FitAddon}] = await Promise.all([import('/vendor/xterm/xterm.mjs'), import('/vendor/xterm/addon-fit.mjs'), document.fonts.load('13px "JetBrains Mono"')]);
  const term = new Terminal({fontFamily: '"JetBrains Mono", Consolas, monospace', fontSize: 13, cursorBlink: true, scrollback: 5000,
    theme: {background: '#1E2225', foreground: '#EAE6DF', cursor: '#E59A38', selectionBackground: '#E59A3855'}});
  const fit = new FitAddon(); term.loadAddon(fit); term.open(caja); fit.fit();
  const ws = new WebSocket(`ws://${location.host}/api/sesiones/${sid}/ide/terminal?cols=${term.cols}&filas=${term.rows}`); ws.binaryType = 'arraybuffer';
  const mandar = o => ws.readyState === 1 && ws.send(JSON.stringify(o));
  ws.onmessage = ev => term.write(typeof ev.data === 'string' ? ev.data : new Uint8Array(ev.data));
  let cerrada = false;
  ws.onclose = () => { if (!cerrada) alSalir(); };
  term.onData(e => mandar({e})); term.onResize(({cols, rows}) => mandar({c: cols, f: rows}));
  term.attachCustomKeyEventHandler(ev => {
    if (libre(ev)) return false; // los atajos para volver o abrir otra terminal son de Lince
    const k = ev.ctrlKey && !ev.altKey && ev.key.toLowerCase();
    if (k === 'v') return false; // que el navegador pegue
    if (k === 'c' && term.hasSelection()) { if (ev.type === 'keydown') { navigator.clipboard.writeText(term.getSelection()); term.clearSelection(); } ev.preventDefault(); return false; }
    return true;
  });
  const ro = new ResizeObserver(() => { if (caja.clientWidth) fit.fit(); }); ro.observe(caja);
  return {enfocar: () => term.focus(), cerrar() { cerrada = true; ro.disconnect(); ws.close(); term.dispose(); }};
}
