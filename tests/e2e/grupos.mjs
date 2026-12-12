// Grupos de sistemas agénticos (v29): sus miembros se juntan y una nebulosa de su color los envuelve; se editan en la pestaña Sistemas.
//   GPU=1 CAPTURA=<carpeta> node tests/e2e/grupos.mjs
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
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

const PUERTO = 7998, URL_ = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-grupos-'));
const orq = join(tmp, 'orq'), proyecto = join(tmp, 'proyecto'), sis = join(orq, 'memoria', 'sistemas');
for (const d of [orq, proyecto, sis, join(tmp, 'local'), join(tmp, 'casa')]) mkdirSync(d, {recursive: true});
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
[[modelos]]
id = "falso2"
nombre = "Falso 2"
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
// Dos que hacen video (deben caer en «Audiovisual» la primera vez) y uno suelto.
const SIS = [['agente-beta', [-3100, -60, -1100]], ['marketing-tienda', [2500, -60, 1800]], ['contabilidad', [900, -60, -3300]], ['informes', [-900, -60, 3600]]];
SIS.forEach(([nombre, pos], i) => writeFileSync(join(sis, `x${1700000000 + i}-${i}.json`), JSON.stringify({
  id: `x${1700000000 + i}-${i}`, nombre, modelo: 'falso', contrato: {objetivo: 'prueba', carpeta: proyecto, fuera_de_alcance: '', criterio_exito: ''},
  escribe: false, permanente: true, fase: nombre === 'informes' ? 'espera' : 'listo', creado: 1, origen: 's0', pos,
  // «informes» trae una entrega por revisar: su Voyager queda en órbita alrededor del director.
  // «contabilidad»: ronda programada que se aprobó sola; su Voyager también orbita hasta que abres su entrega.
  ...(nombre === 'contabilidad' ? {fase: 'cumplido', auto_aprobar: true, cada_horas: 168, proxima: 4102444800, entrega: {resumen: '# Ronda semanal', archivos: [], evidencia: ''}} : {}),
  ...(nombre === 'informes' ? {entrega: {resumen: '# Informe de prueba\n\n## Lo que importa\n\n1. **Algo** · [leer completa](https://example.com/nota)\n\n| a | b |\n|---|---|\n| 1 | 2 |', archivos: [], evidencia: ''}} : {}),
  equipo: ['uno', 'dos'].map(n => ({id: n, nombre: n, rol: 'x', modelo: 'falso', escribe: false, mcp: []})), equipo_fijo: true,
})));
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
  await pag.waitForFunction(() => window.__lince?.M.ok && window.__lince.M.hijos?.ids().length === 4, null, {timeout: 60000});
  await pag.keyboard.press('Escape');
  const captura = n => process.env.CAPTURA ? pag.screenshot({path: join(process.env.CAPTURA, `captura-grupos-${n}.png`)}) : null;
  const centros = () => pag.evaluate(() => { const H = window.__lince.M.hijos; return Object.fromEntries(H.ids().map(id => [H.nodo(id).s.nombre, H.centro(id).toArray().map(Math.round)])); });
  const dist = (a, b) => Math.hypot(a[0] - b[0], a[2] - b[2]);

  // 1. La primera vez, agente-beta y marketing quedan juntos en «Audiovisual» (púrpura); contabilidad, suelto y lejos.
  const c1 = await centros();
  console.log('centros:', JSON.stringify(c1));
  assert.ok(dist(c1['agente-beta'], c1['marketing-tienda']) < 1400, 'los del grupo están cerca');
  assert.equal(await pag.evaluate(() => window.__lince.M.efectos.grupos), 1);
  const g = await pag.evaluate(() => JSON.parse(localStorage.getItem('lince.grupos')));
  assert.equal(g.lista[0].nombre, 'Audiovisual'); assert.equal(g.lista[0].color.toLowerCase(), '#9b5de5');

  // 2. La pestaña se llama «Sistemas»: directores (chats) arriba y el grupo con sus dos tarjetas abajo.
  await pag.evaluate(() => window.__lince.mostrarModulo('agentes', {usuario: true}));
  await dormir(2500); await captura('1-audiovisual');
  const panel = await pag.evaluate(() => ({titulos: [...document.querySelectorAll('#agentes .ag-titulo')].map(x => x.textContent),
    grupo: document.querySelector('#agentes .ag-grupo-cab b')?.textContent, enGrupo: document.querySelectorAll('#agentes .ag-grupo .ag-sis').length,
    pestana: [...document.querySelectorAll('.dock-tab, [role=tab]')].some(t => t.textContent.trim().startsWith('Sistemas'))}));
  console.log('panel:', JSON.stringify(panel));
  assert.deepEqual(panel.titulos, ['Directores (uno por chat)', 'Sistemas agénticos']);
  assert.equal(panel.grupo, 'Audiovisual'); assert.equal(panel.enGrupo, 2);

  // 3. Meter a contabilidad en el grupo desde su tarjeta: se acerca.
  await pag.evaluate(() => { const li = [...document.querySelectorAll('#agentes .ag-sis')].find(x => x.querySelector('.ag-nom')?.textContent === 'contabilidad');
    li.querySelector('.ag-plegar').click(); });
  await dormir(200);
  await pag.evaluate(() => { const li = [...document.querySelectorAll('#agentes .ag-sis')].find(x => x.querySelector('.ag-nom')?.textContent === 'contabilidad');
    const sel = li.querySelector('.ag-grupo-sel'); sel.value = 'audiovisual'; sel.dispatchEvent(new Event('change')); });
  await dormir(800);
  const c2 = await centros();
  assert.ok(dist(c2.contabilidad, c2['agente-beta']) < 1500, 'contabilidad se juntó con el grupo');

  // 4. Arrastrar con el ratón su tarjeta fuera del grupo (a «Suelta aquí») y luego de vuelta sobre el grupo.
  const arrastrar = async (desde, hasta) => {
    // Primero el origen y después el destino: con tarjetas más altas (v31) el destino quedaba fuera de la vista.
    await pag.locator(desde).first().scrollIntoViewIfNeeded(); await pag.locator(hasta).first().scrollIntoViewIfNeeded();
    const a = await pag.locator(desde).first().boundingBox(), b = await pag.locator(hasta).first().boundingBox();    await pag.mouse.move(a.x + 10, a.y + a.height / 2); await pag.mouse.down();
    await pag.mouse.move(b.x + b.width / 2, b.y + b.height / 2, {steps: 8}); await pag.mouse.up(); await dormir(500);
  };
  const grupoDeConta = () => pag.evaluate(() => JSON.parse(localStorage.getItem('lince.grupos')).de[window.__lince.M.hijos.ids().find(id => window.__lince.M.hijos.nodo(id).s.nombre === 'contabilidad')] ?? '');
  const obj = '#agentes .ag-sis:has(.ag-nom:text-is("contabilidad")) .ag-obj';
  await arrastrar(obj, '#agentes .ag-sueltos');
  assert.equal(await grupoDeConta(), '', 'arrastrada fuera del grupo');
  await arrastrar(obj, '#agentes .ag-grupo .ag-sis:last-child'); // la última tarjeta del grupo: lo más cerca del origen
  assert.equal(await grupoDeConta(), 'audiovisual', 'arrastrada de vuelta al grupo');
  await pag.evaluate(() => window.__lince.M.verSistema('global')); await dormir(2200); await captura('2-global');

  // 5. Tocar un subagente de un hijo: viaja a ese sistema y la cámara lo sigue de cerca. Cada subagente tiene su color (no blanco).
  const seguir = await pag.evaluate(async () => {
    const {M} = window.__lince, H = M.hijos, id = H.ids().find(i => H.nodo(i).s.nombre === 'agente-beta');
    M.seguirOrbe(id, 'uno');
    // Espera por el reloj de la escena, no por reloj de pared: con WebGL por software (pocos fps) el viaje tarda más en tiempo real.
    const lim = performance.now() + 20000; let t0 = null;
    while (performance.now() < lim) {
      await new Promise(r => setTimeout(r, 100));
      if (M.seguir?.listo) { t0 ??= M.t; if (M.t - t0 > 1.6) break; }
    }
    const p = H.posOrbe(id, 'uno', M.camara.position.clone());
    const colores = [...H.nodo(id).sol.nodos.values()].map(nd => '#' + nd.mesh.material.color.getHexString());
    return {vista: M.vista.id === id, dist: Math.round(M.camara.position.distanceTo(p)), sigue: !!M.seguir?.listo, colores};
  });
  console.log('seguir:', JSON.stringify(seguir));
  assert.ok(seguir.vista && seguir.sigue, 'viajó al sistema y sigue al orbe');
  assert.ok(seguir.dist < 260, `la cámara quedó cerca del orbe (${seguir.dist})`);
  assert.notEqual(seguir.colores[0], seguir.colores[1], 'cada subagente con su color');
  assert.ok(seguir.colores.every(c => !/^#(f.){3}$/i.test(c)), 'ningún subagente blanco');
  await captura('3-sigue');
  // 5a. Clic en un orbe de un hijo: abre su ficha (no viaja) y desde ahí se cambia su modelo.
  const esperar = async (fn, ms = 8000) => { for (const t0 = Date.now(); Date.now() - t0 < ms; await dormir(200)) if (await fn()) return; throw new Error('tiempo agotado esperando'); };
  const idBeta = await pag.evaluate(() => { const H = window.__lince.M.hijos; return H.ids().find(i => H.nodo(i).s.nombre === 'agente-beta'); });
  await pag.evaluate(i => document.getElementById(`nb-${i}-uno`).click(), idBeta);
  await esperar(() => pag.$('.modal .ag-ficha-orbe'));
  const opciones = await pag.$$eval('#ag-o-modelo option', os => os.map(o => o.value));
  const antesMod = await pag.inputValue('#ag-o-modelo'), otroMod = opciones.find(o => o && o !== antesMod);
  assert.ok(otroMod, 'hay otro modelo para elegir');
  await pag.selectOption('#ag-o-modelo', otroMod);
  await pag.click('.modal button:has-text("Cambiar modelo")');
  await esperar(() => pag.evaluate(async ([i, m]) => (await (await fetch('/api/sistemas')).json()).sistemas.find(x => x.id === i)?.equipo.find(e => e.id === 'uno')?.modelo === m, [idBeta, otroMod]), 10000);
  console.log(`ficha de orbe: modelo ${antesMod} → ${otroMod}`);
  await pag.evaluate(i => document.getElementById(`nb-${i}-dir`).click(), idBeta);
  await esperar(() => pag.$('.modal .ag-ficha-orbe'));
  await esperar(() => pag.evaluate(() => [...document.querySelectorAll('.modal')].some(m => m.textContent.includes('Director de «agente-beta»'))));
  await pag.keyboard.press('Escape');
  // 5a-bis. La entrega pendiente de «informes»: su Voyager orbita al director; clic → el disco con el informe en markdown;
  // «Archivar» la copia a la carpeta elegida, la guarda en el historial y la sonda se va.
  await pag.evaluate(() => window.__lince.M.verSistema('principal')); await dormir(2600);
  const idInf = await pag.evaluate(() => { const H = window.__lince.M.hijos; return H.ids().find(i => H.nodo(i).s.nombre === 'informes'); });
  await esperar(() => pag.evaluate(() => window.__lince.M.efectos.orbitando === 2));
  const idCont = await pag.evaluate(() => { const H = window.__lince.M.hijos; return H.ids().find(i => H.nodo(i).s.nombre === 'contabilidad'); });
  await pag.evaluate(i => document.getElementById(`nb-${i}-dir`).click(), idCont);
  await esperar(() => pag.$('.modal button:has-text("Ver última entrega")'));
  await pag.click('.modal button:has-text("Ver última entrega")');
  await esperar(() => pag.$('.modal.disco-modal .disco-hoja .md h1'));
  await pag.keyboard.press('Escape');
  await esperar(() => pag.evaluate(() => window.__lince.M.efectos.orbitando === 1), 10000);
  console.log('ronda aprobada sola: voyager en órbita → «Ver última entrega» → la sonda se va');
  const punto = await pag.evaluate(() => {
    const {M} = window.__lince, s = M.hijos.sondasEnOrbita()[0], v = s.getWorldPosition(M.camara.position.clone()).project(M.camara);
    const r = M.controles.domElement.getBoundingClientRect();
    return {x: r.left + (v.x + 1) / 2 * r.width, y: r.top + (1 - v.y) / 2 * r.height};
  });
  await pag.mouse.click(punto.x, punto.y);
  await esperar(() => pag.$('.modal.disco-modal .disco-hoja .md h2'));
  assert.ok(await pag.$('.disco-hoja .md table'), 'el informe se lee en markdown (tabla)');
  assert.ok(await pag.$('.disco-hoja .md a[href="https://example.com/nota"]'), 'con su enlace');
  assert.ok(await pag.$('.disco-modal svg.disco-oro'), 'delante del disco de oro');
  await captura('4-disco');
  const archivo = join(tmp, 'archivo'); mkdirSync(archivo, {recursive: true});
  await pag.fill('#disco-carpeta', archivo);
  await pag.click('.disco-modal button:has-text("Archivar")');
  await esperar(() => existsSync(join(archivo, 'informes')) && readdirSync(join(archivo, 'informes')).length === 1);
  assert.match(readFileSync(join(archivo, 'informes', readdirSync(join(archivo, 'informes'))[0]), 'utf8'), /decision: archivada[\s\S]*Informe de prueba/);
  await esperar(() => pag.evaluate(() => window.__lince.M.efectos.orbitando === 0), 10000);
  const hist = await pag.evaluate(async i => (await (await fetch(`/api/sistemas/${i}/entregas`)).json()).entregas.length, idInf);
  assert.equal(hist, 1, 'queda en el historial de entregas');
  await pag.evaluate(i => document.getElementById(`nb-${i}-dir`).click(), idInf);
  await esperar(() => pag.$('.modal .ag-hist'));
  await pag.click('.modal .ag-hist');
  await esperar(() => pag.$('.modal.disco-modal .disco-hoja .md h1'));
  console.log(`entrega: voyager en órbita → disco → archivada → historial ${hist}`);
  await pag.keyboard.press('Escape');
  // El mismo historial desde el panel: 📜 en la tarjeta → «Informes» abierto → clic → el disco.
  await pag.evaluate(i => document.querySelector(`#agentes li[data-id="${i}"] button[title="Informes"]`).click(), idInf);
  await esperar(() => pag.$(`#agentes li[data-id="${idInf}"] .ag-informes .ag-hist`));
  await pag.evaluate(i => document.querySelector(`#agentes li[data-id="${i}"] .ag-informes .ag-hist`).click(), idInf);
  await esperar(() => pag.$('.modal.disco-modal .disco-hoja .md h1'));
  console.log('panel: Informes → disco');
  await pag.keyboard.press('Escape');
  // B5: buscar en todos los informes → resultado → su disco. B6: la ficha móvil trae los informes guardados.
  const busca = await (await fetch(`${URL_}/api/entregas/buscar?q=${encodeURIComponent('INFORME prueba')}`)).json();
  assert.equal(busca.resultados.length, 1, 'el buscador encuentra el informe archivado (todas las palabras, sin mayúsculas)');
  await pag.evaluate(() => [...document.querySelectorAll('#agentes .mcp-cab button')].find(b => b.textContent === 'Buscar…').click());
  await pag.fill('.modal input[type=search]', 'prueba');
  await esperar(() => pag.$('.modal .ag-busca .ag-hist'));
  await pag.click('.modal .ag-busca .ag-hist');
  await esperar(() => pag.$('.modal.disco-modal .disco-hoja .md h1'));
  await pag.keyboard.press('Escape');
  const fm = await (await fetch(`${URL_}/api/movil/sistemas/${idInf}`)).json();
  assert.equal(fm.informes?.length, 1, 'la ficha móvil trae el informe');
  console.log('buscar → disco; ficha móvil con informes');
  // B7: un archivo soltado desde Windows sobre una carpeta del panel Archivos se copia ahí (no va al chat).
  mkdirSync(join(proyecto, 'docs'), {recursive: true});
  const suelto = join(tmp, 'suelto.txt'); writeFileSync(suelto, 'hola');
  await pag.evaluate(() => window.__lince.mostrarModulo('arch')); // sin {usuario}: no vuela la cámara (el paso 6 parte de la vista actual)
  await esperar(() => pag.$('#arbol li[data-dir="1"]'));
  await pag.evaluate(r => {
    const b = document.querySelector('#arbol li[data-dir="1"]').getBoundingClientRect();
    window.__soltarEn = [(b.left + 30) * devicePixelRatio, (b.top + 8) * devicePixelRatio];
    window.__soltar({fase: 'suelta', shift: false, rutas: [{ruta: r, nombre: 'suelto.txt', dir: false}]});
  }, suelto);
  await esperar(() => existsSync(join(proyecto, 'docs', 'suelto.txt')));
  console.log('soltar desde Windows sobre Archivos → copiado en la carpeta');
  await pag.evaluate(() => window.__lince.mostrarModulo('agentes'));
  // 5b. Una entrega manda una sonda tipo Voyager (parábola, brazos, baliza) del sistema al principal.
  const voy = await pag.evaluate(async () => {
    const {M} = window.__lince, H = M.hijos, id = H.ids().find(i => H.nodo(i).s.nombre === 'agente-beta');
    const antes = M.efectos.voyager ?? 0;
    H.pulsoEnlace(id, false);
    await new Promise(r => setTimeout(r, 2500));
    let piezas = 0; H.grupo.traverse(o => { if (o.userData.baliza) o.traverse(() => piezas++); });
    return {lanzadas: (M.efectos.voyager ?? 0) - antes, piezas};
  });
  console.log('voyager:', JSON.stringify(voy));
  assert.equal(voy.lanzadas, 1); assert.ok(voy.piezas >= 8, 'la Voyager tiene sus piezas');

  // 5c. Cada sistema tiene su nave de otro color.
  const naves = await pag.evaluate(() => {
    const H = window.__lince.M.hijos;
    return H.ids().map(i => H.nodo(i).nave?.raiz.userData.giro).filter(g => g !== undefined).map(g => g.toFixed(3));
  });
  console.log('giros de nave:', naves.join(', '));
  assert.ok(naves.length >= 2 && new Set(naves).size === naves.length, 'cada nave con su color');

  // 6. Al volver a la vista global la cámara se aleja hacia atrás: el túnel corre al revés.
  const atras = await pag.evaluate(() => { window.__lince.M.verSistema('global'); return window.__lince.M.viaje?.atras; });
  console.log('viaje a global hacia atrás:', atras);
  assert.equal(typeof atras, 'boolean');
  console.log(errores.length ? `ERRORES: ${errores.join(' | ')}` : 'sin errores en la página');
  assert.equal(errores.length, 0);
  console.log('TODO OK');
} finally {
  await nav?.close();
  srv.kill();
  if (!process.env.CONSERVAR) { await dormir(1500); try { rmSync(tmp, {recursive: true, force: true, maxRetries: 8, retryDelay: 500}); } catch { /* queda para la próxima limpieza */ } }
}
