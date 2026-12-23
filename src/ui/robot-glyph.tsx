/** The app icon's robot, flat: one colour from `currentColor`, no renderer. The voice states tint it. */
export default function RobotGlyph({ size = 24 }: { size?: number }) {
  return <svg className="robot-mark" width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
    <path d="M4.2 9.2v5.6M19.8 9.2v5.6" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round"/>
    <rect x="6" y="3.4" width="12" height="17.2" rx="4.4" stroke="currentColor" strokeWidth="1.6"/>
    <path d="M8 9.3h8" stroke="currentColor" strokeWidth="3.8" strokeLinecap="round" opacity=".28"/>
    <circle cx="8.9" cy="9.3" r="1.05" fill="currentColor"/>
    <circle cx="12" cy="9.3" r="1.05" fill="currentColor"/>
    <circle cx="15.1" cy="9.3" r="1.05" fill="currentColor"/>
    <path d="M10.3 16.3h3.4" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round"/>
  </svg>;
}
