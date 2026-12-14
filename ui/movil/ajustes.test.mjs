// Pruebas de los ajustes del teléfono y del mapa compartido con el escritorio.
// No toca el DOM ni la producción: solo importa `ajustes.js` y lee los fuentes.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {FABRICA, VISTAS, normalizar, vistaEfectiva, cadencia, visibles, calidadInfo, disposicion, enSilencio, leerAncla, leerAtajo, barraAscii} from './ajustes.js';

const lince = readFileSync(new URL('../lince.js', import.meta.url), 'utf8');
const movil = readFileSync(new URL('./movil.js', import.meta.url), 'utf8');
const fabrica = () => ({...FABRICA});

test('normalizar ignora claves desconocidas y tipos que no son los de fábrica', () => {
  assert.deepEqual(normalizar({no_existe: 1, otra: 'x'}), fabrica(), 'las claves desconocidas no se copian');
  assert.deepEqual(normalizar({vista: 3}), fabrica(), 'vista numérica no vale');
  assert.deepEqual(normalizar({etiquetas: true}), fabrica(), 'etiquetas booleana no vale');
  assert.deepEqual(normalizar({telemetria: '5'}), fabrica(), 'telemetria en texto no vale');
  assert.deepEqual(normalizar({idioma: 42}), fabrica(), 'idioma numérico no vale');
  assert.deepEqual(normalizar({velocidad: '1'}), fabrica(), 'velocidad en texto no vale');
  assert.deepEqual(normalizar({tamano: '1'}), fabrica(), 'tamaño en texto no vale');
  assert.ok(!('no_existe' in normalizar({no_existe: 1})), 'no se inventan claves');
});

test('normalizar descarta valores fuera de la lista permitida', () => {
  assert.equal(normalizar({vista: '4d'}).vista, FABRICA.vista);
  assert.equal(normalizar({etiquetas: 'aveces'}).etiquetas, FABRICA.etiquetas);
  assert.equal(normalizar({telemetria: 3}).telemetria, FABRICA.telemetria);
  assert.equal(normalizar({telemetria: 0}).telemetria, FABRICA.telemetria);
  assert.equal(normalizar({idioma: 'fr-FR'}).idioma, FABRICA.idioma);
  assert.equal(normalizar({idioma: ''}).idioma, FABRICA.idioma);
});

test('normalizar conserva los valores válidos', () => {
  const r = normalizar({vista: '2d', velocidad: 0, etiquetas: 'nunca', telemetria: 10, tamano: 1.5, idioma: 'en-US'});
  assert.equal(r.vista, '2d');
  assert.equal(r.velocidad, 0);
  assert.equal(r.etiquetas, 'nunca');
  assert.equal(r.telemetria, 10);
  assert.equal(r.tamano, 1.5);
  assert.equal(r.idioma, 'en-US');
});

test('normalizar limita velocidad a 0..3 y tamaño a 0.8..1.5', () => {
  assert.equal(normalizar({velocidad: -5}).velocidad, 0);
  assert.equal(normalizar({velocidad: 0}).velocidad, 0);
  assert.equal(normalizar({velocidad: 3}).velocidad, 3);
  assert.equal(normalizar({velocidad: 9}).velocidad, 3);
  assert.equal(normalizar({tamano: 0.1}).tamano, 0.8);
  assert.equal(normalizar({tamano: 0.8}).tamano, 0.8);
  assert.equal(normalizar({tamano: 1.5}).tamano, 1.5);
  assert.equal(normalizar({tamano: 9}).tamano, 1.5);
});

test('normalizar con null o basura devuelve la fábrica', () => {
  for (const crudo of [null, undefined, 0, 1, 'basura', true, [], () => {}]) {
    assert.deepEqual(normalizar(crudo), fabrica(), `normalizar(${String(crudo)}) debería ser la fábrica`);
  }
});

test('vistaEfectiva: con ahorro de batería y la opción puesta, 2D; si no, la elegida', () => {
  assert.equal(vistaEfectiva('3d', true), '2d', 'con ahorro de batería va a 2D plano');
  assert.equal(vistaEfectiva('plano', true), '2d');
  assert.equal(vistaEfectiva('3d', true, false), '3d', 'sin la opción se respeta la vista');
  assert.equal(vistaEfectiva('3d', false), '3d');
  assert.equal(vistaEfectiva('plano', false), 'plano');
});

test('las vistas son tres y en este orden; los ajustes viejos (auto, liviano) se migran', () => {
  assert.deepEqual(VISTAS.map(v => v[0]), ['3d', 'plano', '2d']);
  assert.equal(FABRICA.vista, '3d');
  assert.equal(normalizar({vista: 'auto'}).vista, '3d');
  const l = normalizar({vista: 'liviano'});
  assert.equal(l.vista, '3d'); assert.equal(l.calidad, 2, 'liviano pasa a calidad baja');
  assert.equal(normalizar({calidad: 9}).calidad, FABRICA.calidad);
  assert.equal(normalizar({calidad: 5}).calidad, 5);
});

test('calidadInfo: más calidad = más polígonos, resolución y fps; el número depende de los agentes', () => {
  const p = n => calidadInfo(n, 10).poligonos;
  for (let n = 1; n < 5; n++) assert.ok(p(n + 1) > p(n), `calidad ${n + 1} debe tener más polígonos que ${n}`);
  assert.ok(calidadInfo(1, 10).fps < calidadInfo(5, 10).fps);
  assert.ok(calidadInfo(1, 10).pr <= calidadInfo(5, 10).pr);
  assert.ok(calidadInfo(3, 20).poligonos > calidadInfo(3, 10).poligonos);
  assert.equal(calidadInfo(99, 1).detalle, calidadInfo(5, 1).detalle, 'se acota a 1–5');
});

test('disposicion: cada agente tiene SU órbita; en plano todas horizontales; el Director no tiene', () => {
  const ags = Array.from({length: 11}, (_, i) => ({id: 'a' + i, critico: i >= 8}));
  ags.push({id: 'dir'});
  for (const plano of [false, true]) {
    const o = disposicion(ags, 'dir', plano);
    assert.equal(o.length, 11); assert.ok(!o.some(x => x.id === 'dir'));
    assert.equal(new Set(o.map(x => x.r.toFixed(3))).size, 11, 'ningún radio repetido');
    assert.ok(o.every(x => x.r >= 5 && x.r <= 13));
    if (plano) assert.ok(o.every(x => x.tilt === 0 && x.twist === 0)); else assert.ok(new Set(o.map(x => x.tilt)).size > 3, 'órbitas con distinta inclinación');
  }
  const o = disposicion(ags, 'dir', false);
  assert.ok(o.slice(0, 8).every(x => !x.critico) && o.slice(8).every(x => x.critico), 'los críticos van por fuera');
  assert.equal(disposicion([{id: 'x'}], 'dir', false)[0].r, 5, 'un solo agente: radio mínimo');
});

test('el inicio del móvil no trae botones de vista y todo está en Configuración', () => {
  const html = readFileSync(new URL('./index.html', import.meta.url), 'utf8');
  assert.ok(!/class="modos"|data-modo=/.test(html), 'sin botones de modo en el inicio');
  assert.ok(/calidadInfo/.test(movil) && /Calidad gráfica/.test(movil), 'la barra de calidad está en Ajustes');
  assert.ok(/visibles\(agentes, true\)/.test(movil), 'el mapa muestra todos los agentes (apagados atenuados)');
});
test('cadencia: 0 para 2 s, mínimo 5 con ahorro y 10 se respeta', () => {
  assert.equal(cadencia({telemetria: 2, ahorroDatos: false}, false), 0, '2 s sin datos = todas las muestras');
  assert.equal(cadencia({telemetria: 2, ahorroDatos: true}, false), 5, 'con ahorro de datos el mínimo es 5');
  assert.equal(cadencia({telemetria: 2, ahorroDatos: false}, true), 5, 'en datos móviles el mínimo es 5');
  assert.equal(cadencia({telemetria: 5, ahorroDatos: true}, false), 5);
  assert.equal(cadencia({telemetria: 10, ahorroDatos: false}, false), 10, '10 s se respeta sin ahorro');
  assert.equal(cadencia({telemetria: 10, ahorroDatos: true}, false), 10, '10 s se respeta con ahorro');
  assert.equal(cadencia({telemetria: 10, ahorroDatos: false}, true), 10);
});

const lista = [
  {id: 'director', activo: true},
  {id: 'explorador', activo: true},
  {id: 'implementador', activo: true},
  {id: 'deepseek', activo: true},
  {id: 'hydrogen', activo: true},
  {id: 'neon', activo: true, critico: true},
  {id: 'apagado', activo: false},
];

test('el mapa de escritorio sigue usando la regla de activos sin el director', () => {
  assert.ok(
    lince.includes('a.activo && a.id !== cfg.director'),
    "ui/lince.js ya no contiene la regla 'a.activo && a.id !== cfg.director'",
  );
});

test('visibles coincide con el mapa de escritorio: director + activos sin repetirlo', () => {
  const cfg = {director: 'director', agentes: lista};
  const mapa = [cfg.director, ...cfg.agentes.filter(a => a.activo && a.id !== cfg.director).map(a => a.id)];
  assert.deepEqual(mapa, ['director', 'explorador', 'implementador', 'deepseek', 'hydrogen', 'neon']);
  assert.deepEqual(visibles(lista, false).map(a => a.id), mapa, 'visibles(lista, false) debe ser exactamente la lista del mapa');
});

test('visibles con inactivos=true muestra todos, apagados incluidos', () => {
  assert.deepEqual(visibles(lista, true).map(a => a.id), lista.map(a => a.id));
  assert.deepEqual(visibles(lista, false).map(a => a.id), lista.filter(a => a.activo).map(a => a.id));
});

test('movil.js no filtra agentes por proveedor ni repite el filtro de activos', () => {
  assert.ok(!/agentes\s*\.\s*filter\s*\([^)\n]*proveedor/.test(movil), 'movil.js no debe filtrar agentes por proveedor');
  assert.ok(!/agentes\s*\.\s*filter\s*\(\s*\w+\s*=>\s*\w+\.activo\s*\)/.test(movil), "movil.js no debe usar 'agentes.filter(x => x.activo)'");
});

test('movimiento: «sistema» sigue al teléfono; «animado» y «reducido» lo ignoran', async () => {
  const {reduceMovimiento} = await import('./ajustes.js');
  assert.equal(FABRICA.movimiento, 'sistema');
  assert.equal(reduceMovimiento('sistema', true), true);
  assert.equal(reduceMovimiento('sistema', false), false);
  assert.equal(reduceMovimiento('animado', true), false, 'siempre animado ignora al sistema');
  assert.equal(reduceMovimiento('reducido', false), true);
  assert.equal(normalizar({movimiento: 'otro'}).movimiento, 'sistema');
});

test('el horario de silencio cruza la medianoche y apagado no calla nada', () => {
  const a = {silencio: true, silencioDesde: 22, silencioHasta: 8};
  assert.deepEqual([21, 22, 0, 7, 8].map(h => enSilencio(a, h)), [false, true, true, true, false]);
  assert.equal(enSilencio({...a, silencio: false}, 23), false);
  assert.equal(normalizar({silencioDesde: 99}).silencioDesde, 22, 'una hora imposible vuelve a la de fábrica');
});

test('leerAncla solo acepta avisos conocidos con ids simples', () => {
  assert.deepEqual(leerAncla('#aviso=entrega:ab12&sesion=s1'), {clase: 'entrega', id: 'ab12', sesion: 's1'});
  assert.equal(leerAncla('#aviso=turno').clase, 'turno');
  for (const malo of ['', '#aviso=entrega', '#aviso=agente:../x', '#aviso=otra:1', '#aviso=entrega:a/b']) assert.equal(leerAncla(malo), null, malo);
});

test('leerAtajo abre solo las tres pestañas del lanzador', () => {
  assert.equal(leerAtajo('#ir=orden'), 'chat');
  assert.equal(leerAtajo('#ir=codigo'), 'codigo');
  assert.equal(leerAtajo('#ir=agentes'), 'agentes');
  for (const malo of ['', '#ir=control', '#ir=__proto__', '#aviso=turno']) assert.equal(leerAtajo(malo), null, malo);
});

test('barraAscii llena según el porcentaje y no se sale', () => {
  assert.equal(barraAscii(50, 10), '█████░░░░░');
  assert.equal(barraAscii(-5, 4), '░░░░');
  assert.equal(barraAscii(250, 4), '████');
  assert.equal(barraAscii(undefined, 3), '░░░');
});
