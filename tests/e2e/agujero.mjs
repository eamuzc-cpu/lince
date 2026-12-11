// Historial v29: corrimiento al rojo, agujero negro que se come lo que pasa de 50, arrastrar al agujero borra,
// y el clic en una conversación viaja hasta ella y abre su chat.
//   GPU=1 CAPTURA=<carpeta> node tests/e2e/agujero.mjs
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {DatabaseSync} from 'node:sqlite';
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
const {chromium} = createRequire(import.meta.url)(core);
const gpu = process.env.GPU === '1';
const dormir = ms => new Promise(r => setTimeout(r, ms));

const PUERTO = 7997, URL_ = `http://127.0.0.1:${PUERTO}`, TOTAL = 53;
const tmp = mkdtempSync(join(tmpdir(), 'lince-agujero-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto');
for (const d of [orq, proyecto, join(tmp, 'local'), join(tmp, 'casa')]) mkdirSync(d, {recursive: true});
writeFileSync(join(orq, 'lince.toml'), `[servidor]
puerto = ${PUERTO}
[proyecto]
carpeta = ${JSON.stringify(proyecto)}
[[modelos]]
id = "falso"
nombre = "Falso"
comando = ["node", "-e", "console.log('ok')"]
formato = "texto"
entrada = "stdin"
puede_dirigir = true
puede_editar = true
[director]
id = "director"
nombre = "Director"
modelo_id = "falso"
[[agentes]]
id = "a"
nombre = "Puesto a"
modelo_id = "falso"
rol = "x"
`);
const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, env: {...process.env, USERPROFILE: join(tmp, 'casa'), LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
process.on('exit', () => { try { srv.kill(); } catch { /* ya salió */ } });
let nav;
try {
  for (const t0 = Date.now(); Date.now() - t0 < 30000;) { if (await fetch(URL_).then(r => r.ok, () => false)) break; await dormir(300); }
  // 53 conversaciones, una por hora: c00 la más nueva … c52 la más antigua.
  const db = new DatabaseSync(join(orq, 'memoria', 'lince.db'));
  const ahora = Date.now(), hora = 3600000;
  const conv = db.prepare('INSERT INTO conversaciones (id, sesion_id, titulo, carpeta, creada, actualizada, estado) VALUES (?, ?, ?, ?, ?, ?, ?)');
  const ev = db.prepare('INSERT INTO eventos (conversacion_id, seq, ts, tipo, de, texto, payload_json) VALUES (?, ?, ?, ?, ?, ?, ?)');
  for (let k = 0; k < TOTAL; k++) {
    const id = `c${String(k).padStart(2, '0')}`, ts = ahora - (k + 1) * hora;
    conv.run(id, `s${k}`, `Conversación ${k}`, proyecto, ts, ts, 'ok');
    ev.run(id, 1, ts, 'chat', 'usuario', `Pedido ${k}`, JSON.stringify({t: 'chat', de: 'usuario', texto: `Pedido ${k}`, n: 1, ts}));
  }
  db.close();

  nav = await chromium.launch({executablePath: navegador, headless: !gpu, args: gpu ? [] : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const pag = await (await nav.newContext({viewport: {width: 1400, height: 900}})).newPage();
  const errores = [];
  pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL_);
  await pag.waitForFunction(() => window.__lince?.M.ok, null, {timeout: 60000});
  const ed = () => pag.evaluate(() => window.__lince.EPIS.diagnostico());
  const esperar = async (f, ms = 20000) => { for (const t0 = Date.now(); Date.now() - t0 < ms; await dormir(200)) { const v = await f(); if (v) return v; } throw new Error('tiempo agotado'); };
  const captura = n => process.env.CAPTURA ? pag.screenshot({path: join(process.env.CAPTURA, `captura-agujero-${n}.png`)}) : null;
  const vivas = () => fetch(`${URL_}/api/historial`).then(r => r.json()).then(d => d.conversaciones.filter(c => /^c\d\d$/.test(c.id)).length);

  // 1. Al entrar al historial, las 3 más antiguas (c50–c52) caen al agujero; quedan 50.
  await pag.keyboard.press('Alt+4');
  await esperar(async () => (await ed()).conversaciones === TOTAL);
  await dormir(1500); await captura('1-cayendo');
  await esperar(async () => (await ed()).conversaciones === 50, 30000);
  assert.equal(await vivas(), 50, 'el servidor tiene 50');
  await dormir(1200); await captura('2-corrimiento');
  console.log('ok · las 3 más antiguas cayeron al agujero (quedan 50)');

  // 2. Arrastrar la conversación 10 al agujero la borra.
  const desde = await pag.evaluate(() => { const x = window.__lince.EPIS; return x.enPantalla(x.nodoDeConversacion('c10')); });
  const hoyo = (await ed()).agujero;
  assert.ok(desde && hoyo, 'estrella y agujero en pantalla');
  await pag.mouse.move(desde.x, desde.y); await pag.mouse.down();
  for (let k = 1; k <= 12; k++) { await pag.mouse.move(desde.x + (hoyo.x - desde.x) * k / 12, desde.y + (hoyo.y - desde.y) * k / 12); await dormir(30); }
  await pag.mouse.up();
  await dormir(600); await captura('3-arrastrada');
  await esperar(async () => (await ed()).conversaciones === 49, 15000);
  assert.ok(await pag.evaluate(() => window.__lince.EPIS.nodoDeConversacion('c10')) < 0, 'c10 ya no está');
  console.log('ok · arrastrar al agujero la borra (quedan 49)');

  // 3. Deshacer la saca del agujero.
  await pag.click('.c-hud .c-info button:has-text("Deshacer")');
  await esperar(async () => (await ed()).conversaciones === 50);
  console.log('ok · deshacer la recupera');

  // 4. Clic en la conversación más nueva: viaja hasta ella y abre su chat (sector Órbitas, pestaña nueva).
  const c0 = await pag.evaluate(() => { const x = window.__lince.EPIS; return x.enPantalla(x.nodoDeConversacion('c00')); });
  await pag.mouse.click(c0.x, c0.y);
  await dormir(700); await captura('4-viaje');
  assert.ok((await ed()).viajando, 'la cámara viaja a la estrella');
  await esperar(async () => pag.evaluate(() => window.__lince.M.sector === 'orbes' && !window.__lince.M.vuelo));
  await dormir(2500); await captura('5-director');
  assert.equal(await pag.evaluate(() => window.__lince.activa?.conversacion), 'c00', 'su chat quedó en la pestaña visible');
  console.log('ok · el clic viaja a la estrella y abre la conversación');

  console.log(errores.length ? `ERRORES: ${errores.join(' | ')}` : 'sin errores en la página');
  assert.equal(errores.length, 0);
  console.log('TODO OK');
} finally {
  await nav?.close();
  srv.kill();
  if (!process.env.CONSERVAR) { await dormir(1500); try { rmSync(tmp, {recursive: true, force: true, maxRetries: 8, retryDelay: 500}); } catch { /* queda para la próxima limpieza */ } }
}
