/** A client counts as paired when it has an origin or a label. An empty row does not. */
export function isPaired(clients) {
  return (Array.isArray(clients) ? clients : []).some(client => client && (client.origin || client.label));
}

/**
 * The Pair bubble. Hidden until we know — a badge that flashes before the service answers is a
 * false alarm — and hidden once a browser is paired. The label is the whole control.
 */
export function pairBadgeVisible({ known, clients }) {
  if (!known) return false;
  return !isPaired(clients);
}

export const PAIR_BADGE_LABEL = 'Pair';
/** Settings section the bubble opens. */
export const PAIR_BADGE_SECTION = 'pairing';

/** Clicking Pair expands the companion onto Settings, focused on Pairing. */
export function pairBadgeTarget() {
  return { view: 'settings', expanded: true, section: PAIR_BADGE_SECTION };
}
