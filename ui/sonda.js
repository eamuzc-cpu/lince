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
  // Voyager: la parábola es un torno (perfil curvo), abierta hacia +Z.
  const perfil = Array.from({length: 9}, (_, i) => { const r = i / 8 * 3.6; return new THREE.Vector2(r, r * r * .09); });
  const vPlato = compartir(new THREE.LatheGeometry(perfil, 20).rotateX(Math.PI / 2).translate(0, 0, .9));
  const vCuerpo = compartir(new THREE.CylinderGeometry(1.5, 1.5, 1.4, 6).rotateX(Math.PI / 2));
  const vMastil = compartir(new THREE.CylinderGeometry(.08, .08, 2.2, 4).rotateX(Math.PI / 2).translate(0, 0, 1.8));
  const vBrazo = compartir(new THREE.CylinderGeometry(.07, .07, 6, 4));
  const vRtg = compartir(new THREE.CylinderGeometry(.45, .45, 1.2, 8));
  const vBaliza = compartir(new THREE.SphereGeometry(.45, 8, 6));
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
    /** Sonda tipo Voyager (paquete de información de un sistema hijo al director): cuerpo hexagonal, antena parabólica
        que apunta a +Z (hacia el director), brazo del magnetómetro, brazo de los RTG y una baliza de `color`. ≈ 14 de ancho. */
    voyager(color) {
      const metal = new THREE.MeshStandardMaterial({color: 0xd9dcd6, metalness: .45, roughness: .45, transparent: true, side: THREE.DoubleSide});
      const oro = new THREE.MeshStandardMaterial({color: 0xc9a24a, metalness: .6, roughness: .4, transparent: true});
      const raiz = new THREE.Mesh(vCuerpo, oro);
      const plato = new THREE.Mesh(vPlato, metal), mastil = new THREE.Mesh(vMastil, metal);
      const mag = new THREE.Mesh(vBrazo, metal), rtgBrazo = new THREE.Mesh(vBrazo, metal);
      mag.rotation.z = Math.PI / 2; mag.position.x = 7; mag.scale.y = 1.4;
      rtgBrazo.rotation.z = Math.PI / 2; rtgBrazo.position.x = -4;
      const rtg = [0, 1, 2].map(i => { const r = new THREE.Mesh(vRtg, metal); r.rotation.z = Math.PI / 2; r.position.x = -5 - i * 1.6; return r; });
      const baliza = new THREE.Mesh(vBaliza, new THREE.MeshBasicMaterial({color, transparent: true, blending: THREE.AdditiveBlending, depthWrite: false}));
      baliza.position.set(0, 0, -1.6);
      raiz.add(plato, mastil, mag, rtgBrazo, ...rtg, baliza);
      raiz.userData.sonda = true; raiz.userData.baliza = baliza;
      return raiz;
    },
  };
}
