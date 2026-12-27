/** The button mounts this early procedural mascot. The can it replaced and the
 *  later cast meshes live under src/robots and are not drawn. */
import { useEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { RoomEnvironment } from 'three/addons/environments/RoomEnvironment.js';
import { advanceGlance, REST_YAW, robotPose, voiceLamp, voiceTint } from './glance.mjs';
import { buildMascot } from './mascot.mjs';

type Voice = { phase: string; color?: string | null };

/** `voice` is the shared push-to-talk state and `level` its smoothed 0..1 meter, read per frame
 *  so 30 Hz readings never re-render this component (#276). */
export default function Robot({ active = false, voice, level }: { active?: boolean; voice?: Voice; level?: { current: number } }) {
  const host = useRef<HTMLDivElement>(null);
  const activeRef = useRef(active);
  const voiceRef = useRef(voice);
  const levelRef = useRef(level);
  const [failed, setFailed] = useState(false);
  activeRef.current = active;
  voiceRef.current = voice;
  levelRef.current = level;
  useEffect(() => {
    const container = host.current!;
    let renderer: THREE.WebGLRenderer;
    try { renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true }); }
    catch { setFailed(true); return; }
    let cleanup = () => { renderer.dispose(); container.replaceChildren(); };
    try {
      renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
      renderer.setClearColor(0x000000, 0);
      renderer.outputColorSpace = THREE.SRGBColorSpace;
      renderer.toneMapping = THREE.ACESFilmicToneMapping;
      renderer.toneMappingExposure = 1.05;
      container.appendChild(renderer.domElement);
      // Bare metalness with no environment map renders near black, which is how
      // the old can read as a flat grey lump. The room is generated, not a texture file.
      const pmrem = new THREE.PMREMGenerator(renderer);
      const room = new RoomEnvironment();
      const env = pmrem.fromScene(room, 0.04);
      room.dispose();
      pmrem.dispose();
      const scene = new THREE.Scene();
      scene.environment = env.texture;
      scene.environmentIntensity = 0.62;
      const camera = new THREE.PerspectiveCamera(33, 1, 0.1, 100);
      scene.add(new THREE.HemisphereLight(0xfff3e4, 0x1a242c, 1.5));
      const key = new THREE.DirectionalLight(0xfff8f0, 3.1); key.position.set(-3.2, 5.4, 4.2); scene.add(key);
      const fill = new THREE.DirectionalLight(0xd5e4f2, 1.05); fill.position.set(4.2, 1.8, 2.6); scene.add(fill);
      const rim = new THREE.DirectionalLight(0x8ef3e4, 1.7); rim.position.set(2.2, 2.4, -3.4); scene.add(rim);
      const { robot, head, lamp, lampLight, cyan, materials } = buildMascot(THREE);
      let tint = '';
      scene.add(robot);
      const frameCamera = () => {
        robot.updateMatrixWorld(true);
        const box = new THREE.Box3().setFromObject(robot);
        const sphere = box.getBoundingSphere(new THREE.Sphere(new THREE.Vector3(), 1));
        const center = sphere.center;
        const half = Math.tan((camera.fov * Math.PI) / 360);
        const dist = (sphere.radius / half) / Math.min(1, camera.aspect) * 1.22;
        // Shallow three-quarter. A steeper angle hides the far arm inside the body at the tiny stage.
        const dir = new THREE.Vector3(2.2, 1.35, 6.2).normalize();
        camera.position.copy(center).addScaledVector(dir, dist);
        camera.lookAt(center);
        camera.updateProjectionMatrix();
      };
      const resize = () => {
        const { width, height } = container.getBoundingClientRect();
        if (width < 2 || height < 2) return;
        renderer.setSize(width, height);
        camera.aspect = width / height;
        camera.updateProjectionMatrix();
        const yaw = robot.rotation.y;
        robot.rotation.y = REST_YAW;
        frameCamera();
        robot.rotation.y = yaw;
      };
      const observer = new ResizeObserver(resize); observer.observe(container); resize();
      let frame = 0; const clock = new THREE.Clock();
      const media = matchMedia('(prefers-reduced-motion: reduce)');
      let visible = true; const visibility = () => { visible = !document.hidden; }; document.addEventListener('visibilitychange', visibility);
      let headPhase = 0, last = 0;
      const animate = () => {
        frame = requestAnimationFrame(animate);
        const now = clock.getElapsedTime();
        const dt = now - last; last = now;
        if (!visible) return;
        const reduced = media.matches;
        if (!reduced) headPhase = advanceGlance(headPhase, dt, activeRef.current ? 1.6 : 0.9);
        const pose = robotPose(headPhase, now, reduced);
        robot.rotation.y = pose.body;
        head.rotation.y = pose.head;
        const voice = voiceRef.current;
        const live = voice && { phase: voice.phase, color: voice.color, level: levelRef.current?.current ?? 0 };
        const glow = voiceLamp(activeRef.current, live, now, reduced);
        lamp.emissiveIntensity = glow.emissive;
        lampLight.intensity = glow.light;
        const next = voiceTint(live);
        if (next !== tint) { tint = next; cyan.color.set(next); }
        renderer.render(scene, camera);
      };
      animate();
      cleanup = () => {
        cancelAnimationFrame(frame);
        observer.disconnect();
        document.removeEventListener('visibilitychange', visibility);
        const geometries = new Set<THREE.BufferGeometry>();
        scene.traverse(object => { if (object instanceof THREE.Mesh) geometries.add(object.geometry); });
        geometries.forEach(geometry => geometry.dispose());
        materials.forEach(material => material.dispose());
        env.dispose();
        renderer.dispose();
        container.replaceChildren();
      };
    } catch (error) {
      console.error('Robot preview failed to start', error);
      cleanup();
      setFailed(true);
      return;
    }
    return () => cleanup();
  }, []);
  return <div ref={host} className="robot-render" aria-label="3D miniature robot with a panoramic camera ring">{failed && <span className="robot-fallback">◉<small>Robot preview unavailable</small></span>}</div>;
}
