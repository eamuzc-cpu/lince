// E2E v28 (móvil 412×915): la pestaña Agentes (lista, ficha, aprobar con confirmación), lo que el teléfono NO puede hacer,
// el observatorio con los sistemas hijos (cámara: principal / todos / uno), calidad 1 + «Reducido», estados vacío y sin conexión,
// y CERO violaciones de la CSP estricta de /movil. HOME y USERPROFILE falsos y carpeta temporal borrada al terminar.
//
//   node tests/e2e/movil-v28.mjs      (necesita cargo build y Playwright)
// Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, CAPTURA
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';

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

const PUERTO = 7994, URL = `http://127.0.0.1:${PUERTO}`;
const base = mkdtempSync(join(tmpdir(), 'lince-v28-'));
const tmp = join(base, 'lince'), vault = join(base, 'boveda'), home = join(base, 'home'), proyecto = join(base, 'proyecto');
for (const d of [tmp, vault, home, proyecto, join(tmp, 'memoria', 'sistemas')]) mkdirSync(d, {recursive: true});
mkdirSync(capturas, {recursive: true});
writeFileSync(join(tmp, 'lince.toml'), readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(vault)}`));
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});

/* Sistemas sembrados en memoria/sistemas (se cargan al abrir Lince; un «corriendo» queda «interrumpido»). */
const ahora = Math.floor(Date.now() / 1000);
const sis = (id, nombre, fase, extra = {}) => ({
  id, nombre, rol: 'Revisor de calidad', modelo: 'modelo-x', fase, motivo: '', turnos: 3, tokens: 12000, activo_ms: 180000, creado: ahora, escribe: true,
  contrato: {objetivo: 'Revisar el proyecto', fuera_de_alcance: '', carpeta: proyecto, criterio_exito: 'Tests en verde'},
  presupuesto: {turnos: 10, tokens: 200000, minutos: 30},
  equipo: [{id: 'lector', nombre: 'Lector', rol: 'lee código', modelo: 'modelo-x', escribe: false, mcp: []}, {id: 'editor', nombre: 'Editor', rol: 'edita', modelo: 'modelo-x', escribe: true, mcp: []}],
  bitacora: ['arrancó', `${nombre}: leyó 3 archivos`], ...extra,
});
const SEMILLA = [
  sis('x-esperando', 'Revisor', 'espera', {entrega: {resumen: 'Cambié dos archivos y los tests pasan.', archivos: ['M raiz.txt', 'A sub/nuevo.txt'], evidencia: '12 tests pasaron'}, archivos: ['M raiz.txt', 'A sub/nuevo.txt']}),
  sis('x-pausado', 'Auditor', 'pausado', {motivo: 'Presupuesto de turnos agotado', turnos: 10}),
  sis('x-error', 'Migrador', 'error', {motivo: 'falló la prueba final'}),
  sis('x-trabaja', 'Traductor', 'corriendo'),
  sis('x-api', 'Probador', 'espera', {entrega: {resumen: 'Solo para la API', archivos: [], evidencia: ''}}),
];
for (const s of SEMILLA) writeFileSync(join(tmp, 'memoria', 'sistemas', `${s.id}.json`), JSON.stringify(s, null, 2));

const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, HOME: home, USERPROFILE: home, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav = null;
const fin = async codigo => { try { await nav?.close(); } catch { /* ya cerrado */ } srv.kill(); await dormir(300); try { rmSync(base, {recursive: true, force: true}); } catch { /* temporal */ } process.exit(codigo); };
process.on('SIGINT', () => fin(130));
const paso = t => console.log('ok · ' + t);
const esperar = async (f, t = 20000) => { const t0 = Date.now(); while (Date.now() - t0 < t) { try { const v = await f(); if (v) return v; } catch { /* aún no */ } await dormir(100); } throw new Error('tiempo agotado esperando: ' + f.toString().slice(0, 140)); };
const api = async (m, ruta, cuerpo) => { const r = await fetch(URL + ruta, {method: m, headers: {'content-type': 'application/json'}, body: cuerpo ? JSON.stringify(cuerpo) : undefined}); return {estado: r.status, texto: await r.text()}; };

try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no escucha */ } await dormir(200); }

  /* ---------- servidor: lista recortada, CSP y lo que el móvil no puede pedir ---------- */
  const lista = JSON.parse((await api('GET', '/api/movil/sistemas')).texto).sistemas;
  assert.equal(lista.length, 5, `los 5 sistemas sembrados: ${JSON.stringify(lista.map(s => [s.id, s.estado]))}`);
  const porId = Object.fromEntries(lista.map(s => [s.id, s]));
  assert.equal(porId['x-esperando'].estado, 'aprobacion');
  assert.equal(porId['x-trabaja'].estado, 'pausado', 'un «corriendo» al abrir queda interrumpido = pausado');
  assert.ok(!JSON.stringify(lista).includes(proyecto.replaceAll('\\', '\\\\')), 'la carpeta absoluta no viaja al teléfono');
  paso('lista recortada: estados correctos y sin rutas del PC');

  const pagina = await fetch(`${URL}/movil`);
  const csp = pagina.headers.get('content-security-policy') ?? '';
  assert.match(csp, /script-src 'self' 'sha256-/);
  assert.ok(!csp.includes('unsafe-inline'), 'sin unsafe-inline');
  paso('/movil sirve la CSP estricta');

  const sinConfirmar = await api('POST', '/api/movil/sistemas/x-api/aprobar', {});
  assert.equal(sinConfirmar.estado, 428, 'aprobar pide confirmación');
  for (const accion of ['revertir', 'archivar', 'ampliar', 'lanzar', 'volver-version', 'deshacer-definicion']) {
    assert.equal((await api('POST', `/api/movil/sistemas/x-esperando/${accion}`, {})).estado, 403, `${accion} no existe desde el móvil`);
  }
  assert.equal((await api('POST', '/api/movil/sistemas/x-api/rechazar', {confirmar: true, revertir: true})).estado === 200, true, 'rechazar con confirmación funciona…');
  const trasRechazar = JSON.parse((await api('GET', '/api/movil/sistemas/x-api')).texto);
  assert.equal(trasRechazar.estado, 'inactivo', '…y la entrega queda rechazada (el efímero se archiva solo y sale de la lista)');
  paso('aprobar exige confirmar; revertir/archivar/etc. dan 403; «revertir:true» al rechazar se ignora');

  /* ---------- pantalla de teléfono ---------- */
  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const nuevoCtx = async (ajustes = {calidad: 3}) => {
    const ctx = await nav.newContext({viewport: {width: 412, height: 915}, deviceScaleFactor: 2, isMobile: true, hasTouch: true, serviceWorkers: 'block'});
    await ctx.addInitScript(a => {
      localStorage.setItem('lince.sin-aviso-carpeta', 'true');
      localStorage.setItem('lince.ajustes', JSON.stringify(a));
      window.__csp = [];
      addEventListener('securitypolicyviolation', e => window.__csp.push(`${e.violatedDirective} ${e.blockedURI}`));
    }, ajustes);
    return ctx;
  };
  const ctx = await nuevoCtx();
  const pag = await ctx.newPage();
  const errores = [];
  pag.on('pageerror', e => errores.push(e.message));
  const posts = [];
  pag.on('request', r => { if (r.method() === 'POST' && r.url().includes('/api/movil/sistemas/')) posts.push({url: r.url(), cuerpo: r.postData()}); });
  // La ficha real no tiene git en esta prueba: se le agregan archivos con +/− para ver cómo se muestra el resumen.
  await pag.route('**/api/movil/sistemas/x-esperando', async r => {
    if (r.request().method() !== 'GET') return r.continue();
    const real = await (await r.fetch()).json();
    real.entrega = {...real.entrega, archivos: [{ruta: 'raiz.txt', estado: 'M', mas: 12, menos: 3}, {ruta: 'sub/nuevo.txt', estado: 'A', mas: 40, menos: 0}]};
    return r.fulfill({json: real});
  });
  await pag.goto(URL + '/movil');
  await esperar(() => pag.evaluate(() => !!window.__agentes), 20000);

  // Pestaña Agentes
  await pag.click('.tabs button[data-v="agentes"]');
  await esperar(async () => (await pag.locator('.tarjeta-sis').count()) === 4).catch(async e => { console.log('# lista', JSON.stringify(await pag.evaluate(() => window.__agentes.lista.map(s => [s.id, s.estado]))), '| html:', (await pag.locator('#agentes-lista').innerText()).slice(0, 200), '| errores:', errores.join(' | ')); throw e; });
  const orden = await pag.locator('.tarjeta-sis header b').allTextContents();
  assert.equal(orden[0], 'Revisor', `lo que espera tu OK va primero: ${orden}`);
  assert.equal(await pag.locator('#globo-agentes').textContent(), '1', 'el globo cuenta lo que espera tu decisión');
  await pag.screenshot({path: join(capturas, 'captura-v28-agentes.png')});
  paso('pestaña Agentes: 4 sistemas, el de la entrega primero y globo «1»');

  // Ficha + aprobar con confirmación
  await pag.locator('.tarjeta-sis').first().click();
  await esperar(() => pag.locator('#hoja[open] h2:has-text("Entrega")').count());
  const ficha = await pag.locator('#hoja-cuerpo').innerText();
  for (const dato of ['Cambié dos archivos', '2 archivos · +52 −3', 'raiz.txt', '+40 −0', '12 tests pasaron', 'Lector', 'Bitácora']) assert.ok(ficha.toLowerCase().includes(dato.toLowerCase()), `la ficha muestra «${dato}»:\n${ficha}`);
  assert.ok(!/revertir/i.test(await pag.locator('#hoja-cuerpo button').allTextContents().then(t => t.join('|'))), 'ningún botón de revertir');
  await pag.screenshot({path: join(capturas, 'captura-v28-ficha.png')});
  await pag.locator('#hoja-cuerpo button:has-text("Aprobar e integrar")').click();
  await esperar(() => pag.locator('#hoja-cuerpo button:has-text("Sí, aprobar e integrar")').count());
  assert.equal(posts.length, 0, 'el primer toque NO manda nada');
  await pag.screenshot({path: join(capturas, 'captura-v28-aprobar.png')});
  await pag.locator('#hoja-cuerpo button:has-text("Sí, aprobar e integrar")').click();
  await esperar(() => posts.length === 1);
  assert.match(posts[0].url, /\/x-esperando\/aprobar$/);
  assert.deepEqual(JSON.parse(posts[0].cuerpo), {confirmar: true}, 'el segundo toque manda solo la confirmación');
  paso('ficha con resumen de la entrega; aprobar pide un segundo toque y manda solo {confirmar:true}');
  await pag.locator('#hoja-x').click();

  // Observatorio con los hijos
  await pag.click('.tabs button[data-v="mapa"]');
  await esperar(() => pag.evaluate(() => window.__escena.camara()?.hijos >= 3), 30000);
  const c0 = await pag.evaluate(() => window.__escena.camara());
  assert.equal(c0.modo, 'principal');
  assert.ok(c0.sondas >= 4, `los sistemas traen sus subagentes (${c0.sondas} sondas)`);
  assert.ok(await pag.locator('.chip-enc').count() >= 5, 'barra de encuadre: Principal, Todos y los sistemas que quedan (el aprobado se archivó)');
  const dist = c => Math.hypot(...c.p.map((v, i) => v - c.t[i]));
  await pag.click('.chip-enc:has-text("Todos")');
  await esperar(async () => (await pag.evaluate(() => window.__escena.camara())).modo === 'todos');
  await dormir(1300);
  const cT = await pag.evaluate(() => window.__escena.camara());
  assert.ok(dist(cT) > dist(c0) * 1.5, `«Todos» aleja la cámara (${dist(c0).toFixed(0)} → ${dist(cT).toFixed(0)})`);
  await pag.screenshot({path: join(capturas, 'captura-v28-escena-todos.png')});
  await pag.click('.chip-enc:has-text("Auditor")');
  await esperar(async () => (await pag.evaluate(() => window.__escena.camara())).foco === 'x-pausado');
  await dormir(1300);
  const cH = await pag.evaluate(() => window.__escena.camara());
  console.log('# distancias: principal', dist(c0).toFixed(0), 'todos', dist(cT).toFixed(0), 'hijo', dist(cH).toFixed(0), JSON.stringify(cH.t.map(v => Math.round(v))));
  assert.ok(dist(cH) < dist(cT) / 4 && Math.hypot(...cH.t) > 1000, `tocar un sistema vuela la cámara hasta él (a ${dist(cH).toFixed(0)} u)`);
  await pag.screenshot({path: join(capturas, 'captura-v28-escena.png')});
  await pag.click('.chip-enc:has-text("Principal")');
  await esperar(async () => (await pag.evaluate(() => window.__escena.camara())).modo === 'principal');
  paso('observatorio: sistemas hijos con sondas; Todos aleja, un sistema acerca, Principal vuelve');

  assert.deepEqual(await pag.evaluate(() => window.__csp), [], 'cero violaciones de la CSP');
  assert.deepEqual(errores, [], 'sin errores de página: ' + errores.join(' | '));
  paso('cero violaciones de CSP y cero errores de página');

  // Calidad 1 + Reducido: sin sondas ni vuelo animado
  const ctx1 = await nuevoCtx({calidad: 1, movimiento: 'reducido'});
  const p1 = await ctx1.newPage();
  await p1.goto(URL + '/movil');
  await dormir(800); // con calidad 1 el observatorio se rehace una vez al aplicar los ajustes
  const c1 = await esperar(async () => { const c = await p1.evaluate(() => window.__escena.camara()); return c?.hijos >= 3 ? c : null; }, 30000);
  assert.equal(c1.sondas, 0, 'calidad 1: sin sondas');
  await p1.click('.chip-enc:has-text("Traductor")');
  assert.equal((await p1.evaluate(() => window.__escena.camara())).foco, 'x-trabaja', 'reducido: salta de una vez al sistema');
  assert.deepEqual(await p1.evaluate(() => window.__csp), [], 'cero violaciones también en calidad 1');
  await p1.screenshot({path: join(capturas, 'captura-v28-escena-calidad1.png')});
  paso('calidad 1: sin sondas; «Reducido»: la cámara salta sin animar');

  // Estados vacío y sin conexión
  const vacio = await (await nuevoCtx()).newPage();
  await vacio.route('**/api/movil/sistemas', r => r.request().method() === 'GET' ? r.fulfill({json: {sistemas: []}}) : r.continue());
  await vacio.goto(URL + '/movil');
  await esperar(() => vacio.evaluate(() => !!window.__agentes));
  await vacio.click('.tabs button[data-v="agentes"]');
  await esperar(async () => (await vacio.locator('#agentes-lista').innerText()).includes('Todavía no hay sistemas'));
  paso('estado vacío de Agentes con explicación');
  const caido = await (await nuevoCtx()).newPage();
  await caido.route('**/api/movil/sistemas', r => r.request().method() === 'GET' ? r.abort() : r.continue());
  await caido.goto(URL + '/movil');
  await esperar(() => caido.evaluate(() => !!window.__agentes));
  await caido.click('.tabs button[data-v="agentes"]');
  await esperar(async () => (await caido.locator('#agentes-lista').innerText()).includes('Sin conexión con tu PC'));
  assert.equal(await caido.locator('#agentes-lista button:has-text("Reintentar")').count(), 1, 'se puede reintentar');
  await caido.screenshot({path: join(capturas, 'captura-v28-sin-conexion.png')});
  paso('estado de error de Agentes con «Reintentar»');

  console.log('\nTODO OK · movil-v28');
  await fin(0);
} catch (e) {
  console.error('FALLÓ:', e.message ?? e);
  await fin(1);
}
