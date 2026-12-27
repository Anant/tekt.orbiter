import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { ROBOT_GLYPH } from '../browser-extension/rail.js';

type Look = { side: 'left' | 'right'; tracked: boolean };

const TRAVEL = 4;
const handle = document.getElementById('sliver')!;
handle.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${ROBOT_GLYPH}"/></svg>`;

let tracked = true;
const wear = (look: Look) => {
  tracked = look.tracked;
  document.documentElement.dataset.side = look.side;
};
// This window has no room for a message, so what goes wrong here is said in the console.
const tell = (command: string, args?: Record<string, unknown>) => invoke(command, args).catch(error => console.error(`${command}: ${error}`));
void listen<Look>('sliver-look', ({ payload }) => wear(payload));
void invoke<Look>('sliver_look').then(wear);

handle.addEventListener('pointerenter', () => { void tell('sliver_hover', { on: true }); });
handle.addEventListener('pointerleave', () => { void tell('sliver_hover', { on: false }); });
handle.addEventListener('contextmenu', event => {
  event.preventDefault();
  void tell('sliver_menu');
});
// Not `pointerdown`. The menu keeps the right button's release to itself, and until the browser hears of one
// it takes the next press for a second button on the same pointer.
handle.addEventListener('mousedown', event => {
  if (event.button !== 0) return;
  event.preventDefault();
  if (tracked) void tell('sliver_press');
  else follow(event);
});

/** Wayland tells only the window under the pointer where the pointer is. Some compositors measure that
 *  from where the window was when it was pressed and some from where it is now, so the handle keeps still
 *  until the button is let go, and only then do both agree on how far that was. */
function follow(press: MouseEvent) {
  let by = 0;
  let dragged = false;
  const move = (event: MouseEvent) => {
    by = event.clientY - press.clientY;
    dragged ||= Math.abs(by) >= TRAVEL;
  };
  const done = async () => {
    removeEventListener('mousemove', move);
    if (dragged) await tell('sliver_nudge', { by });
    void tell(dragged ? 'sliver_drop' : 'sliver_open');
  };
  addEventListener('mousemove', move);
  addEventListener('mouseup', () => { void done(); }, { once: true });
}
