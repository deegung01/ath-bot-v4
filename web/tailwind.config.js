/**
 * tailwind.config.js — Tailwind v3 LẤY TOÀN BỘ GIÁ TRỊ TỪ TOKEN CSS (`src/styles.css`).
 *
 * Luật (DESIGN_RULES §6 + `design-system/ath-bot/MASTER.md`):
 *  - KHÔNG có hex trong tệp này và KHÔNG có hex trong component: mọi màu là `var(--color-*)`
 *    (do đó đổi token là đổi cả trang, không phải sửa từng lớp utility);
 *  - **KHÔNG bo tròn · KHÔNG đổ bóng** là ràng buộc cứng của dự án ⇒ ghi thẳng vào theme
 *    (`borderRadius` = 0, `boxShadow` = none) để không ai lỡ tay dùng `rounded-lg`/`shadow-md`;
 *  - khoảng cách theo lưới 8px lấy từ token (`--space-*`), cỡ chữ nhỏ nhất 12px (luật §6: body ≥ 12px).
 */

/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  // Dashboard chỉ có MỘT chế độ: tối (trading bot không có light mode) — không dùng tiền tố `dark:`.
  darkMode: 'class',
  theme: {
    extend: {
      colors: {
        /* 1) PRIMITIVE — trỏ thẳng vào token thô */
        'green-600': 'var(--color-green-600)',
        'red-600': 'var(--color-red-600)',
        'red-400': 'var(--color-red-400)',
        'amber-500': 'var(--color-amber-500)',
        'amber-400': 'var(--color-amber-400)',
        'slate-950': 'var(--color-slate-950)',
        'slate-900': 'var(--color-slate-900)',
        'slate-800': 'var(--color-slate-800)',
        'slate-700': 'var(--color-slate-700)',
        'slate-400': 'var(--color-slate-400)',
        'slate-50': 'var(--color-slate-50)',
        /* 2) SEMANTIC — tên theo MỤC ĐÍCH, component chỉ được dùng nhóm này */
        bg: 'var(--color-bg)',
        card: 'var(--color-card)',
        panel: 'var(--color-panel-2)',
        border: 'var(--color-border)',
        edge: 'var(--panel-edge)',
        fg: 'var(--color-text)',
        muted: 'var(--color-muted)',
        'muted-fg': 'var(--color-muted-text)',
        buy: 'var(--color-buy)',
        sell: 'var(--color-sell)',
        wait: 'var(--color-wait)',
        accent: 'var(--color-accent)',
        danger: 'var(--color-destructive)',
        ring: 'var(--color-ring)'
      },
      fontFamily: {
        sans: 'var(--font-sans)',
        mono: 'var(--font-mono)'
      },
      /* Lưới 8px (density 9/10). Tên token dùng được trực tiếp: `p-md`, `gap-lg`, `mt-2xl`… */
      spacing: {
        xs: 'var(--space-xs)',
        sm: 'var(--space-sm)',
        md: 'var(--space-md)',
        lg: 'var(--space-lg)',
        xl: 'var(--space-xl)',
        '2xl': 'var(--space-2xl)',
        '3xl': 'var(--space-3xl)'
      },
      fontSize: {
        /* 13px = sàn chữ dễ hiểu cho toàn bộ dashboard */
        xs: ['13px', { lineHeight: '1.4' }],
        label: ['13px', { lineHeight: '1.4', letterSpacing: '0.04em' }],
        body: ['13px', { lineHeight: '1.45' }],
        head: ['15px', { lineHeight: '1.35' }],
        hero: ['28px', { lineHeight: '1.15' }]
      },
      /* BO GÓC theo MẪU MỚI (restyle 01/11/2026): thẻ 10px · nút/ô nhập 8px · pill 999px — GIÁ TRỊ lấy
         từ token `styles.css` (`--radius-*`) để đổi lại 1 dòng. Vẫn KHÔNG đổ bóng, KHÔNG gradient. */
      borderRadius: {
        none: '0px',
        sm: 'var(--radius-control)',
        DEFAULT: 'var(--radius-control)',
        md: 'var(--radius-control)',
        lg: 'var(--radius-card)',
        xl: 'var(--radius-card)',
        card: 'var(--radius-card)',
        control: 'var(--radius-control)',
        full: 'var(--radius-pill)'
      },
      boxShadow: {
        none: 'none',
        sm: 'none',
        DEFAULT: 'none',
        md: 'none',
        lg: 'none',
        xl: 'none',
        glass: 'none',
        'glow-buy': 'none',
        'glow-sell': 'none',
        'glow-wait': 'none',
        'glow-cyan': 'none'
      },
      backgroundImage: {
        none: 'none'
      },
      transitionDuration: {
        DEFAULT: '150ms',
        motion: 'var(--motion-ms)'
      },
      gridTemplateColumns: {
        /* LAYOUT 3 PANEL: PHẢI = 1fr : 2fr : 1fr (panel giữa = quyết định + biểu đồ) */
        shell: 'minmax(0, 1fr) minmax(0, 2fr) minmax(0, 1fr)'
      }
    }
  },
  // Không plugin ngoài: bundle đóng trong máy (0 CDN) và không thêm phụ thuộc lạ khi build.
  plugins: []
};
