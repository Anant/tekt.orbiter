// Desktop and tests import this path. The implementation lives with Orbiter Link so an
// unpacked checkout can load the same helper without reaching outside the extension root.
export {
  canonicalKey,
  searchWithShelves,
  virtualShelves,
  chatsOfShelf,
  shelfByKey,
  groupProjectMatches,
  filingMember,
} from '../browser-extension/virtual-projects.js';
