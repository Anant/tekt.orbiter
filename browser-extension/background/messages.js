// One runtime.onMessage listener for the service worker. A lane calls onMessage(type, handler)
// from its register function. A second handler for the same type would never run, and nothing
// would say so, so that registration fails instead of being dropped.
import { api } from '../orbit.js';

const handlers = new Map();
let listening = false;

export function onMessage(type, handler) {
  if (typeof type !== 'string' || !type) throw Error('A background message type was not named.');
  if (typeof handler !== 'function') throw Error(`Background message "${type}" has no handler.`);
  if (handlers.has(type)) throw Error(`Background message "${type}" is already registered.`);
  handlers.set(type, handler);
}

export function registerMessages() {
  if (listening) throw Error('The background message listener is already registered.');
  if (typeof api?.runtime?.onMessage?.addListener !== 'function') {
    throw Error('background.js has no runtime.onMessage, so no lane can answer the popup.');
  }
  listening = true;
  api.runtime.onMessage.addListener((message, sender, respond) => {
    const type = message?.type;
    const handler = typeof type === 'string' ? handlers.get(type) : undefined;
    if (!handler) return false;
    return handler(message, sender, respond) === true;
  });
}
