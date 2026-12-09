/* La sonda (v27): una mini-nave de geometría simplificada con el aire de la Nave B, para las órdenes del director a cada agente
   y para el enlace entre un sistema hijo y el principal. Las geometrías son compartidas (una sola vez); lo suyo por sonda es el
   material (color y desvanecimiento). Son piezas sueltas: NO llevan grupos `part_*` (esos son de la Nave B y los cuenta el E2E). */

/** Largo ≈ 12 unidades, apuntando a +Z. La raíz es una malla (cuerpo) para que `material.opacity` funcione como en las esferas. */
export function crearSondas(THREE) {
  const compartir = g => { g.dispose = () => {}; return g; }; // quien suelta la sonda no libera lo que usan las demás
  const cuerpo = compartir(new THREE.CylinderGeometry(.9, 1.1, 6, 8).rotateX(Math.PI / 2));
  const nariz = compartir(new THREE.ConeGeometry(.9, 3, 8).rotateX(Math.PI / 2).translate(0, 0, 4.5));
  const aleta = compartir(new THREE.BoxGeometry(4.4, .25, 1.8).translate(0, 0, -2.4));
  const motor = compartir(new THREE.SphereGeometry(1, 8, 6).scale(.9, .9, 1.8).translate(0, 0, -3.6));
  return {
    nueva(color) {
      const raiz = new THREE.Mesh(cuerpo, new THREE.MeshStandardMaterial({color: 0xcfd6d9, metalness: .3, roughness: .5, transparent: true}));
      const luz = c => new THREE.MeshBasicMaterial({color: c, transparent: true, blending: THREE.AdditiveBlending, depthWrite: false});
      const n = new THREE.Mesh(nariz, new THREE.MeshBasicMaterial({color})), m = new THREE.Mesh(motor, luz(color));
      const a1 = new THREE.Mesh(aleta, raiz.material), a2 = new THREE.Mesh(aleta, raiz.material);
      a2.rotation.z = Math.PI / 2;
      raiz.add(n, m, a1, a2);
      raiz.userData.sonda = true;
      return raiz;
    },
  };
}
