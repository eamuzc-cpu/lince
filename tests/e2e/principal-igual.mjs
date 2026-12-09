// Referencia visual del sistema principal (v26: «debe verse exactamente igual que hoy»). Levanta un Lince aislado con un
// equipo fijo, azar sembrado y «Reducido» (escena quieta) y guarda la captura del mapa.
//
//   node tests/e2e/principal-igual.mjs <salida.png> [hijos]     Variables: LINCE_EXE, ANGLE (p. ej. d3d11 para usar la GPU y medir fps)
// Con `hijos` > 0 pone esos sistemas ya lanzados (4 subagentes), abre la vista global y mide llamadas de dibujo y fps.
import {spawn} from 'node:child_process';
import {existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'debug', 'lince.exe');
const salida = resolve(process.argv[2] ?? 'principal.png');
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
assert.ok(existsSync(exe) && core && navegador, 'faltan el exe, playwright-core o el navegador');
const {chromium} = createRequire(import.meta.url)(core);
const PUERTO = 7992, URL_ = `http://127.0.0.1:${PUERTO}`;
const dormir = ms => new Promise(r => setTimeout(r, ms));
const tmp = mkdtempSync(join(tmpdir(), 'lince-igual-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto');
for (const d of [orq, proyecto, join(tmp, 'local'), join(orq, 'memoria')]) mkdirSync(d, {recursive: true});
const modelo = id => `[[modelos]]\nid = "${id}"\nnombre = "${id}"\ncomando = ["cmd", "/c", "echo"]\npuede_dirigir = true\n`;
const agente = (id, color, extra = '') => `[[agentes]]\nid = "${id}"\nnombre = "${id}"\nmodelo_id = "m-${id}"\ncolor = "${color}"\n${extra}\n`;
const EQUIPO = [['explorador', '#4CC9B0'], ['implementador', '#8FB8DE'], ['mecanico', '#9AD17B'], ['critico', '#C89BE0'], ['mensajero', '#E0C36B']];
writeFileSync(join(orq, 'lince.toml'), `[servidor]\npuerto = ${PUERTO}\n[proyecto]\ncarpeta = ${JSON.stringify(proyecto)}\n`
  + modelo('m-director') + EQUIPO.map(([id]) => modelo('m-' + id)).join('')
  + '[director]\nid = "director"\nnombre = "Director"\nmodelo_id = "m-director"\ncolor = "#E59A38"\n' + EQUIPO.map(([id, c]) => agente(id, c)).join(''));
const nHijos = Number(process.argv[3] ?? 0);
writeFileSync(join(orq, 'memoria', 'config.json'), JSON.stringify({apariencia: {movimiento: nHijos ? 'animado' : 'reducido'}}));
mkdirSync(join(orq, 'memoria', 'sistemas'), {recursive: true});
for (let i = 0; i < nHijos; i++) {
  const a = i / nHijos * 6.2832;
  writeFileSync(join(orq, 'memoria', 'sistemas', `x1-${i}.json`), JSON.stringify({id: `x1-${i}`, nombre: `hijo ${i + 1}`, modelo: 'm-director', fase: 'listo', permanente: true,
    contrato: {objetivo: 'medir', fuera_de_alcance: '', carpeta: proyecto, criterio_exito: ''}, pos: [Math.cos(a) * 2600, 0, Math.sin(a) * 2600],
    equipo: EQUIPO.slice(0, 4).map(([id]) => ({id, nombre: id, rol: '', modelo: 'm-' + id, escribe: false}))}));
}

const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, env: {...process.env, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav;
try {
  for (let i = 0; i < 100; i++) { try { if ((await fetch(URL_ + '/api/agentes')).ok) break; } catch { /* aún no */ } await dormir(200); }
  nav = await chromium.launch({executablePath: navegador, headless: true, args: [`--use-angle=${process.env.ANGLE ?? 'swiftshader'}`, '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist', '--enable-gpu']});
  const ctx = await nav.newContext({viewport: {width: 1400, height: 880}, deviceScaleFactor: 1});
  // El polvo de estrellas usa Math.random: sembrado, dos corridas dibujan lo mismo.
  await ctx.addInitScript(() => { let s = 12345; Math.random = () => ((s = (s * 48271) % 2147483647) / 2147483647); });
  const pag = await ctx.newPage();
  const errores = [];
  pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL_);
  await pag.waitForFunction(() => window.__lince?.M?.ok, null, {timeout: 60000});
  await pag.keyboard.press('Escape');
  await dormir(2500);
  if (nHijos) { await pag.keyboard.press('Alt+6'); await dormir(4000); }
  await pag.locator('#mapa3d').screenshot({path: salida});
  const dibujo = await pag.evaluate(() => { const r = window.__lince.M.renderer; r.info.autoReset = true; return {llamadas: r.info.render.calls, triangulos: r.info.render.triangles, fps: Math.round(window.__lince.M.fps ?? 0), hijos: window.__lince.M.hijos.diagnostico().nacidos, gpu: (() => { const gl = r.getContext(), x = gl.getExtension('WEBGL_debug_renderer_info'); return x ? gl.getParameter(x.UNMASKED_RENDERER_WEBGL) : '?'; })()}; });
  console.log(JSON.stringify(dibujo));
  assert.deepEqual(errores, [], 'sin errores en la página');
  console.log('captura:', salida, '· reducido:', await pag.evaluate(() => window.__lince.reducir));
} catch (e) {
  console.error('FALLÓ:', e.message);
  process.exitCode = 1;
} finally {
  await nav?.close();
  try { srv.kill(); } catch { /* ya salió */ }
  await dormir(500);
  try { rmSync(tmp, {recursive: true, force: true}); } catch { /* aún abierto */ }
}
