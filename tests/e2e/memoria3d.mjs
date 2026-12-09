// E2E v20-3 (constelación de Memoria): instrucciones de Claude, su memoria del proyecto en un HOME falso, un par de
// hechos y una credencial prohibida; se abre el sector, se comprueba lo dibujado y se enfoca un hecho en la ficha.
//
//   node tests/e2e/memoria3d.mjs      (necesita cargo build y Playwright)
// Variables: LINCE_EXE, PLAYWRIGHT_CORE, NAVEGADOR, CAPTURA, MOVIMIENTO
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync} from 'node:fs';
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

const PUERTO = 7994, URL = `http://127.0.0.1:${PUERTO}`;
const base = mkdtempSync(join(tmpdir(), 'lince-v20-3-'));
const tmp = join(base, 'lince'), vault = join(base, 'boveda'), home = join(base, 'home');
mkdirSync(tmp, {recursive: true}); mkdirSync(vault, {recursive: true}); mkdirSync(home, {recursive: true});
writeFileSync(join(tmp, 'lince.toml'), readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(vault)}`));
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
const modo = process.env.MOVIMIENTO ?? 'animado';

/* ---------- datos desechables ---------- */
const escribir = (ruta, texto) => { mkdirSync(dirname(ruta), {recursive: true}); writeFileSync(ruta, texto); };
const HECHO1 = 'Guarda los hechos en guia-memoria.md';
const HECHO2 = 'Las pruebas van en tests/e2e';
const slug = p => p.replace(/[^A-Za-z0-9]/g, '-'); // memclaude::slug_proyecto: todo lo que no sea alfanumérico → «-»

// El proyecto: CLAUDE.md con un enlace a la nota de memoria, y los hechos de la carpeta.
// (memoria.rs + sesiones.rs: los hechos de una sesión viven en `<carpeta>/.lince/proyecto.md`; `memoria.md` no se lee.)
escribir(join(vault, 'CLAUDE.md'), '# Reglas del proyecto\n\nAntes de tocar nada, lee [la nota de memoria](nota.md).\n\n- nada de credenciales en claro\n');
escribir(join(vault, 'AGENTS.md'), '# Atajos\n\nEl arranque está en src/main.rs.\n');
escribir(join(vault, '.lince', 'proyecto.md'),
  `- [2026-12-01] ${HECHO1} <!-- lince: Director 2026-12-01 10:00 s=s1 -->\n- [2026-12-02] ${HECHO2} <!-- lince: Director 2026-12-02 11:00 -->\n`);
escribir(join(vault, 'guia-memoria.md'), '# Guía de la memoria\n\nEste .md se nombra desde un hecho.\n');
// La memoria de Claude en el HOME falso. El servidor canonicaliza la carpeta (fs::normalizar), así que se cubren las
// formas habituales de la misma ruta; sobra con que una coincida, las demás quedan como memoria de «otros» proyectos.
const canonica = realpathSync.native(vault);
for (const s of new Set([vault, canonica, `\\\\?\\${canonica}`].map(slug))) {
  const memoria = join(home, '.claude', 'projects', s, 'memory');
  escribir(join(memoria, 'MEMORY.md'), '# Índice de memoria\n\n- [nota](nota.md)\n- la clave de ejemplo es nvapi-ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789abcdef\n');
  escribir(join(memoria, 'nota.md'), '# Nota de memoria\n\nLos tests se escriben en tests/e2e y se revisan con node --check.\n');
  escribir(join(memoria, '.credentials.json'), '{"token":"PROHIBIDO_MEMORIA"}');
  escribir(join(memoria, 'settings.json'), '{"clave":"PROHIBIDO_SETTINGS"}');
}
escribir(join(home, '.claude', 'CLAUDE.md'), '# Global\n\nNunca leas .credentials.json.\n');
escribir(join(home, '.claude', '.credentials.json'), '{"token":"PROHIBIDO_GLOBAL"}');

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

  // FASE · el sector Memoria
  await pag.keyboard.press('Alt+3');
  await esperar(() => M(() => window.__lince.M.sector === 'memoria' && !!window.__lince.MEMO?.estado?.datos), 40000);
  await esperar(() => M(() => !window.__lince.M.vuelo), 20000);
  await dormir(900);

  const resumen = () => M(() => {
    const d = window.__lince.MEMO.estado.datos;
    const hechos = d.archivos.filter(a => typeof a.texto === 'string' && a.texto.trim());
    return {
      notas: d.archivos.length,
      enlaces: d.enlaces.length,
      hechos: hechos.map(a => ({texto: a.texto, abs: a.abs, m: a.m})),
      rutas: d.archivos.map(a => a.abs).filter(x => typeof x === 'string' && x),
      secreto: JSON.stringify(d).includes('PROHIBIDO_'),
      hud: document.querySelector('.c-hud:not([hidden]) .c-info')?.textContent ?? '',
    };
  });
  const r = await resumen();
  assert.ok(r.notas > 0, `el cerebro de Memoria dibuja notas: ${r.notas}`);
  assert.ok(r.enlaces > 0, `hay enlaces entre lo dibujado: ${r.enlaces}`);
  const hecho = r.hechos.find(h => h.texto === HECHO1);
  assert.ok(hecho, `el hecho de «.lince/proyecto.md» está en el cerebro: ${JSON.stringify(r.hechos)}`);
  assert.equal(hecho.abs, '', 'un hecho no tiene archivo (abs vacío)');
  assert.equal(new Date(hecho.m * 1000).getFullYear(), 2026, 'el hecho lleva su fecha (filtros y «nuevas»)');
  assert.ok(r.hechos.some(h => h.texto === HECHO2), 'los dos hechos se dibujan');
  assert.equal(r.secreto, false, 'nada de los archivos prohibidos (.credentials.json no se cuela)');
  assert.match(r.hud, /\d+ notas · \d+ ámbitos/, 'el HUD cuenta notas y ámbitos: ' + r.hud);
  // Lo que sí debe estar: CLAUDE.md del proyecto y la memoria de Claude del proyecto.
  const conRuta = re => r.rutas.some(x => re.test(x));
  assert.ok(conRuta(/[\\/]CLAUDE\.md$/i), 'las instrucciones del proyecto, en el cerebro');
  assert.ok(conRuta(/[\\/]memory[\\/]MEMORY\.md$/i), 'MEMORY.md de Claude (HOME falso), en el cerebro');
  assert.ok(conRuta(/[\\/]memory[\\/]nota\.md$/i), 'la nota de la memoria de Claude, en el cerebro');
  paso(`${r.notas} notas, ${r.enlaces} enlaces y ${r.hechos.length} hechos (sin credenciales)`);

  await pag.screenshot({path: join(capturas, 'captura-v20-3-forma.png')});

  // un hecho se enfoca y su ficha lo muestra
  await pag.click(`#mem li:has-text("${HECHO1}") .mem-txt`); // clic en la fila del panel, como el usuario
  await pag.waitForSelector('aside.c-ficha:not([hidden])', {timeout: 15000});
  assert.equal(await M(() => document.querySelectorAll('aside.c-ficha:not([hidden])').length), 1, 'solo la ficha de Memoria está abierta');
  const ficha = await pag.textContent('aside.c-ficha:not([hidden])');
  assert.ok(ficha.includes(HECHO1), 'la ficha muestra el hecho: ' + ficha.slice(0, 180));
  assert.equal(await M(() => window.__lince.MEMO.diagnostico().sel >= 0), true, 'el hecho queda seleccionado');
  await esperar(() => M(() => !window.__lince.M.vuelo), 20000);
  await dormir(700);
  await pag.screenshot({path: join(capturas, 'captura-v20-3.png')});
  paso(`«${HECHO1}» enfocado: la ficha lo muestra`);

  assert.deepEqual(errores, [], 'errores de consola: ' + errores.join(' | '));
  console.log('\nE2E memoria en 3D OK');
  await fin(0);
} catch (e) {
  console.error('FALLÓ:', e.message);
  await fin(1);
}
