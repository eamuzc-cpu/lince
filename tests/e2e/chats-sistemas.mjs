// Cada chat (pestaña) es un sistema director en la escena de Órbitas: «+» lo hace nacer, cambiar de pestaña lleva la cámara
// a su sistema y cerrarla lo apaga.   GPU=1 CAPTURA=<carpeta> node tests/e2e/chats-sistemas.mjs
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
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

const PUERTO = 7997, URL_ = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-chats-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto'), otro = join(tmp, 'otro');
for (const d of [orq, proyecto, otro, join(tmp, 'local'), join(tmp, 'casa')]) mkdirSync(d, {recursive: true});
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
${['explorador', 'implementador', 'revisor'].map(x => `[[agentes]]\nid = "${x}"\nnombre = "${x}"\nmodelo_id = "falso"\nrol = "x"\n`).join('')}`);
// HOME falso: el Lince aislado no levanta tus MCP ni llena el disco.
const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, env: {...process.env, USERPROFILE: join(tmp, 'casa'), LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
process.on('exit', () => { try { srv.kill(); } catch { /* ya salió */ } });
let nav;
try {
  for (const t0 = Date.now(); Date.now() - t0 < 30000;) { if (await fetch(URL_).then(r => r.ok, () => false)) break; await dormir(300); }
  nav = await chromium.launch({executablePath: navegador, headless: !gpu, args: gpu ? [] : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const pag = await (await nav.newContext({viewport: {width: 1400, height: 900}})).newPage();
  const errores = [];
  pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL_);
  await pag.waitForFunction(() => window.__lince?.M.ok, null, {timeout: 60000});
  await pag.evaluate(() => localStorage.setItem('lince.sin-aviso-carpeta', 'true'));
  await pag.keyboard.press('Escape');
  const captura = n => process.env.CAPTURA ? pag.screenshot({path: join(process.env.CAPTURA, `captura-chats-${n}.png`)}) : null;
  const estado = () => pag.evaluate(() => {
    const L = window.__lince, M = L.M, c = M.controles?.target ?? null;
    return {ids: M.sesiones3d.ids(), activa: L.activa.id, primera: [...L.sesiones.keys()][0], nace: M.efectos.sesionNace ?? 0,
      principalEsActivo: M.principal === M.solDeSesion([...L.sesiones.keys()][0]), centroActivo: M.principal.centro.toArray().map(Math.round),
      mira: c ? c.toArray().map(Math.round) : null, nodos: M.principal.nodos.size};
  });
  await dormir(1500);
  const e0 = await estado();
  assert.equal(e0.ids.length, 0, 'con una pestaña no hay sistemas extra');
  assert.ok(e0.principalEsActivo);
  await captura('0-una-pestana');

  // «+»: nace un sistema director nuevo con su equipo, y la cámara va hasta él.
  const nueva = await pag.evaluate(async c => (await window.__lince.crearSesion(c)).id, otro);
  await dormir(700); await captura('1-nacimiento-ignicion');
  await dormir(900); await captura('2-nacimiento-equipo');
  await dormir(2600); await captura('3-nacido');
  const e1 = await estado();
  console.log('tras «+»:', JSON.stringify(e1));
  assert.deepEqual(e1.ids, [nueva], 'la pestaña nueva tiene su sistema');
  assert.equal(e1.activa, nueva);
  assert.equal(e1.nace, 1, 'animación de nacimiento');
  assert.equal(e1.nodos, 3, 'explorador, implementador y revisor orbitan al director nuevo');
  assert.ok(!e1.principalEsActivo, 'el sistema vivo es el de la pestaña nueva');
  assert.ok(Math.hypot(e1.centroActivo[0], e1.centroActivo[2]) > 1000, 'el sistema nuevo está lejos del centro');

  // Volver a la primera pestaña: la cámara regresa al principal.
  await pag.evaluate(id => window.__lince.activar(id), e1.primera);
  await dormir(2200); await captura('4-de-vuelta');
  const e2 = await estado();
  assert.ok(e2.principalEsActivo);
  assert.equal(e2.ids.length, 1, 'el chat de la otra pestaña sigue en su lugar');

  // Clic en el director del otro sistema: cambia a esa pestaña.
  await pag.evaluate(id => window.__lince.activar(id), nueva); await dormir(1800);
  const e3 = await estado();
  assert.equal(e3.activa, nueva);

  // Cerrar la pestaña: su sistema se apaga y desaparece.
  await pag.evaluate(id => window.__lince.cerrarSesion(window.__lince.sesiones.get(id), true), nueva);
  await dormir(1500); await captura('5-cerrada');
  const e4 = await estado();
  assert.equal(e4.ids.length, 0, 'cerrada la pestaña, no queda su sistema');
  assert.ok(e4.principalEsActivo);
  console.log(errores.length ? `ERRORES: ${errores.join(' | ')}` : 'sin errores en la página');
  assert.equal(errores.length, 0);
  console.log('TODO OK');
} finally {
  await nav?.close();
  srv.kill();
  if (!process.env.CONSERVAR) { await dormir(1500); try { rmSync(tmp, {recursive: true, force: true, maxRetries: 8, retryDelay: 500}); } catch { /* queda para la próxima limpieza */ } }
}
