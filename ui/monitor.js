/* Monitor del sistema: la pestaña SISTEMA y el mini medidor de la barra. Sacado de lince.js (v33) sin cambios de conducta. */
export function crearMonitor({$, h, esqueleto, M, cfg, moduloVisible, mostrarModulo, abrirInspector, agenteDe, recibirSaldos, cargarInforme, cajaCuotas, cajaGasto, cabCaja, reducir}) {
  const SIS = {es: null, detalle: false, hist: [], ult: null, alertaPrev: '', procFiltro: ''};
  const colorCarga = p => p >= 85 ? '#D9534F' : p >= 60 ? '#E59A38' : '#4CC9B0';
  function sistemaConectar(detalle) {
    SIS.es?.close(); SIS.detalle = detalle;
    const es = new EventSource('/api/sistema/eventos?detalle=' + (detalle ? 1 : 0)); SIS.es = es;
    es.onmessage = m => {
      let d; try { d = JSON.parse(m.data); } catch (e) { return; }
      if (d.t === 'sistema_hist') { SIS.hist = d.muestras; return; }
      if (d.t === 'saldos') { recibirSaldos(d); return; }
      if (d.t !== 'sistema') return;
      SIS.ult = d; SIS.hist.push({ts: d.ts, cpu: d.cpu_total, ram: d.ram.pct, rx: d.red.rx_s, tx: d.red.tx_s}); if (SIS.hist.length > 120) SIS.hist.shift();
      const al = Object.entries(d.alertas ?? {}).filter(([, v]) => v).map(([k]) => k).join(',');
      M.alerta = !!al; $('mini-sis').classList.toggle('alerta', !!al);
      pintarMini();
      if (moduloVisible('sis')) renderSistema(al !== SIS.alertaPrev && !!al);
      SIS.alertaPrev = al;
    };
  }
  function sistemaDetalle(v) { if (v !== SIS.detalle || !SIS.es) sistemaConectar(v); }
  function spark(canvas, serie, max = 100, colorFn = null) {
    const g = canvas.getContext('2d'), w = canvas.width, hh = canvas.height; g.clearRect(0, 0, w, hh);
    const n = Math.min(120, serie.length), paso = w / 120;
    // Donde aún no hay muestras, una línea base punteada: se lee «esperando datos», no «roto».
    g.fillStyle = 'rgba(142,153,156,.35)';
    for (let i = 0; i < 120 - n; i += 2) g.fillRect(Math.round(i * paso), hh - 1, Math.max(1, Math.floor(paso) - 1), 1);
    serie.slice(-120).forEach((v, i) => {
      const alto = Math.max(1, Math.round(Math.min(1, v / max) * hh)); g.fillStyle = colorFn ? colorFn(v) : '#4CC9B0';
      g.fillRect(Math.round((120 - n + i) * paso), hh - alto, Math.max(1, Math.floor(paso) - 1), alto);
    });
  }
  function pintarMini() {
    const u = SIS.ult; if (!u) return;
    $('mini-txt').textContent = `CPU ${u.cpu_total.toFixed(0)}% · RAM ${u.ram.pct.toFixed(0)}%`;
    spark($('mini-cv'), SIS.hist.slice(-40).map(x => x.cpu), 100, colorCarga);
  }
  $('mini-sis').addEventListener('click', () => mostrarModulo('sis'));
  const filaMedidor = (etq, o) => {
    const f = h('div', {class: 'sis-med'}, h('span', {class: 'etq', text: etq}), h('span', {class: 'txt', text: o.txt}));
    f.style.setProperty('--c', colorCarga(o.pct)); return f;
  };
  function renderSistema(parpadeo = false) {
    const raiz = $('sis-cont'); const u = SIS.ult;
    if (!u) { raiz.replaceChildren(h('p', {class: 'sr', text: 'Esperando la primera muestra…'}), esqueleto('esq-medidores', 6)); return; }
    // El proceso que más CPU usa (si ya llegó el detalle): así se ve quién causa un pico.
    const quien = u.procesos_top?.[0], cabeza = quien && quien.cpu >= 5 ? ` ─ ${quien.nombre} ${quien.cpu.toFixed(0)}%` : '';
    const cajaCpu = h('div', {class: 'sis-caja'}, cabCaja('CPU', `${u.cpu_nucleos.length} núcleos ─ ${u.cpu_total.toFixed(0)}%${cabeza}`));
    const nucleos = h('div', {class: 'sis-nucleos'});
    u.cpu_nucleos.forEach((p, i) => { const n = h('span', {class: 'nuc', title: `núcleo ${i}: ${p.toFixed(0)}%`, text: u.cpu_barras[i] ?? '▁'}); n.style.color = colorCarga(p); nucleos.append(n); });
    const cvCpu = h('canvas', {class: 'sis-cv', width: '360', height: '44', 'aria-label': 'Historial de CPU'});
    cajaCpu.append(nucleos, cvCpu);
    const cajaMem = h('div', {class: 'sis-caja'}, cabCaja('Memoria', `${u.ram.pct.toFixed(0)}%`), filaMedidor('RAM ', u.ram), filaMedidor('SWAP', u.swap));
    const cvRed = h('canvas', {class: 'sis-cv', width: '360', height: '30', 'aria-label': 'Historial de red'});
    const cajaRed = h('div', {class: 'sis-caja'}, cabCaja('Red'), h('div', {class: 'sis-red'}, h('span', {text: `↓ ${u.red.rx_txt}`}), h('span', {text: `↑ ${u.red.tx_txt}`}),
      h('span', {class: 'mute', text: `activo ${Math.floor(u.uptime_s / 3600)} h ${Math.floor(u.uptime_s % 3600 / 60)} min`})), cvRed);
    cargarInforme();
    const cajas = [cajaCpu, cajaMem, cajaRed, cajaCuotas(), cajaGasto()];
    if (u.detalle && u.discos) {
      const cd = h('div', {class: 'sis-caja'}, cabCaja('Discos'));
      for (const d of u.discos) cd.append(filaMedidor(d.montaje.replace(/\\$/, '').padEnd(3), {txt: `${d.txt.split('] ')[0]}] ${d.pct.toFixed(0)}% · ${d.libre_txt} libres`, pct: d.pct}));
      cajas.push(cd);
    }
    if (u.detalle && u.procesos_top) {
      const tabla = (lista, conAgente) => {
        const t = h('table', {class: 'sis-tabla'}, h('thead', {}, h('tr', {}, ...(conAgente ? ['AGENTE', 'PROCESO', 'PID', 'CPU', 'RAM'] : ['PROCESO', 'PID', 'CPU', 'RAM']).map(x => h('th', {text: x})))));
        const cuerpo = h('tbody');
        for (const p of lista) {
          const tr = h('tr', {class: p.agente ? 'clic' : ''}, ...(conAgente ? [h('td', {text: p.agente ? (cfg.porId.get(p.agente)?.nombre ?? p.agente) : '—'})] : []),
            h('td', {text: p.nombre}), h('td', {class: 'num', text: String(p.pid)}), h('td', {class: 'num', style: `color:${colorCarga(p.cpu)}`, text: p.cpu.toFixed(1) + '%'}), h('td', {class: 'num', text: p.ram_txt}));
          if (p.agente) tr.addEventListener('click', () => { if (agenteDe(p.agente)) abrirInspector(p.agente); });
          cuerpo.append(tr);
        }
        if (!lista.length) cuerpo.append(h('tr', {}, h('td', {colspan: '5', class: 'mute', text: 'ninguno ahora'})));
        t.append(cuerpo); return t;
      };
      cajas.push(h('div', {class: 'sis-caja sis-proc'}, cabCaja('Procesos', 'top 8 por CPU'), tabla(u.procesos_top, false)));
      cajas.push(h('div', {class: 'sis-caja sis-proc'}, cabCaja('Agentes de Lince', `${u.procesos_lince.length} procesos`), tabla(u.procesos_lince, true)));
    }
    if (!u.detalle) cajas.push(h('p', {class: 'vacio cargando', text: 'Cargando procesos y discos…'}));
    raiz.replaceChildren(...cajas);
    spark(cvCpu, SIS.hist.map(x => x.cpu), 100, colorCarga);
    spark(cvRed, SIS.hist.map(x => x.rx + x.tx), Math.max(1024, ...SIS.hist.map(x => x.rx + x.tx)), () => '#4CC9B0');
    if (parpadeo && !reducir()) { raiz.classList.remove('parp'); void raiz.offsetWidth; raiz.classList.add('parp'); }
  }
  return {sistemaConectar, sistemaDetalle, renderSistema};
}
