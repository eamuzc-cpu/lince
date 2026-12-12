/* Cuotas de IA: chip de cuentas de Claude, anillos de saldo de la barra, su panel y la caja de la pestaña SISTEMA.
   Sacado de lince.js (v33) sin cambios de conducta. `S` es un getter: la sesión visible cambia. */
export function crearCuotas({$, h, s, M, cfg, sesiones, S, avisoFlotante, abrirConfiguracion, colorOk, cabCaja}) {
  /* ---------- cuentas de Claude: chip de la barra superior y menú rápido ---------- */
  const CTA = {datos: null};
  const colorMedidor = f => f >= .85 ? 'var(--berm)' : f >= .6 ? 'var(--ambar)' : 'var(--cian)';
  const ESTADO_CTA = {lista: 'lista', agotada: 'agotada', sin_sesion: 'sin sesión', error: 'error'};
  /** La cuenta que tocaría ahora: la primera activa y lista (la lista ya viene en orden de prioridad). */
  const cuentaActiva = () => CTA.datos?.cuentas.find(c => c.activa && c.estado === 'lista') ?? CTA.datos?.cuentas.find(c => c.activa);
  const fraccionCta = c => c.estado === 'agotada' ? 1 : c.ventana && c.ventana.reinicia * 1000 > Date.now() ? c.ventana.utilizacion : null;
  async function cargarCuentas() {
    try { CTA.datos = await (await fetch('/api/cuentas')).json(); } catch { return; }
    pintarChip(); if (!$('menu-cta').hidden) pintarMenuCta();
    actualizarCuotas(); avisarCorte();
  }
  /** Aviso predictivo: una vez por ventana, cuando al ritmo reciente quedan pocos turnos. */
  function avisarCorte() {
    const c = cuentaActiva(), n = c?.ventana?.turnos_restantes;
    if (n == null || n > 5 || fraccionCta(c) === null || CTA.avisada === `${c.id}:${c.ventana.reinicia}`) return;
    CTA.avisada = `${c.id}:${c.ventana.reinicia}`;
    avisoFlotante(`Al ritmo actual quedan ~${n} turnos en la cuenta ${c.nombre}. Delega a un modelo gratis (o enciende «Borrador gratis») antes del corte.`, true);
  }
  function pintarChip() {
    const c = cuentaActiva(), b = $('chip-cta'), varias = (CTA.datos?.cuentas.length ?? 0) > 1;
    b.hidden = !c || !varias; if (!c) return;
    $('cta-i').textContent = (c.nombre.trim()[0] ?? '?').toUpperCase(); $('cta-i').style.background = c.color;
    const f = fraccionCta(c); $('cta-med').style.width = Math.round((f ?? 0) * 100) + '%'; $('cta-med').style.background = colorMedidor(f ?? 0);
    const detalle = c.estado === 'agotada' ? `agotada${c.agotada_hora ? ` · vuelve a las ${c.agotada_hora}` : ''}` : f !== null ? `ventana de 5 h al ${Math.round(f * 100)} %` : ESTADO_CTA[c.estado];
    b.title = `Cuenta: ${c.nombre} · ${detalle}${c.ventana?.turnos_restantes != null && f !== null ? ` · ~${c.ventana.turnos_restantes} turnos al ritmo actual` : ''}`; b.setAttribute('aria-label', `Cuenta de Claude: ${c.nombre}, ${detalle}`);
    b.classList.toggle('agotada', c.estado === 'agotada');
  }
  function pintarMenuCta() {
    const m = $('menu-cta'); m.replaceChildren();
    for (const c of CTA.datos?.cuentas ?? []) {
      const f = fraccionCta(c);
      // h() pone atributos tal cual: `disabled` solo se incluye cuando corresponde
      m.append(h('button', {type: 'button', role: 'menuitem', class: 'cta-op', ...(c.prioridad === 1 ? {disabled: ''} : {}), title: c.prioridad === 1 ? 'Ya es la primera' : 'Usar esta cuenta primero',
        onclick: async () => { await fetch(`/api/cuentas/${c.id}/preferir`, {method: 'POST'}); cerrarMenuCta(); } },
        h('span', {class: 'cta-i', style: `background:${c.color}`, text: (c.nombre.trim()[0] ?? '?').toUpperCase()}),
        h('span', {class: 'cta-nom2'}, h('b', {text: c.nombre}), h('small', {text: c.activa ? `${ESTADO_CTA[c.estado]}${c.estado === 'agotada' && c.agotada_hora ? ` · ${c.agotada_hora}` : ''}` : 'desactivada'})),
        h('span', {class: 'cta-med'}, h('i', {style: `width:${Math.round((f ?? 0) * 100)}%;background:${colorMedidor(f ?? 0)}`}))));
    }
    m.append(h('hr'), h('button', {type: 'button', role: 'menuitem', text: 'Configurar cuentas…', onclick: () => { cerrarMenuCta(); abrirConfiguracion('cuentas'); }}));
  }
  function cerrarMenuCta() { $('menu-cta').hidden = true; $('chip-cta').setAttribute('aria-expanded', 'false'); }
  $('chip-cta').addEventListener('click', e => { e.stopPropagation(); const a = $('menu-cta').hidden; if (a) pintarMenuCta(); $('menu-cta').hidden = !a; $('chip-cta').setAttribute('aria-expanded', String(a)); });
  document.addEventListener('click', e => { if (!e.target.closest('#cta-wrap')) cerrarMenuCta(); });
  setInterval(cargarCuentas, 60000); // el medidor y la hora de reinicio se actualizan aunque no haya eventos

  /* ---------- saldos de todas las IAs: anillos de la barra, tarjeta, panel y sección de Sistema ---------- */
  const SAL = {lista: [], sinCuota: {}, iconos: new Map(), firma: ''};
  const PROV = {claude: ['Claude', '#E59A38'], gemini: ['Gemini', '#B79CF2'], deepseek: ['DeepSeek', '#5B8CFF']};
  const COLOR_NIVEL = {cian: 'var(--cian)', ambar: 'var(--ambar)', berm: 'var(--berm)'};
  const atenuado = id => SAL.sinCuota[id] ? .2 : 1;
  const claveSaldo = c => `${c.proveedor}:${c.cuenta_id}`;
  /** La más restrictiva primero: va en el anillo exterior; la siguiente, en el interior. */
  const porPresion = c => [...c.ventanas].sort((a, b) => b.usado - a.usado);
  /** Claude y Gemini llenan el anillo con lo usado; DeepSeek, con lo que queda sobre la referencia. */
  const fraccionAnillo = (c, v) => c.proveedor === 'deepseek' ? 1 - v.usado : v.usado;
  const dineroTxt = d => `${d.monto.toFixed(2)} ${d.moneda}`;
  const horaCorta = epoch => {
    const d = new Date(epoch * 1000), hoy = new Date().toDateString() === d.toDateString();
    return (hoy ? '' : d.toLocaleDateString('es-CL', {day: 'numeric', month: 'short'}) + ' ') + d.toLocaleTimeString('es-CL', {hour: '2-digit', minute: '2-digit', hour12: false});
  };
  const cuandoReinicia = v => v.reinicia ? horaCorta(v.reinicia) : v.reinicia_texto;
  function hace(epoch) {
    if (!epoch) return 'sin datos todavía';
    const m = Math.floor((Date.now() / 1000 - epoch) / 60);
    return m < 1 ? 'actualizado ahora' : `actualizado hace ${m} min`;
  }
  function lineasSaldo(c) {
    const l = c.ventanas.map(v => v.id === 'saldo' ? `${v.etiqueta}: queda ${Math.round((1 - v.usado) * 100)} %`
      : `${v.etiqueta}: ${Math.round(v.usado * 100)} %${cuandoReinicia(v) ? ` · se reinicia ${cuandoReinicia(v)}` : ''}`);
    if (c.saldo_monetario) l.unshift(`Saldo: ${dineroTxt(c.saldo_monetario)}${c.disponible ? '' : ' (no disponible)'}`);
    if (c.estado !== 'ok' && c.motivo) l.push(c.motivo);
    if (c.actualizado || !c.motivo) l.push(hace(c.actualizado));
    return l;
  }
  function crearAnillo(tam) {
    const svg = s('svg', {viewBox: '0 0 36 36', width: tam, height: tam, class: 'anillo', 'aria-hidden': 'true'});
    for (const [cual, r] of [['ext', 16], ['int', 12.4]]) {
      s('circle', {cx: 18, cy: 18, r, class: `pista ${cual}`}, svg);
      s('circle', {cx: 18, cy: 18, r, class: `arco ${cual}`, pathLength: 100, transform: 'rotate(-90 18 18)'}, svg);
    }
    s('circle', {cx: 18, cy: 18, r: 9, class: 'centro'}, svg);
    s('text', {x: 18, y: 18, class: 'ini'}, svg);
    return svg;
  }
  /** Cambia el anillo en el sitio (así la transición CSS anima el llenado). */
  /** [aro exterior, aro interior]: la semana siempre afuera y la ventana corta (5 h) adentro; sin semana, la más usada afuera. */
  const esSemanal = v => /^semana/i.test(v.id) || /^semana/i.test(v.etiqueta ?? '');
  function arosDe(c) {
    const v = porPresion(c), sem = v.filter(esSemanal), corta = v.filter(w => !esSemanal(w));
    return sem.length ? [sem[0], corta[0]] : [corta[0], corta[1]];
  }
  function pintarAnillo(svg, c) {
    const v = arosDe(c);
    ['ext', 'int'].forEach((cual, i) => {
      const arco = svg.querySelector(`.arco.${cual}`), w = v[i];
      svg.querySelector(`.pista.${cual}`).style.display = i && !w ? 'none' : '';
      arco.style.display = w ? '' : 'none';
      if (!w) return;
      // un mínimo visible: un saldo en cero no puede quedar sin color
      arco.style.strokeDashoffset = String(100 - Math.max(3, Math.round(fraccionAnillo(c, w) * 100)));
      arco.style.stroke = c.estado === 'ok' ? COLOR_NIVEL[w.nivel] : 'var(--mute)';
    });
    svg.classList.toggle('gris', c.estado !== 'ok');
    svg.querySelector('.centro').style.fill = PROV[c.proveedor][1];
    svg.querySelector('.ini').textContent = (c.grupo ? PROV[c.proveedor][0] : c.nombre.trim())[0]?.toUpperCase() ?? '?';
  }
  /** Si no caben todas: un ícono por proveedor con su peor cuenta. */
  function iconosAMostrar() {
    if (SAL.lista.length <= (innerWidth < 1200 ? 3 : 6)) return SAL.lista.map(c => ({clave: claveSaldo(c), cuenta: c, cuentas: [c]}));
    const peor = c => porPresion(c)[0]?.usado ?? -1;
    return Object.keys(PROV).flatMap(p => {
      const cuentas = SAL.lista.filter(c => c.proveedor === p);
      if (!cuentas.length) return [];
      const c = [...cuentas].sort((a, b) => peor(b) - peor(a))[0];
      return [{clave: p, cuenta: cuentas.length > 1 ? {...c, grupo: true} : c, cuentas}];
    });
  }
  const textoSaldo = c => `${PROV[c.proveedor][0]} · ${c.nombre}. ${lineasSaldo(c).join('. ')}`;
  /** Qué mide el anillo: se repite en el rótulo de cada ícono y en la leyenda del tooltip. */
  const LEYENDA_ANILLO = 'Anillo: aro exterior = la semana, interior = la sesión de 5 h; más cálido = menos cuota. La letra es la inicial de la cuenta; en DeepSeek el aro marca lo que queda.';
  /** Proveedor completo, cuenta, cuota o saldo y significado del anillo, en una sola frase. */
  function rotuloIcono(it) {
    if (it.cuentas.length === 1) return `${textoSaldo(it.cuenta)} ${LEYENDA_ANILLO}`;
    const prov = PROV[it.cuentas[0].proveedor][0];
    return `${prov}: ${it.cuentas.length} cuentas. ${it.cuentas.map(textoSaldo).join('. ')}. El anillo muestra la más usada, ${it.cuenta.nombre}. ${LEYENDA_ANILLO}`;
  }
  function pintarSaldos() {
    const items = iconosAMostrar(), firma = items.map(i => i.clave).join('|'), cont = $('saldos');
    if (firma !== SAL.firma) {
      SAL.firma = firma; SAL.iconos.clear(); cont.replaceChildren(); $('sal-tip').hidden = true;
      for (const it of items) {
        const b = h('button', {type: 'button', class: 'sal-ico', 'aria-haspopup': 'dialog', onclick: e => { e.stopPropagation(); alternarPanelSaldos(); }}, crearAnillo(28), h('i', {class: 'sal-uso'}));
        for (const ev of ['mouseenter', 'focus']) b.addEventListener(ev, () => mostrarTarjetaSaldo(b));
        for (const ev of ['mouseleave', 'blur']) b.addEventListener(ev, () => { $('sal-tip').hidden = true; });
        SAL.iconos.set(it.clave, b); cont.append(b);
      }
    }
    for (const it of items) {
      const b = SAL.iconos.get(it.clave);
      b.cuentas = it.cuentas;
      pintarAnillo(b.querySelector('svg'), it.cuenta);
      const rotulo = rotuloIcono(it);
      b.setAttribute('aria-label', rotulo);
      b.title = rotulo;
    }
    marcarUso();
  }
  function mostrarTarjetaSaldo(b) {
    if (!$('sal-pop').hidden) return;
    const tip = $('sal-tip'), r = b.getBoundingClientRect();
    tip.replaceChildren(...b.cuentas.map(c => h('div', {}, h('b', {text: `${PROV[c.proveedor][0]} · ${c.nombre}`}), ...lineasSaldo(c).map(t => h('span', {text: t})))), h('p', {class: 'sal-leyenda', text: LEYENDA_ANILLO}));
    tip.hidden = false;
    tip.style.top = `${r.bottom + 6}px`;
    tip.style.left = `${Math.max(8, Math.min(r.left, innerWidth - tip.offsetWidth - 8))}px`;
  }
  /** El punto que late: la cuenta que algún agente está usando ahora, en cualquier pestaña. */
  function marcarUso() {
    const usadas = new Set();
    for (const o of sesiones.values()) {
      for (const [id, e] of o.S.est) {
        const p = cfg.porId.get(id)?.proveedor;
        if (!p || (e !== 'pensando' && e !== 'trabajando')) continue;
        const del = SAL.lista.filter(c => c.proveedor === p);
        const c = (p === 'claude' && del.find(x => x.nombre === o.S.cuentaDe.get(id))) || del[0];
        if (c) usadas.add(claveSaldo(c));
      }
    }
    for (const b of SAL.iconos.values()) b.classList.toggle('en-uso', !!b.cuentas?.some(c => usadas.has(claveSaldo(c))));
  }
  function pintarPanelSaldos() {
    const pop = $('sal-pop');
    const rejilla = h('div', {class: 'sal-rejilla'}, ...SAL.lista.map(c => {
      const svg = crearAnillo(84); pintarAnillo(svg, c);
      return h('div', {class: 'sal-carta'}, svg, h('b', {text: `${PROV[c.proveedor][0]} · ${c.nombre}`}), ...lineasSaldo(c).map(t => h('span', {text: t})));
    }));
    pop.replaceChildren(h('header', {}, h('b', {text: 'Cuotas de IA'}), h('span', {class: 'relleno'}),
      h('button', {type: 'button', class: 'btn peq', text: 'Refrescar', onclick: async e => {
        e.stopPropagation(); e.target.disabled = true; e.target.textContent = 'Consultando…';
        await fetch('/api/saldos/refrescar', {method: 'POST'});
      }}),
      h('button', {type: 'button', class: 'btn peq', text: 'Configuración → Cuentas', onclick: () => { pop.hidden = true; abrirConfiguracion('cuentas'); }})), rejilla);
  }
  function alternarPanelSaldos() {
    const pop = $('sal-pop'); $('sal-tip').hidden = true;
    if (pop.hidden) pintarPanelSaldos();
    pop.hidden = !pop.hidden;
  }
  /** Cuánto lleva usado de su cuota la cuenta de cada agente (la ventana más apretada): el halo de su orbe se adelgaza con eso. */
  function actualizarCuotas() {
    for (const a of cfg.agentes) {
      const del = SAL.lista.filter(c => c.proveedor === a.proveedor);
      const c = (a.proveedor === 'claude' && del.find(x => x.nombre === S().cuentaDe.get(a.id))) || del[0];
      M.cuotas.set(a.id, c && c.estado === 'ok' ? Math.min(1, porPresion(c)[0]?.usado ?? 0) : 0);
      // Anillo del director: lo que le queda a la cuenta que lo está atendiendo.
      if (a.id === cfg.director) {
        const f = a.proveedor === 'claude' && cuentaActiva() ? fraccionCta(cuentaActiva()) : null;
        const usado = f ?? (c && c.estado === 'ok' ? porPresion(c)[0]?.usado ?? null : null);
        M.restante = usado === null ? null : Math.max(0, 1 - usado);
      }
      // Eclipse: sin cuota (o todas las cuentas de Claude agotadas) hasta la hora de reinicio.
      const activas = a.proveedor === 'claude' ? CTA.datos?.cuentas.filter(x => x.activa) ?? [] : [];
      const agotadas = activas.length > 0 && activas.every(x => x.estado === 'agotada');
      if (!SAL.sinCuota[a.id] && !agotadas) { M.eclipses.delete(a.id); continue; }
      const ahora = Date.now() / 1000;
      const hasta = agotadas ? Math.min(...activas.map(x => x.agotada_hasta ?? Infinity)) : c ? porPresion(c)[0]?.reinicia : null;
      M.eclipses.set(a.id, {desde: M.eclipses.get(a.id)?.desde ?? ahora, hasta: Number.isFinite(hasta) && hasta > ahora ? hasta : null});
    }
  }
  /** Lo que queda del enfriamiento (1 → 0); sin hora de reinicio conocida, el aro queda entero. */
  function eclipseDe(id) {
    const e = M.eclipses.get(id); if (!e) return null;
    return {resta: e.hasta ? Math.min(1, Math.max(0, (e.hasta - Date.now() / 1000) / (e.hasta - e.desde))) : 1};
  }
  const colorCta = nombre => colorOk(CTA.datos?.cuentas.find(c => c.nombre === nombre)?.color);
  function recibirSaldos(d) {
    SAL.lista = d.lista; SAL.sinCuota = d.sin_cuota ?? {};
    actualizarCuotas();
    pintarSaldos();
    if (!$('sal-pop').hidden) pintarPanelSaldos();
  }
  /** Sección «Cuotas de IA» de la pestaña Sistema: una línea por ventana. */
  function cajaCuotas() {
    const caja = h('div', {class: 'sis-caja sis-cuotas'}, cabCaja('Cuotas de IA'));
    for (const c of SAL.lista) {
      const quien = `${PROV[c.proveedor][0]}·${c.nombre}`;
      if (!c.ventanas.length) { caja.append(h('div', {class: 'sis-cuota mute'}, h('span', {text: quien}), h('span', {text: c.motivo ?? 'sin datos'}))); continue; }
      for (const v of c.ventanas) {
        const n = Math.round(fraccionAnillo(c, v) * 10);
        const fin = v.id === 'saldo' && c.saldo_monetario ? dineroTxt(c.saldo_monetario) : `${Math.round(v.usado * 100)}%${cuandoReinicia(v) ? ` ↺${cuandoReinicia(v)}` : ''}`;
        caja.append(h('div', {class: 'sis-cuota'}, h('span', {text: quien}), h('span', {text: v.id === 'saldo' ? 'saldo' : v.id === '5h' ? 'sesión' : v.etiqueta.toLowerCase()}),
          h('span', {style: `color:${c.estado === 'ok' ? COLOR_NIVEL[v.nivel] : 'var(--mute)'}`, text: `[${'█'.repeat(n)}${'░'.repeat(10 - n)}] ${fin}${c.estado === 'ok' ? '' : ' (viejo)'}`})));
      }
    }
    if (!SAL.lista.length) caja.append(h('p', {class: 'vacio', text: 'Consultando cuotas…'}));
    return caja;
  }
  document.addEventListener('click', e => { if (!e.target.closest('#sal-pop')) $('sal-pop').hidden = true; });
  document.addEventListener('keydown', e => { if (e.key === 'Escape' && !$('sal-pop').hidden) { e.stopPropagation(); $('sal-pop').hidden = true; } }, true);
  addEventListener('resize', pintarSaldos);
  setInterval(marcarUso, 1000);
  return {CTA, cargarCuentas, recibirSaldos, cajaCuotas, actualizarCuotas, eclipseDe, colorCta, atenuado};
}
