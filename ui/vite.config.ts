import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// Tauri loads the built panel from ../ui/dist (see src-tauri/tauri.conf.json),
// so the base must be relative and the output stays in ui/dist.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  base: './',
  // MAXTOKENS_DEMO=1 builds the panel with demo data (src/data/demo.ts);
  // unset, the mock is not part of the bundle.
  envPrefix: 'MAXTOKENS_',
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'es2022',
  },
  clearScreen: false,
  server: {
    port: 5173,
    strictPort: true,
  },
})
