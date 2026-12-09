// asteroides.js - tareas en cola como rocas de un cinturon exterior al dueno.
// Al tomarlas, la roca baja en espiral y se funde en el nucleo.
// Una sola malla instanciada: nada se crea ni se libera por cuadro.

const TAU = Math.PI * 2;

// Azar determinista por semilla (contador), sin Math.random en el cuadro.
function azar(s) { const x = Math.sin(s * 127.1 + 3.7) * 43758.5453; return x - Math.floor(x); }

export function crearAsteroides({THREE, padre, max = 40, reducir = () => false}) {
  const cap = Math.max(0, Math.floor(max) || 0);
  const geo = new THREE.IcosahedronGeometry(1, 0);
  const mat = new THREE.MeshStandardMaterial({color: 0xffffff, emissive: 0x3a3f46, flatShading: true, roughness: 1, metalness: 0});
  const mesh = new THREE.InstancedMesh(geo, mat, cap);
  mesh.count = 0;
  mesh.frustumCulled = false;
  mesh.instanceMatrix.setUsage(THREE.DynamicDrawUsage);
  if (padre) padre.add(mesh);

  const duenos = new Map();
  const ficha = new THREE.Object3D();
  let sem = 0, sucio = false, roto = false;

  function nuevo(id) {
    const d = {id, centro: new THREE.Vector3(), color: new THREE.Color(0x8a8f98), radio: 150, fase: sem * 0.9, vivas: 0, rocas: []};
    duenos.set(id, d);
    return d;
  }

  function roca() {
    const s = ++sem;
    return {estado: 1, k: 0, giro: s * 1.7, vel: 0.4 + azar(s + 1.3) * 0.8,
      tam: 5 + azar(s) * 4, radK: 0.88 + azar(s + 0.5) * 0.24, alt: (azar(s + 0.9) - 0.5) * 16,
      angM: 0, radM: 0};
  }

  // Marca una roca como tomada: fija su sitio del cinturon y arranca la espiral.
  function matar(d, r, Q) {
    const i = d.rocas.filter(x => x.estado !== 2).indexOf(r);
    r.angM = d.fase + (i < 0 ? 0 : i) * TAU / Math.max(1, d.vivas);
    r.radM = d.radio * r.radK;
    d.vivas--;
    if (Q) d.rocas.splice(d.rocas.indexOf(r), 1);
    else { r.estado = 2; r.k = 0; }
  }

  function fijar(id, op = {}) {
    if (roto) return;
    const d = duenos.get(id) || nuevo(id), Q = !!reducir();
    if (op.centro) d.centro.copy(op.centro);
    if (op.color !== undefined) d.color.set(op.color);
    if (op.radio !== undefined) d.radio = op.radio;
    const quiere = Math.max(0, Math.floor(op.n) || 0);
    while (d.vivas < quiere) {              // nacen en el cinturon
      const r = roca();
      if (Q) { r.k = 1; r.estado = 0; }
      d.rocas.push(r);
      d.vivas++;
    }
    while (d.vivas > quiere) {             // sobran: se van las mas viejas
      const r = d.rocas.find(x => x.estado !== 2);
      if (!r) break;
      matar(d, r, Q);
    }
    if (Q) pintar();
    else sucio = true;
  }

  function quitar(id) {
    if (roto) return;
    const d = duenos.get(id);
    if (!d) return;
    const Q = !!reducir();
    for (const r of d.rocas.slice()) if (r.estado !== 2) matar(d, r, Q);
    if (!d.rocas.length) duenos.delete(id);
    if (Q) pintar();
    else sucio = true;
  }

  function animar(dt) {
    for (const d of duenos.values()) {
      d.fase += dt * 0.08;                 // el cinturon gira despacio
      let fuera = false;
      for (const r of d.rocas) {
        r.giro += dt * r.vel;              // cada roca rota sobre si misma
        if (r.estado === 1) { r.k += dt / 0.6; if (r.k >= 1) { r.k = 1; r.estado = 0; } }
        else if (r.estado === 2) { r.k += dt / 1.2; if (r.k >= 1) fuera = true; }
      }
      if (fuera) {
        d.rocas = d.rocas.filter(r => !(r.estado === 2 && r.k >= 1));
        if (!d.rocas.length) duenos.delete(d.id);
      }
    }
  }

  function pintar() {
    let k = 0;
    for (const d of duenos.values()) {
      const total = d.vivas;
      let i = 0;
      for (const r of d.rocas) {
        if (k >= cap) break;
        let x, y, z, e;
        if (r.estado === 2) {
          const p = Math.min(1, Math.max(0, r.k)), a = r.angM + p * 0.9, rr = r.radM * (1 - p);
          x = d.centro.x + Math.cos(a) * rr;
          z = d.centro.z + Math.sin(a) * rr;
          y = d.centro.y + r.alt * (1 - p);
          e = r.tam * (1 - p);
        } else {
          const a = d.fase + i++ * TAU / Math.max(1, total), rr = d.radio * r.radK;
          x = d.centro.x + Math.cos(a) * rr;
          z = d.centro.z + Math.sin(a) * rr;
          y = d.centro.y + r.alt;
          e = r.tam * (r.estado === 1 ? Math.min(1, r.k) : 1);
        }
        ficha.position.set(x, y, z);
        ficha.rotation.set(r.giro * 0.7, r.giro, r.giro * 0.3);
        ficha.scale.setScalar(Math.max(0.0001, e));
        ficha.updateMatrix();
        mesh.setMatrixAt(k, ficha.matrix);
        mesh.setColorAt(k, d.color);
        k++;
      }
      if (k >= cap) break;
    }
    mesh.count = k;                        // el minimo necesario
    mesh.instanceMatrix.needsUpdate = true;
    if (mesh.instanceColor) mesh.instanceColor.needsUpdate = true;
    sucio = false;
  }

  function cuadro(t, dt) {
    if (roto) return;
    const Q = !!reducir();
    dt = Math.max(0, Math.min(0.1, +dt || 0));
    if (!Q && dt > 0) { animar(dt); pintar(); return; }
    if (sucio) pintar();                   // sin movimiento: solo si algo cambio
  }

  function destruir() {
    if (roto) return;
    roto = true;
    if (padre) padre.remove(mesh);
    duenos.clear();
    geo.dispose();
    mat.dispose();
    if (mesh.dispose) mesh.dispose();
    mesh.count = 0;
  }

  return {fijar, quitar, cuadro, visibles: () => mesh.count, destruir};
}
