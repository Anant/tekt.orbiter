// Chrome loads this file as the module service worker. Firefox loads the same file from
// background.scripts. Both follow the static imports below, so the modules are not listed in
// the manifest: background.scripts stays [background.js], which is what the store package checks.
//
// A new lane is a module under background/ and one register call. The lane signs its message
// types up with onMessage() inside that call. Register the listener last, in this same turn,
// so a message cannot arrive for a lane that has not signed up.
import { registerAutoImport } from './background/auto-import.js';
import { registerBrowser } from './background/browser.js';
import { registerCatchUp } from './background/catch-up.js';
import { registerHandoff } from './background/handoff.js';
import { registerHome } from './background/home.js';
import { registerImport } from './background/import.js';
import { registerMessages } from './background/messages.js';
import { registerPrime } from './background/prime.js';
import { registerSliver } from './background/sliver.js';
import { registerSurface } from './background/surface.js';
import { registerVoice } from './background/voice.js';

registerBrowser();
registerImport();
registerCatchUp();
registerAutoImport();
registerPrime();
registerHandoff();
registerHome();
registerVoice();
void registerSurface();
registerSliver();
registerMessages();
