/** Third-party attribution shown on Settings → About.
 *  The full notices live in NOTICE and THIRD_PARTY_LICENSES/. This list is
 *  the short form the panel can show without opening those files. */

export const ORBITER_LICENSE = 'Business Source License 1.1';

export const ABOUT_LINES = [
  'Orbiter is source-available under the Business Source License 1.1. It is not an open-source license.',
  'Copyright (c) 2026 Anant Corporation.',
  'Third-party components keep their own licenses. NOTICE and THIRD_PARTY_LICENSES in the repository carry the texts.',
];

export const THIRD_PARTY_CREDITS = [
  { name: 'React and React DOM', license: 'MIT', detail: 'Meta Platforms, Inc. and affiliates' },
  { name: 'three.js', license: 'MIT', detail: 'three.js authors' },
  { name: 'Lucide', license: 'ISC', detail: 'Lucide Contributors; Feather portions Cole Bemis' },
  { name: 'Tauri', license: 'Apache-2.0 OR MIT', detail: 'Tauri Apps Contributors' },
  { name: 'SQLite', license: 'Public domain', detail: 'Bundled through rusqlite' },
  { name: 'WebKitGTK, WebView2, WKWebView', license: 'Platform webview', detail: 'Linux uses WebKitGTK under LGPL-2.1-or-later' },
  { name: 'Freefall MIT primitives', license: 'MIT', detail: 'freefall-gate, freefall-lines and freefall-pycompat from walidboulanouar/freefall at 67d3757; Windows screen capture (Phase 1B assist) is adapted from the same commit' },
];

export const MODEL_WEIGHTS_NOTE = 'No speech-to-text or local model weights are bundled in this build. When weights are added, About and NOTICE will name their licenses.';

export const BUILD_FRESH_NOTE = 'Audio and speech-to-text are built in this repository. No third-party application code is copied for that layer.';
