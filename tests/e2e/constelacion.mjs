// E2E v19 (constelación): fase 0 cámara y sectores; las fases siguientes añaden sus bloques a este mismo archivo.
//
//   node tests/e2e/constelacion.mjs      (necesita cargo build y Playwright)      Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, CAPTURA
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
import {createRequire} from 'node:module';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, utimesSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
import {DatabaseSync} from 'node:sqlite';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'debug', 'lince.exe');
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
const capturas = process.env.CAPTURA ?? join(raiz, '.equipo');
assert.ok(existsSync(exe) && core && navegador, 'faltan el exe, playwright-core o el navegador');
const {chromium} = createRequire(import.meta.url)(core);
const dormir = ms => new Promise(r => setTimeout(r, ms));

const PUERTO = 7993, URL = `http://127.0.0.1:${PUERTO}`;
const base = mkdtempSync(join(tmpdir(), 'lince-v19-'));
const tmp = join(base, 'lince'), vault = join(base, 'boveda');
mkdirSync(tmp, {recursive: true}); mkdirSync(vault, {recursive: true});
writeFileSync(join(tmp, 'lince.toml'), readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(vault)}`));
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
const modo = process.env.MOVIMIENTO ?? 'animado';

// Bóveda sintética (semilla fija): proyectos muy desiguales, subcarpetas, wikilinks, etiquetas y una llave de mentira.
let semilla = 7; const azar = n => { semilla = (semilla * 1103515245 + 12345) % 2147483648; return Math.floor(semilla / 2147483648 * n); };
const PROYECTOS = [['QA', 320], ['Mi Tienda', 160], ['delta', 90], ['Repos', 70], ['nodo', 55], ['calculadora', 34], ['crm', 28], ['web', 20], ['copilot', 14], ['empleo', 11], ['auditoria', 8], ['bot', 6], ['dashboard', 4], ['huerto', 3], ['varios', 2]];
const TEMAS = ['Plan', 'Informe', 'Notas', 'Guion', 'Arquitectura', 'Pendientes', 'Ideas', 'Contrato', 'Receta', 'Resumen'];
const escribirNota = (rel, texto) => { const p = join(vault, rel); mkdirSync(join(p, '..'), {recursive: true}); writeFileSync(p, texto); };
const nombres = [];
for (const [p, n] of PROYECTOS) for (let i = 0; i < n; i++) nombres.push({p, rel: `${p}/${i % 3 === 0 ? '' : `area-${i % 5}/`}${i % 11 === 0 ? 'detalle/' : ''}${p.slice(0, 3).toLowerCase()}-${i}.md`, stem: `${p.slice(0, 3).toLowerCase()}-${i}`});
nombres.forEach((x, i) => {
  const mismo = nombres.filter(o => o.p === x.p), otros = [mismo[azar(mismo.length)], mismo[azar(Math.min(mismo.length, 6))], ...(i % 9 === 0 ? [nombres[azar(nombres.length)]] : [])];
  escribirNota(x.rel, `---\ntags: [${['idea', 'cliente', 'tecnico', 'urgente'][azar(4)]}]\n---\n# ${TEMAS[azar(TEMAS.length)]} ${x.p} ${i}\n\nTexto de la nota ${i} del proyecto ${x.p}. ${'palabra '.repeat(azar(200))}\n\n${otros.filter(o => o !== x).map(o => `Ver [[${o.stem}]].`).join(' ')}\n`);
});
escribirNota('QA/guia.md', '# Guía principal\n\nEmpieza aquí: [[qa-1]] y [enlace relativo](qa-3.md) y `[[no-es-enlace]]`.\n\nLa llave de ejemplo es nvapi-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH y no debe verse.\n\n#idea\n');
escribirNota('QA/qa-3.md', '# Destino relativo\n\nLlegaste.\n');
// Un grafo de Graphify en «delta»: 20 comunidades, documentos, conceptos y código.
const nodosG = [], enlacesG = [];
for (let c = 0; c < 20; c++) for (let i = 0; i < 24 - c; i++) {
  nodosG.push({id: `n${c}_${i}`, label: i === 0 ? `Núcleo ${c}` : `cosa ${c}.${i}`, community: c, community_name: `Tema ${c}`, file_type: ['code', 'concept', 'document', 'rationale'][i % 4], source_file: i % 4 === 2 ? 'del-1.md' : `src/m${c}.py`});
  if (i) enlacesG.push({source: `n${c}_0`, target: `n${c}_${i}`});
}
for (let c = 1; c < 20; c++) enlacesG.push({source: 'n0_0', target: `n${c}_0`});
escribirNota('delta/graphify-out/graph.json', JSON.stringify({directed: false, nodes: nodosG, links: enlacesG}));
escribirNota('delta/graphify-out/GRAPH_REPORT.md', '# Informe del grafo\n\nDe prueba.\n');
escribirNota('delta/del-1.md', '# Fuente del grafo\n\nTexto.\n');
utimesSync(join(vault, nombres[1].rel), new Date(Date.now() - 70 * 86400000), new Date(Date.now() - 70 * 86400000)); // una vieja, para el filtro por fecha
escribirNota('QA/menciona.md', '# Nota que menciona\n\nSegún la guía principal, hay que seguir. Y `guía principal` en código no cuenta.\n');
const totalNotas = nombres.length + 1 + 2; // qa-3 ya estaba en la lista; suman «guia» y «del-1» (lo de graphify-out no se indexa)

const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav = null;
const fin = async codigo => { try { await nav?.close(); } catch { /* ya cerrado */ } srv.kill(); await dormir(300); try { rmSync(base, {recursive: true, force: true}); } catch { /* temporal */ } process.exit(codigo); };
const paso = t => console.log('ok · ' + t);
const esperar = async (f, t = 20000) => { const t0 = Date.now(); while (Date.now() - t0 < t) { try { const v = await f(); if (v) return v; } catch { /* aún no */ } await dormir(100); } throw new Error('tiempo agotado esperando: ' + f.toString().slice(0, 140)); };

try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no escucha */ } await dormir(200); }
  await fetch(`${URL}/api/config/apariencia`, {method: 'PUT', headers: {'content-type': 'application/json'},
    body: JSON.stringify({velocidad_orbitas: 1, auto_rotacion: true, densidad_estrellas: 1, mostrar_etiquetas: true, tamano_fuente: 100, movimiento: modo})});
  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx = await nav.newContext({viewport: {width: 1500, height: 900}});
  await ctx.addInitScript(() => { localStorage.setItem('lince.sin-aviso-carpeta', 'true'); localStorage.setItem('lince.hud', '1'); if (!localStorage.getItem('lince.cerebro-raiz')) localStorage.setItem('lince.cerebro-raiz', JSON.stringify({alcance: 'boveda'})); });
  const pag = await ctx.newPage();
  const errores = []; pag.on('pageerror', e => { errores.push(e.message); console.log('   [error de página]', e.message.slice(0, 200)); }); pag.on('console', m => { if (m.type() === 'error') console.log('   [consola]', m.text().slice(0, 200)); });
  // Sin giro automático mientras se clican estrellas por su posición; tiene su propia prueba más abajo.
  {
    const c = await (await fetch(URL + '/api/config')).json();
    const r = await fetch(URL + '/api/config/apariencia', {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({...c.prefs.apariencia, constelacion_girar: false})});
    assert.ok(r.ok, 'apariencia guardada');
  }
  await pag.goto(URL);
  await pag.waitForFunction(() => window.__lince?.M?.ok, null, {timeout: 40000});
  const M = f => pag.evaluate(f);
  const cam = () => pag.evaluate(() => { const m = window.__lince.M, c = m.camara; return {sector: m.sector, vuelo: !!m.vuelo, x: c.position.x, y: c.position.y, z: c.position.z, pan: m.controles.enablePan, tgtY: m.controles.target.y}; });
  const enSector = s => esperar(async () => { const c = await cam(); return c.sector === s && !c.vuelo && c; });
  // Alt+1…5 (v20.7: ya no hay píldora en el centro del mapa).
  const aSector = s => pag.keyboard.press('Alt+' + (['orbes', 'archivos', 'memoria', 'historial', 'mcp'].indexOf(s) + 1));
  const reducido = modo === 'reducido';

  // FASE 0 · cámara y sectores
  assert.equal(await pag.$('#sectores'), null, 'sin píldora en el centro');
  const izq = () => pag.$$eval('#dock-izq .d-tab', l => l.map(b => ({n: b.getAttribute('aria-label'), sel: b.getAttribute('aria-selected'), titulo: b.title})));
  let pestanas = await izq();
  assert.equal(pestanas.map(x => x.n).join(), 'Archivos,Memoria,Historial,MCP,Sistemas,Cambios', 'orden de las pestañas');
  assert.equal(pestanas[0].sel, 'true', 'Archivos elegida de fábrica');
  assert.deepEqual(pestanas.map(x => x.titulo.split(' · ')[1]).slice(0, 4), ['Alt+2', 'Alt+3', 'Alt+4', 'Alt+5'], 'el atajo en el tooltip');
  for (const ancho of [1366, 1920, 1500]) {
    await pag.setViewportSize({width: ancho, height: 900}); await dormir(400);
    assert.deepEqual(await pag.$$eval('#dock-izq .d-tab .t', l => l.filter(x => x.scrollWidth > x.clientWidth || !x.offsetWidth).map(x => x.textContent)), [], `ninguna pestaña cortada a ${ancho} px`);
  }
  // Alt+N funciona aun escribiendo, y marca su pestaña.
  await pag.click('#txt');
  for (const [tecla, sector, pestana] of [['Alt+5', 'mcp', 'MCP'], ['Alt+3', 'memoria', 'Memoria'], ['Alt+1', 'orbes', 'Memoria']]) {
    await pag.keyboard.press(tecla); await enSector(sector);
    assert.equal((await izq()).find(x => x.sel === 'true').n, pestana, `${tecla} → pestaña ${pestana}`);
  }
  assert.equal(await pag.inputValue('#txt'), '', 'los Alt no escriben en el campo');
  await M(() => document.activeElement.blur());
  paso('sin píldora; pestañas en orden y sin cortar (1366/1920); Alt+1…5 aun escribiendo');
  let c = await cam(); assert.equal(c.sector, 'orbes'); assert.ok(c.y < 600, 'arranca en las órbitas');
  await pag.click('button.d-tab[aria-label="Archivos"]');
  if (!reducido) { c = await cam(); assert.ok(c.sector === 'archivos', 'el clic en la pestaña Archivos cambia de sector'); }
  c = await enSector('archivos');
  assert.ok(c.y > 1300 && c.x < -300 && c.pan === true, `cámara arriba a la izquierda y con paneo: ${JSON.stringify(c)}`);
  await pag.screenshot({path: join(capturas, `captura-v19-0${reducido ? '-reducido' : ''}.png`)});
  paso(`clic en «Archivos» ${reducido ? 'salta' : 'vuela'} al sector (y=${c.y.toFixed(0)})`);

  // abrir/cerrar un documento, redimensionar o re-mostrar un módulo NO devuelven la cámara a las órbitas
  await pag.evaluate(() => { const l = window.__lince; l.M.enfocar(null); l.mostrarModulo('arch'); l.mostrarModulo('insp'); dispatchEvent(new Event('resize')); });
  await dormir(1500);
  c = await cam(); assert.equal(c.sector, 'archivos', 'sigue en Archivos'); assert.ok(c.y > 1300, 'la cámara no volvió: ' + c.y);
  paso('enfocar(null), mostrarModulo sin usuario y resize no secuestran la cámara');

  // Escape: sin nada abierto, baja a las órbitas
  await pag.evaluate(() => window.__lince.cerrarInspectorParaPruebas?.());
  for (let i = 0; i < 3; i++) { c = await cam(); if (c.sector === 'orbes') break; await pag.keyboard.press('Escape'); await dormir(300); }
  c = await enSector('orbes'); assert.ok(c.y < 600 && c.pan === false, `de vuelta en las órbitas: ${JSON.stringify(c)}`);
  paso('Esc baja a las órbitas (primero cierra el inspector, luego vuela)');

  // atajos: Historial y Archivos; la pestaña Memoria vuela a su cerebro
  await aSector('historial');
  c = await enSector('historial'); assert.ok(c.x > 600 && c.y > 1300, JSON.stringify(c));
  await aSector('archivos'); c = await enSector('archivos'); assert.ok(c.x < -300);
  await pag.click('button.d-tab[aria-label="Memoria"]');
  c = await enSector('memoria'); assert.ok(c.y > 2900, JSON.stringify(c));
  await aSector('orbes'); c = await enSector('orbes'); assert.ok(c.y < 600);
  paso('Alt+4 ↔ Alt+2 (paneo lateral), la pestaña Memoria vuela a su cerebro y Alt+1 baja a Órbitas');

  // arrastrar durante el vuelo cede el control
  if (!reducido) {
    await aSector('archivos'); await dormir(900); // pasado el giro inicial (0,55 s): ya viaja
    assert.ok((await cam()).vuelo, 'está volando');
    await pag.mouse.move(700, 500); await pag.mouse.down(); await pag.mouse.move(720, 520); await pag.mouse.up();
    assert.equal((await cam()).vuelo, false, 'arrastrar corta el vuelo');
    await aSector('orbes'); await enSector('orbes');
    paso('arrastrar durante el vuelo cede el control al usuario');
  }
  // FASE 3 · constelación de Archivos
  const diag = () => M(() => window.__lince.CONST.diagnostico());
  const llamadas = () => M(() => window.__lince.M.renderer.info.render.calls);
  await aSector('orbes'); await enSector('orbes'); await dormir(600);
  const baseOrbes = await llamadas();
  await M(() => {});
  await aSector('archivos'); await enSector('archivos');
  await esperar(async () => (await diag()).notas > 0, 40000);
  await dormir(1500);
  let d = await diag();
  assert.equal(d.notas, totalNotas, 'todas las notas de la bóveda');
  assert.ok(await pag.isVisible('.c-hud'), 'HUD visible');
  assert.match(await pag.textContent('.c-info'), /notas · \d+ proyectos/);
  const nLlamadas = await llamadas();
  assert.ok(nLlamadas <= 8, `pocas llamadas de dibujo en la constelación: ${nLlamadas}`);
  assert.ok(d.etiquetas > 3 && d.etiquetas <= 32, `etiquetas del pool: ${d.etiquetas}`);
  await pag.screenshot({path: join(capturas, `captura-v19-3a${reducido ? '-reducido' : ''}.png`)});
  paso(`${d.notas} notas dibujadas en ${nLlamadas} llamadas, ${d.etiquetas} etiquetas`);

  // clic en una estrella: se enfoca, aparece la ficha; Esc suelta sin salir del sector
  const objetivo = await M(() => { const c = window.__lince.CONST; const l = c.notas().sort((a, b) => b.conexiones - a.conexiones);
    for (const n of l) { const p = c.enPantalla(n.nodo); if (!p) continue; const el = document.elementFromPoint(p.x, p.y); if (el?.tagName !== 'CANVAS') continue;
      const r = el.getBoundingClientRect(); if (c.picar(p.x - r.left, p.y - r.top) === n.nodo) return {...n, ...p}; } return null; });
  assert.ok(objetivo, 'hay una estrella clicable');
  await pag.mouse.click(objetivo.x, objetivo.y);
  await esperar(async () => (await diag()).sel === objetivo.nodo);
  await esperar(() => pag.isVisible('.c-ficha'));
  assert.equal(await pag.textContent('.c-ficha h3'), objetivo.titulo);
  // el mejor de 7: con SwiftShader una sola medida salta por la carga de la CPU (el presupuesto real se mide en GPU)
  const pickMs = await M(() => { const c = window.__lince.CONST; let m = Infinity; for (let i = 0; i < 7; i++) { c.picar(400, 300); m = Math.min(m, c.diagnostico().pickMs); } return m; });
  assert.ok(pickMs < 3, `picking rápido: ${pickMs.toFixed(2)} ms`);
  await dormir(reducido ? 200 : 1100);
  await pag.screenshot({path: join(capturas, `captura-v19-3b${reducido ? '-reducido' : ''}.png`)});
  paso(`clic en «${objetivo.titulo}» → ficha (picking ${(await diag()).pickMs.toFixed(2)} ms)`);
  await pag.keyboard.press('Escape');
  await esperar(async () => (await diag()).sel === -1);
  assert.equal((await cam()).sector, 'archivos', 'Esc suelta la estrella, no sale del sector');
  paso('Esc suelta la estrella y se queda en Archivos');

  // búsqueda (Ctrl+F) y lector
  await pag.keyboard.press('Control+f');
  assert.equal(await M(() => document.activeElement?.className), 'c-buscar');
  await pag.keyboard.type('guía principal'); await pag.keyboard.press('Enter');
  await esperar(async () => (await pag.textContent('.c-ficha h3')) === 'Guía principal');
  await pag.click('.c-ficha button:has-text("Leer aquí")');
  await esperar(() => pag.$('.lector .md h1'));
  const lector = await pag.textContent('.lector');
  assert.ok(lector.includes('Guía principal') && !lector.includes('abcdefghijklmnop'), 'el lector muestra el .md con la llave redactada');
  assert.equal(await pag.$$eval('.lector .wl', l => l.length), 2, 'dos wikilinks (el que va en código no)');
  await dormir(600);
  await pag.screenshot({path: join(capturas, `captura-v19-3c${reducido ? '-reducido' : ''}.png`)});
  await pag.click('.lector .wl:has-text("enlace relativo")');
  await esperar(async () => (await pag.textContent('.lector')).includes('Llegaste.'));
  assert.equal((await cam()).sector, 'archivos', 'leer no saca la cámara de la constelación');
  await esperar(async () => (await pag.textContent('.c-ficha h3')) === 'Destino relativo');
  paso('Ctrl+F → «Leer aquí» → wikilink: abre la nota destino y la cámara va a su estrella; sin salir de Archivos');
  await pag.click('.lector-barra button:has-text("Código")');
  await esperar(() => pag.$('.lector .cod'));
  await pag.click('.lector-barra button:has-text("Adjuntar al Director")');
  assert.match(await pag.inputValue('#txt'), /qa-3\.md/, 'adjuntar pone solo la ruta en el chat');
  paso('Vista/Código y «Adjuntar al Director» (solo la ruta)');

  // pulso en vivo: `tocado` con la ruta relativa y con otras mayúsculas
  const antes = await diag();
  await M(() => { const l = window.__lince; for (const ruta of ['QA/qa-3.md', 'qa\\GUIA.MD']) l.procesar(l.activa, {t: 'tocado', ruta, toque: {tipo: 'modificado', agente: 'implementador', veces: 1}, accion: 'modificado', ts: Date.now(), sesion: l.activa.id}); });
  d = await diag();
  assert.equal(d.tocados - antes.tocados, 2, 'encuentra la estrella sin importar mayúsculas ni barras');
  assert.equal(d.pulsos - antes.pulsos, 2, 'el destello del tocado se ve siempre (v19.2)');
  if (reducido) assert.equal(d.chispas, 0, '«Reducido»: sin chispas');
  else await esperar(async () => (await diag()).chispas > 0, 10000);
  paso(`tocado: destello${reducido ? ' sin chispas (reducido)' : ' y chispas'}`);

  // reconstruir 10× no fuga geometrías
  await pag.keyboard.press('Escape');
  const geo0 = (await diag()).memoria;
  for (let i = 0; i < 10; i++) { await pag.click('.c-hud button:has-text("Terceros")'); await esperar(async () => !(await M(() => window.__lince.CONST.estado.cargando))); await dormir(150); await M(() => { window.__lince.CONST.estado.texto = ''; }); }
  await dormir(500);
  assert.ok((await diag()).memoria <= geo0 + 2, `sin fugas de geometrías: ${geo0} → ${(await diag()).memoria}`);
  paso(`10 reconstrucciones: geometrías ${geo0} → ${(await diag()).memoria}`);

  // v19.1 · una nota nueva corre a las demás: se deslizan ~600 ms («Reducido»: saltan)
  const animadas = () => M(() => window.__lince.CONST.estado.animaciones ?? 0);
  const a0 = await animadas(), n0 = (await diag()).notas;
  escribirNota('QA/aaa-nueva.md', '# Recién llegada\n');
  await pag.click('.c-hud button:has-text("Refrescar")');
  await esperar(async () => (await diag()).notas === n0 + 1);
  assert.equal((await animadas()) - a0, reducido ? 0 : 1, 'transición al recalcular, salvo en «Reducido»');
  const desfase = () => M(() => { const c = window.__lince.CONST, p = c.grupo.getObjectByName('estrellas').geometry.attributes.position.array, d = c.estado.datos;
    let peor = 0; for (const n of d.nodos) if (n[6] >= 0) peor = Math.max(peor, Math.hypot(p[3 * n[6]] - n[0], p[3 * n[6] + 1] - n[1], p[3 * n[6] + 2] - n[2])); return peor; });
  await esperar(async () => (await desfase()) < .5, 20000);
  paso(`nota nueva: ${reducido ? 'salto sin animación' : 'las estrellas se deslizan'} y quedan en su sitio`);

  // v20-1 · enlaces implícitos: la mención sin [[ ]] se dibuja y se ofrece en la ficha, sin escribir nada
  assert.match(await pag.textContent('.c-hud:not([hidden]) .c-info'), /[\d.]+ enlaces \([1-9][\d.]* implícitos\)/);
  await M(() => { const c = window.__lince.CONST; c.seleccionar(c.notas().find(x => x.ruta === 'QA/menciona.md').nodo, {volarA: false}); });
  await esperar(async () => /Posibles enlaces \(1\)Guía principalmención/.test(await pag.textContent('.c-ficha:not([hidden])')));
  { const n = await llamadas(); assert.ok(n <= 8, 'la capa de menciones no suma llamadas de dibujo: ' + n); }
  paso('mención sin enlazar: capa punteada, contador y «Posibles enlaces»');
  await M(() => window.__lince.CONST.soltar());
  // FASE 4 · Graphify y Obsidian
  await esperar(async () => (await diag()).puntosGrafo > 0, 30000);
  assert.ok((await llamadas()) <= 8, 'con Graphify, no más de 8 llamadas de dibujo: ' + (await llamadas()));
  await esperar(async () => (await diag()).grafos === 1 && (await diag()).puntosGrafo === 12, 30000);
  assert.ok((await llamadas()) <= 12, 'Graphify no dispara las llamadas de dibujo: ' + (await llamadas()));
  paso(`grafo de «delta»: 12 comunidades de 20 sobre su lóbulo (${await llamadas()} llamadas)`);
  await pag.keyboard.press('Escape');
  // la ficha del proyecto (su hub) ofrece el grafo
  await M(() => { const c = window.__lince.CONST; c.seleccionar(c.nodoProyecto('delta')); });
  await esperar(() => pag.isVisible('.c-ficha button:has-text("Explorar Graphify")'));
  await pag.click('.c-ficha button:has-text("Explorar Graphify")');
  await esperar(async () => (await diag()).detalle === 'delta' && (await diag()).puntosGrafo > 40);
  await dormir(reducido ? 300 : 1200);
  await pag.screenshot({path: join(capturas, `captura-v19-4${reducido ? '-reducido' : ''}.png`)});
  paso(`«Explorar Graphify»: ${(await diag()).puntosGrafo} comunidades y conceptos`);
  await pag.click('.c-ficha a:has-text("Informe del grafo")');
  await esperar(async () => (await pag.textContent('.lector')).includes('De prueba.'));
  paso('«Informe del grafo» abre GRAPH_REPORT.md en el lector');
  assert.ok(await pag.$('.lector-barra button:has-text("Abrir")'), 'el lector ofrece abrir fuera de Lince');
  // Obsidian: el servidor rechaza lo que no es una nota de la bóveda (sin lanzar nada)
  const abrir = async ruta => (await fetch(`${URL}/api/constelacion/obsidian`, {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({ruta})})).status;
  assert.equal(await abrir('C:\\Windows\\win.ini'), 403);
  assert.equal(await abrir(join(vault, 'delta', 'graphify-out', 'graph.json')), 415);
  assert.equal(await abrir(join(vault, 'no-existe.md')), 404);
  assert.equal(await abrir(join(tmp, 'lince.toml')), 403);
  paso('abrir en Obsidian: fuera de la bóveda, no .md y sensibles se rechazan');
  await pag.click('.c-ficha button:has-text("Ocultar detalle")');
  await esperar(async () => (await diag()).detalle === null && (await diag()).puntosGrafo === 12);
  await pag.keyboard.press('Escape');

  // FASE 5 · constelación de Historial y puente cruzado
  // Se siembran conversaciones en la base de la instancia de prueba y hechos en dos proyectos.
  const db = new DatabaseSync(join(tmp, 'memoria', 'lince.db'));
  const ahora = Date.now(), dia = 86400000;
  const conv = db.prepare('INSERT INTO conversaciones (id, sesion_id, titulo, carpeta, creada, actualizada, estado) VALUES (?, ?, ?, ?, ?, ?, ?)');
  const ev = db.prepare('INSERT INTO eventos (conversacion_id, seq, ts, tipo, de, texto, payload_json) VALUES (?, ?, ?, ?, ?, ?, ?)');
  const SEMILLA = [['h1', 's1', 'Arreglar la guía', 'QA', 20, 'ok', ['guia.md', 'qa-3.md']], ['h2', 's1', 'Revisar el destino', 'QA', 9, 'ok', ['qa-3.md']], ['h3', 's2', 'Contadores de la tienda', 'Mi Tienda', 4, 'interrumpida', []], ['h4', 's3', 'Informe de delta', 'delta', 1, 'ok', ['del-1.md', 'app.py']]];
  for (const [id, ses, titulo, carpeta, hace, estado, tocados] of SEMILLA) {
    conv.run(id, ses, titulo, join(vault, carpeta), ahora - hace * dia, ahora - hace * dia + 1000, estado);
    let seq = 1;
    for (const [de, texto] of [['usuario', `Pedido: ${titulo}`], ['director', 'Hecho.']]) ev.run(id, seq++, ahora - hace * dia, 'chat', de, texto, JSON.stringify({t: 'chat', de, texto, n: seq, ts: ahora - hace * dia}));
    for (const ruta of tocados) ev.run(id, seq++, ahora - hace * dia, 'tocado', null, null, JSON.stringify({t: 'tocado', ruta, toque: {tipo: 'modificado', agente: 'implementador'}, n: seq, ts: ahora - hace * dia}));
  }
  db.close();
  mkdirSync(join(vault, 'QA', '.lince'), {recursive: true});
  writeFileSync(join(vault, 'QA', '.lince', 'proyecto.md'), '- [2026-12-01] La guía vive en QA/guia.md <!-- lince: Director 2026-12-01 10:00 s=s1 -->\n- [2026-12-02] Las pruebas van en tests/ <!-- lince: Director 2026-12-02 11:00 -->\n');
  const ed = () => M(() => window.__lince.EPIS.diagnostico());
  await aSector('historial'); await enSector('historial');
  await esperar(async () => (await ed()).conversaciones === 4);
  await dormir(reducido ? 400 : 1400);
  let e = await ed();
  assert.ok(e.hechos >= 2 && e.compartidos >= 1, `hechos y arcos por archivos comunes: ${JSON.stringify(e)}`);
  assert.ok((await llamadas()) <= 13, 'pocas llamadas en el historial: ' + (await llamadas())); // v29: +3 del agujero negro; v31: +2 (lugares libres y rastro)
  await pag.screenshot({path: join(capturas, `captura-v19-5a${reducido ? '-reducido' : ''}.png`)});
  paso(`historial: ${e.conversaciones} conversaciones, ${e.hechos} hechos, ${e.compartidos} arco(s), ${await llamadas()} llamadas`);
  // clic en una conversación → ficha → «Ver sus archivos en 3D»
  const punto = await M(() => { const x = window.__lince.EPIS; const i = x.nodoDeConversacion('h1'); return {...x.enPantalla(i), i}; });
  await pag.evaluate(i => window.__lince.EPIS.seleccionar(i), punto.i); // v29: el clic viaja y abre la conversación; aquí solo se elige
  await esperar(async () => (await pag.textContent('.c-ficha:not([hidden]) h3')) === 'Arreglar la guía');
  await dormir(reducido ? 200 : 900);
  await pag.screenshot({path: join(capturas, `captura-v19-5b${reducido ? '-reducido' : ''}.png`)});
  await pag.click('.c-ficha:not([hidden]) button:has-text("Ver sus archivos en 3D")');
  await enSector('archivos');
  await esperar(async () => (await M(() => window.__lince.CONST.estado.aciertos.length)) === 2);
  paso('conversación → «Ver sus archivos en 3D»: enciende sus 2 notas en Archivos');
  // y de vuelta: la ficha de una nota ofrece el historial
  await M(() => { const c = window.__lince.CONST; const n = c.notas().find(x => x.ruta === 'QA/qa-3.md'); c.seleccionar(n.nodo, {volarA: false}); });
  await esperar(() => pag.isVisible('.c-ficha:not([hidden]) button:has-text("En el historial (2)")'));
  await pag.click('.c-ficha:not([hidden]) button:has-text("En el historial (2)")');
  await enSector('historial');
  await esperar(async () => /Revisar el destino|Arreglar la guía/.test(await pag.textContent('.c-ficha:not([hidden]) h3')));
  paso('nota → «En el historial (2)»: vuela a su conversación');
  // el panel «Historial» mueve la cámara; Ctrl+F busca; Esc suelta
  await pag.keyboard.press('Escape'); await esperar(async () => (await ed()).sel === -1);
  await pag.click('button.d-tab[aria-label="Historial"]');
  await esperar(() => pag.$('.hist-fila[data-id="h4"]'));
  await pag.click('.hist-fila[data-id="h4"]');
  await esperar(async () => (await pag.textContent('.c-ficha:not([hidden]) h3')) === 'Informe de delta');
  await pag.keyboard.press('Control+f'); await pag.keyboard.type('tienda'); await pag.keyboard.press('Enter');
  await esperar(async () => (await pag.textContent('.c-ficha:not([hidden]) h3')) === 'Contadores de la tienda');
  paso('panel Historial → su estrella; Ctrl+F encuentra conversaciones');
  await pag.click('.c-ficha:not([hidden]) button:has-text("Abrir conversación")');
  await esperar(async () => (await pag.$$('.tab')).length === 2);
  paso('«Abrir conversación» desde la estrella la abre en una pestaña');
  const enElChat = texto => esperar(async () => (await pag.textContent('#msgs')).includes(texto), 15000);
  await enElChat('Pedido: Contadores de la tienda');
  paso('el chat muestra esa conversación');

  // v19.1 · clic REAL en una estrella → ficha con sus hechos → ficha del hecho → «Abrir conversación»
  const clicEnConversacion = async id => {
    await pag.click('.c-hud:not([hidden]) button:has-text("Encuadrar")'); await esperar(async () => (await ed()).sel === -1);
    const donde = () => pag.evaluate(id => { const x = window.__lince.EPIS; return x.enPantalla(x.nodoDeConversacion(id)); }, id);
    // se clica cuando la cámara ya paró (con SwiftShader el reencuadre puede tardar varios segundos)
    // v29: el clic real viaja y abre la conversación (lo cubre agujero.mjs); aquí se elige para ver su ficha.
    assert.ok(await donde(), 'la estrella está en pantalla');
    await pag.evaluate(id => { const x = window.__lince.EPIS; x.seleccionar(x.nodoDeConversacion(id)); }, id);
  };
  const titulo = () => pag.textContent('.c-ficha:not([hidden]) h3');
  await clicEnConversacion('h2');
  await esperar(async () => (await titulo()) === 'Revisar el destino');
  assert.match(await pag.textContent('.c-ficha:not([hidden]) .c-meta'), /QA · .* · 2 mensajes · cerrada/);
  await pag.click('.c-ficha:not([hidden]) button:has-text("La guía vive en QA/guia.md")');
  await esperar(async () => (await titulo()) === 'Hecho recordado');
  await pag.click('.c-ficha:not([hidden]) button:has-text("Abrir conversación")');
  await enElChat('Pedido: Revisar el destino');
  await esperar(() => pag.isVisible('.c-ficha:not([hidden]) button:has-text("Ir a su pestaña")'));
  assert.equal(await titulo(), 'Hecho recordado', 'la ficha del hecho sigue abierta');
  paso('hecho recordado → «Abrir conversación»: el chat muestra la suya');
  // ya abierta: se enfoca su pestaña, sin crear otra
  const pestañas = (await pag.$$('.tab')).length;
  await clicEnConversacion('h3');
  await esperar(async () => (await titulo()) === 'Contadores de la tienda');
  await pag.click('.c-ficha:not([hidden]) button:has-text("Ir a su pestaña")');
  await enElChat('Pedido: Contadores de la tienda');
  assert.equal((await pag.$$('.tab')).length, pestañas, 'no abre una pestaña nueva');
  assert.equal((await cam()).sector, 'historial', 'abrir una conversación no mueve la cámara');
  paso('conversación ya abierta: «Ir a su pestaña» la enfoca');
  // el recorrido del plan tal cual: clic en una estrella cerrada → ficha → «Abrir conversación» → el chat la muestra
  await clicEnConversacion('h1');
  await esperar(async () => (await titulo()) === 'Arreglar la guía');
  await pag.click('.c-ficha:not([hidden]) button:has-text("Abrir conversación")');
  await enElChat('Pedido: Arreglar la guía');
  assert.equal((await pag.$$('.tab')).length, pestañas, 'ocupa la pestaña de su misma carpeta');
  paso('estrella → ficha → «Abrir conversación»: el chat la muestra');
  // v19.4-D · «qué tocó»: desde la conversación abierta y desde la tarjeta de una orden
  await pag.click('#chat-3d');
  await enSector('archivos');
  await esperar(async () => (await M(() => window.__lince.CONST.estado.aciertos.length)) === 2);
  paso('«Archivos en 3D» de la conversación enciende sus 2 notas');
  await M(() => { const l = window.__lince, o = l.activa, ts = Date.now();
    l.procesar(o, {t: 'orden', orden_id: 9900, para: 'implementador', texto: 'Ordenar las guías', ts, sesion: o.id});
    l.procesar(o, {t: 'tocado', ruta: 'guia.md', toque: {tipo: 'modificado', agente: 'implementador', veces: 1, ts}, accion: 'modificado', ts, sesion: o.id}); });
  await M(() => window.__lince.CONST.soltar());
  await esperar(() => pag.$('.llamada[data-orden="9900"] .ll-3d:not([hidden])'));
  assert.equal(await pag.textContent('.llamada[data-orden="9900"] .ll-3d'), 'Ver en 3D (1)');
  await pag.click('.llamada[data-orden="9900"] .ll-3d');
  await esperar(async () => (await M(() => window.__lince.CONST.estado.aciertos.length)) === 1);
  paso('tarjeta de orden → «Ver en 3D (1)»');
  // v20-1b · notas de conversación: apagado no escribe nada; encendido crea su nota en `_lince/`
  const toast = () => pag.textContent('#toast');
  await pag.click('#chat-nota');
  await esperar(async () => (await toast()).includes('Activa'));
  assert.equal(existsSync(join(vault, '_lince')), false, 'con el interruptor apagado no se escribe nada');
  await M(() => window.__lince.abrirConfiguracion('apariencia'));
  const GUARDAR = '.cfg label.chk:has-text("Guardar conversaciones como notas") input';
  await esperar(() => pag.$(GUARDAR));
  await pag.check(GUARDAR);
  await esperar(async () => (await (await fetch(URL + '/api/config')).json()).prefs.apariencia.constelacion_guardar_notas === true);
  await pag.click('.cfg header .x');
  await pag.click('#chat-nota');
  await esperar(async () => (await toast()).includes('Guardada en la bóveda'));
  const notas = readdirSync(join(vault, '_lince')).filter(f => f.endsWith('.md'));
  assert.equal(notas.length, 1);
  const nota = readFileSync(join(vault, '_lince', notas[0]), 'utf8');
  assert.match(nota, /lince: "?conversacion/);
  assert.ok(nota.includes('Arreglar la guía'), nota.slice(0, 300));
  paso(`«Guardar en la bóveda»: ${notas[0]}`);
  // v20-1c · «Convertir en enlaces» (solo al pulsar) y «Deshacer»
  await M(() => window.__lince.CONST.soltar());
  await aSector('archivos'); await enSector('archivos');
  await pag.click('.c-hud:not([hidden]) button:has-text("Revisar")');
  await pag.click('.c-ficha:not([hidden]) button:has-text("Ver propuestas")');
  await esperar(() => pag.$('.c-ficha:not([hidden]) details.c-cambio'));
  const fuente = join(vault, 'QA', 'menciona.md'), original = readFileSync(fuente, 'utf8');
  const cambio = pag.locator('.c-ficha:not([hidden]) details.c-cambio', {hasText: 'Nota que menciona'});
  await cambio.locator('summary').click();
  assert.equal(readFileSync(fuente, 'utf8'), original, 'ver la propuesta no escribe');
  await cambio.locator('button:has-text("Convertir en enlaces")').click();
  await esperar(async () => readFileSync(fuente, 'utf8').includes('la [[guia|guía principal]]'), 30000);
  assert.ok(readFileSync(fuente, 'utf8').includes('`guía principal` en código'), 'el código no se toca');
  await esperar(() => pag.isVisible('.c-ficha:not([hidden]) button:has-text("Deshacer")'), 30000);
  await pag.click('.c-ficha:not([hidden]) button:has-text("Deshacer")');
  await esperar(async () => readFileSync(fuente, 'utf8') === original, 30000);
  paso('«Convertir en enlaces» escribe la primera mención y «Deshacer» la restaura byte a byte');
  await M(() => window.__lince.CONST.soltar());
  await aSector('historial'); await enSector('historial');

  await aSector('historial'); await enSector('historial');

  // v19.2 · impulsos, calidad (sin recargar), máximo de nodos y modo automático
  if (reducido) assert.equal((await ed()).chispas, 0, '«Reducido»: el historial sin chispas');
  else await esperar(async () => (await ed()).chispas > 0, 15000);
  await aSector('archivos'); await enSector('archivos');
  await M(() => window.__lince.CONST.soltar());
  const configurar = async (selector, valor) => {
    await pag.evaluate(([selector, valor]) => { const el = document.querySelector(selector); if (el.type === 'checkbox') el.checked = valor; else el.value = valor; el.dispatchEvent(new Event('input')); el.dispatchEvent(new Event('change')); }, [selector, valor]);
  };
  const CAL = '.cfg-rango input', MAX = '.cfg-campo:has(label:text-is("Máximo de nodos")) select';
  await M(() => window.__lince.abrirConfiguracion('apariencia'));
  await esperar(() => pag.$(CAL));
  const cargas = await M(() => performance.getEntriesByType('navigation').length + ':' + performance.timeOrigin);
  await configurar(CAL, '1');
  await esperar(async () => (await diag()).pool === 24 && (await diag()).topeEtiquetas === 12 && (await diag()).etiquetas <= 12);
  const e1 = (await diag()).etiquetas;
  await esperar(async () => /fps · [\d.]+ nodos · [\d.]+ aristas/.test(await pag.textContent('.cfg-indicador')));
  await configurar(CAL, '5');
  await esperar(async () => (await diag()).pool === 256 && (await diag()).topeEtiquetas === 32);
  assert.equal(await M(() => performance.getEntriesByType('navigation').length + ':' + performance.timeOrigin), cargas, 'sin recargar la página');
  if (!reducido) await esperar(async () => (await diag()).chispas > 0, 15000);
  else assert.equal((await diag()).chispas, 0);
  paso(`calidad 1 → 5 sin recargar: chispas 24 → 256 de pool, etiquetas visibles ${e1} → ${(await diag()).etiquetas} (tope 12 → 32)`);

  const antesMax = (await diag()).notas;
  await pag.selectOption(MAX, '500');
  await esperar(async () => (await diag()).notas === 500, 40000);
  let m = await diag();
  assert.equal(m.ocultas, antesMax - 500);
  await esperar(async () => (await pag.textContent('.c-hud:not([hidden]) .c-info')).includes(`mostrando 500 de ${antesMax}`));
  await pag.click('.cfg header .x');
  paso(`máximo 500: ${m.notas} dibujadas y aviso «mostrando 500 de ${antesMax}»`);
  // una oculta no dispara recargas al tocarla, y el buscador la trae
  const oculta = await M(() => window.__lince.CONST.estado.datos.ocultas[0]);
  await pag.evaluate(r => { const l = window.__lince; l.procesar(l.activa, {t: 'tocado', ruta: l.CONST.estado.datos.raiz + '\\' + r, toque: {tipo: 'modificado', agente: 'implementador', veces: 1}, accion: 'modificado', ts: Date.now(), sesion: l.activa.id}); }, oculta.r);
  assert.equal(await M(() => window.__lince.CONST.estado.sucio), false, 'tocar una nota oculta no pide recargar');
  await pag.keyboard.press('Control+f'); await pag.keyboard.type(oculta.r.split('/').pop().replace('.md', ''));
  await esperar(() => pag.$('.c-ocultas button'));
  await pag.click(`.c-ocultas button[title="${oculta.r}"]`);
  await esperar(async () => (await M(() => { const c = window.__lince.CONST, i = c.estado.sel; return i >= 0 ? c.notas().find(n => n.nodo === i)?.ruta : null; })) === oculta.r, 40000);
  assert.equal((await diag()).notas, 500, 'entra ella y sale otra');
  paso(`el buscador trae «${oculta.r}», que estaba oculta`);

  // modo automático: 5 s lentos bajan un nivel (se inyectan los fps: SwiftShader siempre va lento)
  await M(() => window.__lince.abrirConfiguracion('apariencia'));
  await esperar(() => pag.$(CAL));
  await configurar(CAL, '4');
  await pag.check('.cfg label.chk:has-text("Bajar la calidad sola") input');
  await esperar(async () => (await diag()).pool === 192);
  await pag.click('.cfg header .x');
  await M(() => { for (let i = 0; i < 5; i++) window.__lince.vigilarFps(12); });
  await esperar(async () => (await diag()).pool === 128);
  assert.match(await pag.textContent('#toast'), /bajé su calidad a 3/);
  await esperar(async () => (await (await fetch(URL + '/api/config')).json()).prefs.apariencia.constelacion_calidad === 3);
  paso('modo automático: 5 s a 12 fps bajan de calidad 4 a 3, avisa y se guarda');
  await M(() => window.__lince.abrirConfiguracion('apariencia'));
  await esperar(() => pag.$(CAL));
  await pag.uncheck('.cfg label.chk:has-text("Bajar la calidad sola") input');
  await pag.selectOption(MAX, '0');
  await esperar(async () => (await diag()).notas === antesMax, 40000);
  await pag.click('.cfg header .x');
  // v19.4-0 · la cámara gira sola alrededor del cerebro, se detiene al arrastrar y vuelve tras la calma
  const GIRAR = '.cfg label.chk:has-text("Girar alrededor del cerebro") input';
  const angulo = () => M(() => { const m = window.__lince.M, p = m.camara.position, t = m.controles.target; return Math.atan2(p.x - t.x, p.z - t.z); });
  for (const [sector, ver] of [['archivos', diag], ['historial', ed]]) {
    await aSector(sector); await enSector(sector);
    await M(() => { window.__lince.CONST.soltar(); window.__lince.EPIS.soltar(); document.activeElement?.blur(); });
    assert.equal((await pag.$$('.c-ficha:not([hidden])')).length, 0, `en ${sector} no queda ninguna ficha de la otra constelación`);
    await M(() => window.__lince.abrirConfiguracion('apariencia'));
    await esperar(() => pag.$(GIRAR));
    await pag.check(GIRAR);
    await pag.click('.cfg header .x');
    await pag.mouse.move(2, 2);
    if (reducido) {
      const a0 = await angulo(); await dormir(3000);
      assert.ok(Math.abs((await angulo()) - a0) < 1e-3 && !(await ver()).girando, '«Reducido»: sin giro');
      continue;
    }
    await esperar(async () => (await ver()).girando, 30000);
    const a0 = await angulo(); await dormir(3000);
    assert.ok(Math.abs((await angulo()) - a0) > .02, `${sector}: la cámara cambia de ángulo en 3 s (${((await angulo()) - a0).toFixed(3)} rad)`);
    // un punto de lienzo libre (sin paneles encima) desde donde arrastrar
    const caja = await M(() => { const el = window.__lince.M.renderer.domElement, r = el.getBoundingClientRect();
      for (const fx of [.1, .3, .5, .7]) for (const fy of [.95, .85, .75, .6]) { const x = r.x + r.width * fx + 70, y = r.y + r.height * fy; if (document.elementFromPoint(x, y) === el && document.elementFromPoint(x - 60, y) === el) return {x, y}; }
      return null; });
    assert.ok(caja, 'hay lienzo libre para arrastrar');
    await pag.mouse.move(caja.x, caja.y); await pag.mouse.down(); await pag.mouse.move(caja.x - 60, caja.y, {steps: 4}); await pag.mouse.up();
    await esperar(async () => !(await ver()).girando, 5000);
    await pag.mouse.move(2, 2); await dormir(2500);
    assert.equal((await ver()).girando, false, 'tras arrastrar se queda quieta un rato');
    await esperar(async () => (await ver()).girando, 30000);
    paso(`${sector}: gira sola, se detiene al arrastrar y se reanuda`);
  }
  await M(() => window.__lince.abrirConfiguracion('apariencia'));
  await esperar(() => pag.$(GIRAR));
  await pag.uncheck(GIRAR);
  await pag.click('.cfg header .x');
  if (reducido) paso('«Reducido»: la cámara no gira');

  // v19.4 · bloque A: con la vista oculta no se pide nada; al volver, se pide con refresco
  const pedidos = [];
  const anotar = r => { if (r.url().includes('/constelacion/archivos')) pedidos.push(r.url()); };
  await aSector('archivos'); await enSector('archivos');
  await esperar(async () => !(await M(() => window.__lince.CONST.estado.cargando)));
  await aSector('orbes'); await enSector('orbes'); await dormir(800);
  pag.on('request', anotar);
  await M(() => { const l = window.__lince; l.procesar(l.activa, {t: 'tocado', ruta: l.CONST.estado.datos.raiz + '\\QA\\aparece-oculta.md', toque: {tipo: 'creado', agente: 'implementador', veces: 1}, accion: 'creado', ts: Date.now(), sesion: l.activa.id}); });
  await dormir(4500);
  assert.equal(pedidos.length, 0, 'con la constelación oculta no se vuelve a leer');
  await aSector('archivos'); await enSector('archivos');
  await esperar(() => pedidos.some(u => u.includes('refrescar=1')));
  paso('oculta no recarga; al volver pide con refresco');
  pag.off('request', anotar);
  // una respuesta atrasada de la pestaña anterior no pisa a la nueva
  await M(() => window.__lince.CONST.soltar());
  const ALCANCE = '.c-hud:not([hidden]) select[aria-label="Alcance de la constelación"]';
  await pag.selectOption(ALCANCE, 'pestana');
  const raizDe = () => M(() => window.__lince.CONST.estado.datos?.raiz ?? '');
  const vieja = await M(() => window.__lince.activa.id);
  await esperar(async () => (await raizDe()).toLowerCase() === (await M(() => window.__lince.activa.carpeta)).toLowerCase(), 40000);
  let soltarVieja;
  const atasco = new Promise(r => { soltarVieja = r; });
  const patron = `**/api/sesiones/${vieja}/constelacion/archivos*`;
  await pag.route(patron, async ruta => { await atasco; await ruta.continue().catch(() => {}); });
  await pag.click('.c-hud:not([hidden]) button:has-text("Refrescar")');
  await pag.locator('.tab').first().click();
  await esperar(async () => (await M(() => window.__lince.activa.id)) !== vieja);
  const mismaCarpeta = async () => (await raizDe()).toLowerCase() === (await M(() => window.__lince.activa.carpeta)).toLowerCase();
  await esperar(mismaCarpeta, 40000);
  soltarVieja(); await dormir(1500);
  assert.ok(await mismaCarpeta(), 'sigue la pestaña nueva');
  await pag.unroute(patron);
  paso('la respuesta atrasada de la pestaña anterior se descarta');
  // «Otra carpeta…»: el explorador elige la raíz, el cerebro la usa y la recuerda
  const raizOtra = join(vault, 'QA');
  await pag.selectOption(ALCANCE, 'ruta');
  await esperar(() => pag.$('.modal[aria-label="Raíz del cerebro de archivos"]'));
  await pag.fill('.modal input[aria-label="Ruta de la carpeta"]', raizOtra);
  await pag.click('.modal button:has-text("Usar esta carpeta")');
  await esperar(async () => (await raizDe()).toLowerCase() === raizOtra.toLowerCase(), 40000);
  assert.equal(JSON.parse(await M(() => localStorage.getItem('lince.cerebro-raiz'))).ruta.toLowerCase(), raizOtra.toLowerCase());
  const malo = await M(async () => (await fetch(`/api/sesiones/${window.__lince.activa.id}/constelacion/archivos?alcance=ruta&ruta=${encodeURIComponent('C:\\no-existe-xyz')}`)).status);
  assert.equal(malo, 400, 'una carpeta que no existe se rechaza');
  await pag.selectOption(ALCANCE, 'boveda');
  await esperar(async () => (await raizDe()).toLowerCase() !== raizOtra.toLowerCase(), 40000); // ya volvió a la bóveda entera
  paso('«Otra carpeta…» cambia la raíz del cerebro y la recuerda');
  // v19.4-D · filtros, huérfanas, revisión, ruta, lista y temas
  await aSector('archivos'); await enSector('archivos');
  await M(() => window.__lince.CONST.soltar());
  const filtrado = () => pag.textContent('.c-hud:not([hidden]) .c-info[aria-live]:last-of-type').catch(() => '');
  const cuantas = async () => Number((await M(() => [...document.querySelectorAll('.c-hud:not([hidden]) .c-info')].map(e => e.textContent).find(t => t.includes('cumplen')) ?? '0')).split(' ')[0].replace('.', ''));
  const notasAhora = (await diag()).notas;
  await pag.selectOption('select[aria-label="Filtrar por fecha"]', '30');
  await esperar(async () => (await cuantas()) === notasAhora - 1);
  await pag.selectOption('select[aria-label="Filtrar por fecha"]', 'hoy');
  await esperar(async () => (await cuantas()) === notasAhora - 1);
  await pag.selectOption('select[aria-label="Filtrar por fecha"]', 'todo');
  await pag.click('.c-hud:not([hidden]) button:has-text("Huérfanas")');
  await esperar(async () => { const n = await cuantas(); return n > 0 && n < notasAhora; });
  const huerfanas = await cuantas();
  await pag.click('.c-hud:not([hidden]) button:has-text("Huérfanas")');
  paso(`filtros: 30 días y «hoy» dejan fuera la nota vieja; ${huerfanas} huérfanas`);

  // nuevas desde la última visita: se sale, aparece una nota y al volver está en la revisión
  await aSector('orbes'); await enSector('orbes');
  await dormir(1200);
  // pedidos cancelados a medias (cambiar de pestaña) no deben dejar la bóveda «indexando» para siempre
  await M(async () => { for (let i = 0; i < 6; i++) { const c = new AbortController(); fetch(`/api/sesiones/${window.__lince.activa.id}/constelacion/archivos?refrescar=1`, {signal: c.signal}).catch(() => {}); await new Promise(r => setTimeout(r, 4 + i * 6)); c.abort(); } });
  escribirNota('QA/llegada-nueva.md', '# Llegada nueva\n\nHola.\n');
  await aSector('archivos'); await enSector('archivos');
  await pag.click('.c-hud:not([hidden]) button:has-text("Refrescar")');
  await esperar(async () => (await diag()).notas === notasAhora + 1);
  await pag.click('.c-hud:not([hidden]) button:has-text("Revisar")');
  await esperar(async () => (await pag.textContent('.c-ficha:not([hidden])')).includes('Llegada nueva'));
  assert.match(await pag.textContent('.c-ficha:not([hidden])'), /Nuevas o cambiadas desde tu última visita \([1-9]/);
  assert.match(await pag.textContent('.c-ficha:not([hidden])'), /Más conectadas \(10\)/);
  paso('«Revisar»: nuevas desde la última visita, más conectadas e higiene');

  // ruta más corta: desde la más conectada hasta una de sus vecinas
  const origen = await M(() => { const c = window.__lince.CONST, n = c.notas().sort((a, b) => b.conexiones - a.conexiones)[0]; c.seleccionar(n.nodo, {volarA: false}); return n.titulo; });
  await esperar(async () => (await pag.textContent('.c-ficha:not([hidden]) h3')) === origen);
  await pag.click('.c-ficha:not([hidden]) button:has-text("Ruta hasta…")');
  await pag.click('.c-ficha:not([hidden]) .c-vecinos button >> nth=0');
  await esperar(async () => (await pag.textContent('.c-ficha:not([hidden])')).includes('Camino (1 enlaces)'));
  assert.equal((await M(() => window.__lince.CONST.estado.ruta.length)), 2);
  paso('«Ruta hasta…»: resalta el camino entre dos notas');
  await pag.keyboard.press('Escape');

  // lista accesible con teclado
  await pag.click('.c-hud:not([hidden]) button:has-text("Lista")');
  await esperar(() => pag.$('.lista3d table'));
  await pag.keyboard.type('guia principal');
  await esperar(async () => (await pag.$$('.lista3d tbody tr')).length === 1);
  await pag.keyboard.press('ArrowDown'); await pag.keyboard.press('Enter');
  await esperar(async () => (await pag.textContent('.c-ficha:not([hidden]) h3')) === 'Guía principal');
  paso('«Lista»: filtrar (sin tildes), flechas y Enter eligen la nota');
  if (await pag.$('.lista3d')) await pag.keyboard.press('Escape');
  await M(() => window.__lince.CONST.soltar());

  // un tema de Graphify lista sus archivos
  await esperar(async () => (await diag()).puntosGrafo > 0, 30000);
  await M(() => { const c = window.__lince.CONST; c.elegirTema(c.grafo.items.findIndex(x => x.com)); });
  await esperar(async () => (await pag.textContent('.c-ficha:not([hidden])')).includes('Archivos del tema'));
  paso('tema de Graphify → sus archivos');
  await M(() => window.__lince.CONST.soltar());
  // v20-3 · árbol de Archivos ↔ cerebro
  await aSector('orbes'); await enSector('orbes');
  await pag.locator('.tab', {hasText: 'boveda'}).first().click();
  await pag.click('button.d-tab[aria-label="Memoria"]');
  await pag.click('button.d-tab[aria-label="Archivos"]'); await enSector('archivos');
  paso('abrir la pestaña lateral Archivos vuela al cerebro');
  await esperar(async () => !(await M(() => window.__lince.CONST.estado.cargando)));
  await M(() => window.__lince.CONST.soltar());
  const fila = rel => `#arbol li[data-rel="${rel}"] > button`;
  await esperar(() => pag.$(fila('qa')), 30000);
  const pos0 = await M(() => window.__lince.M.camara.position.toArray());
  await pag.click(fila('qa'));
  await esperar(async () => (await M(() => window.__lince.CONST.estado.carpeta?.nombre)) === 'QA');
  await esperar(async () => (await pag.textContent('.c-ficha:not([hidden])')).includes('nota(s) en la carpeta'));
  await esperar(async () => (await pag.evaluate(p => window.__lince.M.camara.position.toArray().some((x, i) => Math.abs(x - p[i]) > 20), pos0)), 20000);
  paso('carpeta del árbol → racimo encuadrado, resto atenuado y ficha');
  if (!reducido) { await dormir(900); await pag.screenshot({path: join(capturas, 'captura-v20-2.png')}); }
  if (!(await pag.$(fila('qa/guia.md')))) await pag.click(fila('qa')); // con el árbol a la vista, una estrella pudo dejarla ya abierta (y el clic la cerró)
  await esperar(() => pag.$(fila('qa/guia.md')));
  const antesDestellos = await M(() => window.__lince.CONST.estado.destellos ?? 0);
  await pag.hover(fila('qa/guia.md'));
  if (!reducido) await esperar(async () => (await M(() => window.__lince.CONST.estado.destellos ?? 0)) > antesDestellos);
  await pag.click(fila('qa/guia.md'));
  await esperar(async () => (await pag.textContent('.c-ficha:not([hidden]) h3')) === 'Guía principal');
  paso('archivo del árbol → su estrella y su ficha (destello al pasar por encima)');
  // al revés: clic en una estrella → se despliega y marca en el árbol
  await M(() => window.__lince.CONST.soltar());
  await dormir(reducido ? 400 : 1500);
  const otra = await M(() => { const c = window.__lince.CONST; const el = window.__lince.M.renderer.domElement, b = el.getBoundingClientRect();
    for (const n of c.notas().filter(x => x.ruta.split('/').length === 3)) { const p = c.enPantalla(n.nodo); if (p && document.elementFromPoint(p.x, p.y) === el && c.picar(p.x - b.left, p.y - b.top) === n.nodo) return {...p, ruta: n.ruta}; } return null; });
  assert.ok(otra, 'hay una estrella clicable en una subcarpeta');
  await pag.mouse.click(otra.x, otra.y);
  await esperar(async () => (await pag.evaluate(() => document.querySelector('#arbol .sel3d')?.closest('li').dataset.rel)) === otra.ruta.toLowerCase(), 20000);
  paso(`estrella → «${otra.ruta}» desplegada y marcada en el árbol`);
  await M(() => window.__lince.CONST.soltar());
  // de vuelta: la constelación no cuesta nada en las órbitas
  await aSector('orbes'); await enSector('orbes'); await dormir(600);
  assert.equal((await diag()).visible, false);
  assert.equal((await ed()).visible, false);
  assert.equal((await pag.$$('.c-hud:not([hidden]), .c-ficha:not([hidden])')).length, 0);
  // v28.1: cada pestaña abierta desde el historial es otro sistema director; esas llamadas son suyas, no de la constelación.
  await M(() => { const s = window.__lince.M.sesiones3d; for (const id of s.ids()) s.sol(id).grupo.visible = false; });
  await dormir(300);
  const alVolver = await llamadas();
  await M(() => { const s = window.__lince.M.sesiones3d; for (const id of s.ids()) s.sol(id).grupo.visible = true; });
  // v29: los orbes giran y entran o salen del cuadro (unas pocas llamadas arriba o abajo); lo que importa es que la constelación
  // y el historial no dibujen NADA en las órbitas.
  const dibujanFuera = await M(() => { const L = window.__lince, R = L.M.renderer; let n = 0; const tocados = [];
    for (const g of [L.CONST?.grupo, L.EPIS?.grupo].filter(Boolean)) g.traverse(o => { if (o.isMesh || o.isPoints || o.isLine || o.isSprite) { const p = o.onBeforeRender; o.onBeforeRender = () => { n++; }; tocados.push([o, p]); } });
    R.render(L.M.escena, L.M.camara); for (const [o, p] of tocados) o.onBeforeRender = p; return n; });
  assert.equal(dibujanFuera, 0, 'la constelación y el historial no dibujan en las órbitas');
  assert.ok(alVolver <= baseOrbes + 10, `órbitas sin llamadas extra: ${baseOrbes} → ${alVolver}`);
  paso(`en las órbitas la constelación está apagada (${baseOrbes} → ${alVolver} llamadas)`);

  assert.deepEqual(errores, [], 'errores de página: ' + errores.join(' | '));
  console.log('\nE2E constelación OK (fases 0, 3, 4 y 5' + (reducido ? ', reducido' : '') + ')');
  await fin(0);
} catch (e) {
  console.error('FALLÓ:', e.message);
  await fin(1);
}