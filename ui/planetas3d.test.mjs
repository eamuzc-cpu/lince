// Pieles de planeta: un agente sin diseño propio recibe el planeta genérico y nunca rompe la escena.
import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from './vendor/three.module.js';
import {crearPieles} from './planetas3d.js';

const camera = new THREE.PerspectiveCamera();
const P = crearPieles(THREE, {camera, CSS2DObject: THREE.Object3D, glow: new THREE.Texture()});

test('los agentes del equipo tienen piel propia; uno desconocido, no', () => {
  for (const id of ['logica', 'explorador', 'mecanico', 'critico-rapido', 'codigo-rapido', 'vision-ui']) assert.ok(P.propia(id), id);
  assert.equal(P.propia('agente-de-otro-equipo'), false);
  assert.equal(P.propia('generico'), false);
});

test('un id desconocido recibe un planeta genérico que se anima sin errores', () => {
  const orbita = new THREE.Group(), pl = P.piel({id: 'agente-de-otro-equipo', color: '#e05ad0'}, {radio: 7.5, orbita});
  assert.ok(pl.grupo.children.length > 0);
  assert.doesNotThrow(() => pl.anima(1, .016, 1, new THREE.Vector3()));
  pl.soltar();
});

test('una piel que falla al armarse cae al genérico (aquí sin canvas: no hay document en node)', () => {
  const pl = P.piel({id: 'logica', color: '#2E7DF6'}, {radio: 7.5, orbita: new THREE.Group()});
  assert.ok(pl.grupo.children.length > 0);
  assert.doesNotThrow(() => pl.anima(1, .016, 0, new THREE.Vector3()));
});
