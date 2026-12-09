/* Asistente de primer uso (v22). Cinco pasos, todos saltables; cada uno guarda con las mismas rutas que Configuración.
   Todo texto del servidor entra con textContent. */
const json = async (metodo, url, cuerpo) => {
  const r = await fetch(url, {method: metodo, headers: {'content-type': 'application/json'}, body: cuerpo === undefined ? undefined : JSON.stringify(cuerpo)});
  const t = await r.text();
  if (!r.ok) throw new Error(t || `error ${r.status}`);
  try { return JSON.parse(t); } catch { return {}; }
};

export function abrirAsistente({h, abrirModal, abrirConfiguracion}) {
  abrirModal('Preparar Lince', async (caja, cerrar) => {
    const cuerpo = h('div', {class: 'cuerpo'}), pie = h('footer', {}), aviso = h('p', {class: 'cfg-nota', role: 'status'});
    caja.append(cuerpo, pie);
    cuerpo.append(h('p', {text: 'Cargando…'}));
    let config, estado;
    try { [config, estado] = await Promise.all([json('GET', '/api/config'), json('GET', '/api/asistente')]); }
    catch (e) { cuerpo.replaceChildren(h('p', {text: `No se pudo leer la configuración: ${e.message}`})); return; }

    const campo = (etiqueta, control, id) => { control.id = id; return h('div', {}, h('label', {for: id, text: etiqueta}), control); };
    const lista = (valor, opciones) => { const s = h('select', {}, ...opciones.map(([v, t]) => h('option', {value: v, text: t}))); s.value = valor; return s; };
    const nota = texto => h('p', {class: 'cfg-nota', text: texto});
    const enlace = (texto, href) => h('a', {href, target: '_blank', rel: 'noopener noreferrer', text: texto});
    const esLocal = () => [h('p', {}, h('strong', {text: '¿Es local?'})),
      nota('Lince corre 100 % en tu PC, sin servidores ni telemetría de Lince. Los modelos no: se usan con TUS cuentas y llaves, y lo que les pides (mensajes y archivos que leen) viaja a cada proveedor y queda sujeto a su política de datos. No les des secretos.'),
      h('p', {class: 'cfg-nota'}, 'Privacidad: ', ...[['Anthropic', 'https://www.anthropic.com/legal/privacy'], ['Google', 'https://policies.google.com/privacy'],
        ['NVIDIA', 'https://www.nvidia.com/en-us/about-nvidia/privacy-policy/'], ['DeepSeek', 'https://cdn.deepseek.com/policies/en-US/deepseek-privacy-policy.html'],
        ['OpenCode', 'https://opencode.ai/legal/privacy-policy'], ['OpenAI', 'https://openai.com/policies/privacy-policy/']].flatMap(([t, u], n) => [n ? ' · ' : '', enlace(t, u)]))];

    /* 1 · idioma y movimiento */
    const movimiento = lista(config.prefs.apariencia.movimiento, [['sistema', 'Seguir a Windows'], ['animado', 'Siempre animado'], ['reducido', 'Reducido']]);
    /* 2 · carpeta de trabajo (y bóveda de notas) */
    const carpeta = h('input', {type: 'text', spellcheck: 'false'}); carpeta.value = estado.carpeta;
    /* 3 · equipo */
    const puestos = [['director', 'Director (reparte y decide)', config.toml.director], ...['implementador', 'explorador'].map(id => [id, id === 'implementador' ? 'Implementador (escribe)' : 'Explorador (solo lee)', config.toml.agentes.find(a => a.id === id)])].filter(x => x[2]);
    const modelos = Object.fromEntries(puestos.map(([id, , p]) => [id, lista(p.modelo_id ?? '', config.toml.modelos.filter(m => id !== 'director' || m.puede_dirigir).map(m => [m.id, m.nombre]))]));

    const pasos = [
      {titulo: 'Idioma y movimiento', ver: () => [nota('Lince habla español (por ahora, el único idioma).'), campo('Animaciones', movimiento, 'as-mov')],
        guardar: () => json('PUT', '/api/config/apariencia', {...config.prefs.apariencia, movimiento: movimiento.value})},
      {titulo: 'Carpeta de trabajo', ver: () => [
        nota('Aquí trabajan los agentes. Sus notas .md forman además la constelación (tu bóveda).'), campo('Carpeta por defecto', carpeta, 'as-carpeta'),
        ...(estado.contiene_lince ? [nota('⚠ La carpeta actual CONTIENE a Lince: los agentes podrían ver su configuración. Elige otra.')] : [])],
        async guardar() {
          const v = carpeta.value.trim(); if (!v || v === estado.carpeta) return;
          const g = config.prefs.general;
          const r = await json('PUT', '/api/config/general', {carpeta: v, abrir_al_iniciar: g.abrir_al_iniciar, idioma: g.idioma, iniciar_con_windows: config.inicio_windows});
          estado.carpeta = v;
          if (r.requiere_reinicio) aviso.textContent = 'La carpeta nueva se usa al volver a abrir Lince.';
        }},
      {titulo: 'Tu equipo', ver: () => [
        h('ul', {}, ...estado.clis.map(c => h('li', {text: `${c.instalado ? '✓' : '✗'} ${c.nombre}${c.nombre === c.programa ? '' : ` (${c.programa})`}${c.instalado || !c.enlace ? '' : ` — instálalo desde ${c.enlace}`}`}))),
        ...(estado.clis.some(c => c.programa === 'claude' && c.instalado) ? [] : [nota('Sin «claude» el equipo de fábrica no puede responder. Instálalo, o añade otro motor en Configuración › Modelos.')]),
        ...puestos.map(([id, etiqueta]) => campo(etiqueta, modelos[id], `as-${id}`)), ...esLocal()],
        async guardar() {
          for (const [id, , p] of puestos) {
            const m = modelos[id].value;
            if (m && m !== p.modelo_id) { await json('PUT', id === 'director' ? '/api/director/modelo' : `/api/config/puestos/${id}/modelo`, {modelo_id: m}); p.modelo_id = m; }
          }
        }},
      {titulo: 'Llaves de API (opcional)', ver: () => [nota('Solo si usas motores con llave (NVIDIA, DeepSeek…). Se guardan cifradas con tu usuario de Windows y no se muestran nunca.'),
        h('button', {class: 'btn', type: 'button', text: 'Abrir Llaves de API', onclick: () => { cerrar(); abrirConfiguracion('llaves'); }})]},
      {titulo: 'Teléfono (opcional)', ver: () => [nota('Con Tailscale puedes seguir a tus agentes desde el móvil. Nada queda abierto a internet.'),
        h('button', {class: 'btn', type: 'button', text: 'Vincular teléfono', onclick: () => { cerrar(); abrirConfiguracion('movil'); }}),
        nota('Puedes volver a este asistente en Configuración › Acerca de.')]},
    ];

    let i = 0;
    const pintar = () => {
      const paso = pasos[i], ultimo = i === pasos.length - 1;
      aviso.textContent = '';
      cuerpo.replaceChildren(h('h4', {text: `${i + 1} de ${pasos.length} · ${paso.titulo}`}), ...paso.ver(), aviso);
      const seguir = async guardar => {
        try {
          aviso.textContent = '';
          if (guardar) await paso.guardar?.();
          if (aviso.textContent) return; // se queda para que se lea; el siguiente clic avanza
          if (ultimo) cerrar(); else if (pasos[i] === paso) { i++; pintar(); }
        } catch (e) { aviso.textContent = String(e.message).slice(0, 200); }
      };
      pie.replaceChildren(
        h('button', {class: 'btn', type: 'button', text: 'Saltar', onclick: () => seguir(false)}),
        ...(i ? [h('button', {class: 'btn', type: 'button', text: 'Atrás', onclick: () => { i--; pintar(); }})] : []),
        h('button', {class: 'btn pri', type: 'button', text: ultimo ? 'Terminar' : 'Siguiente', onclick: () => seguir(true)}));
    };
    pintar();
  });
}
