// Pruebas de asteroides: cinturon de tareas en cola sobre una sola malla instanciada.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from './vendor/three.module.js';
import {crearAsteroides} from './asteroides.js';

const contenedor = () => ({
  hijos: [],
  add(o) { this.hijos.push(o); },
  remove(o) { const i = this.hijos.indexOf(o); if (i >= 0) this.hijos.splice(i, 1); },
});
const centro = (x = 0, y = 0, z = 0) => new THREE.Vector3(x, y, z);
const pasos = (a, seg, dt = 1 / 60) => { for (let t = 0; t < seg; t += dt) a.cuadro(t, dt); };
const escala = m => new THREE.Vector3().setFromMatrixScale(m).x;

test('un solo InstancedMesh con capacidad max, dentro del padre', () => {
  const p = contenedor();
  const a = crearAsteroides({THREE, padre: p, max: 7});
  assert.equal(p.hijos.length, 1, 'una sola malla');
  const m = p.hijos[0];
  assert.ok(m.isInstancedMesh);
  assert.equal(m.instanceMatrix.count, 7, 'capacidad max');
  assert.equal(a.visibles(), 0);
  assert.equal(m.count, 0);
});

test('n sube (nacen) y baja (espiral hasta fundirse)', () => {
  const p = contenedor();
  const a = crearAsteroides({THREE, padre: p, max: 10});
  a.fijar('ag1', {centro: centro(3, 1, 0), n: 3});
  a.cuadro(0, 1 / 60);
  assert.equal(a.visibles(), 3, 'tres rocas en el cinturon');

  a.fijar('ag1', {centro: centro(3, 1, 0), n: 5});
  a.cuadro(0.1, 1 / 60);
  assert.equal(a.visibles(), 5, 'nacen dos rocas nuevas');

  a.fijar('ag1', {centro: centro(3, 1, 0), n: 2});
  a.cuadro(0.2, 1 / 60);
  assert.equal(a.visibles(), 5, 'las sobrantes aun vuelan hacia el nucleo');

  pasos(a, 1.3);
  assert.equal(a.visibles(), 2, 'al terminar la espiral quedan dos');
  assert.equal(p.hijos[0].count, 2, 'mesh.count cuadra con visibles()');
});

test('las rocas nacen creciendo y llegan a su tamano en 0,6 s', () => {
  const p = contenedor();
  const a = crearAsteroides({THREE, padre: p, max: 4});
  a.fijar('x', {centro: centro(), n: 2});
  a.cuadro(0, 1 / 60);
  const m = new THREE.Matrix4();
  p.hijos[0].getMatrixAt(0, m);
  const e0 = escala(m);
  pasos(a, 0.7);
  p.hijos[0].getMatrixAt(0, m);
  const e1 = escala(m);
  assert.ok(e0 < 0.2, 'arranca casi en cero');
  assert.ok(e1 >= 4.9 && e1 <= 9.1, 'tamano final entre 5 y 9');
});

test('el tope max recorta lo dibujado aunque el pedido sea mayor', () => {
  const p = contenedor();
  const a = crearAsteroides({THREE, padre: p, max: 4});
  a.fijar('a', {centro: centro(), n: 6});
  a.cuadro(0, 1 / 60);
  assert.equal(a.visibles(), 4);
  assert.equal(p.hijos[0].count, 4);

  const enB = () => {
    const m = new THREE.Matrix4();
    let k = 0;
    for (let i = 0; i < p.hijos[0].count; i++) { p.hijos[0].getMatrixAt(i, m); if (m.elements[12] > 200) k++; }
    return k;
  };
  a.fijar('b', {centro: centro(400, 0, 0), n: 4});
  a.cuadro(0.1, 1 / 60);
  assert.equal(a.visibles(), 4, 'sigue sin lugar');
  assert.equal(enB(), 0, 'de b no cabe ninguna');

  a.fijar('a', {centro: centro(), n: 1});
  pasos(a, 1.3);
  assert.equal(a.visibles(), 4);
  assert.equal(enB(), 3, 'al liberarse lugar entran las que esperaban en b');
});

test('quitar borra todas las rocas del dueno, con espiral', () => {
  const p = contenedor();
  const a = crearAsteroides({THREE, padre: p, max: 8});
  a.fijar('a', {centro: centro(), n: 4});
  a.fijar('b', {centro: centro(80, 0, 0), n: 2});
  a.cuadro(0, 1 / 60);
  assert.equal(a.visibles(), 6);

  a.quitar('a');
  pasos(a, 0.3);
  assert.equal(a.visibles(), 6, 'aun se dibujan mientras caen');
  pasos(a, 1.1);
  assert.equal(a.visibles(), 2, 'solo queda el otro dueno');

  a.quitar('b');
  pasos(a, 1.5);
  assert.equal(a.visibles(), 0);
});

test('con reducir() los cambios son de golpe y el cinturon no gira', () => {
  const p = contenedor();
  const a = crearAsteroides({THREE, padre: p, max: 6, reducir: () => true});
  a.fijar('a', {centro: centro(), n: 3});
  assert.equal(a.visibles(), 3, 'aparecen enteras sin esperar');

  const m0 = new THREE.Matrix4(), m1 = new THREE.Matrix4();
  p.hijos[0].getMatrixAt(0, m0);
  pasos(a, 0.5);
  p.hijos[0].getMatrixAt(0, m1);
  assert.deepEqual([...m1.elements], [...m0.elements], 'sin giro ni deriva');

  a.fijar('a', {centro: centro(), n: 1});
  assert.equal(a.visibles(), 1, 'las sobrantes desaparecen al instante');

  a.quitar('a');
  assert.equal(a.visibles(), 0);
  assert.equal(p.hijos[0].count, 0);
});

test('destruir suelta la malla del padre', () => {
  const p = contenedor();
  const a = crearAsteroides({THREE, padre: p, max: 3});
  a.fijar('a', {centro: centro(), n: 2});
  const m = p.hijos[0];
  assert.ok(m.geometry && m.material);
  a.destruir();
  assert.equal(p.hijos.length, 0, 'mesh fuera del padre');
  assert.equal(a.visibles(), 0);
});
