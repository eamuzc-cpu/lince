// E2E v26: importar «agente-beta» (instalado en un HOME falso, con CLIs falsas), verlo nacer en LA MISMA escena de Órbitas con
// sus subagentes y MCP, encargarle tareas, y que el Director principal lo reconforme. Deja las capturas en .equipo/.
//
//   node tests/e2e/importados.mjs     Variables: LINCE_EXE (por defecto target/debug/lince.exe)
import {spawn, execFileSync} from 'node:child_process';
import {existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
import {createServer} from 'node:http';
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
escribir(join(proyecto, 'estudio-video', 'Estudio en Lince.lnk'), '');
const git = (...a) => execFileSync('git', ['-C', proyecto, '-c', 'user.name=t', '-c', 'user.email=t@local', ...a], {stdio: 'pipe'});
git('init', '-q'); git('add', '-A'); git('commit', '-qm', 'base');

// agente-beta «instalado»: definición de Claude y plugin de agy con 4 MCP.
const agente = (n, d) => `---\nname: ${n}\ndescription: ${d}\n---\nEres ${n}. ${d}\n`;
const claude = join(home, '.claude', 'agents'), plugin = join(home, '.gemini', 'config', 'plugins', 'agente-beta');
escribir(join(claude, 'agente-beta.md'), agente('agente-beta', 'Produce los videos del canal de Beta.'));
escribir(join(claude, 'beta-revisor.md'), '---\nname: beta-revisor\ndescription: Revisa los videos de Beta.\ntools: Read, Grep\n---\nRevisas sin arreglar.\n');
for (const [n, d] of [['agente-beta', 'Produce videos.'], ['beta-revisor', 'Revisa.'], ['comfyui-studio', 'Opera ComfyUI.']]) escribir(join(plugin, 'agents', `${n}.md`), agente(n, d));
escribir(join(plugin, 'skills', 'beta-motion', 'SKILL.md'), '# motion\n');
escribir(join(plugin, 'mcp_config.json'), JSON.stringify({mcpServers: Object.fromEntries(['comfyui', 'earshot', 'estudio-beta', 'obsidian', 'stocky'].map(n => [n, {command: process.execPath, env: {TOKEN: SECRETO}}]))}));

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
  assert.deepEqual([imp.nombre, imp.subagentes.map(s => s.nombre), imp.mcp, imp.claude, imp.agy], ['agente-beta', ['beta-revisor', 'comfyui-studio'], ['comfyui', 'earshot', 'estudio-beta', 'obsidian', 'stocky'], true, true]);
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
  await pag.addInitScript(() => { try { localStorage.setItem('lince.sistemas-abiertos', '{"*":true}'); } catch { /* página de error del Estudio */ } }); // v29: tarjetas de Sistemas desplegadas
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
  const hubbles = () => pag.evaluate(() => window.__lince.M.hijos.hubbles().map(t => t.userData.estudio));
  assert.deepEqual(await hubbles(), ['beta'], 'el Hubble ya rodea al planeta sin lanzar');
  assert.ok(await pag.locator('#btn-estudio').isHidden(), 'con el Hubble en órbita sobra el botón');

  // Un importado no muestra «Lanzar» (nace con su primera tarea; la animación la prueba `sistemas.mjs`): aquí nace por la API.
  assert.equal((await api('POST', `/api/sistemas/${(await beta()).id}/lanzar`, {})).estado, 200);
  await hasta('nace', async () => (await diag()).nacidos === 1);
  assert.deepEqual(await hubbles(), ['beta'], 'y el Hubble sigue con él');
  await pag.click('.ag-nom:has-text("agente-beta")');
  await vista('hijo');
  assert.deepEqual([(await diag()).subs, (await diag()).mcp], [2, 5], 'sus 2 subagentes y 5 MCP');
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

  // El Hubble: no choca con nada en ninguna fase. Con equipos de 2 a 7 agentes, en reposo y trabajando, se mueve la
  // escena de verdad y se mide de superficie a superficie con los radios reales de cada modelo.
  const aire = await pag.evaluate(async id => {
    const {M} = window.__lince, n = M.hijos.nodo(id), V = n.centro.constructor, cuadro = M.hijos.cuadro;
    const radio = obj => { // la esfera que encierra sus mallas, desde su posición
      obj.updateWorldMatrix(true, true); const c = obj.getWorldPosition(new V()), p = new V(); let r = 0;
      obj.traverse(o => { if (!(o.isMesh || o.isLine) || o.material?.visible === false || !o.geometry.attributes.position) return;
        const q = o.geometry.attributes.position; for (let i = 0; i < q.count; i++) r = Math.max(r, p.fromBufferAttribute(q, i).applyMatrix4(o.matrixWorld).distanceTo(c)); });
      return r;
    };
    const rH = radio(n.hubble.raiz), min = {}, a = new V(), b = new V();
    for (let equipo = n.sol.nodos.size; equipo <= 7; equipo++) {
      if (n.sol.nodos.size < equipo) n.sol.agregar({id: 'x' + equipo, nombre: 'x' + equipo, modelo: 'falso-dir', color: '#ffffff', critico: false});
      n.sol.nodos.forEach(nd => { nd.nace = null; nd.tam = 1.4; });
      const cuerpos = [['núcleo', n.sol.nucleo.mesh.parent, 42 * 1.1], ['nave', n.nave.raiz, radio(n.nave.raiz)], ...n.lunas.map(l => ['luna', l.mesh, 4.5 * 2.8]), ...[...n.sol.nodos.values()].map(nd => ['agente', nd.mesh, nd.radio * 1.4 * 1.17])];
      for (const trabaja of [false, true]) {
      n.sol.nodos.forEach(nd => { nd.estado = trabaja ? 'trabajando' : 'inactivo'; });
      for (let i = 0, t = M.t; i < 1500; i++) {
        cuadro(t += .37, .37, {vel: 1, ancho: 1400, alto: 880}); n.hubble.eje.getWorldPosition(a);
        for (const [k, o, r] of cuerpos) min[k] = Math.min(min[k] ?? 1e9, a.distanceTo(o.getWorldPosition(b)) - rH - r);
          min.rocas = Math.min(min.rocas ?? 1e9, a.y - n.centro.y - 8 - 9 - rH); // las rocas en espera: a ±8 de altura, hasta 9 de tamaño
        }
      }
    }
    n.sol.nodos.forEach((nd, k) => { nd.estado = 'inactivo'; if (k[0] === 'x') n.sol.quitar(k); });
    return {rH, ...min};
  }, s.id);
  console.log('aire del Hubble', JSON.stringify(aire));
  assert.ok(aire.rH <= 16.05, 'el modelo cabe en su esfera');
  for (const [k, v] of Object.entries(aire)) assert.ok(v > 3, `el Hubble pasa demasiado cerca: ${k} ${v}`);

  // Tocarlo (el modelo o su etiqueta) abre el Estudio en ese agente, en una sola pestaña.
  const estudio = createServer((_, r) => r.end('estudio')).on('error', () => {}).listen(48780, '127.0.0.1'); // si ya corre el de verdad, sirve ese
  await pag.click('button.d-tab[aria-label="Sistemas"]'); await vista('global');
  await pag.click('.ag-nom:has-text("agente-beta")'); await vista('hijo');
  await hasta('el Hubble vuelve a su órbita', () => pag.evaluate(id => { const n = window.__lince.M.hijos.nodo(id); return n.sol.nodos.size === 2 && n.hubble.r < 260; }, s.id));
  await captura('g-hubble');
  const abrio = 'iframe.doc-web[src="http://127.0.0.1:48780/#beta"]';
  const sitio = () => pag.evaluate(() => { // dónde se ve el modelo
    const {M} = window.__lince, t = M.hijos.hubbles()[0], lienzo = M.renderer.domElement, r = lienzo.getBoundingClientRect(), p = t.getWorldPosition(M.camara.position.clone()).project(M.camara);
    return [r.left + (p.x + 1) / 2 * r.width, r.top + (1 - p.y) / 2 * r.height];
  });
  await hasta('el Hubble abre el Estudio', async () => { // se reintenta: la etiqueta de un agente puede estar pasando por delante
    await pag.mouse.click(...await sitio()); await dormir(1200);
    return await pag.locator(abrio).count() === 1;
  });
  await pag.click('#tabs .tab');
  await pag.locator('.hubble-et').dispatchEvent('click');
  await pag.waitForSelector('#docs:not([hidden])');
  assert.equal(await pag.locator(abrio).count(), 1, 'una sola pestaña del Estudio');
  await pag.click('#tabs-doc .tab.doc .x'); estudio.close();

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
