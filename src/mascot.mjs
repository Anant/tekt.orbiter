/** Procedural stand-in for the desktop mascot. Proportions follow the concept
 *  sheet: a warm barrel body, a domed head with a short camera visor, a
 *  vertical chest lamp, and two ringed wheels. Parts are tagged in userData
 *  so a later genome can find them without the app reaching in. */

export function buildMascot(THREE) {
  const metal = new THREE.MeshStandardMaterial({ color: 0xc6baab, metalness: 0.8, roughness: 0.36 });
  const metalLite = new THREE.MeshStandardMaterial({ color: 0xe4dcd0, metalness: 0.74, roughness: 0.28 });
  const seam = new THREE.MeshStandardMaterial({ color: 0x2c343c, metalness: 0.46, roughness: 0.52 });
  const visor = new THREE.MeshPhysicalMaterial({ color: 0x0e141a, metalness: 0.62, roughness: 0.14, clearcoat: 0.85, clearcoatRoughness: 0.22 });
  const rubber = new THREE.MeshStandardMaterial({ color: 0x14181c, metalness: 0.04, roughness: 0.94 });
  const hub = new THREE.MeshStandardMaterial({ color: 0xb7c0c6, metalness: 0.82, roughness: 0.3 });
  const glass = new THREE.MeshPhysicalMaterial({ color: 0x173244, metalness: 0.18, roughness: 0.06, clearcoat: 1, clearcoatRoughness: 0.06 });
  // Unlit, so the signature cyan stays cyan under tone mapping instead of blowing out to white.
  const cyan = new THREE.MeshBasicMaterial({ color: 0x3ee0d0 });
  const lamp = new THREE.MeshStandardMaterial({ color: 0xd9fff6, emissive: 0x2ee6cf, emissiveIntensity: 1.2 });
  const joint = new THREE.MeshStandardMaterial({ color: 0x1b232a, metalness: 0.5, roughness: 0.46 });
  const materials = [metal, metalLite, seam, visor, rubber, hub, glass, cyan, lamp, joint];

  const robot = new THREE.Group();
  const head = new THREE.Group();
  head.position.y = 1.46;
  robot.add(head);

  function mesh(geometry, material, x, y, z, parent, part) {
    const object = new THREE.Mesh(geometry, material);
    object.position.set(x, y, z);
    if (part) object.userData.part = part;
    parent.add(object);
    return object;
  }

  const profile = [
    [0.18, 0.50],
    [0.42, 0.54],
    [0.48, 0.66],
    [0.49, 1.02],
    [0.46, 1.16],
    [0.34, 1.28],
    [0.24, 1.36],
  ].map(([radius, y]) => new THREE.Vector2(radius, y));
  mesh(new THREE.LatheGeometry(profile, 48), metal, 0, 0, 0, robot, 'body');

  const belt = mesh(new THREE.TorusGeometry(0.50, 0.011, 8, 48), seam, 0, 0.78, 0, robot, 'seam');
  belt.rotation.x = Math.PI / 2;

  mesh(new THREE.CapsuleGeometry(0.055, 0.26, 4, 10), seam, 0, 0.96, 0.50, robot, 'chest');
  mesh(new THREE.CapsuleGeometry(0.022, 0.22, 4, 10), lamp, 0, 0.98, 0.54, robot, 'chest-lamp');

  const dot = new THREE.SphereGeometry(0.011, 8, 6);
  for (let row = 0; row < 2; row++) {
    for (let col = 0; col < 7; col++) {
      mesh(dot, seam, (col - 3) * 0.04, 0.64 + row * 0.03, 0.50, robot, 'grille');
    }
  }

  function wheel(side) {
    const x = side * 0.66;
    const y = 0.46;
    const tire = mesh(new THREE.CylinderGeometry(0.46, 0.46, 0.2, 36), rubber, x, y, 0, robot, 'wheel');
    tire.rotation.z = Math.PI / 2;
    const groove = mesh(new THREE.TorusGeometry(0.34, 0.01, 6, 28), seam, x, y, 0, robot);
    groove.rotation.y = Math.PI / 2;
    const cap = mesh(new THREE.CylinderGeometry(0.22, 0.22, 0.212, 28), hub, x, y, 0, robot, 'hub');
    cap.rotation.z = Math.PI / 2;
    const nut = mesh(new THREE.CylinderGeometry(0.07, 0.07, 0.228, 12), seam, x, y, 0, robot);
    nut.rotation.z = Math.PI / 2;
    const ring = mesh(new THREE.TorusGeometry(0.28, 0.015, 8, 36), cyan, x + side * 0.112, y, 0, robot, 'wheel-ring');
    ring.rotation.y = Math.PI / 2;
  }
  wheel(-1);
  wheel(1);

  mesh(new THREE.CylinderGeometry(0.26, 0.32, 0.1, 28), seam, 0, -0.16, 0, head, 'neck');
  mesh(new THREE.CylinderGeometry(0.46, 0.46, 0.22, 40), visor, 0, 0, 0, head, 'visor');
  mesh(new THREE.SphereGeometry(0.47, 36, 16, 0, Math.PI * 2, 0, Math.PI * 0.46), metalLite, 0, 0.04, 0, head, 'dome');
  mesh(new THREE.CylinderGeometry(0.49, 0.47, 0.035, 36), metal, 0, 0.1, 0, head, 'brow');
  mesh(new THREE.CylinderGeometry(0.44, 0.36, 0.07, 32), metal, 0, -0.14, 0, head, 'chin');
  mesh(new THREE.CylinderGeometry(0.2, 0.2, 0.016, 20), seam, 0, 0.32, 0, head, 'cap-seam');
  mesh(new THREE.CylinderGeometry(0.12, 0.12, 0.022, 16), metalLite, 0, 0.338, 0, head, 'cap');

  function lens(angle, radius) {
    const group = new THREE.Group();
    const orbit = 0.46;
    group.position.set(Math.sin(angle) * orbit, 0, Math.cos(angle) * orbit);
    group.rotation.y = angle;
    head.add(group);
    const bezel = mesh(new THREE.CylinderGeometry(radius, radius, 0.04, 20), metalLite, 0, 0, 0.02, group, 'bezel');
    bezel.rotation.x = Math.PI / 2;
    const optic = mesh(new THREE.CylinderGeometry(radius * 0.7, radius * 0.7, 0.028, 20), glass, 0, 0, 0.046, group, 'lens');
    optic.rotation.x = Math.PI / 2;
    if (radius > 0.1) {
      const iris = mesh(new THREE.TorusGeometry(radius * 0.38, 0.007, 6, 18), cyan, 0, 0, 0.062, group, 'iris');
      iris.rotation.x = Math.PI / 2;
    }
    mesh(new THREE.SphereGeometry(Math.max(0.012, radius * 0.14), 8, 6), cyan, radius * 0.26, radius * 0.2, 0.064, group, 'catchlight');
  }
  lens(0, 0.15);
  lens(0.62, 0.092);
  lens(-0.62, 0.092);
  lens(1.22, 0.07);
  lens(-1.22, 0.07);

  function arm(side) {
    const s = side;
    const shoulder = new THREE.Group();
    // Positive X rotation swings a downward limb toward -Z (behind). Negative pitches it forward.
    shoulder.position.set(s * 0.50, 1.16, 0.08);
    shoulder.rotation.z = s * 0.85;
    shoulder.rotation.x = -0.72;
    robot.add(shoulder);
    mesh(new THREE.SphereGeometry(0.078, 16, 12), joint, 0, 0, 0, shoulder, 'shoulder');
    mesh(new THREE.CapsuleGeometry(0.055, 0.18, 4, 10), metal, 0, -0.17, 0, shoulder, 'upper-arm');
    const elbow = new THREE.Group();
    elbow.position.set(0, -0.30, 0);
    elbow.rotation.x = 0.85;
    shoulder.add(elbow);
    mesh(new THREE.SphereGeometry(0.05, 14, 10), joint, 0, 0, 0, elbow, 'elbow');
    mesh(new THREE.CapsuleGeometry(0.042, 0.14, 3, 10), metal, 0, -0.14, 0, elbow, 'forearm');
    const wrist = new THREE.Group();
    wrist.position.set(0, -0.24, 0);
    elbow.add(wrist);
    const ring = mesh(new THREE.TorusGeometry(0.046, 0.008, 6, 16), cyan, 0, 0, 0, wrist, 'wrist-ring');
    ring.rotation.x = Math.PI / 2;
    mesh(new THREE.SphereGeometry(0.046, 12, 10), metalLite, 0, -0.02, 0.012, wrist, 'hand');
    for (const finger of [-1, 1]) {
      const digit = mesh(new THREE.CapsuleGeometry(0.012, 0.045, 2, 6), seam, finger * 0.016, -0.06, 0.02, wrist, 'finger');
      digit.rotation.x = -0.4;
      digit.rotation.z = -finger * 0.2;
    }
  }
  arm(-1);
  arm(1);

  const lampLight = new THREE.PointLight(0x7dfff0, 0.25, 1.5, 2);
  lampLight.position.set(0, 0.98, 0.82);
  robot.add(lampLight);

  return { robot, head, lamp, lampLight, cyan, materials };
}
