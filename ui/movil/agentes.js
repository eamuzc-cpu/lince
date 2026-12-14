/* La pestaña «Agentes»: los sistemas hijos, su estado y los pocos controles que se permiten desde el teléfono. Lo puro
   (ordenar, acciones, textos) se prueba con `node --test`; el resto recibe de movil.js lo que necesita. */
export const ESTADOS = {trabajando: 'Trabajando', aprobacion: 'Espera tu OK', pausado: 'Pausado', error: 'Error', listo: 'Listo', inactivo: 'Inactivo'};
const ORDEN = ['aprobacion', 'error', 'trabajando', 'pausado', 'listo', 'inactivo'];

/** Primero lo que te necesita (entrega por aprobar, fallos), luego lo que trabaja. */
export const ordenar = lista => [...lista].sort((a, b) => ORDEN.indexOf(a.estado) - ORDEN.indexOf(b.estado) || String(a.nombre).localeCompare(String(b.nombre)));

/** Cuántos sistemas esperan una decisión (el globo de la pestaña). */
export const esperanOk = lista => lista.filter(s => s.estado === 'aprobacion').length;

export const miles = n => n >= 1e6 ? `${(n / 1e6).toFixed(1)} M` : n >= 1e3 ? `${Math.round(n / 1e3)} k` : String(Math.round(n || 0));

/** «turnos 3/10 · 12 k/200 k tokens · 4/30 min». Un límite en 0 es «sin límite» y no se muestra. */
export function gasto(s) {
  const p = s.presupuesto, partes = [];
  if (p?.turnos) partes.push(`${s.turnos}/${p.turnos} turnos`); else if (s.turnos) partes.push(`${s.turnos} turnos`);
  if (p?.tokens) partes.push(`${miles(s.tokens)}/${miles(p.tokens)} tokens`); else if (s.tokens) partes.push(`${miles(s.tokens)} tokens`);
  const min = Math.round((s.activo_ms || 0) / 60000);
  if (p?.minutos) partes.push(`${min}/${p.minutos} min`); else if (min) partes.push(`${min} min`);
  return partes.join(' · ');
}

/** Pasa de «gastado» a la fracción más alta (0–1) para pintar la barra; sin límites, null. */
export function fraccion(s) {
  const p = s.presupuesto; if (!p) return null;
  const f = [p.turnos && s.turnos / p.turnos, p.tokens && s.tokens / p.tokens, p.minutos && (s.activo_ms || 0) / 60000 / p.minutos].filter(x => typeof x === 'number' && Number.isFinite(x));
  return f.length ? Math.max(0, Math.min(1, Math.max(...f))) : null;
}

/** Los botones de la ficha según su estado. `confirmar`: pide un segundo toque. Revertir y eliminar no existen aquí. */
export function acciones(s) {
  switch (s.estado) {
    case 'trabajando': return [{accion: 'pausar', texto: 'Pausar'}, {accion: 'apagar', texto: 'Apagar', peligro: true}];
    case 'pausado': case 'error': return [{accion: 'reanudar', texto: 'Reanudar', pri: true}, {accion: 'apagar', texto: 'Apagar', peligro: true}];
    case 'aprobacion': return [{accion: 'aprobar', texto: 'Aprobar e integrar', pri: true, confirmar: true}, {accion: 'rechazar', texto: 'Rechazar', peligro: true, confirmar: true}];
    case 'listo': return s.importado ? [] : [{accion: 'reanudar', texto: 'Reanudar', pri: true}];
    default: return [];
  }
}

/** Qué cuadro de texto lleva la ficha para «hablar» con el sistema: tarea (importados) o nota de rumbo al reanudar. */
export function charla(s) {
  if (s.importado && ['listo', 'inactivo', 'pausado', 'error'].includes(s.estado)) return {accion: 'tarea', campo: 'tarea', texto: 'Enviar tarea', ayuda: 'Se ejecuta en su carpeta, con su presupuesto.'};
  if (!s.importado && ['pausado', 'error'].includes(s.estado)) return {accion: 'reanudar', campo: 'nota', texto: 'Reanudar con una nota', ayuda: 'Una corrección de rumbo que lee al reanudar.'};
  return null;
}

/** «3 archivos · +40 −12». */
export function resumenArchivos(e) {
  const a = e?.archivos ?? [], mas = a.reduce((t, x) => t + (x.mas || 0), 0), menos = a.reduce((t, x) => t + (x.menos || 0), 0);
  return a.length ? `${a.length} ${a.length === 1 ? 'archivo' : 'archivos'} · +${mas} −${menos}` : 'Sin archivos cambiados';
}

/** Lo que el PC pide confirmar (un 409 `{confirmar}`): se anota para recordarlo en «Esperan tu OK en el PC». */
export const pendientePC = (nombre, motivo, ts = Date.now()) => ({nombre: String(nombre).slice(0, 60), motivo: String(motivo).slice(0, 200), ts});

/** Agrega sin repetir (mismo sistema y motivo) y se queda con las últimas 20. */
export function sumarPendiente(lista, p) {
  return [...lista.filter(x => !(x.nombre === p.nombre && x.motivo === p.motivo)), p].slice(-20);
}

/**
 * La pestaña. `d`: {h, leer, accion, toast, abrirHoja, repintarHoja, hoja, vibrar, recortar, contenedor, aviso, globo, pendientes}.
 * Nada de HTML ajeno: todo texto entra por `h` (textContent).
 */
export function crearAgentes(d) {
  const {h} = d;
  let lista = [], cargado = false, error = '', fichaId = null, ficha = null, confirmando = null, relojFicha = 0;
  let pend = (() => { try { return JSON.parse(localStorage.getItem('lince.pendientesPC')) ?? []; } catch { return []; } })();
  const guardarPend = () => { try { localStorage.setItem('lince.pendientesPC', JSON.stringify(pend)); } catch { /* sin almacenamiento */ } };

  const chip = e => h('span', {class: `chip ${e}`, text: ESTADOS[e] ?? e});

  function tarjeta(s) {
    const f = fraccion(s);
    const barra = f === null ? null : h('div', {class: 'barrita'}, (() => { const i = h('i', {'data-n': f > 0.9 ? 'berm' : f > 0.7 ? 'ambar' : 'ok'}); i.style.width = `${Math.round(f * 100)}%`; return i; })());
    return h('button', {class: 'tarjeta-sis', type: 'button', onclick: () => abrirFicha(s.id)},
      h('header', {}, h('b', {text: s.nombre}), chip(s.estado)),
      s.rol ? h('p', {class: 'rol', text: d.recortar(s.rol, 110)}) : null,
      gasto(s) ? h('small', {text: gasto(s)}) : null,
      barra,
      s.ultimo ? h('p', {class: 'ultimo', text: d.recortar(s.ultimo, 140)}) : null);
  }

  function pintar() {
    const c = d.contenedor;
    if (!cargado && !error) { c.replaceChildren(h('p', {class: 'vacio', text: 'Cargando…'})); }
    else if (error && !lista.length) {
      c.replaceChildren(h('p', {class: 'vacio', role: 'alert', text: error}), h('button', {class: 'btn', type: 'button', text: 'Reintentar', onclick: () => cargar()}));
    } else if (!lista.length) {
      c.replaceChildren(h('p', {class: 'vacio', text: 'Todavía no hay sistemas. Se crean desde el director en el PC: aquí los verás trabajar.'}));
    } else c.replaceChildren(...(error ? [h('p', {class: 'vacio', role: 'alert', text: `${error} Ves lo último guardado.`})] : []), ...ordenar(lista).map(tarjeta));
    const n = esperanOk(lista);
    d.globo.textContent = n ? String(n) : ''; d.globo.hidden = !n;
    pintarPend();
    d.alCambiar?.(lista); // el observatorio dibuja los mismos sistemas
  }

  function pintarPend() {
    d.pendientes.replaceChildren(...(pend.length ? pend.map((p, i) => h('div', {class: 'fila-lista'},
      h('span', {}, p.nombre, h('small', {text: p.motivo})),
      h('button', {class: 'btn peq', type: 'button', text: 'Quitar', onclick: () => { pend.splice(i, 1); guardarPend(); pintarPend(); }})))
      : [h('p', {class: 'vacio', text: 'Nada pendiente. Los comandos nuevos solo se aprueban en el PC.'})]));
  }

  async function cargar() {
    try { lista = (await d.leer('/api/movil/sistemas')).sistemas ?? []; error = ''; cargado = true; }
    catch (e) { if (e.message === 'sin vincular') return; error = 'Sin conexión con tu PC.'; cargado = true; }
    pintar();
  }

  /* ----- ficha ----- */
  const sis = () => ficha ?? lista.find(x => x.id === fichaId);

  function contenidoFicha() {
    const s = sis(); if (!s) return [h('p', {class: 'vacio', text: 'Este sistema ya no existe.'})];
    const out = [h('div', {class: 'fila'}, chip(s.estado), h('small', {text: gasto(s) || 'Sin gasto todavía'})), s.motivo ? h('p', {class: 'vacio', text: s.motivo}) : null];
    if (s.entrega) {
      const e = s.entrega;
      out.push(h('h2', {text: 'Entrega'}), h('p', {text: e.resumen || 'Sin resumen.'}), h('small', {class: 'vacio', text: resumenArchivos(e)}),
        ...e.archivos.slice(0, 30).map(a => h('div', {class: 'fila-lista'}, h('span', {text: a.ruta}), h('small', {text: `+${a.mas} −${a.menos}`}))),
        h('small', {class: 'vacio', text: e.con_evidencia ? `Evidencia: ${e.evidencia}` : 'Sin evidencia de tests.'}));
    }
    const acc = acciones(s);
    if (acc.length) {
      out.push(h('div', {class: 'acciones'}, ...acc.map(a => {
        const segundo = confirmando === a.accion;
        return h('button', {class: `btn ${a.pri || segundo ? 'pri' : ''} ${a.peligro ? 'peligro' : ''}`, type: 'button', text: segundo ? (a.accion === 'aprobar' ? 'Sí, aprobar e integrar' : 'Sí, rechazar') : a.texto, onclick: () => ejecutar(s, a)});
      })));
      if (confirmando) out.push(h('small', {class: 'vacio', text: confirmando === 'aprobar' ? 'Integra los cambios en tu proyecto. Toca de nuevo para confirmar.' : 'La entrega se descarta (los archivos se quedan como están). Toca de nuevo para confirmar.'}));
    }
    const ch = charla(s);
    if (ch) {
      const campo = h('textarea', {rows: '3', maxlength: '1000', placeholder: ch.ayuda, 'aria-label': ch.texto});
      campo.value = borrador;
      campo.addEventListener('input', () => { borrador = campo.value; });
      out.push(h('h2', {text: 'Hablar con él'}), campo, h('button', {class: 'btn', type: 'button', text: ch.texto, onclick: () => ejecutar(s, {accion: ch.accion}, ch.campo)}));
    }
    // B6: los informes guardados (lo más nuevo arriba); se despliegan con su texto completo y sus links.
    if (s.informes?.length) {
      out.push(h('h2', {text: 'Informes'}), ...s.informes.map(x => {
        const m = /^---\n([\s\S]*?)\n---\n?/.exec(x.texto ?? ''), cab = {};
        for (const l of (m?.[1] ?? '').split('\n')) { const i = l.indexOf(':'); if (i > 0) cab[l.slice(0, i).trim()] = l.slice(i + 1).trim(); }
        const det = h('details', {class: 'informe'}, h('summary', {text: `${cab.fecha ?? x.archivo}${cab.decision ? ' · ' + cab.decision : ''}`}));
        const llenar = () => { if (det.open && det.childElementCount === 1) det.append(d.md ? d.md(x.texto.slice(m?.[0].length ?? 0)) : h('p', {text: x.texto})); };
        // La ficha se repinta con cada evento: el informe que estás leyendo sigue abierto.
        det.open = informesAbiertos.has(x.archivo); llenar();
        det.addEventListener('toggle', () => { det.open ? informesAbiertos.add(x.archivo) : informesAbiertos.delete(x.archivo); llenar(); });
        return det;
      }));
    }
    out.push(h('h2', {text: 'Subagentes'}), s.equipo.length ? h('div', {}, ...s.equipo.map(x => h('div', {class: 'fila-lista'}, h('span', {}, x.nombre, h('small', {text: x.rol})), h('small', {text: x.detenido ? 'detenido' : ''}))))
      : h('p', {class: 'vacio', text: 'Trabaja solo.'}));
    out.push(h('h2', {text: 'Bitácora'}), s.bitacora?.length ? h('ol', {class: 'bitacora'}, ...s.bitacora.map(b => h('li', {text: b}))) : h('p', {class: 'vacio', text: 'Sin movimientos todavía.'}));
    out.push(h('small', {class: 'vacio', text: 'Revertir, eliminar y aprobar comandos nuevos se hacen en el PC.'}));
    return out;
  }

  let borrador = '';
  const informesAbiertos = new Set();
  async function abrirFicha(id) {
    d.vibrar(); fichaId = id; ficha = null; confirmando = null; borrador = '';
    d.abrirHoja(lista.find(x => x.id === id)?.nombre ?? 'Sistema', contenidoFicha, true);
    const tic = async () => {
      if (!d.hoja.open || fichaId !== id) { clearInterval(relojFicha); relojFicha = 0; return; }
      try { ficha = await d.leer(`/api/movil/sistemas/${encodeURIComponent(id)}`); error = ''; } catch (e) { if (e.message === 'sin vincular') return; ficha ??= lista.find(x => x.id === id) ?? null; }
      d.repintarHoja();
    };
    clearInterval(relojFicha); await tic(); relojFicha = setInterval(tic, 4000);
  }

  async function ejecutar(s, a, campo) {
    if (a.confirmar && confirmando !== a.accion) { confirmando = a.accion; d.repintarHoja(); return; }
    const cuerpo = {};
    if (a.confirmar) cuerpo.confirmar = true;
    if (campo) {
      const t = borrador.trim();
      if (!t) { d.toast('Escribe algo primero.'); return; }
      cuerpo[campo] = t;
    }
    confirmando = null;
    const r = await d.accion(`/api/movil/sistemas/${encodeURIComponent(s.id)}/${a.accion}`, 'POST', cuerpo);
    if (!r) return;
    if (r.status === 409) {
      const j = await r.json().catch(() => ({}));
      if (j.confirmar) {
        pend = sumarPendiente(pend, pendientePC(s.nombre, j.confirmar)); guardarPend(); pintarPend();
        d.toast('Hay que confirmarlo en el PC: lo dejé en «Esperan tu OK».');
      } else d.toast('El PC no pudo hacerlo ahora.');
    } else if (r.ok) { d.toast('Listo.'); borrador = ''; }
    await Promise.all([cargar(), fichaId === s.id ? abrirRefresco(s.id) : null]);
  }
  async function abrirRefresco(id) { try { ficha = await d.leer(`/api/movil/sistemas/${encodeURIComponent(id)}`); } catch { /* se queda la anterior */ } d.repintarHoja(); }

  /** Un evento `sistemas` del PC o una acción propia: se vuelve a leer lo que se ve. */
  const refrescar = () => { cargar(); if (fichaId && d.hoja.open) abrirRefresco(fichaId); };
  const soltar = () => { clearInterval(relojFicha); relojFicha = 0; fichaId = null; };

  pintarPend();
  return {cargar, pintar, refrescar, soltar, abrirFicha, get lista() { return lista; }};
}
