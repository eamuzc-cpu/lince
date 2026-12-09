/* Markdown del chat. Es el ÚNICO sitio de la UI que usa innerHTML, y siempre pasando por DOMPurify.
   El texto viene de agentes (dato hostil): el HTML crudo se muestra como texto y no se permiten imágenes (una URL
   de imagen sacaría datos fuera), ni id/class/style (podrían suplantar elementos de la propia UI). */
import {marked} from '/vendor/marked.js';
import DOMPurify from '/vendor/purify.js';

const esc = t => t.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
marked.use({gfm: true, breaks: true, renderer: {html: ({text}) => esc(text)}});

DOMPurify.addHook('afterSanitizeAttributes', n => {
  if (n.tagName !== 'A') return;
  if (!/^(https?|mailto):/i.test(n.getAttribute('href') ?? '')) { n.removeAttribute('href'); return; }
  n.setAttribute('target', '_blank'); n.setAttribute('rel', 'noopener noreferrer');
});

const LIMPIEZA = {
  ALLOWED_TAGS: ['h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'p', 'br', 'hr', 'strong', 'em', 'del', 'code', 'pre', 'blockquote', 'ul', 'ol', 'li', 'a', 'table', 'thead', 'tbody', 'tr', 'th', 'td'],
  ALLOWED_ATTR: ['href', 'title', 'start', 'align'],
};

function envolver(el, clase) {
  const caja = document.createElement('div'); caja.className = clase;
  el.replaceWith(caja); caja.append(el);
  return caja;
}

/** El check del botón «copiar»: un trazo que se dibuja (la animación vive en el CSS, así «Reducido» la apaga). */
function check() {
  const NS = 'http://www.w3.org/2000/svg', s = document.createElementNS(NS, 'svg'), p = document.createElementNS(NS, 'path');
  s.setAttribute('viewBox', '0 0 16 16'); s.setAttribute('class', 'md-ok'); s.setAttribute('aria-hidden', 'true');
  p.setAttribute('d', 'M3 8.6l3.1 3.1L13 4.8'); p.setAttribute('pathLength', '1'); s.append(p);
  return s;
}

/** Devuelve un <div class="md"> con `texto` renderizado. `animar`: acaba de escribirse en vivo, así que los bloques de código reciben un barrido de luz. */
export function md(texto, animar = false) {
  const d = document.createElement('div');
  d.className = 'md';
  d.innerHTML = DOMPurify.sanitize(marked.parse(String(texto ?? '')), LIMPIEZA);
  for (const t of d.querySelectorAll('table')) envolver(t, 'md-tabla');
  for (const pre of d.querySelectorAll('pre')) {
    const b = document.createElement('button');
    b.type = 'button'; b.className = 'md-copiar'; b.textContent = 'copiar';
    b.addEventListener('click', async ev => {
      ev.stopPropagation();
      try { await navigator.clipboard.writeText(pre.textContent); b.replaceChildren('copiado', check()); } catch { b.textContent = 'no se pudo'; }
      setTimeout(() => { b.textContent = 'copiar'; }, 1500);
    });
    const caja = envolver(pre, 'md-codigo'); caja.append(b);
    if (animar) caja.classList.add('barrido');
  }
  return d;
}
