// E2E v18 (instancia aislada): la carpeta que contiene a Lince ofrece subcarpetas (y «Seguir igual» se recuerda), el aviso de tests
// sin configurar guarda el comando en .lince/proyecto.toml, y el diagnóstico ya no marca «sin CLI» a los agentes NVIDIA.
//
//   node tests/e2e/flujo-v18.mjs      (necesita cargo build y Playwright)      Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR
import {spawn} from 'node:child_process';
import {createHash} from 'node:crypto';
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
// base/ contiene a lince/ (la carpeta de Lince de esta prueba) y a los proyectos: la sesión se abre en base/.
const base = mkdtempSync(join(tmpdir(), 'lince-v18-'));
const tmp = join(base, 'lince');
mkdirSync(join(base, 'proyecto-a'), {recursive: true}); mkdirSync(join(base, 'vacio'), {recursive: true}); mkdirSync(tmp, {recursive: true});
writeFileSync(join(base, 'proyecto-a', 'package.json'), '{"scripts":{"test":"node -e 0"}}');
writeFileSync(join(tmp, 'lince.toml'), readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(base)}`));
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
cpSync(join(raiz, 'agentes'), join(tmp, 'agentes'), {recursive: true});

const srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav = null;
const fin = async codigo => { try { await nav?.close(); } catch { /* ya cerrado */ } srv.kill(); await dormir(300); try { rmSync(base, {recursive: true, force: true}); } catch { /* temporal */ } process.exit(codigo); };
const paso = t => console.log('ok · ' + t);
const esperar = async (f, t = 10000) => { const t0 = Date.now(); while (Date.now() - t0 < t) { try { const v = await f(); if (v) return v; } catch { /* aún no */ } await dormir(100); } throw new Error('tiempo agotado esperando: ' + f.toString().slice(0, 140)); };

try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) break; } catch { /* aún no escucha */ } await dormir(200); }
  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const pag = await (await nav.newContext({viewport: {width: 1500, height: 900}})).newPage();
  const errores = []; pag.on('pageerror', e => errores.push(e.message));
  pag.on('console', m => { if (process.env.DEBUG_E2E) console.log('   [consola]', m.text().slice(0, 160)); });
  await pag.goto(URL);

  // 1. carpeta que contiene a Lince → aviso con subcarpetas (sin la propia carpeta de Lince)
  await esperar(() => pag.$('.modal[aria-label="Esta carpeta contiene a Lince"]'), 25000);
  const hijas = await pag.$$eval('.modal .carpetas button', l => l.map(b => b.textContent.replace('▸ ', '')));
  assert.ok(hijas.includes('proyecto-a') && hijas.includes('vacio'), `subcarpetas: ${hijas}`);
  assert.ok(!hijas.includes('lince'), 'la carpeta de Lince no se ofrece');
  await pag.screenshot({path: join(capturas, 'captura-v18-1.png')});
  paso(`aviso de carpeta con Lince: ofrece ${hijas.join(', ')}`);
  // «Seguir igual» se recuerda: tras recargar no vuelve a salir solo; el chip de la pestaña lo reabre
  await pag.click('.modal footer button:has-text("Seguir igual")');
  await esperar(async () => !(await pag.$('.modal')));
  await pag.reload(); await pag.waitForTimeout(2500);
  assert.equal((await pag.$$('.modal')).length, 0, 'no vuelve a salir solo');
  await pag.click('.tab .chip-aviso:has-text("contiene Lince")');
  await esperar(() => pag.$('.modal[aria-label="Esta carpeta contiene a Lince"]'));
  // elegir una subcarpeta abre su pestaña
  await pag.click('.modal .carpetas button:has-text("vacio")');
  await esperar(async () => (await pag.$$('.tab')).length === 2);
  assert.equal(await pag.$$eval('.tab', l => l.filter(t => /contiene Lince/.test(t.textContent)).length), 1, 'solo la pestaña de la carpeta padre lleva el chip');
  paso('elegir una subcarpeta abre su pestaña; «Seguir igual» se recuerda; el chip reabre el aviso');

  // 2. tests sin configurar: 422 con sugerencias → el aviso guarda el comando
  const vacio = join(base, 'vacio');
  await pag.click('#btn-tests');
  await esperar(() => pag.$('.modal[aria-label="Tests sin configurar"]'));
  await pag.fill('.modal input[type=text]', 'node --version');
  await pag.screenshot({path: join(capturas, 'captura-v18-2.png')});
  await pag.click('.modal footer button:has-text("Guardar y correr")');
  await esperar(() => existsSync(join(vacio, '.lince', 'proyecto.toml')));
  assert.match(readFileSync(join(vacio, '.lince', 'proyecto.toml'), 'utf8'), /tests = "node --version"/);
  paso('«Guardar y correr» escribe tests = "node --version" en .lince/proyecto.toml');

  // 3. el diagnóstico de CLIs no marca «sin CLI» a los agentes NVIDIA (script en {orq}/agentes)
  const d = await (await fetch(`${URL}/api/diagnostico`, {method: 'POST'})).json();
  const nv = d.filter(x => ['frontend', 'logica', 'scripts', 'documentador'].includes(x.id));
  assert.ok(nv.length >= 3 && nv.every(x => x.existe), `agentes NVIDIA con su script: ${JSON.stringify(nv)}`);
  paso('diagnóstico: los agentes NVIDIA encuentran su script (sin falso «sin CLI»)');

  assert.deepEqual(errores, [], 'errores de página: ' + errores.join(' | '));
  console.log('\nE2E v18 OK');
  await fin(0);
} catch (e) {
  console.error('FALLÓ:', e.message);
  await fin(1);
}