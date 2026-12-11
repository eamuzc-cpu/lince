// E2E v26: importar «agente-beta» (instalado en un HOME falso, con CLIs falsas), verlo nacer en LA MISMA escena de Órbitas con
// sus subagentes y MCP, encargarle tareas, y que el Director principal lo reconforme. Deja las capturas en .equipo/.
//
//   node tests/e2e/importados.mjs     Variables: LINCE_EXE (por defecto target/debug/lince.exe)
import {spawn, execFileSync} from 'node:child_process';
import {existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {createRequire} from 'node:module';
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
assert.ok(existsSync(exe) && core && navegador, 'faltan el exe, playwright-core o el navegador');
const {chromium} = createRequire(import.meta.url)(core);
const PUERTO = 7989, URL_ = `http://127.0.0.1:${PUERTO}`;
const dormir = ms => new Promise(r => setTimeout(r, ms));
const tmp = mkdtempSync(join(tmpdir(), 'lince-imp-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto'), home = join(tmp, 'home');
const SECRETO = ['valor', 'inventado', 'del', 'mcp'].join('-'); // no es una llave: solo no debe salir del archivo
const escribir = (ruta, texto) => { mkdirSync(dirname(ruta), {recursive: true}); writeFileSync(ruta, texto); };
for (const d of [orq, proyecto, join(tmp, 'local'), join(tmp, 'temp')]) mkdirSync(d, {recursive: true});
escribir(join(proyecto, 'guion.md'), '# guion\n');
const git = (...a) => execFileSync('git', ['-C', proyecto, '-c', 'user.name=t', '-c', 'user.email=t@local', ...a], {stdio: 'pipe'});
git('init', '-q'); git('add', '-A'); git('commit', '-qm', 'base');

// agente-beta «instalado»: definición de Claude y plugin de agy con 4 MCP.
const agente = (n, d) => `---\nname: ${n}\ndescription: ${d}\n---\nEres ${n}. ${d}\n`;
const claude = join(home, '.claude', 'agents'), plugin = join(home, '.gemini', 'config', 'plugins', 'agente-beta');
escribir(join(claude, 'agente-beta.md'), agente('agente-beta', 'Produce los videos del canal de Beta.'));
escribir(join(claude, 'beta-revisor.md'), '---\nname: beta-revisor\ndescription: Revisa los videos de Beta.\ntools: Read, Grep\n---\nRevisas sin arreglar.\n');
for (const [n, d] of [['agente-beta', 'Produce videos.'], ['beta-revisor', 'Revisa.'], ['comfyui-studio', 'Opera ComfyUI.']]) escribir(join(plugin, 'agents', `${n}.md`), agente(n, d));
escribir(join(plugin, 'skills', 'beta-motion', 'SKILL.md'), '# motion\n');
escribir(join(plugin, 'mcp_config.json'), JSON.stringify({mcpServers: Object.fromEntries(['comfyui', 'earshot', 'obsidian', 'stocky'].map(n => [n, {command: process.execPath, env: {TOKEN: SECRETO}}]))}));

const falso = join(tmp, 'falso.mjs');
writeFileSync(falso, `
import {readFileSync, appendFileSync} from 'node:fs';
const [rol] = process.argv.slice(2);
const todo = readFileSync(0, 'utf8');
appendFileSync(${JSON.stringify(join(tmp, 'recibido.log'))}, '\\n=== ' + rol + ' ===\\n' + todo);
const msg = todo.split('MENSAJE PARA EL DIRECTOR:').pop();
if (todo.includes('Eres el director del sistema')) console.log('Soy agente-beta: produzco los videos del canal.');
else if (msg.includes('pregunta a agente-beta')) console.log('Se lo paso.<orden para="agente-beta">¿qué haces?</orden>');
else if (msg.includes('agrega a agente-beta')) console.log('Hecho.<editar_sistema nombre="agente-beta">{"agregar":[{"nombre":"guionista","modelo":"Nemotron","rol":"escribe guiones"}],"quitar":["comfyui-studio"]}</editar_sistema>');
else if (msg.includes('reescribe al revisor')) console.log('Va.<editar_definicion sistema="agente-beta" agente="beta-revisor">Revisas y además propones el arreglo.</editar_definicion>');
else console.log('ok');
`);
const modelo = (id, nombre, costo, dirige) => `[[modelos]]
id = "${id}"
nombre = "${nombre}"
comando = [${JSON.stringify(process.execPath)}, ${JSON.stringify(falso)}, "${id}"]
formato = "texto"
entrada = "stdin"
costo = "${costo}"
puede_editar = true
puede_dirigir = ${dirige}
timeout_s = 120
`;
writeFileSync(join(orq, 'lince.toml'), `[servidor]\npuerto = ${PUERTO}\n[proyecto]\ncarpeta = ${JSON.stringify(proyecto)}\n`
  + modelo('falso-dir', 'Falso director', 'pago', true) + modelo('nemotron-falso', 'Nemotron falso', 'gratis', false)
  + '[director]\nid = "director"\nnombre = "Director"\nmodelo_id = "falso-dir"\n[[agentes]]\nid = "implementador"\nnombre = "Implementador"\nmodelo_id = "falso-dir"\nsolo_lectura = false\n');

const srv = spawn(exe, ['--sin-ventana'], {cwd: orq, env: {...process.env, USERPROFILE: home, LOCALAPPDATA: join(tmp, 'local'), TEMP: join(tmp, 'temp'), TMP: join(tmp, 'temp')}, stdio: 'ignore'});
let nav, pag;
const salir = () => { try { srv.kill(); } catch { /* ya salió */ } };
process.on('exit', salir);
const api = async (m, ruta, cuerpo) => {
  const r = await fetch(URL_ + ruta, {method: m, headers: {'content-type': 'application/json'}, body: cuerpo ? JSON.stringify(cuerpo) : undefined});
  const texto = await r.text();
  return {estado: r.status, texto, json: () => JSON.parse(texto)};
};
async function hasta(que, cond, ms = 90000) {
  for (const t0 = Date.now(); Date.now() - t0 < ms; await dormir(300)) { const v = await cond(); if (v) return v; }
  throw new Error('no llegó: ' + que);
}
const beta = async () => (await api('GET', '/api/sistemas')).json().sistemas.find(s => s.nombre === 'agente-beta');
const recibido = () => readFileSync(join(tmp, 'recibido.log'), 'utf8');
const captura = n => pag.screenshot({path: join(raiz, '.equipo', `captura-v26-${n}.png`)});

try {
  await hasta('servidor', async () => { try { return (await fetch(URL_ + '/api/agentes')).ok; } catch { return false; } });
  const lista = await api('GET', '/api/importables');
  const imp = lista.json().agentes[0];
  assert.deepEqual([imp.nombre, imp.subagentes.map(s => s.nombre), imp.mcp, imp.claude, imp.agy], ['agente-beta', ['beta-revisor', 'comfyui-studio'], ['comfyui', 'earshot', 'obsidian', 'stocky'], true, true]);
  assert.ok(!lista.texto.includes(SECRETO), 'del mcp_config solo salen los nombres');

  nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  const ctx = await nav.newContext({viewport: {width: 1400, height: 880}});
  await ctx.addInitScript(() => {
    window.__webgl = 0;
    const original = HTMLCanvasElement.prototype.getContext;
    const vistos = new WeakSet();
    HTMLCanvasElement.prototype.getContext = function (tipo, ...resto) {
      const c = original.call(this, tipo, ...resto);
      if (c && /^webgl/.test(tipo) && !vistos.has(this)) { vistos.add(this); window.__webgl++; }
      return c;
    };
  });
  pag = await ctx.newPage();
  await pag.addInitScript(() => localStorage.setItem('lince.sistemas-abiertos', '{"*":true}')); // v29: tarjetas de Sistemas desplegadas
  const errores = [];
  pag.on('pageerror', e => errores.push(e.message));
  await pag.goto(URL_);
  await pag.waitForFunction(() => window.__lince?.M?.ok);
  await pag.keyboard.press('Escape');
  const diag = () => pag.evaluate(() => window.__lince.M.hijos.diagnostico());
  const vista = tipo => pag.waitForFunction(x => window.__lince.M.vista.tipo === x && !window.__lince.M.viaje && !window.__lince.M.lanzamiento, tipo, {timeout: 30000});

  // Importar con un clic desde la pestaña Agentes.
  await pag.click('button.d-tab[aria-label="Sistemas"]');
  await pag.click('#agentes button:has-text("Importar…")');
  await pag.selectOption('#ag-i-agente', 'agente-beta');
  await pag.click('.modal button:has-text("Importar")');
  const tarjeta = pag.locator('.ag-sis', {hasText: 'agente-beta'});
  await tarjeta.waitFor();
  await hasta('planeta estéril', async () => (await diag()).sistemas === 1 && (await diag()).nacidos === 0);

  // Lanzar: se arma en el principal, cuenta atrás, viaje y el planeta se convierte en su director.
  await tarjeta.locator('button:has-text("Lanzar")').click();
  await pag.waitForSelector('.lz-hud', {timeout: 30000});
  for (let i = 0; i < 8; i++) {
    const f = await pag.evaluate(() => window.__lince.M.lanzamiento?.fase());
    if (!f || f === 'birth') break;
    await dormir(f === 'countdown' ? 1500 : 900);
    if (f === 'countdown') await captura('b-cuenta');
    if (f === 'cruise') await captura('c-persecucion');
    await pag.click('.lz-hud button:has-text("Saltar fase")');
  }
  await hasta('nace al llegar', async () => (await diag()).nacidos === 1);
  if (await pag.$('.lz-hud')) { await dormir(1500); await pag.click('.lz-hud button:has-text("Saltar todo")'); }
  await vista('hijo');
  assert.deepEqual([(await diag()).subs, (await diag()).mcp], [2, 4], 'sus 2 subagentes y 4 MCP');
  assert.equal((await beta()).fase, 'listo');
  assert.ok(!existsSync(join(tmp, 'recibido.log')) || !recibido().includes('Eres el director del sistema'), 'nacer no gasta nada');
  assert.equal(await pag.evaluate(() => window.__webgl), 1, 'un solo lienzo WebGL');
  await dormir(2500);
  await captura('e-agente-beta');
  await pag.click('button.d-tab[aria-label="Sistemas"]');
  await vista('global');
  await dormir(1500);
  await captura('d-juntos');
  await pag.click('.ag-nom:has-text("agente-beta")');
  await vista('hijo');
  await pag.keyboard.press('Escape');
  await vista('principal');
  await dormir(1500);
  await captura('f-esc-principal');

  // Una tarea desde su ficha: responde y vuelve a «listo», sin entrega que aprobar.
  await tarjeta.locator('.ag-tarea input').fill('¿qué eres?');
  await tarjeta.locator('.ag-tarea button').click();
  await hasta('respondió', async () => (await beta()).fase === 'listo' && (await beta()).entrega?.resumen.includes('Soy agente-beta'));
  assert.ok(recibido().includes('Tarea actual: ¿qué eres?') && recibido().includes('Produce los videos del canal de Beta'), 'contrato con la tarea y su definición');

  // El principal le encarga algo por su nombre.
  const sesion = (await api('GET', '/api/sesiones')).json()[0].id;
  const pedir = async texto => {
    assert.equal((await api('POST', `/api/sesiones/${sesion}/mensaje`, {texto})).estado, 202);
    await hasta('turno libre', async () => (await api('GET', '/api/sesiones')).json().find(s => s.id === sesion && !s.ocupado));
  };
  const enlaces = await pag.evaluate(() => window.__lince.M.efectos.enlace ?? 0);
  await pedir('pregunta a agente-beta qué hace');
  await hasta('encargo del principal', () => recibido().includes('Tarea actual: ¿qué haces?'));
  await hasta('termina', async () => (await beta()).fase === 'listo');
  await hasta('pulsos por la luna-enlace', async () => await pag.evaluate(() => window.__lince.M.efectos.enlace ?? 0) > enlaces);

  // Potestad del principal: reconforma el equipo, y se ve en vivo en la escena.
  await pedir('agrega a agente-beta un subagente guionista con Nemotron y quita comfyui-studio');
  const s = await beta();
  assert.deepEqual(s.equipo.map(e => [e.id, e.modelo]), [['beta-revisor', 'falso-dir'], ['guionista', 'nemotron-falso']]);
  const orbes = () => pag.evaluate(id => [...window.__lince.M.hijos.nodo(id).sol.nodos.keys()].sort(), s.id);
  await hasta('en la escena', async () => (await orbes()).join() === 'beta-revisor,guionista');
  assert.ok(s.bitacora.some(l => l.startsWith('cambio (Director)')), 'queda en la bitácora');

  // Reescribe una definición real: copia, diff en el chat y «Deshacer».
  const revisor = join(claude, 'beta-revisor.md'), antes = readFileSync(revisor, 'utf8');
  await pedir('reescribe al revisor');
  const nuevo = readFileSync(revisor, 'utf8');
  assert.ok(nuevo.includes('propones el arreglo') && nuevo.startsWith('---\nname: beta-revisor') && nuevo.includes('tools: Read, Grep'), 'cambia el texto, no sus permisos');
  await tarjeta.locator('button:has-text("Deshacer «beta-revisor»")').click();
  await hasta('deshecho', () => readFileSync(revisor, 'utf8') === antes);

  // Un clic en el mapa sobre un orbe del hijo nunca abre el inspector del principal.
  assert.equal(await pag.locator('#nb-guionista').count(), 0, 'los orbes del hijo no pisan los ids del principal');
  assert.equal(await pag.evaluate(() => window.__webgl), 1);
  assert.deepEqual(errores, [], 'sin errores en la página');
  console.log('E2E importados OK');
} catch (e) {
  console.error('FALLÓ:', e.message);
  try { console.error(JSON.stringify(await beta()).slice(0, 900)); console.error(recibido().slice(-900)); } catch { /* sin datos */ }
  process.exitCode = 1;
} finally {
  await nav?.close();
  salir();
  await dormir(500);
  try { rmSync(tmp, {recursive: true, force: true}); } catch { /* aún abierto */ }
}
