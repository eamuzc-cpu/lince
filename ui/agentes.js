/* Pestaña AGENTES (v23): los sistemas hijos, su contrato, su presupuesto y su ciclo de vida.
   Todo texto del servidor (que en buena parte escribieron modelos) entra con textContent, salvo los informes, que pasan
   por md() (marked + DOMPurify). */
import {md} from '/md.js';

const SVG = 'http://www.w3.org/2000/svg';
/** Disco de oro estilo Voyager (dibujo propio): surcos, mapa de púlsares, átomo de hidrógeno, disco con aguja y onda. */
function discoDeOro() {
  const el = (n, a = {}) => { const e = document.createElementNS(SVG, n); for (const [k, v] of Object.entries(a)) e.setAttribute(k, String(v)); return e; };
  const svg = el('svg', {viewBox: '-100 -100 200 200', class: 'disco-oro', 'aria-hidden': 'true'});
  const grad = el('radialGradient', {id: 'disco-oro-luz', cx: '34%', cy: '28%', r: '82%'});
  for (const [o, c] of [[0, '#f7e2a0'], [.4, '#d3a43c'], [.78, '#8f6418'], [1, '#5a3b0b']]) grad.append(el('stop', {offset: o, 'stop-color': c}));
  svg.append(el('defs'), el('circle', {r: 98, fill: 'url(#disco-oro-luz)'}));
  svg.firstChild.append(grad);
  for (let r = 29; r < 96; r += 2.1) svg.append(el('circle', {r: r.toFixed(1), fill: 'none', stroke: 'rgba(58,34,4,.26)', 'stroke-width': .35}));
  const g = el('g', {fill: 'none', stroke: 'rgba(52,30,4,.8)', 'stroke-width': .8, 'stroke-linecap': 'round'});
  // Mapa de púlsares: líneas desde un punto, cada una con su marca al final.
  for (const [a, l] of [[5, 26], [28, 18], [52, 24], [79, 14], [104, 21], [131, 16], [158, 25], [186, 13], [211, 20], [237, 17], [266, 27], [292, 15], [318, 22], [343, 19]]) {
    const r = a * Math.PI / 180, x = -44 + Math.cos(r) * l, y = 34 + Math.sin(r) * l, px = -Math.sin(r) * 2, py = Math.cos(r) * 2;
    g.append(el('line', {x1: -44, y1: 34, x2: x.toFixed(1), y2: y.toFixed(1)}), el('line', {x1: (x - px).toFixed(1), y1: (y - py).toFixed(1), x2: (x + px).toFixed(1), y2: (y + py).toFixed(1)}));
  }
  // Hidrógeno: dos estados unidos por una línea.
  g.append(el('circle', {cx: 34, cy: 46, r: 5}), el('circle', {cx: 56, cy: 46, r: 5}), el('line', {x1: 39, y1: 46, x2: 51, y2: 46}),
    el('circle', {cx: 34, cy: 46, r: .9, fill: 'rgba(52,30,4,.8)'}), el('circle', {cx: 56, cy: 46, r: .9, fill: 'rgba(52,30,4,.8)'}));
  // El disco con su aguja, visto de frente y de canto.
  g.append(el('circle', {cx: -40, cy: -40, r: 15}), el('circle', {cx: -40, cy: -40, r: 2.5}), el('line', {x1: -63, y1: -60, x2: -45, y2: -44}),
    el('rect', {x: -58, y: -16, width: 36, height: 3}), el('line', {x1: -60, y1: -22, x2: -40, y2: -16}));
  // Una onda cuadrada (cómo leer la imagen).
  g.append(el('path', {d: 'M18 -44 h6 v-8 h6 v8 h6 v-8 h6 v8 h6 v-8 h6 v8 h6'}), el('rect', {x: 22, y: -30, width: 34, height: 22}),
    el('line', {x1: 26, y1: -24, x2: 52, y2: -24}), el('line', {x1: 26, y1: -19, x2: 52, y2: -19}), el('line', {x1: 26, y1: -14, x2: 52, y2: -14}));
  svg.append(g, el('circle', {r: 24, fill: 'rgba(70,44,8,.12)', stroke: 'rgba(52,30,4,.55)', 'stroke-width': .6}), el('circle', {r: 2.6, fill: '#2a1a04'}));
  return svg;
}
/** Un .md del historial: separa la cabecera (fecha, decisión) del texto. */
function leerHistorial(texto) {
  const m = /^---\n([\s\S]*?)\n---\n?/.exec(texto ?? ''), cab = {};
  for (const l of (m?.[1] ?? '').split('\n')) { const i = l.indexOf(':'); if (i > 0) cab[l.slice(0, i).trim()] = l.slice(i + 1).trim(); }
  return {cab, cuerpo: m ? texto.slice(m[0].length) : texto ?? ''};
}
const CLAVE_CARPETA_ENTREGAS = 'lince.entregas-carpeta';
const FASES = {propuesto: 'propuesto', corriendo: 'trabajando', listo: 'listo', pausado: 'en pausa', interrumpido: 'interrumpido', espera: 'espera tu aprobación',
  cumplido: 'cumplido', rechazado: 'rechazado', apagado: 'apagado', error: 'error', archivado: 'archivado'};
const pedir = async (metodo, url, cuerpo) => {
  const r = await fetch(url, {method: metodo, headers: cuerpo === undefined ? {} : {'content-type': 'application/json'}, body: cuerpo === undefined ? undefined : JSON.stringify(cuerpo)});
  const t = await r.text();
  if (!r.ok) {
    const e = new Error(t.slice(0, 300) || `error ${r.status}`);
    e.estado = r.status; e.texto = t;
    try { e.datos = JSON.parse(t); } catch { /* texto suelto */ }
    throw e;
  }
  try { return JSON.parse(t); } catch { return t; }
};
const miles = n => n >= 1e6 ? `${+(n / 1e6).toFixed(1)} M` : n >= 1000 ? `${Math.round(n / 1000)} k` : String(n);
/* Fases en las que se revisa el entorno antes de poner al sistema a trabajar. */
const CHEQUEO = ['propuesto', 'listo', 'pausado', 'interrumpido', 'apagado', 'error'];

const CLAVE_GRUPOS = 'lince.grupos', PURPURA = '#9B5DE5';
/** Grupos de sistemas agénticos (v29): {lista: [{id, nombre, color}], de: {sistema: grupo}}. Viven en esta ventana (localStorage). */
function leerGrupos() {
  try { const g = JSON.parse(localStorage.getItem(CLAVE_GRUPOS)); if (g?.lista && g?.de) return g; } catch { /* dañado: se empieza de cero */ }
  return null;
}

export function crearAgentes({caja, h, abrirModal, confirmar, avisar, sesionActiva, visible, elegir, antesDeLanzar, alLanzar, alVerArchivados, chats = () => [], irAChat = () => {}}) {
  let verArchivados = false;
  try { verArchivados = localStorage.getItem('lince.ver-archivados') === '1'; } catch { /* sin almacenamiento */ }
  let grupos = leerGrupos();
  const sembrar = () => { // primera vez: los que hacen video van juntos en «Audiovisual»
    if (grupos) return;
    const av = datos.sistemas.filter(s => /beta|marketing/i.test(s.nombre));
    grupos = {lista: av.length ? [{id: 'audiovisual', nombre: 'Audiovisual', color: PURPURA}] : [], de: Object.fromEntries(av.map(s => [s.id, 'audiovisual']))};
    guardarGrupos(false);
  };
  function guardarGrupos(avisarEscena = true) {
    try { localStorage.setItem(CLAVE_GRUPOS, JSON.stringify(grupos)); } catch { /* sin almacenamiento */ }
    if (avisarEscena) { oyente?.(datos.sistemas); pintar(); }
  }
  /** Crear o editar un grupo: nombre y color de su nebulosa. */
  function editarGrupo(g = null) {
    abrirModal(g ? 'Editar grupo' : 'Nuevo grupo de sistemas', (c, cerrar) => {
      const nom = h('input', {type: 'text', maxlength: '40', placeholder: 'Ej.: Audiovisual', value: g?.nombre ?? ''});
      const col = h('input', {type: 'color', value: g?.color ?? PURPURA, 'aria-label': 'Color de la nebulosa'});
      const ok = () => {
        const nombre = nom.value.trim(); if (!nombre) { nom.focus(); return; }
        if (g) Object.assign(g, {nombre, color: col.value});
        else grupos.lista.push({id: 'g' + Date.now().toString(36), nombre, color: col.value});
        guardarGrupos(); cerrar();
      };
      nom.addEventListener('keydown', e => { if (e.key === 'Enter') ok(); });
      c.append(h('div', {class: 'cuerpo'}, h('label', {class: 'ag-campo'}, 'Nombre ', nom), h('label', {class: 'ag-campo'}, 'Color de la nebulosa ', col)),
        h('footer', {}, h('button', {class: 'btn', type: 'button', text: 'Cancelar', onclick: cerrar}), h('button', {class: 'btn pri', type: 'button', text: g ? 'Guardar' : 'Crear', onclick: ok})));
    });
  }
  async function quitarGrupo(g) {
    if (!await confirmar('Quitar grupo', `Los sistemas de «${g.nombre}» quedan sueltos; no se borra ningún sistema.`, 'Quitar grupo')) return;
    grupos.lista = grupos.lista.filter(x => x !== g);
    for (const [s, id] of Object.entries(grupos.de)) if (id === g.id) delete grupos.de[s];
    guardarGrupos();
  }
  const grupoDe = s => grupos?.lista.find(g => g.id === grupos.de[s.id]) ?? null;
  /** Selector de grupo de una tarjeta. */
  function selectorGrupo(s) {
    const sel = h('select', {class: 'ag-grupo-sel', 'aria-label': `Grupo de ${s.nombre}`},
      h('option', {value: '', text: 'Sin grupo'}), ...grupos.lista.map(g => h('option', {value: g.id, text: g.nombre})), h('option', {value: '+', text: 'Nuevo grupo…'}));
    sel.value = grupoDe(s)?.id ?? '';
    sel.addEventListener('change', () => {
      if (sel.value === '+') { sel.value = grupoDe(s)?.id ?? ''; editarGrupo(); return; }
      if (sel.value) grupos.de[s.id] = sel.value; else delete grupos.de[s.id];
      guardarGrupos();
    });
    return sel;
  }
  let datos = {sistemas: [], modelos: [], max_activos: 3, max_ordenes: 8}, reloj = 0, pedido = 0, oyente = null;
  // Lince del servidor (túnel SSH): sus sesiones salen aquí y se abren en esta misma ventana. En esa página (puerto 7880), «Tu PC».
  const EN_SERVIDOR = location.port === '7880';
  let remoto = null, relojRemoto = 0;
  async function cargarRemoto() {
    clearTimeout(relojRemoto);
    if (EN_SERVIDOR) return;
    try { remoto = await pedir('GET', '/api/servidor-remoto/sesiones'); } catch { remoto = null; }
    pintar();
    if (remoto?.configurado) relojRemoto = setTimeout(() => { if (visible()) cargarRemoto(); }, remoto.disponible ? 15000 : 3000);
  }
  async function irServidor(sesion = null) {
    avisar('Abriendo el Lince del servidor…');
    try {
      const {url} = await pedir('POST', '/api/servidor-remoto/abrir');
      location.href = sesion ? `${url}?sesion=${encodeURIComponent(sesion)}` : url;
    } catch (e) { avisar(e.message); }
  }
  /** ⇄: copia el proyecto al otro equipo (sin node_modules, target ni dist) y abre allá su sesión. Pisa archivos iguales, no borra. */
  let migrando = false;
  async function migrar(haciaPc, id, nombre) {
    if (migrando) return;
    const donde = haciaPc ? 'tu PC' : 'el servidor';
    if (!await confirmar(haciaPc ? 'Traer al PC' : 'Llevar al servidor', `Se copia el proyecto de «${nombre}» a ${donde} y se abre allá una sesión. Los archivos con el mismo nombre se reemplazan; no se borra nada. La conversación no viaja, solo los archivos.`, haciaPc ? 'Traer' : 'Llevar')) return;
    migrando = true; avisar(`Copiando «${nombre}» a ${donde}…`);
    try {
      if (haciaPc) {
        const {carpeta} = await pedir('POST', '/api/servidor-remoto/traer', {sesion: id});
        const s = await pedir('POST', '/api/sesiones', {carpeta});
        location.href = `/?sesion=${encodeURIComponent(s.id)}`;
      } else {
        const {url} = await pedir('POST', '/api/servidor-remoto/llevar', {sesion: id});
        location.href = url;
      }
    } catch (e) { avisar(e.datos?.error ?? e.message); } finally { migrando = false; }
  }
  const botonMigrar = (haciaPc, id, nombre) => h('button', {class: 'ag-migrar', type: 'button', text: '⇄', title: haciaPc ? 'Traer este proyecto al PC' : 'Llevar este proyecto al servidor',
    'aria-label': `${haciaPc ? 'Traer al PC' : 'Llevar al servidor'}: ${nombre}`, onclick: () => migrar(haciaPc, id, nombre)});
  /** La lista del otro equipo: en el PC, las sesiones y sistemas del servidor; en el servidor, la vuelta al PC. */
  function bloqueRemoto() {
    const fila = (nombre, fase, onclick, title, extra = null) => h('li', {class: 'ag-sis ag-remota', 'data-fase': fase === 'trabajando' ? 'corriendo' : 'listo'},
      h('div', {class: 'ag-cab'}, h('span', {class: 'ag-pt', 'aria-hidden': 'true'}),
        h('button', {class: 'ag-nom', type: 'button', text: nombre, title, onclick}), h('span', {class: 'ag-fase', text: fase}), extra));
    const titulo = (t, marca) => h('h3', {class: 'ag-titulo'}, t, ' ', h('span', {class: 'ag-equipo', text: marca}));
    if (EN_SERVIDOR) return [titulo('Tu PC', 'PC'), h('ul', {class: 'ag-lista'}, fila('Sesiones del PC', 'volver', () => { location.href = 'http://127.0.0.1:7878/'; }, 'Vuelve al Lince de tu PC en esta ventana'))];
    if (!remoto?.configurado) return [];
    const cab = titulo('En el servidor', 'Servidor');
    if (!remoto.disponible) return [cab, h('p', {class: 'ag-vacio', text: remoto.error ?? (remoto.conectando ? 'Conectando con el servidor…' : 'El servidor no responde.')})];
    const sis = (remoto.sistemas ?? []).filter(s => s.fase !== 'archivado');
    return [cab, h('ul', {class: 'ag-lista'},
      ...(remoto.sesiones ?? []).map(s => fila(s.nombre, s.ocupado ? 'trabajando' : 'en reposo', () => irServidor(s.id), 'Abrir esta sesión del servidor en esta ventana', botonMigrar(true, s.id, s.nombre))),
      ...sis.map(s => fila(s.nombre, FASES[s.fase] ?? s.fase, () => irServidor(), 'Sistema del servidor: se abre el Lince del servidor')))];
  }
  const abiertos = new Set(), notas = new Map(), bitacoras = new Map();
  // Tarjetas abiertas o minimizadas (v29), recordadas entre sesiones. La clave «*» cambia el valor por defecto (las pruebas la usan).
  let desplegadas;
  try { desplegadas = new Map(Object.entries(JSON.parse(localStorage.getItem('lince.sistemas-abiertos')) ?? {})); } catch { desplegadas = new Map(); }
  const guardarDesplegadas = () => { try { localStorage.setItem('lince.sistemas-abiertos', JSON.stringify(Object.fromEntries(desplegadas))); } catch { /* sin almacenamiento */ } };

  async function cargar() {
    const n = ++pedido;
    try {
      const d = await pedir('GET', '/api/sistemas');
      if (n !== pedido) return; // llegó otra carga más nueva
      datos = d; sembrar(); pintar(); oyente?.(datos.sistemas);
      if (n === 1 || !relojRemoto) cargarRemoto();
    } catch (e) { if (n === pedido) caja.replaceChildren(h('p', {class: 'ag-vacio', text: `No se pudieron leer los sistemas: ${e.message}`})); }
  }
  /** Algo cambió en el servidor: se relee (agrupando ráfagas). */
  function cambio() {
    clearTimeout(reloj);
    reloj = setTimeout(() => { if (visible() || oyente) cargar(); }, 200);
  }

  async function accion(id, nombre, cuerpo) {
    let ok = false;
    try {
      const r = await pedir(nombre === 'eliminar' ? 'DELETE' : 'POST', `/api/sistemas/${id}${nombre === 'eliminar' ? '' : `/${nombre}`}`, cuerpo);
      for (const a of r.avisos ?? []) avisar(a);
      ok = true;
    } catch (e) { avisar(e.message); }
    cargar();
    return ok;
  }
  /** Lanzar o reanudar. Si no podría escribir, Lince pregunta en vez de degradarlo en silencio. `true`: ya está corriendo. */
  async function arrancar(s, nombre, cuerpo = {}) {
    const naciendo = nombre === 'lanzar' && s.fase === 'propuesto';
    if (naciendo) antesDeLanzar?.(s.id, true);
    try {
      const r = await pedir('POST', `/api/sistemas/${s.id}/${nombre}`, cuerpo);
      for (const a of r.avisos ?? []) avisar(a);
      notas.delete(s.id); cargar();
      return !cuerpo.esperar;
    } catch (e) {
      if (naciendo) antesDeLanzar?.(s.id, false);
      if (e.estado !== 409 || !e.datos?.confirmar) {
        // Un lanzamiento que falla no puede irse en un aviso fugaz: se muestra la causa entera.
        if (nombre === 'lanzar' || nombre === 'tarea') fallo(s, nombre, e); else avisar(e.message);
        cargar(); return false;
      }
      abrirModal('Antes de lanzar', (m, cerrar) => {
        const ir = extra => async () => { cerrar(); if (await arrancar(s, nombre, {...cuerpo, ...extra}) && naciendo) alLanzar(s.id); };
        const b = (texto, alPulsar, clase = '') => h('button', {class: `btn ${clase}`, type: 'button', text: texto, onclick: alPulsar});
        m.append(h('div', {class: 'cuerpo'}, h('p', {text: `${e.datos.confirmar}\n\nEn solo lectura puede investigar y proponer, pero no cambiará archivos.`})),
          h('footer', {}, b('Cancelar', cerrar), ...(e.datos.puede_esperar ? [b('Esperar', ir({esperar: true}))] : []), b('Seguir en solo lectura', ir({solo_lectura: true}), 'pri')));
      });
      return false;
    }
  }

  /** La causa completa del servidor, en un modal: el error no se va solo como un aviso. */
  function fallo(s, nombre, e) {
    const causa = [e.datos?.error, e.datos?.detalle].find(x => typeof x === 'string' && x.trim()) || e.texto || e.message;
    abrirModal(nombre === 'tarea' ? `No se pudo enviar la tarea a «${s.nombre}»` : `No se pudo lanzar «${s.nombre}»`, (m, cerrar) => {
      m.append(h('div', {class: 'cuerpo'}, h('pre', {class: 'ag-pre', text: causa})),
        h('footer', {}, h('button', {class: 'btn pri', type: 'button', text: 'Cerrar', onclick: cerrar})));
    });
  }

  /** Antes de revertir: qué se deshace, qué cambió después (lo tuyo también se va) y dónde queda la copia. */
  async function revertirConAviso(s) {
    // En copia aparte no se ha tocado nada tuyo: descartar es tirar la copia.
    if (s.worktree) return confirmar('Descartar cambios', `Se tira la copia donde trabajó «${s.nombre}». Tu carpeta no ha cambiado.`, 'Descartar');
    let p;
    try { p = await pedir('GET', `/api/sistemas/${s.id}/plan-revertir`); } catch (e) { avisar(e.message); return false; }
    const lista = a => a.slice(0, 15).map(r => `• ${r}`).join('\n') + (a.length > 15 ? `\n… y ${a.length - 15} más` : '');
    return confirmar('Revertir cambios', [
      `Deshace ${p.archivos.length} archivo(s) que cambiaron las órdenes de «${s.nombre}»:\n${lista(p.archivos)}`,
      p.posteriores.length ? `⚠ Estos cambiaron DESPUÉS del sistema; lo que hayas hecho en ellos también se deshace:\n${lista(p.posteriores)}` : '',
      `Antes de revertir guardo una copia en ${p.copia} (repo de ${s.contrato.carpeta}). Para recuperar un archivo: git checkout <copia> -- <ruta>`,
    ].filter(Boolean).join('\n\n'), 'Revertir');
  }
  const boton = (texto, alPulsar, clase = '') => h('button', {class: `btn peq ${clase}`, type: 'button', text: texto, onclick: alPulsar});

  /* Chequeo del entorno: se pide una vez por fase y se recuerda (sin datos = la ruta no responde). */
  const chequeos = new Map(), pidiendo = new Set();
  const estadoChequeo = s => { const c = chequeos.get(s.id); return c && c.fase === s.fase ? c : null; };

  function pedirChequeo(s) {
    if (!CHEQUEO.includes(s.fase) || estadoChequeo(s) || pidiendo.has(s.id)) return;
    const fase = s.fase;
    pidiendo.add(s.id);
    pedir('GET', `/api/sistemas/${s.id}/chequeo`).then(d => {
      chequeos.set(s.id, {fase, datos: d && Array.isArray(d.items) && typeof d.ok === 'boolean' ? d : null});
    }).catch(() => chequeos.set(s.id, {fase, datos: null}))
      .finally(() => { pidiendo.delete(s.id); actualizarChequeo(s.id); });
  }

  /** Sin repintar la lista: rellena el bloque del chequeo y ajusta el botón de lanzar. */
  function actualizarChequeo(id) {
    const li = caja.querySelector(`.ag-sis[data-id="${CSS.escape(id)}"]`), s = datos.sistemas.find(x => x.id === id);
    if (!li) { if (visible()) pintar(); return; }
    if (!s) return;
    const c = li.querySelector('.ag-cheq');
    if (c) pintarChequeo(s, c);
    const b = li.querySelector('[data-lanzar]');
    if (b) bloquear(s, b);
  }

  function pintarChequeo(s, cont) {
    const d = estadoChequeo(s)?.datos;
    if (!d) { cont.replaceChildren(); return; }
    const modo = d.modo === 'carpeta' ? 'Trabaja en tu carpeta (solo el texto se puede revertir)'
      : d.modo === 'copia' ? 'Trabaja en una copia aparte' : '';
    const marca = it => !it.ok ? 'falla' : it.aviso ? 'aviso' : 'ok';
    const revisar = boton('Revisar de nuevo', () => {
      chequeos.delete(s.id);
      cont.replaceChildren(h('p', {class: 'ag-motivo', text: 'Revisando…'}));
      pedirChequeo(s);
    });
    cont.replaceChildren(
      h('div', {class: 'ag-cheq-cab'}, h('span', {class: 'ag-cheq-modo', text: modo}), revisar),
      h('ul', {}, ...d.items.map(x => {
        const it = x && typeof x === 'object' ? x : {}, m = marca(it);
        return h('li', {}, h('span', {class: 'ag-cheq-m', 'data-m': m, text: m}),
          h('span', {class: 'ag-cheq-t'}, h('b', {text: it.nombre || 'ítem'}),
            ...(it.detalle ? [h('span', {text: it.detalle})] : []),
            ...(m === 'ok' || !it.solucion ? [] : [h('span', {class: 'ag-cheq-sol', text: `Solución: ${it.solucion}`})])));
      })));
  }

  /** Con el chequeo en rojo, Lanzar no se pulsa: el title dice qué falta. */
  function bloquear(s, b) {
    const d = estadoChequeo(s)?.datos;
    if (!d || d.ok !== false) { b.disabled = false; b.removeAttribute('title'); return; }
    const fallas = d.items.filter(i => i && !i.ok).map(i => `${i.nombre || 'ítem'}: ${i.detalle || 'sin detalle'}`);
    b.disabled = true;
    b.title = `No se puede lanzar: ${fallas.join(' · ').slice(0, 500) || 'el chequeo previo falló'}`;
  }

  /** Mientras el servidor responde, el botón queda ocupado y deshabilitado. */
  async function preparando(s, b, tarea) {
    const antes = b.textContent;
    b.disabled = true; b.textContent = 'Preparando…';
    try { return await tarea(); }
    finally {
      b.textContent = antes;
      if (b.isConnected) { b.disabled = false; if (b.dataset.lanzar !== undefined) bloquear(s, b); }
    }
  }

  function botones(s) {
    const b = [], f = s.fase;
    const revertir = () => (s.checkpoints.length || s.abierto) && b.push(boton(s.worktree ? 'Descartar cambios' : 'Revertir', async () => {
      if (await revertirConAviso(s)) accion(s.id, 'revertir');
    }));
    // Solo el primer lanzamiento se celebra: reanudar no es nacer.
    if (s.en_cola) b.push(boton('Dejar de esperar', () => accion(s.id, 'apagar')));
    else if (['propuesto', 'cumplido', 'rechazado', 'archivado'].includes(f) && !s.importado) {
      const bl = boton(f === 'propuesto' ? 'Lanzar' : 'Volver a lanzar', () => preparando(s, bl, async () => { if (await arrancar(s, 'lanzar') && f === 'propuesto') alLanzar(s.id); }), 'pri'); // la nave solo nace una vez
      bl.dataset.lanzar = '';
      bloquear(s, bl);
      b.push(bl);
    }
    if (f === 'corriendo') b.push(boton('Pausar', () => accion(s.id, 'pausar')), boton('Apagar', () => accion(s.id, 'apagar')));
    if (['pausado', 'interrumpido', 'apagado', 'error'].includes(f)) {
      if (topado(s)) b.push(boton('+15 rondas · +15 min', () => accion(s.id, 'ampliar'), 'pri'));
      else if (!s.en_cola) b.push(boton('Reanudar', () => arrancar(s, 'reanudar', {nota: notas.get(s.id) ?? ''}), 'pri'));
      revertir();
    }
    if (f === 'espera') b.push(boton('Revisar entrega', () => entrega(s), 'pri'));
    b.push(boton('Editar', () => nuevo(s, true)));
    for (const [respaldo, agente] of s.respaldos ?? []) b.push(boton(`Deshacer «${agente}»`, () => accion(s.id, 'deshacer-definicion', {respaldo})));
    if (['cumplido', 'rechazado'].includes(f)) revertir();
    if (!['corriendo', 'propuesto', 'espera', 'archivado'].includes(f)) b.push(boton('Archivar', () => accion(s.id, 'archivar')));
    if (f !== 'corriendo' && !s.importado) b.push(boton('Clonar', () => nuevo(s)));
    if (f !== 'corriendo') b.push(boton('Eliminar', async () => {
      if (await confirmar('Eliminar sistema', `Se borra «${s.nombre}» y su contrato. Los archivos que cambió se quedan como están.`, 'Eliminar')) accion(s.id, 'eliminar');
    }));
    return b;
  }

  const topado = s => !!s.presupuesto && (s.turnos >= s.presupuesto.turnos || s.activo_ms >= s.presupuesto.minutos * 60000);

  /** Lo que va pasando dentro: abierta mientras trabaja (o como la dejaste). */
  function bitacora(s) {
    const d = h('details', {class: 'ag-log'}, h('summary', {text: `Bitácora (${s.bitacora.length})`}), h('ul', {}, ...s.bitacora.slice(-12).map(l => h('li', {text: l}))));
    d.open = bitacoras.get(s.id) ?? s.fase === 'corriendo';
    d.addEventListener('toggle', () => bitacoras.set(s.id, d.open));
    return d;
  }

  function nota(s) {
    const i = h('input', {type: 'text', class: 'ag-nota', 'data-nota': s.id, placeholder: 'Nota al reanudar (opcional)', 'aria-label': `Nota al reanudar ${s.nombre}`, maxlength: '1000'});
    i.value = notas.get(s.id) ?? '';
    i.addEventListener('input', () => notas.set(s.id, i.value));
    return i;
  }

  /** Un importado listo recibe tareas desde su ficha. */
  function tarea(s) {
    const i = h('input', {type: 'text', class: 'ag-nota', 'data-nota': `t-${s.id}`, placeholder: `Tarea para ${s.nombre}`, 'aria-label': `Tarea para ${s.nombre}`, maxlength: '4000'});
    i.value = notas.get(`t-${s.id}`) ?? '';
    i.addEventListener('input', () => notas.set(`t-${s.id}`, i.value));
    const enviar = async () => { const t = i.value.trim(); if (t && await arrancar(s, 'tarea', {tarea: t})) notas.delete(`t-${s.id}`); };
    const b = boton('Enviar', () => { if (i.value.trim()) preparando(s, b, enviar); }, 'pri');
    i.addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); b.click(); } });
    return h('div', {class: 'ag-tarea'}, i, b);
  }

  /** El bloque del chequeo previo: lo pinta `pintarChequeo` cuando llega la respuesta. */
  function chequeo(s) {
    const c = h('div', {class: 'ag-cheq'});
    pintarChequeo(s, c);
    pedirChequeo(s);
    return c;
  }

  function importado(s) {
    const x = s.importado;
    const d = h('details', {class: 'ag-contrato'}, h('summary', {text: `Skills (${x.skills.length})`}), h('p', {text: x.skills.join(', ') || '—'}));
    return [h('p', {class: 'ag-motivo', text: `Importado de ${[x.claude && 'Claude', x.agy && 'Gemini (agy)'].filter(Boolean).join(' y ')} · MCP: ${x.mcp.join(', ') || 'ninguno'}`}), d,
      ...(s.tarea ? [h('p', {class: 'ag-motivo', text: `Última tarea: ${s.tarea.slice(0, 200)}`})] : []),
      ...(s.fase === 'listo' && s.entrega?.resumen ? [h('p', {class: 'ag-obj', text: s.entrega.resumen})] : []),
      ...(['listo', 'pausado', 'apagado', 'error', 'interrumpido', 'cumplido', 'rechazado'].includes(s.fase) ? [tarea(s)] : [])];
  }

  /** Mejora continua: cómo le fue a cada versión de sus definiciones y qué cambió en cada una. */
  function versiones(s) {
    const d = h('details', {class: 'ag-contrato'}, h('summary', {text: `Versiones y métricas (v${s.version ?? 0})`}),
      ...(s.resumen ?? []).map(r => h('p', {text: `v${r.version}: ${r.tareas} tarea(s) · ${r.aprobadas}/${r.revisadas} aprobadas · ${r.rondas.toFixed(1)} rondas · ${miles(r.tokens)} tokens · ${r.minutos.toFixed(1)} min`})),
      ...(s.versiones ?? []).slice(-8).map(v => h('p', {}, h('b', {text: `v${v.n} ${v.agente}: `}), v.nota || 'sin nota', ...((s.respaldos ?? []).some(([r]) => r === v.respaldo) ? [' ', boton(`Volver a v${v.n - 1}`, () => accion(s.id, 'volver-version', {version: v.n - 1}))] : []))));
    return [d, ...(s.empeora ? [h('p', {class: 'ag-aviso', text: s.empeora})] : [])];
  }

  /** Historial de entregas (aprobadas y archivadas), de la más nueva a la más vieja: clic → el disco, solo para leer. */
  // El panel se repinta con cada evento: la lista se pide una vez por estado del sistema (una entrega nueva cambia fase o próxima).
  const cacheEntregas = new Map();
  function listaEntregas(s, antes = () => {}) {
    const lista = h('div', {class: 'ag-historial'}, h('p', {class: 'cfg-nota', text: 'Leyendo…'}));
    const clave = `${s.id}:${s.fase}:${s.proxima}`;
    if (!cacheEntregas.has(clave)) { for (const k of cacheEntregas.keys()) if (k.startsWith(s.id + ':')) cacheEntregas.delete(k); cacheEntregas.set(clave, pedir('GET', `/api/sistemas/${s.id}/entregas`)); }
    const promesa = cacheEntregas.get(clave);
    promesa.catch(() => cacheEntregas.delete(clave));
    promesa.then(({entregas}) => lista.replaceChildren(...(entregas.length ? entregas.map(x => {
      const r = leerHistorial(x.texto);
      return h('button', {class: 'btn peq ag-hist', type: 'button', text: `${r.cab.fecha ?? x.archivo} · ${r.cab.decision ?? ''}`,
        onclick: () => { antes(); disco(null, {sistema: s.nombre, ...r}); }});
    }) : [h('p', {class: 'cfg-nota', text: 'Todavía ninguna: al aprobar o archivar una entrega, queda aquí.'})]))).catch(x => lista.replaceChildren(h('p', {class: 'cfg-nota', text: x.message})));
    return lista;
  }

  /** B5: buscar una palabra en todos los informes de todos los sistemas. Clic en un resultado: su disco. */
  function buscarInformes() {
    abrirModal('Buscar en los informes', (c, cerrar) => {
      const q = h('input', {type: 'search', maxlength: '200', placeholder: 'Ej.: SCADA, Oscilar, sueldo', 'aria-label': 'Palabras a buscar'});
      const res = h('div', {class: 'ag-historial ag-busca'});
      const nombre = id => datos.sistemas.find(s => s.id === id)?.nombre ?? id;
      let tm = 0, n = 0;
      const buscar = async () => {
        const mio = ++n, t = q.value.trim();
        if (!t) { res.replaceChildren(); return; }
        try {
          const {resultados} = await pedir('GET', `/api/entregas/buscar?q=${encodeURIComponent(t)}`);
          if (mio !== n) return; // llegó una búsqueda más nueva
          res.replaceChildren(...(resultados.length ? resultados.map(x => {
            const r = leerHistorial(x.texto);
            return h('button', {class: 'btn peq ag-hist', type: 'button', onclick: () => { cerrar(); disco(null, {sistema: nombre(x.id), ...r}); }},
              h('b', {text: `${nombre(x.id)} · ${r.cab.fecha ?? x.archivo}`}), h('span', {class: 'ag-busca-ext', text: x.extracto}));
          }) : [h('p', {class: 'cfg-nota', text: 'Ningún informe tiene todas esas palabras.'})]));
        } catch (e) { if (mio === n) res.replaceChildren(h('p', {class: 'cfg-nota', text: e.message})); }
      };
      q.addEventListener('input', () => { clearTimeout(tm); tm = setTimeout(buscar, 250); });
      c.append(h('div', {class: 'cuerpo'}, q, res), h('footer', {}, h('button', {class: 'btn', type: 'button', text: 'Cerrar', onclick: cerrar})));
      setTimeout(() => q.focus(), 0);
    });
  }

  /** En la tarjeta: «Informes», plegado; la lista se pide al abrirlo (y se recuerda abierto). */
  function informes(s) {
    const d = h('details', {class: 'ag-contrato ag-informes'}, h('summary', {text: 'Informes (historial de entregas)'}));
    const llenar = () => { if (d.open) d.append(listaEntregas(s)); else d.querySelector('.ag-historial')?.remove(); };
    d.open = abiertos.has(`inf-${s.id}`); llenar();
    d.addEventListener('toggle', () => { d.open ? abiertos.add(`inf-${s.id}`) : abiertos.delete(`inf-${s.id}`); llenar(); });
    return d;
  }

  function tarjeta(s) {
    const p = s.presupuesto ?? {turnos: 1, tokens: 1, minutos: 1}, min = Math.round(s.activo_ms / 60000);
    const gastado = Math.min(1, Math.max(s.turnos / p.turnos, s.tokens / p.tokens, s.activo_ms / (p.minutos * 60000)));
    const barra = h('div', {class: 'ag-barra', role: 'img', 'aria-label': `Presupuesto usado: ${Math.round(gastado * 100)} %`}, h('i'));
    barra.firstChild.style.width = `${gastado * 100}%`;
    const det = h('details', {class: 'ag-contrato'}, h('summary', {text: 'Contrato'}),
      ...[['Objetivo', s.contrato.objetivo], ['Fuera de alcance', s.contrato.fuera_de_alcance || 'todo lo que no pida el objetivo'], ['Carpeta', s.contrato.carpeta],
        ['Éxito', s.contrato.criterio_exito || 'el objetivo cumplido y verificado'], ['Escritura', s.escribe ? 'sí, solo dentro de la carpeta' : 'no (solo lectura)'],
        ['Reglas', s.rol || '—'], ...(s.importado ? [] : [['MCP', s.mcp?.length ? s.mcp.join(', ') : 'ninguno']]),
        ...(s.cada_horas ? [['Informa', `cada ${s.cada_horas % 24 ? s.cada_horas + ' h' : s.cada_horas / 24 + ' día(s)'} · próxima ${new Date(s.proxima * 1000).toLocaleString('es-CL', {dateStyle: 'short', timeStyle: 'short'})}`]] : []), ['Duración', s.permanente ? 'permanente' : 'efímero: se archiva al decidir su entrega']]
        .map(([k, v]) => h('p', {}, h('b', {text: `${k}: `}), String(v))));
    det.open = abiertos.has(s.id);
    det.addEventListener('toggle', () => det.open ? abiertos.add(s.id) : abiertos.delete(s.id));
    // v29: minimizada por defecto (solo la cabecera); abierta si espera algo de ti. Lo que eliges se recuerda.
    const abierta = desplegadas.get(s.id) ?? desplegadas.get('*') ?? ['espera', 'propuesto'].includes(s.fase);
    const plegar = h('button', {class: 'ag-plegar', type: 'button', 'aria-expanded': String(abierta), 'aria-label': `${abierta ? 'Minimizar' : 'Ver el detalle de'} ${s.nombre}`,
      title: abierta ? 'Minimizar' : 'Ver detalle', text: abierta ? '▾' : '▸', onclick: () => { desplegadas.set(s.id, !abierta); guardarDesplegadas(); pintar(); }});
    const cab = h('div', {class: 'ag-cab'}, plegar, h('span', {class: 'ag-pt', 'aria-hidden': 'true'}),
      h('button', {class: 'ag-nom', type: 'button', text: s.nombre, title: 'Ver en el universo', onclick: () => elegir(s.id)}),
      h('span', {class: 'ag-fase', text: FASES[s.fase] ?? s.fase}),
      h('button', {class: 'ag-inf-btn', type: 'button', text: 'Informes', title: 'Informes', 'aria-label': `Informes de ${s.nombre}`,
        onclick: () => { desplegadas.set(s.id, true); guardarDesplegadas(); abiertos.add(`inf-${s.id}`); pintar(); }}));
    if (!abierta) return h('li', {class: 'ag-sis ag-min', 'data-fase': s.fase, 'data-id': s.id}, cab);
    const li = h('li', {class: 'ag-sis', 'data-fase': s.fase, 'data-id': s.id, title: 'Arrástralo sobre un grupo para moverlo'},
      cab,
      h('p', {class: 'ag-obj', text: s.contrato.objetivo}),
      h('label', {class: 'ag-campo'}, 'Grupo ', selectorGrupo(s)),
      ...(s.motivo ? [h('p', {class: 'ag-motivo', text: s.motivo})] : []),
      ...(s.worktree ? [h('p', {class: 'ag-motivo', text: 'Trabaja en una copia aparte: tu carpeta no cambia hasta que apruebes.'})] : []),
      h('p', {class: 'ag-equipo', text: `Director ${s.modelo}${s.equipo.length ? ' · ' + s.equipo.map(e => `${e.nombre} (${e.modelo}${e.escribe ? ', escribe' : ''})`).join(' · ') : ' · sin equipo todavía'}`}),
      barra, h('p', {class: 'ag-gasto', text: `${s.turnos}/${p.turnos} rondas · ${miles(s.tokens)}/${miles(p.tokens)} tokens · ${min}/${p.minutos} min`}),
      ...(Object.keys(s.ordenes_sub).length ? [h('p', {class: 'ag-gasto', text: `órdenes: ${Object.entries(s.ordenes_sub).map(([id, n]) => `${id} ${n}/${s.en_carpeta ? datos.max_ordenes_medios : datos.max_ordenes}`).join(' · ')}`})] : []),
      det, informes(s), ...(s.importado ? importado(s) : []), ...(s.resumen?.length || s.versiones?.length ? versiones(s) : []), ...(s.bitacora.length ? [bitacora(s)] : []),
      ...(['pausado', 'interrumpido', 'apagado', 'error'].includes(s.fase) && !topado(s) ? [nota(s)] : []),
      ...(CHEQUEO.includes(s.fase) ? [chequeo(s)] : []),
      h('div', {class: 'ag-botones'}, ...botones(s)));
    arrastrable(li, s);
    return li;
  }

  /* Arrastrar una tarjeta a un grupo (o fuera de todos). Con eventos de puntero: el arrastre nativo de archivos de la ventana
     anula el drag & drop de HTML5. */
  function arrastrable(li, s) {
    li.addEventListener('pointerdown', ev => {
      if (ev.button !== 0 || ev.target.closest('button,input,select,textarea,a,label,summary')) return;
      const x0 = ev.clientX, y0 = ev.clientY; let activo = false, destino = null;
      const marcar = d => { caja.querySelectorAll('.ag-soltar').forEach(x => x.classList.remove('ag-soltar')); d?.classList.add('ag-soltar'); };
      const mover = e => {
        if (!activo && Math.hypot(e.clientX - x0, e.clientY - y0) < 6) return;
        if (!activo) getSelection()?.removeAllRanges();
        activo = true; li.classList.add('arr'); e.preventDefault();
        destino = document.elementFromPoint(e.clientX, e.clientY)?.closest('[data-grupo]') ?? null;
        marcar(destino);
      };
      const fin = e => {
        removeEventListener('pointermove', mover); removeEventListener('pointerup', fin); removeEventListener('pointercancel', fin);
        li.classList.remove('arr'); marcar(null);
        if (e.type !== 'pointerup' || !activo || !destino) return;
        const g = destino.dataset.grupo;
        if ((grupos.de[s.id] ?? '') === g) return;
        if (g) grupos.de[s.id] = g; else delete grupos.de[s.id];
        guardarGrupos();
      };
      addEventListener('pointermove', mover); addEventListener('pointerup', fin); addEventListener('pointercancel', fin);
    });
  }

  function pintar() {
    const vivos = datos.sistemas.filter(s => s.fase !== 'archivado'), archivados = datos.sistemas.filter(s => s.fase === 'archivado');
    const corriendo = datos.sistemas.filter(s => s.fase === 'corriendo').length;
    const cab = h('div', {class: 'mcp-cab'}, h('span', {text: `${corriendo}/${datos.max_activos} trabajando`}),
      h('div', {class: 'ag-botones'}, ...(corriendo ? [boton('Apagar todos', async () => {
        try { await pedir('POST', '/api/sistemas/apagar'); } catch (e) { avisar(e.message); }
        cargar();
      })] : []), boton('Buscar…', buscarInformes), boton('Grupo…', () => editarGrupo()), boton('Importar…', importar), boton('Nuevo', () => nuevo(), 'pri')));
    const archivo = h('details', {class: 'ag-archivo'}, h('summary', {text: `Archivados (${archivados.length})`}), h('ul', {class: 'ag-lista'}, ...archivados.map(tarjeta)));
    archivo.open = abiertos.has('archivo');
    archivo.addEventListener('toggle', () => archivo.open ? abiertos.add('archivo') : abiertos.delete('archivo'));
    // Arriba, los sistemas directores: uno por chat (pestaña). Clic: ir a esa pestaña y a su sistema.
    const directores = h('ul', {class: 'ag-lista'}, ...chats().map(c => h('li', {class: 'ag-sis' + (c.activa ? ' ag-activa' : ''), 'data-fase': c.ocupada ? 'corriendo' : 'listo'},
      h('div', {class: 'ag-cab'}, h('span', {class: 'ag-pt', 'aria-hidden': 'true'}),
        h('button', {class: 'ag-nom', type: 'button', text: c.nombre, title: c.activa ? 'Pestaña visible: centrar su sistema' : 'Ir a esta pestaña', onclick: () => c.activa ? elegir('principal') : irAChat(c.id)}),
        h('span', {class: 'ag-fase', text: c.ocupada ? 'trabajando' : c.activa ? 'visible' : 'en reposo'}), remoto?.disponible && !EN_SERVIDOR ? botonMigrar(false, c.id, c.nombre) : null))));
    // Abajo, los sistemas agénticos: primero los grupos (con su color) y luego los sueltos.
    const tarjetas = lista => h('ul', {class: 'ag-lista'}, ...[...lista].reverse().map(tarjeta));
    const bloques = grupos.lista.map(g => {
      const miembros = vivos.filter(s => grupos.de[s.id] === g.id);
      const pt = h('span', {class: 'ag-grupo-pt', 'aria-hidden': 'true'}); pt.style.background = g.color;
      const sec = h('section', {class: 'ag-grupo', 'aria-label': `Grupo ${g.nombre}`, 'data-grupo': g.id},
        h('div', {class: 'ag-grupo-cab'}, pt, h('b', {text: g.nombre}), h('span', {class: 'ag-fase', text: `${miembros.length} ${miembros.length === 1 ? 'sistema' : 'sistemas'}`}),
          h('div', {class: 'ag-botones'}, boton('Editar', () => editarGrupo(g)), boton('Quitar', () => quitarGrupo(g)))),
        miembros.length ? tarjetas(miembros) : h('p', {class: 'ag-vacio', text: 'Sin sistemas: arrastra aquí la tarjeta de un sistema.'}));
      sec.style.setProperty('--g', g.color);
      return sec;
    });
    const sueltos = vivos.filter(s => !grupoDe(s));
    const marca = h('input', {type: 'checkbox'}); marca.checked = verArchivados;
    marca.addEventListener('change', () => { verArchivados = marca.checked; try { localStorage.setItem('lince.ver-archivados', verArchivados ? '1' : '0'); } catch { /* idem */ } alVerArchivados?.(); });
    // Repintar no puede quitarte el cursor mientras escribes una nota.
    const escribiendo = document.activeElement?.dataset?.nota, cursor = document.activeElement?.selectionStart;
    caja.replaceChildren(h('h3', {class: 'ag-titulo', text: EN_SERVIDOR ? 'Directores del servidor' : 'Directores (uno por chat)'}), directores, ...bloqueRemoto(),
      h('h3', {class: 'ag-titulo', text: 'Sistemas agénticos'}), cab, ...bloques,
      ...(sueltos.length ? [h('div', {class: 'ag-sueltos', 'data-grupo': ''}, tarjetas(sueltos))]
        : vivos.length ? (grupos.lista.length ? [h('p', {class: 'ag-vacio ag-sueltos', 'data-grupo': '', text: 'Suelta aquí para sacar un sistema de su grupo.'})] : [])
          : [h('p', {class: 'ag-vacio', text: 'Aún no hay sistemas. Pídele al Director «crea un agente director que se encargue de…» o pulsa «Nuevo».'})]),
      ...(archivados.length ? [archivo, h('label', {class: 'ag-ver'}, marca, ' Ver archivados en el mapa')] : []));
    const otra = escribiendo && caja.querySelector(`[data-nota="${CSS.escape(escribiendo)}"]`);
    if (otra) { otra.focus(); otra.setSelectionRange(cursor, cursor); }
  }

  function entrega(s) {
    const e = s.entrega ?? {resumen: '', archivos: [], evidencia: ''};
    // Un informe (sin archivos cambiados) se lee en el disco de oro; los que cambian código, aquí, con revertir a mano.
    if (!e.archivos.length) { disco(s.id); return; }
    abrirModal(`Entrega de «${s.nombre}»`, (m, cerrar) => {
      const diffs = h('div', {class: 'ag-diffs'}, h('p', {class: 'cfg-nota', text: 'Calculando el diff…'}));
      const decidir = (nombre, cuerpo) => () => { cerrar(); accion(s.id, nombre, cuerpo); };
      m.append(h('div', {class: 'cuerpo'},
        ...(e.evidencia ? [] : [h('p', {class: 'ag-aviso', role: 'alert', text: '⚠ Sin tests: Lince no pudo correr ninguno. Compruébalo antes de aprobar.'})]),
        md(e.resumen || 'El director no dejó resumen.'),
        h('h4', {text: `Archivos cambiados (${e.archivos.length}), según Lince`}),
        e.archivos.length ? diffs : h('p', {class: 'cfg-nota', text: 'Ninguno.'}),
        ...(e.evidencia ? [h('h4', {text: 'Tests'}), h('pre', {class: 'ag-pre', text: e.evidencia})] : [])),
      h('footer', {},
        ...(e.archivos.length && !s.worktree ? [h('button', {class: 'btn', type: 'button', text: 'Rechazar y revertir', onclick: async () => {
          if (await revertirConAviso(s)) accion(s.id, 'rechazar', {revertir: true});
        }})] : []),
        h('button', {class: 'btn', type: 'button', text: s.worktree ? 'Rechazar y descartar' : 'Rechazar', onclick: decidir('rechazar')}),
        h('button', {class: 'btn pri', type: 'button', text: s.worktree ? 'Aprobar e integrar' : 'Aprobar', onclick: decidir('aprobar')})));
      if (!e.archivos.length) return;
      pedir('GET', `/api/sistemas/${s.id}/diff`).then(({archivos}) => {
        // El diff NETO (desde el lanzamiento), un bloque plegable por archivo; sin foto de partida, al menos la lista.
        diffs.replaceChildren(...(archivos.length ? archivos.map(a => {
          const d = h('details', {}, h('summary', {text: `${a.estado} ${a.ruta}  +${a.mas} −${a.menos}`}), h('pre', {class: 'ag-pre', text: a.diff || '(binario o sin diferencias)'}));
          d.open = archivos.length === 1;
          return d;
        }) : [h('pre', {class: 'ag-pre', text: e.archivos.join('\n')})]));
      }).catch(x => diffs.replaceChildren(h('p', {class: 'cfg-nota', text: x.message})));
    });
  }

  /** Los agentes que ya tienes instalados en Claude o agy: se importan con un clic. */
  async function importar() {
    if (!datos.modelos.length) await cargar();
    let lista = [];
    try { lista = (await pedir('GET', '/api/importables')).agentes; } catch (e) { avisar(e.message); return; }
    abrirModal('Importar agente', (m, cerrar) => {
      const cual = h('select', {}, ...lista.map(a => h('option', {value: a.nombre, text: `${a.nombre}${a.subagentes.length ? ` · ${a.subagentes.length} subagentes` : ''}`})));
      const modelo = h('select', {}, h('option', {value: '', text: 'Según dónde esté definido'}), ...datos.modelos.filter(x => x.puede_dirigir).map(x => h('option', {value: x.id, text: x.nombre})));
      const carpeta = h('input', {type: 'text', spellcheck: 'false', placeholder: 'vacía = la carpeta de la pestaña'}), escribe = h('input', {type: 'checkbox'});
      escribe.checked = true;
      const ficha = h('p', {class: 'cfg-nota'}), aviso = h('p', {class: 'cfg-nota', role: 'status'});
      const pintarFicha = () => {
        const a = lista.find(x => x.nombre === cual.value);
        ficha.textContent = a ? `${a.descripcion.slice(0, 300)}\n${[a.claude && 'Claude', a.agy && 'agy'].filter(Boolean).join(' y ')} · equipo: ${a.subagentes.map(x => x.nombre).join(', ') || a.nombre} · MCP: ${a.mcp.join(', ') || 'ninguno'} · ${a.skills.length} skills` : 'No hay agentes instalados.';
      };
      cual.addEventListener('change', pintarFicha); pintarFicha();
      const campo = (etiqueta, c, id) => { c.id = id; return h('div', {class: 'cfg-campo'}, h('label', {for: id, text: etiqueta}), c); };
      const crear = async () => {
        try {
          await pedir('POST', '/api/sistemas/importar', {sesion: sesionActiva(), nombre: cual.value, modelo: modelo.value || null, carpeta: carpeta.value, escribe: escribe.checked});
          cerrar(); cargar();
        } catch (e) { aviso.textContent = e.message; }
      };
      m.append(h('div', {class: 'cuerpo ag-form'}, campo('Agente', cual, 'ag-i-agente'), ficha, campo('Modelo', modelo, 'ag-i-modelo'), campo('Carpeta donde trabaja', carpeta, 'ag-i-carpeta'),
        h('label', {class: 'ag-marca'}, escribe, ' Puede cambiar archivos (en una copia, hasta que apruebes)'), aviso),
      h('footer', {}, h('button', {class: 'btn', type: 'button', text: 'Cancelar', onclick: cerrar}), h('button', {class: 'btn pri', type: 'button', text: 'Importar', onclick: crear})));
    });
  }

  /** Formulario de un sistema: nuevo, clonado de `base` o, con `editar`, cambiando `base`. */
  async function nuevo(base, editar = false) {
    if (!datos.modelos.length) await cargar();
    abrirModal(editar ? `Editar «${base.nombre}»` : base ? `Clonar «${base.nombre}»` : 'Nuevo sistema', (m, cerrar) => {
      const texto = (props = {}) => h('input', {type: 'text', spellcheck: 'false', ...props});
      const area = () => h('textarea', {rows: '3'});
      const opciones = (lista, vacia) => h('select', {}, h('option', {value: '', text: vacia}), ...lista.map(x => h('option', {value: x.id, text: x.nombre})));
      const nombre = texto({maxlength: '40'}), objetivo = area(), carpeta = texto({placeholder: 'vacía = toda la carpeta de la pestaña'}), fuera = texto(), exito = texto(), rol = area();
      const modelo = opciones(datos.modelos.filter(x => x.puede_dirigir), 'El mismo del Director');
      const escribe = h('input', {type: 'checkbox'}), permanente = h('input', {type: 'checkbox'});
      const aviso = h('p', {class: 'cfg-nota', role: 'status'});
      const campo = (etiqueta, c, id) => { c.id = id; return h('div', {class: 'cfg-campo'}, h('label', {for: id, text: etiqueta}), c); };
      const marca = (etiqueta, c) => h('label', {class: 'ag-marca'}, c, ` ${etiqueta}`);
      const equipo = h('div', {class: 'ag-equipo-form'});
      const filas = () => [...equipo.children];
      const otro = (sub = {}) => {
        if (filas().length >= 6) return;
        const n = texto({placeholder: 'Nombre', 'aria-label': 'Nombre del subagente', maxlength: '32'}), md = opciones(datos.modelos, 'Modelo barato (automático)');
        const w = h('input', {type: 'checkbox'});
        md.setAttribute('aria-label', 'Modelo del subagente');
        n.value = sub.nombre ?? ''; md.value = sub.modelo ?? ''; w.checked = !!sub.escribe;
        const fila = h('div', {class: 'ag-fila'}, n, md, marca('escribe', w), h('button', {class: 'btn peq', type: 'button', text: '×', 'aria-label': 'Quitar subagente', onclick: () => fila.remove()}));
        fila.valor = () => ({nombre: n.value, modelo: md.value || null, escribe: w.checked, rol: sub.rol ?? ''});
        fila.antes = sub.id ?? null;
        if (editar && sub.id) { n.disabled = true; w.disabled = true; }
        equipo.append(fila);
      };
      // MCP registrados en Lince: los marcados los reciben todos sus subagentes.
      // En uno importado, solo quien produce; los de un plugin no se tocan.
      const conMcp = (!base?.importado || (editar && !base.importado.mcp_config)) && (datos.mcp ?? []).length, mcpDe = base?.importado?.mcp ?? base?.mcp ?? [];
      const mcps = conMcp ? datos.mcp.map(x => { const c = h('input', {type: 'checkbox', value: x}); c.checked = mcpDe.includes(x); return c; }) : [];
      const mcpElegidos = () => [...mcpDe.filter(x => !(datos.mcp ?? []).includes(x)), ...mcps.filter(c => c.checked).map(c => c.value)]; // los suyos sin registrar se conservan
      // Relanzarlo solo: horas entre lanzamientos (0 = nunca). Solo cuando terminó; nunca si espera por ti.
      const cada = h('select', {}, ...[[0, 'Nunca'], [24, 'Cada día'], [72, 'Cada 3 días'], [168, 'Cada semana'], [336, 'Cada 2 semanas'], [720, 'Cada mes (30 días)']]
        .map(([v, t]) => h('option', {value: String(v), text: t})));
      if (base?.cada_horas && ![...cada.options].some(o => o.value === String(base.cada_horas))) cada.append(h('option', {value: String(base.cada_horas), text: `Cada ${base.cada_horas} h`}));
      cada.value = String(base?.cada_horas ?? 0);
      if (base) {
        nombre.value = editar ? base.nombre : `${base.nombre} 2`.slice(0, 40); nombre.disabled = editar; carpeta.disabled = editar; objetivo.value = base.contrato.objetivo; carpeta.value = base.contrato.carpeta;
        fuera.value = base.contrato.fuera_de_alcance; exito.value = base.contrato.criterio_exito; rol.value = base.rol; modelo.value = base.modelo;
        escribe.checked = base.escribe; permanente.checked = base.permanente;
        if (editar || base.equipo_fijo) base.equipo.forEach(otro);
      }
      /** Solo lo que cambió, como lo mandaría el Director. */
      const edicion = () => {
        const e = {agregar: [], quitar: [], modelos: {}}, siguen = new Set();
        for (const f of filas()) {
          const v = f.valor();
          if (!f.antes) { if (v.nombre.trim()) e.agregar.push(v); continue; }
          siguen.add(f.antes);
          const antes = base.equipo.find(x => x.id === f.antes);
          if (v.modelo && v.modelo !== antes.modelo) e.modelos[f.antes] = v.modelo;
        }
        e.quitar = base.equipo.map(x => x.id).filter(id => !siguen.has(id));
        if (modelo.value && modelo.value !== base.modelo) e.modelos.director = modelo.value;
        for (const [k, campo_, antes] of [['rol', rol, base.rol], ['objetivo', objetivo, base.contrato.objetivo], ['fuera_de_alcance', fuera, base.contrato.fuera_de_alcance], ['criterio_exito', exito, base.contrato.criterio_exito]]) {
          if (campo_.value !== antes) e[k] = campo_.value;
        }
        if (permanente.checked !== !!base.permanente) e.permanente = permanente.checked;
        if (Number(cada.value) !== (base.cada_horas ?? 0)) e.cada_horas = Number(cada.value);
        if (conMcp && mcpElegidos().sort().join() !== [...mcpDe].sort().join()) e.usar_mcp = mcpElegidos();
        return e;
      };
      const crear = async () => {
        try {
          if (editar) {
            await pedir('PUT', `/api/sistemas/${base.id}`, edicion());
            cerrar(); cargar();
            return;
          }
          const r = await pedir('POST', '/api/sistemas', {sesion: sesionActiva(), propuesta: {nombre: nombre.value, objetivo: objetivo.value, carpeta: carpeta.value, fuera_de_alcance: fuera.value,
            criterio_exito: exito.value, rol: rol.value, modelo: modelo.value || null, escribe: escribe.checked, permanente: permanente.checked,
            equipo: filas().map(f => f.valor()), mcp: mcpElegidos(), cada_horas: Number(cada.value), ...(base?.presupuesto ? {presupuesto: base.presupuesto} : {})}});
          for (const a of r.avisos ?? []) avisar(a);
          cerrar(); cargar();
        } catch (e) { aviso.textContent = e.message; }
      };
      m.append(h('div', {class: 'cuerpo ag-form'},
        campo('Nombre', nombre, 'ag-f-nombre'), campo('Objetivo', objetivo, 'ag-f-objetivo'), campo('Reglas del director (opcional)', rol, 'ag-f-rol'),
        campo('Carpeta del encargo (relativa)', carpeta, 'ag-f-carpeta'), campo('Fuera de alcance (opcional)', fuera, 'ag-f-fuera'), campo('Criterio de éxito (opcional)', exito, 'ag-f-exito'),
        campo('Modelo del director', modelo, 'ag-f-modelo'), marca('Puede cambiar archivos (solo en su carpeta)', escribe), marca('Permanente (no se archiva solo)', permanente),
        ...(base?.importado ? [] : [campo('Informe automático (otra ronda cuando decidiste la anterior)', cada, 'ag-f-cada')]),
        ...(conMcp ? [h('div', {class: 'cfg-campo'}, h('label', {text: 'Herramientas MCP para sus subagentes'}), ...mcps.map(c => marca(c.value, c)))] : []),
        h('div', {class: 'cfg-campo'}, h('label', {text: 'Subagentes (opcional: sin ninguno, los arma el director)'}), equipo, h('button', {class: 'btn peq', type: 'button', text: 'Añadir subagente', onclick: () => otro()})),
        aviso),
      h('footer', {}, h('button', {class: 'btn', type: 'button', text: 'Cancelar', onclick: cerrar}), h('button', {class: 'btn pri', type: 'button', text: editar ? 'Guardar cambios' : 'Proponer', onclick: crear})));
    });
  }

  /** El disco de oro: la entrega que trajo la Voyager, en markdown, delante del disco. Pendiente: Rechazar (otra ronda),
      Aprobar (al historial) o Archivar (a la carpeta elegida). `hist`: una entrega ya guardada, solo para leer. */
  async function disco(id, hist = null) {
    if (!hist && !datos.sistemas.length) await cargar();
    const s = hist ? null : datos.sistemas.find(x => x.id === id);
    if (!hist && !s) return;
    const e = s?.entrega ?? {resumen: '', archivos: [], evidencia: ''}, pendiente = s?.fase === 'espera';
    if (s && !pendiente) localStorage.setItem(`lince.entregaVista.${s.id}`, String(s.proxima)); // la Voyager de una ronda aprobada sola se va (ver hijos.js)
    const titulo = hist ? `Entrega de «${hist.sistema}» · ${hist.cab.fecha ?? ''} · ${hist.cab.decision ?? ''}` : `Entrega de «${s.nombre}»`;
    abrirModal(titulo, (m, cerrar) => {
      m.classList.add('disco-modal');
      const hoja = h('article', {class: 'disco-hoja'});
      if (!hist && !e.evidencia && e.archivos.length) hoja.append(h('p', {class: 'ag-aviso', role: 'alert', text: '⚠ Sin tests: Lince no pudo correr ninguno. Compruébalo antes de aprobar.'}));
      hoja.append(md(hist ? hist.cuerpo : e.resumen || 'El director no dejó resumen.'));
      if (!hist && e.archivos.length) {
        const diffs = h('div', {class: 'ag-diffs'}, h('p', {class: 'cfg-nota', text: 'Calculando el diff…'}));
        hoja.append(h('h4', {text: `Archivos cambiados (${e.archivos.length})`}), diffs);
        pedir('GET', `/api/sistemas/${s.id}/diff`).then(({archivos}) => diffs.replaceChildren(...(archivos.length ? archivos.map(a =>
          h('details', {}, h('summary', {text: `${a.estado} ${a.ruta}  +${a.mas} −${a.menos}`}), h('pre', {class: 'ag-pre', text: a.diff || '(binario o sin diferencias)'})))
          : [h('pre', {class: 'ag-pre', text: e.archivos.join('\n')})]))).catch(x => diffs.replaceChildren(h('p', {class: 'cfg-nota', text: x.message})));
      }
      if (!hist && e.evidencia) hoja.append(h('h4', {text: 'Tests'}), h('pre', {class: 'ag-pre', text: e.evidencia}));
      m.append(h('div', {class: 'disco-escena'}, h('div', {class: 'disco-giro'}, discoDeOro()), hoja));
      if (!pendiente) { m.append(h('footer', {}, h('button', {class: 'btn', type: 'button', text: 'Cerrar', onclick: cerrar}))); return; }
      const nota = h('textarea', {rows: '2', id: 'disco-nota', placeholder: 'Si la rechazas: qué debe cambiar en la nueva ronda (opcional)'});
      const carpeta = h('input', {type: 'text', id: 'disco-carpeta', spellcheck: 'false', placeholder: 'vacía = carpeta «Entregas» de tu carpeta por defecto'});
      carpeta.value = localStorage.getItem(CLAVE_CARPETA_ENTREGAS) ?? '';
      const hecho = async (nombre, cuerpo) => { if (await accion(s.id, nombre, cuerpo)) cerrar(); };
      const archivar = h('button', {class: 'btn', type: 'button', text: 'Archivar', onclick: () => {
        localStorage.setItem(CLAVE_CARPETA_ENTREGAS, carpeta.value.trim()); hecho('archivar-entrega', {carpeta: carpeta.value.trim()});
      }});
      if (s.worktree) { archivar.disabled = true; archivar.title = 'Esta entrega cambia archivos: apruébala o recházala'; }
      m.append(h('div', {class: 'cuerpo ag-form disco-opciones'},
        h('div', {class: 'cfg-campo'}, h('label', {for: 'disco-nota', text: 'Nota para la nueva ronda'}), nota),
        h('div', {class: 'cfg-campo'}, h('label', {for: 'disco-carpeta', text: 'Archivar en'}), carpeta)),
      h('footer', {},
        h('button', {class: 'btn', type: 'button', text: 'Rechazar', title: 'Se rechaza y el sistema hace otra ronda', onclick: () => hecho('otra-ronda', {nota: nota.value})}),
        archivar,
        h('button', {class: 'btn pri', type: 'button', text: 'Aprobar', title: 'Se aprueba y queda en su historial de entregas', onclick: () => hecho('aprobar')})));
    });
  }

  /** Ficha de un orbe de un sistema hijo (su director, o el subagente `subId`): quién es, qué hace y su modelo, que se puede cambiar. */
  async function fichaOrbe(sisId, subId = null) {
    if (!datos.modelos.length) await cargar();
    const s = datos.sistemas.find(x => x.id === sisId); if (!s) return;
    const sub = subId ? s.equipo.find(x => x.id === subId) : null;
    if (subId && !sub) return;
    const quien = sub ?? s;
    abrirModal(sub ? `${sub.nombre} · subagente de «${s.nombre}»` : `Director de «${s.nombre}»`, (m, cerrar) => {
      const nombreModelo = id => datos.modelos.find(x => x.id === id)?.nombre ?? id ?? '—';
      const lista = sub ? datos.modelos : datos.modelos.filter(x => x.puede_dirigir);
      const modelo = h('select', {id: 'ag-o-modelo'}, ...lista.map(x => h('option', {value: x.id, text: x.nombre})));
      if (!lista.some(x => x.id === quien.modelo)) modelo.append(h('option', {value: quien.modelo ?? '', text: nombreModelo(quien.modelo)}));
      modelo.value = quien.modelo ?? '';
      const aviso = h('p', {class: 'cfg-nota', role: 'status'});
      const dato = (k, v) => v ? [h('dt', {text: k}), h('dd', {text: v})] : [];
      const c = s.contrato ?? {};
      const guardar = h('button', {class: 'btn pri', type: 'button', text: 'Cambiar modelo', disabled: ''});
      // Historial de entregas (aprobadas y archivadas), de la más nueva a la más vieja: clic → el disco, solo para leer.
      const historial = sub ? null : listaEntregas(s, cerrar);
      modelo.addEventListener('change', () => { guardar.disabled = modelo.value === quien.modelo; });
      guardar.addEventListener('click', async () => {
        try {
          await pedir('PUT', `/api/sistemas/${s.id}`, {agregar: [], quitar: [], modelos: {[sub ? sub.id : 'director']: modelo.value}});
          avisar(`${sub ? sub.nombre : 'Director'} de «${s.nombre}» ahora usa ${nombreModelo(modelo.value)}.`);
          cerrar(); cargar();
        } catch (e) { aviso.textContent = e.message; }
      });
      m.append(h('div', {class: 'cuerpo ag-form ag-ficha-orbe'},
        h('dl', {class: 'ag-datos'},
          ...dato('Sistema', s.nombre), ...dato('Estado', FASES[s.fase] ?? s.fase), ...dato('Modelo actual', nombreModelo(quien.modelo)),
          ...dato('Puede cambiar archivos', quien.escribe ? 'sí' : 'no'), ...dato('Rol', quien.rol),
          ...(sub ? [] : [...dato('Objetivo', c.objetivo), ...dato('Carpeta', c.carpeta), ...dato('Fuera de alcance', c.fuera_de_alcance), ...dato('Criterio de éxito', c.criterio_exito),
            ...dato('Equipo', s.equipo.length ? s.equipo.map(e => `${e.nombre} (${nombreModelo(e.modelo)})`).join(' · ') : 'sin equipo todavía')])),
        h('div', {class: 'cfg-campo'}, h('label', {for: 'ag-o-modelo', text: sub ? 'Modelo del subagente' : 'Modelo del director'}), modelo),
        ...(sub ? [] : [h('h4', {text: 'Entregas guardadas'}), historial]), aviso),
      h('footer', {},
        ...(s.fase === 'espera' || s.entrega ? [h('button', {class: 'btn', type: 'button', text: s.fase === 'espera' ? 'Revisar entrega' : 'Ver última entrega', onclick: () => { cerrar(); disco(s.id); }})] : []),
        h('button', {class: 'btn', type: 'button', text: 'Ir al sistema', onclick: () => { cerrar(); elegir(s.id); }}),
        h('button', {class: 'btn', type: 'button', text: 'Editar sistema…', onclick: () => { cerrar(); nuevo(s, true); }}),
        guardar));
    });
  }

  return {cargar, cambio, fichaOrbe, disco, pintar: () => datos.sistemas.length || caja.childElementCount ? pintar() : null, sistemas: () => datos.sistemas,
    alCambiar: fn => { oyente = fn; }, verArchivados: () => verArchivados, grupos: () => grupos ?? {lista: [], de: {}}};
}
