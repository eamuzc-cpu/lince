// La ventana de un orbe (inspector) trae un selector de LLM: cambiarlo guarda el modelo del puesto en lince.toml.
//   GPU=1 LINCE_EXE=... node tests/e2e/orbe-llm.mjs
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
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
const tmp = mkdtempSync(join(tmpdir(), 'lince-orbe-llm-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto');
for (const d of [orq, proyecto, join(tmp, 'local'), join(tmp, 'casa')]) mkdirSync(d, {recursive: true});
const modelo = (id, nombre, dirige) => `[[modelos]]
id = "${id}"
nombre = "${nombre}"
comando = ["node", "-e", "console.log('ok')"]
formato = "texto"
entrada = "stdin"
puede_dirigir = ${dirige}
puede_editar = true
`;
writeFileSync(join(orq, 'lince.toml'), `[servidor]
puerto = ${PUERTO}
[proyecto]
carpeta = ${JSON.stringify(proyecto)}
${modelo('falso', 'Falso', true)}${modelo('otro', 'Otro', false)}[director]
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
  nav = await chromium.launch({executablePath: navegador, headless: !gpu, args: gpu ? [] : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const pag = await (await nav.newContext({viewport: {width: 1400, height: 900}})).newPage();
  const errores = [];
  pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL_);
  await pag.waitForFunction(() => window.__lince?.M.ok, null, {timeout: 60000});
  await pag.keyboard.press('Escape');

  // 1. El orbe del puesto «a»: su ventana muestra el selector con los dos modelos y el actual elegido.
  await pag.evaluate(() => window.__lince.abrirInspector('a'));
  await pag.waitForSelector('#i-llm:not([hidden])');
  const sel = await pag.evaluate(() => ({valor: document.getElementById('i-llm').value, ops: [...document.querySelectorAll('#i-llm option')].map(o => o.value)}));
  assert.deepEqual(sel.ops, ['falso', 'otro']); assert.equal(sel.valor, 'falso');

  // 2. Cambiarlo a «otro» lo guarda en el servidor y en lince.toml.
  await pag.selectOption('#i-llm', 'otro');
  await pag.waitForFunction(async () => (await (await fetch('/api/agentes')).json()).agentes.find(x => x.id === 'a')?.modelo_id === 'otro', null, {timeout: 10000});
  assert.match(readFileSync(join(orq, 'lince.toml'), 'utf8'), /id = "a"[\s\S]*?modelo_id = "otro"/);

  // 3. El Director solo ofrece modelos que pueden dirigir.
  await pag.evaluate(() => window.__lince.abrirInspector('director'));
  await dormir(300);
  assert.deepEqual(await pag.evaluate(() => [...document.querySelectorAll('#i-llm option')].map(o => o.value)), ['falso']);

  console.log(errores.length ? `ERRORES: ${errores.join(' | ')}` : 'sin errores en la página');
  assert.equal(errores.length, 0);
  console.log('TODO OK');
} finally {
  await nav?.close();
  srv.kill();
  await dormir(1500); try { rmSync(tmp, {recursive: true, force: true, maxRetries: 8, retryDelay: 500}); } catch { /* queda para la próxima limpieza */ }
}
