/* Lista accesible de notas (v19.5): una tabla plana sobre el mapa 3D para filtrar, ordenar y abrir notas sin salir
   del cerebro. No es modal: la constelación sigue viva detrás. Todo se pinta con clases (CSP: sin estilos inline). */

const LIMITE = 100; // filas máximas en el DOM
const SIN_TILDES = /[\u0300-\u036f]/g;
const norm = t => String(t ?? '').normalize('NFD').replace(SIN_TILDES, '').toLowerCase();

let contador = 0; // instancias abiertas: ids únicos para aria-describedby
const COLUMNAS = [['titulo', 'Título'], ['carpeta', 'Carpeta'], ['modificada', 'Modificada'], ['enlaces', 'Enlaces']];
const ALIAS = {titulo: 'titulo', ruta: 'carpeta', carpeta: 'carpeta', mtime: 'modificada', modificada: 'modificada', enlace: 'enlaces', enlaces: 'enlaces'};

const cuantosEnlaces = n => Array.isArray(n?.enlaces) ? n.enlaces.length : Number.isFinite(Number(n?.enlaces)) ? Math.max(0, Number(n.enlaces)) : 0;
const segundos = n => Number.isFinite(Number(n?.mtime)) ? Number(n.mtime) : 0;
const CLAVE = {
  titulo: n => norm(n?.titulo ?? n?.ruta ?? ''),
  carpeta: n => norm(n?.ruta ?? ''),
  modificada: n => segundos(n),
  enlaces: n => cuantosEnlaces(n),
};
const pajar = n => norm([n?.titulo, n?.ruta, n?.proyecto].filter(Boolean).join(' '));

/** Compara por la columna elegida; el desempate (título y ruta) va siempre ascendente para que el orden sea estable. */
function comparar(a, b, columna, asc) {
  const clave = CLAVE[columna] ?? CLAVE.titulo, va = clave(a), vb = clave(b);
  let c = typeof va === 'number' ? va - vb : va < vb ? -1 : va > vb ? 1 : 0;
  if (!asc) c = -c;
  if (c) return c;
  const ta = norm(a?.titulo ?? '') + '\u0000' + norm(a?.ruta ?? '');
  const tb = norm(b?.titulo ?? '') + '\u0000' + norm(b?.ruta ?? '');
  return ta < tb ? -1 : ta > tb ? 1 : 0;
}

/**
 * Filtra por título, ruta o proyecto (sin tildes ni mayúsculas; todas las palabras deben aparecer) y ordena por
 * `columna` («titulo», «carpeta», «modificada» o «enlaces»). Es pura: no toca el DOM y no muta `notas`.
 */
export function filtrarYOrdenar(notas, texto = '', columna = 'titulo', asc = true) {
  const origen = Array.isArray(notas) ? notas : [];
  const col = ALIAS[columna] ?? 'titulo';
  const agujas = norm(texto).split(/\s+/).filter(Boolean);
  const lista = agujas.length
    ? origen.filter(n => { const p = pajar(n); return agujas.every(a => p.includes(a)); })
    : origen.slice();
  return lista.sort((a, b) => comparar(a, b, col, asc !== false));
}

/**
 * Abre la lista sobre `#mapa3d`. `h` es el helper del proyecto, `notas` los objetos de la bóveda,
 * `elegir(nota)` la muestra en el 3D y `leer(nota)` abre el documento. Devuelve `{cerrar()}`.
 */
export function abrirLista({h, notas = [], elegir, leer, alCerrar} = {}) {
  if (typeof h !== 'function' || typeof document === 'undefined') return {cerrar() {}};
  const anfitrion = document.getElementById('mapa3d') ?? document.body;
  const previo = document.activeElement;
  const datos = (Array.isArray(notas) ? notas : []).filter(n => n && typeof n === 'object');
  const estado = {texto: '', columna: 'titulo', asc: true, pagina: 0, activa: 0};
  let visibles = [], abierta = true;

  const idAyuda = `lista3d-ayuda-${++contador}`;
  const fecha = seg => {
    const ms = Number(seg) * 1000, d = new Date(ms);
    if (!Number.isFinite(ms) || ms <= 0 || Number.isNaN(d.getTime())) return {texto: '—', iso: null};
    return {texto: d.toLocaleString('es-CL', {day: '2-digit', month: '2-digit', year: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false}), iso: d.toISOString()};
  };

  /* ---------- estructura ---------- */
  const filtro = h('input', {type: 'search', class: 'lista3d-filtro', placeholder: 'Filtrar por título, ruta o proyecto', 'aria-label': 'Filtrar notas', autocomplete: 'off', spellcheck: 'false'});
  const cerrarBtn = h('button', {type: 'button', class: 'lista3d-x', 'aria-label': 'Cerrar la lista', title: 'Cerrar (Esc)', text: '×'});
  const thead = h('thead');
  const filaCab = h('tr');
  for (const [clave, texto] of COLUMNAS) {
    filaCab.append(h('th', {scope: 'col', 'data-col': clave, 'aria-sort': 'none'},
      h('button', {type: 'button', class: 'lista3d-orden', title: `Ordenar por ${texto}`, text: texto, onclick: () => ordenar(clave)})));
  }
  thead.append(filaCab);
  const cuerpo = h('tbody', {class: 'lista3d-cuerpo'});
  const tabla = h('table', {class: 'lista3d-tabla'},
    h('caption', {class: 'sr', text: 'Notas de la bóveda'}),
    h('colgroup', {}, ...COLUMNAS.map(([clave]) => h('col', {class: `lista3d-col-${clave}`}))),
    thead, cuerpo);
  const cuenta = h('span', {class: 'lista3d-cuenta', 'aria-live': 'polite'});
  const antes = h('button', {type: 'button', class: 'lista3d-pag', text: 'Anterior'});
  const siguiente = h('button', {type: 'button', class: 'lista3d-pag', text: 'Siguiente'});
  const ayuda = h('p', {class: 'lista3d-ayuda', id: idAyuda, text: '↑↓ moverse · Enter mostrar en el 3D · Mayús+Enter abrir el documento · Esc cerrar'});
  const caja = h('section', {class: 'lista3d', role: 'dialog', 'aria-label': 'Lista de notas', 'aria-describedby': idAyuda},
    h('header', {class: 'lista3d-cab'}, h('h2', {class: 'lista3d-titulo', text: 'Notas'}), filtro, cerrarBtn),
    h('div', {class: 'lista3d-marco'}, tabla),
    ayuda,
    h('footer', {class: 'lista3d-pie'}, antes, cuenta, siguiente));

  /* ---------- filas ---------- */
  function fila(n, i) {
    const f = fecha(n.mtime), activa = i === estado.activa;
    const tr = h('tr', {class: 'lista3d-fila' + (activa ? ' lista3d-activa' : ''), tabindex: activa ? '0' : '-1', 'data-i': String(i)},
      h('td', {class: 'lista3d-celda-titulo'}, h('span', {class: 'lista3d-nota', text: String(n.titulo ?? '') || String(n.ruta ?? '') || '(sin título)'})),
      h('td', {class: 'lista3d-celda-carpeta', title: [n.proyecto, n.ruta].filter(Boolean).join(' — ') || 'Sin carpeta'},
        h('span', {class: 'lista3d-ruta', text: String(n.ruta ?? '') || '—'})),
      h('td', {class: 'lista3d-celda-fecha'}, h('time', f.iso ? {class: 'lista3d-fecha', datetime: f.iso, text: f.texto} : {class: 'lista3d-fecha', text: f.texto})),
      h('td', {class: 'lista3d-celda-enlaces'}, h('span', {class: 'lista3d-enlaces', text: String(cuantosEnlaces(n))})));
    tr.addEventListener('click', ev => {
      if (ev.target.closest('button, a, input, select, textarea')) return;
      estado.activa = i; marcar(tr); tr.focus();
      elegir?.(n);
    });
    tr.addEventListener('dblclick', () => leer?.(n));
    return tr;
  }

  function marcar(tr) {
    for (const otra of cuerpo.querySelectorAll('tr[data-i]')) {
      const sel = otra === tr;
      otra.classList.toggle('lista3d-activa', sel);
      otra.setAttribute('tabindex', sel ? '0' : '-1');
    }
  }

  function enfocar(i) {
    const tr = cuerpo.querySelector(`tr[data-i="${i}"]`);
    if (tr) { marcar(tr); tr.focus(); }
  }

  function mover(dir) {
    if (!visibles.length) return;
    const destino = Math.max(0, Math.min(visibles.length - 1, estado.activa + dir));
    estado.activa = destino;
    const pagina = Math.floor(destino / LIMITE);
    if (pagina !== estado.pagina) { estado.pagina = pagina; pintar(); }
    enfocar(destino);
  }

  function irA(i) {
    if (!visibles.length) return;
    estado.activa = Math.max(0, Math.min(visibles.length - 1, i));
    const pagina = Math.floor(estado.activa / LIMITE);
    if (pagina !== estado.pagina) { estado.pagina = pagina; pintar(); }
    enfocar(estado.activa);
  }

  function ordenar(clave) {
    if (estado.columna === clave) estado.asc = !estado.asc;
    else { estado.columna = clave; estado.asc = true; }
    estado.pagina = 0; estado.activa = 0;
    pintar();
  }

  function marcarCabeceras() {
    for (const th of thead.querySelectorAll('th[data-col]')) {
      const activa = th.getAttribute('data-col') === estado.columna;
      th.setAttribute('aria-sort', activa ? (estado.asc ? 'ascending' : 'descending') : 'none');
      th.querySelector('.lista3d-orden')?.setAttribute('data-orden', activa ? (estado.asc ? 'asc' : 'desc') : '');
    }
  }

  /* ---------- pintado ---------- */
  function pintar() {
    visibles = filtrarYOrdenar(datos, estado.texto, estado.columna, estado.asc);
    const total = visibles.length, paginas = Math.max(1, Math.ceil(total / LIMITE));
    estado.pagina = Math.max(0, Math.min(estado.pagina, paginas - 1));
    estado.activa = Math.max(0, Math.min(estado.activa, Math.max(0, total - 1)));
    if (total && Math.floor(estado.activa / LIMITE) !== estado.pagina) estado.pagina = Math.floor(estado.activa / LIMITE);
    const desde = estado.pagina * LIMITE, hasta = Math.min(desde + LIMITE, total);
    cuerpo.replaceChildren();
    if (!total) cuerpo.append(h('tr', {class: 'lista3d-vacio'}, h('td', {colspan: '4', text: 'No hay notas que coincidan con el filtro.'})));
    else for (let i = desde; i < hasta; i++) cuerpo.append(fila(visibles[i], i));
    marcarCabeceras();
    antes.disabled = estado.pagina === 0;
    siguiente.disabled = estado.pagina >= paginas - 1;
    cuenta.textContent = total
      ? `${(desde + 1).toLocaleString('es-CL')}-${hasta.toLocaleString('es-CL')} de ${total.toLocaleString('es-CL')}`
      : '0 de 0';
  }

  /* ---------- eventos ---------- */
  filtro.addEventListener('input', () => {
    estado.texto = filtro.value; estado.pagina = 0; estado.activa = 0;
    pintar();
  });
  // Desde el filtro: flecha abajo baja a la primera fila y Enter la elige.
  filtro.addEventListener('keydown', ev => {
    if (!visibles.length || (ev.key !== 'ArrowDown' && ev.key !== 'Enter')) return;
    ev.preventDefault(); ev.stopPropagation();
    if (ev.key === 'ArrowDown') irA(0);
    else if (ev.shiftKey) leer?.(visibles[0]); else elegir?.(visibles[0]);
  });
  cuerpo.addEventListener('keydown', ev => {
    const tr = ev.target.closest?.('tr[data-i]');
    if (!tr) return;
    if (ev.key === 'ArrowDown' || ev.key === 'ArrowUp') {
      ev.preventDefault(); ev.stopPropagation();
      mover(ev.key === 'ArrowDown' ? 1 : -1);
    } else if (ev.key === 'Home' || ev.key === 'End') {
      ev.preventDefault(); ev.stopPropagation();
      irA(ev.key === 'Home' ? 0 : visibles.length - 1);
    } else if (ev.key === 'Enter') {
      ev.preventDefault(); ev.stopPropagation();
      const n = visibles[Number(tr.getAttribute('data-i'))];
      if (!n) return;
      if (ev.shiftKey) leer?.(n); else elegir?.(n);
    }
  });
  caja.addEventListener('keydown', ev => {
    if (ev.key === 'Escape') { ev.preventDefault(); ev.stopPropagation(); cerrar(); }
  });
  antes.addEventListener('click', () => {
    if (estado.pagina === 0) return;
    estado.pagina--; estado.activa = estado.pagina * LIMITE;
    pintar();
  });
  siguiente.addEventListener('click', () => {
    const paginas = Math.max(1, Math.ceil(visibles.length / LIMITE));
    if (estado.pagina >= paginas - 1) return;
    estado.pagina++; estado.activa = estado.pagina * LIMITE;
    pintar();
  });

  function cerrar() {
    if (!abierta) return;
    abierta = false;
    caja.remove();
    if (previo?.isConnected && typeof previo.focus === 'function') previo.focus();
    alCerrar?.();
  }
  cerrarBtn.addEventListener('click', cerrar);

  anfitrion.append(caja);
  pintar();
  filtro.focus();
  return {cerrar};
}
