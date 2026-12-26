/** Cuadro «Actividad» del chat: qué hace ahora cada sistema hijo (plan, cada agente y su bitácora), para seguir su trabajo. */
const FASES = {corriendo: 'trabajando', espera: 'espera tu aprobación', pausado: 'en pausa', interrumpido: 'interrumpido', listo: 'listo'};
const ESTADOS = {pensando: 'pensando', trabajando: 'trabajando', esperando: 'esperando turno', necesita_ayuda: 'necesita ayuda', fallo: 'falló', inactivo: 'libre'};
const OCUPADO = new Set(['pensando', 'trabajando', 'esperando']);

function hace(ms) {
  const s = Math.max(0, Math.round((Date.now() - ms) / 1000));
  return s < 60 ? `hace ${s} s` : s < 3600 ? `hace ${Math.round(s / 60)} min` : `hace ${Math.round(s / 3600)} h`;
}
function el(tag, props = {}, ...hijos) {
  const n = Object.assign(document.createElement(tag), props);
  for (const x of hijos) if (x != null) n.append(x);
  return n;
}

/** `caja`: la sección; `visto()`: id del sistema que se está mirando (o null); los nombres de modelo salen de la misma respuesta. */
export function crearActividad(caja, {visto}) {
  const abiertos = new Set(), cerrados = new Set();
  let tm = 0, modelos = {};
  const nombreModelo = id => modelos[id] ?? id ?? '—';

  function agente(s, id, nombre, modelo) {
    const a = s.actividad?.[id] ?? {};
    const est = a.estado ?? 'inactivo';
    const fila = el('li', {className: 'act-ag' + (OCUPADO.has(est) ? ' ocupado' : '')},
      el('div', {className: 'act-ag-cab'},
        el('strong', {textContent: nombre}),
        el('span', {className: 'act-mod', textContent: nombreModelo(modelo)}),
        el('span', {className: 'act-est e-' + est, textContent: ESTADOS[est] ?? est}),
        a.desde ? el('span', {className: 'act-t', textContent: hace(a.desde)}) : null));
    if (a.orden) fila.append(el('div', {className: 'act-orden', textContent: '▸ ' + a.orden, title: a.orden}));
    if (a.ultimo) fila.append(el('div', {className: 'act-ult', textContent: `${a.ultimo}${a.ultimo_ts ? ' · ' + hace(a.ultimo_ts) : ''}`}));
    return fila;
  }

  function sistema(s) {
    const p = s.presupuesto ?? {};
    const min = Math.round((s.activo_ms ?? 0) / 60000), tok = ((s.tokens ?? 0) / 1e6).toFixed(1);
    const d = el('details', {className: 'act-sis f-' + s.fase, open: abiertos.has(s.id) || (!cerrados.has(s.id) && s.id === visto())});
    d.addEventListener('toggle', () => { (d.open ? abiertos : cerrados).add(s.id); (d.open ? cerrados : abiertos).delete(s.id); });
    d.append(el('summary', {},
      el('strong', {textContent: s.nombre}),
      el('span', {className: 'act-fase', textContent: FASES[s.fase] ?? s.fase}),
      el('span', {className: 'act-num', textContent: `${min}${p.minutos ? '/' + p.minutos : ''} min · ${tok}${p.tokens ? '/' + (p.tokens / 1e6).toFixed(0) : ''} M tokens · ${s.turnos ?? 0} rondas`})));
    if (s.motivo) d.append(el('p', {className: 'act-motivo', textContent: s.motivo}));
    if (s.plan) {
      const ul = el('ul', {className: 'act-plan', ariaLabel: 'Plan del director'});
      for (const l of s.plan.split('\n').map(x => x.trim()).filter(Boolean).slice(0, 12)) {
        const k = l.startsWith('✓') ? 'hecho' : l.startsWith('▸') ? 'curso' : l.startsWith('○') ? 'falta' : '';
        ul.append(el('li', {className: k, textContent: l}));
      }
      d.append(el('h4', {textContent: 'Plan'}), ul);
    } else if (s.fase === 'corriendo') d.append(el('p', {className: 'act-motivo', textContent: 'El director aún no publica su plan (aparece con su próximo mensaje).'}));
    const ags = el('ul', {className: 'act-ags'});
    ags.append(agente(s, 'sis-' + s.id, 'Director', s.modelo)); // en su sesión el director es «sis-<id>»
    for (const sub of s.equipo ?? []) ags.append(agente(s, sub.id, sub.nombre, sub.modelo));
    d.append(el('h4', {textContent: 'Equipo'}), ags);
    const bit = (s.bitacora ?? []).slice(-8);
    if (bit.length) {
      const ul = el('ul', {className: 'act-bit'});
      for (const l of bit) ul.append(el('li', {textContent: l}));
      d.append(el('h4', {textContent: 'Últimos pasos'}), ul);
    }
    return d;
  }

  async function cargar() {
    clearTimeout(tm);
    let lista = [];
    try { const r = await (await fetch('/api/sistemas')).json(); lista = r.sistemas ?? []; modelos = Object.fromEntries((r.modelos ?? []).map(m => [m.id, m.nombre])); } catch { /* Lince se está cerrando */ }
    const v = visto();
    const ver = lista.filter(s => s.fase === 'corriendo' || s.fase === 'espera' || s.id === v);
    caja.replaceChildren(...(ver.length ? [el('h3', {textContent: 'Actividad'}), ...ver.map(sistema)] : []));
    caja.hidden = !ver.length;
    tm = setTimeout(cargar, ver.some(s => s.fase === 'corriendo') ? 3000 : 10000);
  }
  cargar();
  return {cargar};
}
