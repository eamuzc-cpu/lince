// E2E de Configuración → «Llaves de API» (v15). Lince AISLADO (puerto, carpeta, datos y %LOCALAPPDATA% temporales; NO toca tus llaves)
// contra un «NVIDIA» falso que contesta 401/200 según cómo termine la llave. Comprueba: fila por variable, origen (Windows / Lince),
// últimos 4 (nunca la llave entera: ni en la API, ni en el DOM, ni en disco), Cambiar, Probar (401 mostrado), Borrar con
// confirmación, Agregar variable, y que el agente recibe la llave guardada en Lince (no la de Windows) y el que no la declara, ninguna.
//
//   node tests/e2e/llaves.mjs        (necesita `cargo build --release` y Playwright)     Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, CAPTURA
import {spawn} from 'node:child_process';
import {createServer} from 'node:http';
import {createRequire} from 'node:module';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'release', 'lince.exe');
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
const captura = process.env.CAPTURA ?? join(raiz, '.equipo', 'captura-v15.png');
assert.ok(existsSync(exe), `falta ${exe}: corre cargo build --release`);
assert.ok(core && navegador, 'faltan Playwright o el navegador');
const {chromium} = createRequire(import.meta.url)(core);
const dormir = ms => new Promise(r => setTimeout(r, ms));

// ---- el «NVIDIA» falso: 401 si la llave termina en «mala», 200 en cualquier otro caso. Apunta lo que recibe. ----
const recibidas = [];
const falso = createServer((req, res) => {
  let cuerpo = ''; req.on('data', d => { cuerpo += d; });
  req.on('end', () => { const auth = req.headers.authorization ?? ''; recibidas.push({url: req.url, auth, cuerpo}); res.statusCode = auth.endsWith('mala') ? 401 : 200; res.end('{}'); });
});
await new Promise(r => falso.listen(0, '127.0.0.1', r));
const baseFalsa = `http://127.0.0.1:${falso.address().port}/v1`;

const PUERTO = 7996, URL = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-llaves-'));
const local = join(tmp, 'local'), proyecto = join(tmp, 'proyecto');
for (const d of [local, proyecto]) mkdirSync(d);
const WIN_MALA = 'nvapi-DeWindowsXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXXmala'; // la «variable de Windows» de este Lince (falsa y mala)
const LINCE_BUENA = 'nvapi-DeLinceYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYYbuena';
const toml = readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(proyecto)}`)
  + `\n[[agentes]]\nid = "espia"\nnombre = "Espía"\nmodelo = "prueba"\nrol = "imprime el largo de NVIDIA_API_KEY"\ncolor = "#FF00FF"\nformato = "texto"\nentrada = "archivo"\nenv_permitidas = ["NVIDIA_API_KEY"]\n`
  + `comando = ["powershell", "-NoProfile", "-Command", "Write-Output ('LARGO=' + $env:NVIDIA_API_KEY.Length)", "{pedido_corto}"]\n`
  + `\n[[agentes]]\nid = "ajeno"\nnombre = "Ajeno"\nmodelo = "prueba"\nrol = "no declara la llave"\ncolor = "#00FFFF"\nformato = "texto"\nentrada = "archivo"\n`
  + `comando = ["powershell", "-NoProfile", "-Command", "Write-Output ('LARGO=' + ('' + $env:NVIDIA_API_KEY).Length)", "{pedido_corto}"]\n`;
writeFileSync(join(tmp, 'lince.toml'), toml);
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, stdio: 'ignore',
  env: {...process.env, LOCALAPPDATA: local, NVIDIA_API_KEY: WIN_MALA, LINCE_NVIDIA_BASE: baseFalsa}});
let nav = null, ok = false;
const fin = async c => { try { await nav?.close(); } catch { /* ya cerrado */ } srv.kill(); falso.close(); await dormir(300); try { rmSync(tmp, {recursive: true, force: true}); } catch { /* temporal */ } process.exit(c); };
const paso = t => console.log('ok · ' + t);
const esperar = async (f, t = 10000) => { const t0 = Date.now(); while (Date.now() - t0 < t) { try { const v = await f(); if (v) return v; } catch { /* aún no */ } await dormir(100); } throw new Error('tiempo agotado: ' + f.toString().slice(0, 120)); };
const ult4 = s => s.slice(-4);

try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no escucha */ } await dormir(200); }
  const api = async (m, r, b) => { const x = await fetch(URL + r, {method: m, headers: {'content-type': 'application/json'}, body: b ? JSON.stringify(b) : undefined}); return {estado: x.status, texto: await x.text()}; };

  // 0. La API: nunca la llave entera
  let r = await api('GET', '/api/llaves'); assert.equal(r.estado, 200);
  let d = JSON.parse(r.texto), nv = d.llaves.find(l => l.nombre === 'NVIDIA_API_KEY');
  assert.deepEqual([nv.origen, nv.ultimos4], ['windows', '…' + ult4(WIN_MALA)]);
  assert.ok(nv.agentes.includes('nemotron') && nv.agentes.includes('espia') && !nv.agentes.includes('ajeno'), 'agentes que la declaran: ' + nv.agentes);
  assert.ok(!r.texto.includes(WIN_MALA) && !r.texto.includes(WIN_MALA.slice(6, 40)), 'la API no puede traer la llave');
  paso(`GET /api/llaves: una fila por variable (NVIDIA_API_KEY ← ${nv.agentes.join(', ')}), origen «windows», solo «…${ult4(WIN_MALA)}»`);

  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx0 = await nav.newContext({viewport: {width: 1360, height: 900}}); await ctx0.addInitScript(() => localStorage.setItem('lince.sin-aviso-carpeta', 'true')); const pag = await ctx0.newPage();
  const errores = []; pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL);
  await pag.waitForFunction(() => window.__lince?.activa?.S.cargado, null, {timeout: 20000});
  await pag.evaluate(() => window.__lince.abrirConfiguracion('llaves'));
  const fila = n => pag.locator(`.cfg-sub.llave[data-nombre="${n}"]`);
  await fila('NVIDIA_API_KEY').waitFor();
  const estado = () => fila('NVIDIA_API_KEY').locator('.llave-estado').textContent();
  assert.match(await estado(), /variable de Windows/); assert.ok((await estado()).includes('termina en …' + ult4(WIN_MALA)));
  paso('Configuración → Llaves de API: la fila dice «tomada de la variable de Windows · termina en …' + ult4(WIN_MALA) + '»');

  // 1. Probar la de Windows (mala) → 401 mostrado
  await fila('NVIDIA_API_KEY').getByRole('button', {name: 'Probar'}).click();
  await esperar(async () => /401/.test(await fila('NVIDIA_API_KEY').locator('.llave-res').textContent()));
  assert.equal(await fila('NVIDIA_API_KEY').locator('.llave-res').getAttribute('data-e'), 'no');
  assert.equal(recibidas.length, 1); assert.equal(recibidas[0].auth, 'Bearer ' + WIN_MALA); assert.equal(recibidas[0].url, '/v1/chat/completions');
  assert.ok(!recibidas[0].cuerpo.includes('nvapi'), 'la llave va en la cabecera, no en el cuerpo');
  await pag.screenshot({path: captura});
  paso('Probar con la llave mala → «NVIDIA rechazó la llave (401)…» en rojo; la llave solo viajó al proveedor');

  // 2. Cambiar (pegar la buena)
  await fila('NVIDIA_API_KEY').getByRole('button', {name: 'Cambiar'}).click();
  const campo = fila('NVIDIA_API_KEY').locator('input[type=password]');
  assert.equal(await campo.getAttribute('type'), 'password');
  await campo.fill(LINCE_BUENA);
  await fila('NVIDIA_API_KEY').getByRole('button', {name: 'Guardar llave'}).click();
  await esperar(async () => (await estado()).includes('guardada en Lince') && (await estado()).includes('…' + ult4(LINCE_BUENA)));
  assert.equal(await pag.locator('.cfg-sub.llave[data-nombre="NVIDIA_API_KEY"] input[type=password]').inputValue(), '', 'el campo queda vacío');
  const cuerpoPagina = await pag.evaluate(() => document.documentElement.outerHTML + document.body.innerText);
  assert.ok(!cuerpoPagina.includes(LINCE_BUENA) && !cuerpoPagina.includes(LINCE_BUENA.slice(6, 40)), 'la llave no está en el DOM');
  r = await api('GET', '/api/llaves'); assert.ok(!r.texto.includes(LINCE_BUENA.slice(6, 40)), 'ni en la API tras guardar');
  const enDisco = readFileSync(join(local, 'Lince', 'llaves.json'), 'utf8');
  assert.ok(!enDisco.includes(LINCE_BUENA) && !enDisco.includes(LINCE_BUENA.slice(6, 40)), 'en disco va cifrada (DPAPI)');
  assert.ok(!readFileSync(join(tmp, 'lince.toml'), 'utf8').includes(LINCE_BUENA.slice(6, 40)), 'nada en lince.toml');
  paso('Cambiar: se guarda cifrada en %LOCALAPPDATA%\\Lince; ni el DOM, ni la API, ni el disco, ni lince.toml la tienen en claro');

  // 3. Probar la guardada (Lince > Windows) → 200
  await fila('NVIDIA_API_KEY').getByRole('button', {name: 'Probar'}).click();
  await esperar(async () => /funciona/.test(await fila('NVIDIA_API_KEY').locator('.llave-res').textContent()));
  assert.equal(await fila('NVIDIA_API_KEY').locator('.llave-res').getAttribute('data-e'), 'ok');
  assert.equal(recibidas.at(-1).auth, 'Bearer ' + LINCE_BUENA, 'la de Lince gana a la de Windows');
  paso('Probar con la guardada → OK (200); el proveedor recibió la de Lince, no la de Windows');

  // 4. El agente recibe la de Lince; el que no la declara, ninguna
  const largo = async id => { const x = await api('POST', `/api/config/agentes/${id}/probar`); return (/LARGO=(\d+)/.exec(JSON.parse(x.texto).texto) ?? [])[1]; };
  assert.equal(await largo('espia'), String(LINCE_BUENA.length), 'el agente que la declara recibe la guardada en Lince');
  assert.equal(await largo('ajeno'), '0', 'el agente que no la declara no recibe ninguna (ni la de Lince ni la de Windows)');
  paso(`agente que declara NVIDIA_API_KEY ve la de Lince (largo ${LINCE_BUENA.length}, no ${WIN_MALA.length}); el que no la declara ve 0`);

  // 5. Borrar (con confirmación) → vuelve la de Windows
  await fila('NVIDIA_API_KEY').getByRole('button', {name: 'Borrar'}).click();
  await pag.locator('.velo .modal').last().getByRole('button', {name: 'Borrar'}).click();
  await esperar(async () => /variable de Windows/.test(await estado()));
  assert.ok(!existsSync(join(local, 'Lince', 'llaves.json')) || !readFileSync(join(local, 'Lince', 'llaves.json'), 'utf8').includes('NVIDIA_API_KEY'), 'ya no queda en disco');
  assert.equal(await largo('espia'), String(WIN_MALA.length), 'sin la de Lince vuelve la de Windows');
  paso('Borrar pide confirmación y deja la variable de Windows (el agente vuelve a ver la suya)');

  // 6. Agregar variable
  await pag.locator('.llave-alta input[type=text]').fill('mi_proveedor_api_key');
  await pag.locator('.llave-alta input[type=password]').fill('llave-de-otro-proveedor-0123456789');
  await pag.locator('.llave-alta').getByRole('button', {name: 'Agregar'}).click();
  await fila('MI_PROVEEDOR_API_KEY').waitFor();
  assert.match(await fila('MI_PROVEEDOR_API_KEY').locator('.llave-estado').textContent(), /guardada en Lince.*…6789/);
  await fila('MI_PROVEEDOR_API_KEY').getByRole('button', {name: 'Probar'}).click();
  await esperar(async () => /no hay una prueba/.test(await fila('MI_PROVEEDOR_API_KEY').locator('.llave-res').textContent().catch(() => '') + await pag.locator('.cfg-aviso').textContent()));
  const mala = await api('PUT', '/api/llaves/PATH', {valor: 'C:\\evil'}); assert.equal(mala.estado, 400, 'PATH no se acepta como llave');
  paso('Agregar variable (se normaliza a MAYÚSCULAS); sin prueba para proveedores desconocidos; PATH rechazado');

  assert.deepEqual(errores, [], 'errores de JS en la página');
  await nav.close(); nav = null; ok = true;
  console.log('E2E llaves: todo bien');
} catch (e) {
  console.error('E2E llaves FALLÓ:', e.message ?? e);
}
await fin(ok ? 0 : 1);
