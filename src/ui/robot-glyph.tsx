import { ROBOT_GLYPH } from './rail';

/** The rail's flat robot: one colour from `currentColor`, no renderer. The voice states tint it. */
export default function RobotGlyph({ size = 22 }: { size?: number }) {
  return <svg className="robot-mark rail-robot" width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
    <path fill="currentColor" fillRule="evenodd" d={ROBOT_GLYPH}/>
  </svg>;
}
