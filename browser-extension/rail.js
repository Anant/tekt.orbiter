// The rail Orbiter Link and the desktop app both draw (#367): its tabs, its robot and its width.
//
// Plain data with no imports. It sits here, beside providers/marks.js, because a checkout loads
// browser-extension/ unbuilt and a page there cannot reach ../src. The desktop imports it through
// src/ui/rail.ts.

/** The desktop rail's width. In a browser the person drags the panel, so this is only the design size. */
export const RAIL_WIDTH = 400;

export const RAIL_TABS = [
  { id: 'voice', label: 'Voice' },
  { id: 'new', label: 'New chat' },
  { id: 'find', label: 'Find' },
  { id: 'projects', label: 'Projects' },
];

/** The flat robot, on a 24 by 24 grid. Even-odd fill cuts the eyes and the chest slot. */
export const ROBOT_GLYPH = 'M11 2h2v3h-2ZM5 5h14v7H5ZM8 7.5h2.5V10H8ZM13.5 7.5H16V10h-2.5ZM7 13h10v7H7ZM11 15h2v3h-2ZM3 14h3v7H3ZM18 14h3v7h-3Z';
