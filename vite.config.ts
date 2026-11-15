import { defineConfig } from 'vite';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig({
  plugins: [tailwindcss()],
  define: { __BUILD__: JSON.stringify(process.env.NIGHTLY_SHA ? `nightly ${process.env.NIGHTLY_SHA}` : '') },
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
});
