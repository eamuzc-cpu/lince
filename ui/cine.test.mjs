// Pruebas del modo cine: recorrido suave por los sitios, sin DOM, sin THREE y sin timers reales.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {crearCine} from './cine.js';

const asentar = async () => { for (let i = 0; i < 40; i++) await Promise.resolve(); };

function armar(fuente, {pausa = 1000, volarA, esperar} = {}) {
  const datos = {vuelos: [], esperas: [], duraciones: [], terminados: []};
  datos.cine = crearCine({
    sitios: typeof fuente === 'function' ? fuente : () => fuente,
    volarA: volarA ?? (id => { datos.vuelos.push(id); return Promise.resolve(id); }),
    esperar: esperar ?? (ms => new Promise(r => datos.esperas.push({ms, r}))),
    pausa,
    alTerminar: () => datos.terminados.push(1),
  });
  // Avanza `n` vueltas resolviendo cada espera falsa: vuelo + pausa.
  datos.paso = async (n = 1) => {
    for (let i = 0; i < n; i++) {
      await asentar();
      const e = datos.esperas.shift();
      assert.ok(e, 'debía haber una espera pendiente');
      datos.duraciones.push(e.ms);
      e.r();
    }
    await asentar();
  };
  datos.cerrar = () => { datos.cine.parar(); for (const e of datos.esperas.splice(0)) e.r(); };
  return datos;
}

const principal = (trabajando = false, orden = 0) => ({id: 'principal', trabajando, orden});

test('recorre principal, luego los que trabajan por orden y al final el resto', async () => {
  const h = armar([principal(), {id: 'a', trabajando: true, orden: 2}, {id: 'b', trabajando: true, orden: 1}, {id: 'c', trabajando: false, orden: 0}]);
  h.cine.iniciar();
  await h.paso(4);
  assert.deepEqual(h.vuelos.slice(0, 4), ['principal', 'b', 'a', 'c'], 'orden de la vuelta');
  assert.deepEqual(h.duraciones, [600, 1000, 1000, 600], 'pausa: 0,6 si no trabaja');
  await h.paso(2);
  assert.deepEqual(h.vuelos.slice(4, 6), ['principal', 'b'], 'la vuelta se repite sin pegarse dos veces');
  h.cerrar();
});

test('parar a media espera corta el recorrido', async () => {
  const h = armar([principal(true), {id: 'a', trabajando: true, orden: 1}]);
  h.cine.iniciar();
  await asentar();
  assert.deepEqual(h.vuelos, ['principal']);
  assert.equal(h.cine.actual(), 'principal');
  assert.equal(h.esperas.length, 1, 'está esperando la pausa');

  h.cine.parar();
  assert.equal(h.cine.activo(), false);
  assert.equal(h.cine.actual(), null);
  for (const e of h.esperas.splice(0)) e.r();
  await asentar();
  assert.deepEqual(h.vuelos, ['principal'], 'no vuelve a volar');
  assert.deepEqual(h.terminados, [1]);
});

test('parar durante el vuelo no lanza otro vuelo al llegar', async () => {
  const pendientes = [], terminados = [];
  const h = armar([principal(true), {id: 'a', trabajando: true, orden: 1}], {
    volarA: id => { h.vuelos.push(id); return new Promise(r => pendientes.push(r)); },
  });
  h.cine.iniciar();
  await asentar();
  assert.deepEqual(h.vuelos, ['principal']);
  h.cine.parar();
  pendientes[0]('llegó');
  await asentar();
  assert.equal(h.vuelos.length, 1, 'la promesa vuelve pero el bucle termina');
  assert.deepEqual(h.terminados, [1]);
  assert.equal(h.cine.actual(), null);
});

test('los sitios nacen y mueren entre vueltas', async () => {
  let lista = [principal(), {id: 'a', trabajando: true, orden: 1}];
  const h = armar(() => lista);
  h.cine.iniciar();
  await h.paso(2);
  assert.deepEqual(h.vuelos.slice(0, 2), ['principal', 'a']);

  lista = [principal(), {id: 'b', trabajando: true, orden: 1}];
  await h.paso(2);
  assert.deepEqual(h.vuelos.slice(2, 4), ['principal', 'b'], 'el nuevo entra, el muerto sale');
  h.cerrar();
});

test('con un solo sitio se queda ahí hasta parar', async () => {
  const h = armar([principal(true)]);
  h.cine.iniciar();
  await h.paso(3);
  assert.deepEqual(h.vuelos, ['principal', 'principal', 'principal', 'principal']);
  h.cine.parar();
  assert.equal(h.cine.activo(), false);
});

test('si volarA rechaza, el cine se detiene limpio', async () => {
  const h = armar([principal(true), {id: 'a', trabajando: false, orden: 1}], {
    esperar: ms => Promise.resolve(ms),
    volarA: id => { h.vuelos.push(id); return id === 'principal' ? Promise.resolve() : Promise.reject(new Error('sin camino')); },
  });
  h.cine.iniciar();
  await asentar();
  assert.deepEqual(h.vuelos, ['principal', 'a']);
  assert.equal(h.cine.activo(), false);
  assert.equal(h.cine.actual(), null);
  assert.equal(h.terminados.length, 1, 'alTerminar una sola vez');
});

test('alTerminar se llama una sola vez aunque parar() se repita, e iniciar dos veces no duplica', async () => {
  const h = armar([principal(true), {id: 'a', trabajando: true, orden: 1}]);
  h.cine.iniciar();
  h.cine.iniciar();
  await asentar();
  assert.equal(h.vuelos.length, 1, 'un solo bucle');
  assert.equal(h.esperas.length, 1);
  h.cine.parar();
  h.cine.parar();
  assert.equal(h.terminados.length, 1);
});
