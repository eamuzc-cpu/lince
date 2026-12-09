// E2E del ajuste «Movimiento» (v12.2). Levanta un Lince aislado (puerto, carpeta y datos desechables, sin agentes en marcha)
// y comprueba, en un navegador real, que las animaciones dependen del ajuste y NO de lo que diga Windows por defecto.
//
//   node tests/e2e/movimiento.mjs            (necesita `cargo build --release` y Playwright; ver RUTAS abajo)
//
// Variables opcionales: LINCE_EXE, PLAYWRIGHT_CORE (carpeta de playwright-core), NAVEGADOR (ruta de chrome/msedge), CAPTURA (png).
import {spawn} from 'node:child_process';
import {createRequire} from 'node:module';
import {cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync} from 'node:fs';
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
const captura = process.env.CAPTURA ?? join(raiz, '.equipo', 'captura-v12-2.png');
assert.ok(existsSync(exe), `falta ${exe}: corre cargo build --release`);
assert.ok(core, 'no encuentro playwright-core: define PLAYWRIGHT_CORE');
assert.ok(navegador, 'no encuentro Edge ni Chrome: define NAVEGADOR');
const {chromium} = createRequire(import.meta.url)(core);

const PUERTO = 7991, URL = `http://127.0.0.1:${PUERTO}`;
const tmp = mkdtempSync(join(tmpdir(), 'lince-e2e-'));
const carpeta2 = join(tmp, 'proyecto2'); // segunda pestaña: distinta carpeta (con la misma, el servidor devuelve la sesión ya abierta)
mkdirSync(join(tmp, 'proyecto')); mkdirSync(carpeta2); mkdirSync(join(tmp, 'local'));
const toml = readFileSync(join(raiz, 'lince.toml'), 'utf8').replace(/^puerto\s*=.*$/m, `puerto = ${PUERTO}`).replace(/^carpeta\s*=.*$/m, `carpeta = ${JSON.stringify(join(tmp, 'proyecto'))}`);
writeFileSync(join(tmp, 'lince.toml'), toml);
cpSync(join(raiz, 'assets'), join(tmp, 'assets'), {recursive: true}); // por si el arranque lee iconos
const agente = /\[\[agentes\]\]\s*id\s*=\s*"([^"]+)"/.exec(toml)?.[1];
assert.ok(agente, 'lince.toml sin agentes');

let srv = null;
// `winReduce` simula «Efectos de animación» de Windows apagados (LINCE_WINDOWS_REDUCE); el navegador, en cambio, SIEMPRE dice 'reduce'.
const arrancar = async (winReduce) => {
  srv = spawn(exe, ['--sin-ventana'], {cwd: tmp, env: {...process.env, LOCALAPPDATA: join(tmp, 'local'), LINCE_WINDOWS_REDUCE: winReduce ? '1' : '0'}, stdio: 'ignore'});
  for (let i = 0; i < 100; i++) { try { if ((await fetch(`${URL}/`)).ok) return; } catch { /* aún no escucha */ } await new Promise(r => setTimeout(r, 200)); }
  throw new Error('Lince aislado no arrancó');
};
const parar = async () => { srv?.kill(); srv = null; await new Promise(r => setTimeout(r, 500)); };
const fin = async (codigo) => { srv?.kill(); await new Promise(r => setTimeout(r, 300)); try { rmSync(tmp, {recursive: true, force: true}); } catch { /* Windows aún lo usa: es temporal */ } process.exit(codigo); };

const APARIENCIA = {velocidad_orbitas: 1, auto_rotacion: true, densidad_estrellas: 1, mostrar_etiquetas: true, tamano_fuente: 100};
async function ponerMovimiento(movimiento) {
  const r = await fetch(`${URL}/api/config/apariencia`, {method: 'PUT', headers: {'content-type': 'application/json'}, body: JSON.stringify({...APARIENCIA, movimiento})});
  assert.ok(r.ok, `PUT apariencia ${movimiento}: ${r.status} ${await r.text()}`);
}

// (ajuste, Windows con los efectos apagados) → ¿debe verse reducido?
const CASOS = [
  ['animado', true, false],   // el bug de v12.2: Windows sin efectos NO apaga Lince si el usuario eligió «Siempre animado»
  ['animado', false, false],
  ['sistema', true, true],
  ['sistema', false, false],
  ['reducido', false, true],
];

// Efectos de la fase 1: estela de la orden, chispas/temblor al terminar, texto en streaming y destello del árbol.
// Todo entra por `procesar`, el mismo camino que usa el servidor, para no depender de la red.
async function efectosFase1(pag, nombre, reducido, agente) {
  // Dispara un evento como lo haría el servidor (ts y sesión los pone el propio test).
  const enviar = (ev) => pag.evaluate(ev => {
    const l = window.__lince;
    l.procesar(l.activa, {...ev, ts: Date.now(), sesion: l.activa.id});
  }, ev);
  const ver = (fn) => pag.evaluate(fn);
  const m3d = await pag.evaluate(() => !!window.__lince.M.ok); // sin WebGL no hay mapa que mirar

  // 1) ESTELA: la orden 9001 del caso ya está dada; debe haber dejado su estela en el mapa.
  if (m3d) {
    const estela = await ver(() => window.__lince.M.efectos.estela);
    assert.equal(estela, reducido ? 0 : 1, `${nombre}: la estela ${reducido ? 'no debería' : 'debería'} crearse (estela=${estela})`);
    console.log('ok · ' + nombre + ' · estela de la orden');
  }

  // 2) FIN DE TAREA: chispas si termina bien, temblor si falla.
  if (m3d) {
    const e0 = await ver(() => ({...window.__lince.M.efectos}));
    await enviar({t: 'resultado', n: 9002, orden_id: 9001, de: agente, ok: true, resumen: 'listo', texto: 'listo'});
    await pag.waitForTimeout(150);
    const chispas = await ver(() => window.__lince.M.efectos.chispas);
    assert.equal(chispas - e0.chispas, reducido ? 0 : 1, `${nombre}: las chispas ${reducido ? 'no deberían' : 'deberían'} saltar (Δ=${chispas - e0.chispas})`);
    console.log('ok · ' + nombre + ' · chispas al terminar');

    await enviar({t: 'orden', n: 9003, orden_id: 9003, de: 'director', para: agente, texto: 'otra cosa'});
    await enviar({t: 'resultado', n: 9004, orden_id: 9003, de: agente, ok: false, resumen: 'fallo', texto: 'fallo'});
    await pag.waitForTimeout(100);
    const temblor = await ver(() => window.__lince.M.efectos.temblor);
    assert.equal(temblor - e0.temblor, reducido ? 0 : 1, `${nombre}: el temblor ${reducido ? 'no debería' : 'debería'} verse (Δ=${temblor - e0.temblor})`);
    console.log('ok · ' + nombre + ' · temblor al fallar');
  }

  // 3) TEXTO EN STREAMING: se pinta palabra a palabra; pintarParcial va por rAF, así que esperamos dos frames.
  const p1 = await pag.evaluate(async () => {
    const l = window.__lince;
    l.procesar(l.activa, {t: 'chat_delta', texto: 'Hola mundo', ts: Date.now(), sesion: l.activa.id});
    await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
    const pals = [...document.querySelectorAll('.msg.parcial .txt .pal')];
    window.__p0 = pals[0]; // referencia para comprobar luego que no se repinta lo ya escrito
    const txt = document.querySelector('.msg.parcial .txt');
    return {pals: pals.length, anims: pals[0]?.getAnimations().length ?? 0, texto: txt?.textContent, cursor: txt ? getComputedStyle(txt, '::after').animationName : null};
  });
  assert.equal(p1.texto, 'Hola mundo', `${nombre}: el parcial debe mostrar «Hola mundo» (vio «${p1.texto}»)`);
  assert.equal(p1.pals, reducido ? 0 : 2, `${nombre}: el parcial ${reducido ? 'no debería' : 'debería'} partirse en palabras (.pal=${p1.pals})`);
  if (!reducido) assert.equal(p1.anims > 0, true, `${nombre}: la primera palabra debería animarse (getAnimations=${p1.anims})`);
  assert.equal(p1.cursor, reducido ? 'none' : 'cursor-respira', `${nombre}: el cursor ${reducido ? 'no debería' : 'debería'} latir (${p1.cursor})`);
  console.log('ok · ' + nombre + ' · streaming por palabras');

  const p2 = await pag.evaluate(async () => {
    const l = window.__lince;
    l.procesar(l.activa, {t: 'chat_delta', texto: 'Hola mundo otra vez', ts: Date.now(), sesion: l.activa.id});
    await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));
    const pals = [...document.querySelectorAll('.msg.parcial .txt .pal')];
    return {pals: pals.length, texto: document.querySelector('.msg.parcial .txt')?.textContent, conectado: !!window.__p0?.isConnected};
  });
  assert.equal(p2.texto, 'Hola mundo otra vez', `${nombre}: el parcial creciente debe ser «Hola mundo otra vez» (vio «${p2.texto}»)`);
  if (!reducido) {
    assert.equal(p2.pals, 4, `${nombre}: solo deberían pintarse las palabras nuevas (.pal=${p2.pals})`);
    assert.equal(p2.conectado, true, `${nombre}: la primera palabra no debería repintarse`);
  }
  await enviar({t: 'chat_delta', texto: ''}); // limpia el parcial para no ensuciar lo que venga después
  console.log('ok · ' + nombre + ' · streaming creciente');

  // 4) ÁRBOL: un archivo tocado destella con el color del agente (el demo.txt lo crea el bucle antes de cargar).
  await pag.evaluate(() => window.__lince.mostrarModulo('arch'));
  await pag.waitForSelector('#arbol li[data-rel="demo.txt"] > button', {state: 'attached', timeout: 5000});
  const t = await pag.evaluate(a => {
    const l = window.__lince;
    l.procesar(l.activa, {t: 'tocado', n: 9005, ruta: 'demo.txt', toque: {tipo: 'modificado', agente: a, ts: Date.now(), veces: 1, ck: null}, ts: Date.now(), sesion: l.activa.id});
    const btn = document.querySelector('#arbol li[data-rel="demo.txt"] > button');
    if (!btn) return {falta: true};
    return {destello: btn.classList.contains('destello'), anims: btn.getAnimations().length, ag: getComputedStyle(btn).getPropertyValue('--ag').trim()};
  }, agente);
  assert.ok(!t.falta, `${nombre}: el árbol no muestra demo.txt`);
  assert.equal(t.destello, !reducido, `${nombre}: el archivo tocado ${reducido ? 'no debería' : 'debería'} destellar`);
  assert.equal(t.anims > 0, !reducido, `${nombre}: el destello ${reducido ? 'no debería' : 'debería'} animar (getAnimations=${t.anims})`);
  assert.notEqual(t.ag, '', `${nombre}: el destello debe llevar el color del agente (--ag vacío)`);
  console.log('ok · ' + nombre + ' · destello del archivo');
}

// Efectos de la fase 2: orbe «pensando»/«escribiendo», onda al tocar un archivo, tarjeta que vuela y lengüeta líquida.
// Igual que la fase 1, todo entra por `procesar` (ts y sesión los pone el test) y nada sube con «reducido».
async function efectosFase2(pag, nombre, reducido, agente) {
  // Dispara un evento como lo haría el servidor (ts y sesión los pone el propio test).
  const enviar = (ev) => pag.evaluate(ev => {
    const l = window.__lince;
    l.procesar(l.activa, {...ev, ts: Date.now(), sesion: l.activa.id});
  }, ev);
  const ver = (fn) => pag.evaluate(fn);
  const m3d = await pag.evaluate(() => !!window.__lince.M.ok); // sin WebGL no hay mapa que mirar

  // 1) ORBE «PENSANDO»: al trabajar sin salida la superficie ondula; un log la calma y pasa a «escribiendo».
  if (m3d) {
    const p0 = await ver(() => window.__lince.M.efectos.pensando);
    await enviar({t: 'estado', n: 9100, agente, estado: 'trabajando'});
    await pag.waitForTimeout(700);
    const piensa = await pag.evaluate(a => ({
      onda: window.__lince.M.nodos.get(a)?.onda ?? -1,
      efecto: window.__lince.M.efectos.pensando,
    }), agente);
    if (reducido) assert.equal(piensa.onda, 0, `${nombre}: el orbe pensando no debería ondular (onda=${piensa.onda})`);
    else assert.equal(piensa.onda > 0.3, true, `${nombre}: el orbe pensando debería ondular (onda=${piensa.onda})`);
    assert.equal(piensa.efecto - p0, reducido ? 0 : 1, `${nombre}: el efecto pensando ${reducido ? 'no debería' : 'debería'} lanzarse (Δ=${piensa.efecto - p0})`);
    console.log('ok · ' + nombre + ' · orbe pensando');

    const e0 = await ver(() => window.__lince.M.efectos.escribe);
    await enviar({t: 'log', n: 9101, agente, orden_id: 9001, texto: 'escribiendo'});
    await pag.waitForTimeout(400);
    const escribe = await pag.evaluate(a => ({
      efecto: window.__lince.M.efectos.escribe,
      onda: window.__lince.M.nodos.get(a)?.onda ?? -1,
    }), agente);
    assert.equal(escribe.efecto - e0, reducido ? 0 : 1, `${nombre}: el efecto escribe ${reducido ? 'no debería' : 'debería'} lanzarse (Δ=${escribe.efecto - e0})`);
    // relativo, no un umbral: con SwiftShader el render va lento y la onda tarda más en bajar
    if (!reducido) assert.equal(escribe.onda < piensa.onda, true, `${nombre}: la onda debería calmarse al escribir (antes ${piensa.onda}, ahora ${escribe.onda})`);
    console.log('ok · ' + nombre + ' · orbe escribiendo');
    await enviar({t: 'estado', n: 9102, agente, estado: 'inactivo'});
  }

  // 2) ONDA DE ARCHIVO TOCADO: una edición saca un anillo y el nombre; leer un archivo ya modificado no.
  if (m3d) {
    const e0 = await ver(() => window.__lince.M.efectos.ondaArch);
    await enviar({t: 'tocado', n: 9110, ruta: 'src/a.txt', accion: 'modificado', toque: {tipo: 'modificado', agente, ts: Date.now(), veces: 1, ck: null}});
    // la etiqueta entra al DOM en el siguiente cuadro del mapa: sin GPU puede tardar
    if (!reducido) await pag.waitForFunction(() => [...document.querySelectorAll('.arch-et')].some(x => x.textContent === 'a.txt'), null, {timeout: 5000});
    else await pag.waitForTimeout(100);
    const t1 = await ver(() => {
      const et = [...document.querySelectorAll('.arch-et')].find(x => x.textContent === 'a.txt'); // puede quedar viva la etiqueta de demo.txt (fase 1)
      return {onda: window.__lince.M.efectos.ondaArch, texto: et?.textContent ?? null, anims: et?.getAnimations().length ?? 0};
    });
    assert.equal(t1.onda - e0, reducido ? 0 : 1, `${nombre}: la onda de archivo ${reducido ? 'no debería' : 'debería'} salir (Δ=${t1.onda - e0})`);
    if (!reducido) {
      assert.equal(t1.texto, 'a.txt', `${nombre}: la onda debe nombrar a.txt (vio «${t1.texto}»)`);
      assert.equal(t1.anims > 0, true, `${nombre}: el nombre del archivo debería animarse (getAnimations=${t1.anims})`);
    }
    await enviar({t: 'tocado', n: 9111, ruta: 'src/a.txt', accion: 'consultado', toque: {tipo: 'modificado', agente, ts: Date.now(), veces: 1, ck: null}});
    await pag.waitForTimeout(100);
    const t2 = await ver(() => window.__lince.M.efectos.ondaArch);
    assert.equal(t2, t1.onda, `${nombre}: leer un archivo ya modificado no debe lanzar otra onda (${t1.onda} → ${t2})`);
    console.log('ok · ' + nombre + ' · onda de archivo tocado');
  }

  // 3) TARJETA QUE VUELA: la tarjeta de la orden sale del orbe del agente y aterriza en el chat (FLIP de 300 ms).
  await pag.evaluate(() => window.__lince.mostrarModulo('chat')); // sin el chat a la vista no hay a dónde volar
  const v0 = await ver(() => window.__lince.M.efectos.vuelo);
  const enVuelo = await pag.evaluate(a => {
    const l = window.__lince, caja = document.getElementById('msgs');
    caja.scrollTop = caja.scrollHeight; // la tarjeta tiene que caer dentro del chat para poder volar
    l.procesar(l.activa, {t: 'orden', n: 9120, orden_id: 9120, de: 'director', para: a, texto: 'vuela', ts: Date.now(), sesion: l.activa.id});
    const f = document.querySelector('.llamada.ll-vuelo'), real = document.querySelector('.llamada[data-orden="9120"]');
    return {vuelo: l.M.efectos.vuelo, fantasma: !!f, anims: f?.getAnimations().length ?? 0, vis: real?.style.visibility ?? null};
  }, agente);
  const vuela = !reducido && m3d; // sin mapa no hay orbe del que salir y la tarjeta entra normal
  assert.equal(enVuelo.vuelo - v0, vuela ? 1 : 0, `${nombre}: el vuelo ${vuela ? 'debería' : 'no debería'} lanzarse (Δ=${enVuelo.vuelo - v0})`);
  assert.equal(enVuelo.fantasma, vuela, `${nombre}: la tarjeta que vuela ${vuela ? 'debería' : 'no debería'} existir`);
  if (vuela) {
    assert.equal(enVuelo.anims > 0, true, `${nombre}: la tarjeta que vuela debería animarse (getAnimations=${enVuelo.anims})`);
    assert.equal(enVuelo.vis, 'hidden', `${nombre}: la tarjeta real debería ocultarse mientras vuela (visibility=${enVuelo.vis})`);
  } else {
    assert.equal(enVuelo.vis, '', `${nombre}: la tarjeta real debería verse (visibility=${enVuelo.vis})`);
  }
  // sin GPU los cuadros llegan de a pocos: se espera a que aterrice (300 ms de reloj, pero se resuelve en un cuadro)
  await pag.waitForFunction(() => !document.querySelector('.llamada.ll-vuelo'), null, {timeout: 5000}).catch(() => {});
  const aterriza = await ver(() => ({
    fantasma: !!document.querySelector('.llamada.ll-vuelo'),
    vis: document.querySelector('.llamada[data-orden="9120"]')?.style.visibility ?? null,
  }));
  assert.equal(aterriza.fantasma, false, `${nombre}: la tarjeta que vuela debería desaparecer al aterrizar`);
  assert.equal(aterriza.vis, '', `${nombre}: la tarjeta real debería volver a verse (visibility=${aterriza.vis})`);
  console.log('ok · ' + nombre + ' · tarjeta que vuela');

  // 4) LENGÜETA LÍQUIDA: al cambiar de pestaña se estira hasta cubrir la vieja y la nueva, y luego se recoge.
  // La segunda sesión (carpeta2) ya existe desde antes de cargar la página: ver el bucle de casos.
  await pag.waitForFunction(() => document.querySelectorAll('#tabs .tab').length === 2, null, {timeout: 10000});
  await pag.evaluate(() => document.querySelectorAll('#tabs .tab')[1].click()); // la segunda pasa a activa
  await pag.waitForTimeout(500); // deja terminar la lengüeta de ese primer cambio
  const l0 = await ver(() => window.__lince.M.efectos.lengueta);
  const ind = await pag.evaluate(() => {
    document.querySelector('#tabs .tab:first-child').click();
    const el = document.querySelector('#tabs .tab-ind');
    return {anims: el?.getAnimations().length ?? 0, liquida: !!el?.classList.contains('liquida'), lengueta: window.__lince.M.efectos.lengueta};
  });
  assert.equal(ind.anims > 0, !reducido, `${nombre}: la lengüeta ${reducido ? 'no debería' : 'debería'} animarse (getAnimations=${ind.anims})`);
  assert.equal(ind.liquida, !reducido, `${nombre}: la lengüeta ${reducido ? 'no debería' : 'debería'} ir líquida`);
  assert.equal(ind.lengueta - l0, reducido ? 0 : 1, `${nombre}: el efecto lengueta ${reducido ? 'no debería' : 'debería'} lanzarse (Δ=${ind.lengueta - l0})`);
  console.log('ok · ' + nombre + ' · lengüeta líquida de pestañas');
}

// Efectos de la fase 3: barrido del bloque de código, odómetro de gasto, diff, barra de tests con confeti,
// checkpoint («foto»), cuota de proveedor y agente nuevo. Todo entra por `procesar` (ts y sesión los pone el test);
// solo la cuota y el agente nuevo necesitan el mapa (WebGL), el resto es DOM.
async function efectosFase3(pag, nombre, reducido, agente, ctx) {
  // Dispara un evento como lo haría el servidor.
  const enviar = (ev) => pag.evaluate(ev => {
    const l = window.__lince;
    l.procesar(l.activa, {...ev, ts: Date.now(), sesion: l.activa.id});
  }, ev);
  const ver = (fn, arg) => pag.evaluate(fn, arg);
  const m3d = await pag.evaluate(() => !!window.__lince.M.ok); // sin WebGL no hay mapa que mirar

  // 1) BLOQUE DE CÓDIGO: entra con barrido (o sin él si el movimiento está reducido) y el botón copiar dibuja el check.
  await pag.evaluate(() => window.__lince.mostrarModulo('chat'));
  await enviar({t: 'chat', n: 9200, de: 'director', texto: '```js\nlet a = 1;\n```'});
  await pag.waitForSelector('.msg.director .md-codigo', {state: 'attached', timeout: 5000});
  const c0 = await ver(() => {
    const caja = [...document.querySelectorAll('.msg.director .md-codigo')].at(-1);
    return {barrido: caja.classList.contains('barrido'), anims: caja.getAnimations({subtree: true}).length};
  });
  assert.equal(c0.barrido, !reducido, `${nombre}: el bloque de código ${reducido ? 'no debería' : 'debería'} llevar barrido`);
  if (!reducido) assert.equal(c0.anims > 0, true, `${nombre}: el barrido del código debería animar (getAnimations=${c0.anims})`);
  console.log('ok · ' + nombre + ' · bloque de código');

  // El botón copiar es opacity:0 hasta hover: se pulsa desde JS con un portapapeles de mentira.
  await pag.evaluate(() => {
    const falso = async () => {};
    try {
      if (!navigator.clipboard) Object.defineProperty(navigator, 'clipboard', {value: {}, configurable: true});
      try { navigator.clipboard.writeText = falso; }
      catch { Object.defineProperty(navigator.clipboard, 'writeText', {value: falso, configurable: true}); }
    } catch { /* sin portapapeles: el clic igual debe dibujar el check */ }
  });
  const c1 = await pag.evaluate(async () => {
    const caja = [...document.querySelectorAll('.msg.director .md-codigo')].at(-1);
    caja.querySelector('.md-copiar').click();
    for (let i = 0; i < 100; i++) { // el check entra al DOM en un cuadro; se lee su animación justo al aparecer
      const path = caja.querySelector('.md-copiar .md-ok path');
      if (path) return {ok: true, anims: path.getAnimations().length};
      await new Promise(r => setTimeout(r, 25));
    }
    return {ok: false, anims: 0};
  });
  assert.equal(c1.ok, true, `${nombre}: el botón copiar debería dibujar el check`);
  assert.equal(c1.anims > 0, !reducido, `${nombre}: el check ${reducido ? 'no debería' : 'debería'} animarse (getAnimations=${c1.anims})`);
  console.log('ok · ' + nombre + ' · botón copiar');

  // 2) ODÓMETRO: el chip de gasto rueda al subir el importe y no al bajarlo; el texto final es solo el nuevo.
  const gasto = (usd) => ({t: 'gasto', gasto: {usd, tokens_in: 100, tokens_out: 50, estimado: false, nivel: 'ok', fraccion: 0, limite: {usd: 0, tokens: 0}}});
  await enviar({...gasto(0.0123), n: 9210});
  const o1 = await ver(() => window.__lince.M.efectos.odometro); // cuenta justo antes del segundo envío
  await enviar({...gasto(0.0145), n: 9211});
  const o2 = await pag.evaluate(() => {
    const chip = document.querySelector('#chip-gasto');
    return {anims: chip?.getAnimations({subtree: true}).length ?? 0, odometro: window.__lince.M.efectos.odometro};
  });
  assert.equal(o2.anims > 0, !reducido, `${nombre}: el chip ${reducido ? 'no debería' : 'debería'} rodar al subir (getAnimations=${o2.anims})`);
  assert.equal(o2.odometro - o1, reducido ? 0 : 1, `${nombre}: el odómetro ${reducido ? 'no debería' : 'debería'} girar al subir (Δ=${o2.odometro - o1})`);
  // el chip debe acabar mostrando solo el texto final (sin dígitos viejos) y anunciarlo igual a lectores
  const textoFinal = 'US$ 0.0145 · 150 tok';
  await pag.waitForFunction(t => {
    const chip = document.querySelector('#chip-gasto');
    return !!chip && chip.textContent.replace(/\s+/g, ' ').trim() === t && chip.getAttribute('aria-label') === t;
  }, textoFinal, {timeout: 5000});
  const o3 = await ver(() => window.__lince.M.efectos.odometro);
  await enviar({...gasto(0.0100), n: 9212});
  await pag.waitForTimeout(300); // si rodara hacia abajo, ya habría contado
  const o4 = await ver(() => window.__lince.M.efectos.odometro);
  assert.equal(o4, o3, `${nombre}: bajar el gasto no debe girar el odómetro (${o3} → ${o4})`);
  console.log('ok · ' + nombre + ' · odómetro de gasto');

  // 3) DIFF: añadidas y borradas se animan, y la borrada queda tachada pero legible.
  const d = await pag.evaluate(() => {
    const caja = window.__lince.vistaDoc({tipo: 'diff', texto: '@@ -1,2 +1,2 @@\n-viejo\n+nuevo\n resto'});
    document.body.append(caja);
    const add = caja.querySelector('.add'), del = caja.querySelector('.del');
    const r = {add: add?.getAnimations().length ?? 0, del: del?.getAnimations().length ?? 0,
      tachado: del ? getComputedStyle(del).textDecorationLine : '', texto: del?.textContent ?? null};
    caja.remove();
    return r;
  });
  assert.equal(d.add > 0, !reducido, `${nombre}: la línea añadida ${reducido ? 'no debería' : 'debería'} animarse (getAnimations=${d.add})`);
  assert.equal(d.del > 0, !reducido, `${nombre}: la línea borrada ${reducido ? 'no debería' : 'debería'} animarse (getAnimations=${d.del})`);
  assert.equal(d.tachado.includes('line-through'), true, `${nombre}: la línea borrada debe quedar tachada (${d.tachado})`);
  assert.equal(d.texto, '-viejo', `${nombre}: la línea borrada debe seguir legible (vio «${d.texto}»)`);
  console.log('ok · ' + nombre + ' · diff');

  // 4) TESTS: la barra reparte hechos/fallos; el confeti solo sale si la corrida termina bien (y viene de «viva»).
  await enviar({t: 'tests', n: 9220, run: 9220, comando: 'cargo test', pide: 'usuario'});
  await pag.waitForSelector('.llamada.pruebas[data-run="9220"] .pr-barra', {state: 'attached', timeout: 5000});
  await enviar({t: 'tests_avance', n: 9221, run: 9220, hechos: 3, total: 10, fallan: 1, linea: 'test x ... FAILED'});
  const b1 = await pag.evaluate(() => {
    const bar = document.querySelector('.llamada.pruebas[data-run="9220"] .pr-barra');
    return {i: bar?.querySelector('i')?.style.width ?? null, b: bar?.querySelector('b')?.style.width ?? null,
      anims: bar?.getAnimations({subtree: true}).length ?? 0};
  });
  assert.equal(b1.i, '20%', `${nombre}: la barra debería marcar 20 % hechos (${b1.i})`); // pasan = 3-1 = 2 de 10
  assert.equal(b1.b, '10%', `${nombre}: la barra debería marcar 10 % fallos (${b1.b})`);
  assert.equal(b1.anims > 0, !reducido, `${nombre}: la barra ${reducido ? 'no debería' : 'debería'} animar el ancho (getAnimations=${b1.anims})`);
  console.log('ok · ' + nombre + ' · barra de tests');

  const cf0 = await ver(() => window.__lince.M.efectos.confeti);
  await enviar({t: 'tests_fin', n: 9222, run: 9220, ok: false, motivo: 'fallan', resumen: {pasan: 9, fallan: 1, total: 10, fallos: []}, ms: 1200});
  await pag.waitForTimeout(300); // si fuera a confetear, ya lo habría hecho
  const sinConfeti = await ver(() => ({confeti: window.__lince.M.efectos.confeti, cajas: document.querySelectorAll('.confeti').length}));
  assert.equal(sinConfeti.confeti, cf0, `${nombre}: un fin con fallos no debe lanzar confeti (Δ=${sinConfeti.confeti - cf0})`);
  assert.equal(sinConfeti.cajas, 0, `${nombre}: un fin con fallos no debe dejar confeti en el DOM (${sinConfeti.cajas})`);
  console.log('ok · ' + nombre + ' · tests sin confeti al fallar');

  // Otra corrida entera, sin fallos: avance al 100 % y fin ok → confeti (salvo con movimiento reducido).
  await enviar({t: 'tests', n: 9223, run: 9221, comando: 'cargo test', pide: 'usuario'});
  await pag.waitForSelector('.llamada.pruebas[data-run="9221"] .pr-barra', {state: 'attached', timeout: 5000});
  await enviar({t: 'tests_avance', n: 9224, run: 9221, hechos: 10, total: 10, fallan: 0, linea: 'ok'});
  await pag.waitForTimeout(100);
  const cf1 = await ver(() => window.__lince.M.efectos.confeti);
  await enviar({t: 'tests_fin', n: 9225, run: 9221, ok: true, motivo: '', resumen: {pasan: 10, fallan: 0, total: 10, fallos: []}, ms: 1200});
  const barFin = await pag.evaluate(() => {
    const bar = document.querySelector('.llamada.pruebas[data-run="9221"] .pr-barra');
    return {i: bar?.querySelector('i')?.style.width ?? null, b: bar?.querySelector('b')?.style.width ?? null};
  });
  assert.equal(barFin.i, '100%', `${nombre}: al terminar bien la barra debe quedar al 100 % (${barFin.i})`);
  assert.equal(barFin.b, '0%', `${nombre}: al terminar bien no debe quedar tramo rojo (${barFin.b})`);
  let hubo = 0;
  if (reducido) await pag.waitForTimeout(400); // si fuera a confetear, ya lo habría hecho
  else hubo = await pag.waitForFunction(() => {
    const n = document.querySelectorAll('.confeti').length; // caen y se van: se espera a que estén todos
    return n >= 6 ? n : false;
  }, null, {timeout: 5000, polling: 50}).then(h => h.jsonValue()).catch(() => 0);
  const cf2 = await ver(() => ({confeti: window.__lince.M.efectos.confeti, cajas: document.querySelectorAll('.confeti').length}));
  assert.equal(cf2.confeti - cf1, reducido ? 0 : 1, `${nombre}: el confeti ${reducido ? 'no debería' : 'debería'} lanzarse al terminar bien (Δ=${cf2.confeti - cf1})`);
  if (reducido) assert.equal(cf2.cajas, 0, `${nombre}: con movimiento reducido no debe haber confeti (${cf2.cajas})`);
  else assert.equal(hubo >= 6, true, `${nombre}: deberían salir al menos 6 piezas de confeti (${hubo})`);
  console.log('ok · ' + nombre + ' · confeti al terminar bien');

  // 5) CHECKPOINT («foto»): al llegar el resultado con cambios, la tarjeta se marca y suelta la miniatura.
  await enviar({t: 'orden', n: 9230, orden_id: 9230, de: 'director', para: agente, texto: 'edita'});
  await pag.waitForSelector('.llamada[data-orden="9230"]', {state: 'attached', timeout: 5000});
  const foto = await pag.evaluate(a => {
    const l = window.__lince;
    const f0 = l.M.efectos.foto;
    l.procesar(l.activa, {t: 'resultado', n: 9231, orden_id: 9230, de: a, ok: true, escribe: true, resumen: 'listo', texto: 'listo',
      cambios: {n: 7, archivos: [{estado: 'M', ruta: 'a.txt', mas: 2, menos: 1}], mas: 2, menos: 1}, ts: Date.now(), sesion: l.activa.id});
    const tarjeta = document.querySelector('.llamada[data-orden="9230"]');
    const mini = document.querySelector('.ll-foto');
    return {clase: tarjeta?.classList.contains('foto') ?? false, mini: !!mini, anims: mini?.getAnimations().length ?? 0,
      delta: l.M.efectos.foto - f0};
  }, agente);
  assert.equal(foto.clase, !reducido, `${nombre}: la tarjeta ${reducido ? 'no debería' : 'debería'} marcarse como foto`);
  assert.equal(foto.mini, !reducido, `${nombre}: la miniatura ${reducido ? 'no debería' : 'debería'} existir`);
  if (!reducido) assert.equal(foto.anims > 0, true, `${nombre}: la miniatura debería animarse (getAnimations=${foto.anims})`);
  assert.equal(foto.delta, reducido ? 0 : 1, `${nombre}: el efecto foto ${reducido ? 'no debería' : 'debería'} lanzarse (Δ=${foto.delta})`);
  await pag.waitForFunction(() => !document.querySelector('.ll-foto'), null, {timeout: 5000}).catch(() => {});
  assert.equal(await ver(() => !!document.querySelector('.ll-foto')), false, `${nombre}: la miniatura debería desaparecer`);
  console.log('ok · ' + nombre + ' · checkpoint («foto»)');

  // 6) CUOTA: el halo se adelgaza al recibir el saldo y la rotación de cuenta barre (necesita el mapa).
  if (m3d) {
    const validos = ['claude', 'gemini', 'deepseek'];
    const prov = await ver(a => window.__lince.cfg?.porId?.get(a)?.proveedor ?? null, agente);
    const buscaClaude = () => {
      const l = window.__lince, crudo = l.cfg?.agentes;
      const lista = crudo instanceof Map ? [...crudo.values()] : Array.isArray(crudo) ? crudo : Object.values(crudo ?? {});
      return lista.find(x => x?.proveedor === 'claude')?.id ?? null;
    };
    let agCuota = null, provCuota = null;
    if (validos.includes(prov)) { agCuota = agente; provCuota = prov; }
    else {
      await pag.waitForFunction(buscaClaude, null, {timeout: 5000}).catch(() => {});
      agCuota = await ver(buscaClaude);
      provCuota = 'claude';
    }
    if (!agCuota) console.log('aviso · ' + nombre + ' · cuota: no hay agente con proveedor de cuota, se salta');
    else {
      const saldo = (proveedor) => ({lista: [{proveedor, cuenta_id: 't1', nombre: 'Prueba', estado: 'ok', motivo: null,
        actualizado: Date.now() / 1000, disponible: true, saldo_monetario: null,
        ventanas: [{id: '5h', etiqueta: '5 h', usado: 0.8, nivel: 'berm', reinicia: 0, reinicia_texto: null}]}], sin_cuota: {}});
      await pag.evaluate(s => window.__lince.recibirSaldos(s), saldo(provCuota));
      const q = await ver(a => window.__lince.M.cuotas.get(a), agCuota);
      assert.equal(q, 0.8, `${nombre}: la cuota debe quedar en 0.8 al instante (${q})`);
      if (reducido) await pag.waitForTimeout(300); // sin animación la cuota ya está en su sitio
      else await pag.waitForFunction(a => {
        const nd = window.__lince.M.nodos.get(a);
        return !!nd && nd.cuota > 0.1 && nd.halo.scale.x < nd.radio * 5;
      }, agCuota, {timeout: 5000});
      const nd = await ver(a => {
        const n = window.__lince.M.nodos.get(a);
        return n ? {cuota: n.cuota, halo: n.halo.scale.x, radio: n.radio} : null;
      }, agCuota);
      assert.ok(nd, `${nombre}: el nodo del agente debería existir en el mapa`);
      if (reducido) assert.equal(nd.cuota, 0.8, `${nombre}: con reducido la cuota no se anima (${nd.cuota})`);
      else assert.equal(nd.cuota > 0.1, true, `${nombre}: la cuota debería animarse (cuota=${nd.cuota})`);
      assert.equal(nd.halo < nd.radio * 5, true, `${nombre}: el halo debería adelgazarse (${nd.halo} vs radio*5=${nd.radio * 5})`);
      console.log('ok · ' + nombre + ' · cuota y halo');

      const bar0 = await ver(() => window.__lince.M.efectos.barrido);
      await enviar({t: 'rotacion', n: 9240, agente: agCuota, de: 'Prueba', a: 'Otra', motivo: 'agotada'});
      await pag.waitForTimeout(150);
      const bar1 = await ver(() => window.__lince.M.efectos.barrido);
      assert.equal(bar1 - bar0, reducido ? 0 : 1, `${nombre}: la rotación ${reducido ? 'no debería' : 'debería'} barrer (Δ=${bar1 - bar0})`);
      console.log('ok · ' + nombre + ' · rotación de cuenta');
      await pag.evaluate(() => window.__lince.recibirSaldos({lista: [], sin_cuota: {}})); // deja el estado como estaba
    }
  }

  // 7) AGENTE NUEVO: la primera carga guarda la lista sin animar; un id ausente entra con «nace».
  // Recarga la página, así que va al final de todo.
  if (m3d) {
    const antes = await ver(() => {
      const l = window.__lince;
      return {ids: [...l.M.nodos.keys()], vistos: JSON.parse(localStorage.getItem('lince.agentes-vistos') ?? 'null'), nace: l.M.efectos.nace};
    });
    assert.ok(Array.isArray(antes.vistos), `${nombre}: la primera carga debería guardar lince.agentes-vistos`);
    for (const id of antes.ids) assert.ok(antes.vistos.includes(id), `${nombre}: la lista guardada debería incluir al agente ${id}`);
    assert.equal(antes.nace, 0, `${nombre}: la primera carga no debería animar agentes nuevos (nace=${antes.nace})`);
    await pag.evaluate(ids => localStorage.setItem('lince.agentes-vistos', JSON.stringify(ids.slice(1))), antes.ids); // falta el primero
    await pag.reload();
    await pag.waitForFunction(() => window.__lince?.activa?.S.cargado && window.__lince?.M?.ok, null, {timeout: 20000});
    if (reducido) await pag.waitForTimeout(500); // sin animación no hay contador que esperar
    else await pag.waitForFunction(() => window.__lince.M.efectos.nace === 1, null, {timeout: 5000}).catch(() => {});
    await pag.waitForFunction(n => window.__lince.M.nodos.size >= n, antes.ids.length, {timeout: 5000}).catch(() => {});
    const despues = await ver(() => ({
      nace: window.__lince.M.efectos.nace,
      vistos: JSON.parse(localStorage.getItem('lince.agentes-vistos') ?? 'null'),
    }));
    assert.equal(despues.nace, reducido ? 0 : 1, `${nombre}: un agente sin ver ${reducido ? 'no debería' : 'debería'} nacer (nace=${despues.nace})`);
    assert.ok(Array.isArray(despues.vistos), `${nombre}: tras la recarga la lista guardada debe existir`);
    for (const id of antes.ids) assert.ok(despues.vistos.includes(id), `${nombre}: tras la recarga la lista guardada debería volver a tener al agente ${id}`);
    console.log('ok · ' + nombre + ' · agente nuevo');
  }
}

let ok = false;
try {
  const nav = await chromium.launch({executablePath: navegador, headless: true, args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist']});
  let hubo3d = false;
  for (const win of [true, false]) {
    await arrancar(win);
  // Segunda pestaña (lengüeta líquida): el cliente solo conoce las sesiones que ya existen al cargar la página
  // (no llega ningún aviso por SSE al crear una), así que se crea antes de abrir cada caso. Es idempotente: si
  // la carpeta ya está abierta, el servidor devuelve esa misma sesión.
  const extra = await fetch(`${URL}/api/sesiones`, {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify({carpeta: carpeta2})});
  assert.ok(extra.ok, `POST sesión extra: ${extra.status} ${await extra.text()}`);
  for (const [mov, w, reducido] of CASOS.filter(c => c[1] === win)) {
    const nombre = `movimiento=${mov}, Windows sin efectos=${w}`;
    await ponerMovimiento(mov);
    const ctx = await nav.newContext({reducedMotion: 'reduce', viewport: {width: 1360, height: 860}});
    await ctx.addInitScript(() => localStorage.setItem('lince.sin-aviso-carpeta', 'true')); // sin el aviso de «carpeta con Lince»
  const pag = await ctx.newPage();
    const errores = []; pag.on('pageerror', e => errores.push(e.message));
    writeFileSync(join(tmp, 'proyecto', 'demo.txt'), 'hola\n'); // el árbol lee esta carpeta: hace falta un archivo real
    await pag.goto(URL);
    await pag.waitForFunction(() => window.__lince?.activa && window.__lince.activa.S.cargado, null, {timeout: 20000});
    assert.equal(await pag.evaluate(() => window.__lince.reducir), reducido, `${nombre}: estado reducir`);
    assert.equal(await pag.evaluate(() => document.body.classList.contains('reducir')), reducido, `${nombre}: clase body.reducir`);

    // Lo que hace el director al repartir una orden (el mismo evento que emite el servidor).
    const r = await pag.evaluate(a => {
      const l = window.__lince;
      l.procesar(l.activa, {t: 'orden', n: 9001, orden_id: 9001, de: 'director', para: a, texto: 'haz una calculadora', ts: Date.now(), sesion: l.activa.id});
      return {pulsos: l.M.pulsos.length};
    }, agente);
    await pag.waitForSelector('.llamada[data-e=viva] .ll-punto', {state: 'attached', timeout: 5000});
    const anims = await pag.evaluate(() => document.querySelector('.llamada[data-e=viva] .ll-punto').getAnimations().length);
    assert.equal(anims > 0, !reducido, `${nombre}: la tarjeta ${reducido ? 'no debería' : 'debería'} latir (getAnimations=${anims})`);

    const m3d = await pag.evaluate(() => window.__lince.M.ok);
    if (m3d) {
      hubo3d = true;
      assert.equal(r.pulsos > 0, !reducido, `${nombre}: pulso 3D ${reducido ? 'no debería' : 'debería'} crearse (pulsos=${r.pulsos})`);
      const az = () => pag.evaluate(() => window.__lince.M.controles.getAzimuthalAngle());
      const a0 = await az(); await pag.waitForTimeout(1200); const a1 = await az();
      assert.equal(Math.abs(a1 - a0) > 1e-4, !reducido, `${nombre}: el mapa ${reducido ? 'no debería' : 'debería'} autorrotar (Δ=${(a1 - a0).toFixed(5)})`);
    }
    await efectosFase1(pag, nombre, reducido, agente);
    await efectosFase2(pag, nombre, reducido, agente);
    await efectosFase3(pag, nombre, reducido, agente, ctx);
    if (mov === 'animado' && w) { await pag.waitForTimeout(300); await pag.screenshot({path: captura}); }
    assert.deepEqual(errores, [], `${nombre}: errores de JS en la página`);
    console.log(`ok · ${nombre} → ${reducido ? 'reducido' : 'animado'}${m3d ? '' : ' (sin WebGL: solo tarjeta)'}`);
    await ctx.close();
  }
    await parar();
  }
  if (!hubo3d) console.warn('AVISO: este navegador no creó WebGL; no se comprobó el mapa 3D (sí la tarjeta).');
  await nav.close();
  ok = true;
  console.log('E2E movimiento: todo bien');
} catch (e) {
  console.error('E2E movimiento FALLÓ:', e.message ?? e);
}
await fin(ok ? 0 : 1);
