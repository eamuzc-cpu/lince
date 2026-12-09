/* Notas de la bóveda en el chat: al escribir «@texto» aparece una lista con las notas que coinciden y al elegir se
   inserta «@[[Título]]». El servidor solo manda títulos y rutas; la nota completa no viaja al Director: el extracto se
   arma en Rust (src/notas_chat.rs). Todo lo que llega se pinta con textContent: nada de innerHTML. */

let secuencia = 0;

/** h mínimo por si el llamador no pasa el suyo (el de lince.js hace lo mismo). */
function nodo(tag, props = {}, ...hijos) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === 'class') e.className = v;
    else if (k === 'text') e.textContent = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else e.setAttribute(k, v);
  }
  e.append(...hijos);
  return e;
}

/**
 * Autocompleta notas al escribir `@` en el chat.
 * @param {HTMLTextAreaElement} campo textarea del mensaje.
 * @param {(q: string) => Promise<{indexando: boolean, notas: Array<{titulo: string, ruta: string}>}>} buscar
 * @param {(tag: string, props?: object, ...kids: Node[]) => HTMLElement} [h]
 * @returns {{abierto: () => boolean, cerrar: () => void}}
 */
export function notasEnChat({campo, buscar, h} = {}) {
  if (!campo || typeof buscar !== 'function') throw new TypeError('notasEnChat necesita {campo, buscar}');
  const crear = typeof h === 'function' ? h : nodo;
  const idLista = `notas-lista-${++secuencia}`;

  let lista = null;     // panel visible (nodo) o null
  let notas = [];       // resultados de la última consulta vigente
  let sel = 0;          // opción elegida con las flechas
  let consulta = '';    // texto tras la @
  let desde = 0;        // índice de la @ que se reemplaza
  let hasta = 0;        // índice del cursor al abrir la consulta
  let turno = 0;        // descarta respuestas viejas
  let indexando = false;
  let esperando = false;

  /** La @ en la que está el cursor, si va seguida de texto y empieza palabra. */
  function contexto() {
    if (typeof campo.selectionStart !== 'number') return null;
    const pos = campo.selectionStart;
    const antes = campo.value.slice(0, pos);
    const i = antes.lastIndexOf('@');
    if (i < 0) return null;
    if (i > 0 && !/\s/.test(antes[i - 1])) return null;
    const q = antes.slice(i + 1);
    if (!q || /[\s@\[\]]/.test(q)) return null;
    return {desde: i, hasta: pos, q};
  }

  function recolocar() {
    if (lista) colocar();
  }

  /** Encima del textarea, con el mismo ancho. */
  function colocar() {
    if (!lista) return;
    const r = campo.getBoundingClientRect();
    lista.style.left = `${Math.round(r.left)}px`;
    lista.style.width = `${Math.max(180, Math.round(r.width))}px`;
    lista.style.top = `${Math.max(8, Math.round(r.top - lista.offsetHeight - 6))}px`;
  }

  function pintar() {
    if (!lista) return;
    const estado = indexando || esperando;
    if (!estado && !notas.length) {
      cerrar();
      return;
    }
    const hijos = [];
    if (estado) hijos.push(crear('div', {class: 'notas-estado', role: 'presentation', text: 'indexando…'}));
    if (notas.length) {
      sel = ((sel % notas.length) + notas.length) % notas.length;
      notas.forEach((n, i) => {
        hijos.push(crear('div', {
          class: 'notas-opcion',
          role: 'option',
          id: `${idLista}-${i}`,
          'aria-selected': i === sel ? 'true' : 'false',
          onmousedown: ev => {
            ev.preventDefault(); // no se pierde el foco del textarea
            elegir(i);
          },
        }, crear('span', {class: 'notas-titulo', text: String(n.titulo ?? '')}),
           crear('span', {class: 'notas-ruta', text: String(n.ruta ?? '')})));
      });
    }
    lista.replaceChildren(...hijos);
    if (notas.length) campo.setAttribute('aria-activedescendant', `${idLista}-${sel}`);
    else campo.removeAttribute('aria-activedescendant');
    colocar();
    lista.querySelector('[aria-selected="true"]')?.scrollIntoView({block: 'nearest'});
  }

  function abrir() {
    if (lista) return;
    lista = crear('div', {class: 'notas-lista', role: 'listbox', id: idLista});
    lista.setAttribute('aria-label', 'notas de la bóveda');
    document.body.append(lista);
    campo.setAttribute('aria-autocomplete', 'list');
    campo.setAttribute('aria-controls', idLista);
    campo.setAttribute('aria-expanded', 'true');
    addEventListener('scroll', recolocar, true);
    addEventListener('resize', recolocar);
    pintar();
  }

  function cerrar() {
    turno++;
    esperando = false;
    indexando = false;
    notas = [];
    sel = 0;
    if (lista) lista.remove();
    lista = null;
    campo.removeAttribute('aria-activedescendant');
    campo.setAttribute('aria-expanded', 'false');
    removeEventListener('scroll', recolocar, true);
    removeEventListener('resize', recolocar);
  }

  function elegir(i) {
    const n = notas[i];
    if (!n) return;
    // Un título con corchetes o saltos rompería la mención: se aplana.
    const titulo = String(n.titulo ?? '').replace(/[[\]\r\n]+/g, ' ').replace(/\s+/g, ' ').trim();
    if (!titulo) {
      cerrar();
      return;
    }
    const ins = `@[[${titulo}]]`;
    const ini = Math.min(desde, campo.value.length);
    const fin = Math.min(hasta, campo.value.length);
    if (typeof campo.setRangeText === 'function') campo.setRangeText(ins, ini, fin, 'end');
    else {
      campo.value = campo.value.slice(0, ini) + ins + campo.value.slice(fin);
      const pos = ini + ins.length;
      campo.setSelectionRange?.(pos, pos);
    }
    cerrar();
    campo.dispatchEvent(new Event('input', {bubbles: true}));
    campo.focus();
  }

  function alEscribir() {
    const c = contexto();
    if (!c) {
      cerrar();
      return;
    }
    desde = c.desde;
    hasta = c.hasta;
    consulta = c.q;
    const mio = ++turno;
    esperando = true;
    if (!lista) abrir();
    else pintar();
    let p;
    try {
      p = buscar(consulta);
    } catch {
      p = Promise.reject(new Error('búsqueda fallida'));
    }
    Promise.resolve(p).then(r => {
      if (mio !== turno) return;
      esperando = false;
      indexando = Boolean(r && r.indexando);
      notas = Array.isArray(r?.notas) ? r.notas.filter(n => n && typeof n.titulo === 'string') : [];
      sel = 0;
      if (lista) pintar();
    }, () => {
      if (mio !== turno) return;
      esperando = false;
      indexando = false;
      notas = [];
      sel = 0;
      if (lista) pintar();
    });
  }

  function alTeclear(ev) {
    if (!lista) return;
    if (ev.key === 'Escape') {
      ev.preventDefault();
      ev.stopImmediatePropagation();
      cerrar();
      return;
    }
    if (ev.isComposing || ev.ctrlKey || ev.metaKey || ev.altKey) return;
    if (!notas.length) return;
    if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') {
      ev.preventDefault();
      sel += ev.key === 'ArrowDown' ? 1 : -1;
      pintar();
      return;
    }
    if (ev.key === 'Enter' || (ev.key === 'Tab' && !ev.shiftKey)) {
      ev.preventDefault();
      ev.stopImmediatePropagation();
      elegir(sel);
    }
  }

  function alClicFuera(ev) {
    if (!lista) return;
    if (lista.contains(ev.target) || ev.target === campo) return;
    cerrar();
  }

  campo.addEventListener('input', alEscribir);
  campo.addEventListener('click', alEscribir);
  campo.addEventListener('keydown', alTeclear);
  document.addEventListener('mousedown', alClicFuera, true);

  return {abierto: () => Boolean(lista), cerrar};
}
