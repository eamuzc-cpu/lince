/* Lince: dashboard. Todo texto que viene del servidor entra con textContent / setAttribute: nunca innerHTML.
   La única excepción es el Markdown, que pasa entero por DOMPurify en md.js. */
import {md} from '/md.js';
import {crearArchivos, sinCabecera, calidadDe, ORIGEN_MEMORIA, PALETA_MEMORIA} from '/constelacion3d.js';
import {crearHistorial} from '/historial3d.js';
import {crearHerramientas, ORIGEN_MCP} from '/mcp3d.js';
import {crearAgentes} from '/agentes.js';
import {crearSistemaSolar} from '/sistema-solar.js';
import {crearHijos} from '/hijos.js';
import {crearSesiones3d} from '/sesiones3d.js';
import {notasEnChat} from '/notas-chat.js';
import {crearDuelo} from '/duelo.js';
import {crearActividad} from '/actividad.js';
import {crearAsteroides} from '/asteroides.js';
import {crearMotas, glowTextura, aroTextura} from '/motas3d.js';
import {crearVisuales} from '/visuales.js';
import {crearMonitor} from '/monitor.js';
import {montarHub} from '/hub.js';
import {crearEditor} from '/editor.js';
import {crearCuotas} from '/cuotas.js';
let VIS = null; // visuales v30 (palabras, resultado flotante, larga exposición, destello, cielo, cámara directora)
const NS = 'http://www.w3.org/2000/svg';
const $ = id => document.getElementById(id);
let winReduce = false; // ¿Windows tiene apagados los «Efectos de animación»? (lo informa el servidor)
let reducir = false; // «Siempre animado» es el defecto; Windows solo cuenta si la preferencia es «Seguir a Windows»
let PREFS = null;
let ATAJOS = {izq: 'Ctrl+B', abajo: 'Ctrl+J', der: 'Ctrl+Alt+B', solo3d: 'Ctrl+.', nueva: 'Ctrl+T', cerrar: 'Ctrl+W', enviar: 'Ctrl+Enter', cine: 'Ctrl+Alt+C',
  rapido: 'Ctrl+P', buscar: 'Ctrl+Shift+F', terminal: 'Ctrl+Ñ', ia: 'Ctrl+I', ordenar: 'Alt+Shift+F'};
const AMBAR = '#E59A38', CIAN = '#4CC9B0', BERM = '#D9534F';
const BARRA = 42;

function h(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === 'class') e.className = v;
    else if (k === 'text') e.textContent = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else e.setAttribute(k, v);
  }
  e.append(...kids);
  return e;
}
function s(tag, attrs = {}, parent) {
  const e = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  if (parent) parent.append(e);
  return e;
}
const colorOk = c => /^#[0-9a-f]{3,8}$/i.test(c) ? c : '#9AA5A8';
const recortar = (t, n) => t.length > n ? t.slice(0, n) + '…' : t;
const hora = ts => new Date(ts).toLocaleTimeString('es-CL', {hour12: false});
const norm = n => n.replace(/[^A-Za-z0-9_-]/g, '_');
const ls = {
  get(k, def = null) { try { const v = localStorage.getItem(k); return v === null ? def : JSON.parse(v); } catch { return def; } },
  set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* sin almacenamiento: no se recuerda */ } },
  del(k) { try { localStorage.removeItem(k); } catch { /* idem */ } },
};

/* ---------- esqueletos: la forma de cada zona mientras llegan sus datos ---------- */
const ANCHOS = [72, 54, 86, 40, 66, 80, 48, 60];
function esqueleto(clase, n) {
  return h('div', {class: clase, 'aria-hidden': 'true'}, ...Array.from({length: n}, (_, i) => {
    const e = h('i', {class: 'esq'}); e.style.width = ANCHOS[i % ANCHOS.length] + '%'; return e;
  }));
}
const mientras = (cont, n = 6) => { if (!cont.childElementCount) cont.append(h('li', {'aria-hidden': 'true'}, esqueleto('esq-filas', n))); };

/* ---------- estado del cliente ---------- */
const cfg = { director: null, directorModelo: null, agentes: [], modelos: [], porId: new Map(), carpetaDefecto: '' };
const sesiones = new Map();        // id -> {id, nombre, carpeta, S, es}
let activa = null;                 // sesión visible
let S = nuevoEstado();             // estado de la sesión visible (o de la que se está procesando)
function nuevoEstado() {
  return { est: new Map(), logs: new Map(), ordenes: new Map(), enVuelo: new Map(), usos: new Map(), chat: [],
           avisos: [], cargado: false, cola: [], parcial: '', hayAntes: false, primerN: null, cuentaDe: new Map(), hechos: [], recientes: new Set(), memCosto: null, sel: null, filtro: null, doc: null, sucio: true,
           dev: null, gasto: null, toques: new Map(), abiertas: new Set(), rutas: new Set(), pruebas: new Map(), devDet: undefined, devForm: null, devUlt: null, devPath: null, sels: [], pvModo: false, pvMsg: '', pvEstadoSel: '', vista: null };
}
const esActiva = () => !!activa && S === activa.S;
const nombre = id => cfg.porId.get(id)?.nombre ?? id;
const url = p => `/api/sesiones/${activa.id}${p}`;
const OCUPADOS = new Set(['pensando', 'trabajando', 'esperando', 'necesita_ayuda']);
const ocupada = o => [...o.S.est.values()].some(e => OCUPADOS.has(e));

const MSG = {
  pensando: ['activo', 'activo'], trabajando: ['activo', 'activo'],
  inactivo: ['descansando', 'descansando'], listo: ['descansando', 'descansando'],
  fallo: ['con error', 'error'], necesita_ayuda: ['necesita ayuda', 'ayuda'], esperando: ['esperando', 'esperando']
};
const msgEstado = e => MSG[e] ?? ['descansando', 'descansando'];

/* =====================================================================
   CAJONES ACOPLADOS A LAS ORILLAS (izquierda, derecha, abajo).
   Cada cajón tiene hasta 2 ranuras (apiladas, o lado a lado abajo); cada ranura, pestañas de módulos.
   El mapa 3D ocupa siempre lo que queda libre en el centro.
   ===================================================================== */
const RAIL = 28, MIN_DOCK = 180, MIN_MAPA = 320;
const MODULOS = {
  mem: {nombre: 'Memoria', cuerpo: 'm-mem'}, mcp: {nombre: 'MCP', cuerpo: 'm-mcp'},
  arch: {nombre: 'Archivos', cuerpo: 'm-arch'}, camb: {nombre: 'Cambios', cuerpo: 'm-camb'},
  chat: {nombre: 'Director', cuerpo: 'm-chat'}, insp: {nombre: 'Inspector', cuerpo: 'm-insp'}, prev: {nombre: 'Vista previa', cuerpo: 'm-preview'}, sis: {nombre: 'Sistema', cuerpo: 'm-sistema'},
  bit: {nombre: 'Bitácora', cuerpo: 'bitacora'}, hist: {nombre: 'Historial', cuerpo: 'm-hist'}, agentes: {nombre: 'Sistemas', cuerpo: 'm-agentes'},
};
const ORILLAS = ['izq', 'der', 'abajo'];
const ORILLA_NOMBRE = {izq: 'izquierdo', der: 'derecho', abajo: 'inferior'};
const defDocks = () => ({
  izq: {abierto: true, tam: 340, div: .5, slots: [{tabs: ['arch', 'mem', 'hist', 'mcp', 'agentes', 'camb'], activa: 'arch'}, {tabs: [], activa: null}]},
  der: {abierto: true, tam: 380, div: .6, slots: [{tabs: ['chat', 'prev'], activa: 'chat'}, {tabs: ['insp'], activa: 'insp'}]},
  abajo: {abierto: true, tam: 200, div: .5, slots: [{tabs: ['bit', 'sis'], activa: 'bit'}, {tabs: [], activa: null}]},
});
/** Lee el layout guardado y lo sanea: cada módulo exactamente una vez, tamaños numéricos. */
function cargarDocks() {
  const def = defDocks(), g = ls.get('lince.docks');
  if (!g || typeof g !== 'object') return def;
  const visto = new Set(), out = {};
  for (const o of ORILLAS) {
    const d = g[o], base = def[o];
    if (!d || !Array.isArray(d.slots) || d.slots.length !== 2) return def;
    out[o] = {abierto: d.abierto !== false, tam: Number.isFinite(d.tam) ? Math.max(MIN_DOCK, d.tam) : base.tam,
              div: Number.isFinite(d.div) ? Math.min(.85, Math.max(.15, d.div)) : .5, slots: []};
    for (const sl of d.slots) {
      const tabs = (Array.isArray(sl.tabs) ? sl.tabs : []).filter(id => MODULOS[id] && !visto.has(id) && visto.add(id));
      out[o].slots.push({tabs, activa: tabs.includes(sl.activa) ? sl.activa : (tabs[0] ?? null)});
    }
  }
  for (const id of Object.keys(MODULOS)) { // módulos que faltan: vuelven a su casa por defecto
    if (visto.has(id)) continue;
    const casa = ORILLAS.find(o => def[o].slots.some(sl => sl.tabs.includes(id)));
    out[casa].slots[0].tabs.push(id);
  }
  // v20.7: el orden nuevo del cajón izquierdo se aplica una vez a lo ya guardado; después manda lo que arrastres.
  if (!ls.get('lince.docks-orden')) {
    const orden = def.izq.slots[0].tabs, puesto = id => orden.includes(id) ? orden.indexOf(id) : orden.length;
    for (const sl of out.izq.slots) sl.tabs.sort((a, b) => puesto(a) - puesto(b));
  }
  return out;
}
// Vista Hub: el equipo como terminal en lugar del 3D. Mientras se ve, el bucle 3D no dibuja (la GPU descansa).
const HUB = montarHub($('hub-lienzo'), {alElegir: id => hubAbrir(id)});
function verHub(si) {
  $('hub-centro').hidden = !si; $('btn-hub').setAttribute('aria-pressed', String(si)); ls.set('lince.vista-hub', si);
  M.pausado = si;
  if (si) { const c = $('hub-centro'); c.classList.remove('enciende'); void c.offsetWidth; c.classList.add('enciende'); M.cine?.parar(); HUB.pintar(); hubFirma = ''; hubPintar(); $('hub-txt').focus(); }
}
$('btn-hub').addEventListener('click', () => verHub($('hub-centro').hidden));
// Botón «Servidor» / «Volver al PC»: cambia de equipo en ESTA ventana (el del servidor llega por un túnel SSH al puerto 7880).
const EN_SERVIDOR = location.port === '7880';
if (EN_SERVIDOR) {
  document.title = 'Lince del servidor'; document.documentElement.classList.add('en-servidor'); $('marca-servidor').hidden = false;
  $('btn-servidor').title = 'Volver al Lince de tu PC'; $('btn-servidor').setAttribute('aria-label', 'Volver al Lince de tu PC');
}
$('btn-servidor').addEventListener('click', async () => {
  if (EN_SERVIDOR) { location.href = 'http://127.0.0.1:7878/'; return; }
  const b = $('btn-servidor'); if (b.disabled) return;
  b.disabled = true; b.classList.add('piensa'); avisoFlotante('Conectando con el servidor…');
  try {
    const r = await fetch('/api/servidor-remoto/abrir', {method: 'POST'});
    const j = await r.json().catch(() => ({}));
    if (r.ok) { location.href = j.url; return; }
    avisoFlotante(j.error || `No se pudo abrir el servidor (${r.status}).`, true);
  } catch (e) { avisoFlotante(`No se pudo abrir el servidor: ${e.message}`, true); }
  b.disabled = false; b.classList.remove('piensa');
});
// Clic en el director o /chat: al chat. Clic en un agente o /agente <nombre>: su actividad. Ambos salen del Hub.
// Todo se abre dentro del Hub, en un panel de terminal: chat, lista de agentes o la actividad de uno.
let hubVer = null, hubFirma = '', hubPrev = {clave: '', n: 0};
function hubAbrir(id) { hubPanel(!id || id === cfg.director ? {tipo: 'chat'} : {tipo: 'agente', id}); }
function hubPanel(v) {
  hubVer = v; hubFirma = ''; $('hub-panel').hidden = !v;
  for (const b of $('hub-centro').querySelectorAll('.hub-barra [data-h=chat], .hub-barra [data-h=agentes]')) b.setAttribute('aria-pressed', String(b.dataset.h === v?.tipo));
  hubPintar(); HUB.pintar();
}
const ESTADO_HUB = {inactivo: '○', pensando: '◐', trabajando: '●', esperando: '◌', necesita_ayuda: '!', fallo: '✖'};
function hubPintar() {
  if (!hubVer || $('hub-centro').hidden) return;
  const box = $('hub-flujo'), v = hubVer;
  const datos = v.tipo === 'chat' ? S.chat.filter(e => e.t === 'chat' && e.texto).slice(-200)
    : v.tipo === 'agente' ? (S.logs.get(v.id) ?? []).slice(-300) : cfg.agentes;
  const firma = v.tipo + (v.id ?? '') + datos.length + (datos.at(-1)?.texto?.length ?? 0) + [...S.est.values()].join();
  if (firma === hubFirma) return; // nada nuevo: no se redibuja
  hubFirma = firma;
  const pegado = box.scrollHeight - box.scrollTop - box.clientHeight < 40, clave = v.tipo + (v.id ?? '');
  const nuevos = hubPrev.clave === clave && v.tipo !== 'agentes' ? Math.max(0, datos.length - hubPrev.n) : 0;
  hubPrev = {clave, n: datos.length};
  $('hub-form').classList.toggle('piensa', ['pensando', 'trabajando'].includes(S.est.get(cfg.director)));
  box.replaceChildren();
  if (v.tipo === 'chat') {
    $('hub-panel-tit').textContent = '┌ CHAT · director';
    for (const e of datos) box.append(h('div', {class: e.de === 'usuario' ? 'yo' : 'dir', text: (e.de === 'usuario' ? 'tú > ' : 'director > ') + e.texto}));
    if (!datos.length) box.append(h('div', {class: 'sis', text: 'Sin mensajes. Escribe abajo para hablar con el director.'}));
  } else if (v.tipo === 'agente') {
    $('hub-panel-tit').textContent = '┌ ' + (cfg.porId.get(v.id)?.nombre ?? v.id).toUpperCase() + ' · ' + (S.est.get(v.id) ?? 'inactivo');
    for (const f of datos) box.append(filaDom(f));
    if (!datos.length) box.append(h('div', {class: 'sis', text: 'Sin actividad todavía.'}));
  } else {
    $('hub-panel-tit').textContent = '┌ AGENTES';
    for (const a of datos) box.append(h('button', {type: 'button', class: 'hub-ag', onclick: () => hubAbrir(a.id),
      text: `${ESTADO_HUB[S.est.get(a.id)] ?? '○'} ${a.nombre.padEnd(16)} ${S.est.get(a.id) ?? 'inactivo'}`}));
  }
  if (nuevos) for (const el of [...box.children].slice(-nuevos)) el.classList.add('nuevo');
  if (pegado || v.tipo !== 'agente') box.scrollTop = box.scrollHeight;
}
setInterval(hubPintar, 400); // barato: compara una firma y solo redibuja si cambió
$('hub-centro').querySelector('.hub-barra').addEventListener('click', e => {
  const k = e.target.closest('[data-h]')?.dataset.h;
  if (k === '3d') verHub(false);
  else if (k === 'pausa') e.target.setAttribute('aria-pressed', String(HUB.pausar()));
  else if (k) hubPanel(hubVer?.tipo === k ? null : {tipo: k});
});
$('hub-panel').querySelector('[data-h=cerrar]').addEventListener('click', () => hubPanel(null));
const HUB_AYUDA = 'Comandos: /chat · /agentes · /agente <nombre> · /3d · /pausa · /ayuda. Lo demás va al director.';
// Desde el Hub se habla con el director igual que desde el chat (mismo envío).
$('hub-form').addEventListener('submit', e => {
  e.preventDefault();
  const i = $('hub-txt'), v = i.value.trim(); if (!v) return; i.value = '';
  const [cmd, ...resto] = v.split(/\s+/), arg = resto.join(' ').toLowerCase();
  if (cmd === '/chat') hubAbrir(null);
  else if (cmd === '/agentes') hubPanel({tipo: 'agentes'});
  else if (cmd === '/3d') verHub(false);
  else if (cmd === '/pausa') avisoFlotante(HUB.pausar() ? 'Hub en pausa.' : 'Hub en marcha.');
  else if (cmd === '/ayuda') avisoFlotante(HUB_AYUDA);
  else if (cmd === '/agente') {
    const a = cfg.agentes.find(a => a.id.toLowerCase() === arg || a.nombre.toLowerCase().startsWith(arg));
    if (arg && a) hubAbrir(a.id); else avisoFlotante('No hay un agente con ese nombre.', true);
  } else if (v.startsWith('/') && !v.includes(' ') && cmd.length < 12) avisoFlotante(HUB_AYUDA, true);
  else { $('txt').value = v; enviar(); if (!hubVer) hubPanel({tipo: 'chat'}); }
  i.focus();
});
// Esc: primero cierra el panel; con el panel cerrado, vuelve al 3D.
document.addEventListener('keydown', e => { if (e.key === 'Escape' && !$('hub-centro').hidden) { e.preventDefault(); e.stopImmediatePropagation(); if (hubVer) hubPanel(null); else verHub(false); } }, true);
// Un clic en el dibujo o en el panel no debe dejarte sin dónde escribir (salvo si seleccionas texto).
$('hub-centro').addEventListener('click', e => { if (!e.target.closest('button, input') && !getSelection().toString()) $('hub-txt').focus(); });
const AG = crearAgentes({caja: $('agentes'), h, abrirModal, confirmar, avisar: t => avisoFlotante(t, true),
  sesionActiva: () => activa?.id, visible: () => moduloVisible('agentes'), elegir: id => M.verSistema?.(id), antesDeLanzar: (id, si) => M.hijos?.reservar(id, si), alLanzar: animarLanzamiento,
  alVerArchivados: () => AG.cargar(),
  chats: () => [...sesiones.values()].map(o => ({id: o.id, nombre: o.nombre, activa: o === activa, ocupada: ocupada(o)})), irAChat: id => activar(id)});
// Lo que Lince dejó a medias al cerrarse: se ofrece reanudar o revertir en la pestaña Agentes.
fetch('/api/sistemas').then(r => r.json()).then(({sistemas}) => {
  const medias = sistemas.filter(x => x.fase === 'interrumpido');
  if (medias.length) avisoFlotante(`Quedó a medias: ${medias.map(x => x.nombre).join(', ')}. Reanuda o revierte en la pestaña Sistemas (Alt+6).`, true);
}).catch(() => {});
/** La creación de un director hijo, en la propia escena de Órbitas. En «Reducido», corte directo. */
async function animarLanzamiento(id) {
  if (!M.ok || M.lanzamiento) return;
  await AG.cargar();
  const listo = () => { M.hijos.nacerSistema(id); M.verSistema(id); };
  if (reducir) { listo(); return; }
  if (M.sector !== 'orbes') M.irASector('orbes');
  const centro = M.hijos.centro(id);
  const {crearLanzamiento} = await import('/lanzamiento.js');
  if (!centro || M.lanzamiento) { listo(); return; }
  M.vuelo = M.viaje = null; M.vista = {tipo: 'principal'};
  M.enfocar(null);
  M.lanzamiento = crearLanzamiento({THREE, camera: M.camara, controls: M.controles, lienzo: M.renderer.domElement, contenedor: $('mapa3d'), h,
    escena: M.escena, destino: centro, alNacer: () => M.hijos.nacerSistema(id, {sinLuna: true}),
    alTerminar: completo => {
      M.lanzamiento = null;
      M.hijos.nacerSistema(id);
      M.hijos.mostrarLuna(id);
      M.vista = {tipo: 'global'}; // desde donde quedó la cámara
      if (completo) M.verSistema(id); else M.verSistema('principal');
    }});
  M.efectos.lanzamiento = (M.efectos.lanzamiento ?? 0) + 1;
}
let docks = cargarDocks();
ls.set('lince.docks-orden', 1);
/** Alt+1…6: Órbitas (sin pestaña propia), las cuatro constelaciones y el universo de agentes. */
const SECTOR_TECLA = [['orbes', null], ['archivos', 'arch'], ['memoria', 'mem'], ['historial', 'hist'], ['mcp', 'mcp'], ['orbes', 'agentes']];
const teclaDe = id => { const i = SECTOR_TECLA.findIndex(x => x[1] === id); return i < 0 ? '' : ` · Alt+${i + 1}`; };
let inspVisible = false;
const dockEl = o => $('dock-' + o);
const guardarDocks = () => ls.set('lince.docks', docks);
const visibles = sl => sl.tabs.filter(id => id !== 'insp' || inspVisible);
const activaDe = sl => { const v = visibles(sl); return v.includes(sl.activa) ? sl.activa : (v[0] ?? null); };
function moduloVisible(id) {
  if (esSolo()) return false;
  return ORILLAS.some(o => docks[o].abierto && docks[o].slots.some(sl => activaDe(sl) === id));
}
const tamEfectivo = o => esSolo() ? 0 : docks[o].abierto ? docks[o].tam : RAIL;
function maxDock(o) {
  const libre = o === 'abajo' ? innerHeight - BARRA - MIN_MAPA
    : innerWidth - tamEfectivo(o === 'izq' ? 'der' : 'izq') - MIN_MAPA;
  return Math.max(MIN_DOCK, libre);
}
const VAR = {izq: '--w-izq', der: '--w-der', abajo: '--h-abajo'};
function aplicarTamanos() {
  const app = $('app');
  for (const o of ORILLAS) {
    const d = docks[o];
    app.style.setProperty(VAR[o], tamEfectivo(o) + 'px');
    dockEl(o).style.setProperty('--tam', d.tam + 'px');
    dockEl(o).classList.toggle('cerrado', !d.abierto);
    const b = $('t-' + o); if (b) b.setAttribute('aria-pressed', String(d.abierto));
  }
}
function alMostrar(id) { // carga perezosa al quedar a la vista
  if (id === 'mcp') cargarMcp(); else if (id === 'arch') cargarArbol(); else if (id === 'camb') cargarCambios();
  else if (id === 'bit') pintarBit(); else if (id === 'chat') { leyendoArriba = false; requestAnimationFrame(bajarChat); }
  else if (id === 'prev') { cargarDev(); renderPreview(); cargarFrame(); }
  else if (id === 'sis') renderSistema();
  else if (id === 'hist') cargarHistorial();
  else if (id === 'agentes') AG.cargar();
}
function alMostrarTodos() {
  for (const id of Object.keys(MODULOS)) if (moduloVisible(id)) alMostrar(id);
  sistemaDetalle(moduloVisible('sis')); // procesos y discos solo se leen con la pestaña a la vista
}

function icono(o) {
  const svg = s('svg', {viewBox: '0 0 16 16', width: 14, height: 14, 'aria-hidden': 'true'});
  s('rect', {x: 1.5, y: 2.5, width: 13, height: 11, rx: 1.5, fill: 'none', stroke: 'currentColor', 'stroke-width': 1.3}, svg);
  const r = {izq: [1.5, 2.5, 4.5, 11], der: [10, 2.5, 4.5, 11], abajo: [1.5, 9, 13, 4.5]}[o];
  s('rect', {x: r[0], y: r[1], width: r[2], height: r[3], fill: 'currentColor', opacity: .8}, svg);
  return svg;
}
function renderLenguetas() {
  for (const o of ORILLAS) {
    const b = dockEl(o).querySelector('.d-lengueta'), nombres = docks[o].slots.flatMap(visibles).map(id => MODULOS[id].nombre);
    b.replaceChildren(icono(o), h('span', {class: 'nom', text: nombres.join(' · ') || 'vacío'}));
    b.setAttribute('aria-label', `Mostrar cajón ${ORILLA_NOMBRE[o]}: ${nombres.join(', ')}`);
  }
}
function compactar() { // si la ranura 0 queda sin pestañas, sube la 1
  for (const o of ORILLAS) { const sl = docks[o].slots; if (!sl[0].tabs.length && sl[1].tabs.length) sl.reverse(); }
}

const ICONOS = {
  mem: 'M3 2.5h8l2 2v9H3zM5.5 7h5M5.5 9.5h5', mcp: 'M6 2v3M10 2v3M4.5 5h7v3a3.5 3.5 0 0 1-7 0zM8 11.5V14',
  arch: 'M2 4.5h4l1.5 1.5H14v7H2z', camb: 'M5 3v7.5M5 13a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3zM11 3a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3zM11 6v1.5a3 3 0 0 1-3 3H5',
  hist: 'M3.5 5.5A5 5 0 1 1 3 9M3.5 2.5v3h3M8 5.5V8l2 1.5',
  agentes: 'M8 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4M3 11.2c-1-1.7.8-4.4 4-6.2s6.4-2 7.4-.4-.8 4.4-4 6.2-6.4 2-7.4.4',
  term: 'M2 3h12v10H2zM4.5 6l2 2-2 2M8.5 10h3', chat: 'M2.5 3h11v7.5H7L4 13.5v-3H2.5z', insp: 'M7 11.5a4.5 4.5 0 1 0 0-9 4.5 4.5 0 0 0 0 9zM10.5 10.5l3 3', bit: 'M2 4h12M2 8h8M2 12h11', prev: 'M2 3h12v8H2zM6 13.5h4M8 11v2.5', sis: 'M2 12h2.5l2-6 3 8 2-5H14',
  // menú del explorador (v33): mismo trazo de 1.3 que las pestañas
  nuevoArch: 'M4 2h5l3 3v9H4zM9 2v3h3M8 8v4M6 10h4', nuevaCarp: 'M2 4.5h4l1.5 1.5H14v7H2zM8 8v3.5M6.25 9.75h3.5',
  renombrar: 'M10.5 2.5l3 3L6 13H3v-3zM9 4l3 3', papelera: 'M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.7 9h5.6l.7-9M7 7v4M9 7v4', ver: 'M1.5 8s2.5-4.5 6.5-4.5S14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8zM8 6a2 2 0 1 0 0 4 2 2 0 0 0 0-4',
};
function iconoModulo(id) {
  const svg = s('svg', {viewBox: '0 0 16 16', width: 14, height: 14, 'aria-hidden': 'true', class: 'ic'});
  s('path', {d: ICONOS[id], fill: 'none', stroke: 'currentColor', 'stroke-width': 1.3, 'stroke-linecap': 'round', 'stroke-linejoin': 'round'}, svg);
  return svg;
}
/** Mueve un nodo conservando su estado (iframe, foco) con moveBefore; si el navegador no lo tiene, append. */
function mover(padre, nodo) {
  try { if (padre.moveBefore && nodo.isConnected && padre.isConnected) { padre.moveBefore(nodo, null); return; } } catch (e) { /* cae a append */ }
  padre.append(nodo);
}
const mostrado = new Map(); // ranura -> módulo a la vista, para el fundido al cambiar de pestaña
function renderDocks() {
  compactar();
  const alm = $('almacen');
  for (const id of Object.keys(MODULOS)) mover(alm, $(MODULOS[id].cuerpo)); // todo al almacén y se reparte de nuevo
  for (const o of ORILLAS) {
    const d = docks[o], cont = dockEl(o).querySelector('.d-contenido');
    cont.replaceChildren();
    const llenos = d.slots.map(sl => visibles(sl).length > 0);
    d.slots.forEach((sl, i) => {
      if (!llenos[i]) return;
      if (i === 1 && llenos[0]) cont.append(divisor(o));
      const act = activaDe(sl), tabs = h('div', {class: 'd-tabs', role: 'tablist', 'aria-label': 'Pestañas del cajón ' + ORILLA_NOMBRE[o]});
      for (const id of visibles(sl)) {
        const nom = MODULOS[id].nombre;
        const t = h('button', {class: 'd-tab', type: 'button', role: 'tab', 'aria-selected': String(id === act), 'aria-label': nom, title: nom + teclaDe(id) + ' · arrastra a otra orilla para moverla'},
          iconoModulo(id), h('span', {class: 't', text: nom}));
        t.addEventListener('pointerdown', ev => arrastrarTab(ev, id));
        // Teclado y tecnologías de apoyo disparan click sin puntero (detail 0); el ratón real se resuelve en pointerup.
        t.addEventListener('click', ev => { if (ev.detail === 0) mostrarModulo(id, {usuario: true}); });
        tabs.append(t);
      }
      const cuerpo = h('div', {class: 'd-cuerpo'});
      const slot = h('section', {class: 'd-slot', 'data-slot': String(i)}, tabs, cuerpo);
      slot.style.flexGrow = llenos[0] && llenos[1] ? String(i === 0 ? d.div : 1 - d.div) : '1';
      cont.append(slot);
      if (act) mover(cuerpo, $(MODULOS[act].cuerpo)); // ya conectado: así moveBefore conserva el iframe sin recargarlo
      if (act) {
        const nodo = $(MODULOS[act].cuerpo), antes = mostrado.get(o + i);
        nodo.classList.remove('funde');
        if (antes && antes !== act) { void nodo.offsetWidth; nodo.classList.add('funde'); }
        mostrado.set(o + i, act);
      }
    });
    if (!llenos.some(Boolean)) cont.append(h('div', {class: 'd-vacio', text: 'Arrastra aquí una pestaña'}));
  }
  aplicarTamanos(); renderLenguetas();
}
function divisor(o) {
  const dv = h('div', {class: 'd-div', role: 'separator', 'aria-orientation': o === 'abajo' ? 'vertical' : 'horizontal', 'aria-label': 'Ajustar reparto del cajón'});
  dv.addEventListener('pointerdown', ev => gestoDivisor(o, dv, ev));
  return dv;
}
function mostrarModulo(id, opc = {}) {
  if (id === 'insp') inspVisible = true;
  const o = ORILLAS.find(x => docks[x].slots.some(sl => sl.tabs.includes(id)));
  if (!o) return;
  docks[o].abierto = true;
  for (const sl of docks[o].slots) if (sl.tabs.includes(id)) sl.activa = id;
  renderDocks(); guardarDocks(); alMostrarTodos();
  // Solo por clic del usuario en una pestaña: vuela la cámara. Nunca desde lMostrar (se repite al redimensionar un cajón).
  if (opc.usuario && M.ok) { if (id === 'arch') M.irASector('archivos'); else if (id === 'hist') M.irASector('historial'); else if (id === 'mem') M.irASector('memoria'); else if (id === 'mcp') M.irASector('mcp'); else if (id === 'agentes') M.verSistema('global'); else if (id === 'camb') M.irASector('orbes'); }
}
function ocultarInsp() {
  inspVisible = false; renderDocks();
}
function alternarDock(o, v) {
  const d = docks[o]; d.abierto = v ?? !d.abierto;
  if (d.abierto && d.tam < MIN_DOCK) d.tam = defDocks()[o].tam;
  aplicarTamanos(); guardarDocks(); if (d.abierto) setTimeout(alMostrarTodos, 240);
}
function restablecerDisposicion() {
  ls.del('lince.docks'); docks = defDocks(); renderDocks(); alMostrarTodos();
}

/* ---- redimensionar desde el borde interior ---- */
function gestoBorde(o, ev) {
  ev.preventDefault();
  const d = docks[o], app = $('app'), el = ev.currentTarget;
  el.setPointerCapture(ev.pointerId); app.classList.add('arrastrando');
  let crudo = d.tam;
  const mover = e => {
    crudo = o === 'izq' ? e.clientX : o === 'der' ? innerWidth - e.clientX : innerHeight - e.clientY;
    const v = Math.max(0, Math.min(crudo, maxDock(o)));
    app.style.setProperty(VAR[o], v + 'px'); dockEl(o).style.setProperty('--tam', Math.max(v, MIN_DOCK) + 'px');
  };
  let hecho = false;
  const fin = () => {
    if (hecho) return; hecho = true; // pointerup y lostpointercapture pueden llegar los dos
    el.removeEventListener('pointermove', mover); el.removeEventListener('pointerup', fin); el.removeEventListener('pointercancel', fin); el.removeEventListener('lostpointercapture', fin);
    app.classList.remove('arrastrando');
    if (crudo < MIN_DOCK) d.abierto = false; else d.tam = Math.min(crudo, maxDock(o)); // por debajo del mínimo: se colapsa
    aplicarTamanos(); guardarDocks(); alMostrarTodos();
  };
  el.addEventListener('pointermove', mover); el.addEventListener('pointerup', fin); el.addEventListener('pointercancel', fin); el.addEventListener('lostpointercapture', fin);
}
/* ---- reparto entre las dos ranuras de un cajón ---- */
function gestoDivisor(o, dv, ev) {
  ev.preventDefault(); dv.setPointerCapture(ev.pointerId);
  const cont = dockEl(o).querySelector('.d-contenido'), d = docks[o];
  const mover = e => {
    const r = cont.getBoundingClientRect();
    const f = o === 'abajo' ? (e.clientX - r.left) / r.width : (e.clientY - r.top) / r.height;
    d.div = Math.min(.85, Math.max(.15, f));
    const slots = cont.querySelectorAll('.d-slot');
    if (slots.length === 2) { slots[0].style.flexGrow = String(d.div); slots[1].style.flexGrow = String(1 - d.div); }
  };
  const fin = () => { dv.removeEventListener('pointermove', mover); dv.removeEventListener('pointerup', fin); dv.removeEventListener('pointercancel', fin); guardarDocks(); pintarBit(); };
  dv.addEventListener('pointermove', mover); dv.addEventListener('pointerup', fin); dv.addEventListener('pointercancel', fin);
}
/* ---- arrastrar una pestaña a otra orilla ---- */
function destinoEn(x, y) {
  for (const o of ORILLAS) {
    const el = dockEl(o), r = el.getBoundingClientRect();
    if (x < r.left || x > r.right || y < r.top || y > r.bottom) continue;
    const slots = [...el.querySelectorAll('.d-slot')];
    if (el.classList.contains('cerrado') || !slots.length) return {o, i: 0, rect: r};
    if (slots.length === 2) {
      const k = slots.findIndex(sl => { const q = sl.getBoundingClientRect(); return x >= q.left && x <= q.right && y >= q.top && y <= q.bottom; });
      const idx = Number(slots[Math.max(0, k)].dataset.slot);
      return {o, i: idx, rect: slots[Math.max(0, k)].getBoundingClientRect()};
    }
    // un solo ranura ocupada: la mitad exterior de la otra mitad crea la segunda
    const mitad = o === 'abajo' ? x > r.left + r.width / 2 : y > r.top + r.height / 2;
    const hay = Number(slots[0].dataset.slot), i = mitad ? 1 - hay : hay;
    const q = o === 'abajo' ? {left: mitad ? r.left + r.width / 2 : r.left, top: r.top, width: r.width / 2, height: r.height}
      : {left: r.left, top: mitad ? r.top + r.height / 2 : r.top, width: r.width, height: r.height / 2};
    return {o, i, rect: q};
  }
  return null;
}
function zonaDrop(dest) {
  const z = $('drop-zona');
  if (!dest) { z.style.display = 'none'; return; }
  const r = dest.rect; Object.assign(z.style, {display: 'block', left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px'});
}
function moverModulo(id, o, i) {
  for (const x of ORILLAS) for (const sl of docks[x].slots) { sl.tabs = sl.tabs.filter(t => t !== id); if (sl.activa === id) sl.activa = null; }
  const sl = docks[o].slots[i]; sl.tabs.push(id); sl.activa = id; docks[o].abierto = true;
  renderDocks(); guardarDocks(); alMostrarTodos();
}
function arrastrarTab(ev, id) {
  if (ev.button !== 0) return;
  const x0 = ev.clientX, y0 = ev.clientY, el = ev.currentTarget;
  let arrastrando = false, ghost = null, dest = null;
  el.setPointerCapture(ev.pointerId);
  const mover = e => {
    if (!arrastrando && Math.hypot(e.clientX - x0, e.clientY - y0) > 6) {
      arrastrando = true; ghost = h('div', {class: 'ghost-tab', text: MODULOS[id].nombre}); document.body.append(ghost); document.body.classList.add('arrastrando-tab');
    }
    if (!arrastrando) return;
    ghost.style.left = e.clientX + 12 + 'px'; ghost.style.top = e.clientY + 10 + 'px';
    dest = esSolo() ? null : destinoEn(e.clientX, e.clientY); zonaDrop(dest);
  };
  const fin = () => {
    el.removeEventListener('pointermove', mover); el.removeEventListener('pointerup', fin); el.removeEventListener('pointercancel', cancelar);
    ghost?.remove(); document.body.classList.remove('arrastrando-tab'); zonaDrop(null);
    if (!arrastrando) mostrarModulo(id, {usuario: true}); else if (dest) moverModulo(id, dest.o, dest.i);
  };
  const cancelar = () => { dest = null; fin(); };
  el.addEventListener('pointermove', mover); el.addEventListener('pointerup', fin); el.addEventListener('pointercancel', cancelar);
}

function iniciarDocks() {
  for (const o of ORILLAS) {
    const el = dockEl(o), borde = el.querySelector('.d-borde'), leng = el.querySelector('.d-lengueta');
    borde.addEventListener('pointerdown', ev => gestoBorde(o, ev));
    borde.addEventListener('dblclick', () => alternarDock(o, false));
    borde.addEventListener('keydown', ev => {
      if (ev.key === 'Enter') alternarDock(o, false);
      const delta = {izq: {ArrowRight: 20, ArrowLeft: -20}, der: {ArrowLeft: 20, ArrowRight: -20}, abajo: {ArrowUp: 20, ArrowDown: -20}}[o][ev.key];
      if (delta) { docks[o].tam = Math.min(maxDock(o), Math.max(MIN_DOCK, docks[o].tam + delta)); aplicarTamanos(); guardarDocks(); }
    });
    leng.addEventListener('click', () => alternarDock(o, true));
    leng.addEventListener('dblclick', () => alternarDock(o, true));
    $('t-' + o).addEventListener('click', () => alternarDock(o));
  }
  renderDocks();
  addEventListener('resize', () => {
    for (const o of ORILLAS) if (docks[o].tam > maxDock(o)) docks[o].tam = maxDock(o);
    aplicarTamanos();
  });
}


/* ---------- modo solo 3D ---------- */
function setSolo(v) {
  document.body.classList.toggle('solo', v);
  $('btn-solo').setAttribute('aria-pressed', String(v)); // la barra sigue a la vista: el mismo botón devuelve los paneles
  ls.set('lince.solo', v);
  aplicarTamanos(); sistemaDetalle(moduloVisible('sis'));
  if (v) { cerrarMenu(); document.activeElement?.blur?.(); } else setTimeout(alMostrarTodos, 240);
}
const esSolo = () => document.body.classList.contains('solo');

/* =====================================================================
   MAPA 3D (Three.js local, en ui/vendor; si no carga, el resto de la UI sigue)
   ===================================================================== */
// `efectos`: cuántas veces se lanzó cada animación del mapa (v13). Los tests E2E lo leen; con «Reducido» no sube nunca.
// Constelaciones (Archivos, Memoria, Historial y Herramientas): se crean con el mapa 3D; no reservan buffers hasta entrar.
let CONST = null, MEMO = null, EPIS = null, HERR = null;
const constelaciones = () => [CONST, MEMO, EPIS, HERR].filter(Boolean);
const constelacionDe = sector => ({archivos: CONST, memoria: MEMO, historial: EPIS, mcp: HERR})[sector] ?? null;
const M = { ok: false, nodos: new Map(), pulsos: [], foco: null, tocando: false, t: 0, transicion: 0, retTs: 0, vel: 1, autoRot: true, alerta: false,
  efectos: {estela: 0, chispas: 0, temblor: 0, pensando: 0, escribe: 0, ondaArch: 0, vuelo: 0, lengueta: 0, nace: 0, barrido: 0, foto: 0, confeti: 0, odometro: 0},
  cuotas: new Map(), // agente → fracción de su cuota usada (0..1), para adelgazar el halo
  trabajo: new Map(), // agente → trabajo de hoy entre sus hermanos (0..1): tamaño de su planeta (v27)
  restante: null, eclipses: new Map() }; // cuota que le queda al director y agentes frenados (v25)
let THREE, OrbitControls, CSS2DRenderer, CSS2DObject;
/** El interruptor único de los efectos de v27: la barra de calidad de Configuración (1 = lo más barato apagado). */
M.calidadEscena = () => PREFS?.apariencia.constelacion_calidad ?? 3;
/** Nivel de gráficos que ve el usuario: 1 bajo (calidad 1–2), 2 medio (3), 3 alto (4–5). Decide qué animaciones corren. */
M.nivel = () => { const c = M.calidadEscena(); return c <= 2 ? 1 : c >= 4 ? 3 : 2; };

function miraTextura() {
  const c = document.createElement('canvas'); c.width = c.height = 128;
  const g = c.getContext('2d'); g.strokeStyle = '#E59A38'; g.lineWidth = 6;
  for (const [sx, sy] of [[0, 0], [1, 0], [0, 1], [1, 1]]) {
    const x = sx ? 118 : 10, y = sy ? 118 : 10, dx = sx ? -34 : 34, dy = sy ? -34 : 34;
    g.beginPath(); g.moveTo(x + dx, y); g.lineTo(x, y); g.lineTo(x, y + dy); g.stroke();
  }
  return new THREE.CanvasTexture(c);
}

/** Modo cine: botón y atajo. Cualquier toque en el mapa, rueda o tecla lo detiene. */
function alternarCine() {
  if (!M.ok || !M.cine) return;
  M.cine.activo() ? M.cine.parar() : M.cine.iniciar();
}
$('btn-cine').addEventListener('click', alternarCine);
$('mapa3d').addEventListener('pointerdown', e => { if (e.target === M.renderer?.domElement) VIS?.directora.parar(); }, true);
// Cualquier toque detiene el cine (también sobre las capas de cada pantalla), salvo el propio botón de Vistas.
document.addEventListener('pointerdown', e => { if (!e.target.closest?.('#desp-vistas')) M.cine?.parar(); }, true);
// Mensaje ↔ orbe (v31): el cursor sobre un mensaje ilumina el orbe de quien lo escribió.
$('msgs').addEventListener('pointerover', e => VIS?.resaltar(e.target.closest?.('[data-agente]')?.dataset.agente ?? null));
$('msgs').addEventListener('pointerleave', () => VIS?.resaltar(null));
document.addEventListener('keydown', e => {
  if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) return;
  if (M.cine?.activo() && comboDe(e) !== ATAJOS.cine) M.cine.parar();
}, true);
/* Desplegables de la barra (v31): un botón muestra los demás de su grupo; clic fuera o Esc los recoge. */
for (const g of document.querySelectorAll('.tb-desp')) {
  const b = g.querySelector('.tb-desp-btn');
  b.addEventListener('click', e => { e.stopPropagation(); const abrir = !g.classList.contains('abierto'); document.querySelectorAll('.tb-desp.abierto').forEach(x => { x.classList.remove('abierto'); x.querySelector('.tb-desp-btn').setAttribute('aria-expanded', 'false'); }); g.classList.toggle('abierto', abrir); b.setAttribute('aria-expanded', String(abrir)); });
}
const recogerDesp = () => document.querySelectorAll('.tb-desp.abierto').forEach(x => { x.classList.remove('abierto'); x.querySelector('.tb-desp-btn').setAttribute('aria-expanded', 'false'); });
document.addEventListener('click', e => { if (!e.target.closest?.('.tb-desp')) recogerDesp(); });
document.addEventListener('keydown', e => { if (e.key === 'Escape') recogerDesp(); });
async function iniciar3D() {
  const cont = $('mapa3d');
  THREE = await import('three');
  ({ OrbitControls } = await import('three/addons/controls/OrbitControls.js'));
  ({ CSS2DRenderer, CSS2DObject } = await import('three/addons/renderers/CSS2DRenderer.js'));
  const renderer = new THREE.WebGLRenderer({antialias: true, alpha: true});
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
  cont.append(renderer.domElement);
  const labelR = new CSS2DRenderer(); labelR.domElement.className = 'labels3d'; cont.append(labelR.domElement);

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(45, 1, 1, 9000); // far 9000: las constelaciones (v19) están a 1450 u por encima de las órbitas
  camera.position.set(0, 430, 640);
  const controls = new OrbitControls(camera, renderer.domElement);
  Object.assign(controls, {enableDamping: true, dampingFactor: .06, enablePan: false, minDistance: 80, maxDistance: 2400, // 2400: con 15+ orbes hay que alejarse más para verlos todos
                           autoRotate: !reducir, autoRotateSpeed: .6});
  M.controles = controls; // para los tests E2E: ¿autorrota?
  controls.addEventListener('start', () => { M.cine?.parar(); VIS?.directora.parar(); M.toma = null; M.tocando = true; clearTimeout(M.tt); if (M.vuelo) { M.vuelo = null; aterrizarSector(M.sector, false); } if (M.viaje) { M.viaje = null; limites(); } }); // arrastrar durante un vuelo cede el control al usuario
  controls.addEventListener('end', () => { M.tt = setTimeout(() => { M.tocando = false; }, 4000); });

  scene.add(new THREE.AmbientLight(0xffffff, 1.1));
  const sol = new THREE.DirectionalLight(0xffffff, 1.6); sol.position.set(150, 250, 200); scene.add(sol);

  const glow = glowTextura(THREE);
  const halo = (color, escala, op) => {
    const sp = new THREE.Sprite(new THREE.SpriteMaterial({map: glow, color, transparent: true, opacity: op, blending: THREE.AdditiveBlending, depthWrite: false}));
    sp.scale.setScalar(escala); return sp;
  };

  // fondo: polvo de estrellas y retícula polar
  const n = Math.round(700 * (PREFS?.apariencia.densidad_estrellas ?? 1)), pts = new Float32Array(n * 3);
  for (let i = 0; i < n; i++) {
    const r = 650 + Math.random() * 500, a = Math.random() * 6.283, b = Math.acos(2 * Math.random() - 1);
    pts.set([r * Math.sin(b) * Math.cos(a), r * Math.cos(b), r * Math.sin(b) * Math.sin(a)], i * 3);
  }
  const estrellasG = new THREE.BufferGeometry(); estrellasG.setAttribute('position', new THREE.BufferAttribute(pts, 3));
  const fondo = new THREE.Points(estrellasG, new THREE.PointsMaterial({color: 0x8E999C, size: 1.6, sizeAttenuation: false, transparent: true, opacity: .55})); scene.add(fondo);
  // Cielo real (v27): panorámica de la Vía Láctea muy difuminada, siempre centrada en la cámara. Solo de calidad media para arriba.
  const cieloTex = new THREE.TextureLoader().load('/assets/espacio/cielo.webp'); cieloTex.colorSpace = THREE.SRGBColorSpace;
  cieloTex.anisotropy = renderer.capabilities.getMaxAnisotropy();
  const cielo = new THREE.Mesh(new THREE.SphereGeometry(8000, 64, 32), new THREE.MeshBasicMaterial({map: cieloTex, side: THREE.BackSide, transparent: true, opacity: .6, depthWrite: false, depthTest: false, fog: false}));
  cielo.renderOrder = -10; cielo.frustumCulled = false; scene.add(cielo);
  M.cielo = cielo;
  // Cielo nítido (8192×4096, NASA SVS): solo en calidad 4–5 y si la GPU admite la textura; se carga al primer uso.
  let cielo8k = renderer.capabilities.maxTextureSize >= 8192 ? null : false;
  M.cielo8k = () => {
    if (cielo8k !== null) return;
    cielo8k = new THREE.TextureLoader().load('/assets/espacio/cielo-8k.webp', t => {
      t.colorSpace = THREE.SRGBColorSpace; t.anisotropy = renderer.capabilities.getMaxAnisotropy();
      cielo.material.map = t; cielo.material.needsUpdate = true; cieloTex.dispose(); M.efectos.cielo8k = 1;
    });
  };
  const polar = new THREE.PolarGridHelper(380, 16, 6, 96, 0x273033, 0x273033);
  polar.position.y = -140; polar.material.transparent = true; polar.material.opacity = .4; scene.add(polar);

  // etiqueta de nodo
  const dir = cfg.porId.get(cfg.director);
  const etiqueta = (a, esDir) => {
    const x = esDir ? dir : a;
    const b = h('button', {class: 'nodo3d' + (esDir ? ' dir' : ''), id: 'nb-' + x.id, type: 'button'},
      h('span', {class: 'nn', text: x.nombre}), h('span', {class: 'nm', text: x.modelo}), h('span', {class: 'ne', text: 'descansando'})); // nombre, modelo y estado; sin cuenta (pedido del usuario)
    b.style.setProperty('--c', colorOk(x.color));
    b.addEventListener('click', () => sis !== principal ? activar(sesionPrincipal()) : S.sel === x.id && !S.filtro && !S.doc ? cerrarInspector() : abrirInspector(x.id));
    b.addEventListener('contextmenu', ev => { ev.preventDefault(); if (sis === principal) menuOrbe(x.id, ev.clientX, ev.clientY); });
    return b;
  };
  const D_REF = camera.position.length();
  const aroTex = aroTextura(THREE);
  // El sistema del Director principal (los apagados también orbitan: quedan atenuados, no desaparecen). Los hijos usan lo mismo.
  // Aspecto «planetas» (v32): el módulo de pieles se baja solo la primera vez que se activa; mientras llega, se ven orbes.
  let PIELES = null, pielesPedidas = false;
  const pieles = () => {
    if ((PREFS?.apariencia.aspecto_orbes ?? 'orbes') !== 'planetas') return null;
    if (!PIELES && !pielesPedidas) { pielesPedidas = true; import('/planetas3d.js').then(m => { PIELES = m.crearPieles(THREE, {camera, CSS2DObject, glow}); }).catch(e => { console.warn('pieles', e); }); }
    return PIELES;
  };
  const base = {THREE, CSS2DObject, camera, h, M, halo, aroTex, mota: (...a) => motas.mota(...a), reducir: () => reducir, D_REF, pieles, cerebros: () => cerebrosDeReserva()};
  // Tareas en cola como rocas de un cinturón exterior (v27): una sola malla instanciada para toda la escena.
  base.asteroides = M.asteroides = crearAsteroides({THREE, padre: scene, max: 40, reducir: () => reducir});
  /* Silueta de Hermes (caduceo alado) dibujada aquí: sin descargar nada. Blanca sobre transparente; el orbe la tiñe de sombra. */
  let texHermes = null;
  const logoHermes = () => texHermes ??= (() => {
    const c = document.createElement('canvas'); c.width = c.height = 256;
    const g = c.getContext('2d'); g.fillStyle = g.strokeStyle = '#fff'; g.lineCap = 'round';
    g.lineWidth = 14; g.beginPath(); g.moveTo(128, 34); g.lineTo(128, 232); g.stroke();      // vara
    g.beginPath(); g.arc(128, 30, 13, 0, 6.2832); g.fill();                                   // pomo
    for (const s of [-1, 1]) {                                                                 // alas
      g.beginPath(); g.moveTo(128, 62);
      g.bezierCurveTo(128 + s * 40, 30, 128 + s * 92, 34, 128 + s * 112, 48);
      g.bezierCurveTo(128 + s * 84, 62, 128 + s * 56, 74, 128, 84); g.fill();
    }
    g.lineWidth = 11;                                                                          // dos serpientes entrelazadas
    for (const s of [-1, 1]) { g.beginPath(); for (let y = 96; y <= 220; y += 2) { const x = 128 + s * 30 * Math.sin((y - 96) / 124 * Math.PI * 2.5); y === 96 ? g.moveTo(x, y) : g.lineTo(x, y); } g.stroke(); }
    const t = new THREE.CanvasTexture(c); t.colorSpace = THREE.SRGBColorSpace; return t;
  })();
  const conLogo = a => ({...a, color: colorOk(a.color), logo: a.id === 'hermes' || a.modelo_id === 'hermes' ? logoHermes() : null});
  const principal = crearSistemaSolar(base, {padre: scene, centro: new THREE.Vector3(), id: cfg.director, color: 0xE59A38, etiqueta,
    agentes: cfg.agentes.filter(a => a.id !== cfg.director).map(conLogo)});
  M.nucleo = principal.nucleo; M.nodos = principal.nodos; M.pulsos = principal.pulsos; M.principal = principal;
  // Los directores hijos viven en esta misma escena, en un anillo amplio alrededor.
  const modeloDe = id => cfg.modelos.find(m => m.id === id);
  const hijos = crearHijos({...base, scene, elegir: id => M.verSistema(id), ficha: (id, sub) => AG.fichaOrbe(id, sub), colorModelo: id => modeloDe(id)?.color ? colorOk(modeloDe(id).color) : null,
    nombreModelo: id => modeloDe(id)?.etiqueta || modeloDe(id)?.nombre || id, verArchivados: () => AG.verArchivados(), estudio: abrirEstudio});
  M.hijos = hijos;
  // Un sistema por pestaña (chat): la primera es el principal; `sis` es el de la pestaña visible y recibe todo lo que pasa en vivo.
  const ses3d = crearSesiones3d({...base, scene});
  let sis = principal;
  const sesionPrincipal = () => [...sesiones.keys()][0];
  const solDe = id => id === sesionPrincipal() ? principal : ses3d.sol(id);
  const nombreModelo = id => modeloDe(id)?.etiqueta || modeloDe(id)?.nombre || null;
  const etiquetaSesion = (o, a, esDir) => {
    const x = esDir ? dir : a, modelo = esDir ? nombreModelo(o.directorModelo) ?? x.modelo : x.modelo;
    const b = h('button', {class: 'nodo3d' + (esDir ? ' dir' : ''), type: 'button', title: `${o.nombre} · ${modelo}`},
      h('span', {class: 'nn', text: esDir ? o.nombre : x.nombre}), h('span', {class: 'nm', text: modelo}), h('span', {class: 'ne', text: 'descansando'}));
    b.style.setProperty('--c', colorOk(x.color));
    const mio = () => activa?.id === o.id;
    b.addEventListener('click', () => !mio() ? activar(o.id) : S.sel === x.id && !S.filtro && !S.doc ? cerrarInspector() : abrirInspector(x.id));
    b.addEventListener('contextmenu', ev => { ev.preventDefault(); if (mio()) menuOrbe(x.id, ev.clientX, ev.clientY); });
    return b;
  };
  const agentesSesion = () => cfg.agentes.filter(a => a.id !== cfg.director).map(conLogo);
  function usarSistema(sol) {
    if (!sol || sol === sis) return;
    sis.limpiar(); sis = sol;
    M.nucleo = sol.nucleo; M.nodos = sol.nodos; M.pulsos = sol.pulsos; M.principal = sol;
  }
  M.solDeSesion = solDe;
  M.sesiones3d = ses3d;
  /** Pestañas abiertas o cerradas, o cambio de pestaña: los sistemas siguen a la lista y la cámara va al de la visible. */
  M.cambiarSesion = () => {
    ses3d.sincronizar([...sesiones.values()], sesionPrincipal(), etiquetaSesion, agentesSesion());
    const antes = sis;
    usarSistema(solDe(activa?.id) ?? principal);
    if (sis !== antes) VIS?.limpiar();
    if (sis !== antes && M.sector === 'orbes') M.verSistema('principal');
  };
  M.nacerSesion = id => ses3d.nacer(id);

  // mira de bloqueo
  const mira = new THREE.Sprite(new THREE.SpriteMaterial({map: miraTextura(), transparent: true, depthTest: false, opacity: 0}));
  mira.scale.setScalar(40); mira.renderOrder = 10; scene.add(mira);

  const colores = {ambar: new THREE.Color(AMBAR), berm: new THREE.Color(BERM)};
  const v1 = new THREE.Vector3(), v2 = new THREE.Vector3(), cero = new THREE.Vector3();

  const motas = crearMotas(THREE, scene, M); // la estela de las órdenes y las chispas del fin de tarea
  M.pulso = (id, color, reversa, etiqueta = '', falla = false) => sis.pulso(id, color, reversa, etiqueta, falla);
  M.limpiarPulsos = () => {
    sis.limpiar();
    motas.limpiar(); // sin chispas ni estelas de otra pestaña
  };
  M.escribe = id => sis.escribe(id);
  M.archivo = (id, ruta) => sis.archivo(id === cfg.director ? sis.nucleo.id : id, recortar(ruta.split('/').pop(), 26));
  M.nacer = id => sis.nacer(id);
  M.barrido = (id, de, a) => sis.barrido(id, de, a);
  /** Posición en pantalla (px de la ventana) de un orbe, o null si no se ve (detrás de la cámara o fuera del mapa). */
  M.pantalla = id => {
    const o = id === cfg.director ? M.nucleo : M.nodos.get(id); if (!o) return null;
    o.mesh.getWorldPosition(v1); v1.project(camera);
    if (v1.z > 1 || Math.abs(v1.x) > 1 || Math.abs(v1.y) > 1) return null;
    const r = renderer.domElement.getBoundingClientRect();
    return {x: r.left + (v1.x + 1) / 2 * r.width, y: r.top + (1 - v1.y) / 2 * r.height};
  };
  M.sombras = () => { // atenuar lo que no está en foco
    const f = M.foco;
    M.nodos.forEach(nd => {
      const dim = f && f !== nd.id;
      nd.mat.opacity = dim ? .35 : 1; nd.aro.material.opacity = dim ? .12 : .4;
      nd.label.classList.toggle('dim', !!dim); nd.label.classList.toggle('sel', f === nd.id);
    });
    M.nucleo.label.classList.toggle('dim', !!f && f !== cfg.director);
    M.nucleo.label.classList.toggle('sel', f === cfg.director);
  };

  VIS = crearVisuales({THREE, M, h, scene, camera, renderer, cont, reducir: () => reducir, director: cfg.director,
    nombre: id => (id === cfg.director ? dir : cfg.porId.get(id))?.nombre ?? id,
    color: id => colorOk((id === cfg.director ? dir : cfg.porId.get(id))?.color ?? '#EAE6DF'),
    dirPiensa: () => S.est.get(cfg.director) === 'pensando',
    abrirOrden: id => { const el = $('msgs').querySelector(`.llamada[data-orden="${id}"]`); if (!el) return; el.scrollIntoView({block: 'center', behavior: reducir ? 'auto' : 'smooth'}); el.classList.add('vis-brillo'); setTimeout(() => el.classList.remove('vis-brillo'), 1600); },
    aviso: t => avisoFlotante(t)});
  M.vis = VIS;

  // ---- interacción ----
  const ray = new THREE.Raycaster(), ptr = new THREE.Vector2(); let down = null;
  const objetivos = () => [...principal.objetivos(), ...ses3d.objetivos(), ...hijos.objetivos()];
  const golpe = ev => {
    if (M.sector !== 'orbes') return undefined; // arriba, los clics son de la constelación
    const r = renderer.domElement.getBoundingClientRect();
    ptr.set((ev.clientX - r.left) / r.width * 2 - 1, -((ev.clientY - r.top) / r.height) * 2 + 1);
    ray.setFromCamera(ptr, camera);
    const sonda = ray.intersectObjects(hijos.sondasEnOrbita(), false)[0]?.object.userData.entrega;
    if (sonda) return {entrega: sonda}; // una Voyager en órbita: trae una entrega por revisar
    const hit = ray.intersectObjects([...objetivos(), ...hijos.hubbles()], false)[0]?.object;
    if (!hit) return undefined;
    if (hit.userData.estudio) return {estudio: hit.userData.estudio}; // el Hubble: abre el Estudio de ese agente
    if (hit === M.nucleo.mesh) return cfg.director;
    const mio = [...M.nodos.values()].find(nd => nd.mesh === hit)?.id;
    if (mio) return mio;
    const otra = principal.objetivos().includes(hit) ? sesionPrincipal() : ses3d.idDe(hit);
    if (otra) return {sesion: otra}; // el sistema de otra pestaña: se cambia a ella
    const sistema = hijos.idDe(hit);
    return sistema ? {sistema, sub: hijos.subDe(sistema, hit)} : undefined; // un hijo: la cámara sigue ese orbe (nunca abre el inspector del principal)
  };
  renderer.domElement.addEventListener('pointerdown', e => { down = {x: e.clientX, y: e.clientY, t: performance.now()}; });
  renderer.domElement.addEventListener('pointerup', e => {
    const d = down; down = null;
    if (!d || Math.hypot(e.clientX - d.x, e.clientY - d.y) > 5 || performance.now() - d.t > 500) return;
    const id = golpe(e);
    if (id?.entrega) AG.disco(id.entrega);
    else if (id?.estudio) abrirEstudio(id.estudio);
    else if (id?.sesion) activar(id.sesion);
    else if (id?.sistema) AG.fichaOrbe(id.sistema, id.sub); // un orbe de un sistema hijo: su ficha (el viaje queda en «Ir al sistema»)
    else if (id) S.sel === id && !S.filtro && !S.doc ? cerrarInspector() : abrirInspector(id);
  });
  let parEnChat = null; // Mensaje ↔ orbe (v31): el orbe bajo el cursor marca sus mensajes en el chat
  renderer.domElement.addEventListener('pointermove', e => {
    if (down) return;
    const g = golpe(e), id = typeof g === 'string' ? g : null; renderer.domElement.style.cursor = g ? 'pointer' : 'grab';
    if (id === parEnChat) return; parEnChat = id;
    document.querySelectorAll('#msgs .vis-par').forEach(x => x.classList.remove('vis-par'));
    if (id) document.querySelectorAll(`#msgs [data-agente="${CSS.escape(id)}"]`).forEach(x => x.classList.add('vis-par'));
  });

  // ---- tamaño: el mapa ocupa toda la ventana ----
  const ajustar = () => {
    const w = cont.clientWidth, hh = cont.clientHeight; if (!w || !hh) return;
    renderer.setSize(w, hh); labelR.setSize(w, hh); camera.aspect = w / hh; camera.updateProjectionMatrix();
  };
  new ResizeObserver(ajustar).observe(cont); ajustar();

  // ---- bucle ----
  const reloj = new THREE.Clock(); let objetivoDist = 770;
  // ---- sectores de cámara (v19): órbitas, y las constelaciones de Archivos e Historial más arriba ----
  const SECTORES = {
    orbes: {pos: [0, 430, 640], tgt: [0, 0, 0], pan: false, min: 80, max: 2400},
    archivos: {pos: [-480, 2130, -530], tgt: [-480, 1450, -100], pan: true, min: 35, max: 2400},
    historial: {pos: [960, 1860, 500], tgt: [960, 1450, -100], pan: true, min: 35, max: 2200},
    memoria: {pos: [ORIGEN_MEMORIA[0], 3580, -530], tgt: ORIGEN_MEMORIA, pan: true, min: 35, max: 2400},
    mcp: {pos: [ORIGEN_MCP[0], 1720, 440], tgt: ORIGEN_MCP, pan: true, min: 35, max: 2200},
  };
  M.sector = 'orbes'; M.vuelo = null; M.focoOrbe = null; M.SECTORES = SECTORES; M.camara = camera; M.renderer = renderer; M.escena = scene;
  const aterrizarSector = (s, fijar = true) => {
    const d = SECTORES[s];
    Object.assign(controls, {minDistance: d.min, maxDistance: d.max, enablePan: d.pan});
    if (fijar) { camera.position.set(...d.pos); controls.target.set(...d.tgt); }
    if (fijar && s === 'orbes') { camera.position.add(sis.centro); controls.target.add(sis.centro); } // vuelve al sistema de la pestaña visible
    if (s === 'orbes') {
      M.vista = {tipo: 'principal', sis};
      M.enfocar(M.focoOrbe); // el foco que tenía antes de subir
    }
    M.alCambiarSector?.(s);
    if (s === 'orbes' && M.pendiente) { const p = M.pendiente; M.pendiente = null; M.verSistema(p); }
  };
  /* La vista dentro de las Órbitas: el principal, un hijo o todo junto. La escena es una sola: solo se mueve la cámara. */
  M.vista = {tipo: 'principal'};
  const D0 = Math.hypot(430, 640), RUMBO = new THREE.Vector3(0, 430, 640).normalize();
  const centroDeVista = () => M.vista.tipo === 'hijo' ? hijos.centro(M.vista.id) ?? sis.centro : M.vista.centro ?? sis.centro; // «principal» = el sistema de la pestaña visible
  const RUMBO_GLOBAL = new THREE.Vector3(0, .72, .69).normalize();
  /** Mira y distancia para que la caja de TODOS los sistemas quepa en el mapa con un 15 % de margen. */
  const encuadreGlobal = () => {
    const lados = [[380, 0, 0], [-380, 0, 0], [0, 0, 380], [0, 0, -380], [0, 130, 0]];
    const puntos = [cero, ...ses3d.ids().map(i => ses3d.centro(i)), ...hijos.ids().map(i => hijos.centro(i))].flatMap(c => lados.map(l => new THREE.Vector3(...l).add(c)));
    const centro = new THREE.Box3().setFromPoints(puntos).getCenter(new THREE.Vector3());
    const der = new THREE.Vector3(0, 1, 0).cross(RUMBO_GLOBAL).normalize(), arr = RUMBO_GLOBAL.clone().cross(der);
    const tv = Math.tan(camera.fov * Math.PI / 360), th = tv * camera.aspect;
    const mide = () => puntos.map(p => { const q = p.clone().sub(centro); return {x: q.dot(der), y: q.dot(arr), z: q.dot(RUMBO_GLOBAL)}; });
    let dist = 0;
    for (let vuelta = 0; vuelta < 3; vuelta++) {
      const q = mide();
      dist = Math.max(...q.map(p => p.z + Math.max(Math.abs(p.x) / (th * .85), Math.abs(p.y) / (tv * .85))));
      // La perspectiva descentra la caja: se corrige la mira y se vuelve a medir.
      const nx = q.map(p => p.x / ((dist - p.z) * th)), ny = q.map(p => p.y / ((dist - p.z) * tv));
      if (vuelta < 2) centro.addScaledVector(der, (Math.min(...nx) + Math.max(...nx)) / 2 * th * dist).addScaledVector(arr, (Math.min(...ny) + Math.max(...ny)) / 2 * tv * dist);
    }
    return {centro, dist};
  };
  const limites = () => Object.assign(controls, M.vista.tipo === 'global' ? {minDistance: 400, maxDistance: 20000} : {minDistance: SECTORES.orbes.min, maxDistance: SECTORES.orbes.max});
  /** Adónde va la cámara para ver `id` (principal, global o un hijo); null si no hay nada que ver. */
  const destinoVista = id => {
    let tipo = id === 'principal' || id === 'global' ? id : 'hijo';
    let centro = tipo === 'hijo' ? hijos.centro(id) : sis.centro;
    if (!centro) return null;
    let dist = D0;
    if (tipo === 'global') {
      if (hijos.ids().length || ses3d.ids().length) ({centro, dist} = encuadreGlobal());
      else tipo = 'principal'; // sin hijos, la cámara de siempre
    }
    const pos = centro.clone().addScaledVector(tipo === 'global' ? RUMBO_GLOBAL : RUMBO, dist);
    return {tipo, centro: centro.clone(), pos, vista: {tipo, id: tipo === 'hijo' ? id : null, centro: tipo === 'global' ? centro : null, sis}};
  };
  M.verSistema = id => {
    M.lanzamiento?.terminar(false);
    if (M.sector !== 'orbes') {
      // Desde un panel de arriba: un solo viaje directo al sistema (antes eran dos, con una pausa entre medio).
      const d = id === 'principal' ? null : destinoVista(id);
      if (!d || reducir) { M.pendiente = id; M.irASector('orbes'); return; }
      M.irASector('orbes', {hasta: {pos: d.pos, tgt: d.centro}, vista: d.vista}); return;
    }
    if (M.vuelo) { M.pendiente = id; return; }
    const d = destinoVista(id); if (!d) return;
    const {tipo, centro, pos} = d;
    if (tipo === 'principal' && M.vista.tipo === 'principal' && (id === 'global' || (M.vista.sis === sis && !M.viaje))) return;
    M.vista = d.vista;
    if (M.seguir?.id !== M.vista.id) M.seguir = null;
    if (M.foco && tipo !== 'principal') { M.foco = null; M.sombras(); }
    M.transicion = -9;
    M.efectos.viajes = (M.efectos.viajes ?? 0) + 1;
    if (reducir) { M.viaje = null; limites(); camera.position.copy(pos); controls.target.copy(centro); return; }
    Object.assign(controls, {minDistance: 1, maxDistance: 100000});
    M.viaje = salto(pos, centro.clone(), .45, 1.25);
  };
  /* Salto (v31): la cámara gira hacia el destino (`giro` s), viaja con estrellas estiradas (`dur` s) y llega con un destello.
     `vel` (0-1) y `carga` (0-1) los lee visuales.js para el túnel; los mismos objetos sirven para M.vuelo y M.viaje. */
  /* La mirada se gira por arco (slerp de la dirección), nunca moviendo el punto mirado en línea recta: así no pasa junto a la
     cámara (eso daba giros de miles de °/s). La traslación arranca al 55 % del giro, sin pararse entre girar y viajar. */
  const suave = k => (1 - Math.cos(Math.PI * k)) / 2; // giro en seno: la mitad de pico que la cúbica
  const SOLAPE = .55, qGiro = new THREE.Quaternion(), qUno = new THREE.Quaternion();
  const girarDir = (a, b, k, out) => out.copy(a).applyQuaternion(qUno.identity().slerp(qGiro.setFromUnitVectors(a, b), k));
  const salto = (pos, tgt, giro, dur, extra = {}) => {
    const desde = {pos: camera.position.clone(), tgt: controls.target.clone()};
    const dist0 = Math.max(60, desde.tgt.distanceTo(desde.pos)), dir0 = desde.tgt.clone().sub(desde.pos).normalize();
    const rumbo = tgt.clone().sub(desde.pos), dirM = rumbo.lengthSq() > 1 ? rumbo.normalize() : dir0.clone();
    const dirF = tgt.clone().sub(pos), distF = Math.max(1, dirF.length()); dirF.normalize();
    // Hacia atrás: la cámara se mueve al revés de donde mira al terminar de girar (alejarse, volver a la vista global).
    const atras = pos.clone().sub(desde.pos).dot(dirM) < 0;
    giro = Math.min(1.05, Math.max(.3, giro * dir0.angleTo(dirM) / (Math.PI / 2))); // girar 150° toma más que girar 30°: sin latigazos
    return {t0: M.t, giro, dur, desde, dir0, dirM, dirF, dist0, distF, hasta: {pos, tgt}, vel: 0, carga: 0, atras, d: new THREE.Vector3(), d2: new THREE.Vector3(), ...extra};
  };
  /** Cambia el destino del viaje en curso hacia `s` (llegaron datos y cambió el encuadre) sin salto: se recalcula el origen
      para que la cámara siga en el mismo punto. Solo en la primera mitad; después, false y el sector encuadra al llegar. */
  M.retocarVuelo = (s, pos, tgt) => {
    const v = M.vuelo; if (!v || v.s !== s || v.vista) return false;
    const k = Math.max(0, Math.min(1, (M.t - v.t0 - v.giro * SOLAPE) / v.dur)), kp = ease(k);
    if (k > .5) return false;
    v.desde.pos = camera.position.clone().addScaledVector(pos, -kp).divideScalar(1 - kp);
    v.hasta = {pos: pos.clone(), tgt: tgt.clone()};
    v.dirF = tgt.clone().sub(pos); v.distF = Math.max(1, v.dirF.length()); v.dirF.normalize();
    return true;
  };
  /** Avanza un salto; devuelve true al llegar. */
  const avanzarSalto = v => {
    const T = M.t - v.t0, g = suave(Math.min(1, T / v.giro));
    const k = Math.max(0, Math.min(1, (T - v.giro * SOLAPE) / v.dur)), kp = ease(k);
    v.carga = k > 0 ? 1 - k : g; v.vel = Math.sin(Math.PI * Math.min(1, k * 1.08));
    camera.position.lerpVectors(v.desde.pos, v.hasta.pos, kp);
    girarDir(v.dir0, v.dirM, g, v.d2); // primero hacia el destino…
    girarDir(v.d2, v.dirF, suave(Math.max(0, Math.min(1, (k - .3) / .7))), v.d); // …y en la segunda mitad, a la mirada final
    controls.target.copy(camera.position).addScaledVector(v.d, v.dist0 + (v.distF - v.dist0) * kp);
    if (k >= 1) controls.target.copy(v.hasta.tgt); // exacto al llegar
    return k >= 1;
  };
  /* Toma (v31): la cámara gira alrededor de lo que mira, sube o baja y se acerca. `lineal`: giro a ritmo constante (cine). */
  const EJE_Y = new THREE.Vector3(0, 1, 0);
  M.tomar = (giro, alza, acerca, dur, lineal = false) => {
    const tgt = controls.target.clone();
    M.toma = {t0: M.t, dur, tgt, off: camera.position.clone().sub(tgt), giro, alza, acerca, lineal};
  };
  const avanzarToma = () => {
    const v = M.toma; if (!v || M.vuelo || M.viaje) return;
    const k = Math.min(1, (M.t - v.t0) / v.dur), e = v.lineal ? k : k * k * (3 - 2 * k), off = v.off.clone().applyAxisAngle(EJE_Y, v.giro * e);
    off.y += v.off.length() * v.alza * e; off.multiplyScalar(1 + (v.acerca - 1) * e);
    camera.position.copy(v.tgt).add(off); controls.target.copy(v.tgt);
    if (k >= 1) M.toma = null;
  };
  /* Cine (v32): recorre todo (Órbitas, cada sistema, Memoria, MCP, Historial y Archivos). En cada sitio da una vuelta
     lenta de 15 s alrededor de lo que mira y salta al siguiente con el túnel. Cualquier toque, rueda o tecla lo detiene. */
  M.cine = (() => {
    const VUELTA = 15;
    let activo = false, turno = 0, actual = null;
    const hasta = (cond, mi, max) => new Promise(r => { const t0 = performance.now(); const f = () => mi !== turno ? r(false) : cond() || performance.now() - t0 > max ? r(true) : requestAnimationFrame(f); f(); });
    const pausa = (ms, mi) => new Promise(r => setTimeout(() => r(mi === turno), ms));
    const sitios = () => ['orbes', ...hijos.ids().map(id => 'sis:' + id), 'memoria', 'mcp', 'historial', 'archivos'];
    async function bucle(mi) {
      for (let i = 0; mi === turno; i++) {
        const l = sitios(), s = l[i % l.length]; actual = s;
        if (s.startsWith('sis:')) M.verSistema(s.slice(4));
        else if (s === 'orbes' && M.sector === 'orbes') M.verSistema('principal');
        else M.irASector(s, {forzar: true});
        M.efectos.recorrido = (M.efectos.recorrido ?? 0) + 1;
        if (!await hasta(() => !M.vuelo && !M.viaje && !M.pendiente, mi, 9000)) return;
        if (!await pausa(300, mi)) return;
        M.tomar(i % 2 ? -1.7 : 1.7, .08, .92, VUELTA, true); // ~100° en 15 s: se nota el giro, no marea
        if (!await hasta(() => !M.toma, mi, (VUELTA + 5) * 1000)) return;
      }
    }
    return {
      activo: () => activo, actual: () => activo ? actual : null,
      iniciar() { if (activo || !M.ok) return; VIS?.directora.parar(); activo = true; $('btn-cine').setAttribute('aria-pressed', 'true'); bucle(++turno); },
      parar() { if (!activo) return; activo = false; turno++; actual = null; M.toma = null; $('btn-cine').setAttribute('aria-pressed', 'false'); },
    };
  })();
  const avanzarViaje = () => {
    const v = M.viaje; if (!v) return;
    if (avanzarSalto(v)) { M.viaje = null; limites(); }
  };
  const ease = k => k < .5 ? 4 * k * k * k : 1 - (-2 * k + 2) ** 3 / 2;
  /** Vuela (o salta, con «Reducido») a un sector. Solo lo llama una acción del usuario: nunca `alMostrar`, el SSE ni abrir un documento. */
  M.irASector = (s, o = {}) => {
    M.lanzamiento?.terminar(false); // cambiar de vista corta la animación
    const d = SECTORES[s]; if (!d || (s === M.sector && !M.vuelo && !o.forzar)) return;
    const antes = M.sector;
    if (antes === 'orbes') M.focoOrbe = M.foco;
    M.sector = s; M.efectos.sectores = (M.efectos.sectores ?? 0) + 1;
    M.alCambiarSector?.(s, true);
    if (reducir) { M.vuelo = null; aterrizarSector(s); return; }
    Object.assign(controls, {minDistance: 1, maxDistance: 100000}); // sin límites mientras vuela
    const hasta = o.hasta ?? {pos: new THREE.Vector3(...d.pos), tgt: new THREE.Vector3(...d.tgt)};
    if (s === 'orbes' && !o.hasta) { hasta.pos.add(sis.centro); hasta.tgt.add(sis.centro); } // aterriza en el sistema de la pestaña visible, sin salto al final
    M.vuelo = salto(hasta.pos, hasta.tgt, .55, 1.3, {s, vista: o.vista});
  };
  const avanzarVuelo = () => {
    const v = M.vuelo; if (!v) return;
    if (!avanzarSalto(v)) return;
    M.vuelo = null;
    if (!v.vista) { aterrizarSector(v.s, false); return; } // la cámara ya está en su destino: recolocarla daba un salto si el encuadre cambió en pleno viaje
    aterrizarSector(v.s, false); // ya está donde debe: no se recoloca la cámara
    M.vista = v.vista; M.transicion = -9; if (M.seguir?.id !== M.vista.id) M.seguir = null;
    if (M.foco && v.vista.tipo !== 'principal') { M.foco = null; M.sombras(); }
    limites();
  };
  /* Seguir un orbe de un sistema hijo (su director o un subagente): la cámara lo acompaña en su órbita. Si estás en otra
     vista, primero viaja a ese sistema. Tocar otra vez el mismo orbe lo suelta. */
  M.seguir = null;
  M.seguirOrbe = (id, sub = null) => {
    if (M.seguir?.id === id && M.seguir.sub === sub) { M.seguir = null; objetivoDist = D0; M.transicion = M.t; return; }
    M.seguir = {id, sub, listo: false};
    if (M.vista.tipo !== 'hijo' || M.vista.id !== id) { const s = M.seguir; M.verSistema(id); M.seguir = s; }
  };
  M.enfocar = id => {
    if (id) M.seguir = null;
    if (M.sector !== 'orbes' || M.vuelo) { M.focoOrbe = id; return; } // fuera de las órbitas, abrir o cerrar algo no mueve la cámara
    if (id && M.vista.tipo !== 'principal') M.verSistema('principal'); // inspeccionar a un agente tuyo te trae de vuelta
    M.foco = id; M.transicion = M.t; M.retTs = M.t; M.sombras(); objetivoDist = id ? (id === cfg.director ? 150 : 130) : 770;
  };
  let ultimoCuadro = 0, cuadros = 0, ventana = performance.now(), dtMedio = 1 / 60;
  // Reposo (v32): en Órbitas, sin nadie trabajando, sin órdenes en vuelo y sin que toques nada, la escena va a 30 cuadros
  // (20 si además la cámara está quieta). Cualquier gesto o evento la devuelve a 60 en el cuadro siguiente.
  M.gesto = performance.now();
  for (const ev of ['pointermove', 'pointerdown', 'wheel', 'keydown']) cont.addEventListener(ev, () => { M.gesto = performance.now(); }, {passive: true});
  const enReposo = ahora => {
    if (M.sector !== 'orbes' || M.vuelo || M.viaje || M.lanzamiento || M.tocando || ahora - M.gesto < 2500 || M.t - (M.transicion ?? -9) < 2) return 0;
    if (sis.pulsos.length) return 0;
    for (const nd of sis.nodos.values()) if (nd.estado === 'trabajando' || nd.estado === 'pensando' || nd.nace !== null || nd.sale !== null) return 0;
    return controls.autoRotate ? 30 : 20;
  };
  // Resolución adaptativa en Órbitas (v32): si a 60 cuadros con foco no se llega a 45 por 3 s, baja la resolución un paso
  // (hasta ×1); con 10 s holgados (≥ 58), la sube. Es lo mismo que la constelación hace con su calidad.
  const RATIO_MAX = Math.min(devicePixelRatio, 2);
  let lentos = 0, holgados = 0;
  const ajustarResolucion = fps => {
    const r = M.ratioOrbes ?? RATIO_MAX;
    if (fps < 45) { holgados = 0; if (++lentos >= 3 && r > 1) { M.ratioOrbes = Math.max(1, r - .25); lentos = 0; M.aplicarConstelacion?.(); } }
    else if (fps >= 58) { lentos = 0; if (++holgados >= 10 && r < RATIO_MAX) { M.ratioOrbes = Math.min(RATIO_MAX, r + .25); holgados = 0; M.aplicarConstelacion?.(); } }
    else lentos = holgados = 0;
  };
  renderer.setAnimationLoop(() => {
    if (document.hidden || M.pausado) return;
    const ahora = performance.now();
    // Tope: el de la calidad baja; si no, 60 (un monitor de 144 Hz no dibuja 144 veces la misma escena) y 30 si usas otra
    // ventana (Lince a la vista en otro monitor sigue animado, a mitad de costo de GPU).
    M.reposo = enReposo(ahora);
    const tope = M.topeFps || Math.min(document.hasFocus() ? 60 : 30, M.reposo || 60);
    if (ahora - ultimoCuadro < 1000 / tope - 5) return;
    ultimoCuadro = ahora; cuadros++;
    if (ahora - ventana >= 1000) { // si la ventana estuvo oculta, esa medida no cuenta
      if (ahora - ventana < 2500) {
        M.fps = cuadros * 1000 / (ahora - ventana);
        if (M.sector !== 'orbes' && !M.vuelo && document.hasFocus()) vigilarFps(M.fps); // sin foco va a 30 a propósito: no es lentitud
        else if (M.sector === 'orbes' && !M.reposo && !M.vuelo && !M.viaje && document.hasFocus()) ajustarResolucion(M.fps); // en reposo va lento a propósito
      }
      cuadros = 0; ventana = ahora;
    }
    // En pleno viaje, un cuadro trabado (carga de datos, GC) no adelanta el reloj más que un cuadro normal: se nota como pausa
    // mínima, no como salto. Con pocos fps parejos no frena nada (se compara con el promedio reciente, no con 60 Hz).
    const crudo = Math.min(reloj.getDelta(), .1), dt = M.vuelo || M.viaje ? Math.min(crudo, Math.max(1 / 60, dtMedio * 1.2)) : crudo;
    dtMedio += (crudo - dtMedio) * (crudo > dtMedio * 2 ? .02 : .1); M.t += dt; const t = M.t;
    const W = cont.clientWidth, H = cont.clientHeight;
    const vistaActiva = {vel: M.vel, foco: M.foco, cuota: id => M.cuotas.get(id) ?? 0, trabajo: id => M.trabajo.get(id) ?? 0, atenuado, restante: M.restante, cuentaDir: S.cuentaDe.get(cfg.director), eclipse: eclipseDe, piensa: S.est.get(cfg.director) === 'pensando', tecla: M.tecla ?? -9, ancho: W, alto: H, detalle: true};
    principal.cuadro(t, dt, sis === principal ? vistaActiva : {vel: M.vel, foco: null, cuota: () => 0, trabajo: () => 0, atenuado: () => 1, piensa: false, ancho: W, alto: H, detalle: true});
    ses3d.cuadro(t, dt, {vel: M.vel, ancho: W, alto: H}, sis, vistaActiva);
    hijos.cuadro(t, dt, {vel: M.vel, ancho: W, alto: H});
    // Rocas: lo que espera turno en la pestaña visible (mensajes en cola y puestos esperando). Con calidad 1 no hay.
    const enCola = (S.cola?.length ?? 0) + [...sis.nodos.values()].filter(nd => nd.estado === 'esperando').length;
    M.asteroides.fijar('principal', {centro: sis.centro, n: M.calidadEscena() >= 2 ? enCola : 0, color: 0xE59A38, radio: 350});
    M.asteroides.cuadro(t, dt);
    motas.cuadro(t, dt);
    avanzarVuelo();
    VIS.cuadro(t);
    for (const c of constelaciones()) c.cuadro(t);
    avanzarViaje();
    avanzarToma();
    M.lanzamiento?.cuadro(ahora);
    if (M.vista.tipo === 'hijo' && !hijos.centro(M.vista.id)) M.verSistema('principal');
    const enOrbes = M.sector === 'orbes' && !M.vuelo && !M.viaje && !M.lanzamiento;
    const sigue = enOrbes && M.seguir && M.vista.tipo === 'hijo' && M.vista.id === M.seguir.id ? hijos.posOrbe(M.seguir.id, M.seguir.sub, v2) : null;
    if (sigue && !M.seguir.listo) { M.seguir.listo = true; M.transicion = M.t; M.retTs = M.t; objetivoDist = M.seguir.sub ? 130 : 150; } // al llegar, se acerca
    const foco = enOrbes ? (sigue ? 'hijo' : M.foco) : null, fp = sigue ?? (foco ? sis.posMundo(foco === cfg.director ? sis.nucleo.id : foco, v2) : centroDeVista()); // mira + cámara
    if (foco) { mira.position.copy(fp); const c = Math.min(1, (t - M.retTs) / .35); mira.scale.setScalar(40 * (1 + .7 * (1 - c * c))); mira.material.opacity = c; }
    else mira.material.opacity = 0;
    if (enOrbes) {
      // Suavizado por tiempo, no por cuadro: a 30 fps (Lince sin foco) la cámara llega igual que a 60.
      const k = f => 1 - Math.pow(1 - f, dt * 60);
      controls.target.lerp(fp, reducir ? 1 : k(.07));
      if (t - M.transicion < 1.4) {
        v1.copy(camera.position).sub(controls.target);
        v1.setLength(v1.length() + (objetivoDist - v1.length()) * k(.06));
        camera.position.copy(controls.target).add(v1);
      }
    }
    controls.autoRotate = enOrbes && !reducir && M.autoRot && !M.tocando && !foco && M.vista.tipo !== 'global'; // girando se saldrían del encuadre
    cont.classList.toggle('global', M.vista.tipo === 'global' && M.sector === 'orbes' && !M.lanzamiento);
    const alejada = Math.min(1, Math.max(0, (camera.position.distanceTo(controls.target) - 1200) / 1200));
    // el polvo de estrellas acompaña a la cámara solo lejos de las órbitas (arriba hay paralaje; en las órbitas queda como siempre)
    // …y desde la vista global envuelve a la cámara (visto desde fuera sería una nube).
    cielo.position.copy(camera.position); cielo.visible = M.calidadEscena() >= 3;
    if (M.calidadEscena() >= 4) M.cielo8k();
    fondo.position.copy(controls.target).multiplyScalar(.85 * Math.min(1, Math.max(0, (controls.target.length() - 400) / 200))).lerp(camera.position, alejada);
    // alerta del sistema: el halo del director vira apenas hacia bermellón
    M.nucleo.halo.material.color.lerp(M.alerta ? colores.berm : colores.ambar, .04);
    if (!M.lanzamiento) controls.update(); // durante el lanzamiento la cámara la lleva él (y el ratón)
    renderer.render(scene, camera); VIS.despuesDeRender(); labelR.render(scene, camera);
    repelerEtiquetas(t);
  });
  /* Repulsión de las cajas de nombre de los orbes (v29): si dos se tapan, se empujan hasta verse las dos.
     La posición se mide cada ~120 ms (leerla fuerza un layout); el desplazamiento se suaviza en cada cuadro con `translate`,
     que se suma al `transform` que pone CSS2DRenderer en la caja de fuera sin pisarlo. */
  const empuje = new WeakMap(); let tRepeler = 0, cajasVivas = [];
  function repelerEtiquetas(t) {
    if (M.sector !== 'orbes') { if (cajasVivas.length) { cajasVivas.forEach(el => { el.style.translate = ''; empuje.delete(el); }); cajasVivas = []; } return; }
    if (t - tRepeler > .12) {
      tRepeler = t;
      const els = [...labelR.domElement.querySelectorAll('.nodo3d-r > *')].filter(el => el.parentElement.style.display !== 'none' && el.offsetParent);
      for (const el of cajasVivas) if (!els.includes(el)) { el.style.translate = ''; empuje.delete(el); }
      cajasVivas = els;
      const c = els.map(el => {
        const r = el.getBoundingClientRect(), e = empuje.get(el) ?? {x: 0, y: 0, ox: 0, oy: 0};
        empuje.set(el, e);
        return {e, x: r.left - e.x, y: r.top - e.y, w: r.width, h: r.height, ox: 0, oy: 0};
      }).filter(b => b.w > 0);
      for (let it = 0; it < 10; it++) {
        let quieto = true;
        for (let a = 0; a < c.length; a++) for (let b = a + 1; b < c.length; b++) {
          const A = c[a], B = c[b], m = 3;
          const dx = Math.min(A.x + A.ox + A.w, B.x + B.ox + B.w) - Math.max(A.x + A.ox, B.x + B.ox) + m;
          const dy = Math.min(A.y + A.oy + A.h, B.y + B.oy + B.h) - Math.max(A.y + A.oy, B.y + B.oy) + m;
          if (dx <= 0 || dy <= 0) continue;
          quieto = false;
          // Se empuja por el eje que menos cuesta; cada una cede la mitad.
          if (dy <= dx) { const s = (A.y + A.oy + A.h / 2 <= B.y + B.oy + B.h / 2 ? -1 : 1) * dy / 2; A.oy += s; B.oy -= s; }
          else { const s = (A.x + A.ox + A.w / 2 <= B.x + B.ox + B.w / 2 ? -1 : 1) * dx / 2; A.ox += s; B.ox -= s; }
        }
        if (quieto) break;
      }
      for (const b of c) { b.e.ox = b.ox; b.e.oy = b.oy; }
      // Una tarjeta de resultado tiene prioridad: la etiqueta que queda debajo se atenúa en vez de leerse a medias.
      const res = [...document.querySelectorAll('.vis-res')].map(x => x.getBoundingClientRect());
      els.forEach((el, i) => { const b = c[i]; el.classList.toggle('tapada', !!b && res.some(r => b.x + b.ox < r.right && b.x + b.ox + b.w > r.left && b.y + b.oy < r.bottom && b.y + b.oy + b.h > r.top)); });
    }
    for (const el of cajasVivas) {
      const e = empuje.get(el); if (!e) continue;
      const k = reducir ? 1 : .25;
      e.x += (e.ox - e.x) * k; e.y += (e.oy - e.y) * k;
      el.style.translate = Math.abs(e.x) + Math.abs(e.y) < .5 ? '' : `${e.x.toFixed(1)}px ${e.y.toFixed(1)}px`;
    }
  }
  // Agentes que esta ventana nunca había visto (uno recién añadido en la configuración) nacen del núcleo. La primera vez, solo se anotan.
  const vistos = ls.get('lince.agentes-vistos'), ids = [...M.nodos.keys()];
  if (Array.isArray(vistos)) for (const id of ids) if (!vistos.includes(id)) M.nacer(id);
  ls.set('lince.agentes-vistos', [...new Set([...(Array.isArray(vistos) ? vistos : []), ...ids])]);
  M.ok = true;
  if (activa) { M.cambiarSesion(); repintarNodos(); } // la pestaña se eligió antes de que existiera la escena
  const base3d = {THREE, CSS2DObject, scene, camera, renderer, controls, M, h, contenedor: cont, reducir: () => reducir,
    prefs: () => ({calidad: PREFS?.apariencia.constelacion_calidad ?? 3, max: PREFS?.apariencia.constelacion_max_nodos ?? 0, girar: PREFS?.apariencia.constelacion_girar ?? true})};
  CONST = crearArchivos({...base3d, sesion: () => activa?.id, tocadosHoy, puedeEnlazar: () => true, elegirCarpeta: alElegir => modalNueva({elegir: alElegir, titulo: 'Raíz del cerebro de archivos'}), alElegir: mostrarEnArbol, leer: abrirNota, adjuntar: adjuntarRuta, accionesNota: ruta => [h('button', {type: 'button', class: 'c-btn', text: 'Abrir en pestaña', onclick: () => abrirEnPestana(ruta)}), ...botonHistorial(ruta)]});
  MEMO = crearArchivos({...base3d, sector: 'memoria', origen: ORIGEN_MEMORIA, paleta: PALETA_MEMORIA, piel: [.82, .6, .45], sesion: () => activa?.id,
    url: ses => `/api/sesiones/${ses}/constelacion/memoria`,
    leer: (ruta, nom) => abrirDoc(nom, ruta), leerTexto: (titulo, texto) => mostrarDoc('texto', titulo, '', Promise.resolve(texto)), adjuntar: adjuntarRuta,
    irAConversacion: id => alLlegar('historial', () => EPIS.enfocarConversacion(id)),
    irAArchivo: nom => alLlegar('archivos', () => { if (!CONST.buscarTexto(nom.split(/[\\/]/).pop())) avisoFlotante(`«${nom}» no está en el cerebro de Archivos.`); })});
  EPIS = crearHistorial({...base3d, abrirConversacion, exportar, verArchivos, alCambiarHistorial: () => cargarHistorial()});
  HERR = crearHerramientas({...base3d, nombreAgente: nombre, colorAgente: id => colorOk(cfg.porId.get(id)?.color)});
  // Grupos de sistemas agénticos (v29): sus miembros se juntan en un anillo propio, envueltos en una nebulosa de su color.
  const nebGrupos = new THREE.Group(); scene.add(nebGrupos);
  const soltarNebulosas = () => nebGrupos.children.slice().forEach(o => { o.traverse(x => { if (x.isCSS2DObject) x.element.remove(); x.material?.dispose(); }); o.removeFromParent(); });
  function agrupar(lista) {
    const {lista: gs, de} = AG.grupos(), vistos = lista.filter(s => s.pos && (s.fase !== 'archivado' || AG.verArchivados()));
    soltarNebulosas();
    const salida = lista.map(s => ({...s}));
    gs.forEach((g, gi) => {
      const miembros = salida.filter(s => de[s.id] === g.id && vistos.some(v => v.id === s.id)).sort((a, b) => a.id.localeCompare(b.id));
      if (!miembros.length) return;
      // Ancla: el rumbo del primer miembro, más afuera que los sueltos (2400–3300) para no chocar con ellos.
      const a0 = Math.atan2(miembros[0].pos[2], miembros[0].pos[0]) + gi * .9, n = miembros.length;
      const centro = new THREE.Vector3(Math.cos(a0) * 4400, 0, Math.sin(a0) * 4400);
      const r = n === 1 ? 0 : 600 / Math.sin(Math.PI / n); // ~1200 entre vecinos: cerca, sin tocarse
      miembros.forEach((s, i) => { const q = i / n * 6.2832; s.pos = [centro.x + Math.cos(q) * r, -60 + (i % 2) * 90, centro.z + Math.sin(q) * r]; });
      const color = new THREE.Color(g.color), ext = r + 750;
      for (const [x, y, z, k, o] of [[0, 0, 0, 2.6, .26], [-.45, -.08, .3, 1.7, .16], [.5, .06, -.35, 1.6, .15], [.1, .12, .55, 1.3, .12]]) {
        const sp = halo(color, ext * k, o); sp.position.set(centro.x + x * ext, y * ext, centro.z + z * ext); sp.renderOrder = -6; nebGrupos.add(sp);
      }
      const et = h('div', {class: 'grupo3d', text: g.nombre}); et.style.color = g.color;
      // El nombre va bajo el plano del grupo: la cámara mira desde arriba, así queda debajo de las etiquetas de sus sistemas.
      const lab = new CSS2DObject(et); lab.position.set(centro.x, -650, centro.z); nebGrupos.add(lab);
    });
    M.efectos.grupos = gs.length;
    return salida;
  }
  AG.alCambiar(lista => {
    hijos.actualizar(agrupar(lista));
    $('btn-estudio').hidden = !cfg.estudio || hijos.hubbles().length > 0; // con un Hubble en órbita, el botón es él
    // Los hijos están lejos: solo entonces hace falta ver más allá.
    const far = hijos.ids().length ? 20000 : 9000;
    if (camera.far !== far) { camera.far = far; camera.updateProjectionMatrix(); }
  });
  AG.cargar();
  // La resolución y el tope de cuadros de la calidad solo rigen en la constelación: las órbitas quedan como siempre.
  M.aplicarConstelacion = () => {
    const {calidad, max} = base3d.prefs(), enConstelacion = M.sector !== 'orbes', c = calidadDe(calidad);
    const ratio = enConstelacion ? c.pixel(devicePixelRatio) : M.ratioOrbes ?? Math.min(devicePixelRatio, 2);
    if (renderer.getPixelRatio() !== ratio) renderer.setPixelRatio(ratio);
    M.topeFps = enConstelacion ? c.fps : 0;
    for (const c of constelaciones()) c.calidad(calidad);
    CONST.maximo(max);
  };
  let apagados = [];
  M.alCambiarSector = (s, empezando) => {
    M.aplicarConstelacion();
    for (const c of constelaciones()) c.sector(s, !!empezando);
    if (s === 'archivos' && !empezando && !localStorage.getItem('lince.tip-archivos')) { // una sola vez
      localStorage.setItem('lince.tip-archivos', '1');
      avisoFlotante('Archivos: tu memoria en 3D · Ctrl+F para buscar · ▸ más controles · Alt+1…6 cambia de vista.');
    }
    if (s === 'orbes' || !empezando) { // arriba, nada de las órbitas se dibuja ni se etiqueta (sus enlaces no se recortan solos)
      const abajo = s === 'orbes';
      labelR.domElement.classList.toggle('fuera', !abajo);
      for (const o of apagados) o.visible = true;
      // Desde la constelación se mira hacia abajo: sin esto se verían las órbitas, la rejilla y sus orbes al fondo.
      apagados = abajo ? [] : scene.children.filter(o => o.visible && !o.isLight && ![fondo, cielo, ...constelaciones().map(c => c.grupo)].includes(o));
      for (const o of apagados) o.visible = false;
    }
  };
  // Dos cuadros: el primero ya está en pantalla; entonces el 3D entra y el provisional sale, cruzándose.
  requestAnimationFrame(() => requestAnimationFrame(() => {
    cont.classList.add('listo'); $('previo3d').classList.add('fuera');
    setTimeout(() => $('previo3d').remove(), 450);
    window.__carga?.listo('mapa');
    cargarTrabajo(true);
  }));
}

/* Sin WebGL (o si el 3D falla) queda el provisional, con los agentes en órbita plana y clicables. */
function mapa2D() {
  const cont = $('mapa3d');
  cont.querySelectorAll('canvas, .labels3d').forEach(x => x.remove());
  const ul = $('orbita2d'), otros = cfg.agentes.filter(a => a.id !== cfg.director);
  const boton = (a, x, y) => {
    const b = h('button', {type: 'button', class: 'nodo2d' + (a.activo ? '' : ' apagado'), 'data-id': a.id, title: 'Abrir el inspector', onclick: () => abrirInspector(a.id), oncontextmenu: ev => { ev.preventDefault(); menuOrbe(a.id, ev.clientX, ev.clientY); }},
      h('strong', {text: a.nombre}), h('span', {text: a.activo ? 'descansando' : 'apagado'}));
    b.style.setProperty('--c', colorOk(a.color));
    const li = h('li', {}, b); li.style.left = x + '%'; li.style.top = y + '%';
    return li;
  };
  const dir = cfg.porId.get(cfg.director);
  ul.replaceChildren(...(dir ? [boton(dir, 50, 50)] : []), ...otros.map((a, i) => {
    const q = i / otros.length * 6.2832 - 1.5708;
    return boton(a, 50 + 36 * Math.cos(q), 50 + 34 * Math.sin(q));
  }));
  ul.hidden = false;
  cont.append(h('p', {class: 'sin3d', text: 'Sin mapa 3D: el chat, la bitácora y los cajones funcionan igual.'}));
  // Los sistemas hijos, en fila bajo el principal; el detalle está en la pestaña Agentes.
  fetch('/api/sistemas').then(r => r.json()).then(({sistemas}) => {
    cont.querySelector('.hijos2d')?.remove();
    const vivos = sistemas.filter(s => s.fase !== 'archivado');
    if (vivos.length) cont.append(h('div', {class: 'hijos2d'}, ...vivos.map(s => h('button', {type: 'button', class: 'btn peq', title: s.equipo.map(e => e.nombre).join(', '),
      text: `${s.nombre} · ${s.equipo.length} agente(s)`, onclick: () => mostrarModulo('agentes', {usuario: true})}))));
  }).catch(() => {});
  window.__carga?.listo('mapa');
}

/* Diagnóstico de las CLIs: «sin CLI» en el orbe de la que no se encuentra. */
const DIAG = new Map();
async function cargarDiag() {
  try {
    const l = await (await fetch('/api/diagnostico')).json();
    DIAG.clear(); for (const d of l) DIAG.set(d.id, d);
    if (M.ok) repintarNodos();
  } catch { /* sin servidor: ya lo dice el indicador de conexión */ }
}
/** Los agentes que no son Claude no se pueden restringir por ruta. */
const puedeVerLince = a => !a.claude && a.id !== cfg.director;
function directorEfectivo() {
  const base = cfg.porId.get(cfg.director);
  const ovId = activa?.directorModelo ?? null;
  if (ovId) {
    const m = cfg.modelos.find(x => x.id === ovId);
    if (m) return {modeloId: m.id, modelo: m.etiqueta || m.nombre, nombreCorto: m.nombre, color: m.color || base?.color || AMBAR, override: true, proveedor: m.proveedor};
  }
  const gId = cfg.directorModelo ?? base?.modelo_id ?? null;
  const gm = gId ? cfg.modelos.find(x => x.id === gId) : null;
  return {modeloId: gId, modelo: base?.modelo || gm?.etiqueta || 'Director', nombreCorto: gm?.nombre || base?.modelo || 'Director', color: base?.color || gm?.color || AMBAR, override: false, proveedor: base?.proveedor ?? gm?.proveedor};
}
function pintarNodo(id) {
  const n = id === cfg.director ? M.nucleo : M.nodos.get(id);
  if (!M.ok || !n) return;
  const e = S.est.get(id) ?? 'inactivo', a = cfg.porId.get(id);
  if (!a) return;
  const apagado = id !== cfg.director && !a.activo;
  const [texto, clave] = apagado ? ['apagado', 'apagado'] : msgEstado(e);
  n.apagado = apagado; n.label.classList.toggle('apagado', apagado);
  const dirEf = id === cfg.director ? directorEfectivo() : null;
  const modeloTxt = dirEf ? dirEf.modelo : a.modelo;
  const colorTxt = colorOk(dirEf ? dirEf.color : a.color);
  if (id !== cfg.director) n.estado = e;
  else {
    n.mesh.material.color?.set(colorTxt); // con aspecto «planetas» el núcleo lleva la superficie de sol (sin color propio)
    for (const j of n.jaulas) j.material.color.set(colorTxt);
  }
  n.label.dataset.e = clave;
  n.label.style.setProperty('--c', colorTxt);
  const nn = n.label.querySelector('.nn'), nm = n.label.querySelector('.nm');
  if (nn) nn.textContent = id === cfg.director && sesiones.size > 1 ? activa.nombre : a.nombre; // con varias pestañas, cada director lleva el nombre de su chat
  if (nm) nm.textContent = modeloTxt;
  n.label.querySelector('.ne').textContent = texto;
  // la etiqueta visible es nombre, modelo y estado; los avisos quedan en el tooltip y en el inspector
  const ve = !!activa?.veOrq && puedeVerLince(a);
  const avisos = [DIAG.get(id)?.existe === false ? 'sin CLI' : '', ve ? 'puede ver Lince' : '', a.lectura_sin_garantia ? 'solo lectura no garantizado' : ''].filter(Boolean);
  n.label.title = [modeloTxt, ...avisos].join(' · ');
  n.label.setAttribute('aria-label', [a.nombre, modeloTxt, texto, ...avisos].join(', ') + '. Clic para inspeccionar');
}
function repintarNodos() {
  for (const a of cfg.agentes) {
    pintarNodo(a.id);
    const nd = M.nodos.get(a.id); if (nd) nd.vuelo = S.enVuelo.get(a.id) ?? 0;
  }
}
function vuelo(id) { if (!esActiva()) return; const n = M.nodos.get(id); if (n) n.vuelo = S.enVuelo.get(id) ?? 0; }
const pulso3d = (id, color, reversa, etiqueta, falla) => { if (esActiva() && M.ok) M.pulso(id, new THREE.Color(color), reversa, etiqueta, falla); };

function setEstado(id, e, ts) {
  S.est.set(id, e);
  if (!M.ok && esActiva() && cfg.porId.get(id)?.activo !== false) { const n = document.querySelector(`.nodo2d[data-id="${id}"] span`); if (n) n.textContent = msgEstado(e)[0]; }
  if (e === 'inactivo') {
    S.enVuelo.set(id, 0); vuelo(id);
    for (const o of S.ordenes.values()) if (o.para === id && !o.t1) { o.t1 = ts; o.ok = false; o.cancelada = true; refrescarTarjeta(o.id, true); }
    S.sucio = true;
  }
  if (esActiva()) { pintarNodo(id); if (S.sel === id) pintarCabInsp(); pintarCola(); }
  else if (M.ok) { // otra pestaña: su sistema también muestra quién trabaja
    const o = [...sesiones.values()].find(x => x.S === S), nd = o && M.solDeSesion(o.id)?.nodos.get(id);
    if (nd && cfg.porId.get(id)?.activo !== false) { nd.estado = e; nd.label.querySelector('.ne').textContent = msgEstado(e)[0]; }
  }
}

/* ---------- MCP integrado ---------- */
const mcpUi = { data: null, t: 0, items: new Map() };
async function cargarMcp() {
  mientras($('mcp'), 5);
  try {
    const r = await (await fetch('/api/mcp')).json();
    mcpUi.data = r; renderMcp();
    $('mcp-est').textContent = r.cargando ? 'consultando claude mcp list… (~15 s)' : r.error ? 'error: ' + recortar(r.error, 60) : `${r.mcp.length} servidores de Claude`;
    clearTimeout(mcpUi.t);
    if (r.cargando) mcpUi.t = setTimeout(cargarMcp, 2000);
  } catch (e) { $('mcp-est').textContent = 'no se pudo leer /api/mcp'; }
}
async function asignarMcp(agente, mcp, activo) {
  try {
    const r = await fetch('/api/mcp/asignar', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({agente, mcp, activo})});
    if (!r.ok) $('mcp-est').textContent = 'no se pudo asignar: ' + recortar(await r.text(), 80);
  } catch (e) { $('mcp-est').textContent = 'no se pudo asignar'; }
  cargarMcp();
}
function renderMcp() {
  const ul = $('mcp'); ul.replaceChildren(); mcpUi.items.clear();
  const d = mcpUi.data; if (!d) return;
  if (!d.mcp.length) ul.append(h('li', {class: 'vacio', text: 'Sin datos todavía.'}));
  for (const m of d.mcp) {
    const li = h('li', {}, h('div', {class: 'f1'}, h('span', {class: 'pt', 'data-e': m.estado, title: m.detalle}),
      h('span', {class: 'nom', text: m.nombre, title: m.nombre}), h('span', {class: 'n', text: String(S.usos.get(norm(m.nombre)) ?? 0)})),
      h('div', {class: 'dest', text: `${m.origen} · ${m.destino || m.detalle}`, title: m.destino}));
    if (m.asignable) {
      const chips = h('div', {class: 'chips-ag', role: 'group', 'aria-label': `Agentes con ${m.nombre}`});
      for (const id of d.destinos) {
        const on = m.agentes.includes(id);
        chips.append(h('button', {class: 'chipag', type: 'button', 'aria-pressed': String(on), text: nombre(id), onclick: () => asignarMcp(id, m.nombre, !on)}));
      }
      li.append(chips);
    } else li.append(h('div', {class: 'nota', text: m.origen === 'usuario' ? 'Sin definición en ~/.claude.json.' : 'Solo disponible en sesión normal de Claude.'}));
    li.addEventListener('click', ev => { if (M.ok && M.sector === 'mcp' && !ev.target.closest('button')) HERR.enfocarServidor(m.nombre); });
    ul.append(li); mcpUi.items.set(norm(m.nombre), {li});
  }
}
function sinapsis(agente, srv) {
  S.usos.set(srv, (S.usos.get(srv) ?? 0) + 1);
  if (!esActiva()) return;
  const it = mcpUi.items.get(srv);
  if (it) {
    it.li.querySelector('.n').textContent = String(S.usos.get(srv));
    it.li.classList.add('uso'); clearTimeout(it.t); it.t = setTimeout(() => it.li.classList.remove('uso'), 1500);
  }
  if (reducir || !it || !moduloVisible('mcp')) return;
  const a = (M.nodos?.get(agente)?.label ?? $('nb-' + agente))?.getBoundingClientRect(), b = it.li.getBoundingClientRect();
  if (!a) return;
  const x1 = a.left + a.width / 2, y1 = a.top + a.height / 2, x2 = b.left + 14, y2 = b.top + b.height / 2;
  const p = s('path', {d: `M${x1} ${y1} Q${(x1 + x2) / 2} ${Math.min(y1, y2) - 70} ${x2} ${y2}`, class: 'syn'}, $('sinapsis'));
  setTimeout(() => p.remove(), 1050);
}

/* ---------- memoria de la sesión ---------- */
/* Los hechos los manda el servidor; `recientes` marca los que acaban de llegar para animar su entrada. */
const verTexto = t => t.replaceAll('&lt;', '<');
const porBorrar = new Map(); // texto -> temporizador (5 s para deshacer)
async function cambiarHecho(o, texto, cambio) {
  const r = await fetch(`/api/sesiones/${o.id}/memoria/hecho`, {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({texto, ...cambio})});
  if (!r.ok) avisoFlotante(await r.text(), true);
  cargarMemoria();
  if (M.ok && M.sector === 'memoria') MEMO.cargar();
}
function borrarHecho(x) {
  const o = activa;
  porBorrar.set(x.texto, setTimeout(() => { porBorrar.delete(x.texto); cambiarHecho(o, x.texto, {borrar: true}); }, 5000));
  pintarMem();
}
function editarHecho(li, x) {
  const t = h('textarea', {rows: '3', 'aria-label': 'Texto del hecho'}); t.value = verTexto(x.texto);
  const guardar = () => {
    const v = t.value.trim();
    pintarMem(); // cierra el editor: mientras haya uno abierto no se repinta
    if (v && v !== verTexto(x.texto)) cambiarHecho(activa, x.texto, {nuevo: v});
  };
  t.addEventListener('keydown', ev => {
    if (ev.key === 'Enter' && !ev.shiftKey) { ev.preventDefault(); guardar(); } else if (ev.key === 'Escape') { ev.stopPropagation(); pintarMem(); }
  });
  li.replaceChildren(t, h('div', {class: 'mem-acc'}, h('button', {type: 'button', class: 'll-bot', text: 'Guardar', onclick: guardar}), h('button', {type: 'button', class: 'll-bot', text: 'Cancelar', onclick: pintarMem})));
  t.focus();
}
function filaHecho(x) {
  if (porBorrar.has(x.texto) && !x.global) return h('li', {class: 'borrado'}, h('span', {text: 'Hecho borrado. '}),
    h('button', {type: 'button', class: 'll-bot', text: 'Deshacer', onclick: () => { clearTimeout(porBorrar.get(x.texto)); porBorrar.delete(x.texto); pintarMem(); }}));
  const quien = x.global ? 'global (solo lectura)' : x.quien ? (cfg.porId.get(x.quien)?.nombre ?? x.quien) : 'sin autor';
  const li = h('li', {class: [x.fijado && 'fijado', x.caducado && 'caducado', S.recientes.has(x.texto) && !reducir && 'entra'].filter(Boolean).join(' ')},
    h('time', {title: [x.sesion && `sesión ${x.sesion}`, x.turno && `turno ${x.turno}`].filter(Boolean).join(' · '), text: `${x.cuando || x.fecha} · ${quien}${x.caducado ? ' · caducado' : ''}`}),
    h('span', {class: 'mem-txt', text: verTexto(x.texto)}));
  if (!x.global) {
    const acc = (texto, etiqueta, f, extra = {}) => h('button', {type: 'button', class: 'll-bot', title: etiqueta, 'aria-label': etiqueta, text: texto, onclick: f, ...extra});
    li.append(h('div', {class: 'mem-acc'},
      acc(x.fijado ? '⭐ fijado' : '☆ fijar', x.fijado ? 'Quitar de fijados' : 'Fijar: se inyecta siempre', () => cambiarHecho(activa, x.texto, {fijado: !x.fijado}), {'aria-pressed': String(x.fijado)}),
      acc(x.caducado ? 'vigente' : 'caducar', x.caducado ? 'Volver a inyectarlo' : 'Marcar caducado: no se inyecta', () => cambiarHecho(activa, x.texto, {caducado: !x.caducado})),
      acc('editar', 'Editar', () => editarHecho(li, x)),
      acc('borrar', 'Borrar (5 s para deshacer)', () => borrarHecho(x))));
  }
  return li;
}
function pintarMem() {
  const ol = $('mem'), q = $('mem-buscar').value.trim().toLowerCase(); ol.replaceChildren();
  const c = S.memCosto, p = $('mem-costo');
  if (!c && !S.hechos.length) { mientras(ol, 4); p.textContent = ''; return; }
  p.textContent = c ? `≈ ${miles(c.tokens)} tokens por turno (${miles(c.caracteres)} de ${miles(c.limite)} caracteres)${c.recortada ? ' · ⚠ pasa el límite: lo más viejo no se inyecta' : ''}` : '';
  p.dataset.e = c?.recortada ? 'no' : '';
  const ver = S.hechos.filter(x => !q || verTexto(x.texto).toLowerCase().includes(q));
  if (!ver.length) { ol.append(h('li', {class: 'vacio', text: q ? 'Nada coincide.' : 'Aún no hay hechos. El director los guarda con <recordar>.'})); return; }
  // Fijados arriba; el resto del más nuevo al más viejo.
  for (const x of [...ver].reverse().sort((a, b) => b.fijado - a.fijado)) {
    const li = filaHecho(x);
    li.addEventListener('click', ev => { if (M.ok && M.sector === 'memoria' && !ev.target.closest('button,textarea')) MEMO.enfocarHecho(x.texto); });
    ol.append(li);
  }
}
$('mem-buscar').addEventListener('input', pintarMem);
const archivoBtn = a => h('button', {class: 'arch', type: 'button', title: a.ruta, text: a.nombre, onmouseenter: () => MEMO?.destellar(a.ruta), onclick: () => (M.sector === 'memoria' && MEMO.enfocarRuta(a.ruta), abrirDoc(a.nombre, a.ruta))});
async function cargarMemoria() {
  if (!activa) return;
  const o = activa;
  try {
    const r = await (await fetch(`/api/sesiones/${o.id}/memoria`)).json();
    if (activa !== o) return;
    // No se repinta mientras se está editando un hecho.
    S.hechos = r.hechos ?? []; S.memCosto = r.costo ?? null;
    if (!$('mem').querySelector('textarea')) pintarMem();
    const tareas = $('tareas'); tareas.replaceChildren();
    if (!r.tareas?.length) tareas.append(h('p', {class: 'vacio', text: 'Sin tareas guardadas en esta sesión.'}));
    for (const t of [...(r.tareas ?? [])].reverse().slice(0, 12))
      tareas.append(h('details', {class: 'grupo'}, h('summary', {}, h('span', {text: t.id}), h('small', {text: String(t.archivos.length)})), ...t.archivos.map(archivoBtn)));
    const cl = $('claude-mem'); cl.replaceChildren();
    if (!r.claude?.length) cl.append(h('p', {class: 'vacio', text: 'No se encontró memoria de Claude.'}));
    r.claude?.forEach((g, i) => cl.append(h('details', {class: 'grupo', ...(i < 2 ? {open: ''} : {})},
      h('summary', {title: g.grupo}, h('span', {text: g.grupo}), h('small', {text: String(g.archivos.length)})), ...g.archivos.map(archivoBtn))));
  } catch (e) { console.warn('memoria no disponible', e); }
}
let tmMem = 0;
const recargarMemoria = () => { clearTimeout(tmMem); tmMem = setTimeout(() => { cargarMemoria(); if (M.ok && M.sector === 'memoria') MEMO.cargar(); }, 1200); };

/* ---------- explorador de archivos ---------- */
/* Marcas de lo que tocaron los agentes. Las claves van en minúsculas: Windows no distingue. */
const MARCA = {creado: ['+', 'creó'], modificado: ['●', 'editó'], consultado: ['◦', 'consultó']};
const PESO = {consultado: 1, modificado: 2, creado: 3};
const relDe = abs => abs.slice(activa.carpeta.length).replace(/^[\\/]+/, '').replaceAll('\\', '/').toLowerCase();
const filtroArch = () => $('arch-filtro').value;
const pasaArch = t => { const f = filtroArch(); return !!t && (f === 'tocados' || t.tipo === f); };
const dentroDe = rel => [...S.toques].filter(([k]) => k.startsWith(rel + '/')).map(([, v]) => v);
/** Pone al día la marca de una fila del árbol (archivo o carpeta). */
function marcar(li) {
  const b = li.querySelector(':scope > button'), rel = li.dataset.rel, dir = li.dataset.dir === '1';
  const t = dir ? dentroDe(rel).sort((a, c) => PESO[c.tipo] - PESO[a.tipo])[0] : S.toques.get(rel);
  b.querySelector('.mk')?.remove();
  if (!t) { delete b.dataset.t; return; }
  b.dataset.t = t.tipo;
  const mk = h('span', {class: 'mk' + (dir ? ' dir' : ''), 'aria-hidden': 'true', text: dir ? '•' : MARCA[t.tipo][0]});
  b.style.setProperty('--ag', colorOk(cfg.porId.get(t.agente)?.color)); // el destello de «recién tocado» usa el color de quien lo tocó
  if (!dir) {
    mk.style.setProperty('--ag', colorOk(cfg.porId.get(t.agente)?.color));
    b.title = `${nombre(t.agente)} ${MARCA[t.tipo][1]} · ${hora(t.ts).slice(0, 5)} · ${t.veces} ${t.veces === 1 ? 'vez' : 'veces'}\n${b.dataset.ruta}`;
    b.setAttribute('aria-label', `${b.dataset.nombre}: ${t.tipo}`);
  }
  b.append(mk);
}
/** En Archivos, lo que no es una nota indexada se avisa sin molestar. */
function avisarSiNoEsta(nom, ruta) {
  if (M.ok && M.sector === 'archivos' && CONST?.tiene(ruta) === false) avisoFlotante(`«${nom}» no está en el cerebro (solo notas .md de la bóveda).`);
}
/** La estrella elegida en 3D se despliega y marca en el árbol (sin abrir el cajón ni quitar el foco). */
async function mostrarEnArbol(abs) {
  if (!activa || !moduloVisible('arch') || !abs.toLowerCase().startsWith(activa.carpeta.toLowerCase())) return;
  const partes = relDe(abs).split('/'), arbol = $('arbol');
  const fila = rel => arbol.querySelector(`li[data-rel="${CSS.escape(rel)}"]`);
  for (let n = 1; n < partes.length; n++) {
    const li = fila(partes.slice(0, n).join('/'));
    if (!li) return;
    if (li.abrir && !li.querySelector(':scope > ul')) await li.abrir();
  }
  arbol.querySelector('.sel3d')?.classList.remove('sel3d');
  const b = fila(partes.join('/'))?.querySelector(':scope > button');
  if (b) { b.classList.add('sel3d'); b.scrollIntoView({block: 'nearest'}); }
}
function abrirDelArbol(nom, ruta, rel) {
  avisarSiNoEsta(nom, ruta);
  const t = S.toques.get(rel);
  if (t?.tipo === 'modificado' && t.ck) {
    mostrarDoc('diff', nom, `${ruta} · orden con checkpoint ${t.ck}`, fetch(url(`/checkpoints/${t.ck}/diff?ruta=` + encodeURIComponent(t.ruta)))
      .then(async r => { const d = r.ok ? await r.text() : ''; return d.trim() ? d : (await fetch(url('/archivo?ruta=' + encodeURIComponent(ruta)))).text(); }));
  } else abrirArchivo(nom, ruta);
}
async function poblarArbol(ul, ruta) {
  const r = await fetch(url('/archivos' + (ruta ? '?ruta=' + encodeURIComponent(ruta) : '')));
  if (!r.ok) { ul.append(h('li', {class: 'vacio', text: 'No se pudo leer la carpeta.'})); return; }
  const {entradas} = await r.json();
  if (!entradas.length && !ruta) ul.append(h('li', {class: 'vacio', text: 'Carpeta vacía.'}));
  const filtrando = !!filtroArch(), pendientes = [];
  for (const e of entradas) {
    const rel = relDe(e.ruta);
    if (filtrando && !(e.dir ? dentroDe(rel).some(pasaArch) : pasaArch(S.toques.get(rel)))) continue;
    const li = h('li', {role: 'treeitem', 'data-rel': rel, 'data-dir': e.dir ? '1' : '0', 'data-ruta': e.ruta, 'data-nombre': e.nombre, draggable: 'true'});
    if (e.dir) {
      const b = h('button', {type: 'button', title: e.ruta, 'aria-expanded': 'false'}, h('span', {class: 'd', text: '▸ '}), e.nombre);
      const abrir = async () => {
        const sub = h('ul', {role: 'group'}); li.append(sub); b.firstChild.textContent = '▾ '; b.setAttribute('aria-expanded', 'true');
        S.abiertas.add(rel);
        await poblarArbol(sub, e.ruta);
      };
      li.abrir = abrir;
      b.addEventListener('mouseenter', () => CONST?.destellar(e.ruta));
      b.addEventListener('click', () => {
        if (M.ok && M.sector === 'archivos' && !CONST?.enfocarCarpeta(e.ruta)) avisarSiNoEsta(e.nombre, e.ruta);
        const abierta = li.querySelector(':scope > ul');
        if (abierta) { abierta.remove(); S.abiertas.delete(rel); b.firstChild.textContent = '▸ '; b.setAttribute('aria-expanded', 'false'); return; }
        abrir();
      });
      li.append(b);
      if (filtrando || S.abiertas.has(rel)) pendientes.push(abrir);
    } else {
      li.append(h('button', {type: 'button', title: e.ruta + '\nClic: abrir a pantalla completa', 'data-ruta': e.ruta, 'data-nombre': e.nombre, text: '  ' + e.nombre, onclick: ev => { if (ev.detail < 2) abrirEnPestana(e.ruta); }}),
        h('button', {type: 'button', class: 'ver-prev', title: 'Ver en la vista previa', 'aria-label': `Ver ${e.nombre} en la vista previa`, text: '👁', onclick: ev => { ev.stopPropagation(); abrirVista(e.ruta); }}));
    }
    if (!e.dir) li.querySelector(':scope > button')?.addEventListener('mouseenter', () => CONST?.destellar(e.ruta));
    ul.append(li);
    marcar(li);
  }
  if (filtrando && !ul.childElementCount && !ruta) ul.append(h('li', {class: 'vacio', text: 'Nada que mostrar con este filtro.'}));
  for (const abrir of pendientes) await abrir();
}
let turnoArbol = 0;
async function cargarArbol() {
  if (!activa) return;
  const o = activa, mio = ++turnoArbol, nuevo = h('ul');
  $('arch-ruta').textContent = '\u200E' + o.carpeta; $('arch-ruta').title = o.carpeta; // con direction:rtl el «…» queda al principio y se ve el final de la ruta
  try { o.S.toques = new Map(Object.entries(await (await fetch(url('/tocados'))).json()).map(([ruta, t]) => [ruta.toLowerCase(), {...t, ruta}])); } catch (e) { /* sin marcas */ }
  if (activa !== o) return;
  await poblarArbol(nuevo, '');
  if (activa === o && mio === turnoArbol) $('arbol').replaceChildren(...nuevo.childNodes);
}
$('arch-filtro').addEventListener('change', cargarArbol);

/* ---------- explorador: crear, renombrar, mover (arrastrar) y mandar a la papelera ---------- */
async function opArchivo(cuerpo, hecho) {
  try {
    const r = await fetch(url('/archivos'), {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify(cuerpo)});
    if (!r.ok) { avisoFlotante(await r.text(), true); return; }
    if (hecho) avisoFlotante(hecho);
    if (cuerpo.destino) S.abiertas.add(relDe(cuerpo.destino)); // la carpeta de destino queda abierta para ver el resultado
    cargarArbol();
  } catch { avisoFlotante('Sin conexión con Lince', true); }
}
function pedirNombre(titulo, inicial = '', etiqueta = 'Aceptar', campoEtq = 'Nombre', largo = 100) {
  return new Promise(res => abrirModal(titulo, (caja, cerrar) => {
    const campo = h('input', {type: 'text', id: 'arch-nombre', spellcheck: 'false', maxlength: String(largo)}); campo.value = inicial;
    const listo = () => { const v = campo.value.trim(); if (v) { cerrar(); res(v); } };
    campo.addEventListener('keydown', ev => { if (ev.key === 'Enter') { ev.preventDefault(); listo(); } });
    caja.append(h('div', {class: 'cuerpo ag-form'}, h('label', {for: 'arch-nombre', text: campoEtq}), campo),
      h('footer', {}, h('button', {class: 'btn', type: 'button', text: 'Cancelar', onclick: () => { cerrar(); res(null); }}),
        h('button', {class: 'btn pri', type: 'button', text: etiqueta, onclick: listo})));
    setTimeout(() => { campo.focus(); const p = inicial.lastIndexOf('.'); campo.setSelectionRange(0, p > 0 ? p : inicial.length); }, 30);
  }));
}
/** Clic derecho en el árbol: sobre una carpeta o el fondo (la raíz), crear; sobre cualquier entrada, renombrar o borrar. */
function menuArchivo(li, x, y) {
  const m = $('menu-orbe'); if (!m || !activa) return;
  const dir = li ? li.dataset.dir === '1' : true, ruta = li?.dataset.ruta ?? activa.carpeta, nombre = li?.dataset.nombre ?? activa.carpeta.split(/[\\/]/).pop();
  const op = (texto, f, pel = false, ic = null) => h('button', {type: 'button', role: 'menuitem', class: pel ? 'pel' : '', onclick: () => { cerrarMenuOrbe(); f(); }}, ...(ic ? [iconoModulo(ic)] : []), texto);
  const crear = carpeta => async () => { const n = await pedirNombre(carpeta ? `Nueva carpeta en «${nombre}»` : `Nuevo archivo en «${nombre}»`, '', 'Crear'); if (n) opArchivo({accion: carpeta ? 'crear-carpeta' : 'crear-archivo', destino: ruta, nombre: n}); };
  m.replaceChildren(...[h('div', {class: 'dir-sec', text: nombre}),
    dir ? op('Nuevo archivo…', crear(false), false, 'nuevoArch') : null, dir ? op('Nueva carpeta…', crear(true), false, 'nuevaCarp') : null,
    li && !dir ? op('Abrir en el editor', () => EDITOR.abrirArchivo(ruta), false, 'arch') : null,
    li && !dir ? op('Comparar con el último commit', () => EDITOR.abrirDiff({ruta}), false, 'camb') : null,
    li && !dir ? op('Ver en el inspector', () => abrirDelArbol(nombre, ruta, li.dataset.rel), false, 'insp') : null,
    !li ? op('Abrir una terminal aquí', () => EDITOR.abrirTerminal(), false, 'term') : null,
    li && !dir && /\.html?$/i.test(ruta) ? op('Ver página en pestaña', () => EDITOR.abrirWeb(ruta), false, 'prev') : null,
    li && !dir ? op('Ver en vista previa', () => abrirVista(ruta), false, 'ver') : null,
    !li ? op('Abrir página web…', async () => { const u = await pedirNombre('Abrir página web en una pestaña', 'https://', 'Abrir', 'Dirección', 2000); if (u) EDITOR.abrirWeb(/^https?:\/\//i.test(u) ? u : 'https://' + u); }, false, 'prev') : null,
    li ? op('Renombrar…', async () => { const n = await pedirNombre(`Renombrar «${nombre}»`, nombre, 'Renombrar'); if (n && n !== nombre) opArchivo({accion: 'renombrar', ruta, nombre: n}); }, false, 'renombrar') : null,
    li ? h('hr') : null,
    li ? op('Mover a la papelera', async () => { if (await confirmar('Mover a la papelera', `«${nombre}»${dir ? ' y todo lo que contiene' : ''} se va a la Papelera de reciclaje de Windows. Desde ahí se puede restaurar.`, 'Mover a la papelera')) opArchivo({accion: 'papelera', ruta}, `«${nombre}» está en la papelera`); }, true, 'papelera') : null,
  ].filter(Boolean));
  m.hidden = false;
  // En el cursor (4 px al lado), sin salirse de la ventana; la fila elegida queda marcada mientras el menú está abierto.
  m.style.left = Math.max(8, Math.min(x + 4, innerWidth - m.offsetWidth - 8)) + 'px'; m.style.top = Math.max(8, Math.min(y + 4, innerHeight - m.offsetHeight - 8)) + 'px';
  document.querySelector('#arbol li.menu-sobre')?.classList.remove('menu-sobre'); li?.classList.add('menu-sobre');
  m.querySelector('button')?.focus();
}
$('arbol').addEventListener('contextmenu', ev => { ev.preventDefault(); menuArchivo(ev.target.closest('li[data-ruta]'), ev.clientX, ev.clientY); });
// Arrastrar una entrada sobre una carpeta (o al fondo del árbol = la raíz) la mueve ahí.
let arrastrando = null;
$('arbol').addEventListener('dragstart', ev => {
  const li = ev.target.closest('li[data-ruta]'); if (!li) return;
  arrastrando = li.dataset.ruta; ev.dataTransfer.setData('text/plain', arrastrando); ev.dataTransfer.effectAllowed = 'move'; li.classList.add('arrastra');
});
$('arbol').addEventListener('dragend', ev => { ev.target.closest?.('li')?.classList.remove('arrastra'); arrastrando = null; $('arbol').querySelectorAll('.suelta').forEach(x => x.classList.remove('suelta')); });
const destinoDe = ev => { const li = ev.target.closest('li[data-dir="1"]'); return li ? {el: li, ruta: li.dataset.ruta} : {el: $('arbol'), ruta: activa?.carpeta}; };
$('arbol').addEventListener('dragover', ev => {
  if (!arrastrando) return;
  const d = destinoDe(ev); if (!d.ruta || d.ruta === arrastrando || d.ruta.startsWith(arrastrando + '\\')) return;
  ev.preventDefault(); ev.dataTransfer.dropEffect = 'move';
  $('arbol').querySelectorAll('.suelta').forEach(x => x !== d.el && x.classList.remove('suelta')); d.el.classList.add('suelta');
});
$('arbol').addEventListener('drop', ev => {
  if (!arrastrando) return; ev.preventDefault();
  const d = destinoDe(ev), origen = arrastrando; d.el.classList.remove('suelta');
  const padre = origen.replace(/[\\/][^\\/]+$/, '');
  if (d.ruta && d.ruta !== padre) opArchivo({accion: 'mover', ruta: origen, destino: d.ruta});
});
let tmArbol = 0;
/** Llega una marca en vivo: se repinta lo visible y destella. Un archivo que aún no está en el árbol obliga a releerlo. */
function tocadoEnVivo(rel) {
  const filas = [...$('arbol').querySelectorAll('li[data-rel]')], k = rel.toLowerCase();
  let esta = false;
  for (const li of filas) {
    const r = li.dataset.rel, es = r === k;
    if (!es && !k.startsWith(r + '/')) continue;
    marcar(li);
    if (es) esta = true;
    const b = li.querySelector(':scope > button');
    if (!reducir && (es || !li.querySelector(':scope > ul'))) { b.classList.remove('destello'); void b.offsetWidth; b.classList.add('destello'); }
  }
  if (!esta && (filtroArch() || S.toques.get(k)?.tipo === 'creado')) { clearTimeout(tmArbol); tmArbol = setTimeout(() => moduloVisible('arch') && cargarArbol(), 600); }
}

/* ---------- cambios (git) ---------- */
async function cargarCambios() {
  if (!activa) return;
  const o = activa, ul = $('cambios');
  mientras(ul, 4); cargarPuntos();
  try {
    const r = await (await fetch(`/api/sesiones/${o.id}/cambios`)).json();
    if (activa !== o) return;
    ul.replaceChildren();
    if (!r.repo) { $('camb-est').textContent = 'no es un repositorio git'; ul.append(h('li', {class: 'vacio', text: 'Esta carpeta no es un repo git. Los cambios aparecen aquí cuando lo sea.'})); return; }
    $('camb-est').textContent = r.cambios.length ? `${r.cambios.length} archivo(s) con cambios` : 'sin cambios';
    for (const c of r.cambios) {
      const cl = c.estado.includes('D') ? 'd' : c.estado.includes('A') || c.estado === '??' ? 'a' : '';
      ul.append(h('li', {}, h('button', {type: 'button', title: c.ruta, onclick: () => EDITOR.abrirDiff({ruta: c.ruta})},
        h('span', {class: 'e ' + cl, text: c.estado.trim() || '·'}), h('span', {class: 'r', text: c.ruta})),
        cl === 'd' ? '' : h('button', {type: 'button', class: 'camb-abrir', title: 'Abrir en una pestaña', 'aria-label': `Abrir ${c.ruta}`, onclick: () => abrirEnPestana(c.ruta)}, iconoModulo('arch'))));
    }
  } catch (e) { $('camb-est').textContent = 'no se pudo leer'; }
}
/* ---------- checkpoints: foto antes de cada orden que edita ---------- */
const listaArchivos = v => v.map(a => `  ${a.estado === 'A' ? '＋ se borra  ' : a.estado === 'D' ? '↺ reaparece ' : '↺ vuelve    '} ${a.ruta}`).join('\n');
/** Fila «N archivos · +a −b · Deshacer» de la tarjeta de llamada. */
function pintarCambios(o, caja, vivo) {
  const c = o.cambios;
  if (!c || caja.childElementCount) return;
  if (vivo && !reducir) caja.classList.add('entra');
  const n = c.archivos.length;
  caja.append(
    h('button', {class: 'll-bot', type: 'button', title: c.archivos.map(a => `${a.estado} ${a.ruta}`).join('\n'), onclick: () => verDiffPunto(c.n)},
      `${n} archivo${n === 1 ? '' : 's'} · `, h('span', {class: 'mas', text: `+${c.mas}`}), ' ', h('span', {class: 'menos', text: `−${c.menos}`})),
    h('button', {class: 'btn peq pel', type: 'button', text: 'Deshacer', onclick: () => restaurarPunto(c.n, 'deshacer')}));
  // Los archivos que tocó, uno por uno y clicables (los primeros 8; el resto queda en el título).
  const vivos = c.archivos.filter(a => a.estado !== 'D');
  if (vivos.length) caja.append(h('div', {class: 'll-archivos'}, ...vivos.slice(0, 8).map(a => h('span', {class: 'll-arch'}, h('span', {class: 'ruta-link', role: 'link', tabindex: '0', 'data-abrir': a.ruta, title: `${a.ruta}\nClic: abrir en una pestaña`, text: a.ruta.split(/[\\/]/).slice(-2).join('/')}),
    h('button', {type: 'button', class: 'll-dif', title: 'Comparar antes y después', 'aria-label': `Comparar ${a.ruta} antes y después`, text: '±', onclick: () => EDITOR.abrirDiff({ruta: a.ruta, ck: c.n})}))),
    vivos.length > 8 ? h('span', {class: 'll-mas', text: `+${vivos.length - 8}`}) : ''));
  const verlo = c.archivos.find(a => a.estado !== 'D' && /\.(html?|png|jpe?g|gif|webp|svg|pdf)$/i.test(a.ruta)); // lo que cambió y se puede mirar
  if (verlo) caja.append(h('button', {class: 'll-bot ll-ver', type: 'button', text: 'Ver en vista previa', title: verlo.ruta, onclick: () => abrirVista(verlo.ruta)}));
  if (vivo && !reducir) fotoCheckpoint(caja);
}
/** Se creó un checkpoint: la tarjeta hace «flash» y una miniatura de la foto vuela de su fila al panel de checkpoints
    (o a la pestaña «Cambios» si ese panel no está a la vista). */
function fotoCheckpoint(caja) {
  const tarjeta = caja.closest('.llamada');
  if (!tarjeta || !caja.isConnected) return;
  tarjeta.classList.remove('foto'); void tarjeta.offsetWidth; tarjeta.classList.add('foto');
  M.efectos.foto++;
  const dest = moduloVisible('camb') ? $('puntos') : [...document.querySelectorAll('.d-tab')].find(t => t.getAttribute('aria-label') === MODULOS.camb.nombre);
  const a = caja.getBoundingClientRect(), b = dest?.getBoundingClientRect();
  if (!b || !a.width || !b.width) return;
  const foto = h('div', {class: 'll-foto', 'aria-hidden': 'true'}, h('i'), h('i'), h('i'));
  foto.style.cssText = `left:${a.left}px;top:${a.top}px`;
  document.body.append(foto);
  const fin = () => { foto.remove(); dest.classList.remove('late-ck'); void dest.offsetWidth; dest.classList.add('late-ck'); };
  foto.animate([{transform: 'translate(0,0) scale(1) rotate(-4deg)', opacity: 1}, {transform: `translate(${b.left + 14 - a.left}px,${b.top + 10 - a.top}px) scale(.3) rotate(7deg)`, opacity: .2}],
    {duration: 520, easing: 'cubic-bezier(.5,0,.8,.35)', fill: 'forwards'}).finished.then(fin, fin);
}
const verDiffPunto = n => mostrarDoc('diff', `checkpoint ${n}`, `orden con checkpoint ${n}`, fetch(url(`/checkpoints/${n}/diff`)).then(async r => r.ok ? r.text() : 'No se pudo abrir: ' + await r.text()));
async function restaurarPunto(n, modo) {
  const base = url(`/checkpoints/${n}`);
  const r = await fetch(`${base}?modo=${modo}`);
  if (!r.ok) { avisoFlotante(await r.text(), true); return; }
  const p = await r.json();
  if (!p.archivos.length) { avisoFlotante('Nada que restaurar: los archivos ya están como en el checkpoint.'); return; }
  let texto = `${modo === 'hasta' ? 'Volver todo al estado de' : 'Deshacer lo que cambió la orden con'} checkpoint ${n}:\n\n${listaArchivos(p.archivos)}`;
  if (p.posteriores.length) texto += `\n\nOjo: estos cambiaron otra vez después de esa orden y esos cambios también se pierden:\n  ${p.posteriores.join('\n  ')}`;
  texto += '\n\nAntes se guarda otro checkpoint, así que se puede revertir.';
  if (!(await confirmar(modo === 'hasta' ? 'Restaurar hasta aquí' : 'Deshacer', texto, 'Restaurar'))) return;
  const x = await fetch(base, {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({modo})});
  if (!x.ok) { avisoFlotante(await x.text(), true); return; }
  const d = await x.json();
  if (d.avisos.length) avisoFlotante(d.avisos.join(' · '), true);
}
async function cargarPuntos() {
  const o = activa, ul = $('puntos');
  let d;
  try { d = await (await fetch(`/api/sesiones/${o.id}/checkpoints`)).json(); } catch { return; }
  if (activa !== o) return;
  ul.replaceChildren();
  if (!d.repo) {
    ul.append(h('li', {class: 'vacio'}, h('p', {text: 'Sin repo git no hay checkpoints ni «Deshacer».'}),
      h('button', {class: 'btn peq pri', type: 'button', text: 'Activar checkpoints (git init)', onclick: async () => {
        const r = await fetch(`/api/sesiones/${o.id}/checkpoints/activar`, {method: 'POST'});
        if (!r.ok) avisoFlotante(await r.text(), true); else cargarCambios();
      }})));
    return;
  }
  if (!d.puntos.length) ul.append(h('li', {class: 'vacio', text: 'Aún no hay checkpoints: se crean cuando un agente edita archivos.'}));
  for (const p of [...d.puntos].reverse()) ul.append(h('li', {},
    h('div', {class: 'pt-txt'}, h('time', {text: `#${p.n} · ${new Date(p.ts * 1000).toLocaleString('es-CL', {hour12: false})}`}), h('span', {title: p.texto, text: p.texto})),
    h('button', {class: 'll-bot', type: 'button', text: 'Diff', onclick: () => verDiffPunto(p.n)}),
    h('button', {class: 'll-bot', type: 'button', text: 'Restaurar hasta aquí', onclick: () => restaurarPunto(p.n, 'hasta')})));
}
$('mcp-ref').addEventListener('click', async () => { await fetch('/api/mcp/refrescar', {method: 'POST'}); cargarMcp(); });
$('arch-ref').addEventListener('click', cargarArbol);
$('camb-ref').addEventListener('click', cargarCambios);

/* ---------- chat ---------- */
const msgs = $('msgs');
// El chat se queda SIEMPRE abajo salvo que el usuario suba a leer a mano (rueda, toque, teclado o barra).
// Antes se medía la posición: al ocultar el panel (vista previa, otra pestaña) el navegador lo dejaba arriba y ahí se quedaba.
const alFondo = () => msgs.scrollHeight - msgs.scrollTop - msgs.clientHeight < 60;
let leyendoArriba = false, gestoUsuario = false;
for (const t of ['wheel', 'touchstart', 'keydown', 'pointerdown']) msgs.addEventListener(t, () => { gestoUsuario = true; }, {passive: true});
msgs.addEventListener('scroll', () => {
  if (!msgs.clientHeight) return; // oculto: el navegador lo resetea, no es el usuario
  if (gestoUsuario) leyendoArriba = !alFondo();
  gestoUsuario = false;
});
const fijado = () => !leyendoArriba;
const bajarChat = () => { if (!leyendoArriba && msgs.clientHeight) msgs.scrollTop = msgs.scrollHeight; };
new ResizeObserver(bajarChat).observe(msgs); // al volver a mostrarse (cerrar vista previa, cambiar de pestaña o de panel)
new MutationObserver(() => requestAnimationFrame(bajarChat)).observe(msgs, {childList: true, subtree: true, characterData: true});
function addChat(e, vivo) {
  const pegado = fijado();
  if (e.t === 'orden') {
    const o = S.ordenes.get(e.orden_id); if (!o) return;
    const el = crearTarjeta(o, vivo);
    // La revisión cuelga bajo la tarjeta del que implementó.
    const madre = o.revisa && msgs.querySelector(`.llamada[data-orden="${o.revisa}"]`);
    if (madre) { el.classList.add('sub-rev'); madre.after(el); } else msgs.append(el);
    if (!o.t1) { const caja = el.querySelector('.ll-vivo'); caja.scrollTop = caja.scrollHeight; }
    if (pegado) msgs.scrollTop = msgs.scrollHeight;
    if (vivo && !o.revisa) desplegar(el, o.para);
    return;
  }
  if (e.t === 'tests') {
    const p = S.pruebas.get(e.run); if (!p) return;
    const el = h('article', {class: 'llamada pruebas' + (vivo && !reducir ? ' entra' : ''), 'data-run': String(p.run)});
    pintarTests(p, el);
    msgs.append(el);
    if (pegado) msgs.scrollTop = msgs.scrollHeight;
    return;
  }
  if (e.t === 'interrumpida') {
    msgs.append(tarjetaInterrumpida(e));
    msgs.scrollTop = msgs.scrollHeight;
    return;
  }
  if (e.t === 'pausa') {
    msgs.append(tarjetaPausa(e));
    msgs.scrollTop = msgs.scrollHeight;
    return;
  }
  const de = e.de === 'usuario' ? 'usuario' : e.de === 'sistema' ? 'sistema' : 'director';
  const quien = {usuario: 'Tú', director: 'Director', sistema: 'Sistema'}[de];
  const cabNombre = h('span', {text: e.guia ? 'Tú · guiando' : quien});
  if (de === 'director' && e.modelo) cabNombre.append(h('span', {class: 'dir-mod-tag', text: `· ${e.modelo}`}));
  const m = h('article', {class: 'msg ' + de + (vivo && !reducir ? ' entra' : ''), ...(de === 'director' ? {'data-agente': cfg.director} : {})}, h('div', {class: 'quien'}, cabNombre, h('time', {text: hora(e.ts)})));
  const final = e.texto ?? '';
  // Los avisos del sistema traen stderr: van como texto plano para no deformarlos.
  if (final) m.append(de === 'sistema' ? h('p', {class: 'txt', text: final}) : md(final, vivo && !reducir));
  if (e.adjuntos?.length) {
    const ad = h('div', {class: 'chips'});
    for (const x of e.adjuntos) ad.append(h('span', {class: 'chip adj' + (x.protegida ? ' prot' : ''), title: x.ruta, text: `${x.protegida ? '⛔' : x.dir ? '📁' : '📄'} ${x.nombre}${x.protegida ? ' · ruta protegida' : ''}`}));
    m.append(ad);
  }
  if (e.seleccion?.length) {
    const sc = h('div', {class: 'chips'});
    for (const x of e.seleccion) sc.append(h('span', {class: 'chip sel', title: String(x.selector), text: `⌖ ${x.tag}: ${recortar(String(x.selector), 48)}`}));
    m.append(sc);
  }
  msgs.append(m);
  if (pegado || de === 'usuario') msgs.scrollTop = msgs.scrollHeight;
}
function chat(e, vivo) { S.chat.push(e); if (esActiva()) { addChat(e, vivo); pintarParcial(); } }
/* la respuesta del director mientras llega: una burbuja con cursor, que el mensaje final reemplaza */
let rafParcial = 0;
/** Lo que llegó de más se añade palabra a palabra (cada una aparece con un fade de 80 ms). El texto llega entero y creciente:
    si ya no continúa lo mostrado (otra pestaña, un reinicio), se pinta de nuevo sin animar. */
function escribirParcial(txt, texto) {
  const visto = txt.textContent;
  if (texto === visto) return;
  if (reducir || !texto.startsWith(visto)) { txt.textContent = texto; return; }
  const resto = texto.slice(visto.length);
  if (resto.length > 400) { txt.append(resto); return; } // un bloque grande (reconexión): sin animar palabra por palabra
  for (const trozo of resto.split(/(\s+)/)) {
    if (!trozo) continue;
    if (/^\s/.test(trozo)) txt.append(trozo); else txt.append(h('span', {class: 'pal', text: trozo}));
  }
  // los trozos viejos ya no se animan: se funden en uno para que el nodo no crezca sin fin
  while (txt.childNodes.length > 60) { const a = txt.firstChild, b = a.nextSibling; b.textContent = a.textContent + b.textContent; a.remove(); }
}
function pintarParcial() {
  if (rafParcial) return;
  rafParcial = requestAnimationFrame(() => {
    rafParcial = 0;
    const s = activa?.S; if (!s) return;
    let m = msgs.querySelector('.msg.parcial');
    if (!s.parcial) { m?.remove(); return; }
    const pegado = fijado();
    if (!m) m = h('article', {class: 'msg director parcial', 'aria-busy': 'true'}, h('div', {class: 'quien'}, h('span', {text: 'Director'})), h('p', {class: 'txt'}));
    escribirParcial(m.querySelector('.txt'), s.parcial);
    if (msgs.lastElementChild !== m) msgs.append(m);
    if (pegado) msgs.scrollTop = msgs.scrollHeight;
  });
}
function parcial(texto) { S.parcial = texto; if (esActiva()) pintarParcial(); }

/* ---------- tarjetas de llamada: «Director → Agente» con latido, texto en vivo y herramientas ---------- */
const MAX_LINEAS = 400, MAX_TOOLS = 80;
const duracion = ms => { if (ms > 0 && ms < 1000) return '<1 s'; const s = Math.max(0, Math.round(ms / 1000)); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`; };
const miles = n => n >= 1000 ? (n / 1000).toFixed(1) + 'k' : String(n);
const ESTADO_LL = {viva: ['', 'trabajando'], ok: ['✓', 'terminó bien'], fallo: ['✕', 'falló'], cancelada: ['–', 'cancelada']};
/** Cuando el director delega, la tarjeta sale del orbe del agente y vuela hasta su sitio en el chat (FLIP de 300 ms).
    Va una copia fija sobre toda la ventana (el chat recorta lo que se sale de él). Sin mapa a la vista, o sin orbe visible: queda la entrada normal. */
function desplegar(el, agente) {
  if (reducir || !M.ok || esSolo() || !moduloVisible('chat')) return;
  const desde = M.pantalla(agente); if (!desde) return;
  const r = el.getBoundingClientRect(), caja = msgs.getBoundingClientRect();
  if (!r.width || r.bottom < caja.top || r.top > caja.bottom) return; // no está a la vista: no hay a dónde volar
  const fantasma = el.cloneNode(true);
  fantasma.classList.remove('entra'); fantasma.classList.add('ll-vuelo'); fantasma.setAttribute('aria-hidden', 'true'); fantasma.inert = true;
  Object.assign(fantasma.style, {left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px'});
  document.body.append(fantasma);
  el.classList.remove('entra'); el.style.visibility = 'hidden';
  M.efectos.vuelo++;
  const dx = desde.x - (r.left + r.width / 2), dy = desde.y - (r.top + r.height / 2);
  const fin = () => { fantasma.remove(); el.style.visibility = ''; };
  fantasma.animate([{transform: `translate(${dx}px, ${dy}px) scale(.08)`, opacity: .2}, {transform: 'none', opacity: 1}],
    {duration: 300, easing: 'cubic-bezier(.2,.8,.2,1)'}).finished.then(fin, fin);
}
function crearTarjeta(o, vivo) {
  const el = h('article', {class: 'llamada' + (vivo && !reducir ? ' entra' : ''), 'data-orden': String(o.id), 'data-agente': o.para});
  el.style.setProperty('--c', colorOk(cfg.porId.get(o.para)?.color));
  const abrir = () => cfg.porId.has(o.para) && abrirInspector(o.para, o.id);
  el.append(
    h('button', {class: 'll-cab', type: 'button', title: 'Abrir el inspector del agente', onclick: abrir},
      h('span', {class: 'll-senal', 'aria-hidden': 'true'}, h('i', {class: 'll-halo'}), h('i', {class: 'll-punto'}), h('b', {class: 'll-marca'})),
      h('span', {class: 'll-quien'}, h('span', {text: o.revisa ? 'Revisión → ' : 'Director → '}), h('strong', {text: nombre(o.para)})),
      h('span', {class: 'sr ll-estado'}),
      h('time', {class: 'll-reloj'})),
    h('p', {class: 'll-resumen', title: o.texto, text: o.texto, onclick: abrir}),
    h('div', {class: 'll-chips'}),
    h('div', {class: 'll-ck'}),
    h('div', {class: 'll-barra'},
      h('button', {class: 'll-bot ll-plegar', type: 'button', onclick: () => { o.plegada = !o.plegada; pintarTarjeta(o, el); }}),
      h('button', {class: 'll-bot ll-todo', type: 'button', onclick: () => { o.expandida = !o.expandida; o.plegada = false; pintarTarjeta(o, el); }})),
    h('div', {class: 'll-vivo', tabindex: '0', 'aria-live': 'off', 'aria-label': `Texto de ${nombre(o.para)}`}),
    h('p', {class: 'll-meta'}),
    h('button', {class: 'll-bot ll-3d', type: 'button', title: 'Encender en Archivos lo que tocó esta orden', onclick: () => verArchivos([...(o.archivos ?? [])].map(absDeSesion), `orden #${o.id}`)}));
  const b3d = el.querySelector('.ll-3d'); b3d.hidden = !o.archivos?.size; b3d.textContent = `Ver en 3D (${o.archivos?.size ?? 0})`;
  pintarTarjeta(o, el);
  return el;
}
/** Idempotente: pone la tarjeta al día con el estado de la orden. `vivo`: el cambio acaba de ocurrir (se anima). */
function pintarTarjeta(o, el, vivo = false) {
  const e = !o.t1 ? 'viva' : o.ok ? 'ok' : o.cancelada ? 'cancelada' : 'fallo';
  const antes = el.dataset.e; el.dataset.e = e;
  if (antes === 'viva' && e !== 'viva') el.classList.add('fin');
  el.querySelector('.ll-marca').textContent = ESTADO_LL[e][0];
  el.querySelector('.ll-estado').textContent = ESTADO_LL[e][1];
  el.querySelector('.ll-reloj').textContent = duracion((o.t1 ?? Date.now()) - o.t0);
  const chips = el.querySelector('.ll-chips');
  for (let i = chips.childElementCount; i < o.tools.length; i++) {
    const t = o.tools[i];
    { // si la herramienta tocó un archivo (Edit, Write, Read…), el chip lo abre
          const chip = h('span', {class: 'll-tool' + (vivo && !reducir ? ' entra' : ''), title: `${t.nombre} ${t.detalle}`, text: `${t.nombre} ${recortar(t.detalle.split(/[\\/]/).slice(-2).join('/'), 36)}`});
          if (new RegExp(`^${RE_RUTA.source}$`).test(t.detalle.trim())) { chip.classList.add('ruta-link'); chip.dataset.abrir = t.detalle.trim().replace(/:\d+$/, ''); chip.title += '\nClic: abrir en una pestaña'; }
          chips.append(chip);
        }
  }
  const caja = el.querySelector('.ll-vivo');
  const firma = e === 'viva' ? 'v' + o.n : e;
  if (caja.dataset.firma !== firma) {
    caja.dataset.firma = firma;
    const pegado = caja.scrollHeight - caja.scrollTop - caja.clientHeight < 30;
    const texto = e === 'viva' ? o.lineas.join('\n') : o.final || o.lineas.join('\n');
    if (e === 'ok' && texto) caja.replaceChildren(md(texto, vivo && !reducir));
    else caja.textContent = texto || (e === 'viva' ? 'esperando la primera respuesta…' : '');
    if (e !== 'viva') caja.scrollTop = 0; else if (pegado) caja.scrollTop = caja.scrollHeight;
  }
  caja.hidden = !!o.plegada;
  el.classList.toggle('expandida', !!o.expandida);
  const plegar = el.querySelector('.ll-plegar');
  plegar.textContent = `${o.plegada ? '▸' : '▾'} ${e === 'viva' ? 'en vivo' : 'resultado'}`;
  plegar.setAttribute('aria-expanded', String(!o.plegada));
  el.querySelector('.ll-todo').textContent = o.expandida ? 'ver menos' : 'ver todo';
  pintarCambios(o, el.querySelector('.ll-ck'), vivo);
  if (o.revertido && !el.querySelector('.ll-revertido')) el.querySelector('.ll-meta').before(h('p', {class: 'll-revertido', role: 'alert', text: o.revertido}));
  const meta = [];
  if (e !== 'viva') meta.push(`duró ${duracion(o.t1 - o.t0)}`);
  if (o.uso) { const a = o.uso.estimado ? '≈ ' : ''; meta.push(`${a}${miles(o.uso.tokens_in)} → ${miles(o.uso.tokens_out)} tokens`, `${a}US$ ${o.uso.costo_usd.toFixed(4)}`); }
  el.querySelector('.ll-meta').textContent = meta.join(' · ');
}
function refrescarTarjeta(id, vivo) {
  if (!esActiva()) return;
  const el = msgs.querySelector(`.llamada[data-orden="${id}"]`), o = S.ordenes.get(id);
  if (!el || !o) return;
  const pegado = fijado();
  pintarTarjeta(o, el, vivo);
  if (pegado) msgs.scrollTop = msgs.scrollHeight;
}
setInterval(() => { // reloj de las llamadas en curso
  for (const el of msgs.querySelectorAll('.llamada[data-orden][data-e=viva]')) {
    const o = S.ordenes.get(+el.dataset.orden);
    if (o) el.querySelector('.ll-reloj').textContent = duracion(Date.now() - o.t0);
  }
}, 1000);

/* ---------- tarjeta de tests: barra que se llena, ✓ o ✕ con los fallos ---------- */
const PIDE = {usuario: 'Tú → ', director: 'Director → ', auto: 'Tras los cambios → '};
/** Confeti mínimo: unas pocas chispas de colores saltan del extremo de la barra cuando pasan todos los tests. */
function confeti(barra) {
  const b = barra.getBoundingClientRect();
  if (reducir || !b.width || b.bottom < 0 || b.top > innerHeight) return;
  M.efectos.confeti++;
  const colores = ['#4CC9B0', '#E59A38', '#EDE8DC'];
  for (let i = 0; i < 14; i++) {
    const p = h('i', {class: 'confeti', 'aria-hidden': 'true'}), ang = -Math.PI * (.12 + .76 * Math.random()), v = 45 + Math.random() * 75;
    const dx = Math.cos(ang) * v, dy = Math.sin(ang) * v, giro = Math.random() * 540 - 270;
    p.style.cssText = `left:${b.right - 8}px;top:${b.top + b.height / 2}px;background:${colores[i % 3]}`;
    document.body.append(p);
    const fin = () => p.remove();
    p.animate([{transform: 'translate(0,0) rotate(0)', opacity: 1}, {transform: `translate(${dx}px,${dy}px) rotate(${giro / 2}deg)`, opacity: 1, offset: .55},
      {transform: `translate(${dx * 1.15}px,${dy + 38}px) rotate(${giro}deg)`, opacity: 0}], {duration: 700 + Math.random() * 300, easing: 'cubic-bezier(.2,.7,.4,1)'}).finished.then(fin, fin);
  }
}
function pintarTests(p, el) {
  const e = !p.fin ? 'viva' : p.fin.ok ? 'ok' : p.fin.motivo === 'cancelado' ? 'cancelada' : 'fallo';
  const antes = el.dataset.e; el.dataset.e = e;
  if (antes === 'viva' && e !== 'viva') el.classList.add('fin');
  if (!el.childElementCount) el.append(
    h('div', {class: 'll-cab'},
      h('span', {class: 'll-senal', 'aria-hidden': 'true'}, h('i', {class: 'll-halo'}), h('i', {class: 'll-punto'}), h('b', {class: 'll-marca'})),
      h('span', {class: 'll-quien'}, h('span', {text: PIDE[p.pide] ?? ''}), h('strong', {text: 'Tests'})),
      h('span', {class: 'sr ll-estado'})),
    h('p', {class: 'll-resumen', text: p.comando}),
    h('div', {class: 'pr-barra', role: 'progressbar', 'aria-label': 'Avance de los tests'}, h('i'), h('b')), // verde: pasan; rojo: fallan
    h('p', {class: 'll-meta'}),
    h('ul', {class: 'pr-fallos'}),
    h('div', {class: 'll-ck'}, h('button', {class: 'btn peq pel', type: 'button', text: 'Cancelar', onclick: () => fetch(url('/tests/cancelar'), {method: 'POST'})})));
  el.querySelector('.ll-marca').textContent = ESTADO_LL[e][0];
  el.querySelector('.ll-estado').textContent = ESTADO_LL[e][1];
  // La barra se llena test a test: un tramo verde (pasan) y uno rojo (fallan). `fallan` solo lo cuenta `cargo test`; en otros ejecutores va todo verde hasta el final.
  const barra = el.querySelector('.pr-barra'), rf = p.fin?.resumen, mal0 = p.fallan ?? 0;
  let ok = null, mal = 0;
  if (p.fin) { if (rf?.total) { ok = 100 * rf.pasan / rf.total; mal = 100 * rf.fallan / rf.total; } else { ok = p.fin.ok ? 100 : 0; mal = p.fin.ok ? 0 : 100; } }
  else if (p.total) { ok = 100 * Math.max(0, p.hechos - mal0) / p.total; mal = 100 * mal0 / p.total; }
  mal = ok === null ? 0 : Math.min(mal, 100 - Math.min(ok, 100));
  barra.classList.toggle('indet', ok === null);
  barra.firstChild.style.width = ok === null ? '' : `${Math.min(ok, 100)}%`;
  barra.lastChild.style.width = ok === null ? '' : `${mal}%`;
  if (ok === null) barra.removeAttribute('aria-valuenow'); else barra.setAttribute('aria-valuenow', String(Math.round(ok + mal)));
  // terminó en vivo (al releer el historial una corrida pasa por «viva» y «ok» de golpe: eso no es en vivo) y sin un solo fallo
  if (antes === 'viva' && e === 'ok' && rf?.total && !rf.fallan && Date.now() - (p.fin.ts ?? 0) < 3000) confeti(barra);
  const meta = el.querySelector('.ll-meta');
  if (!p.fin) meta.textContent = p.total ? `${p.hechos}/${p.total} · ${p.linea}` : p.linea || 'corriendo…';
  else {
    const r = p.fin.resumen;
    meta.textContent = [r.total ? `${r.pasan} pasan · ${r.fallan} fallan · ${r.total} en total` : p.fin.ok ? 'terminó bien' : 'falló',
      p.fin.motivo, p.fin.ms !== undefined ? `duró ${duracion(p.fin.ms)}` : ''].filter(Boolean).join(' · ');
    el.querySelector('.pr-fallos').replaceChildren(...r.fallos.map(f => h('li', {},
      h('button', {type: 'button', class: 'pr-fallo', disabled: '', title: f.mensaje}, h('b', {text: f.nombre}), h('small', {text: f.archivo ? `${f.archivo}${f.linea ? ':' + f.linea : ''}` : ''}), h('span', {text: f.mensaje})))));
    el.querySelectorAll('.pr-fallo').forEach((b, i) => {
      const f = r.fallos[i];
      if (!f.archivo) return;
      b.disabled = false;
      b.addEventListener('click', () => abrirFallo(f));
    });
    el.querySelector('.ll-ck').hidden = true;
  }
}
async function abrirFallo(f) {
  const abs = /^([a-z]:|[\\/])/i.test(f.archivo) ? f.archivo : `${activa.carpeta}\\${f.archivo.replace(/\//g, '\\')}`;
  mostrarModulo('arch');
  await abrirArchivo(f.archivo, abs);
  if (f.linea) { const box = $('i-flujo'), pre = box.querySelector('.cod'); if (pre) box.scrollTop = Math.max(0, (f.linea - 4) * parseFloat(getComputedStyle(pre).lineHeight)); }
}
function refrescarTests(run) {
  if (!esActiva()) return;
  const el = msgs.querySelector(`.llamada[data-run="${run}"]`), p = S.pruebas.get(run);
  if (!el || !p) return;
  const pegado = fijado();
  pintarTests(p, el);
  if (pegado) msgs.scrollTop = msgs.scrollHeight;
}
/** No se detectó cómo correr los tests: se proponen comandos y se guarda el elegido (o uno escrito) en .lince/proyecto.toml. */
function avisoTests(sugerencias = []) {
  abrirModal('Tests sin configurar', (caja, cerrar) => {
    const guardar = async cmd => {
      const r = await fetch(url('/tests-comando'), {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({tests: cmd})});
      if (!r.ok) { avisoFlotante(await r.text(), true); return; }
      cerrar(); avisoFlotante('Guardado en .lince/proyecto.toml'); lanzarTests();
    };
    const campo = h('input', {type: 'text', 'aria-label': 'Comando de tests', placeholder: 'p. ej. cargo test, npm test, pytest -q', value: sugerencias[0] ?? ''});
    const lista = h('ul', {class: 'carpetas'}, ...sugerencias.map(s => h('li', {}, h('button', {type: 'button', title: 'Guardar y correr', text: s, onclick: () => guardar(s)}))));
    caja.append(
      h('div', {class: 'cuerpo'},
        h('p', {text: 'Lince no encontró cómo correr los tests de esta carpeta.' + (sugerencias.length ? ' Sugerencias (un clic las guarda y corre):' : ' Escribe el comando y se guarda en .lince/proyecto.toml.')}),
        lista, h('div', {class: 'fila'}, campo)),
      h('footer', {}, h('button', {class: 'btn', type: 'button', text: 'Ahora no', onclick: cerrar}),
        h('button', {class: 'btn pri', type: 'button', text: 'Guardar y correr', onclick: () => campo.value.trim() && guardar(campo.value.trim())})));
  });
}
async function lanzarTests(aprobar) {  if (!activa) return;
  const r = await fetch(url('/tests'), {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({aprobar})});
  if (r.status === 428) { // comando nuevo o cambiado: se enseña tal cual antes de ejecutarlo
    const d = await r.json();
    if (await confirmar('Ejecutar este comando de tests', `Comando:  ${d.comando}\nCarpeta:  ${d.carpeta}${d.scripts ? '\n\nQue a su vez ejecuta:\n' + d.scripts : ''}`, 'Ejecutar')) await lanzarTests(d.clave);
  } else if (r.status === 422) { // sin comando de tests: sugerencias y botón para guardar
    const d = await r.json().catch(() => ({})); avisoTests(d.sugerencias ?? []);
  } else if (!r.ok) avisoFlotante(await r.text(), true);
  else mostrarModulo('chat');
}
$('btn-tests').addEventListener('click', () => lanzarTests());

/* ---------- gasto: chip de la pestaña, presupuesto y pausa ---------- */
const usdNum = n => n >= 1 ? n.toFixed(2) : n.toFixed(4);
const usd = n => 'US$ ' + usdNum(n);
/** El contador de dólares rueda como un odómetro: cada dígito que cambia sube un escalón. Solo al subir, en vivo, y si el
    número mide lo mismo (al pasar de 4 a 2 decimales no hay columnas que casar). */
function rodarGasto(c, txt, antes, ahora, tok) {
  const pre = c.dataset.pre ?? '', cols = [];
  const nodos = [...ahora].map((d, i) => {
    if (d === antes[i]) return d;
    const col = h('span', {class: 'od-c'}, h('span', {class: 'od-p'}, h('i', {text: antes[i]}), h('i', {text: d})));
    cols.push(col.firstChild); return col;
  });
  c.replaceChildren(`${pre}US$ `, ...nodos, ` · ${tok} tok`);
  M.efectos.odometro++;
  const tok0 = c._rod, fin = () => { if (c._rod === tok0) c.textContent = txt; };
  Promise.all(cols.map(p => p.animate([{transform: 'translateY(0)'}, {transform: 'translateY(-50%)'}], {duration: 380, easing: 'cubic-bezier(.2,.8,.2,1)', fill: 'forwards'}).finished)).then(fin, fin);
}
function pintarGasto(rodar = false) {
  const c = $('chip-gasto'), g = S.gasto;
  const txt = g ? `${g.estimado ? '≈ ' : ''}${usd(g.usd)} · ${miles(g.tokens_in + g.tokens_out)} tok` : 'US$ –';
  const antes = c.dataset.num, ahora = g ? usdNum(g.usd) : '';
  c._rod = (c._rod ?? 0) + 1; // cualquier repintado cancela el fin de un giro anterior
  c.dataset.pre = g?.estimado ? '≈ ' : '';
  if (rodar && !reducir && g && antes && antes.length === ahora.length && c.dataset.ses === activa?.id && +ahora > +antes) rodarGasto(c, txt, antes, ahora, miles(g.tokens_in + g.tokens_out));
  else c.textContent = txt;
  c.dataset.num = ahora; c.dataset.ses = activa?.id ?? '';
  c.setAttribute('aria-label', txt); // el giro tiene dígitos duplicados: el lector de pantalla lee siempre el valor final
  c.dataset.n = g?.nivel ?? 'ok';
  const l = g && [g.limite.usd > 0 && usd(g.limite.usd), g.limite.tokens > 0 && `${miles(g.limite.tokens)} tokens`].filter(Boolean).join(' · ');
  c.title = `Gasto de esta pestaña${l ? ` · límite ${l} (${Math.round(g.fraccion * 100)} % usado)` : ' · sin presupuesto'} · clic para cambiarlo`;
}
async function cargarGasto() {
  const o = activa; if (!o) return;
  try { const g = await (await fetch(`/api/sesiones/${o.id}/gasto`)).json(); o.S.gasto = g; if (activa === o) pintarGasto(); } catch (e) { /* sin servidor */ }
}
async function guardarPresupuesto(propio, tarea) {
  const r = await fetch(url('/gasto'), {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({propio, tarea})});
  if (!r.ok) avisoFlotante(await r.text(), true);
}
$('chip-gasto').addEventListener('click', () => {
  const p = S.gasto?.propio;
  abrirModal('Presupuesto de esta pestaña', (caja, cerrar) => {
    const t = h('input', {type: 'text', inputmode: 'numeric', 'aria-label': 'Límite de tokens', value: String(p?.tokens ?? '')});
    const d = h('input', {type: 'text', inputmode: 'decimal', 'aria-label': 'Límite en dólares', value: String(p?.usd ?? '')});
    const porTarea = [['tokens', 'Tokens por tarea'], ['turnos', 'Turnos por tarea'], ['minutos', 'Minutos por tarea']]
      .map(([k, etiqueta]) => [k, etiqueta, h('input', {type: 'text', inputmode: 'numeric', 'aria-label': etiqueta, value: String(S.gasto?.tarea?.[k] || '')})]);
    caja.append(h('div', {class: 'cuerpo'},
      h('p', {text: 'Al llegar al 80 % se avisa; al 100 % las órdenes nuevas se pausan y se te pregunta. 0 = sin límite.'}),
      h('div', {}, h('label', {text: 'Tokens'}), t), h('div', {}, h('label', {text: 'USD'}), d),
      h('p', {text: 'Tope de cada tarea (cada mensaje tuyo). Al llegar, las órdenes esperan tu decisión. «Turnos» son llamadas a modelos.'}),
      ...porTarea.map(([, etiqueta, campo]) => h('div', {}, h('label', {text: etiqueta}), campo))),
      h('footer', {}, h('button', {class: 'btn', type: 'button', text: 'Usar el de Configuración', onclick: () => { cerrar(); guardarPresupuesto(null); }}),
        h('button', {class: 'btn pri', type: 'button', text: 'Guardar', onclick: () => {
          const tokens = Math.round(Number(t.value || 0)), dolares = Number((d.value || '0').replace(',', '.'));
          if (!(tokens >= 0 && dolares >= 0)) { avisoFlotante('El presupuesto debe ser un número positivo.', true); return; }
          const tarea = Object.fromEntries(porTarea.map(([k, , campo]) => [k, Math.round(Number(campo.value || 0))]));
          if (!Object.values(tarea).every(v => v >= 0)) { avisoFlotante('Los topes por tarea deben ser números positivos.', true); return; }
          cerrar(); guardarPresupuesto({tokens, usd: dolares}, tarea);
        }})));
  });
});
function tarjetaPausa(e) {
  const g = e.gasto, resuelta = e.resuelta !== undefined;
  const decidir = async seguir => {
    const r = await fetch(url('/presupuesto/decidir'), {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({seguir})});
    if (!r.ok) avisoFlotante(await r.text(), true);
  };
  const boton = (texto, cls, seguir) => { const b = h('button', {class: 'btn peq ' + cls, type: 'button', text: texto, onclick: () => decidir(seguir)}); b.disabled = resuelta; return b; };
  return h('article', {class: 'msg sistema pausa-gasto'},
    h('div', {class: 'quien'}, h('span', {text: e.tarea ? 'Tope de la tarea' : 'Presupuesto'}), h('time', {text: hora(e.ts)})),
    h('p', {class: 'txt', text: `${e.tarea ? 'Esta tarea llegó a su tope' : `Presupuesto agotado (${g.estimado ? '≈ ' : ''}${usd(g.usd)} · ${miles(g.tokens_in + g.tokens_out)} tokens)`}. Las órdenes nuevas están en pausa.${resuelta ? (e.resuelta ? ' → Sigue.' : ' → Detenido.') : ''}`}),
    h('div', {class: 'fila-btn'}, boton(e.tarea ? 'Seguir (otro tramo)' : 'Seguir (+50 %)', 'pri', true), boton('Detener', 'pel', false)));
}
/* informe hoy / semana para la pestaña Sistema */
const GASTO = {datos: null, t: 0};
/** El trabajo de hoy de cada puesto (tokens), relativo al que más hizo: decide el tamaño de su planeta. Se refresca como mucho cada 15 s. */
let trabajoT = 0;
async function cargarTrabajo(fuerza = false) {
  if (!fuerza && Date.now() - trabajoT < 15000) return;
  trabajoT = Date.now();
  try { GASTO.datos = await (await fetch('/api/gasto')).json(); } catch { return; }
  const por = GASTO.datos?.hoy?.por_agente ?? {}, max = Math.max(1, ...cfg.agentes.map(a => por[a.id]?.tokens ?? 0));
  for (const a of cfg.agentes) M.trabajo.set(a.id, (por[a.id]?.tokens ?? 0) / max);
}
async function cargarInforme() {
  if (Date.now() - GASTO.t < 3000) return;
  GASTO.t = Date.now();
  try { GASTO.datos = await (await fetch('/api/gasto')).json(); } catch (e) { return; }
  if (moduloVisible('sis')) renderSistema();
}
function cajaGasto() {
  const d = GASTO.datos, caja = h('div', {class: 'sis-caja sis-proc sis-gasto'}, cabCaja('Gasto', d ? `hoy ${usd(d.hoy.total.usd)} · 7 días ${usd(d.semana.total.usd)}` : ''));
  if (!d) { caja.append(h('p', {class: 'vacio cargando', text: 'Cargando…'})); cargarInforme(); return caja; }
  const tabla = (titulo, clave, nombreDe) => {
    const filas = Object.entries(d.total[clave]).sort((a, b) => b[1].usd - a[1].usd || b[1].tokens - a[1].tokens);
    const celda = x => x ? `${x.estimado ? '≈ ' : ''}${usd(x.usd)} · ${miles(x.tokens)}` : '—';
    const periodos = [d.hoy, d.semana, d.mes, d.total];
    return h('table', {class: 'sis-tabla'}, h('thead', {}, h('tr', {}, ...[titulo, 'HOY', '7 DÍAS', '30 DÍAS', 'TOTAL'].map(x => h('th', {text: x})))),
      h('tbody', {}, ...(filas.length ? filas.map(([k, v]) => h('tr', {}, h('td', {text: nombreDe(k)}), h('td', {class: 'num', text: celda(d.hoy[clave][k])}), ...periodos.slice(1).map(p => h('td', {class: 'num', text: celda(p[clave][k])})))) : [h('tr', {}, h('td', {colspan: '5', class: 'mute', text: 'sin llamadas todavía'}))])));
  };
  caja.append(tabla('AGENTE', 'por_agente', k => cfg.porId.get(k)?.nombre ?? k), tabla('SESIÓN', 'por_sesion', k => d.sesiones[k] ?? k));
  return caja;
}

/* ---------- adjuntar .md / .txt y vista previa del borrador ---------- */
const MAX_ADJUNTO = 200 * 1024;
async function adjuntar(archivos) {
  for (const f of archivos) {
    if (!/\.(md|txt)$/i.test(f.name)) { avisoFlotante(`«${f.name}»: solo se adjuntan .md o .txt`, true); continue; }
    if (f.size > MAX_ADJUNTO) { avisoFlotante(`«${f.name}» pesa más de 200 KB`, true); continue; }
    const texto = await f.text(), t = $('txt');
    if (texto.includes('\0')) { avisoFlotante(`«${f.name}» no es un archivo de texto`, true); continue; }
    const sep = t.value && !t.value.endsWith('\n') ? '\n\n' : '';
    t.setRangeText(`${sep}--- ${f.name} ---\n${texto.trim()}\n--- fin de ${f.name} ---\n`, t.selectionStart, t.selectionEnd, 'end');
  }
  verBorrador(!$('borrador').hidden);
}
function verBorrador(v) {
  const b = $('borrador'), t = $('txt');
  b.hidden = !v; t.hidden = v; $('ver-md').setAttribute('aria-pressed', String(v));
  if (v) { b.replaceChildren(md(t.value || '*(borrador vacío)*')); b.focus(); } else t.focus();
}
$('adj').addEventListener('click', () => $('adj-file').click());
$('adj-file').addEventListener('change', async ev => { await adjuntar([...ev.target.files]); ev.target.value = ''; });
$('ver-md').addEventListener('click', () => verBorrador($('borrador').hidden));
$('form').addEventListener('keydown', ev => {
  if (ev.ctrlKey && ev.shiftKey && ev.key.toLowerCase() === 'v') { ev.preventDefault(); verBorrador($('borrador').hidden); }
});
const conArchivos = ev => ev.dataTransfer?.types.includes('Files');
addEventListener('dragover', ev => { // sin esto, soltar un archivo fuera del chat haría navegar a la ventana
  if (!conArchivos(ev)) return;
  ev.preventDefault(); ev.dataTransfer.dropEffect = ev.target.closest?.('#m-chat') ? 'copy' : 'none';
});
addEventListener('drop', ev => {
  if (!conArchivos(ev)) return;
  ev.preventDefault();
  if (ev.target.closest?.('#m-chat')) adjuntar([...ev.dataTransfer.files]);
});

/* ---------- arrastrar desde el Explorador (ventana propia): pega la ruta; con Shift, el contenido de un .md/.txt ---------- */
function insertar(texto) {
  const t = $('txt');
  const sep = t.selectionStart > 0 && !/\s$/.test(t.value.slice(0, t.selectionStart)) ? ' ' : '';
  t.setRangeText(sep + texto, t.selectionStart, t.selectionEnd, 'end');
}
window.__soltar = d => {
  const zona = $('soltar');
  if (d.fase !== 'suelta') { zona.hidden = d.fase !== 'entra'; if (!zona.hidden && !moduloVisible('arch')) mostrarModulo('chat'); return; } // con Archivos a la vista no se lo tapa: puede ser el destino
  zona.hidden = true;
  if (!activa || !d.rutas.length) return;
  // B7: soltado sobre el panel de archivos → se copia a esa carpeta (o a la raíz), no va al chat.
  const pos = window.__soltarEn; window.__soltarEn = null;
  const sobre = pos && document.elementFromPoint(pos[0] / devicePixelRatio, pos[1] / devicePixelRatio);
  if (sobre?.closest?.('#arbol')) {
    const destino = sobre.closest('li[data-dir="1"]')?.dataset.ruta ?? activa.carpeta;
    for (const x of d.rutas) opArchivo({accion: 'copiar', ruta: x.ruta, destino}, `«${x.nombre}» copiado`);
    return;
  }
  mostrarModulo('chat'); verBorrador(false);
  const pegar = [];
  for (const x of d.rutas) {
    if (x.contenido !== undefined) insertar(`\n--- ${x.nombre} ---\n${x.contenido.trim()}\n--- fin de ${x.nombre} ---\n`);
    else { S.rutas.add(x.ruta); pegar.push(/\s/.test(x.ruta) ? `\`${x.ruta}\`` : x.ruta); }
  }
  if (pegar.length) insertar(pegar.join('\n'));
  $('txt').focus();
};

/* ---------- logs e inspector ---------- */
function addLog(id, fila) {
  let l = S.logs.get(id); if (!l) S.logs.set(id, l = []);
  l.push(fila); if (l.length > 2000) l.shift();
  if (esActiva() && S.sel === id && !S.doc && pasaFiltro(fila)) anexarFila(fila);
}
function rangoFiltro() {
  const o = S.filtro && S.ordenes.get(S.filtro);
  return o ? [o.t0 - 50, o.t1 ? o.t1 + 400 : Infinity] : null;
}
function pasaFiltro(f) { const r = rangoFiltro(); return !r || (f.ts >= r[0] && f.ts <= r[1]); }
function filaDom(f) {
  const d = h('div', {class: 'fila ' + f.k + (f.k === 'res' ? (f.ok ? ' ok' : ' no') : '')});
  if (f.k === 'tool') d.append(h('span', {text: '▸ ' + f.nombre + '  '}), h('span', {class: 'det', text: f.texto}));
  else if (f.k === 'orden') d.textContent = '⇢ ORDEN  ' + f.texto;
  else if (f.k === 'emit') d.textContent = `⇢ a ${nombre(f.para)}  ${f.texto}`;
  else if (f.k === 'cuenta' || f.k === 'rot') d.textContent = (f.k === 'rot' ? '⚡ ' : '◆ ') + f.texto;
  else if (f.k === 'res') d.textContent = (f.ok ? '✓ RESULTADO  ' : '✗ FALLO  ') + f.texto;
  else d.textContent = f.texto;
  return d;
}
function anexarFila(f) {
  const box = $('i-flujo'), pegado = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
  box.append(filaDom(f));
  while (box.childElementCount > 600) box.firstElementChild.remove();
  if (pegado) box.scrollTop = box.scrollHeight;
}
function pintarCabInsp() {
  const p = $('i-est');
  const pw = $('i-pw');
  if (S.doc) { $('i-nom').textContent = S.doc.nombre; $('i-nom').style.removeProperty('--c'); $('i-mod').textContent = S.doc.ruta; p.hidden = true; pw.hidden = true; return; }
  const a = agenteDe(S.sel); if (!a) return;
  pw.hidden = S.sel === 'dev' || a.id === cfg.director || !cfg.porId.has(a.id);
  pw.textContent = a.activo ? 'Apagar' : 'Encender'; pw.dataset.e = a.activo ? 'on' : 'off'; pw.title = a.activo ? 'Apagar este agente: el Director dejará de verlo' : 'Encender este agente';
  $('i-nom').textContent = a.nombre; $('i-nom').style.setProperty('--c', colorOk(a.color));
  $('i-mod').textContent = `${a.modelo} · ${a.rol || (a.id === cfg.director ? 'orquesta y responde' : '')}`;
  pintarLlm(a);
  const e = S.sel === 'dev' ? ({arrancando: 'pensando', listo: 'listo', caido: 'fallo'}[S.dev?.estado] ?? 'inactivo') : (S.est.get(S.sel) ?? 'inactivo');
  p.hidden = false; p.textContent = e.replace('_', ' '); p.dataset.e = e;
}
/** Selector de LLM del orbe abierto: los modelos del catálogo (el Director, solo los que pueden dirigir). */
function pintarLlm(a) {
  const sel = $('i-llm'), puesto = S.sel !== 'dev' && cfg.porId.has(a.id);
  sel.hidden = !puesto || !cfg.modelos.length;
  if (sel.hidden || document.activeElement === sel) return;
  const opciones = cfg.modelos.filter(m => a.id !== cfg.director || m.puede_dirigir)
    .map(m => h('option', {value: m.id, text: `${m.etiqueta || m.nombre || m.id}${m.sin_cuota ? ' · sin cuota' : ''}`}));
  if (!a.modelo_id) opciones.unshift(h('option', {value: '', text: `${a.modelo} (comando propio)`}));
  sel.replaceChildren(...opciones);
  sel.value = a.modelo_id ?? '';
}
$('i-llm').addEventListener('change', async ev => {
  const sel = ev.currentTarget, a = cfg.porId.get(S.sel); if (!a || !sel.value) return;
  try {
    const r = await fetch(`/api/config/puestos/${encodeURIComponent(a.id)}/modelo`, {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({modelo_id: sel.value})});
    if (!r.ok) { avisoFlotante(await r.text(), true); sel.value = a.modelo_id ?? ''; return; }
    avisoFlotante(`«${a.nombre}» ahora usa ${sel.selectedOptions[0]?.textContent ?? sel.value}`);
    sel.blur();
    await refrescarEquipo({t: 'equipo_actualizado', puesto: a.id});
  } catch { avisoFlotante('No se pudo cambiar el modelo: sin conexión con Lince', true); }
});
function vistaCodigo(texto) {
  const lineas = texto.replace(/\r\n?/g, '\n').split('\n'); if (lineas.at(-1) === '') lineas.pop();
  const tope = lineas.slice(0, 20000);
  return h('div', {class: 'codigo'}, h('pre', {class: 'nums', 'aria-hidden': 'true', text: tope.map((_, i) => i + 1).join('\n')}),
    h('pre', {class: 'cod', text: tope.join('\n') + (lineas.length > tope.length ? '\n… (recortado a 20 000 líneas)' : '')}));
}
function vistaDoc(doc) {
  if (doc.tipo === 'nota' || (doc.tipo === 'archivo' && /\.(md|markdown)$/i.test(doc.ruta))) return lectorMd(doc);
  if (doc.tipo === 'archivo') return vistaCodigo(doc.texto);
  if (doc.tipo === 'diff') {
    const caja = h('div', {class: 'diff'});
    const lineas = doc.texto.replace(/\r\n?/g, '\n').trimEnd().split('\n').slice(0, 4000);
    if (!doc.texto.trim()) caja.append(h('div', {class: 'meta', text: 'Sin diferencias.'}));
    let n = 0; // las primeras 60 líneas cambiadas entran escalonadas; el resto aparece ya puesto
    for (const l of lineas) {
      const cl = l.startsWith('+++') || l.startsWith('---') || l.startsWith('diff ') || l.startsWith('index ') ? 'meta'
        : l.startsWith('@@') ? 'hunk' : l.startsWith('+') ? 'add' : l.startsWith('-') ? 'del' : '';
      const fila = h('div', {class: cl, text: l || ' '});
      if ((cl === 'add' || cl === 'del') && n < 60) { fila.classList.add('an'); fila.style.setProperty('--i', String(n++)); }
      caja.append(fila);
    }
    return caja;
  }
  return h('div', {class: 'doc', text: doc.texto});
}
function renderInsp() {
  pintarCabInsp();
  const fl = $('i-filtro'), box = $('i-flujo'); box.replaceChildren();
  fl.hidden = !S.filtro || !!S.doc;
  if (S.doc) { box.append(vistaDoc(S.doc)); box.scrollTop = 0; return; }
  if (S.filtro) {
    fl.replaceChildren(h('span', {text: `Solo la orden #${S.filtro}`}),
      h('button', {class: 'x', type: 'button', 'aria-label': 'Quitar filtro', text: '×', onclick: () => { S.filtro = null; renderInsp(); }}));
  }
  const filas = (S.logs.get(S.sel) ?? []).filter(pasaFiltro).slice(-600);
  if (!filas.length) box.append(h('div', {class: 'fila', text: 'Sin actividad registrada todavía.'}));
  for (const f of filas) box.append(filaDom(f));
  box.scrollTop = S.filtro ? 0 : box.scrollHeight;
}
const mostrarInsp = () => mostrarModulo('insp');
function abrirInspector(id, ordenId = null) {
  S.sel = id; S.filtro = ordenId; S.doc = null; mostrarInsp();
  if (M.ok) M.enfocar(id === 'dev' ? null : id);
  renderInsp();
}
async function mostrarDoc(tipo, nombreArch, ruta, respuesta) {
  let texto;
  try { texto = await respuesta; } catch (e) { texto = 'No se pudo abrir.'; }
  S.sel = null; S.filtro = null; S.doc = {tipo, nombre: nombreArch, ruta, texto};
  if (M.ok) M.enfocar(null);
  mostrarInsp(); renderInsp();
}
const leerTexto = async r => r.ok ? r.text() : r.status === 415 ? 'Archivo binario: no se puede mostrar.' : r.status === 413 ? 'Archivo de más de 500 KB: no se muestra.' : `No se pudo abrir (${r.status}).`;
const abrirDoc = (n, ruta) => mostrarDoc('texto', n, ruta, fetch(url('/memoria/archivo?ruta=' + encodeURIComponent(ruta))).then(leerTexto));
const abrirArchivo = (n, ruta) => { if (M.ok && M.sector === 'archivos') CONST?.enfocarRuta(ruta); return mostrarDoc('archivo', n, ruta, fetch(url('/archivo?ruta=' + encodeURIComponent(ruta))).then(leerTexto)); };
/* Un .md abierto desde la constelación (cualquier proyecto de la bóveda, no solo la carpeta de la pestaña). */
const abrirNota = (ruta, nombreArch) => mostrarDoc('nota', nombreArch, ruta, fetch('/api/constelacion/archivo?ruta=' + encodeURIComponent(ruta)).then(r => r.ok ? r.json().then(d => d.texto) : leerTexto(r)));
/** «Adjuntar al Director»: solo la ruta en el chat, igual que arrastrar el archivo. Nada más de la constelación llega al prompt. */
function adjuntarRuta(ruta) {
  if (!activa) return;
  mostrarModulo('chat'); verBorrador(false);
  S.rutas.add(ruta); insertar(/\s/.test(ruta) ? `\`${ruta}\`` : ruta); $('txt').focus();
}
/** Vuela a un sector y hace `f` al aterrizar (si se llamara antes, el aterrizaje pisaría la cámara). */
function alLlegar(sector, f) {
  if (!M.ok) return;
  M.irASector(sector);
  const t0 = Date.now(), mirar = () => {
    const lista = M.sector === sector && !M.vuelo && !!constelacionDe(sector)?.estado.datos;
    if (lista) f(); else if (M.sector === sector && Date.now() - t0 < 20000) setTimeout(mirar, 120);
  };
  mirar();
}
/** Puente Historial → Archivos: enciende lo que tocó una conversación (o va a una sola nota). */
const absDeSesion = r => /^([a-z]:|\\\\)/i.test(r) ? r : `${activa.carpeta}\\${r}`;
/** Rutas que los agentes de esta pestaña tocaron hoy (lo mismo que alimenta «Cambios»). */
const tocadosHoy = () => activa ? [...S.toques.values()].filter(t => t.ts >= new Date().setHours(0, 0, 0, 0)).map(t => absDeSesion(t.ruta)) : [];
/** «Qué tocó el agente en esta tarea»: enciende en Archivos solo lo de esa conversación. */
async function verConversacionEn3D() {
  const c = await EPIS?.conversacion(activa?.conversacion);
  if (c?.archivos.length) verArchivos(c.archivos, c.t);
  else avisoFlotante('Esta conversación todavía no tocó archivos.');
}
function verArchivos(rutas, titulo, una = false) {
  alLlegar('archivos', () => {
    if (una) { if (!CONST.enfocarRuta(rutas[0])) abrirArchivo(rutas[0].split('\\').pop(), rutas[0]); return; }
    const n = CONST.resaltar(rutas, titulo);
    avisoFlotante(n ? `Encendidas ${n} de ${rutas.length} (las que son notas .md de la bóveda).` : 'Esos archivos no son notas .md de la bóveda.', !n);
  });
}
/** Puente Archivos → Historial: botón en la ficha de una nota, visible solo si alguna conversación la tocó. */
function botonHistorial(ruta) {
  const b = h('button', {type: 'button', class: 'c-btn', hidden: ''});
  EPIS?.conversacionesDe(ruta).then(v => {
    if (!v.length) return;
    b.hidden = false; b.textContent = `En el historial (${v.length})`; b.title = v.slice(0, 5).map(c => c.t).join('\n');
    b.onclick = () => alLlegar('historial', () => EPIS.enfocarConversacion(v.at(-1).id));
  });
  return [b];
}
/** .md formateado en el inspector, con [[wikilinks]] navegables y la opción de ver el código. */
function lectorMd(doc) {
  const cuerpo = h('div', {class: 'lector-cuerpo'});
  const formateado = () => {
    // Los enlaces relativos [texto](otra.md) pierden su href al sanear: se pasan a [[wikilink]] (fuera de bloques de código).
    const fuente = sinCabecera(doc.texto).split(/(```[\s\S]*?```|~~~[\s\S]*?~~~|`[^`\n]*`)/g)
      .map((t, i) => i % 2 ? t : t.replace(/\[([^\]\n]+)\]\((?!https?:|mailto:)([^)\n]+?\.md)(#[^)\n]*)?\)/gi, (_, x, d) => `[[${d.replace(/%20/g, ' ')}|${x}]]`)).join('');
    const el = md(fuente), nodos = [], w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    while (w.nextNode()) if (w.currentNode.nodeValue.includes('[[') && !w.currentNode.parentElement.closest('pre,code,a')) nodos.push(w.currentNode);
    for (const n of nodos) {
      const partes = n.nodeValue.split(/!?\[\[([^\]\n]+)\]\]/g);
      if (partes.length < 2) continue;
      n.replaceWith(...partes.map((t, i) => i % 2 === 0 ? t : h('button', {type: 'button', class: 'wl', title: t.split('|')[0], text: t.split('|')[1] ?? t, onclick: () => seguirEnlace(t, doc.ruta)})));
    }
    return el;
  };
  const poner = codigo => {
    doc.codigo = codigo;
    cuerpo.replaceChildren(codigo ? vistaCodigo(doc.texto) : formateado());
    for (const b of barra.querySelectorAll('[data-v]')) b.setAttribute('aria-pressed', String((b.dataset.v === 'codigo') === codigo));
  };
  const b = (texto, extra, f) => h('button', {type: 'button', class: 'btn peq', text: texto, onclick: f, ...extra});
  const barra = h('div', {class: 'lector-barra'}, b('Vista', {'data-v': 'vista'}, () => poner(false)), b('Código', {'data-v': 'codigo'}, () => poner(true)),
    h('span', {class: 'lector-hueco'}), b('Adjuntar al Director', {}, () => adjuntarRuta(doc.ruta)), ...accionesDoc(doc));
  const raizDoc = h('div', {class: 'lector'}, barra, cuerpo);
  poner(!!doc.codigo);
  return raizDoc;
}
/** El botón de Obsidian (o del programa por defecto) en el lector. */
const accionesDoc = doc => CONST ? [CONST.botonObsidian(doc.ruta, 'btn peq')] : [];
/** Clic en un [[wikilink]]: abre la nota destino y, si está en la constelación, la cámara va a su estrella. */
function seguirEnlace(texto, desde) {
  const destino = CONST?.resolver(texto, desde);
  if (!destino) { avisoFlotante(`No encontré «${texto.split('|')[0]}». Entra en la constelación de Archivos para cargar la bóveda.`, true); return; }
  if (M.ok && M.sector === 'archivos') CONST.enfocarRuta(destino);
  abrirNota(destino, destino.split('\\').pop());
}
function cerrarInspector() {
  S.sel = null; S.filtro = null; S.doc = null;
  ocultarInsp();
  if (M.ok) M.enfocar(null);
}
$('i-x').addEventListener('click', cerrarInspector);
$('i-pw').addEventListener('click', () => { const a = cfg.porId.get(S.sel); if (a) alternarPuesto(a.id, !a.activo); });

/* ---------- bitácora de órdenes ---------- */
const bit = $('bit'), tip = $('tip');
function mostrarTip(ev, o) {
  tip.hidden = false;
  tip.textContent = `#${o.id} → ${nombre(o.para)}${o.t1 ? (o.ok ? '  ✓' : o.cancelada ? '  (cancelada)' : '  ✗') : '  …en curso'}\n${recortar(o.texto, 420)}`;
  tip.style.left = Math.min(ev.clientX + 14, innerWidth - 360) + 'px';
  tip.style.top = Math.max(8, ev.clientY - tip.offsetHeight - 12) + 'px';
}
function pintarBit() {
  S.sucio = false;
  const W = bit.clientWidth, H = bit.clientHeight;
  bit.replaceChildren();
  if (!W || !H || !cfg.director) return;
  $('bitacora').querySelector('.esq-carriles')?.remove();
  if (!S.cargado) { // carriles con barras, sin datos todavía
    for (let i = 0; i < 4; i++) { s('rect', {class: 'esq-svg', x: 12, y: 22 + i * 36, width: 70, height: 9, rx: 3}, bit); s('rect', {class: 'esq-svg', x: 110 + i * 40, y: 22 + i * 36, width: Math.max(40, W * ANCHOS[i] / 200), height: 9, rx: 3}, bit); }
    return;
  }
  if (!S.ordenes.size && !S.avisos.length) { // sin nada que mostrar: un mensaje centrado, no «una fila del Director»
    const t = s('text', {x: W / 2, y: H / 2, class: 'sin-ordenes', 'text-anchor': 'middle', 'dominant-baseline': 'middle'}, bit);
    t.textContent = 'Sin órdenes todavía. Cada orden del director aparecerá aquí como un trazo.';
    return;
  }
  const carriles = [cfg.director, ...cfg.agentes.filter(a => a.activo && a.id !== cfg.director).map(a => a.id)];
  const top = 22, alto = (H - top - 4) / carriles.length, Y = i => top + (i + .5) * alto;
  const PL = 104, PR = 14, ahora = Date.now();
  const ords = [...S.ordenes.values()].filter(o => carriles.includes(o.para)), avisos = S.avisos;
  carriles.forEach((id, i) => {
    s('line', {x1: PL - 8, x2: W - PR, y1: Y(i), y2: Y(i), class: 'carril'}, bit);
    const t = s('text', {x: 12, y: Y(i), class: 'carril-n'}, bit); t.textContent = nombre(id);
  });
  if (!ords.length && !avisos.length) return; // órdenes de agentes que ya no están en el equipo
  const t0 = Math.min(...ords.map(o => o.t0), ...avisos.map(a => a.ts)), span = Math.max(ahora - t0, 20000);
  const X = t => PL + (t - t0) / span * (W - PL - PR);
  const paso = [5, 10, 30, 60, 120, 300, 600, 1800, 3600].map(x => x * 1000).find(x => span / x <= 10) ?? 7200000;
  for (let t = 0; t <= span; t += paso) {
    s('line', {x1: X(t0 + t), x2: X(t0 + t), y1: top, y2: H, class: 'rej'}, bit);
    if (t && X(t0 + t) > W - PR - 34) continue; // la marca no cabe entera: mejor sin rótulo que cortada («+2»)
    const l = s('text', {x: X(t0 + t) + 3, y: top - 6, class: 'rej-n'}, bit);
    l.textContent = '+' + (t >= 60000 ? t / 60000 + 'm' : t / 1000 + 's');
  }
  const idx = id => carriles.indexOf(id);
  for (const o of ords) {
    const a = cfg.porId.get(o.para), c = colorOk(a?.color), yd = Y(0), ya = Y(idx(o.para));
    const x0 = X(o.t0), x1 = Math.max(X(o.t1 ?? ahora), x0 + 12), g = s('g', {class: 'orden-g'}, bit);
    // La bitácora se repinta cada 300 ms: el retardo negativo hace que la animación siga donde iba.
    const edad = Math.max(0, ahora - o.t0);
    if (edad < 600) {
      g.classList.add('nueva'); g.style.animationDelay = `-${edad}ms`;
      const luz = s('rect', {x: PL - 8, y: ya - alto / 2, width: Math.max(0, W - PL - PR + 8), height: alto, fill: c, class: 'destello'}, g);
      luz.style.animationDelay = `-${edad}ms`;
    }
    const hit = s('rect', {x: x0 - 4, y: Math.min(yd, ya) - 4, width: x1 - x0 + 12, height: Math.abs(ya - yd) + 8, class: 'hit'}, g);
    s('path', {d: `M${x0} ${yd} C${x0} ${(yd + ya) / 2} ${x0 + 12} ${(yd + ya) / 2} ${x0 + 12} ${ya}`, class: 'trazo'}, g);
    s('rect', {x: x0 + 12, y: ya - 3, width: Math.max(2, x1 - x0 - 12), height: 6, rx: 2, fill: c, class: 'barra'}, g);
    if (o.t1) s('circle', {cx: x1, cy: ya, r: 4.5, class: o.ok ? 'fin-ok' : 'fin-no'}, g);
    else s('circle', {cx: x1, cy: ya, r: 4, class: 'cabeza'}, g);
    hit.addEventListener('mousemove', ev => mostrarTip(ev, o));
    hit.addEventListener('mouseleave', () => { tip.hidden = true; });
    hit.addEventListener('click', () => abrirInspector(o.para, o.id));
  }
  // rotación de cuentas: una marca vertical con el motivo («cuenta A agotada → sigue con B»)
  for (const a of avisos) {
    const x = X(a.ts), g = s('g', {class: 'rot-g'}, bit);
    s('line', {x1: x, x2: x, y1: top - 2, y2: H - 2, class: 'rot-l'}, g);
    s('rect', {x: x - 6, y: top - 2, width: 12, height: H - top, class: 'hit'}, g);
    const t = s('text', {x: Math.min(x + 4, W - 150), y: top + 10, class: 'rot-n'}, g); t.textContent = '⚡ ' + recortar(a.texto, 38);
    g.addEventListener('mousemove', ev => { tip.hidden = false; tip.textContent = a.texto; tip.style.left = Math.min(ev.clientX + 14, innerWidth - 360) + 'px'; tip.style.top = Math.max(8, ev.clientY - tip.offsetHeight - 12) + 'px'; });
    g.addEventListener('mouseleave', () => { tip.hidden = true; });
  }
}
setInterval(() => { if (activa && ([...S.ordenes.values()].some(o => !o.t1) || S.sucio)) pintarBit(); }, 300);
new ResizeObserver(() => pintarBit()).observe($('bitacora'));

/* ---------- historial de conversaciones: tarjeta de reanudar, título, mensajes anteriores y la lista ---------- */
const pedir = (ruta, metodo = 'GET', cuerpo) => fetch(ruta, {method: metodo, ...(cuerpo && {headers: {'content-type': 'application/json'}, body: JSON.stringify(cuerpo)})});
async function oAviso(r) { if (!r.ok) avisoFlotante((await r.text()) || `Error ${r.status}`, true); return r.ok; }

function tarjetaInterrumpida(e) {
  const decidir = async accion => { await oAviso(await pedir(url('/' + accion), 'POST')); };
  return h('article', {class: 'llamada interrumpida', 'aria-label': 'Trabajo interrumpido'},
    h('p', {class: 'int-tit', text: 'Se interrumpió al cerrar Lince'}),
    e.pedido ? h('p', {class: 'll-resumen', text: e.pedido}) : '',
    h('ul', {class: 'int-ordenes'}, ...(e.ordenes.length ? e.ordenes.map(o => h('li', {}, h('strong', {text: nombre(o.para) + ': '}), o.texto))
      : [h('li', {text: 'El director estaba preparando su respuesta.'})])),
    e.cola?.length ? h('p', {class: 'll-meta', text: `${e.cola.length} mensaje(s) en cola`}) : '',
    h('div', {class: 'int-botones'},
      h('button', {class: 'btn peq pri', type: 'button', text: 'Reanudar', onclick: () => decidir('reanudar')}),
      h('button', {class: 'btn peq pel', type: 'button', text: 'Descartar', onclick: () => decidir('descartar')})));
}

async function nuevaConversacion(o) {
  if (ocupada(o) && !(await confirmar('Nueva conversación', `«${o.nombre}» tiene una tarea en curso. Empezar otra la cancela.`, 'Cancelar tarea y empezar'))) return;
  if (ocupada(o)) await pedir(`/api/sesiones/${o.id}/cancelar`, 'POST');
  const r = await pedir(`/api/sesiones/${o.id}/conversacion`, 'POST');
  if (await oAviso(r)) { o.conversacion = (await r.json()).conversacion; if (moduloVisible('hist')) cargarHistorial(); }
}

/* título de la conversación en la cabecera del chat */
async function cargarTitulo() {
  const o = activa; if (!o?.conversacion) { $('chat-cab').hidden = true; return; }
  let d;
  try { d = await (await pedir(`/api/historial/${o.conversacion}`)).json(); } catch { return; }
  if (activa !== o || d.id !== o.conversacion || $('chat-cab').querySelector('input')) return;
  $('chat-cab').hidden = !d.titulo;
  $('chat-titulo').textContent = d.titulo;
}
/** Cambia un texto por un campo; Enter o salir guarda, Esc no. */
function editarEnSitio(el, valor, guardar) {
  const inp = h('input', {type: 'text', value: valor, maxlength: '100', 'aria-label': 'Título de la conversación'});
  el.hidden = true; el.after(inp); inp.focus(); inp.select();
  let hecho = false;
  const fin = async si => {
    if (hecho) return; hecho = true;
    const v = inp.value.trim(); inp.remove(); el.hidden = false;
    if (si && v && v !== valor) await guardar(v);
  };
  inp.addEventListener('keydown', ev => { ev.stopPropagation(); if (ev.key === 'Enter') fin(true); else if (ev.key === 'Escape') fin(false); });
  inp.addEventListener('blur', () => fin(true));
  for (const t of ['click', 'dblclick']) inp.addEventListener(t, ev => ev.stopPropagation());
}
async function titular(id, titulo) {
  if (!(await oAviso(await pedir(`/api/historial/${id}`, 'PATCH', {titulo})))) return;
  cargarTitulo(); if (moduloVisible('hist')) cargarHistorial();
}
const editarTitulo = () => editarEnSitio($('chat-titulo'), $('chat-titulo').textContent, t => titular(activa.conversacion, t));
$('chat-titulo').addEventListener('dblclick', editarTitulo);
$('chat-titulo').addEventListener('keydown', ev => { if (ev.key === 'F2' || ev.key === 'Enter') editarTitulo(); });

/* mensajes anteriores: se piden al llegar arriba y se anteponen */
function pintarAnteriores() {
  msgs.querySelector('.anteriores')?.remove();
  if (S.hayAntes) msgs.prepend(h('button', {class: 'btn peq anteriores', type: 'button', text: 'Cargar mensajes anteriores', onclick: cargarAnteriores}));
}
let cargandoAntes = false;
async function cargarAnteriores() {
  const o = activa; if (cargandoAntes || !o || !o.S.hayAntes || o.S.primerN === null) return;
  cargandoAntes = true;
  try {
    const estado = o.S, r = await pedir(`/api/sesiones/${o.id}/anteriores?antes=${estado.primerN}`);
    if (!(await oAviso(r))) return;
    const d = await r.json();
    if (o.S !== estado) return; // se reconectó mientras tanto
    const viejo = {id: o.id, nombre: o.nombre, S: nuevoEstado()};
    for (const e of d.eventos) procesar(viejo, {...e, sesion: o.id});
    const v = viejo.S;
    for (const x of v.ordenes.values()) if (!x.t1) Object.assign(x, {t1: x.t0, ok: false, cancelada: true});
    estado.chat = v.chat.concat(estado.chat);
    for (const k of ['ordenes', 'pruebas', 'toques']) for (const [id, x] of v[k]) if (!estado[k].has(id)) estado[k].set(id, x);
    for (const [id, l] of v.logs) estado.logs.set(id, l.concat(estado.logs.get(id) ?? []));
    estado.primerN = v.primerN ?? estado.primerN;
    estado.hayAntes = d.mas && d.eventos.length > 0;
    estado.sucio = true;
    if (activa === o) {
      const alto = msgs.scrollHeight, arriba = msgs.scrollTop;
      msgs.replaceChildren(); for (const e of estado.chat) addChat(e, false);
      pintarAnteriores();
      msgs.scrollTop = msgs.scrollHeight - alto + arriba;
    }
  } finally { cargandoAntes = false; }
}
msgs.addEventListener('scroll', () => { if (leyendoArriba && msgs.scrollTop < 30 && msgs.scrollHeight > msgs.clientHeight) cargarAnteriores(); });

/* la lista */
const HIST = {filas: [], previa: null, turno: 0};
const proyecto = c => c.split(/[\\/]+/).filter(Boolean).at(-1) ?? c;
function grupoDe(ms) {
  const dia = t => new Date(t).setHours(0, 0, 0, 0), dias = Math.round((dia(Date.now()) - dia(ms)) / 86400000);
  return dias <= 0 ? 'Hoy' : dias === 1 ? 'Ayer' : dias < 7 ? 'Esta semana' : 'Anteriores';
}
async function cargarHistorial() {
  const turno = ++HIST.turno;
  if (!$('hist-lista').childElementCount) $('hist-lista').append(esqueleto('esq-filas esq-hist', 8));
  const q = new URLSearchParams({q: $('hist-buscar').value, carpeta: $('hist-carpeta').value});
  let d;
  try { d = await (await pedir('/api/historial?' + q)).json(); } catch { $('hist-lista').replaceChildren(h('p', {class: 'vacio', text: 'No se pudo leer el historial.'})); return; }
  if (turno !== HIST.turno) return;
  HIST.filas = d.conversaciones;
  const sel = $('hist-carpeta'), elegido = sel.value;
  sel.replaceChildren(h('option', {value: '', text: 'Todos los proyectos'}), ...d.carpetas.map(c => h('option', {value: c, title: c, text: proyecto(c)})));
  sel.value = elegido;
  pintarHistorial();
}
function pintarHistorial() {
  const caja = $('hist-lista'), foco = document.activeElement?.closest?.('.hist-fila')?.dataset.id;
  caja.replaceChildren();
  if (!HIST.filas.length) { caja.append(h('p', {class: 'vacio', text: $('hist-buscar').value ? 'Nada coincide con la búsqueda.' : 'Aún no hay conversaciones.'})); return; }
  let grupo = '', ul;
  for (const f of HIST.filas) {
    const g = grupoDe(f.actualizada);
    if (g !== grupo) { grupo = g; ul = h('ul', {class: 'hist-grupo'}); caja.append(h('h2', {text: g}), ul); }
    const cuando = new Date(f.actualizada);
    const hhmm = grupo === 'Hoy' || grupo === 'Ayer' ? cuando.toLocaleTimeString('es-CL', {hour: '2-digit', minute: '2-digit', hour12: false}) : cuando.toLocaleDateString('es-CL', {day: '2-digit', month: '2-digit'});
    const interrumpida = f.estado === 'interrumpida';
    const titulo = h('span', {class: 'hist-tit', text: f.titulo || '(sin título)'});
    const fila = h('button', {class: 'hist-fila' + (f.abierta ? ' abierta' : ''), type: 'button', 'data-id': f.id, title: `${f.carpeta}\nDoble clic o Enter: abrir · Supr: borrar`},
      h('span', {class: 'hist-l1'}, interrumpida ? h('i', {class: 'hist-punto', role: 'img', 'aria-label': 'interrumpida', title: 'Quedó interrumpida'}) : '', titulo),
      h('span', {class: 'hist-l2', text: `${proyecto(f.carpeta)} · ${hhmm} · ${f.mensajes} msj · ${usd(f.costo_usd)}${f.abierta ? ' · abierta' : ''}`}));
    fila.addEventListener('click', ev => { if (ev.detail < 2) previsualizar(f.id); });
    fila.addEventListener('dblclick', () => abrirConversacion(f.id));
    fila.addEventListener('keydown', ev => {
      if (ev.key === 'Enter') { ev.preventDefault(); abrirConversacion(f.id); }
      else if (ev.key === 'Delete') { ev.preventDefault(); borrarConversacion(f); }
    });
    const menu = h('div', {class: 'menu hist-menu', role: 'menu', hidden: ''},
      ...[['Renombrar', () => editarEnSitio(titulo, f.titulo, t => titular(f.id, t))], ['Exportar a .md', () => exportar(f)], ['Borrar', () => borrarConversacion(f)]]
        .map(([t, fn]) => h('button', {type: 'button', role: 'menuitem', text: t, onclick: () => { menu.hidden = true; fn(); }})));
    const mas = h('button', {class: 'x hist-mas', type: 'button', 'aria-label': `Opciones de ${f.titulo}`, 'aria-haspopup': 'menu', text: '⋯',
      onclick: ev => { ev.stopPropagation(); const abrir = menu.hidden; for (const m of caja.querySelectorAll('.hist-menu')) m.hidden = true; menu.hidden = !abrir; }});
    ul.append(h('li', {class: 'menu-wrap'}, fila, mas, menu));
    if (foco === f.id) fila.focus();
  }
}
document.addEventListener('click', e => { if (!e.target.closest('.hist-mas')) for (const m of document.querySelectorAll('.hist-menu')) m.hidden = true; });
async function previsualizar(id) {
  if (M.ok && M.sector === 'historial') EPIS?.enfocarConversacion(id);
  const caja = $('hist-previa');
  let d;
  try { d = await (await pedir(`/api/historial/${id}`)).json(); } catch { return; }
  HIST.previa = id; caja.hidden = false;
  caja.replaceChildren(
    h('div', {class: 'mcp-cab'}, h('span', {text: d.titulo}), h('button', {class: 'btn peq pri', type: 'button', text: 'Abrir', onclick: () => abrirConversacion(id)}),
      h('button', {class: 'x', type: 'button', 'aria-label': 'Cerrar la vista previa', text: '×', onclick: () => { caja.hidden = true; HIST.previa = null; }})),
    ...d.mensajes.map(m => h('p', {class: 'hist-msj ' + (m.de === 'usuario' ? 'usuario' : 'director')}, h('b', {text: m.de === 'usuario' ? 'Tú: ' : 'Director: '}), m.texto)));
}
function destello(id) {
  const t = document.querySelector(`.tab[data-id="${id}"]`); if (!t) return;
  t.classList.remove('destello'); void t.offsetWidth; t.classList.add('destello');
  mostrarModulo('chat');
}
async function abrirConversacion(id) {
  const r = await pedir(`/api/historial/${id}/abrir`, 'POST');
  if (!(await oAviso(r))) return;
  const d = await r.json(), v = d.sesion;
  if (d.quita && sesiones.has(d.quita)) { // misma carpeta: la nueva ocupa el sitio de la anterior
    const orden = [...sesiones].map(([k, o]) => k === d.quita ? null : [k, o]);
    sesiones.clear();
    for (const par of orden) {
      if (par) sesiones.set(...par);
      else { cursor.delete(v.id); sesiones.set(v.id, {id: v.id, nombre: v.nombre, carpeta: v.carpeta, veOrq: !!v.ve_orq, conversacion: v.conversacion, S: nuevoEstado()}); conectar(); }
    }
    if (activa?.id === d.quita) activa = null;
  }
  const nueva = !sesiones.has(v.id), o = añadirSesion(v);
  o.conversacion = v.conversacion;
  activar(o.id);
  if (nueva) M.nacerSesion?.(o.id); // su sistema director nace al llegar la cámara
  destello(o.id);
  setTimeout(cargarHistorial, 300);
}
async function borrarConversacion(f) {
  if (!(await oAviso(await pedir(`/api/historial/${f.id}`, 'DELETE')))) return;
  if (HIST.previa === f.id) $('hist-previa').hidden = true;
  const barra = $('hist-deshacer');
  barra.querySelector('span').textContent = `Borrada «${recortar(f.titulo, 40)}»`;
  barra.querySelector('button').onclick = async () => { barra.hidden = true; await oAviso(await pedir(`/api/historial/${f.id}/recuperar`, 'POST')); cargarHistorial(); };
  barra.hidden = false;
  clearTimeout(barra.tm); barra.tm = setTimeout(() => { barra.hidden = true; }, 10000);
  cargarHistorial();
}
async function exportar(f) {
  const r = await pedir(`/api/historial/${f.id}/exportar`);
  if (!(await oAviso(r))) return;
  const texto = await r.text();
  const a = h('a', {href: URL.createObjectURL(new Blob([texto], {type: 'text/markdown'})), download: `${(f.titulo || 'conversacion').replace(/[^\p{L}\p{N} _-]/gu, '').trim().slice(0, 60) || 'conversacion'}.md`});
  a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 5000);
  try { await navigator.clipboard.writeText(texto); avisoFlotante('Exportada a .md (también copiada al portapapeles).'); }
  catch { avisoFlotante('Exportada a .md.'); }
}
let tmHist = 0;
$('hist-buscar').addEventListener('input', () => { clearTimeout(tmHist); tmHist = setTimeout(cargarHistorial, 250); });
$('hist-carpeta').addEventListener('change', cargarHistorial);

/* ---------- eventos del servidor (cada uno trae su sesión) ---------- */function procesar(o, e) {
  const previo = S; S = o.S; // los datos van a la sesión del evento; la UI solo se toca si es la visible
  try {
    const vivo = Date.now() - e.ts < 3000;
    if (o === activa) HUB.motor.evento(e, vivo);
    if (e.n !== undefined && (S.primerN === null || e.n < S.primerN)) S.primerN = e.n;
    switch (e.t) {
      case 'historial':
        if (e.completo) { o.S = nuevoEstado(); S = o.S; if (o === activa) reconstruir(); actualizarTab(o); }
        S.hayAntes = e.mas; o.conversacion = e.conversacion; S.cargado = true; S.sucio = true;
        if (esActiva()) { msgs.querySelector('.esq-chat')?.remove(); pintarAnteriores(); cargarTitulo(); }
        break;
      case 'reinicio': cursor.delete(o.id); conectar(); break; // otra conversación en la misma pestaña: se vuelve a leer todo
      case 'interrumpida': chat(e, vivo); break;
      case 'interrupcion_resuelta':
        S.chat = S.chat.filter(x => x.t !== 'interrumpida');
        if (esActiva()) msgs.querySelector('.interrumpida')?.remove();
        break;
      case 'estado':
        if (vivo && esActiva() && M.ok && e.agente === cfg.director) { // larga exposición: la placa abarca un turno del director
          const antes = S.est.get(cfg.director);
          if (e.estado === 'pensando' && antes !== 'pensando') VIS?.turnoEmpieza();
          else if (e.estado === 'inactivo' && antes !== 'inactivo') VIS?.turnoTermina();
        }
        if (cfg.porId.has(e.agente)) setEstado(e.agente, e.estado, e.ts);
        if (e.agente === cfg.director && ['inactivo', 'fallo', 'necesita_ayuda'].includes(e.estado)) parcial('');
        actualizarTab(o); break;
      case 'chat_delta': parcial(e.texto); if (vivo && esActiva() && M.ok) VIS?.texto(cfg.director, e.texto); break;
      case 'cola': S.cola = e.cola; if (esActiva()) pintarCola(); break;
      case 'entrega_nueva': // B4: llega un informe; el bus lo manda a todas las pestañas, se avisa una vez
        if (vivo && esActiva()) avisoEntrega(e);
        break;
      case 'chat':
        if (e.de === 'director') parcial('');
        chat(e, vivo);
        if (vivo && e.de === 'usuario') setTimeout(() => { if (activa === o) cargarTitulo(); if (moduloVisible('hist')) cargarHistorial(); }, 500);
        break;
      case 'orden': {
        S.ordenes.set(e.orden_id, {id: e.orden_id, para: e.para, texto: e.texto, t0: e.ts, t1: null, ok: null,
          lineas: [], n: 0, tools: [], final: '', uso: null, plegada: false, expandida: false, revisa: e.revisa ?? null});
        S.sucio = true;
        chat({t: 'orden', orden_id: e.orden_id, ts: e.ts}, vivo);
        addLog(e.de, {ts: e.ts, k: 'emit', para: e.para, texto: e.texto});
        if (cfg.porId.has(e.para)) {
          addLog(e.para, {ts: e.ts, k: 'orden', texto: e.texto});
          S.enVuelo.set(e.para, (S.enVuelo.get(e.para) ?? 0) + 1); vuelo(e.para);
          if (vivo) pulso3d(e.para, AMBAR, false, e.texto.trim().split(/\s+/).slice(0, 3).join(' ').slice(0, 28));
          if (vivo && esActiva() && M.ok) VIS?.trazo(e.para, AMBAR);
        }
        break;
      }
      case 'resultado': {
        const ord = S.ordenes.get(e.orden_id);
        if (ord) { ord.t1 = e.ts; ord.ok = e.ok; ord.revertido = e.revertido ?? null; ord.cancelada = !!e.interrumpida; ord.final = e.texto ?? e.resumen ?? ''; ord.uso = e.uso ?? null; ord.cambios = e.cambios ?? null; S.sucio = true; refrescarTarjeta(ord.id, vivo); }
        S.enVuelo.set(e.de, Math.max(0, (S.enVuelo.get(e.de) ?? 1) - 1)); vuelo(e.de);
        // `tocado` sale cuando el agente PIDE editar, antes de que el archivo cambie: al terminar la orden se recarga de nuevo (como el dev server)
        if (vivo && esActiva() && vistaArch() && moduloVisible('prev') && (e.escribe || e.cambios)) programarRecarga();
        if (cfg.porId.has(e.de)) {
          addLog(e.de, {ts: e.ts, k: 'res', ok: e.ok, texto: e.resumen});
          if (vivo) {
            pulso3d(e.de, e.ok ? CIAN : BERM, true, '', !e.ok);
            if (esActiva() && M.ok) { VIS?.trazo(e.de, e.ok ? CIAN : BERM); VIS?.resultado(e.de, {ok: e.ok, texto: e.resumen || e.texto, orden: e.orden_id}); VIS?.apagarHuellas(e.de); VIS?.diff(e.de, e.cambios); }
            if (esActiva()) { recargarMemoria(); if ((e.escribe && e.ok) || e.cambios) setTimeout(cargarCambios, 600); }
          }
        }
        break;
      }
      case 'log': {
        addLog(e.agente, {ts: e.ts, k: 'log', texto: e.texto});
        if (vivo && esActiva() && M.ok) { M.escribe(e.agente); VIS?.texto(e.agente, e.texto); }
        const o = S.ordenes.get(e.orden_id);
        if (o) { o.lineas.push(e.texto); if (o.lineas.length > MAX_LINEAS) o.lineas.shift(); o.n++; refrescarTarjeta(o.id, vivo); }
        break;
      }
      case 'herramienta': {
        addLog(e.agente, {ts: e.ts, k: 'tool', nombre: e.nombre, texto: e.detalle});
        if (vivo && esActiva() && M.ok) { M.escribe(e.agente); VIS?.herramienta(e.agente, e.nombre); }
        const o = S.ordenes.get(e.orden_id);
        if (o && o.tools.length < MAX_TOOLS) { o.tools.push({nombre: e.nombre, detalle: e.detalle ?? ''}); refrescarTarjeta(o.id, vivo); }
        const m = /^mcp__(.+?)__/.exec(e.nombre);
        if (m) sinapsis(e.agente, m[1]);
        if (m && vivo) HERR?.usar(e.agente, e.nombre);
        break;
      }
      case 'memoria':
        if (vivo) {
          S.recientes.add(e.texto);
          setTimeout(() => o.S.recientes.delete(e.texto), 4000);
          avisoFlotante(`Director recordó: ${recortar(verTexto(e.texto), 140)}`);
        }
        if (esActiva()) recargarMemoria();
        break;
      case 'tests':
        S.pruebas.set(e.run, {run: e.run, comando: e.comando, pide: e.pide, hechos: 0, total: 0, linea: '', fin: null});
        chat({t: 'tests', run: e.run, ts: e.ts}, vivo);
        break;
      case 'tests_avance': {
        const p = S.pruebas.get(e.run);
        if (p && !p.fin) { Object.assign(p, {hechos: e.hechos, total: e.total, fallan: e.fallan ?? 0, linea: e.linea}); refrescarTests(e.run); }
        break;
      }
      case 'tests_fin': {
        const p = S.pruebas.get(e.run);
        if (p) { p.fin = e; refrescarTests(e.run); }
        break;
      }
      case 'gasto':
        S.gasto = e.gasto;
        if (esActiva()) pintarGasto(vivo);
        if (vivo) { GASTO.t = 0; if (moduloVisible('sis')) cargarInforme(); cargarCuentas(); cargarTrabajo(); } // la llamada movió la ventana de cupo y el trabajo de hoy
        break;
      case 'presupuesto_aviso':
        if (vivo) avisoFlotante(`«${o.nombre}»: ya va el ${Math.round((e.tarea ?? e.gasto.fraccion) * 100)} % ${e.tarea ? 'del tope de esta tarea' : 'del presupuesto'}.`, true);
        break;
      case 'presupuesto_pausa': {
        chat({t: 'pausa', gasto: e.gasto, tarea: e.tarea, ts: e.ts}, vivo);
        break;
      }
      case 'presupuesto_decidido': {
        const p = S.chat.findLast(x => x.t === 'pausa');
        if (p) p.resuelta = e.seguir;
        if (esActiva() && p) msgs.querySelector('.pausa-gasto:last-of-type')?.replaceWith(tarjetaPausa(p));
        break;
      }
      case 'tests_sin_configurar': if (vivo && esActiva()) avisoTests(e.sugerencias ?? []); break; // el agente «tests» lo dice una vez
      case 'vista': if (vivo) vistaPedida(e); break; // el director (o otra ventana) pidió abrir algo en la vista previa
      case 'tocado':
        if (vivo && M.ok) {
          const abs = /^([a-z]:|\\\\)/i.test(e.ruta) ? e.ruta : `${o.carpeta}\\${e.ruta}`;
          CONST?.tocado(abs);
          if ((e.accion ?? e.toque.tipo) === 'consultado') CONST?.sinapsis(abs); // lectura: rayo hasta la estrella (v27)
          else if (M.nivel() > 1) CONST?.impacto?.(abs); // edición: hilos hacia las notas enlazadas (v30); no en gráficos bajos
        }
        if (vivo && esActiva() && S.vista) recargarVista(e.ruta);
        S.toques.set(e.ruta.toLowerCase(), {...e.toque, ruta: e.ruta});
        for (const orden of S.ordenes.values()) { // a qué tarea en curso pertenece el toque
          if (orden.t1 || orden.para !== e.toque.agente) continue;
          (orden.archivos ??= new Set()).add(e.ruta);
          if (esActiva()) { const b = $('msgs').querySelector(`.llamada[data-orden="${orden.id}"] .ll-3d`); if (b) { b.hidden = false; b.textContent = `Ver en 3D (${orden.archivos.size})`; } }
        }
        // la onda es de las ediciones: `toque.tipo` es el máximo acumulado, la acción de ahora viene aparte (`accion`)
        if (vivo && esActiva() && M.ok && (e.accion ?? e.toque.tipo) !== 'consultado') M.archivo(e.toque.agente, e.ruta);
        if (vivo && esActiva() && moduloVisible('arch')) tocadoEnVivo(e.ruta);
        break;
      case 'restaurado':
        if (vivo && esActiva()) { avisoFlotante(`Restaurado: ${e.restaurados} archivo(s) recuperados, ${e.borrados} borrados.`); cargarCambios(); }
        break;
      case 'diagnostico': if (vivo) cargarDiag(); break;
      case 'director_cambiado': case 'equipo_actualizado': if (vivo) refrescarEquipo(e); break;
      case 'borrador':
        if (esActiva()) pintarModoGratis();
        if (vivo) avisoFlotante(`Borrador de ${e.modelo} revisado: ${Math.round(e.tokens / 1000)} k tokens hechos gratis.`);
        break;
      case 'sistemas': AG.cambio(); break;
      case 'sistema_ev': if (vivo && M.ok) M.hijos.evento(e); break;
      case 'director_respaldo': S.respaldo = e.activo ? e : null; if (esActiva()) pintarChipDir(); break; // la cuota del Director se agotó (o volvió)
      case 'cuenta': case 'cuentas': cargarCuentas(); break; // estado de una cuenta o lista cambiada: se vuelve a pedir
      case 'cuenta_uso': {
        S.cuentaDe.set(e.agente, e.nombre);
        addLog(e.agente, {ts: e.ts, k: 'cuenta', texto: `cuenta: ${e.nombre}${e.orden_id ? ` (orden #${e.orden_id})` : ''}`});
        if (esActiva() && cfg.porId.has(e.agente)) { pintarNodo(e.agente); actualizarCuotas(); }
        break;
      }
      case 'rotacion': {
        const texto = `cuenta ${e.de} ${e.motivo === 'sin_sesion' ? 'sin sesión' : 'agotada'} → sigue con ${e.a}`;
        S.avisos.push({ts: e.ts, texto}); S.sucio = true;
        addLog(e.agente, {ts: e.ts, k: 'rot', texto});
        if (vivo && esActiva() && M.ok) { M.nucleo.pulso = M.t; M.barrido(e.agente, colorCta(e.de), colorCta(e.a)); } // destello en el núcleo y barrido de color en el halo
        break;
      }
      case 'dev':
        const antes = S.dev?.estado;
        S.dev = {estado: e.estado, url: e.url, proxy: e.proxy, inicio: e.inicio || '/', motivo: e.motivo || ''};
        if (e.estado === 'detenido') { S.sels = []; S.pvModo = false; S.devPath = null; }
        if (esActiva()) { renderPreview(); cargarFrame(e.estado === 'listo' && antes !== 'listo'); if (S.sel === 'dev') pintarCabInsp(); }
        break;
      case 'dev_recargar': if (vivo && esActiva() && devListo()) aPicker({cmd: 'nav', dir: 'reload'}); break;
    }
  } finally { S = activa ? activa.S : previo; } // tras procesar, `S` vuelve a ser el de la sesión visible
}

/* Un solo EventSource para todas las pestañas (HTTP/1.1 solo da 6 conexiones por origen). `cursor`: hasta dónde llegó
   cada sesión; al reabrirlo el servidor manda solo lo que falta (o la foto completa, con `historial.completo`). */
const cursor = new Map(); // sesión → "generación:n"
let flujo = null, conexionPendiente = false;
function conectar() {
  if (conexionPendiente) return;
  conexionPendiente = true; // varias llamadas seguidas = una sola reconexión
  queueMicrotask(() => {
    conexionPendiente = false;
    flujo?.close();
    const desde = [...cursor].filter(([k]) => sesiones.has(k)).map(([k, v]) => `${k}:${v}`).join(',');
    const es = flujo = new EventSource(`/api/eventos?sesiones=${[...sesiones.keys()].join(',')}&desde=${desde}`);
    es.onopen = () => { $('conn').classList.add('on'); $('conn-t').textContent = 'en vivo'; };
    es.onmessage = m => {
      window.__carga?.listo('evento');
      for (const p of m.lastEventId ? m.lastEventId.split(',') : []) { const i = p.indexOf(':'); cursor.set(p.slice(0, i), p.slice(i + 1)); }
      try { const e = JSON.parse(m.data), o = sesiones.get(e.sesion); if (o) procesar(o, e); } catch (err) { console.error('evento inválido', err); }
    };
    es.onerror = () => { $('conn').classList.remove('on'); $('conn-t').textContent = 'reconectando'; };
  });
}
/* ---------- sesiones y pestañas ---------- */
function actualizarTab(o) {
  const t = document.querySelector(`.tab[data-id="${o.id}"]`); if (!t) return;
  t.querySelector('.dot').classList.toggle('on', ocupada(o));
}
const tabsVistas = new Set(); // solo las pestañas recién abiertas crecen
function renderTabs() {
  const cont = $('tabs');
  for (const t of cont.querySelectorAll('.tab')) t.remove();
  // El indicador persiste entre repintados: así se desliza de la pestaña anterior a la nueva.
  let ind = cont.querySelector('.tab-ind');
  if (!ind) cont.append(ind = h('i', {class: 'tab-ind', 'aria-hidden': 'true'}));
  const yaHabia = tabsVistas.size > 0;
  for (const o of sesiones.values()) {
    const sel = o === activa;
    const t = h('div', {class: 'tab', role: 'tab', 'data-id': o.id, 'aria-selected': String(sel), tabindex: sel ? '0' : '-1', title: o.carpeta},
      h('span', {class: 'dot'}), h('span', {class: 'nom', text: o.nombre}),
      h('button', {class: 'x', type: 'button', 'aria-label': `Cerrar ${o.nombre}`, text: '×', onclick: ev => { ev.stopPropagation(); cerrarSesion(o); }}));
    if (sel) t.querySelector('.x').before(h('button', {class: 'x nueva-conv', type: 'button', 'aria-label': 'Nueva conversación en esta pestaña', title: 'Nueva conversación', text: '✎', onclick: ev => { ev.stopPropagation(); nuevaConversacion(o); }, ondblclick: ev => ev.stopPropagation()}));
    if (o.veOrq) t.querySelector('.nom').after(h('button', {class: 'chip-aviso', type: 'button', title: 'La carpeta de esta pestaña contiene a Lince: clic para elegir una subcarpeta', text: 'contiene Lince', onclick: ev => { ev.stopPropagation(); avisoCarpetaLince(o, true); }}));
    if (o.veOrq && cfg.agentes.some(a => a.activo && puedeVerLince(a))) {
      t.querySelector('.nom').after(h('span', {class: 'chip-aviso', title: 'Hay agentes sin restricción de rutas que pueden ver la carpeta de Lince', text: 've Lince'}));
    }
    t.addEventListener('click', () => activar(o.id));
    t.addEventListener('dblclick', () => renombrar(o, t));
    t.addEventListener('keydown', ev => { if (ev.key === 'Enter' || ev.key === ' ') { ev.preventDefault(); activar(o.id); } if (ev.key === 'F2') renombrar(o, t); });
    if (yaHabia && !tabsVistas.has(o.id)) t.classList.add('nace');
    tabsVistas.add(o.id);
    cont.insertBefore(t, ind); actualizarTab(o);
  }
  const act = cont.querySelector('.tab[aria-selected=true]');
  if (act) moverInd(ind, act);
}
/** Indicador «líquido»: al cambiar de pestaña se estira hasta cubrir la vieja y la nueva, y luego se recoge sobre la nueva.
    Solo si cambió la pestaña elegida (renombrar o abrir otra también repinta las lengüetas). */
let indPrev = null;
function moverInd(ind, act) {
  const l = act.offsetLeft, w = act.offsetWidth, p = indPrev, pon = (x, ancho) => `translateX(${x}px) scaleX(${ancho / 100})`;
  indPrev = {id: act.dataset.id, l, w};
  ind.style.transform = pon(l, w);
  if (reducir || !p || p.id === act.dataset.id) return;
  const a = Math.min(p.l, l), b = Math.max(p.l + p.w, l + w);
  ind.classList.add('liquida'); // sin la transición CSS debajo: pelearía con la animación
  M.efectos.lengueta++;
  const fin = () => ind.classList.remove('liquida');
  ind.animate([{transform: pon(p.l, p.w)}, {transform: pon(a, b - a), offset: .45}, {transform: pon(l, w)}],
    {duration: 360, easing: 'cubic-bezier(.4,0,.2,1)'}).finished.then(fin, fin);
}
function renombrar(o, tab) {
  const nom = tab.querySelector('.nom'), inp = h('input', {type: 'text', value: o.nombre, 'aria-label': 'Nombre de la sesión', maxlength: '60'});
  nom.replaceWith(inp); inp.focus(); inp.select();
  let hecho = false;
  const fin = async guardar => {
    if (hecho) return; hecho = true;
    const v = inp.value.trim();
    if (guardar && v && v !== o.nombre) {
      const r = await fetch(`/api/sesiones/${o.id}`, {method: 'PATCH', headers: {'content-type': 'application/json'}, body: JSON.stringify({nombre: v})});
      if (r.ok) o.nombre = v;
    }
    renderTabs();
  };
  inp.addEventListener('keydown', ev => { if (ev.key === 'Enter') fin(true); else if (ev.key === 'Escape') { ev.stopPropagation(); fin(false); } });
  inp.addEventListener('blur', () => fin(true));
  inp.addEventListener('click', ev => ev.stopPropagation());
}
function añadirSesion(v) {
  let o = sesiones.get(v.id);
  if (!o) { o = {id: v.id, nombre: v.nombre, carpeta: v.carpeta, veOrq: !!v.ve_orq, conversacion: v.conversacion, directorModelo: v.director_modelo ?? null, S: nuevoEstado()}; cursor.delete(o.id); sesiones.set(o.id, o); conectar(); }
  else if ('director_modelo' in v) { o.directorModelo = v.director_modelo ?? null; }
  return o;
}
function activar(id) {
  const o = sesiones.get(id); if (!o) return;
  activa = o; S = o.S; ls.set('lince.activa', id);
  HUB.motor.reiniciar(S.est, o.carpeta?.split(/[\\/]/).pop());
  if (M.ok) M.cambiarSesion(); // antes de repintar: los nodos que se pintan son los del sistema de esta pestaña
  renderTabs(); reconstruir();
  if (moduloVisible('agentes')) AG.pintar(); // la lista de directores marca la pestaña visible
  if (M.ok && M.sector === 'archivos' && CONST?.estado.alcance === 'pestana') CONST.cargar();
  if (M.ok && M.sector === 'memoria') MEMO.cargar();
}
/** Pinta toda la UI desde el estado de la sesión visible. */
function reconstruir() {
  if (!activa) return;
  msgs.replaceChildren(); for (const e of S.chat) addChat(e, false);
  if (!S.cargado) msgs.append(esqueleto('esq-chat', 3));
  pintarAnteriores(); cargarTitulo(); pintarParcial(); pintarCola(); pintarModoGratis();
  leyendoArriba = false; msgs.scrollTop = msgs.scrollHeight;
  S.sel = null; S.filtro = null; S.doc = null; if (inspVisible) ocultarInsp();
  if (M.ok) { M.limpiarPulsos(); M.enfocar(null); }
  for (const a of cfg.agentes) if (!S.est.has(a.id)) S.est.set(a.id, 'inactivo');
  repintarNodos(); actualizarCuotas(); pintarChipDir(); pintarMem(); pintarBit(); mcpUi.data && renderMcp();
  renderPreview(); cargarFrame(); cargarVisor();
  document.title = `${activa.nombre} · ${location.port === '7880' ? 'Lince del servidor' : 'Lince'}`;
  cargarMemoria();
  pintarGasto(); cargarGasto();
  alMostrarTodos();
}
async function cerrarSesion(o, forzar = false) {
  if (!forzar && ocupada(o)) {
    const ok = await confirmar('Cerrar sesión', `«${o.nombre}» tiene una tarea en curso. Cerrar la pestaña la cancela.`, 'Cerrar y cancelar');
    if (!ok) return;
  }
  await fetch(`/api/sesiones/${o.id}`, {method: 'DELETE'});
  const pest = document.querySelector(`.tab[data-id="${o.id}"]`);
  if (pest && !reducir) { pest.classList.add('muere'); await new Promise(r => setTimeout(r, 180)); }
  sesiones.delete(o.id); cursor.delete(o.id); conectar();
  if (!sesiones.size) { // siempre queda al menos una pestaña: se reabre la carpeta por defecto
    const r = await fetch('/api/sesiones', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({carpeta: cfg.carpetaDefecto})});
    if (r.ok) { const n = añadirSesion(await r.json()); activar(n.id); }
    return;
  }
  if (activa === o) activar([...sesiones.keys()].at(-1)); else { renderTabs(); if (M.ok) M.cambiarSesion(); if (moduloVisible('agentes')) AG.pintar(); }
}
/** La carpeta de la pestaña contiene a Lince: los agentes verían su código y la guarda revertiría lo que cambien otros programas. */
const carpetasAceptadas = () => new Set(ls.get('lince.carpetas-con-lince') ?? []);
async function avisoCarpetaLince(o, forzar = false) {
  if (!o?.veOrq || (!forzar && (ls.get('lince.sin-aviso-carpeta', false) || carpetasAceptadas().has(o.carpeta)))) return; // la clave sin-aviso-carpeta es para las pruebas y demos
  let hijas = [];
  try {
    const d = await (await fetch('/api/fs/listar?ruta=' + encodeURIComponent(o.carpeta))).json();
    const orq = (cfg.orquestador ?? '').toLowerCase().replace(/\//g, '\\');
    hijas = d.carpetas.filter(c => !orq || !(orq + '\\').startsWith(c.ruta.toLowerCase().replace(/\//g, '\\') + '\\'));
  } catch { /* sin lista: queda «Seguir igual» */ }
  abrirModal('Esta carpeta contiene a Lince', (caja, cerrar) => {
    const lista = h('ul', {class: 'carpetas'}, ...hijas.slice(0, 40).map(c => h('li', {}, h('button', {type: 'button', title: c.ruta, text: '▸ ' + c.nombre, onclick: async () => {
      try { await crearSesion(c.ruta); cerrar(); } catch (e) { avisoFlotante(String(e.message ?? e), true); }
    }}))));
    if (!hijas.length) lista.append(h('li', {}, h('span', {class: 'vacio', text: 'No hay subcarpetas que elegir.'})));
    caja.append(
      h('div', {class: 'cuerpo'},
        h('p', {text: `«${o.nombre}» (${o.carpeta}) contiene la carpeta de Lince. Ahí los agentes pueden ver su código y, cuando otro programa cambia archivos mientras trabajan, Lince los revierte junto con lo del agente (queda una copia).`}),
        h('p', {text: 'Mejor trabaja en una subcarpeta:'}), lista),
      h('footer', {}, h('button', {class: 'btn', type: 'button', text: 'Seguir igual', onclick: () => { ls.set('lince.carpetas-con-lince', [...carpetasAceptadas(), o.carpeta]); cerrar(); }}),
        h('button', {class: 'btn', type: 'button', text: 'Cancelar', onclick: cerrar})));
  });
}async function crearSesion(carpeta) {
  const r = await fetch('/api/sesiones', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({carpeta})});
  if (!r.ok) throw new Error(await r.text());
  const o = añadirSesion(await r.json());
  activar(o.id);
  if (M.ok) M.nacerSesion(o.id); // nace su sistema: el director se enciende y su equipo sale del núcleo
  avisoCarpetaLince(o);
  return o;
}

/* ---------- modales ---------- */
const raiz = $('modal-root');
let cerrarModalFn = null;
function abrirModal(titulo, construir) {
  cerrarModal();
  const previo = document.activeElement;
  const caja = h('div', {class: 'modal', role: 'dialog', 'aria-modal': 'true', 'aria-label': titulo});
  const velo = h('div', {class: 'velo'}, caja);
  velo.addEventListener('mousedown', e => { if (e.target === velo) cerrarModal(); });
  const cerrar = () => {
    cerrarModalFn = null; previo?.focus?.();
    if (reducir) velo.remove(); else { velo.classList.add('sale'); setTimeout(() => velo.remove(), 180); }
  };
  cerrarModalFn = cerrar;
  caja.append(h('header', {}, h('h1', {text: titulo}), h('button', {class: 'x', type: 'button', 'aria-label': 'Cerrar', text: '×', onclick: cerrar})));
  construir(caja, cerrar);
  raiz.append(velo);
  (caja.querySelector('input,button.btn.pri,button') ?? caja).focus?.();
}
function cerrarModal() { cerrarModalFn?.(); }
function confirmar(titulo, texto, etiqueta) {
  return new Promise(res => {
    abrirModal(titulo, (caja, cerrar) => {
      caja.append(h('div', {class: 'cuerpo'}, h('p', {text: texto})),
        h('footer', {}, h('button', {class: 'btn', type: 'button', text: 'Cancelar', onclick: () => { cerrar(); res(false); }}),
          h('button', {class: 'btn pri', type: 'button', text: etiqueta, onclick: () => { cerrar(); res(true); }})));
    });
  });
}
/** Sin elegir: nueva sesión. Con elegir(ruta): solo el explorador, para escoger una carpeta (p. ej. la raíz del cerebro). */
function modalNueva({elegir, titulo = 'Elegir carpeta'} = {}) {
  abrirModal(elegir ? titulo : 'Nueva sesión', (caja, cerrar) => {
    const tabs = h('div', {class: 'm-tabs', role: 'tablist'});
    const bAbrir = h('button', {role: 'tab', type: 'button', 'aria-selected': 'true', text: 'Abrir carpeta existente'});
    const bNuevo = h('button', {role: 'tab', type: 'button', 'aria-selected': 'false', text: 'Nuevo proyecto'});
    tabs.append(bAbrir, bNuevo); tabs.hidden = !!elegir;
    const panelAbrir = h('div', {class: 'cuerpo'}), panelNuevo = h('div', {class: 'cuerpo'});
    panelNuevo.hidden = true;
    const pie = h('footer');
    caja.append(tabs, panelAbrir, panelNuevo, pie);

    /* --- abrir carpeta --- */
    let actual = '';
    const err = h('div', {class: 'error-m', role: 'alert'});
    const crumb = h('div', {class: 'crumb'}), atajos = h('div', {class: 'atajos'}), lista = h('ul', {class: 'carpetas'});
    const campo = h('input', {type: 'text', 'aria-label': 'Ruta de la carpeta', placeholder: 'Pega o escribe una ruta y pulsa Ir'});
    const ir = h('button', {class: 'btn', type: 'button', text: 'Ir'});
    panelAbrir.append(atajos, crumb, lista, h('div', {class: 'fila'}, campo, ir), err);
    const bAbrirAqui = h('button', {class: 'btn pri', type: 'button', text: elegir ? 'Usar esta carpeta' : 'Abrir esta carpeta'});
    let ultimo = 0; // solo vale la última lista pedida: una respuesta atrasada no pisa la ruta que escribiste
    async function listar(ruta) {
      const yo = ++ultimo;
      err.textContent = '';
      const r = await fetch('/api/fs/listar' + (ruta ? '?ruta=' + encodeURIComponent(ruta) : ''));
      if (yo !== ultimo) return;
      if (!r.ok) { err.textContent = await r.text(); return; }
      const d = await r.json();
      if (yo !== ultimo) return;
      actual = d.ruta; campo.value = d.ruta; bAbrirAqui.disabled = !d.ruta;
      crumb.replaceChildren(h('button', {type: 'button', text: 'Este equipo', onclick: () => listar('')}));
      if (d.ruta) {
        const partes = d.ruta.split(/[\\/]+/).filter(Boolean); let acum = '';
        partes.forEach((p, i) => {
          acum += (i === 0 ? '' : '\\') + p; const dest = i === 0 ? acum + '\\' : acum;
          crumb.append(h('span', {text: '›'}), h('button', {type: 'button', text: p, onclick: () => listar(dest)}));
        });
      }
      if (!d.ruta) {
        atajos.replaceChildren(...[...(d.atajos ?? []), ...(d.recientes ?? []).map(x => ({nombre: '↺ ' + x.nombre, ruta: x.ruta}))]
          .map(a => h('button', {class: 'btn', type: 'button', title: a.ruta, text: a.nombre, onclick: () => listar(a.ruta)})));
      }
      lista.replaceChildren();
      if (d.padre !== null && d.ruta) lista.append(h('li', {}, h('button', {type: 'button', text: '⬑ ..  (subir)', onclick: () => listar(d.padre)})));
      if (!d.carpetas.length) lista.append(h('li', {}, h('span', {class: 'vacio', text: 'Sin subcarpetas.'})));
      for (const c of d.carpetas) lista.append(h('li', {}, h('button', {type: 'button', title: c.ruta, text: '▸ ' + c.nombre,
        onclick: () => listar(c.ruta), ondblclick: () => abrirCarpeta(c.ruta)})));
    }
    async function abrirCarpeta(ruta) {
      if (elegir) { cerrar(); elegir(ruta); return; }
      try { await crearSesion(ruta); cerrar(); } catch (e) { err.textContent = String(e.message ?? e); }
    }
    ir.addEventListener('click', () => listar(campo.value.trim()));
    campo.addEventListener('keydown', ev => { if (ev.key === 'Enter') { ev.preventDefault(); listar(campo.value.trim()); } });
    bAbrirAqui.addEventListener('click', () => { const r = campo.value.trim() || actual; if (r) abrirCarpeta(r); }); // lo escrito vale aunque no hayas pulsado Ir

    /* --- nuevo proyecto --- */
    const errN = h('div', {class: 'error-m', role: 'alert'});
    const nom = h('input', {type: 'text', id: 'np-nombre', placeholder: 'mi-proyecto', maxlength: '100'});
    const padre = h('input', {type: 'text', id: 'np-padre', value: cfg.carpetaDefecto});
    const git = h('input', {type: 'checkbox', id: 'np-git'});
    panelNuevo.append(
      h('div', {}, h('label', {for: 'np-nombre', text: 'Nombre del proyecto'}), nom),
      h('div', {}, h('label', {for: 'np-padre', text: 'Carpeta padre'}), padre),
      h('label', {class: 'chk', for: 'np-git'}, git, 'Inicializar repositorio git (git init)'),
      h('div', {class: 'vacio', text: 'Se crea la carpeta con un README.md vacío.'}), errN);
    const bCrear = h('button', {class: 'btn pri', type: 'button', text: 'Crear y abrir'});
    bCrear.addEventListener('click', async () => {
      errN.textContent = ''; bCrear.disabled = true;
      try {
        const r = await fetch('/api/fs/crear', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({nombre: nom.value, padre: padre.value, git: git.checked})});
        if (!r.ok) { errN.textContent = await r.text(); return; }
        const d = await r.json();
        await crearSesion(d.carpeta); cerrar();
      } catch (e) { errN.textContent = String(e.message ?? e); } finally { bCrear.disabled = false; }
    });
    nom.addEventListener('keydown', ev => { if (ev.key === 'Enter') bCrear.click(); });

    const modo = abrir => {
      bAbrir.setAttribute('aria-selected', String(abrir)); bNuevo.setAttribute('aria-selected', String(!abrir));
      panelAbrir.hidden = !abrir; panelNuevo.hidden = abrir;
      pie.replaceChildren(h('button', {class: 'btn', type: 'button', text: 'Cancelar', onclick: cerrar}), abrir ? bAbrirAqui : bCrear);
      (abrir ? campo : nom).focus();
    };
    bAbrir.addEventListener('click', () => modo(true)); bNuevo.addEventListener('click', () => modo(false));
    modo(true); listar(elegir ? (activa?.carpeta ?? '') : '');
  });
}
$('nueva').addEventListener('click', () => modalNueva());

/* ---------- menú ⋯ ---------- */
function cerrarMenu() { $('menu').hidden = true; $('btn-menu').setAttribute('aria-expanded', 'false'); }
$('btn-menu').addEventListener('click', e => { e.stopPropagation(); const a = $('menu').hidden; $('menu').hidden = !a; $('btn-menu').setAttribute('aria-expanded', String(a)); });
document.addEventListener('click', e => { if (!e.target.closest('.menu-wrap')) cerrarMenu(); });
$('reset-layout').addEventListener('click', () => { restablecerDisposicion(); cerrarMenu(); });
$('btn-solo').addEventListener('click', () => setSolo(!esSolo()));
$('volver3d').addEventListener('click', () => setSolo(false));

/* ---------- entrada y atajos ---------- */
/* con un turno en curso: «Enviar» encola y «Guiar» orienta al director; la cola va en chips sobre el campo */
function pintarCola() {
  const ocupado = !!activa && ocupada(activa);
  $('guiar').hidden = !ocupado;
  $('cancelar').hidden = !ocupado; // solo con un turno en curso; la cola y la pausa tienen sus propios botones
  $('enviar').textContent = ocupado ? 'Encolar' : 'Enviar';
  const ul = $('cola'), cola = S.cola;
  ul.hidden = !cola.length;
  if (ul.querySelector('input')) return; // se está editando
  ul.replaceChildren(...cola.map(c => {
    const texto = h('span', {class: 'cola-txt', title: c.texto, text: c.texto});
    const editar = () => editarEnSitio(texto, c.texto, async t => { await oAviso(await pedir(url(`/cola/${c.id}`), 'PUT', {texto: t})); });
    return h('li', {class: 'chip cola-chip'}, h('b', {text: 'En cola'}), texto,
      h('button', {type: 'button', class: 'x', 'aria-label': 'Editar el mensaje en cola', title: 'Editar', text: '✎', onclick: editar}),
      h('button', {type: 'button', class: 'x', 'aria-label': 'Quitar de la cola', title: 'Quitar', text: '×', onclick: async () => { await oAviso(await pedir(url(`/cola/${c.id}`), 'DELETE')); }}));
  }));
  if (cola.length && !ocupado) ul.append(h('li', {}, h('button', {type: 'button', class: 'btn peq', text: 'Enviar la cola', onclick: async () => { await oAviso(await pedir(url('/cola'), 'POST')); }})));
}
/* «Borrador gratis, revisión pro»: por pestaña. Sin un modelo gratis que edite, el botón ni aparece. */
async function pintarModoGratis() {
  const o = activa, b = $('modo-gratis'); if (!o) return;
  const d = await fetch(url('/borrador')).then(r => r.ok ? r.json() : null).catch(() => null);
  if (activa !== o) return;
  b.hidden = $('btn-duelo').hidden = !d?.modelo; if (b.hidden) return;
  b.setAttribute('aria-pressed', String(d.activo));
  const ahorro = d.ordenes ? ` Lleva ${d.ordenes} orden(es): ${Math.round(d.gratis_tokens / 1000)} k tokens hechos gratis${d.ahorro_usd ? `, ≈ US$ ${d.ahorro_usd.toFixed(2)} de ahorro (estimado)` : ''}.` : '';
  b.title = `${d.activo ? 'Encendido' : 'Apagado'}: el primer borrador lo hace ${d.modelo} (gratis) y tu equipo solo lo revisa y corrige.${ahorro}`;
}
$('modo-gratis').addEventListener('click', async () => {
  await oAviso(await pedir(url('/borrador'), 'PUT', {activo: $('modo-gratis').getAttribute('aria-pressed') !== 'true'}));
  pintarModoGratis();
});
const duelo = crearDuelo({pedir, url, h, avisar: avisoFlotante});
$('btn-duelo').addEventListener('click', () => activa && duelo.abrir($('txt').value.trim()));
async function enviar(guiar = false) {
  const t = $('txt'), texto = t.value.trim();
  if (!texto || !activa) return;
  t.value = '';
  verBorrador(false);
  if (M.ok) M.principal?.oir?.(); // el director recibe el mensaje: onda (v30)
  const rutas = [...S.rutas].filter(r => texto.includes(r));
  S.rutas.clear();
  const r = await fetch(url('/mensaje'), {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({texto, rutas, modo: guiar ? 'guiar' : 'encolar'})});
  if (!r.ok) { t.value = texto; avisoFlotante(`No se pudo enviar (${r.status}).`, true); }
}
$('form').addEventListener('submit', e => { e.preventDefault(); enviar(); });
$('guiar').addEventListener('click', () => enviar(true));
// Antes que el Enter de enviar: con la lista de notas abierta, Enter elige la nota.
notasEnChat({campo: $('txt'), h, buscar: q => fetch('/api/constelacion/notas?q=' + encodeURIComponent(q)).then(r => r.json())});
$('txt').addEventListener('input', () => { if (M.ok) M.tecla = M.t; }); // el director late con cada tecla (v30)
$('txt').addEventListener('keydown', e => {
  if (e.key !== 'Enter') return;
  const guiar = e.shiftKey && (e.ctrlKey || e.metaKey);
  if (!e.shiftKey || guiar) { e.preventDefault(); e.stopPropagation(); enviar(guiar); }
});
$('cancelar').addEventListener('click', () => activa && fetch(url('/cancelar'), {method: 'POST'}));

const NOMBRE_TECLA = {' ': 'Space', Enter: 'Enter', Escape: 'Esc', Tab: 'Tab', ArrowUp: 'Up', ArrowDown: 'Down', ArrowLeft: 'Left', ArrowRight: 'Right', Backspace: 'Backspace', Delete: 'Delete', Insert: 'Insert'};
/** Combinación canónica (misma forma que el servidor): Ctrl+Alt+Shift+Win+Tecla. */
function comboDe(e) {
  const k = e.key, nombre = NOMBRE_TECLA[k] ?? (k.length === 1 ? k.toUpperCase() : /^F([1-9]|1[0-2])$/.test(k) ? k : k);
  return [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win', nombre].filter(Boolean).join('+');
}
/** Captura la próxima combinación (Esc sin modificadores cancela). */
function capturarAtajo() {
  return new Promise(res => {
    const f = e => {
      e.preventDefault(); e.stopImmediatePropagation();
      if (['Control', 'Alt', 'Shift', 'Meta', 'AltGraph'].includes(e.key)) return;
      document.removeEventListener('keydown', f, true);
      res(e.key === 'Escape' && !e.ctrlKey && !e.altKey && !e.shiftKey ? null : comboDe(e));
    };
    document.addEventListener('keydown', f, true);
  });
}
addEventListener('keydown', e => {
  if (e.key === 'Escape') {
    if (cerrarModalFn) { cerrarModal(); e.preventDefault(); }
    else if (esSolo()) { setSolo(false); e.preventDefault(); }
    else if (!$('menu').hidden) cerrarMenu();
    else if (S.pvModo) { S.pvModo = false; aPicker({cmd: 'modo', on: false}); renderPreview(); }
    else if (M.lanzamiento) { M.lanzamiento.terminar(true); e.preventDefault(); } // Esc salta la animación
    else if (M.ok && constelaciones().some(c => c.soltar())) e.preventDefault(); // primero suelta la estrella enfocada
    else if (S.sel || S.doc) cerrarInspector();
    else if (M.ok && M.sector !== 'orbes') { M.irASector('orbes'); e.preventDefault(); } // sin nada abierto, Esc baja a las órbitas
    else if (M.ok && M.vista.tipo !== 'principal') { M.verSistema('principal'); e.preventDefault(); } // y desde un hijo, vuelve al principal
    return;
  }
  if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) return;
  if (e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'f' && M.ok && M.sector !== 'orbes') { e.preventDefault(); constelacionDe(M.sector)?.enfocarBusqueda(); return; }
  const combo = comboDe(e), accion = Object.keys(ATAJOS).find(k => ATAJOS[k] === combo);
  // También escribiendo en un campo: con Alt (sin Ctrl, que sería AltGr) no se teclea nada. Un atajo tuyo igual gana.
  if (!accion && e.altKey && !e.ctrlKey && !e.shiftKey && !e.metaKey && /^Digit[1-6]$/.test(e.code) && !cerrarModalFn) {
    e.preventDefault();
    const [sector, pestana] = SECTOR_TECLA[Number(e.code.slice(-1)) - 1];
    if (pestana) mostrarModulo(pestana, {usuario: true}); else if (M.ok) { M.irASector(sector); M.verSistema('principal'); }
    return;
  }
  if (accion === 'izq') { e.preventDefault(); alternarDock('izq'); }
  else if (accion === 'der') { e.preventDefault(); alternarDock('der'); }
  else if (accion === 'abajo') { e.preventDefault(); alternarDock('abajo'); }
  else if (accion === 'solo3d') { e.preventDefault(); setSolo(!esSolo()); }
  else if (accion === 'cine') { e.preventDefault(); alternarCine(); }
  else if (accion === 'nueva') { e.preventDefault(); modalNueva(); }
  else if (accion === 'cerrar') { e.preventDefault(); if (activa) cerrarSesion(activa); }
  else if (accion === 'enviar') { if (document.activeElement === $('txt')) { e.preventDefault(); enviar(); } }
  else if (e.ctrlKey && /^[1-9]$/.test(e.key)) { const o = [...sesiones.values()][Number(e.key) - 1]; if (o) { e.preventDefault(); activar(o.id); } }
  else if (PREFS && RSVP.estado !== 'ok' && combo === PREFS.rsvp.atajo) { e.preventDefault(); rsvpDesdeUI(); }
});
/* =====================================================================
   VISTA PREVIA: dev server por sesión + iframe vía proxy en puerto propio + picker
   ===================================================================== */
const DEV_AG = {id: 'dev', nombre: 'Dev server', modelo: 'proceso', rol: 'servidor de desarrollo de la vista previa', color: '#4CC9B0'};
const agenteDe = id => cfg.porId.get(id) ?? (id === 'dev' ? DEV_AG : undefined);
const pvFrame = () => $('pv-frame');
const devOrigen = () => { try { return S.dev?.proxy ? new URL(S.dev.proxy).origin : null; } catch (e) { return null; } };
const devActivo = () => !!S.dev && !!S.dev.proxy && S.dev.estado !== 'detenido';
const devListo = () => S.dev?.estado === 'listo' && !!devOrigen();
/** Comandos al picker: solo al origen exacto del proxy de esta sesión. */
function aPicker(m) { const o = devOrigen(), w = pvFrame().contentWindow; if (o && w) w.postMessage({lince: 1, ...m}, o); }
const PV_PILL = {arrancando: 'pensando', listo: 'listo', caido: 'fallo', detenido: 'inactivo'};

/* ---- visor por tipo (v14): imagen, PDF, HTML, video, audio, Markdown y texto; el HTML y el PDF salen del origen aislado ---- */
const vistaArch = () => S.vista && S.vista.tipo !== 'dev' ? S.vista : null;
const DISPOSITIVOS = {escritorio: null, tablet: [820, 1180], celular: [390, 844]};
let pvDisp = DISPOSITIVOS[ls.get('lince.pv-disp')] !== undefined ? ls.get('lince.pv-disp') : 'escritorio', pvRot = false;
/** Tablet y celular: un marco de tamaño fijo (en px CSS, el que verá la página) escalado para que quepa en el panel. */
function ajustarDisp() {
  const m = $('pv-marco'), c = $('pv-caja'), d = DISPOSITIVOS[pvDisp];
  m.dataset.d = c.dataset.d = pvDisp;
  if (!d || !m.clientWidth) return;
  const [w, hh] = pvRot ? [d[1], d[0]] : d, s = Math.min(1, (m.clientWidth - 20) / (w + 24), (m.clientHeight - 20) / (hh + 24));
  c.style.setProperty('--w', w + 'px'); c.style.setProperty('--h', hh + 'px'); c.style.setProperty('--s', String(Math.max(.15, s)));
}
new ResizeObserver(ajustarDisp).observe($('pv-marco'));
function fijarDisp(d, rotar) {
  if (DISPOSITIVOS[d] === undefined) d = 'escritorio';
  pvDisp = d; pvRot = rotar ?? pvRot; ls.set('lince.pv-disp', d); ajustarDisp(); $('pv-disp').value = d;
}
/** Pone el archivo en el visor. `forzar`: volver a cargarlo aunque sea el mismo (recarga). */
async function cargarVisor(forzar = false) {
  const f = pvFrame(), otro = $('pv-otro'), v = vistaArch();
  if (!v) { // sin archivo: el visor se vacía y el iframe vuelve a ser del dev server
    if (f.dataset.arch) { delete f.dataset.arch; f.removeAttribute('src'); delete f.dataset.origen; cargarFrame(true); }
    f.hidden = false; otro.hidden = true; otro.replaceChildren(); delete otro.dataset.url;
    return;
  }
  if (!forzar && f.dataset.arch === v.url && !f.hidden) return;
  if (!forzar && otro.dataset.url === v.url && !otro.hidden) return;
  const o = activa, usaIframe = v.tipo === 'html';
  f.hidden = !usaIframe; otro.hidden = usaIframe; delete otro.dataset.url;
  if (usaIframe) { otro.replaceChildren(); delete f.dataset.origen; f.dataset.arch = v.url; f.src = v.url; return; }
  delete f.dataset.arch; f.removeAttribute('src');
  otro.dataset.url = v.url;
  const texto = async () => { const r = await fetch(url('/archivo?ruta=' + encodeURIComponent(v.ruta))); return leerTexto(r); };
  let nodo;
  if (v.tipo === 'imagen') {
    const img = h('img', {src: v.url, alt: v.nombre, title: 'Clic: ajustar / tamaño real'});
    nodo = h('div', {class: 'pv-img', onclick: ev => ev.currentTarget.classList.toggle('real')}, img);
  } else if (v.tipo === 'video') nodo = h('div', {class: 'pv-medio'}, h('video', {src: v.url, controls: '', preload: 'metadata'}));
  else if (v.tipo === 'audio') nodo = h('div', {class: 'pv-medio'}, h('audio', {src: v.url, controls: '', preload: 'metadata'}));
  else if (v.tipo === 'pdf') nodo = h('iframe', {class: 'pv-pdf', src: v.url, title: v.nombre}); // sin sandbox: el visor de PDF de Chromium no corre dentro de uno
  else if (v.tipo === 'md' || v.tipo === 'texto') {
    nodo = h('div', {class: v.tipo === 'md' ? 'pv-md' : ''}, 'Cargando…');
    otro.replaceChildren(nodo);
    const t = await texto().catch(() => 'No se pudo abrir.');
    if (activa !== o || otro.dataset.url !== v.url) return; // mientras tanto se cambió de pestaña o de archivo
    nodo = v.tipo === 'md' ? h('div', {class: 'pv-md'}, md(t)) : h('pre', {class: 'pv-txt', text: t});
  } else nodo = h('p', {class: 'pv-aviso', text: `No hay visor para «${v.nombre}». Usa «Pestaña completa» o ábrelo en el inspector.`});
  otro.replaceChildren(nodo);
}
/** Abre `ruta` (relativa a la carpeta o absoluta) en la vista previa de esta pestaña. */
async function abrirVista(ruta, disp) {
  if (!activa) return false;
  let r;
  try { r = await fetch(url('/vista?ruta=' + encodeURIComponent(ruta))); } catch { avisoFlotante('No se pudo contactar con Lince.', true); return false; }
  if (!r.ok) { avisoFlotante((await r.text()) || `No se pudo abrir (${r.status})`, true); return false; }
  S.vista = await r.json();
  if (disp) fijarDisp(disp);
  mostrarModulo('prev'); renderPreview(); cargarVisor(true);
  return true;
}
/** Evento `vista`: lo pidió el director (o otra ventana). */
function vistaPedida(e) {
  if (e.dispositivo) { pvDisp = DISPOSITIVOS[e.dispositivo] !== undefined ? e.dispositivo : 'escritorio'; pvRot = false; ls.set('lince.pv-disp', pvDisp); }
  if (e.tipo === 'dev') {
    S.vista = null;
    if (!devActivo()) S.pvMsg = 'El director pidió ver la app: inicia la vista previa (con su comando y URL).';
  } else S.vista = {ruta: e.ruta, tipo: e.tipo, url: e.url, nombre: e.nombre};
  if (!esActiva()) return; // se verá al volver a esa pestaña
  mostrarModulo('prev'); renderPreview(); cargarVisor(true); if (e.tipo === 'dev') cargarDev();
}
let tmVista = 0;
/** Un archivo cambió: si es el que se ve (o algo de la carpeta del HTML que se ve), se recarga. */
function recargarVista(rel) {
  const v = vistaArch(); if (!v || !moduloVisible('prev')) return;
  const a = v.ruta.toLowerCase(), b = String(rel).toLowerCase(), carpeta = a.includes('/') ? a.slice(0, a.lastIndexOf('/') + 1) : '';
  if (b !== a && !(v.tipo === 'html' && b.startsWith(carpeta))) return;
  programarRecarga();
}
const programarRecarga = () => { clearTimeout(tmVista); tmVista = setTimeout(() => cargarVisor(true), 350); };
$('pv-disp').addEventListener('change', () => fijarDisp($('pv-disp').value));
$('pv-rot').addEventListener('click', () => { pvRot = !pvRot; ajustarDisp(); });
$('pv-cerrar').addEventListener('click', () => { S.vista = null; renderPreview(); cargarVisor(); });
$('pv-abrir-arch').addEventListener('click', () => { const r = $('pv-arch').value.trim(); if (r) abrirVista(r); });
$('pv-arch').addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); $('pv-abrir-arch').click(); } });

async function cargarDev() {
  if (!activa || S.devDet !== undefined) return;
  S.devDet = false;
  const o = activa;
  try {
    const r = await (await fetch(`/api/sesiones/${o.id}/dev`)).json();
    if (activa !== o) { o.S.devDet = undefined; return; }
    S.devDet = r.deteccion ?? null;
    if (!S.devForm) S.devForm = {cmd: (r.deteccion?.comando ?? []).join(' '), url: r.deteccion?.url ?? ''};
  } catch (e) { S.devDet = null; }
  renderPreview();
}
function cargarFrame(forzar = false) {
  const f = pvFrame(), o = devOrigen();
  if (vistaArch()) return; // hay un archivo en el visor: el iframe es suyo
  if (!o || !devActivo()) { if (f.dataset.origen) { f.removeAttribute('src'); delete f.dataset.origen; } return; }
  // Solo se carga cuando el dev server ya responde (mientras arranca, el proxy serviría su página de espera).
  if (S.dev.estado !== 'listo' && !f.dataset.origen) return;
  if (forzar || f.dataset.origen !== o) { f.dataset.origen = o; f.src = o + (S.devPath || S.dev.inicio || '/'); }
}
function renderPreview() {
  const arch = vistaArch(), activo = devActivo() || !!arch, est = S.dev?.estado ?? 'detenido';
  $('pv-setup').hidden = activo; $('pv-barra').hidden = !activo; $('pv-estado').hidden = !!arch || !activo; $('pv-marco').hidden = !activo;
  for (const id of ['pv-back', 'pv-fwd', 'pv-sel']) $(id).hidden = !!arch; // el picker y la navegación son del dev server
  $('pv-cerrar').hidden = !arch; $('pv-ext').disabled = !arch && !S.dev?.url;
  $('pv-disp').value = pvDisp; ajustarDisp();
  const pill = $('pv-pill'); pill.textContent = est; pill.dataset.e = PV_PILL[est] ?? 'inactivo'; pill.title = S.dev?.motivo || '';
  $('pv-motivo').textContent = S.dev?.motivo ? recortar(S.dev.motivo, 90) : S.pvMsg;
  if (!activo) {
    const f = S.devForm ?? {cmd: '', url: ''};
    if ($('pv-cmd') !== document.activeElement) $('pv-cmd').value = f.cmd;
    if ($('pv-durl') !== document.activeElement) $('pv-durl').value = f.url;
    $('pv-nota').textContent = S.pvMsg || (S.devDet ? `Detectado: ${S.devDet.fuente}.` : S.devDet === false ? 'Detectando…'
      : 'No se pudo detectar. Escribe la URL (y el comando; déjalo vacío si el servidor ya está corriendo).');
  } else if ($('pv-url') !== document.activeElement) $('pv-url').value = arch ? arch.ruta : S.devPath || S.dev?.inicio || '/';
  const sel = $('pv-sel'); sel.setAttribute('aria-pressed', String(S.pvModo)); sel.disabled = !devListo();
  renderSel();
}
function renderSel() {
  const n = S.sels.length; $('pv-panel').hidden = !devActivo() || !!vistaArch() || (!n && !S.pvEstadoSel);
  const lista = $('pv-lista'); lista.replaceChildren();
  S.sels.forEach((x, i) => lista.append(h('li', {title: x.selector}, h('b', {text: (S.sels.length > 1 ? `${i + 1}. ` : '') + x.tag}), h('span', {text: ' ' + x.selector}))));
  const est = $('pv-selest'); est.textContent = S.pvEstadoSel; est.dataset.e = S.pvEstadoSel.startsWith('✗') ? 'no' : S.pvEstadoSel.startsWith('✓') ? 'ok' : '';
  $('pv-enviar').disabled = !n;
}
const limpioItem = i => ({selector: String(i.selector ?? ''), tag: String(i.tag ?? ''), html: String(i.html ?? ''), texto: String(i.texto ?? ''),
  caja: Array.isArray(i.caja) ? i.caja.map(Number).filter(Number.isFinite).slice(0, 4) : [],
  estilos: Object.fromEntries(Object.entries(i.estilos && typeof i.estilos === 'object' ? i.estilos : {}).slice(0, 40).map(([k, v]) => [String(k), String(v)])), pista: String(i.pista ?? '')});
function urlReal() { try { return new URL(S.dev.url).origin + (S.devPath || '/'); } catch (e) { return S.dev?.url ?? ''; } }
function lineaAlDirector() {
  if (reducir || esSolo()) return;
  const a = pvFrame().getBoundingClientRect(), b = (M.nucleo?.label ?? $('nb-' + cfg.director))?.getBoundingClientRect();
  if (!b || !a.width) return;
  const x1 = a.left + a.width / 2, y1 = a.top + a.height / 2, x2 = b.left + b.width / 2, y2 = b.top + b.height / 2;
  const p = s('path', {d: `M${x1} ${y1} Q${(x1 + x2) / 2} ${Math.min(y1, y2) - 90} ${x2} ${y2}`, class: 'syn amb'}, $('sinapsis'));
  setTimeout(() => p.remove(), 1050);
}
async function enviarSeleccion() {
  if (!activa || !S.sels.length) return;
  const body = {url: urlReal(), dispositivo: 'escritorio', instruccion: $('pv-instr').value.trim(), selecciones: S.sels.map(limpioItem)};
  let r;
  try { r = await fetch(url('/seleccion'), {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify(body)}); }
  catch (e) { S.pvMsg = 'No se pudo enviar.'; renderPreview(); return; }
  if (r.status === 409) { S.pvMsg = 'El director está ocupado: espera o cancela la tarea.'; renderPreview(); return; }
  if (!r.ok) { S.pvMsg = 'No se pudo enviar (' + r.status + ').'; renderPreview(); return; }
  S.pvMsg = ''; $('pv-instr').value = ''; S.pvEstadoSel = 'enviado al director…'; renderPreview(); lineaAlDirector();
}
async function devPost(ruta, cuerpo) {
  S.pvMsg = '';
  try {
    const r = await fetch(url('/dev/' + ruta), {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify(cuerpo ?? {})});
    if (r.status === 428) { // comando nuevo o cambiado: se enseña tal cual antes de ejecutarlo
      const d = await r.json();
      const ok = await confirmar('Ejecutar este comando', `Comando:  ${d.comando}\nCarpeta:  ${d.carpeta}${d.scripts ? '\n\nQue a su vez ejecuta:\n' + d.scripts : ''}`, 'Ejecutar');
      if (ok) return devPost(ruta, {...cuerpo, aprobar: d.clave});
      S.pvMsg = 'No se ejecutó: comando sin aprobar.';
    } else if (!r.ok) S.pvMsg = (await r.text()) || 'error ' + r.status;
  } catch (e) { S.pvMsg = 'No se pudo contactar con Lince.'; }
  renderPreview();
}
function iniciarDev() {
  const f = S.devForm = {cmd: $('pv-cmd').value.trim(), url: $('pv-durl').value.trim()};
  S.devUlt = {comando: f.cmd, url: f.url}; devPost('iniciar', S.devUlt);
}
$('pv-iniciar').addEventListener('click', iniciarDev);
for (const id of ['pv-cmd', 'pv-durl']) $(id).addEventListener('input', () => { S.devForm = {cmd: $('pv-cmd').value, url: $('pv-durl').value}; });
for (const id of ['pv-cmd', 'pv-durl']) $(id).addEventListener('keydown', e => { if (e.key === 'Enter') { e.preventDefault(); iniciarDev(); } });
$('pv-reiniciar').addEventListener('click', () => devPost('reiniciar', S.devUlt ?? (S.devForm ? {comando: S.devForm.cmd, url: S.devForm.url} : {})));
$('pv-detener').addEventListener('click', () => devPost('detener'));
$('pv-log').addEventListener('click', () => abrirInspector('dev'));
$('pv-back').addEventListener('click', () => aPicker({cmd: 'nav', dir: 'back'}));
$('pv-fwd').addEventListener('click', () => aPicker({cmd: 'nav', dir: 'fwd'}));
$('pv-reload').addEventListener('click', () => { if (vistaArch()) { cargarVisor(true); return; } if (devListo()) aPicker({cmd: 'nav', dir: 'reload'}); cargarFrame(true); });
$('pv-sel').addEventListener('click', () => { S.pvModo = !S.pvModo; aPicker({cmd: 'modo', on: S.pvModo}); renderPreview(); });
$('pv-ext').addEventListener('click', () => { const u = vistaArch()?.url ?? S.dev?.url; if (u) window.open(u, '_blank', 'noopener'); }); // «Pestaña completa»: el archivo desde su origen aislado, o el dev server
$('pv-url').addEventListener('keydown', e => {
  if (e.key !== 'Enter') return;
  if (vistaArch()) { abrirVista($('pv-url').value.trim()); return; } // con un archivo, la barra es su ruta
  let v = $('pv-url').value.trim();
  try { if (/^https?:/i.test(v)) { const u = new URL(v); if (u.origin === new URL(S.dev.url).origin) v = u.pathname + u.search + u.hash; else { S.pvMsg = 'Solo rutas de la app (la URL externa no se abre aquí).'; renderPreview(); return; } } } catch (err) { /* se trata como ruta */ }
  if (v[0] !== '/') v = '/' + v;
  aPicker({cmd: 'ir', path: v});
});
$('pv-enviar').addEventListener('click', enviarSeleccion);
$('pv-limpiar').addEventListener('click', () => { aPicker({cmd: 'limpiar'}); S.sels = []; S.pvEstadoSel = ''; renderPreview(); });
$('pv-instr').addEventListener('keydown', e => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); enviarSeleccion(); } });
/** Mensajes del picker: solo del iframe de la sesión visible y del origen exacto de su proxy. */
addEventListener('message', ev => {
  const o = devOrigen(), m = ev.data;
  if (!o || ev.origin !== o || ev.source !== pvFrame().contentWindow || !m || m.lince !== 1) return;
  if (m.tipo === 'listo' || m.tipo === 'url') { S.devPath = String(m.url ?? '/'); if (m.tipo === 'listo') S.pvModo = !!m.modo; renderPreview(); }
  else if (m.tipo === 'modo') { S.pvModo = !!m.on; renderPreview(); }
  else if (m.tipo === 'sel') {
    S.sels = (Array.isArray(m.items) ? m.items : []).filter(i => i && typeof i === 'object').slice(0, 8).map(limpioItem);
    const tras = m.motivo === 'actualizado' || m.motivo === 'restaurado';
    S.pvEstadoSel = tras ? (S.sels.length ? '✓ elemento encontrado tras el cambio' : '') : m.motivo === 'usuario' || m.motivo === 'limpiado' ? '' : S.pvEstadoSel;
    renderPreview();
  } else if (m.tipo === 'perdido') { S.pvEstadoSel = '✗ el elemento ya no existe (3 s tras el cambio)'; renderPreview(); }
});
/* =====================================================================
   PREFERENCIAS, CONFIGURACIÓN, LECTOR RSVP Y MONITOR DEL SISTEMA
   ===================================================================== */
function fijarMovimiento() {
  const m = PREFS?.apariencia.movimiento ?? 'animado';
  reducir = m === 'reducido' || (m === 'sistema' && winReduce);
  document.body.classList.toggle('reducir', reducir);
  if (reducir && M.ok) M.limpiarPulsos(); // lo que ya volaba se apaga: en «Reducido» nada se mueve
}
// La ventana fuerza `prefers-reduced-motion: no-preference`, así que lo de Windows lo lee el servidor (SPI_GETCLIENTAREAANIMATION).
// Se vuelve a leer al recuperar el foco: así un cambio en Windows con Lince abierto se nota.
addEventListener('focus', async () => {
  if (PREFS?.apariencia.movimiento !== 'sistema') return;
  try { const w = (await (await fetch('/api/windows-reduce')).json()).reduce; if (w !== winReduce) { winReduce = w; fijarMovimiento(); } } catch { /* sin dato: se queda como está */ }
});
function aplicarPrefs(p, atajos) { // eslint: M ya existe cuando se llama (arranque)
  PREFS = p; if (atajos) ATAJOS = atajos; // si falta uno, está sin asignar (su combinación la usa otro)
  for (const [id, t] of [['ide-buscar', `Buscar en el proyecto (${ATAJOS.buscar ?? 'sin atajo'}) · Abrir archivo: ${ATAJOS.rapido ?? 'sin atajo'}`], ['ide-term', `Abrir una terminal (${ATAJOS.terminal ?? 'sin atajo'})`]]) { $(id).title = t; $(id).setAttribute('aria-label', t); }
  const a = p.apariencia;
  fijarMovimiento();
  M.vel = a.velocidad_orbitas; M.autoRot = a.auto_rotacion;
  M.aplicarConstelacion?.();
  document.body.classList.toggle('sin-etiquetas', !a.mostrar_etiquetas);
  document.body.classList.toggle('ver-gasto', !!a.mostrar_gasto);
  document.documentElement.dataset.temaEditor = a.tema_editor || 'grafito'; // editor.js lo observa
  document.documentElement.style.setProperty('--ui-zoom', String(a.tamano_fuente / 100));
}
/** Modo automático: con la constelación a la vista y menos de 40 fps (20 con tope de 30) durante 5 s, baja un nivel. */
let segundosLentos = 0, avisadoLento = false;
function vigilarFps(fps) {
  const a = PREFS?.apariencia;
  if (!a?.constelacion_auto || a.constelacion_calidad <= 1) { segundosLentos = 0; return; }
  segundosLentos = fps < (calidadDe(a.constelacion_calidad).fps ? 20 : 40) ? segundosLentos + 1 : 0;
  if (segundosLentos < 5) return;
  segundosLentos = 0; a.constelacion_calidad -= 1;
  M.aplicarConstelacion?.();
  fetch('/api/config/apariencia', {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify(a)}).catch(() => {});
  if (!avisadoLento) { avisadoLento = true; avisoFlotante(`La constelación iba lenta: bajé su calidad a ${a.constelacion_calidad} (Configuración › Apariencia).`); }
}
/** Lo que muestra Configuración en vivo (null si no se está viendo la constelación). */
function medidasConstelacion() {
  if (M.ok && M.sector === 'orbes') return {fps: Math.round(M.fps ?? 0), orbitas: true, reposo: !!M.reposo, resolucion: M.renderer?.getPixelRatio() ?? null}; // (v32) también se mide Órbitas
  const m = M.ok ? constelacionDe(M.sector)?.medidas() : null;
  return m && {fps: Math.round(M.fps ?? 0), ...m};
}
function avisoFlotante(texto, malo = false, accion = null, ms = 7000) {
  const t = $('toast'); t.textContent = texto; t.dataset.e = malo ? 'no' : 'ok'; t.hidden = false; t.classList.remove('sale');
  if (accion) t.append(' ', h('button', {class: 'toast-acc', type: 'button', text: accion.texto, onclick: () => { t.hidden = true; accion.fn(); }}));
  clearTimeout(t.tm); clearTimeout(t.tm2);
  t.tm = setTimeout(() => { t.classList.add('sale'); t.tm2 = setTimeout(() => { t.hidden = true; }, reducir ? 0 : 200); }, ms);
}
function avisoEntrega(e) {
  avisoFlotante(`«${e.nombre}» trajo un informe${e.pendiente ? ' que espera tu aprobación' : ''}.`, false, {texto: 'Abrir', fn: () => AG.disco(e.id)}, 20000);
  AG.cargar();
}
$('btn-config').addEventListener('click', () => abrirConfiguracion());
/** El Estudio de video en su pestaña, junto a la del 3D. `agente`: en cuál de sus agentes se abre. */
async function abrirEstudio(agente = '') {
  const r = await pedir('/api/estudio', 'POST');
  if (await oAviso(r)) EDITOR.abrirWeb((await r.json()).url + (agente && '#' + agente), 'Estudio');
}
$('btn-estudio').addEventListener('click', () => abrirEstudio());
// Lo que hace cada sistema hijo ahora mismo, arriba del chat (el que miras en 3D, abierto).
const ACT = crearActividad($('actividad'), {visto: () => (M.vista?.tipo === 'hijo' ? M.vista.id : null)});
$('chat-3d').addEventListener('click', verConversacionEn3D);
$('chat-nota').addEventListener('click', async () => {
  if (!activa) return;
  const r = await pedir(`/api/sesiones/${activa.id}/nota`, 'POST');
  if (!r.ok) { avisoFlotante(await r.text(), true); return; }
  avisoFlotante(`Guardada en la bóveda: ${(await r.json()).ruta.split(/[\\/]/).slice(-2).join('\\')}`);
});
let cfgAbierta = null;
async function abrirConfiguracion(seccion, qr = false) {
  if (document.querySelector('.cfg')) return;
  try {
    const m = await import('/config.js');
    cfgAbierta = await m.abrirConfig({seccion: typeof seccion === 'string' ? seccion : undefined, qr, h, recortar, confirmar, asistente: abrirAsistente, aplicarPrefs, restablecerDisposicion, sesionActiva: () => activa, capturarAtajo, rsvpDemo, estadoRsvp: () => RSVP.estado, constelacion: medidasConstelacion});
  } catch (e) { avisoFlotante('No se pudo abrir la configuración: ' + e.message, true); }
}

/* ---------- lince.toml cambiado por fuera: no se aplica sin permiso ---------- */
const avisoCfg = h('div', {class: 'aviso-cfg', role: 'alert'});
avisoCfg.hidden = true;
document.body.append(avisoCfg);
async function resolverCfg(aplicar) {
  const r = await fetch('/api/config-externa', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({aplicar})});
  if (!r.ok) { avisoFlotante(await r.text(), true); return; }
  avisoCfg.hidden = true;
  if (aplicar) location.reload(); // agentes, colores y órbitas salen de la configuración
}
avisoCfg.append(h('span', {text: 'lince.toml cambió fuera de Lince'}),
  h('button', {class: 'btn peq pri', type: 'button', text: 'Aplicar', onclick: () => resolverCfg(true)}),
  h('button', {class: 'btn peq', type: 'button', text: 'Ignorar', title: 'Sigue con la configuración actual; el próximo guardado de Lince pisa ese cambio', onclick: () => resolverCfg(false)}));
async function mirarCfg() {
  try { avisoCfg.hidden = !(await (await fetch('/api/config-externa')).json()).cambiada; } catch { /* sin servidor: ya lo dice el indicador de conexión */ }
}
setInterval(() => { if (!document.hidden) mirarCfg(); }, 4000);
mirarCfg();

/* ---------- lector RSVP: estado del atajo global y vista previa de la configuración ---------- */
const RSVP = {estado: 'pendiente', es: null};
function rsvpConectar() {
  const es = new EventSource('/api/rsvp/eventos'); RSVP.es = es;
  es.onmessage = m => {
    let d; try { d = JSON.parse(m.data); } catch (e) { return; }
    if (d.t !== 'rsvp') return;
    const antes = RSVP.estado; RSVP.estado = d.estado;
    if (d.estado === 'atajo_ocupado' && antes !== d.estado) avisoFlotante(`El atajo ${d.atajo} del lector RSVP lo usa otra aplicación. Cámbialo en Configuración › Lector RSVP.`, true);
    if (d.estado === 'atajo_invalido' && antes !== d.estado) avisoFlotante(`El atajo ${d.atajo} del lector RSVP no es válido.`, true);
  };
}
/** Si el atajo global no se pudo registrar, el mismo atajo funciona dentro de Lince con la selección de la página. */
async function rsvpDesdeUI() {
  const texto = String(getSelection() ?? '').trim() || (document.activeElement?.value ?? '').slice(document.activeElement?.selectionStart ?? 0, document.activeElement?.selectionEnd ?? 0);
  await fetch('/api/rsvp/abrir', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({texto})});
}
/** Reproductor pequeño para el panel de configuración (los bloques reales los prepara el servidor). */
function rsvpDemo(el, leer) {
  const TXT = 'Lee más rápido sin mover los ojos. Cada palabra aparece justo donde la esperas.'.split(' ');
  let i = 0, timer = 0;
  const orp = n => n <= 1 ? 0 : n <= 5 ? 1 : n <= 9 ? 2 : n <= 13 ? 3 : 4;
  const pintar = c => {
    el.style.cssText = `background:${c.color_fondo};color:${c.color_fuente};font-size:${Math.min(c.tam_fuente, 44)}px;text-align:${c.alineacion}`;
    const bloque = TXT.slice(i, i + c.chunk).join(' ');
    el.replaceChildren();
    if (c.chunk === 1 && c.alineacion === 'center') {
      const k = orp(bloque.replace(/[^\p{L}\p{N}]/gu, '').length);
      el.append(h('span', {class: 'pre', text: bloque.slice(0, k)}), h('span', {class: 'piv', style: `color:${c.color_orp}`, text: bloque.slice(k, k + 1)}), h('span', {class: 'post', text: bloque.slice(k + 1)}));
      el.classList.add('orp');
    } else { el.classList.remove('orp'); el.textContent = bloque; }
  };
  const paso = () => {
    if (!el.isConnected) return;
    const c = leer(); pintar(c);
    const n = Math.min(c.chunk, TXT.length - i); i = (i + n) % TXT.length;
    timer = setTimeout(paso, Math.max(60, 60000 / Math.max(100, c.wpm) * n));
  };
  paso();
  return {refrescar() { clearTimeout(timer); paso(); }};
}

/* ---------- pestañas de documento: editor de código y páginas web (editor.js) ---------- */
const EDITOR = crearEditor({h, sesionActiva: () => activa, avisoFlotante, iconoModulo, comboDe, atajos: () => ATAJOS,
  abrirProyecto: async carpeta => { // si ya hay una pestaña que la contiene, esa; si no, una nueva
    const de = [...sesiones.values()].find(o => (carpeta + '\\').toLowerCase().startsWith(o.carpeta.replace(/\\+$/, '').toLowerCase() + '\\'));
    if (de) activar(de.id); else await crearSesion(carpeta);
  }});
for (const [id, ic, f] of [['ide-buscar', 'insp', EDITOR.buscarProyecto], ['ide-term', 'term', EDITOR.abrirTerminal]]) { $(id).append(iconoModulo(ic)); $(id).addEventListener('click', f); }
// Clic en el árbol o en el chat: el texto va al editor; imágenes, video y audio a su pestaña; PDF y binarios a la vista previa (el visor de PDF no funciona aislado).
// Vista previa → pestaña a pantalla completa: el archivo que muestra, o la app del dev server.
$('pv-pestana').addEventListener('click', () => { const v = vistaArch(); if (v) EDITOR.abrirWeb(v.ruta); else if (pvFrame().src) EDITOR.abrirWeb(pvFrame().src); });
const abrirEnPestana = (ruta, linea = 0) => /\.(png|jpe?g|gif|webp|bmp|ico|mp4|webm|mov|mp3|wav|ogg|m4a)$/i.test(ruta) ? EDITOR.abrirWeb(ruta)
  : /\.(pdf|zip|7z|exe|dll|woff2?|ttf)$/i.test(ruta) ? abrirVista(ruta) : EDITOR.abrirArchivo(ruta, linea);
/* Rutas de archivo clicables en el chat, el historial y los informes: «src/caja.js», «C:\…\app.py:42» o `lince.toml`.
   En texto suelto se exige una carpeta en la ruta (así «node.js» o «Next.js» de una frase no se vuelven enlaces); dentro de `código` basta el nombre. */
const RE_RUTA = /(?:[A-Za-z]:[\\/])?(?:[\w.@-]+[\\/])*[\w@-][\w.@-]*\.(?:py|pyw|ipynb|js|mjs|cjs|ts|tsx|jsx|vue|svelte|html?|css|scss|less|json|jsonc|md|mdx|txt|log|rs|toml|ya?ml|sh|ps1|psm1|bat|cmd|sql|xml|svg|csv|ini|cfg|conf|go|java|kt|c|cc|cpp|h|hpp|cs|php|rb|lua|dart|swift|env|png|jpe?g|gif|webp|pdf)(?::(\d+))?(?![\w\\/])/g;
const SEL_ENLAZAR = '#msgs, .velo, #hist-previa, #insp, .insp';
function enlazarRutas(raiz) {
  for (const c of raiz.querySelectorAll('code:not(pre code):not(.ruta-link)')) {
    const m = c.textContent.trim().match(new RegExp(`^${RE_RUTA.source}$`));
    if (m && !c.closest('a,button')) { c.classList.add('ruta-link'); c.dataset.abrir = m[0].replace(/:\d+$/, ''); if (m[1]) c.dataset.linea = m[1]; c.title = 'Abrir en una pestaña'; }
  }
  const andar = document.createTreeWalker(raiz, NodeFilter.SHOW_TEXT, {acceptNode: n =>
    /[\\/]/.test(n.data) && !n.parentElement.closest('a,button,pre,code,textarea,input,script,style,.ruta-link') ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT});
  const nodos = []; while (andar.nextNode()) nodos.push(andar.currentNode);
  for (const n of nodos) {
    const piezas = []; let i = 0;
    for (const m of n.data.matchAll(RE_RUTA)) {
      const antes = n.data[m.index - 1] ?? '';
      if (!/[\\/]/.test(m[0]) || /[\w\\/:.]/.test(antes)) continue; // sin carpeta, o parte de una URL u otra palabra
      if (m.index > i) piezas.push(n.data.slice(i, m.index));
      const a = h('span', {class: 'ruta-link', role: 'link', tabindex: '0', title: 'Abrir en una pestaña', 'data-abrir': m[0].replace(/:\d+$/, ''), text: m[0]});
      if (m[1]) a.dataset.linea = m[1];
      piezas.push(a); i = m.index + m[0].length;
    }
    if (piezas.length) { if (i < n.data.length) piezas.push(n.data.slice(i)); n.replaceWith(...piezas); }
  }
}
const porEnlazar = new Set(); let enlazarPend = false;
new MutationObserver(lista => {
  for (const m of lista) for (const n of m.addedNodes) {
    const el = n.nodeType === 1 ? n : n.parentElement;
    const raiz = el?.closest?.(SEL_ENLAZAR) ? el : el?.querySelector?.(SEL_ENLAZAR);
    if (raiz) porEnlazar.add(raiz);
  }
  if (porEnlazar.size && !enlazarPend) { enlazarPend = true; requestAnimationFrame(() => { enlazarPend = false; for (const r of porEnlazar) if (r.isConnected) enlazarRutas(r); porEnlazar.clear(); }); }
}).observe(document.body, {childList: true, subtree: true});
const abrirEnlace = el => abrirEnPestana(el.dataset.abrir, Number(el.dataset.linea) || 0);
document.addEventListener('click', ev => { const el = ev.target.closest('.ruta-link'); if (el) { ev.preventDefault(); ev.stopPropagation(); abrirEnlace(el); } }, true);
document.addEventListener('keydown', ev => { const el = ev.target.closest?.('.ruta-link'); if (el && (ev.key === 'Enter' || ev.key === ' ')) { ev.preventDefault(); abrirEnlace(el); } });
/* ---------- cuotas de IA (cuotas.js) y monitor del sistema (monitor.js) ---------- */
const cabCaja = (t, extra = '') => h('div', {class: 'sis-cab'}, h('span', {text: `┌─ ${t.toUpperCase()} `}), h('span', {class: 'fil', text: '─'.repeat(160)}), h('span', {text: ` ${extra} ─┐`}));
const {CTA, cargarCuentas, recibirSaldos, cajaCuotas, actualizarCuotas, eclipseDe, colorCta, atenuado} =
  crearCuotas({$, h, s, M, cfg, sesiones, S: () => S, avisoFlotante, abrirConfiguracion, colorOk, cabCaja});
const {sistemaConectar, sistemaDetalle, renderSistema} = crearMonitor({$, h, esqueleto, M, cfg, moduloVisible, mostrarModulo,
  abrirInspector, agenteDe, recibirSaldos, cargarInforme, cajaCuotas, cajaGasto, cabCaja, reducir: () => reducir});
/* ---------- apagar y encender agentes ---------- */
async function alternarPuesto(id, activo, forzar = false) {
  const a = cfg.porId.get(id); if (!a) return;
  try {
    const r = await fetch(`/api/config/puestos/${encodeURIComponent(id)}/activo`, {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({activo, forzar})});
    if (r.status === 409) {
      const j = await r.json().catch(() => ({}));
      if (j.confirmar && await confirmar(`Apagar «${a.nombre}»`, j.error, 'Apagar igual')) return alternarPuesto(id, activo, true);
      return;
    }
    if (!r.ok) { avisoFlotante(await r.text(), true); return; }
    avisoFlotante(activo ? `«${a.nombre}» encendido` : `«${a.nombre}» apagado`);
    await refrescarEquipo({t: 'equipo_actualizado', puesto: id});
  } catch { avisoFlotante('No se pudo cambiar el agente: sin conexión con Lince', true); }
}
/** Clic derecho sobre un orbe: abrir su inspector o apagarlo / encenderlo. */
function menuOrbe(id, x, y) {
  const a = cfg.porId.get(id), m = $('menu-orbe'); if (!a || !m) return;
  const op = (texto, f) => h('button', {type: 'button', role: 'menuitem', text: texto, onclick: () => { cerrarMenuOrbe(); f(); }});
  m.replaceChildren(...[h('div', {class: 'dir-sec', text: a.nombre}), op('Abrir inspector', () => abrirInspector(id)),
    id === cfg.director ? null : op(a.activo ? 'Apagar' : 'Encender', () => alternarPuesto(id, !a.activo)),
    op('Agregar agente o LLM…', () => abrirConfiguracion('agentes'))].filter(Boolean)); // el equipo se edita aunque el sistema ya esté formado

  m.hidden = false;
  m.style.left = Math.min(x, innerWidth - 200) + 'px'; m.style.top = Math.min(y, innerHeight - 130) + 'px';
  m.querySelector('button')?.focus();
}
function cerrarMenuOrbe() { const m = $('menu-orbe'); if (m) m.hidden = true; document.querySelector('#arbol li.menu-sobre')?.classList.remove('menu-sobre'); }
document.addEventListener('click', e => { if (!e.target.closest('#menu-orbe')) cerrarMenuOrbe(); });
document.addEventListener('keydown', e => { if (e.key === 'Escape' && !$('menu-orbe').hidden) cerrarMenuOrbe(); });
/* ---------- selector rápido de Director (global y por pestaña) ---------- */
const ETIQ_COSTO = {gratis: 'gratis', cuota: 'cuota', pago: 'pago'};
async function refrescarEquipo(ev) {
  if (ev?.sesion && sesiones.has(ev.sesion)) sesiones.get(ev.sesion).directorModelo = ev.override ?? null;
  try {
    const r = await (await fetch('/api/agentes')).json();
    cfg.director = r.director; cfg.directorModelo = r.director_modelo ?? null; cfg.directorRespaldo = r.director_respaldo ?? null; cfg.orquestador = r.orquestador ?? '';
    cfg.agentes = r.agentes; cfg.modelos = r.modelos ?? [];
    cfg.porId = new Map(r.agentes.map(a => [a.id, a]));
    HUB.motor.equipo(cfg.agentes, cfg.director);
  } catch { return; }
  pintarChipDir();
  if (!$('menu-dir').hidden) pintarMenuDir();
  if (M.ok) repintarNodos();
  else mapa2D();
  if (S.sel && cfg.porId.has(S.sel)) pintarCabInsp();
  if (ev?.t === 'director_cambiado' && (!ev.sesion || ev.sesion === activa?.id)) {
    const d = directorEfectivo();
    avisoFlotante(`Director ${d.override ? `en «${activa.nombre}»` : 'global'}: ${d.modelo}`);
  }
}
/** Los cerebros de reserva (Segundo Cerebro con aspecto «planetas»): el respaldo del Director y otro modelo que pueda dirigir. */
const cerebroInfo = id => { const m = cfg.modelos.find(x => x.id === id); return m ? {nombre: m.nombre, color: colorOk(m.color || AMBAR)} : null; };
function cerebrosDeReserva() {
  const actual = directorEfectivo().modeloId, ids = [cfg.directorRespaldo?.modelo_id, ...cfg.modelos.filter(x => x.puede_dirigir).map(x => x.id)];
  return [...new Set(ids)].filter(id => id && id !== actual).slice(0, 2).map(cerebroInfo).filter(Boolean);
}
let cerebroActual = null; // cuando cambia quién dirige (a mano o por respaldo), un gemelo vuela al sol y el anterior sale
function pintarChipDir() {
  const b = $('chip-dir'); if (!b) return;
  const d = directorEfectivo(), r = activa?.S.respaldo;
  const ahora = r?.modelo_id ?? d.modeloId;
  if (cerebroActual && ahora && ahora !== cerebroActual && M.ok) { const e = cerebroInfo(ahora), sl = cerebroInfo(cerebroActual); if (e) M.principal?.cambiarCerebro?.(e, sl); }
  cerebroActual = ahora;
  const usado = r ? cfg.modelos.find(x => x.id === r.modelo_id) : null;
  $('dir-pt').style.background = colorOk(r?.color || d.color);
  $('dir-nom').textContent = r ? (usado?.nombre ?? r.modelo) : d.nombreCorto;
  $('dir-alc').hidden = !d.override;
  $('dir-resp').hidden = !r;
  b.classList.toggle('override', !!d.override);
  b.classList.toggle('respaldo', !!r);
  b.title = r ? `Director: ${r.modelo} (respaldo, la cuota de ${r.principal} se agotó). Vuelve solo a ${r.principal} cuando se reponga · clic para cambiar`
    : `Director activo: ${d.modelo}${d.override ? ' (solo esta pestaña)' : ' (global)'}${cfg.directorRespaldo ? ` · si se acaba la cuota → ${cfg.directorRespaldo.modelo}` : ''} · clic para cambiar`;
}async function cambiarDirectorGlobal(modeloId) {
  const r = await fetch('/api/director/modelo', {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({modelo_id: modeloId})});
  if (!r.ok) { avisoFlotante(await r.text(), true); return; }
  cerrarMenuDir();
  await refrescarEquipo({t: 'director_cambiado'});
}
async function cambiarDirectorPestana(modeloId) {
  if (!activa) return;
  const r = await fetch(`/api/sesiones/${activa.id}/director`, {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({modelo_id: modeloId || null})});
  if (!r.ok) { avisoFlotante(await r.text(), true); return; }
  activa.directorModelo = modeloId || null;
  cerrarMenuDir();
  await refrescarEquipo({t: 'director_cambiado', sesion: activa.id, override: activa.directorModelo});
}
function pintarMenuDir() {
  const m = $('menu-dir'); m.replaceChildren();
  const dirMods = cfg.modelos.filter(x => x.puede_dirigir);
  const lista = dirMods.length ? dirMods : cfg.modelos;
  const globalId = cfg.directorModelo ?? cfg.porId.get(cfg.director)?.modelo_id ?? '';
  const r = activa?.S.respaldo;
  if (r) m.append(h('p', {class: 'dir-aviso', text: `Ahora dirige ${r.modelo}: la cuota de ${r.principal} está agotada. Vuelve solo cuando se reponga.`}));
  m.append(h('div', {class: 'dir-sec', text: 'Director global (todo Lince)'}));
  for (const mod of lista) {
    const activo = mod.id === globalId;
    m.append(h('button', {type: 'button', role: 'menuitem', class: 'dir-op', onclick: () => cambiarDirectorGlobal(mod.id)},
      h('span', {class: 'pt', style: `background:${colorOk(mod.color)}`}),
      h('span', {class: 'nom', text: mod.etiqueta || mod.nombre}),
      h('span', {class: 'dir-badge ' + mod.costo, text: ETIQ_COSTO[mod.costo] ?? mod.costo}),
      ...(mod.sin_cuota ? [h('span', {class: 'dir-badge sc', text: 'sin cuota', title: mod.sin_cuota})] : []),
      h('span', {class: 'chk', text: activo ? '✓' : ''})));
  }
  m.append(h('p', {class: 'dir-resp-info', text: cfg.directorRespaldo ? `Si se acaba la cuota → ${cfg.directorRespaldo.modelo}` : 'Sin respaldo: si se acaba la cuota, el turno falla'}));
  if (activa && cfg.modelos.length) {
    m.append(h('hr'), h('div', {class: 'dir-sec', text: `Solo pestaña «${recortar(activa.nombre, 24)}»`}));
    const selTab = h('select', {class: 'dir-tab-sel', 'aria-label': 'Director solo para esta pestaña'});
    selTab.append(h('option', {value: '', text: 'Seguir al Director global'}));
    for (const mod of lista) {
      selTab.append(h('option', {value: mod.id, text: `${mod.etiqueta || mod.nombre} (${ETIQ_COSTO[mod.costo] ?? mod.costo})`}));
    }
    selTab.value = activa.directorModelo ?? '';
    selTab.addEventListener('change', () => cambiarDirectorPestana(selTab.value));
    m.append(selTab);
  }
  m.append(h('hr'),
    h('button', {type: 'button', role: 'menuitem', text: 'Equipo y puestos (asignar modelos)…', onclick: () => { cerrarMenuDir(); abrirConfiguracion('agentes'); }}),
    h('button', {type: 'button', role: 'menuitem', text: 'Orquestación, prompts y reglas…', onclick: () => { cerrarMenuDir(); abrirConfiguracion('director'); }}),
    h('button', {type: 'button', role: 'menuitem', text: 'Catálogo de modelos…', onclick: () => { cerrarMenuDir(); abrirConfiguracion('modelos'); }}));
}
function cerrarMenuDir() { $('menu-dir').hidden = true; $('chip-dir').setAttribute('aria-expanded', 'false'); }
$('chip-dir').addEventListener('click', e => { e.stopPropagation(); const a = $('menu-dir').hidden; if (a) pintarMenuDir(); $('menu-dir').hidden = !a; $('chip-dir').setAttribute('aria-expanded', String(a)); });
document.addEventListener('click', e => { if (!e.target.closest('#dir-wrap')) cerrarMenuDir(); });
document.addEventListener('keydown', e => { if (e.key === 'Escape' && !$('menu-dir').hidden) { cerrarMenuDir(); $('chip-dir').focus(); } });

/* ---------- ventana propia: dentro de Lince.exe existe window.ipc (en un navegador, no) ---------- */
if (window.ipc) {
  const orden = o => window.ipc.postMessage(o);
  document.body.classList.add('ventana');
  $('win-btns').hidden = false;
  for (const b of $('win-btns').querySelectorAll('button')) b.addEventListener('click', () => orden(b.dataset.orden));
  // Arrastrar desde lo vacío de la barra. Con `detail` y no con `dblclick`: al empezar el arrastre nativo
  // la página deja de recibir los clics.
  $('tabbar').addEventListener('mousedown', e => {
    if (e.button !== 0 || e.target.closest('button,input,select,a,.tab,.menu,.menu-wrap')) return;
    orden(e.detail === 2 ? 'maximizar' : 'arrastrar');
  });
  for (const f of document.querySelectorAll('.borde')) f.addEventListener('mousedown', e => { if (e.button === 0) orden(f.dataset.orden); });
  window.__ventana = max => {
    document.body.classList.toggle('maximizada', max);
    const t = max ? 'Restaurar' : 'Maximizar';
    $('win-max').title = t; $('win-max').setAttribute('aria-label', t);
  };
  orden('estado');
}

/* ---------- arranque ---------- */
iniciarDocks();
// Los cajones ya están armados pero sin datos: cada zona muestra su forma.
msgs.append(esqueleto('esq-chat', 3));
$('hist-lista').append(esqueleto('esq-filas esq-hist', 8));
mientras($('mem'), 5);
$('bitacora').append(esqueleto('esq-carriles', 4));
// Para ver la pantalla de carga y los esqueletos: ?lento=3000 retrasa el arranque esos milisegundos.
const lento = Number(new URLSearchParams(location.search).get('lento')) || 0;
if (lento) await new Promise(r => setTimeout(r, Math.min(lento, 20000)));
window.__carga?.paso('cargando sesiones…');
try {
  const r = await (await fetch('/api/agentes')).json();
  cfg.director = r.director; cfg.directorModelo = r.director_modelo ?? null; cfg.orquestador = r.orquestador ?? '';
  cfg.agentes = r.agentes; cfg.modelos = r.modelos ?? []; cfg.carpetaDefecto = r.carpeta_defecto; cfg.estudio = r.estudio; $('btn-estudio').hidden = !r.estudio;
  cfg.porId = new Map(r.agentes.map(a => [a.id, a]));
  HUB.motor.equipo(cfg.agentes, cfg.director);
  pintarChipDir();
} catch (e) {
  msgs.append(h('p', {class: 'vacio', text: 'No se pudo leer /api/agentes: ' + e.message}));
  throw e;
}
try { const c = await (await fetch('/api/config')).json(); winReduce = !!c.windows_reduce; aplicarPrefs(c.prefs, c.atajos_efectivos); } catch (e) { console.warn('preferencias no disponibles', e); }
try { await iniciar3D(); } catch (e) { console.error('sin mapa 3D', e); M.ok = false; mapa2D(); }
cargarDiag();
cargarCuentas();
rsvpConectar(); sistemaConectar(false);
/* ---------- chip de Tailscale / acceso móvil ---------- */
// v31: el acceso móvil vive en el indicador «en vivo» (debajo del punto), no en un chip aparte.
const chipTs = $('conn'), menuTs = $('menu-ts');
let ts = null;
async function estadoTs() {
  try { const r = await fetch('/api/movil/estado'); if (!r.ok) return; ts = await r.json(); } catch { return; }
  const t = ts.tailscale;
  const [e, txt, ayuda] = t.backend === 'NeedsLogin' ? ['ambar', 'sin sesión', 'Tailscale: inicia sesión']
    : !ts.activo ? ['gris', 'remoto: no', 'Acceso móvil desactivado']
    : t.backend !== 'Running' ? ['gris', 'remoto: no', 'Tailscale apagado o no instalado']
    : t.serve === 'activo' && t.https_ok ? ['verde', 'remoto: sí', `https://${t.dns}/movil`]
    : ['ambar', 'revisar', t.error || 'Acceso móvil incompleto'];
  $('chip-ts-t').hidden = !t.instalado && !ts.activo; chipTs.dataset.e = e; $('chip-ts-t').textContent = txt;
  chipTs.title = `Conexión con Lince · ${ayuda} · clic: acceso móvil`; chipTs.setAttribute('aria-label', `Conexión: ${$('conn-t').textContent} · acceso móvil: ${txt}`);
}
function cerrarMenuTs() { menuTs.hidden = true; chipTs.setAttribute('aria-expanded', 'false'); }
chipTs.addEventListener('click', async () => {
  if (!menuTs.hidden) { cerrarMenuTs(); return; }
  await estadoTs(); if (!ts) return;
  const op = (text, f) => h('button', {type: 'button', role: 'menuitem', text, onclick: async () => { cerrarMenuTs(); await f(); }});
  menuTs.replaceChildren(...[
    ts.tailscale.backend === 'NeedsLogin' ? op('Iniciar sesión en Tailscale', async () => { const r = await fetch('/api/movil/tailscale/login', {method: 'POST'}); if (!r.ok) avisoFlotante(await r.text(), true); }) : null,
    op(ts.activo ? 'Desactivar acceso móvil' : 'Activar acceso móvil', async () => {
      const r = await fetch('/api/movil/ajustes', {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({activo: !ts.activo})});
      if (!r.ok) avisoFlotante(await r.text(), true);
      await estadoTs();
    }),
    op('Abrir diagnóstico', () => abrirConfiguracion('movil')),
    ts.activo ? op('Mostrar QR', () => abrirConfiguracion('movil', true)) : null,
  ].filter(Boolean));
  menuTs.hidden = false; chipTs.setAttribute('aria-expanded', 'true');
});
document.addEventListener('click', e => { if (!e.target.closest('#ts-wrap')) cerrarMenuTs(); });
document.addEventListener('keydown', e => { if (e.key === 'Escape' && !menuTs.hidden) { cerrarMenuTs(); chipTs.focus(); } });
estadoTs(); setTimeout(estadoTs, 6000); setInterval(estadoTs, 20000);
/* ---------- asistente de primer uso: se abre solo la primera vez; después, desde Configuración › Acerca de ---------- */
async function abrirAsistente() {
  const m = await import('/asistente.js');
  m.abrirAsistente({h, abrirModal, abrirConfiguracion});
}
fetch('/api/asistente').then(r => r.json()).then(d => { if (d.pendiente) { fetch('/api/asistente', {method: 'POST'}); abrirAsistente(); } }).catch(e => console.warn('sin asistente', e));
window.__lince = { get PREFS() { return PREFS; }, abrirAsistente, get MEMO() { return MEMO; }, get HERR() { return HERR; }, vigilarFps, medidasConstelacion, procesar, M, mostrarModulo, abrirVista, abrirConfiguracion, cfg, recibirSaldos, vistaDoc, CTA, get reducir() { return reducir; }, get S() { return S; }, get activa() { return activa; }, sesiones, crearSesion, activar, cerrarSesion,get CONST() { return CONST; }, get EPIS() { return EPIS; }, abrirNota, abrirInspector, EDITOR };
window.__carga?.paso('conectando agentes…');
for (const v of await (await fetch('/api/sesiones')).json()) añadirSesion(v);
const ultima = ls.get('lince.activa'), pedida = new URLSearchParams(location.search).get('sesion'); // ?sesion=: viene de la pestaña Sistemas del otro equipo
activar(sesiones.has(pedida) ? pedida : sesiones.has(ultima) ? ultima : [...sesiones.keys()][0]);
if (pedida) history.replaceState(null, '', location.pathname);
setTimeout(() => avisoCarpetaLince(activa), 1500); // una vez por carpeta: «Seguir igual» la recuerda
if (ls.get('lince.solo', false)) setSolo(true);
if (ls.get('lince.vista-hub', false)) verHub(true);
if (PREFS?.general.abrir_al_iniciar === 'nueva' && !sessionStorage.getItem('lince.inicio-hecho')) { sessionStorage.setItem('lince.inicio-hecho', '1'); modalNueva(); }
