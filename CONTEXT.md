
## Lessons Learned (2026-12-17)
- **Never grade UI from code**: Always open the live app in a real browser and inspect first-run UX, empty states, contrast, and layout wrapping before claiming done.
- **Keep GitHub repo clean**: Never commit `.agents/`, `.gemini/`, `GEMINI.md`, `AGENTS.md`, scratch `.md` files, compiled `.exe`/`.zip` binaries, or duplicate `dist/` folders into git; distribute binaries exclusively via GitHub Releases.
- **Zero-Token Local UX**: Desktop Launcher passes `DASHBOARD_AUTH_TOKEN` via URL fragment (`#token=...`), and Dashboard immediately reads it into memory and strips it from the address bar via `history.replaceState`.
