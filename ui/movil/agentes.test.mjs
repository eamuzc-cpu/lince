// Pruebas de la pestaña «Agentes»: solo las funciones puras de `agentes.js`.
// No toca el DOM ni el servidor: importa el módulo y mira lo que devuelve.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {ordenar, esperanOk, miles, gasto, fraccion, acciones, charla, resumenArchivos, pendientePC, sumarPendiente, ESTADOS} from './agentes.js';

const TODOS = Object.keys(ESTADOS);

test('ordenar: espera tu OK, error, trabajando, pausado, listo, inactivo', () => {
  const lista = [
    {id: '1', nombre: 'A', estado: 'inactivo'},
    {id: '2', nombre: 'B', estado: 'listo'},
    {id: '3', nombre: 'C', estado: 'pausado'},
    {id: '4', nombre: 'D', estado: 'trabajando'},
    {id: '5', nombre: 'E', estado: 'error'},
    {id: '6', nombre: 'F', estado: 'aprobacion'},
  ];
  assert.deepEqual(ordenar(lista).map(s => s.estado), ['aprobacion', 'error', 'trabajando', 'pausado', 'listo', 'inactivo']);
});

test('ordenar desempata por nombre y no muta la lista de entrada', () => {
  const lista = [
    {nombre: 'zeta', estado: 'trabajando'},
    {nombre: 'alfa', estado: 'trabajando'},
    {nombre: 'Beta', estado: 'error'},
    {nombre: 'alfa', estado: 'aprobacion'},
  ];
  const copia = lista.map(s => ({...s}));
  const o = ordenar(lista);
  assert.deepEqual(o.map(s => s.nombre), ['alfa', 'Beta', 'alfa', 'zeta']);
  assert.deepEqual(lista, copia, 'la lista original queda igual');
  assert.notEqual(o, lista, 'devuelve otra lista');
});

test('esperanOk cuenta solo los que esperan tu OK', () => {
  const lista = TODOS.map(estado => ({estado})).concat({estado: 'aprobacion'}, {estado: 'aprobacion'});
  assert.equal(esperanOk(lista), 3);
  assert.equal(esperanOk([]), 0);
  assert.equal(esperanOk(TODOS.filter(e => e !== 'aprobacion').map(estado => ({estado}))), 0);
});

test('miles: sin separador hasta mil; k en miles; M con un decimal', () => {
  assert.equal(miles(0), '0');
  assert.equal(miles(950), '950');
  assert.equal(miles(1500), '2 k');
  assert.equal(miles(2500000), '2.5 M');
});

test('gasto: con presupuesto muestra los topes; sin presupuesto, solo lo gastado', () => {
  const sin = {turnos: 3, tokens: 12000, activo_ms: 4 * 60000};
  assert.equal(gasto(sin), '3 turnos · 12 k tokens · 4 min');
  assert.equal(gasto({...sin, presupuesto: {turnos: 10, tokens: 200000, minutos: 30}}), '3/10 turnos · 12 k/200 k tokens · 4/30 min');
  assert.equal(gasto({presupuesto: {minutos: 30}, activo_ms: 90000}), '2/30 min', 'los minutos se redondean');
});

test('gasto: un límite en 0 es «sin límite» y no se pinta', () => {
  assert.equal(gasto({turnos: 3, tokens: 1500, activo_ms: 120000, presupuesto: {turnos: 0, tokens: 0, minutos: 0}}), '3 turnos · 2 k tokens · 2 min');
});

test('gasto: todo en cero es cadena vacía', () => {
  assert.equal(gasto({}), '');
  assert.equal(gasto({turnos: 0, tokens: 0, activo_ms: 0}), '');
  assert.equal(gasto({presupuesto: {turnos: 0, tokens: 0, minutos: 0}}), '');
});

test('fraccion: null sin presupuesto; toma el límite más alto; nunca pasa de 1', () => {
  assert.equal(fraccion({turnos: 5, tokens: 5000}), null);
  assert.equal(fraccion({presupuesto: {turnos: 10, tokens: 1000}, turnos: 1, tokens: 500}), 0.5, 'gana tokens (0.5) sobre turnos (0.1)');
  assert.equal(fraccion({presupuesto: {turnos: 10, tokens: 1000}, turnos: 50, tokens: 500}), 1, 'se recorta a 1');
  assert.equal(fraccion({presupuesto: {minutos: 10}, activo_ms: 5 * 60000}), 0.5);
  assert.equal(fraccion({presupuesto: {}, turnos: 9}), null, 'un presupuesto sin límites no da fracción');
});

test('acciones: trabajando -> pausar y apagar', () => {
  assert.deepEqual(acciones({estado: 'trabajando'}).map(a => a.accion), ['pausar', 'apagar']);
});

test('acciones: pausado y error -> reanudar y apagar', () => {
  for (const estado of ['pausado', 'error']) {
    assert.deepEqual(acciones({estado}).map(a => a.accion), ['reanudar', 'apagar'], estado);
  }
});

test('acciones: espera tu OK -> aprobar y rechazar, las dos con confirmar:true', () => {
  const acc = acciones({estado: 'aprobacion'});
  assert.deepEqual(acc.map(a => a.accion), ['aprobar', 'rechazar']);
  assert.ok(acc.every(a => a.confirmar === true), 'aprobar y rechazar piden un segundo toque');
});

test('acciones: listo depende de si está importado; inactivo no ofrece nada', () => {
  assert.deepEqual(acciones({estado: 'listo', importado: true}), []);
  assert.deepEqual(acciones({estado: 'listo', importado: false}).map(a => a.accion), ['reanudar']);
  assert.deepEqual(acciones({estado: 'inactivo', importado: true}), []);
  assert.deepEqual(acciones({estado: 'inactivo'}), []);
});

test('acciones: desde el teléfono nunca se revierte, archiva ni elimina', () => {
  for (const estado of TODOS) {
    for (const importado of [true, false]) {
      const nombres = acciones({estado, importado}).flatMap(a => [a.accion, a.texto].map(String));
      for (const prohibido of ['revertir', 'archivar', 'eliminar']) {
        assert.ok(!nombres.some(n => n.toLowerCase().includes(prohibido)), `${estado}/${importado} no debe ofrecer «${prohibido}»`);
      }
    }
  }
});

test('charla: un importado recibe tareas en listo, inactivo, pausado y error', () => {
  for (const estado of ['listo', 'inactivo', 'pausado', 'error']) {
    const c = charla({estado, importado: true});
    assert.ok(c, `en ${estado} debe haber cuadro de texto`);
    assert.equal(c.accion, 'tarea');
    assert.equal(c.campo, 'tarea');
  }
});

test('charla: sin cuadro si el importado trabaja o espera tu OK', () => {
  assert.equal(charla({estado: 'trabajando', importado: true}), null);
  assert.equal(charla({estado: 'aprobacion', importado: true}), null);
});

test('charla: un no importado solo se reanuda con nota; trabajando no tiene cuadro', () => {
  for (const estado of ['pausado', 'error']) {
    const c = charla({estado, importado: false});
    assert.ok(c, `en ${estado} debe haber nota`);
    assert.equal(c.accion, 'reanudar');
    assert.equal(c.campo, 'nota');
  }
  assert.equal(charla({estado: 'trabajando', importado: false}), null);
  assert.equal(charla({estado: 'listo', importado: false}), null);
});

test('resumenArchivos: vacío, singular y suma de más/menos', () => {
  assert.equal(resumenArchivos({archivos: []}), 'Sin archivos cambiados');
  assert.equal(resumenArchivos({}), 'Sin archivos cambiados');
  assert.equal(resumenArchivos({archivos: [{ruta: 'a.js', mas: 10, menos: 2}]}), '1 archivo · +10 −2');
  assert.equal(resumenArchivos({archivos: [{mas: 40, menos: 10}, {mas: 2}, {menos: 2}]}), '3 archivos · +42 −12');
});

test('pendientePC recorta el nombre a 60 y el motivo a 200', () => {
  const p = pendientePC('n'.repeat(80), 'm'.repeat(300), 1234);
  assert.equal(p.nombre.length, 60);
  assert.equal(p.motivo.length, 200);
  assert.equal(p.ts, 1234);
  assert.equal(pendientePC('a', 'b').ts > 0, true, 'por defecto se pone la hora');
});

test('sumarPendiente no repite mismo nombre y motivo, y se queda con las últimas 20', () => {
  const uno = {nombre: 'sistema', motivo: 'Permiso para tocar la base', ts: 1};
  const dos = {nombre: 'sistema', motivo: 'Otra cosa', ts: 2};
  let l = sumarPendiente([], uno);
  l = sumarPendiente(l, dos);
  assert.deepEqual(l.map(p => p.motivo), [uno.motivo, dos.motivo]);
  l = sumarPendiente(l, {...uno, ts: 3});
  assert.deepEqual(l.map(p => p.motivo), [dos.motivo, uno.motivo], 'el repetido se mueve al final');
  assert.equal(l.length, 2, 'no se duplica');

  let veinte = [];
  for (let i = 0; i < 25; i++) veinte = sumarPendiente(veinte, {nombre: 's' + i, motivo: 'm' + i, ts: i});
  assert.equal(veinte.length, 20);
  assert.equal(veinte.at(-1).nombre, 's24', 'lo último entra al final');
  assert.equal(veinte[0].nombre, 's5', 'lo viejo se descarta');
});
