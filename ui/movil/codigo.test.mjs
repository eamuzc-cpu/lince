import test from 'node:test';
import assert from 'node:assert/strict';
import {lenguajeDe, pedido, porNombre, rama, sangrado} from './codigo.js';

const A = ['README.md', 'src/api/caja.js', 'src/api/cajero.test.js', 'src/Boleta.js', 'src/zeta/caja/otro.js'];

test('rama da solo lo que hay directamente en la carpeta', () => {
  assert.deepEqual(rama(A, ''), {carpetas: ['src'], archivos: ['README.md']});
  assert.deepEqual(rama(A, 'src'), {carpetas: ['api', 'zeta'], archivos: ['src/Boleta.js']});
  assert.deepEqual(rama(A, 'sr'), {carpetas: [], archivos: []}, 'no confunde prefijos de nombre');
});
test('por nombre: primero el que empieza así, y al final el que solo calza en la ruta', () => {
  assert.deepEqual(porNombre(A, 'CAJ'), ['src/api/caja.js', 'src/api/cajero.test.js', 'src/zeta/caja/otro.js']);
  assert.deepEqual(porNombre(A, 'caj test'), ['src/api/cajero.test.js']);
  assert.deepEqual(porNombre(A, '  '), []);
});
test('sangrado copia el del archivo', () => {
  assert.equal(sangrado('a\n\tb'), '\t'); assert.equal(sangrado('a\n    b'), '    '); assert.equal(sangrado('a\n  b'), '  '); assert.equal(sangrado('a'), '  ');
});
test('lenguaje por extensión', () => { assert.equal(lenguajeDe('a/b.TSX'), 'tsx'); assert.equal(lenguajeDe('Makefile'), ''); assert.equal(lenguajeDe('.gitignore'), ''); });
test('el pedido a la IA dice dónde y no se rompe con código que trae ```', () => {
  const p = pedido('arregla', {ruta: 'a.md', desde: 2, hasta: 4, trozo: '```js\nx\n```', lenguaje: 'md'});
  assert.match(p, /^arregla\n\nArchivo `a\.md`, las líneas 2–4\.\n\n````md\n/);
  assert.equal(pedido('x', {ruta: 'a', desde: 0, hasta: 0, trozo: '', lenguaje: ''}), 'x\n\nArchivo `a`, todo el archivo.');
});