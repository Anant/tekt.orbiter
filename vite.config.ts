import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
// sliver.html is the collapsed rail's own window: a page a few pixels wide that loads none of the app.
export default defineConfig({ plugins: [react()], server: { port: 1420, strictPort: true }, clearScreen: false, build: { rollupOptions: { input: ['index.html', 'sliver.html'] } } });
