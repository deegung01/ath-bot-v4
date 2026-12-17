/**
 * Cấu hình Vite của dashboard ATH Bot (khung P9-0).
 *
 * Bất biến giữ từ P8-1: dashboard **chỉ nói chuyện với loopback**.
 *  - `server.host = '127.0.0.1'` (dev server không phơi ra mạng LAN).
 *  - proxy `/health` + `/api` về API Rust cùng máy (mặc định cổng 8787, đổi bằng ATH_API_PORT / ARGX_API_PORT).
 *  - `base: './'` để bundle chạy được khi được phục vụ từ gốc bất kỳ (P9-4: API phục vụ tệp tĩnh).
 * KHÔNG có plugin/CDN ngoài: bundle đóng hoàn toàn trong máy (§166 — biểu đồ sẽ nhúng sẵn ở P9-4).
 */
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

const API_PORT = Number(process.env.ATH_API_PORT ?? process.env.ARGX_API_PORT ?? 8787);
const API_TARGET = `http://127.0.0.1:${API_PORT}`;

export default defineConfig({
  plugins: [react()],
  base: './',
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: false,
    target: 'es2022'
  },
  server: {
    host: '127.0.0.1',
    port: 5173,
    strictPort: true,
    proxy: {
      '/health': { target: API_TARGET, changeOrigin: false },
      '/api': { target: API_TARGET, changeOrigin: false }
    }
  },
  preview: {
    host: '127.0.0.1',
    port: 4173,
    strictPort: true
  }
});
