import { cpSync, readdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { defineConfig } from 'vite';

const root = resolve('browser-extension');
const outDir = resolve('build-extension');
const workerFiles = [
  'manifest.json', 'icons', 'background.js', 'background',
  'providers', 'providers.js', 'orbit.js', 'prime.js', 'sliver.js', 'search-home.js',
];
// Bundle popup.html, search.html and any future extension pages with shared UI assets.
const pages = readdirSync(root).filter(name => name.endsWith('.html'));

export default defineConfig({
  root,
  base: './',
  publicDir: false,
  define: { 'import.meta.env.HAS_SEARCH_PAGE': pages.includes('search.html') },
  build: {
    outDir,
    emptyOutDir: true,
    assetsInlineLimit: 0,
    modulePreload: false,
    rollupOptions: { input: pages.map(page => resolve(root, page)) },
  },
  plugins: [{
    name: 'orbiter-link',
    // Keep the raw popup usable without resolving paths outside the extension.
    transformIndexHtml: {
      order: 'pre',
      handler(html) {
        return html.replace('</head>', `
          <link rel="stylesheet" href="../src/ui/tokens.css">
          <link rel="stylesheet" href="../src/ui/fonts.css">
        </head>`);
      },
    },
    buildStart() {
      for (const name of workerFiles) this.addWatchFile(resolve(root, name));
      this.addWatchFile(resolve(root, 'theme.css'));
    },
    writeBundle({ dir }) {
      if (!dir) throw Error('Missing extension output directory');
      // The worker and its import graph must remain standalone ES modules.
      for (const name of workerFiles) {
        cpSync(resolve(root, name), resolve(dir, name), { recursive: true });
      }
      // Pages link theme.css by that name; keep the raw file beside the hashed Vite copy.
      cpSync(resolve(root, 'theme.css'), resolve(dir, 'theme.css'));
      for (const font of ['dm-sans', 'manrope']) {
        cpSync(resolve('node_modules/@fontsource-variable', font, 'LICENSE'), resolve(dir, 'fonts', font + '-LICENSE.txt'));
      }
    },
  }],
});
