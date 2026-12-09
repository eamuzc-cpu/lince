// Prueba MANUAL en GPU real (D3D11) de la constelación sobre una bóveda de verdad: FPS en órbitas y en el sector, llamadas de
// dibujo y picking. Falla si no llega a 55 fps o hay errores. Necesita `cargo build --release` y Playwright.
//
//   [CALIDAD=5] node tests/e2e/constelacion-gpu.mjs <carpeta-de-la-bóveda> [archivos|memoria|historial|mcp] [captura.png] [copia-de-lince.db]
//
// La captura va por defecto a la carpeta temporal (lleva títulos reales: nunca la dejes en el repo).
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const [boveda, sector = 'archivos', captura = join(tmpdir(), `lince-gpu-${sector}.png`), copiaDb = ''] = process.argv.slice(2);
const CUAL = {archivos: 'CONST', memoria: 'MEMO', historial: 'EPIS', mcp: 'HERR'}[sector];
if (!CUAL || !boveda || !existsSync(boveda)) { console.error('uso: node tests/e2e/constelacion-gpu.mjs <bóveda> [archivos|historial] [captura.png] [lince.db]'); process.exit(2); }
const core = process.env.PLAYWRIGHT_CORE ?? [join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'), join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core')].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
const {chromium} = createRequire(import.meta.url)(core);

const PUERTO = 7991, URL = `http://127.0.0.1:${PUERTO}`, dormir = ms => new Promise(r => setTimeout(r, ms));
const tmp = mkdtempSync(join(tmpdir(), 'lince-gpu-')); mkdirSync(join(tmp, 'local'));
writeFileSync(join(tmp, 'lince.toml'), readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(resolve(boveda))}`));
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true});
if (copiaDb) { mkdirSync(join(tmp, 'memoria')); cpSync(copiaDb, join(tmp, 'memoria', 'lince.db')); }
const srv = spawn(join(raiz, 'target', 'release', 'lince.exe'), ['--sin-ventana'], {cwd: tmp, env: {...process.env, LOCALAPPDATA: join(tmp, 'local')}, stdio: 'ignore'});
let nav;
try {
  for (let i = 0; i < 200; i++) { try { if ((await fetch(URL + '/api/sesiones')).ok) break; } catch { /* aún no */ } await dormir(100); }
  { // CALIDAD=1..5 (barra de Configuración); sin giro automático, salvo GIRAR=1, para que las capturas salgan iguales
    const c = await (await fetch(URL + '/api/config')).json();
    const r = await fetch(URL + '/api/config/apariencia', {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({...c.prefs.apariencia, constelacion_calidad: Number(process.env.CALIDAD || 3), constelacion_girar: !!process.env.GIRAR})});
    if (!r.ok) throw new Error('no se pudo fijar la calidad: ' + await r.text());
  }
  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=d3d11', '--enable-gpu', '--ignore-gpu-blocklist']});
  const ctx = await nav.newContext({viewport: {width: 1500, height: 900}});
  await ctx.addInitScript(() => { localStorage.setItem('lince.sin-aviso-carpeta', 'true'); localStorage.setItem('lince.hud', '1'); });
  const pag = await ctx.newPage();
  const errores = []; pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL);
  await pag.waitForFunction(() => window.__lince?.M?.ok, null, {timeout: 40000});
  const gpu = await pag.evaluate(() => { const g = window.__lince.M.renderer.getContext(), x = g.getExtension('WEBGL_debug_renderer_info'); return x ? g.getParameter(x.UNMASKED_RENDERER_WEBGL) : '?'; });
  const llamadas = () => pag.evaluate(() => window.__lince.M.renderer.info.render.calls);
  const fps = girar => pag.evaluate(girar => new Promise(r => {
    const m = window.__lince.M, c = m.camara, t = m.controles.target; let n = 0; const t0 = performance.now();
    const f = () => { n++; if (girar) { const p = c.position.clone().sub(t); p.applyAxisAngle({x: 0, y: 1, z: 0, isVector3: true}, 0.01); c.position.copy(t).add(p); } if (performance.now() - t0 < 3000) requestAnimationFrame(f); else r(n / 3); };
    requestAnimationFrame(f);
  }), girar);
  await dormir(2500);
  console.log('GPU:', gpu);
  const medidas = [await fps(false)];
  console.log('fps órbitas:', medidas[0].toFixed(1), '· llamadas:', await llamadas());
  const t0 = Date.now();
  await pag.keyboard.press('Alt+' + {archivos: 2, memoria: 3, historial: 4, mcp: 5}[sector]);
  await pag.waitForFunction(q => window.__lince[q]?.diagnostico().nodos > 0, CUAL, {timeout: 60000});
  console.log(`datos en pantalla ${Date.now() - t0} ms después del clic`);
  await dormir(2500);
  console.log('diagnóstico:', JSON.stringify(await pag.evaluate(q => window.__lince[q].diagnostico(), CUAL)), '· llamadas:', await llamadas());
  // SIN_TEXTOS=1: captura solo el mapa, sin etiquetas, controles ni paneles, para poder guardarla sin datos de la bóveda.
  const textos = v => pag.evaluate(v => { for (const e of document.querySelectorAll('.labels3d, .c-hud')) e.style.visibility = v; }, v);
  if (process.env.SIN_TEXTOS) await textos('hidden');
  const mapa = await pag.evaluate(() => { const r = window.__lince.M.renderer.domElement.getBoundingClientRect(); return {x: r.x, y: r.y, width: r.width, height: r.height}; });
  await pag.screenshot({path: captura, ...(process.env.SIN_TEXTOS ? {clip: mapa} : {})});
  if (process.env.SIN_TEXTOS) await textos('');
  medidas.push(await fps(true));
  console.log(`fps ${sector} girando:`, medidas[1].toFixed(1));
  await pag.mouse.move(750, 400);
  for (let i = 0; i < 10; i++) { await pag.mouse.wheel(0, -220); await dormir(60); }
  await dormir(800);
  medidas.push(await fps(true));
  console.log(`fps ${sector} con zoom girando:`, medidas[2].toFixed(1));
  if (process.env.SIN_TEXTOS) { // además, de cerca (tras el zoom y el giro), también solo el mapa
    await textos('hidden'); await dormir(300);
    await pag.screenshot({path: captura.replace(/\.png$/, '-cerca.png'), clip: mapa}); await textos('');
  }
  const pick = await pag.evaluate(q => { const c = window.__lince[q], t0 = performance.now(); for (let i = 0; i < 200; i++) c.picar(200 + (i % 20) * 20, 100 + (i / 20 | 0) * 40); return (performance.now() - t0) / 200; }, CUAL);
  console.log('picking medio:', pick.toFixed(3), 'ms');
  if (sector === 'historial') {
    await pag.click('.c-hud:not([hidden]) button:has-text("Encuadrar")'); await dormir(1500);
    console.log('conversaciones clicables en la vista general:', await pag.evaluate(() => {
      const x = window.__lince.EPIS, l = x.estado.datos.conversaciones;
      const ok = l.filter(c => { const i = x.nodoDeConversacion(c.id), p = x.enPantalla(i), el = p && document.elementFromPoint(p.x, p.y); if (el?.tagName !== 'CANVAS') return false; const b = el.getBoundingClientRect(); return x.picar(p.x - b.left, p.y - b.top) === i; });
      return `${ok.length}/${l.length}`;
    }));
  }
  console.log('errores:', errores.join(' | ') || 'ninguno');
  console.log('captura:', captura);
  if (errores.length || medidas.some(f => f < 55)) { console.error('FALLÓ: por debajo de 55 fps o con errores'); process.exitCode = 1; } else console.log('OK');
} catch (e) { console.error('FALLÓ:', e.message); process.exitCode = 1; }
finally { await nav?.close(); srv.kill(); await dormir(400); try { rmSync(tmp, {recursive: true, force: true}); } catch { /* temporal */ } }
