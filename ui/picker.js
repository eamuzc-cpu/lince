/* Picker de Lince. El proxy lo inyecta ANTES de los scripts de la página, envuelto en (function(PADRE){...})(origen de Lince).
   Habla con Lince solo por postMessage y solo con el origen exacto PADRE (en ambos sentidos). */
'use strict';
if (window.parent === window || window.__linceP) return;
window.__linceP = 1;

const K_SELS = '__lince_sels', K_MODO = '__lince_modo';
const IDS = ['data-testid', 'data-test', 'data-cy', 'data-qa'];
const ESTILOS = ['color', 'background-color', 'font-family', 'font-size', 'font-weight', 'line-height', 'letter-spacing', 'text-align', 'padding', 'margin',
  'gap', 'border', 'border-radius', 'display', 'flex-direction', 'justify-content', 'align-items', 'grid-template-columns', 'width', 'height', 'opacity',
  'box-shadow', 'position', 'overflow', 'text-transform'];
let modo = false, hover = null, sels = [], pendiente = false, perdidoTimer = 0, restaurando = false;

const enviar = m => { try { window.parent.postMessage(Object.assign({lince: 1}, m), PADRE); } catch (e) { /* sin padre: nada que hacer */ } };
const almacen = {
  leer(k) { try { return JSON.parse(sessionStorage.getItem(k)); } catch (e) { return null; } },
  poner(k, v) { try { sessionStorage.setItem(k, JSON.stringify(v)); } catch (e) { /* sin sessionStorage */ } },
};
try { navigator.serviceWorker && navigator.serviceWorker.getRegistrations().then(rs => rs.forEach(r => r.unregister())); } catch (e) { /* idem */ }

/* ---------- selector CSS único y estable ---------- */
const esc = s => (window.CSS && CSS.escape) ? CSS.escape(s) : String(s).replace(/[^\w-]/g, '\\$&');
const raro = v => v.length > 28 || /\d{3,}/.test(v) || /[:\[\]()%.\/]/.test(v) ||
  /^(css|sc|jsx|svelte|astro|emotion|chakra|styled|_)[-_]?/i.test(v) && /[A-Za-z]*\d|[a-z][A-Z]/.test(v) || /[_-][A-Za-z0-9]{6,}$/.test(v) && /\d/.test(v);
const unico = (s, el) => { try { const r = document.querySelectorAll(s); return r.length === 1 && r[0] === el; } catch (e) { return false; } };
function ancla(n) {
  for (const a of IDS) { const v = n.getAttribute(a); if (v) return '[' + a + '="' + v.replace(/(["\\])/g, '\\$1') + '"]'; }
  if (n.id && !raro(n.id)) return '#' + esc(n.id);
  return null;
}
function selector(el) {
  if (el === document.documentElement) return 'html';
  if (el === document.body) return 'body';
  const a0 = ancla(el); if (a0 && unico(a0, el)) return a0;
  const partes = []; let n = el;
  while (n && n.nodeType === 1 && n !== document.documentElement) {
    const a = n !== el ? ancla(n) : null;
    if (a) { partes.unshift(a); const s = partes.join(' > '); if (unico(s, el)) return s; break; }
    let p = n.tagName.toLowerCase();
    const cls = [...n.classList].filter(c => !raro(c)).slice(0, 2);
    if (cls.length) p += '.' + cls.map(esc).join('.');
    const pad = n.parentElement;
    if (pad) {
      const mismos = [...pad.children].filter(c => c.tagName === n.tagName);
      if (mismos.filter(c => c.matches(p)).length > 1) p += ':nth-of-type(' + (mismos.indexOf(n) + 1) + ')';
    }
    partes.unshift(p);
    const s = partes.join(' > '); if (unico(s, el)) return s;
    n = pad;
  }
  const ruta = []; n = el; // último recurso: camino completo por nth-of-type
  while (n && n.nodeType === 1 && n !== document.documentElement) {
    const t = n.tagName.toLowerCase(), pad = n.parentElement;
    const i = pad ? [...pad.children].filter(c => c.tagName === n.tagName).indexOf(n) + 1 : 1;
    ruta.unshift(t + ':nth-of-type(' + i + ')'); n = pad;
  }
  return 'html > ' + ruta.join(' > ');
}
window.__lince_selector = selector;

/* ---------- información del elemento ---------- */
function compuesto(cs, p) {
  let v = cs.getPropertyValue(p);
  if (v) return v;
  const lado = (a, s) => cs.getPropertyValue(a + '-' + s);
  if (p === 'padding' || p === 'margin') return ['top', 'right', 'bottom', 'left'].map(s => lado(p, s)).join(' ');
  if (p === 'border-radius') return ['top-left', 'top-right', 'bottom-right', 'bottom-left'].map(s => cs.getPropertyValue('border-' + s + '-radius')).join(' ');
  if (p === 'border') return [cs.borderTopWidth, cs.borderTopStyle, cs.borderTopColor].join(' ');
  return '';
}
function pista(el) {
  const attrs = ['data-lince-src', 'data-source', 'data-source-file', 'data-inspector-relative-path'];
  let n = el;
  for (let i = 0; n && n.nodeType === 1 && i < 6; i++, n = n.parentElement) {
    for (const a of attrs) { const v = n.getAttribute(a); if (v) return a + '=' + v + ' (en <' + n.tagName.toLowerCase() + '>)'; }
  }
  try {
    const k = Object.keys(el).find(x => x.startsWith('__reactFiber$'));
    for (let f = k && el[k], i = 0; f && i < 12; f = f.return, i++) {
      const s = f._debugSource; if (s && s.fileName) return 'react: ' + s.fileName + ':' + s.lineNumber;
    }
    const vf = el.__vueParentComponent && el.__vueParentComponent.type && el.__vueParentComponent.type.__file;
    if (vf) return 'vue: ' + vf;
  } catch (e) { /* sin pista del framework */ }
  return '';
}
function info(el, sel) {
  const r = el.getBoundingClientRect(), cs = getComputedStyle(el), estilos = {};
  for (const p of ESTILOS) { const v = compuesto(cs, p); if (v) estilos[p] = v; }
  return {selector: sel, tag: el.tagName.toLowerCase(), html: (el.outerHTML || '').slice(0, 4000), texto: (el.innerText || el.textContent || '').trim().slice(0, 300),
    caja: [r.x, r.y, r.width, r.height].map(Math.round), estilos, pista: pista(el)};
}
const nombre = el => el.tagName.toLowerCase() + (el.id ? '#' + el.id : '') + [...el.classList].slice(0, 2).map(c => '.' + c).join('');

/* ---------- overlay (shadow root cerrado: no ensucia el DOM observado ni hereda estilos) ---------- */
const host = document.createElement('div');
host.id = '__lince-overlay';
host.style.cssText = 'all:initial;position:fixed;inset:0;pointer-events:none;z-index:2147483647';
const sombra = host.attachShadow({mode: 'closed'});
const estilo = document.createElement('style');
estilo.textContent = 'div{position:absolute;box-sizing:border-box;pointer-events:none}.eti{font:11px/1.3 ui-monospace,Consolas,monospace;background:#14181A;color:#EAE6DF;border:1px solid #E59A38;padding:2px 6px;white-space:nowrap;border-radius:3px}';
sombra.append(estilo);
const montar = () => { if (!host.isConnected && document.documentElement) document.documentElement.append(host); };
montar();

function caja(r, color, borde) {
  const d = document.createElement('div');
  d.style.cssText = 'left:' + r.x + 'px;top:' + r.y + 'px;width:' + Math.max(0, r.w) + 'px;height:' + Math.max(0, r.h) + 'px;background:' + color + (borde ? ';outline:' + borde : '');
  sombra.append(d); return d;
}
function etiqueta(texto, x, y, arriba) {
  const d = document.createElement('div'); d.className = 'eti'; d.textContent = texto;
  d.style.left = Math.max(2, Math.min(x, innerWidth - 220)) + 'px'; d.style.top = (arriba && y > 24 ? y - 22 : y + 4) + 'px'; sombra.append(d);
}
function pintarCapas(el) {
  const r = el.getBoundingClientRect(), cs = getComputedStyle(el), n = p => parseFloat(cs.getPropertyValue(p)) || 0;
  const m = {t: n('margin-top'), r: n('margin-right'), b: n('margin-bottom'), l: n('margin-left')};
  const b = {t: n('border-top-width'), r: n('border-right-width'), b: n('border-bottom-width'), l: n('border-left-width')};
  const p = {t: n('padding-top'), r: n('padding-right'), b: n('padding-bottom'), l: n('padding-left')};
  caja({x: r.x - m.l, y: r.y - m.t, w: r.width + m.l + m.r, h: r.height + m.t + m.b}, 'rgba(246,178,107,.40)');
  caja({x: r.x, y: r.y, w: r.width, h: r.height}, 'rgba(255,229,153,.45)');
  caja({x: r.x + b.l, y: r.y + b.t, w: r.width - b.l - b.r, h: r.height - b.t - b.b}, 'rgba(147,196,125,.45)');
  caja({x: r.x + b.l + p.l, y: r.y + b.t + p.t, w: r.width - b.l - b.r - p.l - p.r, h: r.height - b.t - b.b - p.t - p.b}, 'rgba(111,168,220,.55)');
  etiqueta(nombre(el) + ' · ' + Math.round(r.width) + '×' + Math.round(r.height), r.x, r.y, true);
}
function pintar() {
  pendiente = false; montar();
  for (const h of [...sombra.children]) if (h !== estilo) h.remove();
  sels.forEach((s, i) => {
    if (!s.el || !s.el.isConnected) return;
    const r = s.el.getBoundingClientRect();
    caja({x: r.x, y: r.y, w: r.width, h: r.height}, 'rgba(229,154,56,.14)', '2px solid #E59A38');
    if (sels.length > 1) etiqueta(String(i + 1), r.x, r.y, true);
  });
  if (modo && hover && !sels.some(s => s.el === hover)) pintarCapas(hover);
}
const repintar = () => { if (!pendiente) { pendiente = true; requestAnimationFrame(pintar); } };

/* ---------- selección ---------- */
function publicar(motivo) {
  almacen.poner(K_SELS, sels.map(s => s.sel));
  enviar({tipo: 'sel', motivo, items: sels.filter(s => s.el && s.el.isConnected).map(s => info(s.el, s.sel))});
  repintar();
}
function elegir(el, multi) {
  try { window.focus(); } catch (e) { /* mousedown se cancela y el iframe no recibe foco: sin esto las flechas/Esc no llegan */ }
  const sel = selector(el), i = sels.findIndex(s => s.el === el);
  if (multi) { if (i >= 0) sels.splice(i, 1); else sels.push({el, sel}); } else sels = [{el, sel}];
  publicar('usuario');
}
function ponerModo(v) {
  modo = !!v; almacen.poner(K_MODO, modo); hover = null;
  if (modo) { try { window.focus(); } catch (e) { /* idem */ } }
  if (document.documentElement) document.documentElement.style.cursor = modo ? 'crosshair' : '';
  enviar({tipo: 'modo', on: modo}); repintar();
}
const editable = t => t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName));
const propio = e => e.composedPath && e.composedPath().includes(host);

for (const tipo of ['click', 'mousedown', 'mouseup', 'pointerdown', 'pointerup', 'dblclick', 'auxclick', 'contextmenu', 'submit', 'touchstart', 'touchend', 'dragstart']) {
  addEventListener(tipo, e => {
    if (!modo || propio(e)) return;
    e.preventDefault(); e.stopPropagation(); e.stopImmediatePropagation();
    if (tipo === 'click' && e.target && e.target.nodeType === 1) elegir(e.target, e.shiftKey);
  }, true);
}
addEventListener('mousemove', e => {
  if (!modo || propio(e)) return;
  if (e.target !== hover && e.target.nodeType === 1) { hover = e.target; repintar(); }
}, true);
addEventListener('keydown', e => {
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  if (!modo) { if ((e.key === 's' || e.key === 'S') && !editable(e.target)) { e.preventDefault(); ponerModo(true); } return; }
  const ultimo = sels[sels.length - 1];
  if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); ponerModo(false); }
  else if (e.key === 'ArrowUp' && ultimo && ultimo.el.parentElement) { e.preventDefault(); elegir(ultimo.el.parentElement, false); }
  else if (e.key === 'ArrowDown' && ultimo && ultimo.el.firstElementChild) { e.preventDefault(); elegir(ultimo.el.firstElementChild, false); }
}, true);
addEventListener('scroll', repintar, true);
addEventListener('resize', repintar);

/* ---------- re-selección tras HMR: el mismo selector, hasta 3 s ---------- */
let porPublicar = false;
function resolver() {
  let falta = false;
  for (const s of sels) {
    let el = null; try { el = document.querySelector(s.sel); } catch (e) { /* selector inválido */ }
    if (!el) falta = true; else if (el !== s.el) { s.el = el; porPublicar = true; }
  }
  return falta;
}
function reubicar(motivo) {
  const falta = resolver();
  if (falta) {
    if (!perdidoTimer) perdidoTimer = setTimeout(() => {
      perdidoTimer = 0;
      if (resolver()) enviar({tipo: 'perdido', selectores: sels.map(s => s.sel)}); else if (porPublicar) { porPublicar = false; publicar('actualizado'); }
    }, 3000);
  } else if (perdidoTimer) { clearTimeout(perdidoTimer); perdidoTimer = 0; }
  if (!falta && porPublicar) { porPublicar = false; restaurando = false; publicar(motivo || 'actualizado'); } else repintar();
}let obsTimer = 0;
new MutationObserver(() => { clearTimeout(obsTimer); obsTimer = setTimeout(() => { if (sels.length) reubicar(restaurando ? 'restaurado' : 'actualizado'); else repintar(); }, 150); })
  .observe(document, {childList: true, subtree: true, attributes: true, characterData: true});

/* ---------- mensajes desde Lince ---------- */
addEventListener('message', e => {
  if (e.source !== window.parent || e.origin !== PADRE || !e.data || e.data.lince !== 1) return;
  const m = e.data;
  if (m.cmd === 'modo') ponerModo(m.on);
  else if (m.cmd === 'nav') { if (m.dir === 'back') history.back(); else if (m.dir === 'fwd') history.forward(); else location.reload(); }
  else if (m.cmd === 'ir' && typeof m.path === 'string' && m.path[0] === '/' && m.path[1] !== '/') location.assign(m.path);
  else if (m.cmd === 'limpiar') { sels = []; publicar('limpiado'); }
  else if (m.cmd === 'ping') anunciar();
});
const urlActual = () => location.pathname + location.search + location.hash;
const anunciar = () => enviar({tipo: 'listo', url: urlActual(), titulo: document.title, modo});
for (const k of ['pushState', 'replaceState']) {
  const o = history[k];
  history[k] = function () { const r = o.apply(this, arguments); enviar({tipo: 'url', url: urlActual()}); return r; };
}
addEventListener('popstate', () => enviar({tipo: 'url', url: urlActual()}));
addEventListener('hashchange', () => enviar({tipo: 'url', url: urlActual()}));

/* ---------- arranque: restaura modo y selección de antes de la recarga ---------- */
const antes = almacen.leer(K_SELS);
if (Array.isArray(antes) && antes.length) { sels = antes.filter(s => typeof s === 'string').map(sel => ({el: null, sel})); restaurando = true; }
const iniciar = () => { anunciar(); if (almacen.leer(K_MODO)) ponerModo(true); if (sels.length) reubicar('restaurado'); };
if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', iniciar); else iniciar();
