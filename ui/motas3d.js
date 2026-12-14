/* Piezas sueltas de la escena que comparten el escritorio y el teléfono: las texturas de brillo y la nube de motas
   (estelas de las órdenes y chispas del fin de tarea). */

export function glowTextura(THREE) {
  const c = document.createElement('canvas'); c.width = c.height = 128;
  const g = c.getContext('2d'), gr = g.createRadialGradient(64, 64, 0, 64, 64, 64);
  gr.addColorStop(0, 'rgba(255,255,255,1)'); gr.addColorStop(.25, 'rgba(255,255,255,.45)'); gr.addColorStop(1, 'rgba(255,255,255,0)');
  g.fillStyle = gr; g.fillRect(0, 0, 128, 128);
  return new THREE.CanvasTexture(c);
}

export function aroTextura(THREE) {
  const c = document.createElement('canvas'); c.width = c.height = 128;
  const g = c.getContext('2d'); g.strokeStyle = '#fff'; g.lineWidth = 5; g.beginPath(); g.arc(64, 64, 58, 0, 6.2832); g.stroke();
  return new THREE.CanvasTexture(c);
}

/** Una sola nube de puntos en anillo fijo: nada se crea ni se libera por cuadro. Cada mota se apaga bajando su color hacia
 *  negro (mezcla aditiva). `M.t` es el reloj de la escena. */
export function crearMotas(THREE, escena, M) {
  const NP = 512, pos = new Float32Array(NP * 3), col = new Float32Array(NP * 3), base = new Float32Array(NP * 3), vel = new Float32Array(NP * 3);
  const t0 = new Float32Array(NP).fill(-9), vida = new Float32Array(NP).fill(1);
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.BufferAttribute(pos, 3).setUsage(THREE.DynamicDrawUsage));
  geo.setAttribute('color', new THREE.BufferAttribute(col, 3).setUsage(THREE.DynamicDrawUsage));
  // Suma luz sin tocar el alfa del lienzo (que es transparente): con AdditiveBlending la mota que se apaga quedaba como punto negro.
  const nube = new THREE.Points(geo, new THREE.PointsMaterial({size: 3.4, sizeAttenuation: false, vertexColors: true, transparent: true, depthWrite: false,
    blending: THREE.CustomBlending, blendEquation: THREE.AddEquation, blendSrc: THREE.OneFactor, blendDst: THREE.OneFactor,
    blendSrcAlpha: THREE.ZeroFactor, blendDstAlpha: THREE.OneFactor}));
  nube.frustumCulled = false; escena.add(nube);
  let sig = 0, vivas = 0;
  return {
    mota(x, y, z, vx, vy, vz, c, dura) {
      const i = sig, j = i * 3; sig = (i + 1) % NP;
      pos[j] = x; pos[j + 1] = y; pos[j + 2] = z; vel[j] = vx; vel[j + 1] = vy; vel[j + 2] = vz;
      base[j] = c.r; base[j + 1] = c.g; base[j + 2] = c.b; t0[i] = M.t; vida[i] = dura;
    },
    cuadro(t, dt) {
      const antes = vivas; vivas = 0;
      for (let i = 0; i < NP; i++) {
        const k = (t - t0[i]) / vida[i], j = i * 3;
        if (k >= 1) { if (col[j] || col[j + 1] || col[j + 2]) col[j] = col[j + 1] = col[j + 2] = 0; continue; }
        vivas++;
        const f = (1 - k) * (1 - k), fr = 1 - Math.min(1, 2.2 * dt); // frena un poco: las chispas se abren y se quedan
        vel[j] *= fr; vel[j + 1] *= fr; vel[j + 2] *= fr;
        pos[j] += vel[j] * dt; pos[j + 1] += vel[j + 1] * dt; pos[j + 2] += vel[j + 2] * dt;
        col[j] = base[j] * f; col[j + 1] = base[j + 1] * f; col[j + 2] = base[j + 2] * f;
      }
      if (vivas || antes) { geo.attributes.position.needsUpdate = true; geo.attributes.color.needsUpdate = true; }
    },
    limpiar() { t0.fill(-9); col.fill(0); geo.attributes.color.needsUpdate = true; },
  };
}
