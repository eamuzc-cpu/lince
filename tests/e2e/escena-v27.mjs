// Escena de Órbitas con 3 sistemas hijos: fps, llamadas de dibujo y capturas. Sirve para comparar antes/después de v27.
//
//   GPU=1 PREFIJO=0 node tests/e2e/escena-v27.mjs     Variables: LINCE_EXE, GPU=1 (ventana real), PREFIJO (captura-v27-<PREFIJO>-*.png),
//                                                     SEG (4, duración de la medida), CALIDAD (1-5: la barra de calidad de Configuración)
// Sin GPU (SwiftShader) los fps no valen contra la meta (≥ 55): solo comparan. Las llamadas de dibujo sí valen.
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {dirname, join, resolve} from 'node:path';
import {fileURLToPath} from 'node:url';

const raiz = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..');
const exe = process.env.LINCE_EXE ?? join(raiz, 'target', 'release', 'lince.exe');
const core = process.env.PLAYWRIGHT_CORE ?? [
  join(process.env.LOCALAPPDATA ?? '', 'OpenClaw/deps/portable-node/node_modules/@playwright/cli/node_modules/playwright-core'),
  join(process.env.USERPROFILE ?? '', '.claude/skills/gstack/node_modules/playwright-core'),
].find(existsSync);
const navegador = process.env.NAVEGADOR ?? ['C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', 'C:/Program Files/Google/Chrome/Application/chrome.exe'].find(existsSync);
const {chromium} = createRequire(import.meta.url)(core);
const gpu = process.env.GPU === '1', seg = Number(process.env.SEG ?? 4), prefijo = process.env.PREFIJO ?? 'x';
const dormir = ms => new Promise(r => setTimeout(r, ms));

const PUERTO = 7996, URL_ = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-esc-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto'), sis = join(orq, 'memoria', 'sistemas');
for (const d of [orq, proyecto, sis, join(tmp, 'local'), join(proyecto, 'notas')]) mkdirSync(d, {recursive: true});
for (let i = 0; i < 40; i++) writeFileSync(join(proyecto, 'notas', `nota-${i}.md`), `# Nota ${i}\n\nSe enlaza con [[nota-${(i + 1) % 40}]] y [[nota-${(i * 7) % 40}]].\n`);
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
${['a', 'b', 'c', 'd'].map(x => `[[agentes]]\nid = "${x}"\nnombre = "Puesto ${x}"\nmodelo_id = "falso"\nrol = "x"\n`).join('')}`);
const POS = [[-3100, -60, -1100], [2500, -100, 1800], [900, -80, -3300]];
POS.forEach((pos, i) => writeFileSync(join(sis, `x${1700000000 + i}-${i}.json`), JSON.stringify({
  id: `x${1700000000 + i}-${i}`, nombre: `Sistema ${i + 1}`, modelo: 'falso', contrato: {objetivo: 'prueba', carpeta: proyecto, fuera_de_alcance: '', criterio_exito: ''},
  escribe: false, permanente: true, fase: 'listo', creado: 1, origen: 's0', pos,
  equipo: ['uno', 'dos', 'tres'].map(n => ({id: n, nombre: n, rol: 'x', modelo: 'falso', escribe: false, mcp: []})), equipo_fijo: true,
})));
// HOME falso: si no, el Lince aislado lee ~/.claude.json, levanta tus servidores MCP y llena el disco con sus cachés (~1 GB por corrida).
mkdirSync(join(tmp, 'casa'), {recursive: true});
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
  await pag.waitForFunction(() => window.__lince?.M.ok && window.__lince.M.hijos?.ids().length === 3, null, {timeout: 60000}).catch(async e => {
    console.log('# sistemas:', await pag.evaluate(async () => JSON.stringify([window.__lince?.M.ok, window.__lince?.M.hijos?.ids(), (await (await fetch('/api/sistemas')).json()).sistemas.map(s => [s.id, s.fase, s.pos])])));
    throw e;
  });
  await pag.keyboard.press('Escape');
  if (process.env.CALIDAD) { await pag.evaluate(c => { window.__lince.PREFS.apariencia.constelacion_calidad = Number(c); }, process.env.CALIDAD); console.log('calidad de la escena:', process.env.CALIDAD); }
  const captura = n => process.env.CAPTURA ? pag.screenshot({path: join(process.env.CAPTURA, `captura-v27-${prefijo}-${n}.png`)}) : null;
  // Medida: cuadros por segundo reales y llamadas de dibujo de un cuadro.
  const medir = async nombre => {
    const r = await pag.evaluate(async s => {
      let n = 0; const t0 = performance.now();
      await new Promise(res => { const f = () => { n++; if (performance.now() - t0 < s * 1000) requestAnimationFrame(f); else res(); }; requestAnimationFrame(f); });
      const i = window.__lince.M.renderer.info.render;
      return {fps: +(n * 1000 / (performance.now() - t0)).toFixed(1), llamadas: i.calls, triangulos: i.triangles};
    }, seg);
    console.log(`${nombre}: ${r.fps} fps · ${r.llamadas} llamadas de dibujo · ${r.triangulos} triángulos`);
  };
  await dormir(2500);
  // 6: rocas de tareas en cola: nacen, y al tomarse bajan en espiral hasta desaparecer
  const rocas = n => pag.evaluate(async n => { const M = window.__lince.M; M.asteroides.fijar('prueba', {centro: M.nucleo.mesh.getWorldPosition(new M.nucleo.mesh.position.constructor()), n, color: 0x2CE6F5, radio: 350}); await new Promise(r => setTimeout(r, 1800)); return M.asteroides.visibles(); }, n);
  console.log(`rocas: pedidas 6 -> ${await rocas(6)}, pedidas 2 -> ${await rocas(2)}, pedidas 80 -> ${await rocas(80)} (tope 40), pedidas 0 -> ${await rocas(0)}`);
  await rocas(7); await dormir(500); await captura('1b-rocas'); await rocas(0);
  // 4 y 8: despertar de un agente en reposo, y un subagente que nace como chispa del núcleo
  const antesEf = await pag.evaluate(() => ({...window.__lince.M.efectos}));
  await pag.evaluate(() => { const M = window.__lince.M; M.nodos.get('a').estado = 'trabajando'; M.principal.agregar({id: 'nuevo', nombre: 'Recién llegado', modelo: 'falso', color: '#4CC9B0'}); });
  await dormir(350); await captura('1d-despertar-y-nacimiento'); await dormir(1500);
  const despuesEf = await pag.evaluate(() => { const M = window.__lince.M, r = {...M.efectos}; M.nodos.get('a').estado = 'inactivo'; M.principal.quitar('nuevo'); return r; });
  console.log(`despertar: ${antesEf.despierta ?? 0} -> ${despuesEf.despierta}; nacer: ${antesEf.nace} -> ${despuesEf.nace}`);
  await dormir(1200);  // 5: las órdenes viajan como sondas (y por el enlace de los hijos, también)
  await pag.evaluate(() => { const M = window.__lince.M; for (const id of ['a', 'b', 'c']) M.principal.pulso(id, 0xE59A38, false); });
  await dormir(450); await captura('1c-sondas');
  await dormir(1200);
  await captura('1-principal'); await medir('principal');
  await pag.keyboard.press('Alt+6'); await dormir(3500);
  await pag.evaluate(() => { const M = window.__lince.M; M.hijos.ids().forEach((id, i) => setTimeout(() => M.hijos.pulsoEnlace(id, i % 2 === 0), i * 500)); });
  await dormir(1100); console.log('sondas del enlace en vuelo:', await pag.evaluate(() => window.__lince.M.hijos.diagnostico().pulsos));
  await captura('2b-sondas-enlace');
  await dormir(2500);
  await captura('2-global'); await medir('global (3 hijos)');
  const id = await pag.evaluate(() => window.__lince.M.hijos.ids()[0]);
  await pag.evaluate(i => window.__lince.M.verSistema(i), id); await dormir(4500);
  await captura('3-hijo'); await medir('hijo de cerca');
  // 9: un MCP nuevo se condensa junto a su sistema (sin reconstruirlo) y desaparece al quitarse
  const mcp = nombres => pag.evaluate(async ([id, nombres]) => {
    const M = window.__lince.M, lista = (await (await fetch('/api/sistemas')).json()).sistemas;
    lista.find(s => s.id === id).importado = {mcp: nombres, skills: []};
    M.hijos.actualizar(lista); return M.hijos.nodo(id).lunas.length;
  }, [id, nombres]);
  console.log(`mcp: ${await mcp(['uno'])} luna -> ${await mcp(['uno', 'dos'])} lunas (nacidas: ${await pag.evaluate(() => window.__lince.M.efectos.mcpNuevo)})`);
  await dormir(500); await captura('3b-mcp-condensa');
  await dormir(1200); console.log(`mcp quitados: ${await mcp([])} lunas`);
  // 12: modo cine: con el atajo recorre el principal y los hijos; un toque en el mapa lo detiene
  await pag.keyboard.press('Control+Alt+c');
  const visitados = new Set(); let ultimo = null;
  for (const t0 = Date.now(); Date.now() - t0 < 16000 && visitados.size < 3;) { const a = await pag.evaluate(() => window.__lince.M.cine.actual()); if (a) visitados.add(a); if (a !== ultimo) { ultimo = a; if (visitados.size === 2) await captura('3c-cine'); } await dormir(250); }
  const activoCine = await pag.evaluate(() => window.__lince.M.cine.activo());
  await pag.mouse.click(700, 300); await dormir(300);
  console.log(`cine: activo=${activoCine}, sitios visitados=${visitados.size} (${[...visitados].join(', ')}); tras tocar el mapa activo=${await pag.evaluate(() => window.__lince.M.cine.activo())}; boton=${await pag.getAttribute('#btn-cine', 'aria-pressed')}`);
  await pag.keyboard.press('Alt+6'); await dormir(2500);
  await pag.keyboard.press('Alt+2'); await dormir(5000);
  await captura('4-archivos'); await medir('constelación de Archivos');
  // 11: sinapsis. Estando en otro sector, la lectura queda pendiente; ya en Archivos, el rayo salta hasta la estrella.
  const leer = () => pag.evaluate(abs => window.__lince.CONST.sinapsis(abs), join(proyecto, 'notas', 'nota-3.md'));
  await leer();
  await pag.keyboard.press('Alt+2'); await dormir(2500);
  const antesR = await pag.evaluate(() => window.__lince.CONST.rayos());
  await leer(); await dormir(120); await captura('4b-sinapsis');
  console.log(`sinapsis: rayos ${antesR} -> ${await pag.evaluate(() => window.__lince.CONST.rayos())}`);
  console.log(errores.length ? `ERRORES: ${errores.join(' | ')}` : 'sin errores en la página');
  process.exitCode = errores.length ? 1 : 0;
} finally {
  await nav?.close();
  srv.kill();
  if (!process.env.CONSERVAR) { await dormir(1500); try { rmSync(tmp, {recursive: true, force: true, maxRetries: 8, retryDelay: 500}); } catch { /* algo sigue abierto: queda para la próxima limpieza */ } }
}
