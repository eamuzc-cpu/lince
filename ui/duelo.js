/* Duelo de modelos: la misma petición corta a dos modelos gratis en paralelo. Resultados en dos columnas y el usuario
   aplica el que prefiera. Todo lo que llega del servidor se pinta con textContent: nada de innerHTML. */

const MAX = 2000;
/** @param {{pedir: Function, url: (s: string) => string, h: Function, avisar: (t: string) => void}} deps */
export function crearDuelo({pedir, url, h, avisar} = {}) {
  let dl = null, raiz = '', id = null, aplicado = false, reloj = 0;
  let campo = null, selA = null, selB = null, estado = null, cols = null, boton = null;
  const json = r => r.json().catch(() => ({}));
  const fallar = t => { estado.textContent = String(t); avisar(String(t)); };
  function soltar() {
    if (!dl) return;
    clearInterval(reloj); reloj = 0;
    if (id && !aplicado) pedir(`${raiz}/duelo/${id}`, 'DELETE').catch(() => {});
    const d = dl; dl = null; id = null; aplicado = false;
    d.close(); d.remove();
  }
  /** Si los dos selects quedan con el mismo modelo, mueve el otro al primero libre. */
  const distintos = cual => {
    const otro = cual === selA ? selB : selA;
    if (!otro || cual.value !== otro.value) return;
    const alt = [...otro.options].find(o => o.value !== cual.value);
    if (alt) otro.value = alt.value;
  };
  async function cargar() {
    const r = await pedir(`${raiz}/duelo`), datos = await json(r);
    if (!dl) return;
    if (!r.ok || datos.error) { boton.disabled = true; return fallar(datos.error || `No se pudo cargar la lista (${r.status}).`); }
    const modelos = (Array.isArray(datos.modelos) ? datos.modelos : []).filter(m => m && m.id != null);
    for (const m of modelos) {
      const nom = String(m.nombre ?? m.id);
      selA.append(h('option', {value: String(m.id), text: nom}));
      selB.append(h('option', {value: String(m.id), text: nom}));
    }
    if (modelos.length < 2) { estado.textContent = 'Necesitas dos modelos gratis que puedan editar.'; boton.disabled = true; return; }
    selB.value = String(modelos[1].id);
    estado.textContent = 'Elige dos modelos y compite.';
  }
  /** Una línea del diff: verde si empieza por +, roja si empieza por -, normal en otro caso. */
  const linea = l => {
    const clase = /^(\+\+\+|---) /.test(l) ? '' : l.startsWith('+') ? 'duelo-mas' : l.startsWith('-') ? 'duelo-menos' : '';
    return h('span', clase ? {class: clase} : {}, l);
  };
  /** Una columna con nombre, segundos, archivos, texto y diff. El botón se apaga si falló o no hay diff. */
  function columna(r, i) {
    const ok = Boolean(r?.ok), diff = String(r?.diff ?? ''), seg = Math.round(Number(r?.segundos ?? 0));
    const nombre = String(r?.nombre ?? r?.modelo ?? 'modelo');
    const arch = Array.isArray(r?.archivos) ? r.archivos.map(String).filter(Boolean) : [];
    const pre = h('pre', {class: 'duelo-diff', 'aria-label': 'diff'});
    diff.split('\n').forEach((l, k) => { if (k) pre.append('\n'); pre.append(linea(l)); });
    const aplicar = h('button', {type: 'button', class: 'duelo-bot', text: 'Aplicar este'});
    aplicar.disabled = !ok || !diff.trim();
    aplicar.addEventListener('click', () => aplicarEste(i, aplicar));
    return h('section', {class: 'duelo-col', 'aria-label': `resultado de ${nombre}`},
      h('h3', {class: 'duelo-nom', text: nombre}),
      h('p', {class: 'duelo-meta', text: ok ? `${seg} s · listo` : `${seg} s · falló: ${String(r?.motivo ?? 'sin motivo')}`}),
      ...(arch.length ? [h('p', {class: 'duelo-arch', text: `archivos: ${arch.join(', ')}`})] : []),
      ...(r?.texto ? [h('pre', {class: 'duelo-texto', text: String(r.texto)})] : []),
      ...(diff.trim() ? [pre] : []), aplicar);
  }
  const pintar = datos => {
    const lista = Array.isArray(datos?.resultados) ? datos.resultados : [];
    cols.replaceChildren(...lista.map(columna));
  };
  async function aplicarEste(indice, boton) {
    if (!id) return;
    boton.disabled = true;
    const r = await pedir(`${raiz}/duelo/${id}/aplicar`, 'POST', {indice}), datos = await json(r);
    if (!dl) return;
    if (!r.ok || datos.error) { boton.disabled = false; return fallar(datos.error || `No se pudo aplicar (${r.status}).`); }
    aplicado = true;
    const avisos = Array.isArray(datos.avisos) ? datos.avisos.map(String).filter(Boolean) : [];
    avisar(avisos.length ? avisos.join(' · ') : 'Duelo aplicado.');
    soltar();
  }
  async function competir() {
    const pedido = campo.value.trim();
    if (!pedido) { avisar('Escribe la petición del duelo.'); campo.focus(); return; }
    if (pedido.length > MAX) return avisar(`La petición pasa de ${MAX} caracteres.`);
    if (!selA.value || !selB.value || selA.value === selB.value) return avisar('Elige dos modelos distintos.');
    if (id && !aplicado) { pedir(`${raiz}/duelo/${id}`, 'DELETE').catch(() => {}); id = null; }
    aplicado = false;
    cols.replaceChildren();
    boton.disabled = true; campo.readOnly = true; selA.disabled = true; selB.disabled = true;
    const t0 = Date.now();
    estado.textContent = 'Compitiendo… 0 s';
    clearInterval(reloj);
    reloj = setInterval(() => { if (dl) estado.textContent = `Compitiendo… ${Math.round((Date.now() - t0) / 1000)} s`; }, 1000);
    const r = await pedir(`${raiz}/duelo`, 'POST', {pedido, modelos: [selA.value, selB.value]}), datos = await json(r);
    if (!dl) return;
    clearInterval(reloj); reloj = 0;
    boton.disabled = false; campo.readOnly = false; selA.disabled = false; selB.disabled = false;
    if (!r.ok || datos.error) return fallar(datos.error || `Falló el duelo (${r.status}).`);
    id = datos.id ?? null;
    estado.textContent = `Listo en ${Math.round((Date.now() - t0) / 1000)} s: elige una columna.`;
    pintar(datos);
  }
  function abrir(textoInicial = '') {
    if (dl) return;
    raiz = url(''); id = null; aplicado = false;
    campo = h('textarea', {class: 'duelo-pedido', maxlength: String(MAX), 'aria-label': 'Petición del duelo', placeholder: 'Petición corta para los dos modelos…'});
    campo.value = String(textoInicial ?? '').slice(0, MAX);
    selA = h('select', {class: 'duelo-sel', 'aria-label': 'Primer modelo', onchange: () => distintos(selA)});
    selB = h('select', {class: 'duelo-sel', 'aria-label': 'Segundo modelo', onchange: () => distintos(selB)});
    estado = h('p', {class: 'duelo-estado', role: 'status', 'aria-live': 'polite', text: 'Cargando modelos…'});
    cols = h('div', {class: 'duelo-cols'});
    boton = h('button', {type: 'button', class: 'duelo-bot', text: 'Competir', onclick: competir});
    dl = h('dialog', {class: 'duelo', 'aria-label': 'Duelo de modelos'},
      h('header', {class: 'duelo-cab'},
        h('h2', {class: 'duelo-tit', text: 'Duelo de modelos'}),
        h('p', {class: 'duelo-nota', text: 'La misma petición a dos modelos gratis. Después eliges cuál aplicar.'})),
      h('div', {class: 'duelo-cuerpo'},
        campo,
        h('div', {class: 'duelo-fila'},
          h('label', {class: 'duelo-campo'}, 'Modelo A', selA),
          h('label', {class: 'duelo-campo'}, 'Modelo B', selB),
          boton,
          h('button', {type: 'button', class: 'duelo-bot', text: 'Cerrar', onclick: soltar})),
        estado, cols));
    dl.addEventListener('cancel', ev => { ev.preventDefault(); soltar(); });
    document.body.append(dl);
    dl.showModal();
    campo.focus();
    cargar();
  }
  return {abrir};
}
