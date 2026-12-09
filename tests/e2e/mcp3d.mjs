// E2E v20-4 (constelación de Herramientas): tres servidores MCP falsos (ok, fallo y auth) sobre el cristal, con los
// usos que ya muestra el Historial y los agentes reales de la configuración; se entra al sector, se clica uno y se usa
// una herramienta. Los dos endpoints se interceptan: no hace falta `claude mcp list`.
//
//   node tests/e2e/mcp3d.mjs      (necesita cargo build y Playwright)
// Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, CAPTURA, MOVIMIENTO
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
assert.ok(existsSync(capturas), 'falta la carpeta de capturas: ' + capturas);
const {chromium} = createRequire(import.meta.url)(core);
const dormir = ms => new Promise(r => setTimeout(r, ms));

const PUERTO = 7995, URL = `http://127.0.0.1:${PUERTO}`;
const base = mkdtempSync(join(tmpdir(), 'lince-v20-4-'));
const tmp = join(base, 'lince'), vault = join(base, 'boveda'), home = join(base, 'home');
mkdirSync(tmp, {recursive: true}); mkdirSync(vault, {recursive: true}); mkdirSync(home, {recursive: true});
writeFileSync(join(tmp, 'lince.toml'), readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(vault)}`));
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
const modo = process.env.MOVIMIENTO ?? 'animado';

/* ---------- servidores falsos (formato de api.rs::mcp_api y api_const::mcp) ---------- */
// `agentes` son ids reales de lince.toml: el cristal los dibuja con su nombre y su color.
const SERVIDORES = [
  {nombre: 'comfyui', origen: 'usuario', destino: 'cmd /c npx -y comfyui-mcp', estado: 'ok', detalle: '', asignable: true, agentes: ['implementador', 'explorador']},
  {nombre: 'docker-mcp', origen: 'usuario', destino: 'docker mcp gateway run', estado: 'fallo', detalle: 'CONNECTION_CLOSED: Connection closed', asignable: true, agentes: ['implementador']},
  {nombre: 'figma', origen: 'plugin', destino: 'https://mcp.figma.com/mcp', estado: 'auth', detalle: 'Needs authentication', asignable: false, agentes: ['revisor']},
];
// `{servidor_normalizado: [{nombre, usos}]}`: `norm` de mcp3d cambia lo que no sea [A-Za-z0-9_-] por «_».
const USOS = {herramientas: {
  comfyui: [{nombre: 'queue_prompt', usos: 4}, {nombre: 'list_workflows', usos: 7}],
  'docker-mcp': [{nombre: 'mcp_gateway_status', usos: 2}],
  figma: [{nombre: 'get_file', usos: 5}],
}};
const N_HERRAMIENTAS = 4, N_AGENTES = 3;

const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, USERPROFILE: home, HOME: home, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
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
  await ctx.addInitScript(() => { localStorage.setItem('lince.sin-aviso-carpeta', 'true'); localStorage.setItem('lince.hud', '1'); });
  const pag = await ctx.newPage();
  const errores = [];
  pag.on('pageerror', e => { errores.push('página: ' + e.message); console.log('   [error de página]', e.message.slice(0, 200)); });
  pag.on('console', m => {
    if (m.type() !== 'error') return;
    const t = m.text();
    if (/favicon|ERR_ABORTED/i.test(t)) return; // ruido del navegador, no de la app
    errores.push('consola: ' + t); console.log('   [consola]', t.slice(0, 200));
  });
  // Los dos endpoints del panel y del cristal, interceptados (nada de `claude mcp list`).
  let pedidos = 0;
  const responder = (cuerpo, ruta) => { pedidos++; return ruta.fulfill({status: 200, contentType: 'application/json', body: JSON.stringify(cuerpo)}); };
  await pag.route('**/api/mcp', ruta => responder({cargando: false, error: null, ts: Math.floor(Date.now() / 1000), destinos: ['implementador'], mcp: SERVIDORES}, ruta));
  await pag.route('**/api/constelacion/mcp', ruta => responder(USOS, ruta));
  // Sin giro automático: el clic y las capturas necesitan una cámara quieta.
  {
    const c = await (await fetch(URL + '/api/config')).json();
    const r = await fetch(URL + '/api/config/apariencia', {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({...c.prefs.apariencia, constelacion_girar: false})});
    assert.ok(r.ok, 'apariencia guardada');
  }
  const M = f => pag.evaluate(f);
  const ev = (f, a) => pag.evaluate(f, a);
  await pag.goto(URL);
  await pag.waitForFunction(() => window.__lince?.M?.ok, null, {timeout: 40000});

  // FASE · el sector Herramientas
  await pag.click('button.d-tab[aria-label="MCP"]'); // el sector se abre desde su pestaña lateral
  const diag = () => M(() => window.__lince.HERR.diagnostico());
  await esperar(async () => (await diag()).servidores === 3, 40000);
  await esperar(async () => !(await M(() => window.__lince.M.vuelo)), 20000);
  await dormir(900);
  let d = await diag();
  assert.equal(d.visible, true, 'el cristal está a la vista');
  assert.equal(d.herramientas, N_HERRAMIENTAS, `una herramienta por uso registrado: ${d.herramientas}`);
  assert.equal(d.agentes, N_AGENTES, `los agentes reales que usan esos servidores: ${d.agentes}`);
  assert.equal(d.nodos, 3 + N_HERRAMIENTAS + N_AGENTES, `nodos del cristal: ${d.nodos}`);
  assert.ok(pedidos >= 2, 'se pidieron los dos endpoints');
  const hud = await pag.textContent('.c-hud:not([hidden]) .c-info');
  assert.match(hud, /3 servidores · 4 herramientas usadas/, 'el HUD cuenta servidores y herramientas: ' + hud);
  // los nombres tal cual llegan: servidores y herramientas
  const nodos = await M(() => window.__lince.HERR.nodos());
  for (const s of SERVIDORES) assert.ok(nodos.some(x => x.tipo === 'servidor' && x.nombre === s.nombre), `servidor «${s.nombre}» en el cristal`);
  assert.deepEqual(nodos.filter(x => x.tipo === 'herramienta').map(x => x.nombre).sort(), ['get_file', 'list_workflows', 'mcp_gateway_status', 'queue_prompt']);
  paso(`${d.servidores} servidores, ${d.herramientas} herramientas y ${d.agentes} agentes`);

  await pag.screenshot({path: join(capturas, 'captura-v20-4-forma.png')});

  // clic REAL en un servidor: su punto en pantalla (nodos() → enPantalla) y su ficha con nombre y estado
  const norm = n => n.replace(/[^A-Za-z0-9_-]/g, '_'); // lo mismo que mcp3d.js
  const ETIQUETA = {ok: 'conectado', fallo: 'falló', auth: 'pide autenticación'};
  const punto = nombre => ev(nombre => {
    const h = window.__lince.HERR, el = window.__lince.M.renderer.domElement, r = el.getBoundingClientRect();
    const x = h.nodos().find(n => n.tipo === 'servidor' && n.nombre === nombre);
    if (!x) return null;
    const q = h.enPantalla(x.i);
    if (!q || document.elementFromPoint(q.x, q.y)?.tagName !== 'CANVAS') return null;
    return h.picar(q.x - r.left, q.y - r.top) === x.i ? {...q, i: x.i} : null; // el clic caería en él
  }, nombre);
  // Se clica cuando la cámara ya paró y el punto cae en el lienzo (con SwiftShader el reencuadre tarda).
  const quietoEn = async (nombre, ms = 15000) => {
    const t0 = Date.now(); let previo = null;
    while (Date.now() - t0 < ms) {
      const q = await punto(nombre);
      if (q && previo && Math.hypot(q.x - previo.x, q.y - previo.y) < 1.5 && !(await M(() => window.__lince.M.vuelo))) return q;
      previo = q ?? null;
      await dormir(350);
    }
    return null;
  };
  let elegido = null, p = null;
  for (const nombre of ['comfyui', 'docker-mcp', 'figma']) {
    p = await quietoEn(nombre);
    if (p) { elegido = SERVIDORES.find(s => s.nombre === nombre); break; }
  }
  assert.ok(elegido && p, 'algún servidor se puede clicar en pantalla');
  await pag.mouse.click(p.x, p.y);
  await esperar(async () => (await M(() => document.querySelector('aside.c-ficha:not([hidden]) h3')?.textContent)) === elegido.nombre, 15000);
  assert.equal(await M(() => window.__lince.HERR.diagnostico().sel), p.i, 'el clic selecciona ese servidor');
  const ficha = await pag.textContent('aside.c-ficha:not([hidden])');
  assert.ok(ficha.includes('Servidor MCP') && ficha.includes(ETIQUETA[elegido.estado]), `la ficha muestra nombre y estado: ${ficha.slice(0, 200)}`);
  assert.ok(ficha.includes('Agentes que lo tienen'), 'la ficha lista sus agentes');
  const usosDe = USOS.herramientas[elegido.nombre].length;
  assert.ok(ficha.includes(`Herramientas usadas (${usosDe})`), `la ficha lista sus ${usosDe} herramienta(s)`);
  await dormir(800);
  await pag.screenshot({path: join(capturas, 'captura-v20-4.png')});
  paso(`clic en «${elegido.nombre}» → ficha con «${ETIQUETA[elegido.estado]}» y sus ${usosDe} herramienta(s)`);

  // clic en la fila del panel MCP → la cámara va a ese servidor
  await pag.click('#mcp li:has-text("docker-mcp") .nom');
  await esperar(async () => (await M(() => document.querySelector('aside.c-ficha:not([hidden]) h3')?.textContent)) === 'docker-mcp', 15000);
  const fila = (await M(() => window.__lince.HERR.nodos())).find(x => x.tipo === 'servidor' && x.nombre === 'docker-mcp');
  assert.equal((await diag()).sel, fila.i, 'la fila del panel selecciona su servidor');
  paso('fila «docker-mcp» del panel → su estrella');

  // un agente usa una herramienta: destella y diagnostico().usos sube
  const antes = (await diag()).usos;
  const HERRAMIENTA = USOS.herramientas[elegido.nombre][0].nombre;
  assert.equal(await ev(([a, n]) => window.__lince.HERR.usar(a, n), ['implementador', `mcp__${norm(elegido.nombre)}__${HERRAMIENTA}`]), true, 'usar() reconoce servidor y herramienta');
  const despues = await diag();
  assert.equal(despues.usos, antes + 1, `diagnostico().usos sube: ${antes} → ${despues.usos}`);
  // una herramienta desconocida de un servidor conocido también devuelve true (y recarga en 2 s)
  assert.equal(await ev(n => window.__lince.HERR.usar('explorador', n), `mcp__${norm(elegido.nombre)}__nueva-${Date.now()}`), true, 'usar() acepta una herramienta nueva del mismo servidor');
  assert.equal(await ev(() => window.__lince.HERR.usar('nadie', 'no-es-mcp')), false, 'usar() rechaza lo que no es mcp__servidor__herramienta');
  paso(`«mcp__${norm(elegido.nombre)}__${HERRAMIENTA}» → usos ${antes} → ${(await diag()).usos}`);

  assert.deepEqual(errores, [], 'errores de consola: ' + errores.join(' | '));
  console.log('\nE2E herramientas en 3D OK');
  await fin(0);
} catch (e) {
  console.error('FALLÓ:', e.message);
  await fin(1);
}
