/* Lince Móvil. La sirve Lince (la misma para la PWA y el APK). Todo texto ajeno entra con textContent o por `md()`. */
import {md} from '/md.js';
import {crearEscena} from '/movil/escena.js';
import {crearCerebros} from '/movil/cerebros.js';
import {FABRICA, VISTAS, normalizar, vistaEfectiva, cadencia, visibles, reduceMovimiento, calidadInfo, debeAvisarTipo, HORAS, enSilencio, interruptoresAvisos, leerAncla, leerAtajo, barraAscii} from '/movil/ajustes.js';
import {crearAgentes} from '/movil/agentes.js';
import {crearCodigo} from '/movil/codigo.js';
import {montarHub} from '/movil/hub.js';

const $ = id => document.getElementById(id);
function h(tag, attrs = {}, ...hijos) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === 'text') e.textContent = v;
    else if (k === 'class') e.className = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (v !== undefined && v !== null) e.setAttribute(k, v);
  }
  e.append(...hijos.filter(x => x !== null && x !== undefined && x !== ''));
  return e;
}
const cap = () => window.Capacitor?.Plugins ?? {};
let ajustes = (() => { try { return normalizar(JSON.parse(localStorage.getItem('lince.ajustes'))); } catch { return {...FABRICA}; } })();
const vibrar = () => {
  if (!ajustes.vibrar) return;
  const p = cap().Haptics;
  if (p) p.impact({style: 'LIGHT'}).catch(() => {}); else navigator.vibrate?.(15);
};
const recortar = (t, n) => (t = String(t ?? '')).length > n ? t.slice(0, n) + '…' : t;
const hora = ts => new Date(ts).toLocaleTimeString('es-CL', {hour: '2-digit', minute: '2-digit', hour12: false});
const enDatos = () => { const c = navigator.connection; return ajustes.ahorroDatos || (!!c && (c.type === 'cellular' || c.saveData)); };

let toastT = 0;
function toast(t) { const e = $('toast'); e.textContent = t; e.hidden = false; clearTimeout(toastT); toastT = setTimeout(() => { e.hidden = true; }, 4000); }

/* ---------- caché en el teléfono (IndexedDB): solo para leer con el PC apagado ---------- */
const bd = new Promise(ok => {
  const r = indexedDB.open('lince-movil', 1);
  r.onupgradeneeded = () => r.result.createObjectStore('kv');
  r.onsuccess = () => ok(r.result); r.onerror = () => ok(null);
});
async function kv(clave, valor) {
  const d = await bd; if (!d) return undefined;
  return new Promise(ok => {
    const t = d.transaction('kv', valor === undefined ? 'readonly' : 'readwrite'), s = t.objectStore('kv');
    const r = valor === undefined ? s.get(clave) : valor === null ? s.delete(clave) : s.put(valor, clave);
    t.oncomplete = () => ok(r.result); t.onerror = t.onabort = () => ok(undefined);
  });
}

/* ---------- estado ---------- */
const nuevoEstado = () => ({chat: [], ordenes: new Map(), est: new Map(), cola: [], parcial: '', tests: new Map(), bitacora: [], tools: new Map(), rondas: 0, mas: false});
let agentes = [], modelos = [], director = '', directorModelo = null, porId = new Map();
const enMapa = () => visibles(agentes, true); // todos, los apagados también (atenuados), como el mapa de escritorio
let sesiones = [], activa = null, vista = 'mapa', pcVivo = true, vinculado = true;
const datos = new Map(); // sesión → estado
const hub = montarHub($('v-hub'), {celdaMin: 4, vertical: c => c.clientWidth < 600 || c.clientWidth < c.clientHeight}) // de pie: llena el ancho, sin deslizar de lado; // el equipo como terminal; con celdas de 7 px se desliza de lado
const S = () => { if (!datos.has(activa)) datos.set(activa, nuevoEstado()); return datos.get(activa); };
const OCUPADOS = new Set(['pensando', 'trabajando', 'esperando']);
const ocupada = () => !!activa && [...S().est.values()].some(e => OCUPADOS.has(e));
const MAPA = {pensando: 'activo', trabajando: 'activo', esperando: 'esperando', necesita_ayuda: 'ayuda', fallo: 'error'};
const nombre = id => porId.get(id)?.nombre ?? id;
const colorDe = id => porId.get(id)?.color ?? '#8E999C';

/* ---------- red ---------- */
function desvinculado(voluntario = false) {
  // Revocado o sin emparejar: no queda copia de nada en el teléfono (ni el token cifrado, ni la dirección del PC en la app).
  vinculado = false; flujo?.close(); flujoSis?.close();
  localStorage.removeItem('lince.pendientesPC');
  const nativo = cap().Lince;
  if (voluntario) nativo?.olvidar?.().catch(() => {});
  // Un 401 también pasa si Android limpió la cookie: la app pregunta al PC con su copia y solo olvida si de verdad lo revocó.
  else nativo?.comprobarVinculo?.().then(r => { if (r?.restaurado) location.reload(); }).catch(() => {});
  indexedDB.deleteDatabase('lince-movil'); caches?.keys().then(k => k.forEach(x => caches.delete(x)));
  document.body.replaceChildren(h('main', {class: 'desliza'}, h('h2', {text: 'Dispositivo sin vincular'}), h('p', {text: 'En el PC abre Lince → Configuración → App móvil → «Vincular dispositivo» y escanea el QR.'})));
}
async function api(ruta, metodo = 'GET', cuerpo) {
  const r = await fetch(ruta, {method: metodo, headers: cuerpo === undefined ? {} : {'content-type': 'application/json'}, body: cuerpo === undefined ? undefined : JSON.stringify(cuerpo), signal: AbortSignal.timeout(15000)});
  if (r.status === 401) { desvinculado(); throw new Error('sin vincular'); }
  return r;
}
const leer = async ruta => { const r = await api(ruta); if (!r.ok) throw new Error(await r.text()); return r.json(); };
async function accion(ruta, metodo, cuerpo) {
  try {
    const r = await api(ruta, metodo, cuerpo);
    // 428 (hay que aprobar en el PC) y 409 con `confirmar` los trata quien llamó: no se enseña el JSON crudo.
    if (!r.ok && r.status !== 428) {
      const t = await r.clone().text();
      let pedirConfirmar = false; if (r.status === 409) { try { pedirConfirmar = !!JSON.parse(t).confirmar; } catch { /* texto plano */ } }
      if (!pedirConfirmar) toast(t || `Error ${r.status}`);
    }
    return r;
  } catch (e) { if (vinculado) toast('No se pudo llegar a tu PC.'); return null; }
}
const url = resto => `/api/sesiones/${activa}${resto}`;

function conexion(e, t) { $('conexion').dataset.e = e; $('conexion-t').textContent = t; }
function pc(vivo) {
  pcVivo = vivo; $('aviso-pc').hidden = vivo;
  for (const b of [$('btn-enviar'), $('btn-cancelar')]) b.disabled = false;
  $('btn-enviar').textContent = vivo ? 'Enviar' : 'Guardar';
}
let latiendo = 0;
async function latido() {
  clearTimeout(latiendo);
  if (document.hidden || !vinculado) return;
  const t = performance.now();
  try {
    const r = await fetch('/movil/ping', {cache: 'no-store', signal: AbortSignal.timeout(6000)});
    if (!r.ok) throw new Error();
    const volvio = !pcVivo; pc(true);
    if (volvio) await arrancar(); else if (flujo?.readyState === 1) conexion('verde', `conectado · ${Math.round(performance.now() - t)} ms`);
    else if (flujo?.readyState === 2) conectar();
  } catch { pc(false); conexion('rojo', 'PC desconectado'); }
  latiendo = setTimeout(latido, enDatos() ? 20000 : 8000);
}

/* Un solo SSE (el mismo del escritorio), solo de la sesión visible; al volver pide desde el cursor. */
const cursor = new Map();
let flujo = null;
function conectar() {
  flujo?.close();
  if (!activa || !vinculado) return;
  const c = cursor.get(activa);
  const es = flujo = new EventSource(`/api/eventos?sesiones=${activa}&desde=${c ? `${activa}:${c}` : ''}`);
  es.onopen = () => conexion('verde', 'conectado');
  es.onerror = () => {
    if (pcVivo) conexion('ambar', 'reconectando');
    if (es.readyState === 2) api('/api/agentes').catch(() => {}); // cerrado por el servidor: si es un 401, ya no estamos vinculados
  };
  es.onmessage = m => {
    for (const p of m.lastEventId ? m.lastEventId.split(',') : []) { const i = p.indexOf(':'); cursor.set(p.slice(0, i), p.slice(i + 1)); }
    try { procesar(JSON.parse(m.data)); } catch (e) { console.error('evento inválido', e); }
  };
}

/* ---------- avisos del PC (notificación local; sin Firebase ni terceros) ---------- */
let avisosNativos = {activo: false, corriendo: false, vencido: false};
/** Un aviso que llegue dos veces (reconexión, dos sesiones) no se repite: el servidor los numera (`vuelta:aid`), sin relojes. */
const vistos = new Set();

/** Lo que sabe el servicio nativo (`Lince.avisosEstado`); en la PWA no hay servicio. */
async function leerEstadoAvisos() {
  const n = cap().Lince;
  if (!n?.avisosEstado) return avisosNativos;
  try { avisosNativos = await n.avisosEstado(); } catch { /* sin puente */ }
  return avisosNativos;
}

/** Manda los interruptores y el horario de silencio al servicio (o lo apaga). Se llama al abrir y cada vez que cambian. */
async function empujarAvisos() {
  const n = cap().Lince;
  if (!n?.avisosActivar) return avisosNativos;
  try {
    avisosNativos = ajustes.avisoCerrada
      ? await n.avisosActivar({...interruptoresAvisos(ajustes), silencio: ajustes.silencio, desde: ajustes.silencioDesde, hasta: ajustes.silencioHasta})
      : await n.avisosDesactivar();
  } catch (e) { console.warn('sin servicio de avisos', e); }
  return avisosNativos;
}

/** Un `aviso_movil`: si el servicio está activo ya lo avisa él; con la app abierta lo avisa esta página. */
function avisoDelPc(e) {
  if (!debeAvisarTipo(ajustes, e.tipo)) return; // los mismos tres interruptores que el servicio
  if (avisosNativos.activo) return;             // el servicio ya lo avisó: no duplicar
  const marca = e.aid ? `${e.vuelta}:${e.aid}` : `${e.ts}:${e.titulo}`;
  if (vistos.has(marca)) return;                // una reconexión no repite el mismo aviso
  vistos.add(marca); if (vistos.size > 50) vistos.delete(vistos.values().next().value);
  if (enSilencio(ajustes, new Date().getHours())) return;
  vibrar();
  notificar(e.titulo || 'Lince', recortar(e.cuerpo || '', 180));
}

/** Tocar un aviso abre lo que anuncia (`#aviso=…`, lo pone la app): la entrega, el sistema, el agente o el chat de esa sesión. */
function abrirAviso() {
  const ir = leerAtajo(location.hash);
  if (ir) { history.replaceState(null, '', location.pathname); mostrar(ir); if (ir === 'chat') $('texto').focus(); return; }
  const a = leerAncla(location.hash); if (!a) return;
  history.replaceState(null, '', location.pathname);
  if (a.sesion && a.sesion !== activa && sesiones.some(s => s.id === a.sesion)) elegir(a.sesion);
  if (a.clase === 'entrega' || a.clase === 'sistema') { mostrar('agentes'); agentesUI.abrirFicha(a.id); }
  else if (a.clase === 'agente' && porId.has(a.id)) { mostrar('mapa'); hojaAgente(a.id); }
  else mostrar('chat');
}
addEventListener('hashchange', abrirAviso);

/* ---------- eventos ---------- */
function procesar(e) {
  if (e.t === 'aviso_movil') return avisoDelPc(e);
  if (e.t === 'sistemas') return refrescarSistemas(); // un sistema cambió de estado
  if (e.t === 'sistema_ev') return escena.evento(e); // órdenes y estados dentro de un sistema: solo se dibujan
  if (!datos.has(e.sesion)) datos.set(e.sesion, nuevoEstado());
  let d = datos.get(e.sesion);
  const vivo = Date.now() - e.ts < 4000;
  if (e.sesion === activa) hub.motor.evento(e, vivo);
  const anota = (quien, texto) => { d.bitacora.push({ts: e.ts, quien, texto}); if (d.bitacora.length > 200) d.bitacora.shift(); };
  switch (e.t) {
    case 'historial': if (e.completo) { d = nuevoEstado(); datos.set(e.sesion, d); for (const a of agentes) escena.estado(a.id, 'reposo'); } d.mas = e.mas; break;
    case 'reinicio': cursor.delete(e.sesion); conectar(); return;
    case 'estado':
      d.est.set(e.agente, e.estado); escena.estado(e.agente, MAPA[e.estado] ?? 'reposo');
      if (e.agente === director && !OCUPADOS.has(e.estado)) d.parcial = '';
      if (e.estado === 'inactivo') for (const o of d.ordenes.values()) if (o.para === e.agente && !o.t1) { o.t1 = e.ts; o.ok = false; o.final ||= 'Cancelada.'; o.v++; }
      break;
    case 'chat_delta': d.parcial = e.texto; break;
    case 'cola': d.cola = e.cola; break;
    case 'chat':
      if (e.de === 'director') { d.parcial = ''; if (e.ordenes?.length) d.rondas++; }
      if (e.de === 'usuario' && !e.guia) d.rondas = 0;
      if (e.texto) { d.chat.push({k: 'msg', de: e.de, texto: e.texto, guia: e.guia, v: 0}); anota(e.de === 'usuario' ? 'tú' : e.de, recortar(e.texto, 140)); }
      if (vivo && e.de === 'director') { vibrar(); if (!e.ordenes?.length) notificar('Lince terminó', recortar(e.texto, 120)); }
      break;
    case 'orden': {
      const o = {k: 'orden', id: e.orden_id, para: e.para, texto: e.texto, t0: e.ts, t1: null, ok: null, tools: [], lineas: [], final: '', cambios: null, toques: new Map(), uso: null, v: 0};
      d.ordenes.set(e.orden_id, o); d.chat.push(o); anota(nombre(e.para), 'orden: ' + recortar(e.texto, 140));
      if (vivo) escena.pulso(e.para, false);
      break;
    }
    case 'resultado': {
      const o = d.ordenes.get(e.orden_id);
      if (o) { Object.assign(o, {t1: e.ts, ok: e.ok, final: e.texto ?? e.resumen ?? '', cambios: e.cambios ?? null, uso: e.uso ?? null, revertido: e.revertido ?? null}); o.v++; }
      anota(nombre(e.de), `${e.ok ? '✓' : '✕'} ${recortar(e.resumen, 140)}`);
      if (vivo) { escena.pulso(e.de, true, e.ok === false); if (vista === 'agentes') cargarActividad(); }
      break;
    }
    case 'herramienta': case 'log': {
      const o = d.ordenes.get(e.orden_id), linea = e.t === 'herramienta' ? `${e.nombre} ${e.detalle ?? ''}` : e.texto;
      const l = d.tools.get(e.agente) ?? []; l.push(recortar(linea, 160)); if (l.length > 12) l.shift(); d.tools.set(e.agente, l);
      if (vivo) escena.escribe(e.agente, e.t === 'herramienta' && /^(Edit|Write|MultiEdit|editar|escribir)/i.test(e.nombre) ? recortar(String(e.detalle ?? '').split(/[\\/]/).pop(), 26) : '');
      if (o) { o.tools.push(recortar(linea, 160)); if (o.tools.length > 40) o.tools.shift(); o.v++; }
      break;
    }
    // Cada archivo que un agente crea o modifica, en el momento (también en carpetas sin Git).
    case 'tocado': {
      if ((e.accion ?? e.toque?.tipo) === 'consultado') return;
      const o = d.ordenes.get(e.orden_id) ?? [...d.ordenes.values()].findLast(x => x.para === e.toque?.agente && !x.t1);
      if (!o || o.toques.has(e.ruta)) return;
      o.toques.set(e.ruta, {ruta: e.ruta, estado: e.accion === 'creado' ? 'A' : 'M'}); o.v++;
      break;
    }
    case 'tests': { const t = {k: 'tests', run: e.run, comando: e.comando, avance: '', fin: null, v: 0}; d.tests.set(e.run, t); d.chat.push(t); break; }
    case 'tests_avance': { const t = d.tests.get(e.run); if (t) { t.avance = `${e.hechos}/${e.total} ${e.linea}`; t.v++; } break; }
    case 'tests_fin': { const t = d.tests.get(e.run); if (t) { t.fin = e; t.v++; } break; }
    case 'director_cambiado': case 'equipo_actualizado':
      if (vivo) {
        leer('/api/agentes').then(a => {
          agentes = a.agentes; modelos = a.modelos ?? []; director = a.director; directorModelo = a.director_modelo ?? null;
          hub.motor.equipo(agentes, director);
          porId = new Map(a.agentes.map(x => [x.id, x]));
          if (e.sesion) { const s = sesiones.find(x => x.id === e.sesion); if (s) s.director_modelo = e.override ?? null; }
          ponerAgentes(); pintarEquipoCtl();
          if (e.t === 'director_cambiado' && e.modelo) toast(`Director: ${e.modelo}`);
        }).catch(() => {});
      }
      break;
    case 'presupuesto_pausa': d.chat.push({k: 'pausa', resuelta: null, v: 0}); break; // el aviso llega aparte (`aviso_movil`)
    case 'presupuesto_decidido': { const p = d.chat.findLast(x => x.k === 'pausa'); if (p) { p.resuelta = e.seguir; p.v++; } break; }
    case 'interrumpida': d.chat.push({k: 'int', pedido: e.pedido, v: 0}); break;
    case 'interrupcion_resuelta': d.chat = d.chat.filter(x => x.k !== 'int'); break;
    case 'restaurado': if (vivo) { toast(`Restaurado: ${e.restaurados} recuperados, ${e.borrados} borrados.`); if (vista === 'agentes') cargarActividad(); } break;
    case 'rotacion': anota(nombre(e.agente), `cuenta ${e.de} → ${e.a}`); break;
    default: return;
  }
  if (e.sesion === activa) { pintar(); guardarCache(); }
}

/* ---------- pintado (agrupado por cuadro) ---------- */
let pendiente = false;
function pintar() {
  if (pendiente) return;
  pendiente = true;
  setTimeout(() => {
    pendiente = false;
    if (!activa) return;
    pintarPildora(); pintarHoja();
    if (vista === 'chat') pintarChat();
    if (vista === 'agentes') pintarBitacora();
  }, 60);
}

function pintarPildora() {
  const d = S(), activos = [...d.est].filter(([id, e]) => id !== director && OCUPADOS.has(e));
  const verbo = ([id, e]) => `${nombre(id)} ${e === 'esperando' ? 'en espera' : porId.get(id)?.solo_lectura ? 'leyendo' : 'editando'}`;
  $('pildora').textContent = !pcVivo ? 'Sin conexión con tu PC'
    : activos.length ? `${d.rondas ? `Ronda ${d.rondas} · ` : ''}${activos.map(verbo).join(' + ')}`
    : OCUPADOS.has(d.est.get(director)) ? 'Director pensando' : 'En reposo';
  $('durante').hidden = !ocupada() || !pcVivo;
}

const nodosChat = new WeakMap();
function nodoChat(x) {
  const c = nodosChat.get(x);
  if (c && c.v === x.v) return c.el;
  let el;
  if (x.k === 'msg') {
    el = h('div', {class: `msg ${x.de}`}, x.de === 'sistema' ? null : h('b', {text: x.de === 'usuario' ? (x.guia ? 'Tú (guía)' : 'Tú') : nombre(x.de)}), x.de === 'director' ? md(x.texto) : h('div', {class: 'md', text: x.texto}));
  } else if (x.k === 'orden') el = tarjetaOrden(x);
  else if (x.k === 'tests') {
    const f = x.fin;
    el = h('article', {class: 'tarjeta'}, h('header', {}, f ? (f.ok ? '✓ Tests' : '✕ Tests') : h('span', {class: 'latido'}), f ? '' : 'Tests'),
      h('div', {class: 'detalle', text: f ? (f.ok ? `pasaron · ${f.resumen?.pasaron ?? ''}` : `fallaron · ${f.motivo ?? ''}`) : x.avance || x.comando}),
      f ? null : h('div', {class: 'acciones'}, h('button', {class: 'btn peq', type: 'button', text: 'Cancelar tests', onclick: () => accion(url('/tests/cancelar'), 'POST')})));
  } else if (x.k === 'pausa') {
    el = h('article', {class: 'tarjeta'}, h('header', {}, 'Presupuesto agotado'),
      x.resuelta === null ? h('div', {class: 'acciones'}, h('button', {class: 'btn peq pri', type: 'button', text: 'Ampliar y seguir', onclick: () => accion(url('/presupuesto/decidir'), 'POST', {seguir: true})}),
        h('button', {class: 'btn peq', type: 'button', text: 'Detener', onclick: () => accion(url('/presupuesto/decidir'), 'POST', {seguir: false})}))
        : h('div', {class: 'detalle', text: x.resuelta ? 'Se amplió.' : 'Detenido.'}));
  } else {
    el = h('article', {class: 'tarjeta'}, h('header', {}, 'Se interrumpió al cerrar Lince'), h('div', {class: 'detalle', text: x.pedido ?? ''}),
      h('div', {class: 'acciones'}, h('button', {class: 'btn peq pri', type: 'button', text: 'Reanudar', onclick: () => accion(url('/reanudar'), 'POST')}),
        h('button', {class: 'btn peq', type: 'button', text: 'Descartar', onclick: () => accion(url('/descartar'), 'POST')})));
  }
  nodosChat.set(x, {v: x.v, el});
  return el;
}

/** Acceso directo a un archivo que tocó la orden ({id, ck}): se abre con sus cambios resaltados (uno borrado: su diff). */
const archivoTocado = (a, orden, antes = () => {}) => h('button', {class: 'tocado', type: 'button', 'data-e': a.estado, title: a.ruta,
  'aria-label': `Ver lo que cambió en ${a.ruta}`, onclick: () => a.estado === 'D'
    ? verDiff(a.ruta, url(`/checkpoints/${orden.ck}/diff?ruta=${encodeURIComponent(a.ruta)}`))
    : (antes(), codigo.cambiosDe(a.ruta, orden))},
  h('span', {text: a.ruta.split('/').pop()}), ...(a.mas === undefined ? [] : [h('small', {class: 'mas', text: `+${a.mas}`}), h('small', {class: 'menos', text: `−${a.menos}`})]));

function tarjetaOrden(o) {
  const fin = o.t1 !== null, c = o.cambios, tocados = c?.archivos ?? [...(o.toques?.values() ?? [])], orden = {id: o.id, ck: c?.n};
  const el = h('article', {class: 'tarjeta'},
    h('header', {}, fin ? h('span', {text: o.ok ? '✓' : '✕', 'aria-label': o.ok ? 'terminada' : 'falló'}) : h('span', {class: 'latido'}), nombre(o.para),
      h('span', {class: 'seg', 'data-t0': fin ? null : o.t0, text: `${Math.max(0, Math.round(((o.t1 ?? Date.now()) - o.t0) / 1000))} s`})),
    h('div', {class: 'detalle', text: fin ? recortar(o.final, 220) : o.tools.at(-1) ?? recortar(o.texto, 160)}),
    c ? h('div', {class: 'detalle'}, `${c.archivos.length} archivo(s) `, h('span', {class: 'mas', text: `+${c.mas} `}), h('span', {class: 'menos', text: `−${c.menos}`})) : null,
    o.revertido ? h('div', {class: 'detalle menos', text: 'Lince revirtió cambios no permitidos' }) : null,
    tocados.length ? h('div', {class: 'tocados'}, ...tocados.slice(0, 8).map(a => archivoTocado(a, orden)),
      tocados.length > 8 ? h('button', {class: 'tocado', type: 'button', text: `+${tocados.length - 8} más`, onclick: () => abrirHoja('Archivos que tocó', () => [h('div', {class: 'tocados'}, ...tocados.map(a => archivoTocado(a, orden, () => hoja.close())))])}) : null) : null,
    h('div', {class: 'acciones'},
      h('button', {class: 'btn peq', type: 'button', text: fin ? 'Ver resultado' : 'Ver orden', onclick: () => abrirHoja(nombre(o.para), () => [md(fin ? o.final : o.texto)])}),
      c ? h('button', {class: 'btn peq', type: 'button', text: 'Ver diff', onclick: () => verDiffCheckpoint(c.n)}) : null,
      c ? h('button', {class: 'btn peq peligro', type: 'button', text: 'Deshacer', onclick: () => deshacer(c.n, 'deshacer')}) : null));
  el.style.setProperty('--c', colorDe(o.para));
  return el;
}

let parcialEl = null, parcialTxt = '';
function pintarChat() {
  const caja = $('mensajes'), d = S(), pegado = caja.scrollHeight - caja.scrollTop - caja.clientHeight < 80;
  const nodos = d.chat.map(nodoChat);
  if (d.parcial) {
    if (d.parcial !== parcialTxt || !parcialEl) { parcialTxt = d.parcial; parcialEl = h('div', {class: 'msg director'}, h('b', {text: nombre(director)}), md(d.parcial)); }
    nodos.push(parcialEl);
  }
  if (!nodos.length) nodos.push(h('p', {class: 'vacio', text: 'Sin mensajes todavía en esta conversación.'}));
  if (d.mas) nodos.unshift(h('p', {class: 'vacio', text: 'Los mensajes anteriores están en el PC.'}));
  caja.replaceChildren(...nodos);
  if (pegado) caja.scrollTop = caja.scrollHeight;
  $('cola').hidden = !d.cola.length;
  $('cola').replaceChildren(...d.cola.map(x => h('div', {}, h('span', {text: '⏳ ' + x.texto}), h('button', {class: 'btn peq', type: 'button', 'aria-label': 'Quitar de la cola', text: '✕', onclick: () => accion(url(`/cola/${x.id}`), 'DELETE')}))));
}
setInterval(() => { if (vista === 'chat' && !document.hidden) for (const s of document.querySelectorAll('.seg[data-t0]')) s.textContent = `${Math.round((Date.now() - s.dataset.t0) / 1000)} s`; }, 1000);

/* ---------- hoja inferior ---------- */
const hoja = $('hoja');
let hojaPintor = null;
function abrirHoja(titulo, pintor, vivo = false) {
  $('hoja-tit').textContent = titulo; hojaPintor = vivo ? pintor : null;
  $('hoja-cuerpo').replaceChildren(...[pintor()].flat().filter(Boolean));
  if (!hoja.open) hoja.showModal();
}
function pintarHoja() { if (hoja.open && hojaPintor) $('hoja-cuerpo').replaceChildren(...[hojaPintor()].flat().filter(Boolean)); }
$('hoja-x').addEventListener('click', () => hoja.close());
hoja.addEventListener('click', e => { if (e.target === hoja) hoja.close(); });
hoja.addEventListener('close', () => { hojaPintor = null; cerebros.soltar(); agentesUI.soltar(); });

function hojaAgente(id) {
  vibrar();
  abrirHoja(nombre(id), () => {
    const d = S(), a = porId.get(id), ult = [...d.ordenes.values()].reverse().find(o => o.para === id), tools = d.tools.get(id) ?? [];
    return [
      h('p', {class: 'vacio', text: `${a?.modelo ?? ''} · ${(d.est.get(id) ?? 'inactivo').replace('_', ' ')}`}),
      h('h2', {text: 'Última orden'}), h('p', {text: ult ? recortar(ult.texto, 500) : id === director ? 'El director recibe tus mensajes.' : 'Sin órdenes en esta conversación.'}),
      h('h2', {text: 'Herramientas en vivo'}),
      tools.length ? h('ol', {class: 'bitacora'}, ...tools.slice(-8).map(t => h('li', {text: t}))) : h('p', {class: 'vacio', text: 'Nada todavía.'}),
      ult?.cambios?.archivos?.length ? h('button', {class: 'btn', type: 'button', text: `Archivos que tocó (${ult.cambios.archivos.length})`, onclick: () => verDiffCheckpoint(ult.cambios.n)}) : null,
      h('div', {class: 'acciones'},
        h('button', {class: 'btn pri', type: 'button', text: 'Guiar', disabled: pcVivo ? undefined : '', onclick: () => hojaGuiar(id)}),
        ocupada() ? h('button', {class: 'btn peligro', type: 'button', text: 'Detener el turno', onclick: ev => dosToques(ev.currentTarget, 'Toca otra vez: se detienen todos', () => accion(url('/cancelar'), 'POST'))}) : null),
      id !== director && a ? botonApagar(a, () => hoja.close()) : null,
      ult?.final ? h('button', {class: 'btn', type: 'button', text: 'Ver salida completa', onclick: () => abrirHoja(nombre(id), () => [md(ult.final)])}) : null,
    ];
  }, true);
}

/** Lo que cuesta deshacer pide un segundo toque. La hoja del agente se repinta sola, así que la espera se guarda fuera del botón. */
let seguro = 0;
function dosToques(b, aviso, hacer) {
  if (Date.now() - seguro < 4000) { seguro = 0; hacer(); return; }
  seguro = Date.now(); toast(aviso);
}
/** Guiar: el Director recibe la indicación y la aplica; los agentes trabajan a través de él, igual que en el PC. */
function hojaGuiar(id) {
  const sesion = activa, t = h('textarea', {rows: '4', 'aria-label': `Indicación para ${nombre(id)}`, placeholder: 'Por ejemplo: no cambies la base de datos'});
  abrirHoja(`Guiar a ${nombre(id)}`, () => [
    h('p', {class: 'vacio', text: id === director ? 'Lo aplica en la ronda en curso.' : 'El Director se lo hace llegar en la ronda en curso.'}), t,
    h('button', {class: 'btn pri', type: 'button', text: 'Enviar', onclick: async ev => {
      const v = t.value.trim(); if (!v) { t.focus(); return; }
      const b = ev.currentTarget; b.disabled = true;
      const r = await enviar(id === director ? v : `Para ${nombre(id)}: ${v}`, sesion, ocupada() ? 'guiar' : 'encolar');
      if (r) { hoja.close(); toast('Enviado.'); } else { b.disabled = false; if (r === null) toast('Sin conexión con tu PC: no se envió.'); }
    }})]);
  t.focus();
}

/* ---------- apagar y encender agentes ---------- */
async function alternarAgente(a, activo, forzar = false) {
  const r = await accion(`/api/config/puestos/${encodeURIComponent(a.id)}/activo`, 'PUT', {activo, forzar});
  if (r?.status === 409) {
    const j = await r.json().catch(() => ({}));
    if (j.confirmar && confirm(j.error)) return alternarAgente(a, activo, true);
    return;
  }
  if (r?.ok) toast(activo ? `${a.nombre} encendido` : `${a.nombre} apagado`);
}
const botonApagar = (a, despues) => h('button', {class: 'btn', type: 'button', text: a.activo ? `Apagar ${a.nombre}` : `Encender ${a.nombre}`, onclick: async () => { await alternarAgente(a, !a.activo); despues?.(); }});
function pintarEquipoCtl() {
  const cont = $('equipo-ctl'); if (!cont) return;
  if (!agentes.some(a => a.id !== director)) { cont.replaceChildren(h('p', {class: 'vacio', text: 'El director trabaja solo: no hay otros agentes.'})); return; }
  cont.replaceChildren(...agentes.filter(a => a.id !== director).map(a => h('div', {class: 'fila-lista'},
    h('span', {}, a.nombre, h('small', {text: `${a.modelo} · ${a.activo ? 'encendido' : 'apagado'}`})),
    h('button', {class: 'btn peq', type: 'button', text: a.activo ? 'Apagar' : 'Encender', onclick: () => alternarAgente(a, !a.activo)}))));
}

/* ---------- diffs y checkpoints ---------- */
function diffNodo(texto) {
  const lineas = texto.split('\n').slice(0, 3000);
  return h('pre', {class: 'diff'}, ...lineas.map(l => h('span', {class: l.startsWith('@@') || l.startsWith('diff ') ? 'c' : l.startsWith('+') ? 'a' : l.startsWith('-') ? 'b' : '', text: l || ' '})));
}
async function verDiff(titulo, ruta, archivo) {
  const r = await accion(ruta);
  if (r?.ok) { const t = await r.text(); abrirHoja(titulo, () => [archivo ? h('button', {class: 'btn', type: 'button', text: 'Abrir el archivo', onclick: () => { hoja.close(); codigo.abrir(archivo); }}) : null, t.trim() ? diffNodo(t) : h('p', {class: 'vacio', text: 'Sin diferencias.'})]); }
}
const verDiffCheckpoint = n => verDiff(`Cambios de la orden #${n}`, url(`/checkpoints/${n}/diff`));

/** Antes de restaurar, siempre la lista exacta de lo que vuelve atrás. */
async function deshacer(n, modo) {
  const r = await accion(url(`/checkpoints/${n}?modo=${modo}`));
  if (!r?.ok) return;
  const plan = await r.json(), sesion = activa;
  abrirHoja(modo === 'deshacer' ? `Deshacer la orden #${n}` : `Restaurar hasta antes de #${n}`, () => [
    h('p', {text: plan.archivos.length ? 'Estos archivos vuelven atrás:' : 'No hay nada que restaurar.'}),
    h('ol', {class: 'bitacora'}, ...plan.archivos.map(a => h('li', {text: `${a.estado === 'A' ? 'se borra' : 'vuelve'} · ${a.ruta}`}))),
    plan.posteriores?.length ? h('p', {class: 'menos', text: `Ojo: ${plan.posteriores.length} cambiaron después y ese cambio también se pierde.`}) : null,
    plan.archivos.length ? h('button', {class: 'btn peligro', type: 'button', text: 'Confirmar', onclick: async ev => {
      ev.currentTarget.disabled = true;
      const x = await accion(`/api/sesiones/${sesion}/checkpoints/${n}`, 'POST', {modo});
      if (x?.ok) { hoja.close(); toast('Cambios deshechos.'); cargarActividad(); }
    }}) : null,
    h('button', {class: 'btn', type: 'button', text: 'Cancelar', onclick: () => hoja.close()}),
  ]);
}

function pintarBitacora() {
  const l = S().bitacora.slice(-80).reverse();
  $('bitacora').replaceChildren(...(l.length ? l.map(x => h('li', {}, h('time', {text: hora(x.ts)}), h('b', {text: x.quien + ' '}), x.texto)) : [h('li', {class: 'vacio', text: 'Sin actividad todavía.'})]));
}
async function cargarActividad() {
  pintarBitacora();
  const sesion = activa;
  try {
    const [c, p] = await Promise.all([leer(url('/cambios')), leer(url('/checkpoints'))]);
    if (sesion !== activa) return;
    $('cambios').replaceChildren(...(c.cambios.length ? c.cambios.map(x => h('button', {class: 'fila-lista', type: 'button', onclick: () => verDiff(x.ruta, url(`/diff?ruta=${encodeURIComponent(x.ruta)}`), x.ruta)},
      h('span', {text: x.ruta}), h('span', {class: 'vacio', text: x.estado}))) : [h('p', {class: 'vacio', text: c.repo ? 'Sin cambios.' : 'La carpeta no es un repositorio git.'})]));
    $('checkpoints').replaceChildren(...(p.puntos.length ? p.puntos.slice(0, 30).map(x => h('div', {class: 'fila-lista'},
      h('span', {}, `#${x.n} ${recortar(x.texto, 60)}`, h('small', {text: hora(x.ts * 1000)})),
      h('span', {}, h('button', {class: 'btn peq', type: 'button', text: 'Deshacer', onclick: () => deshacer(x.n, 'deshacer')}), ' ', h('button', {class: 'btn peq', type: 'button', text: 'Hasta aquí', onclick: () => deshacer(x.n, 'hasta')}))))
      : [h('p', {class: 'vacio', text: 'Aún no hay checkpoints.'})]));
  } catch { if (vinculado) for (const id of ['cambios', 'checkpoints']) $(id).replaceChildren(sinConexion(cargarActividad)); }
}
/** Estado de error de una sección: dice qué pasó y deja reintentar (nunca una pantalla en blanco). */
function sinConexion(reintentar) {
  return h('div', {}, h('p', {class: 'vacio', role: 'alert', text: 'Sin conexión con tu PC.'}), h('button', {class: 'btn peq', type: 'button', text: 'Reintentar', onclick: reintentar}));
}

/* ---------- control: saldos, PC, sesiones, historial ---------- */
let flujoSis = null, cuentas = [];
function pintarSaldos(d) {
  if (!d.lista.length) { $('saldos').replaceChildren(h('p', {class: 'vacio', text: 'No hay cuentas configuradas. Se agregan en el PC.'})); return; }
  $('saldos').replaceChildren(...d.lista.map(c => {
    const cta = c.proveedor === 'claude' && cuentas.find(x => x.id === c.cuenta_id);
    return h('div', {class: 'saldo'},
      h('header', {}, h('span', {}, h('b', {text: c.nombre}), ' ', h('small', {text: c.proveedor})),
        cta && cuentas.length > 1 && cta.prioridad !== 1 ? h('button', {class: 'btn peq', type: 'button', text: 'Usar primero', onclick: async () => { if ((await accion(`/api/cuentas/${c.cuenta_id}/preferir`, 'POST'))?.ok) { toast('Cuenta preferida cambiada.'); cargarControl(); } }}) : null),
      c.saldo_monetario ? h('small', {text: `Saldo ${c.saldo_monetario.monto.toFixed(2)} ${c.saldo_monetario.moneda}`}) : null,
      ...c.ventanas.map(v => {
        const usado = Math.max(0, Math.min(1, v.usado)), barra = h('i', {'data-n': v.nivel}); barra.style.width = `${usado * 100}%`;
        return h('div', {}, h('small', {text: `${v.etiqueta}: ${Math.round(usado * 100)} %`}), h('div', {class: 'barrita'}, barra));
      }),
      c.ventanas.length ? null : h('small', {text: c.motivo ?? c.estado}));
  }), h('button', {class: 'btn peq', type: 'button', text: 'Refrescar saldos', onclick: () => accion('/api/saldos/refrescar', 'POST')}));
}
function pintarSistema(d) {
  const m = (t, v, s) => h('div', {}, h('small', {text: t}), h('b', {text: v}), h('small', {text: s}));
  const procesos = (d.procesos ?? []).slice(0, 8);
  $('sistema').replaceChildren(h('div', {class: 'metricas'},
    m('CPU', `${Math.round(d.cpu_total)} %`, d.cpu_barras ?? ''), m('RAM', `${Math.round(d.ram.pct)} %`, `${(d.ram.usada / 2 ** 30).toFixed(1)} GB`),
    m('Red ↓', d.red.rx_txt, `↑ ${d.red.tx_txt}`), ...(d.discos ?? []).slice(0, 3).map(x => m(`Disco ${x.montaje}`, `${Math.round(x.pct)} %`, `${x.libre_txt} libres`))),
    ...procesos.map(p => h('div', {class: 'fila-lista'}, h('span', {text: p.nombre ?? p.name ?? String(p.pid)}), h('small', {text: `${Math.round(p.cpu ?? 0)} % · ${p.ram_txt ?? ''}`}))));
}
function sistema(on) {
  flujoSis?.close(); flujoSis = null;
  if (!on || !vinculado) return;
  // El teléfono pide la cadencia; en datos móviles, 5 s como mínimo.
  flujoSis = new EventSource(`/api/sistema/eventos?detalle=1&cada=${cadencia(ajustes, enDatos())}`);
  flujoSis.onmessage = m => { const d = JSON.parse(m.data); if (d.t === 'saldos') pintarSaldos(d); else if (d.t === 'sistema') pintarSistema(d); };
}
async function cargarControl() {
  try {
    const [c, hist, s] = await Promise.all([leer('/api/cuentas'), leer('/api/historial'), leer('/api/sesiones')]);
    cuentas = c.cuentas; sesiones = s; sistema(true); pintarEquipoCtl();
    $('sesiones').replaceChildren(...(sesiones.length ? listaSesiones() : [h('p', {class: 'vacio', text: 'No hay sesiones abiertas. Ábrelas en el PC.'})]));
    const filas = hist.conversaciones;
    $('historial').replaceChildren(...(filas.length ? filas.slice(0, 30).map(f => h('button', {class: 'fila-lista', type: 'button', onclick: () => abrirConversacion(f.id)},
      h('span', {}, f.titulo || '(sin título)', h('small', {text: `${f.carpeta.split(/[\\/]/).pop()} · ${f.mensajes} msj`})), h('span', {class: 'vacio', text: f.abierta ? 'abierta' : ''}))) : [h('p', {class: 'vacio', text: 'Sin conversaciones guardadas.'})]));
  } catch { if (vinculado) for (const id of ['saldos', 'sesiones', 'historial']) $(id).replaceChildren(sinConexion(cargarControl)); }
}
async function abrirConversacion(id) {
  const r = await accion(`/api/historial/${id}/abrir`, 'POST');
  if (!r?.ok) return;
  const d = await r.json();
  sesiones = await leer('/api/sesiones');
  cursor.delete(d.sesion.id); datos.delete(d.sesion.id);
  elegir(d.sesion.id); mostrar('chat');
}
/* ---------- equipos: el teléfono puede tener vinculados el PC y el servidor y pasar de uno a otro ---------- */
let equipos = [];
async function cargarEquipos() {
  try { equipos = (await cap().Lince?.equipos?.())?.equipos ?? []; } catch { equipos = []; }
  const act = equipos.find(e => e.activo), b = $('equipo');
  b.hidden = !act;
  if (act) { b.textContent = act.servidor ? 'Servidor' : 'PC'; b.dataset.e = act.servidor ? 'servidor' : 'pc'; b.setAttribute('aria-label', `Equipo: ${act.servidor ? 'servidor' : act.nombre}. Cambiar de equipo`); }
}
async function cambiarEquipo(e) {
  vibrar(); toast(`Pasando a ${e.servidor ? 'el servidor' : e.nombre}…`);
  try { await cap().Lince.cambiarEquipo({origen: e.origen}); } catch (x) { toast(x?.message || 'No se pudo cambiar de equipo.'); }
}
const filaEquipo = e => h('button', {class: 'fila-lista equipo-fila', type: 'button', 'aria-current': e.activo ? 'true' : undefined, onclick: () => { if (!e.activo) { hoja.close(); cambiarEquipo(e); } }},
  h('span', {}, e.servidor ? 'Servidor' : 'Tu PC', h('small', {text: e.servidor ? 'Trabaja aunque el PC esté apagado' : e.nombre})),
  h('span', {class: 'vacio', text: e.activo ? 'aquí' : 'cambiar'}));
const bloqueEquipos = () => cap().Lince?.agregarEquipo ? [h('h2', {text: 'Equipos'}), ...equipos.map(filaEquipo),
  h('button', {class: 'btn', type: 'button', text: equipos.length > 1 ? 'Vincular otro equipo' : 'Vincular tu PC (o el servidor)', onclick: () => { hoja.close(); cap().Lince.agregarEquipo(); }}),
  h('h2', {text: `Sesiones de ${equipos.find(e => e.activo)?.servidor ? 'el servidor' : 'este equipo'}`})] : [];
const listaSesiones = () => [...bloqueEquipos(), ...sesiones.map(s => h('button', {class: 'fila-lista', type: 'button', onclick: () => { hoja.close(); elegir(s.id); }},
  h('span', {}, s.nombre, h('small', {text: s.carpeta})), h('span', {class: 'vacio', text: s.id === activa ? '●' : ''})))];
$('btn-sesion').addEventListener('click', () => { abrirHoja('Sesiones', listaSesiones, true); cargarEquipos().then(pintarHoja); });
$('equipo').addEventListener('click', () => $('btn-sesion').click());
cargarEquipos();

/* ---------- enviar, borrador y voz ---------- */
const texto = $('texto');
async function enviar(t, sesion, modo) {
  try {
    const r = await api(`/api/sesiones/${sesion}/mensaje`, 'POST', {texto: t, modo});
    if (!r.ok) { toast((await r.text()) || 'No se pudo enviar.'); return false; }
    return true;
  } catch { return null; } // sin red
}
async function guardarBorrador(t) { await kv('borrador', {sesion: activa, texto: t}); toast('Guardado: se enviará cuando tu PC vuelva.'); }
async function enviarBorrador() {
  const b = await kv('borrador');
  if (!b?.texto || !sesiones.some(s => s.id === b.sesion)) return;
  await kv('borrador', null); // antes de enviar: nunca dos veces
  if (await enviar(b.texto, b.sesion, 'encolar')) toast('Se envió lo que dejaste pendiente.'); else await kv('borrador', b);
}
$('componer').addEventListener('submit', async ev => {
  ev.preventDefault();
  const t = texto.value.trim();
  if (!t || !activa) return;
  vibrar(); texto.value = '';
  const r = pcVivo ? await enviar(t, activa, ocupada() ? document.querySelector('input[name=modo]:checked').value : 'encolar') : null;
  if (r === null) await guardarBorrador(t); else if (!r) texto.value = t;
});
$('btn-cancelar').addEventListener('click', () => accion(url('/cancelar'), 'POST'));
$('btn-reintentar').addEventListener('click', latido);

/* Micrófono: mantener pulsado. Voz nativa del teléfono (plugin en el APK; Web Speech en el navegador). */
const mic = $('btn-mic'), nativo = () => cap().SpeechRecognition, Web = window.SpeechRecognition || window.webkitSpeechRecognition;
let grabando = false, rec = null, base = '';
const dictado = t => { texto.value = (base ? base + ' ' : '') + t; };
async function empezarVoz() {
  if (grabando) return;
  grabando = true; base = texto.value.trim(); mic.classList.add('grabando'); vibrar();
  try {
    const n = nativo();
    if (n) {
      const p = await n.requestPermissions();
      if (p.speechRecognition !== 'granted') throw new Error('sin permiso de micrófono');
      if (!grabando) return;
      await n.removeAllListeners();
      await n.addListener('partialResults', r => dictado(r.matches?.[0] ?? ''));
      await n.start({language: ajustes.idioma, partialResults: true, popup: false});
    } else if (Web) {
      rec = new Web(); rec.lang = ajustes.idioma; rec.interimResults = true; rec.continuous = true;
      rec.onresult = e => dictado([...e.results].map(r => r[0].transcript).join(''));
      rec.onerror = e => { toast('Dictado: ' + e.error); pararVoz(); };
      rec.start();
    } else throw new Error('este teléfono no ofrece dictado aquí');
  } catch (e) { toast('Dictado no disponible: ' + e.message); pararVoz(); }
}
function pararVoz() {
  if (!grabando) return;
  grabando = false; mic.classList.remove('grabando');
  nativo()?.stop().catch(() => {}); rec?.stop(); rec = null;
  // Se espera el resultado final del reconocedor antes de enviar.
  if (ajustes.enviarVoz) setTimeout(() => { if (!grabando && texto.value.trim() && texto.value.trim() !== base) $('componer').requestSubmit(); }, 900);
}
mic.addEventListener('pointerdown', e => { e.preventDefault(); mic.setPointerCapture(e.pointerId); empezarVoz(); });
for (const ev of ['pointerup', 'pointercancel']) mic.addEventListener(ev, pararVoz);
mic.addEventListener('keydown', e => { if ((e.key === ' ' || e.key === 'Enter') && !e.repeat) { e.preventDefault(); grabando ? pararVoz() : empezarVoz(); } });
mic.addEventListener('contextmenu', e => e.preventDefault());

/* ---------- navegación ---------- */
const escena = crearEscena($('escena'), hojaAgente, tocarSistema);
window.__escena = escena; // diagnóstico para las pruebas E2E
const agentesUI = crearAgentes({h, md, leer, accion, toast, abrirHoja, repintarHoja: () => pintarHoja(), hoja, vibrar, recortar, contenedor: $('agentes-lista'), globo: $('globo-agentes'), pendientes: $('pendientes-pc'),
  alCambiar: l => { escena.sistemas(l.map(conModelos)); pintarBarraHijos(); }});

/** Los módulos 3D muestran el nombre del modelo, no su id. */
function conModelos(s) {
  const n = id => { const m = modelos.find(x => x.id === id); return m?.etiqueta || m?.nombre || id; };
  return {...s, modelo: n(s.modelo), equipo: s.equipo.map(e => ({...e, modelo: n(e.modelo)}))};
}

/* Encuadre de la cámara: Principal, Todos o un sistema. Tocar el sistema ya encuadrado abre su ficha. Sin WebGL (2D) abre la ficha. */
let encuadre = 'principal';
function encuadrarEn(id) {
  if (!escena.volar(id) && id !== 'principal' && id !== 'todos') { agentesUI.abrirFicha(id); return; }
  encuadre = id; pintarBarraHijos();
}
function tocarSistema(id, entrega = false) { if (encuadre === id || entrega === true) agentesUI.abrirFicha(id); else encuadrarEn(id); }
function pintarBarraHijos() {
  const l = agentesUI.lista, b = $('hijos-barra');
  b.hidden = !l.length || sector !== 'orbes';
  if (!l.length) { encuadre = 'principal'; return; }
  if (encuadre !== 'principal' && encuadre !== 'todos' && !l.some(x => x.id === encuadre)) encuadre = 'principal';
  const chip = (id, texto, estado, alTocar) => h('button', {type: 'button', class: 'chip-enc', 'aria-pressed': String(encuadre === id), 'data-e': estado ?? '', text: texto, onclick: alTocar});
  b.replaceChildren(chip('principal', 'Principal', '', () => encuadrarEn('principal')), chip('todos', 'Todos', '', () => encuadrarEn('todos')),
    ...l.map(s => chip(s.id, s.nombre, s.estado, () => tocarSistema(s.id))));
}
window.__agentes = agentesUI; // diagnóstico para las pruebas E2E
const codigo = crearCodigo({h, api, toast, kv, vibrar, hoja, abrirHoja, sesion: () => activa, pcVivo: () => pcVivo, contenedor: $('v-codigo')});
window.__codigo = codigo;
/** El botón Atrás de Android (lo llama `MainActivity`): cierra lo que esté encima. `false` = no había nada que cerrar. */
window.__atras = () => { if (hoja.open) hoja.close(); else if (!$('sectores').hidden) menuSector(false); else if (codigo.doc || codigo.visto) window.history.back(); else if (vinculado && vista !== 'mapa') mostrar('mapa'); else return false; return true; };
let tSis = 0;
/** Los sistemas cambian a menudo: se agrupa y se vuelve a leer lo que se ve (y el globo de la pestaña). */
function refrescarSistemas() { if (!vinculado || tSis) return; tSis = setTimeout(() => { tSis = 0; agentesUI.refrescar(); }, 500); }
function mostrar(v) {
  vista = v;
  for (const s of document.querySelectorAll('.vista')) s.hidden = s.id !== 'v-' + v;
  const pestaña = v === 'hub' ? 'mapa' : v; // el Hub es la otra cara del Mapa (botón 3D/Hub), no una pestaña
  for (const b of document.querySelectorAll('.tabs button')) {
    if (b.dataset.v === pestaña) b.setAttribute('aria-current', 'page'); else b.removeAttribute('aria-current');
  }
  const bv = $('btn-vista'), enHub = v === 'hub';
  bv.hidden = pestaña !== 'mapa';
  bv.lastChild.textContent = enHub ? '3D' : 'Hub';
  bv.setAttribute('aria-label', enHub ? 'Ver el mapa 3D' : 'Ver el Hub del equipo');
  if (pestaña === 'mapa') try { localStorage.setItem('lince.vista-mapa', v); } catch { /* sin almacenamiento */ }
  verMapas();
  sistema(false);
  if (v === 'agentes') { agentesUI.cargar(); cargarActividad(); }
  if (v === 'codigo') codigo.cargar();
  if (v === 'control') cargarControl();
  pintar();
  if (v === 'chat') setTimeout(() => { $('mensajes').scrollTop = $('mensajes').scrollHeight; }, 90);
}
for (const b of document.querySelectorAll('.tabs button')) b.addEventListener('click', () => mostrar(b.dataset.v === 'mapa' ? (localStorage.getItem('lince.vista-mapa') === 'hub' ? 'hub' : 'mapa') : b.dataset.v));
$('btn-vista').addEventListener('click', () => { vibrar(); mostrar(vista === 'hub' ? 'mapa' : 'hub'); });
/* ---------- sectores: Órbitas y los cerebros (solo lectura). Siempre se abre en Órbitas. ---------- */
let sector = 'orbes';
const cerebros = crearCerebros({lienzo: $('cerebro-lienzo'), buscar: $('cerebro-buscar'), resultados: $('cerebro-resultados'), info: $('cerebro-info')},
  {pedir: leer, sesion: () => activa, agente: id => ({nombre: nombre(id), color: colorDe(id)}), abrir: hojaCerebro});
window.__cerebros = cerebros;
/** Un solo mapa dibujando a la vez, y ninguno fuera de la pestaña o en segundo plano. */
function verMapas() {
  const aLaVista = vista === 'mapa' && !document.hidden && !previa;
  escena.visible(aLaVista && sector === 'orbes');
  cerebros.visible(aLaVista && sector !== 'orbes');
}
function irSector(s) {
  if (s === sector) return;
  sector = s;
  for (const b of $('sectores').querySelectorAll('button')) { b.setAttribute('aria-pressed', String(b.dataset.s === s)); if (b.dataset.s === s) $('sector-nom').textContent = b.textContent; }
  $('escena').hidden = $('pildora').hidden = s !== 'orbes';
  $('cerebro').hidden = s === 'orbes';
  pintarBarraHijos();
  verMapas();
  cerebros.mostrar(s === 'orbes' ? null : s);
}
/** Los sectores van en un menú pequeño arriba a la izquierda: la parte de abajo queda para el mapa y las pestañas. */
function menuSector(abrir = $('sectores').hidden) { $('sectores').hidden = !abrir; $('btn-sector').setAttribute('aria-expanded', String(abrir)); }
$('btn-sector').addEventListener('click', () => menuSector());
for (const b of $('sectores').querySelectorAll('button')) b.addEventListener('click', () => { menuSector(false); irSector(b.dataset.s); });
document.addEventListener('pointerdown', e => { if (!$('sectores').hidden && !e.target.closest('#sectores, #btn-sector')) menuSector(false); });
async function leerItem(x, boton) {
  boton.disabled = true;
  try {
    let nodos;
    if (x.id.startsWith('c:')) {
      const c = await leer(`/api/historial/${encodeURIComponent(x.id.slice(2))}`);
      nodos = c.mensajes.map(m => h('div', {class: `msg ${m.de}`}, h('b', {text: m.de === 'usuario' ? 'Tú' : 'Director'}), h('div', {class: 'md', text: m.texto})));
    } else {
      const r = await api(`/api/movil/nota?sector=${x.sector}&sesion=${encodeURIComponent(activa ?? '')}&id=${encodeURIComponent(x.id)}`);
      if (!r.ok) throw new Error(await r.text());
      nodos = [md((await r.json()).texto)];
    }
    boton.replaceWith(h('div', {class: 'nota-texto'}, ...nodos));
  } catch (e) { boton.disabled = false; toast(String(e.message ?? e).slice(0, 120)); }
}
function hojaCerebro(x) {
  abrirHoja(x.titulo || '(sin título)', () => {
    const conversacion = x.id.startsWith('c:'), fecha = x.fecha ? new Date(x.fecha * 1000).toLocaleDateString('es-CL') : '';
    const lectura = x.id && (conversacion || x.leer) ? h('button', {class: 'btn pri', id: 'btn-leer', type: 'button', text: conversacion ? 'Leer conversación' : 'Leer', onclick: ev => leerItem(x, ev.currentTarget)})
      : x.id ? h('p', {class: 'vacio', text: 'La lectura desde el teléfono está apagada en tu PC.'})
        : x.sector === 'memoria' && x.tipo === 1 ? h('p', {class: 'vacio', text: 'Está fuera de la bóveda: léela en el PC.'}) : null;
    return [h('p', {class: 'vacio', text: [...new Set([x.grupo, x.detalle, fecha])].filter(Boolean).join(' · ')}), lectura,
      ...(x.vecinos.length ? [h('h2', {text: 'Conectado con'}), ...x.vecinos.map(v => h('button', {class: 'fila-lista', type: 'button', text: v.titulo, onclick: () => cerebros.seleccionar(v.i, true)}))] : [])];
  });
}
/* ---------- ajustes (se guardan en el teléfono y aplican al instante) ---------- */
let bateriaBaja = false, previa = null;
const mqReducir = matchMedia('(prefers-reduced-motion: reduce)');
const reducir = () => reduceMovimiento(ajustes.movimiento, mqReducir.matches);
const opcionesMapa = () => ({vista: vistaEfectiva(ajustes.vista, bateriaBaja, ajustes.autoBateria), calidad: ajustes.calidad, velocidad: ajustes.velocidad, etiquetas: ajustes.etiquetas, tamano: ajustes.tamano, pulsos: ajustes.pulsos, rotar: ajustes.rotar, reducir: reducir()});
function aplicar() {
  document.body.classList.toggle('reducir', reducir());
  escena.configurar(opcionesMapa());
  previa?.configurar(opcionesMapa());
  cerebros.configurar({calidad: ajustes.calidad, rotar: ajustes.rotar && !(bateriaBaja && ajustes.autoBateria), reducir: reducir()});
}
mqReducir.addEventListener('change', () => aplicar());
function cambiar(clave, valor) {
  const antes = cadencia(ajustes, enDatos());
  ajustes = normalizar({...ajustes, [clave]: valor});
  localStorage.setItem('lince.ajustes', JSON.stringify(ajustes));
  aplicar();
  if (flujoSis && antes !== cadencia(ajustes, enDatos())) sistema(true);
  if (clave.startsWith('silencio')) empujarAvisos();
}
async function mirarEnergia() {
  let baja = false;
  try {
    if (cap().Lince?.energia) baja = (await cap().Lince.energia()).ahorro;
    else if (navigator.getBattery) { const x = await navigator.getBattery(); baja = !x.charging && x.level <= 0.2; }
  } catch { /* sin dato: se asume que no */ }
  if (baja !== bateriaBaja) { bateriaBaja = baja; aplicar(); }
}
function ponerAgentes() {
  escena.poner(enMapa(), director);
  const d = S();
  for (const a of agentes) escena.estado(a.id, MAPA[d.est.get(a.id)] ?? 'reposo');
}

async function notificar(titulo, cuerpo) {
  if (!ajustes.notificar) return;
  try {
    const n = cap().Lince;
    if (n?.avisar) await n.avisar({titulo, cuerpo});
    else if (globalThis.Notification?.permission === 'granted') await (await navigator.serviceWorker.ready).showNotification(titulo, {body: cuerpo, icon: '/movil/icono-192.png'});
  } catch (e) { console.warn('sin notificación', e); }
}
async function pedirNotificaciones() {
  const n = cap().Lince;
  if (n?.permisoAvisos) return (await n.permisoAvisos()).ok;
  return !!globalThis.Notification && (await Notification.requestPermission()) === 'granted';
}

function panelAjustes() {
  const grupo = (titulo, ...x) => [h('h2', {text: titulo}), ...x];
  const marca = (clave, etiqueta, pedir) => {
    const i = h('input', {type: 'checkbox'}); i.checked = ajustes[clave];
    i.addEventListener('change', async () => { if (i.checked && pedir && !(await pedir())) i.checked = false; cambiar(clave, i.checked); });
    return h('label', {class: 'opcion'}, i, etiqueta);
  };
  // Avisos con la app cerrada: el servicio nativo (foreground service) hace el trabajo; aquí solo se manda el estado.
  const nativo = cap().Lince;
  const estadoAvisos = h('p', {class: 'vacio', id: 'avisos-estado'});
  // Batería: Android puede retrasar los avisos con la pantalla apagada. Se explica aquí y se pide una sola vez, al encender el servicio.
  const bateria = h('div', {class: 'opcion campo', hidden: ''});
  const pintarBateria = async () => {
    const libre = nativo?.bateria ? (await nativo.bateria().catch(() => ({libre: true}))).libre : true;
    bateria.hidden = libre || !ajustes.avisoCerrada;
    if (bateria.hidden) return;
    bateria.replaceChildren(h('small', {text: 'Android puede retrasar los avisos con la pantalla apagada. Permite que Lince use batería sin restricciones.'}),
      h('button', {class: 'btn peq', type: 'button', text: 'Permitir sin restricciones', onclick: async () => { localStorage.setItem('lince.bateria-pedida', '1'); await nativo.pedirBateria().catch(() => {}); }}));
    if (!localStorage.getItem('lince.bateria-pedida')) { localStorage.setItem('lince.bateria-pedida', '1'); nativo.pedirBateria().catch(() => {}); }
  };
  const pintarAvisos = () => {
    estadoAvisos.textContent = !ajustes.avisoCerrada ? 'Detenido: Lince no avisa con la app cerrada.'
      : avisosNativos.vencido ? 'En pausa: Android limita los avisos en segundo plano a 6 h. Vuelve a abrir Lince para reanudarlos.'
        : avisosNativos.corriendo === false && avisosNativos.activo ? 'Arrancando…'
          : 'Vigilando: el aviso llega aunque cierres la app.';
  };
  const marcaAviso = (clave, etiqueta, pedir) => {
    const i = h('input', {type: 'checkbox'}); i.checked = ajustes[clave];
    i.addEventListener('change', async () => {
      if (i.checked && pedir && !(await pedir())) { i.checked = false; return; }
      cambiar(clave, i.checked);
      await empujarAvisos(); pintarAvisos();
      if (clave === 'avisoCerrada') pintarBateria();
    });
    return h('label', {class: 'opcion'}, i, etiqueta);
  };
  const lista = (clave, etiqueta, opciones, convertir = v => v) => {
    const s = h('select', {}, ...opciones.map(([v, t]) => h('option', {value: v, text: t})));
    s.value = String(ajustes[clave]);
    s.addEventListener('change', () => cambiar(clave, convertir(s.value)));
    return h('label', {class: 'opcion campo'}, etiqueta, s);
  };
  const rango = (clave, etiqueta, min, max, paso, ver) => {
    const i = h('input', {type: 'range', min, max, step: paso}), v = h('output', {text: ver(ajustes[clave])});
    i.value = ajustes[clave];
    i.addEventListener('input', () => { cambiar(clave, Number(i.value)); v.textContent = ver(ajustes[clave]); });
    return h('label', {class: 'opcion campo'}, h('span', {}, etiqueta + ' · ', v), i);
  };
  const vistas = VISTAS.map(([v, t, ayuda]) => {
    const i = h('input', {type: 'radio', name: 'vista', value: v}); i.checked = ajustes.vista === v;
    i.addEventListener('change', () => cambiar('vista', v));
    return h('label', {class: 'opcion'}, i, h('span', {}, t, h('small', {text: ayuda})));
  });
  // Calidad gráfica: el número de polígonos sale de la misma tabla que usa el dibujo, y la vista previa se rehace en vivo.
  const nPoli = () => `≈ ${calidadInfo(ajustes.calidad, enMapa().length).poligonos.toLocaleString('es-CL')} polígonos · ${calidadInfo(ajustes.calidad, 0).fps} fps · resolución ×${calidadInfo(ajustes.calidad, 0).pr}`;
  const poli = h('small', {class: 'vacio', id: 'poligonos', text: nPoli()});
  const calidad = h('input', {type: 'range', min: 1, max: 5, step: 1, 'aria-label': 'Calidad gráfica'}), cv = h('output', {text: String(ajustes.calidad)});
  calidad.value = ajustes.calidad;
  calidad.addEventListener('input', () => { cambiar('calidad', Number(calidad.value)); cv.textContent = String(ajustes.calidad); poli.textContent = nPoli(); });
  const barraCalidad = h('label', {class: 'opcion campo'}, h('span', {}, 'Calidad gráfica (1 = mínima, 5 = máxima) · ', cv), calidad, poli);
  const disp = h('div', {}, h('p', {class: 'vacio', text: 'Comprobando…'}));
  const poner = texto => disp.replaceChildren(h('p', {class: 'vacio', text: texto}));
  api('/api/movil/yo').then(async r => {
    if (!r.ok) { poner('Estás en el propio PC: no hay dispositivo vinculado.'); return; }
    const d = await r.json();
    poner(`${d.nombre} · vinculado el ${new Date(d.creado * 1000).toLocaleDateString('es-CL')}`);
    disp.append(h('button', {class: 'btn peligro', type: 'button', text: 'Desvincular este dispositivo', onclick: async ev => {
      const b = ev.currentTarget;
      if (!b.dataset.seguro) { b.dataset.seguro = '1'; b.textContent = 'Toca otra vez para desvincular'; return; }
      if ((await accion('/api/movil/yo', 'DELETE'))?.ok) { hoja.close(); desvinculado(true); }
    }}));
  }).catch(() => poner('Sin conexión con tu PC.'));
  const dirLista = modelos.filter(m => m.puede_dirigir);
  const opcionesDir = (dirLista.length ? dirLista : modelos).map(m => [m.id, `${m.etiqueta || m.nombre} (${m.costo})`]);
  const dirGlobalSel = h('select', {}, ...opcionesDir.map(([v, t]) => h('option', {value: v, text: t})));
  dirGlobalSel.value = directorModelo ?? porId.get(director)?.modelo_id ?? '';
  dirGlobalSel.addEventListener('change', async () => {
    const r = await accion('/api/director/modelo', 'PUT', {modelo_id: dirGlobalSel.value});
    if (r?.ok) { directorModelo = dirGlobalSel.value; toast('Director global actualizado.'); }
  });
  const sesAct = sesiones.find(x => x.id === activa);
  const dirTabSel = h('select', {}, h('option', {value: '', text: 'Seguir al global'}), ...modelos.map(m => h('option', {value: m.id, text: `${m.etiqueta || m.nombre} (${m.costo})`})));
  dirTabSel.value = sesAct?.director_modelo ?? '';
  dirTabSel.addEventListener('change', async () => {
    if (!activa) return;
    const r = await accion(`/api/sesiones/${activa}/director`, 'PUT', {modelo_id: dirTabSel.value || null});
    if (r?.ok) { if (sesAct) sesAct.director_modelo = dirTabSel.value || null; toast('Director de esta pestaña actualizado.'); }
  });
  pintarAvisos();
  leerEstadoAvisos().then(pintarAvisos);
  pintarBateria();
  return [
    ...(modelos.length ? grupo('Director',
      h('label', {class: 'opcion campo'}, 'Director global', dirGlobalSel),
      sesAct ? h('label', {class: 'opcion campo'}, `Solo en «${sesAct.nombre}»`, dirTabSel) : null) : []),
    ...grupo('Vista de orbes', h('div', {class: 'escena previa', id: 'previa', 'aria-label': 'Vista previa del mapa'}), ...vistas, barraCalidad, marca('autoBateria', 'Pasar a 2D plano con el ahorro de batería')),
    ...grupo('Orbes', rango('velocidad', 'Velocidad de órbita', 0, 3, 0.25, v => v === 0 ? 'quietos' : `×${v}`),
      lista('etiquetas', 'Etiquetas', [['siempre', 'Siempre'], ['tocar', 'Al tocar el orbe'], ['nunca', 'Nunca']]),
      rango('tamano', 'Tamaño de etiquetas', 0.8, 1.5, 0.1, v => `${Math.round(v * 100)} %`),
      lista('movimiento', 'Movimiento', [['sistema', 'Seguir al teléfono'], ['animado', 'Siempre animado'], ['reducido', 'Reducido']]),
      marca('pulsos', 'Mostrar pulsos de órdenes'),marca('rotar', 'Rotación automática de cámara (3D)')),
    ...grupo('Datos', lista('telemetria', 'Telemetría del PC', [['2', 'Cada 2 s'], ['5', 'Cada 5 s'], ['10', 'Cada 10 s']], Number), marca('ahorroDatos', 'Ahorro de datos (telemetría de 5 s o más y menos sondeos)')),
    ...grupo('Voz y avisos', lista('idioma', 'Idioma del dictado', [['es-CL', 'Español (Chile)'], ['es-ES', 'Español (España)'], ['es-MX', 'Español (México)'], ['es-US', 'Español (EE. UU.)'], ['en-US', 'Inglés']]),
      marca('enviarVoz', 'Enviar al terminar de hablar'), marca('vibrar', 'Vibración'),
      marca('notificar', 'Notificaciones (con la app abierta)', async () => { const si = await pedirNotificaciones(); if (!si) toast('No se dio permiso para notificaciones.'); return si; })),
    ...grupo('Avisos del PC',
      ...(nativo?.avisosActivar ? [marcaAviso('avisoCerrada', 'Avisar con la app cerrada', pedirNotificaciones), estadoAvisos, bateria] : []),
      marcaAviso('avisarTermino', 'Cuando un agente termina'), marcaAviso('avisarFallo', 'Cuando algo falla'),
      marcaAviso('avisarAprobacion', 'Cuando necesita tu decisión'),
      marcaAviso('avisarPresupuesto', 'Cuando el presupuesto se está agotando'),
      marca('silencio', 'Horario de silencio (llegan sin sonido)'),
      lista('silencioDesde', 'Silencio desde', HORAS.map(x => [x, `${x}:00`]), Number), lista('silencioHasta', 'Silencio hasta', HORAS.map(x => [x, `${x}:00`]), Number)),
    ...grupo('Tu PC', h('p', {class: 'vacio', text: location.origin}),
      cap().Lince ? h('button', {class: 'btn', type: 'button', text: 'Cambiar dirección y opciones de la app', onclick: () => cap().Lince.ajustes()}) : null, disp),
  ];
}
const hojaAjustes = $('hoja');
function abrirAjustes() {
  escena.visible(false); cerebros.visible(false); // un solo mapa dibujando a la vez
  abrirHoja('Ajustes', panelAjustes);
  hojaAjustes.classList.add('alta');
  previa = crearEscena($('previa'), () => {});
  previa.configurar(opcionesMapa()); previa.poner(enMapa(), director); previa.visible(true);
  const demo = agentes.find(a => a.id !== director && a.activo);
  if (!demo) return;
  previa.estado(demo.id, 'activo');
  const reloj = setInterval(() => previa?.pulso(demo.id, Math.random() < 0.5), 1200);
  hojaAjustes.addEventListener('close', () => clearInterval(reloj), {once: true});
}
hojaAjustes.addEventListener('close', () => {
  if (!previa) return;
  previa.destruir(); previa = null; hojaAjustes.classList.remove('alta'); $('hoja-cuerpo').replaceChildren();
  verMapas();
});
for (const id of ['btn-ajustes', 'btn-ajustes-2']) $(id).addEventListener('click', abrirAjustes);

function elegir(id) {
  activa = id; localStorage.setItem('lince.activa', id);
  const s = sesiones.find(x => x.id === id);
  $('sesion-nom').textContent = s?.nombre ?? 'Lince';
  hub.motor.reiniciar(datos.get(id)?.est, s?.nombre);
  ponerAgentes();
  parcialEl = null; conectar(); mostrar(vista);
  if (sector === 'memoria') cerebros.recargar(); // la memoria es de cada pestaña
}

let tCache = 0;
function guardarCache() {
  if (tCache) return;
  tCache = setTimeout(() => {
    tCache = 0;
    if (!activa || !pcVivo) return;
    const d = S();
    kv('cache', {agentes, director, sesiones, activa, chat: d.chat.slice(-60), bitacora: d.bitacora.slice(-80)});
  }, 1500);
}

async function arrancar() {
  try {
    const [a, s] = await Promise.all([leer('/api/agentes'), leer('/api/sesiones')]);
    agentes = a.agentes; modelos = a.modelos ?? []; director = a.director; directorModelo = a.director_modelo ?? null; porId = new Map(a.agentes.map(x => [x.id, x]));
    hub.motor.equipo(agentes, director);
    sesiones = s; pc(true);
    agentesUI.cargar(); // el globo de «esperan tu OK»
    const previa = activa ?? localStorage.getItem('lince.activa');
    elegir(sesiones.some(x => x.id === previa) ? previa : sesiones[0]?.id);
    enviarBorrador();
  } catch (e) {
    if (!vinculado) return;
    console.warn('sin PC', e); pc(false); conexion('rojo', 'PC desconectado');
    const c = await kv('cache');
    if (c && !activa) {
      ({agentes, director, sesiones, activa} = c); porId = new Map(agentes.map(x => [x.id, x]));
      const d = S(); d.chat = c.chat; d.bitacora = c.bitacora;
      for (const x of d.chat) { if (x.k === 'orden') { d.ordenes.set(x.id, x); x.t1 ??= x.t0; } x.v = 0; }
      $('sesion-nom').textContent = sesiones.find(x => x.id === activa)?.nombre ?? 'Lince';
      ponerAgentes(); mostrar('chat');
    }
  }
}

// En segundo plano: sin WebGL, sin flujos y sin sondeo. Al volver, se pide solo lo perdido.
document.addEventListener('visibilitychange', () => {
  verMapas();
  if (document.hidden) { flujo?.close(); flujoSis?.close(); clearTimeout(latiendo); pararVoz(); }
  else { mirarEnergia(); if (pcVivo) { conectar(); if (vista === 'control') sistema(true); } latido(); }
});

navigator.serviceWorker?.register('/movil/sw.js', {scope: '/movil'}).catch(e => console.warn('sin service worker', e));
aplicar();
mirarEnergia(); setInterval(mirarEnergia, 60000);
escena.visible(true);
await arrancar();
abrirAviso();
empujarAvisos(); // el servicio nativo queda con los interruptores de esta página
latido();
