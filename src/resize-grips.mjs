/** Where a decorations-less window can be grabbed. Directions are Tauri's ResizeDirection names. */
export const RESIZE_GRIPS = [
  { edge: 'n', direction: 'North', label: 'Resize from the top edge' },
  { edge: 's', direction: 'South', label: 'Resize from the bottom edge' },
  { edge: 'e', direction: 'East', label: 'Resize from the right edge' },
  { edge: 'w', direction: 'West', label: 'Resize from the left edge' },
  { edge: 'ne', direction: 'NorthEast', label: 'Resize from the top-right corner', corner: true },
  { edge: 'nw', direction: 'NorthWest', label: 'Resize from the top-left corner', corner: true },
  { edge: 'se', direction: 'SouthEast', label: 'Resize from the bottom-right corner', corner: true },
  { edge: 'sw', direction: 'SouthWest', label: 'Resize from the bottom-left corner', corner: true },
];

const DIRECTIONS = ['East', 'North', 'NorthEast', 'NorthWest', 'South', 'SouthEast', 'SouthWest', 'West'];

/** A direction Tauri will accept, or null. An unknown edge must not be sent. */
export function resizeDirection(direction) {
  return DIRECTIONS.includes(direction) ? direction : null;
}
