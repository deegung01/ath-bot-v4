import os
import glob
import fnmatch

ROOT = r"C:\Users\Admin\Documents\local bot trade"

PRESERVE_EXACT = {
    r"argx\data\argx.db",
    r"argx\data\kanban.db",
    r"argx\data\paper-summary.json",
    r"argx\.env",
    r"argx\.env.example",
    r"dist-release\.env",
    r"dist-release\.env.example",
    r"dist-release-clean\.env",
    r"dist-release-clean\.env.example",
    r"argx\config\allowlist.arbitrum.json",
    r"dist-release\config\allowlist.arbitrum.json",
    r"dist-release-clean\config\allowlist.arbitrum.json",
    r"SWEEP_GRID_1D.json",
    r"SWEEP_GRID_1H.json",
    r"kanban_list.json",
    r"Cargo.toml",
    r"Cargo.lock",
    r"engine\Cargo.toml",
    r"api\Cargo.toml",
    r"06_ma_van_hanh\workspace.Cargo.toml",
    r"06_ma_van_hanh\Cargo.lock",
    r"06_ma_van_hanh\engine\Cargo.toml",
    r"06_ma_van_hanh\api\Cargo.toml",
    r"argx\package.json",
    r"argx\package-lock.json",
    r"dashboard\package.json",
    r"dashboard\package-lock.json",
    r"dashboard\tsconfig.json",
    r"dashboard\vite.config.ts",
    r"dashboard\tailwind.config.js",
    r"shell\go.mod",
    r"06_ma_van_hanh\shell\go.mod",
    r"shell\bin\argx-shell.exe",
    r"shell\bin\argx-drive.exe",
    r"verify_from_csv.py",
    r"run_momentum_sweep.sh",
    r"ATH-Bot-Release.zip",
    r"ATH-Bot-Agent-Pack.zip",
    r"agent-pack-upgraded.zip",
    r"dist-release.zip",
    r"dist-release-clean.zip",
    r"ARG-X-v5.1-R3_Local-Design-Plan.pdf",
    r"ARG-X_v5_1-R3_Local-Edition.md",
    r"README_ARG-X_Local.md",
    r"RUNBOOK_CHAY_THAT.md",
    r"README_AGENT.md",
    r"R3_HUONG-DAN-REVIEW.md",
    r"MANIFEST.sha256",
    r"dist-release.manifest.txt",
    r"uniswap_swap_arbitrum.png",
    r"01_bao_cao\_bt_1d_run.log",
    r"01_bao_cao\_bt_1h_run.log",
    r"build\build_pdf.py",
    r"build\render_pdf.js",
    r"build\make_charts.py",
}

PRESERVE_PREFIXES = (
    r"engine\src",
    r"engine\tests",
    r"api\src",
    r"shell\cmd",
    r"shell\internal",
    r"shell\scripts",
    r"argx\src",
    r"argx\scripts",
    r"argx\tests",
    r"argx\dist",
    r"argx\node_modules",
    r"argx\vendor",
    r"argx\.git",
    r"dashboard\src",
    r"dashboard\public",
    r"dashboard\node_modules",
    r"dashboard\dist",
    r"06_ma_van_hanh",
    r"03_ma_de_soi",
    r"04_du_lieu",
    r"02_so_lieu",
    r"01_bao_cao",
    r"05_spec",
    r"07_dashboard",
    r"design-system",
    r"build\p9\fixtures",
    r"build\final",
    r"_backup_old_bot_20261106_202616",
    r".agents",
    r"target",
)

def is_whitelisted(rel_path):
    rel_norm = os.path.normpath(rel_path)
    if rel_norm in PRESERVE_EXACT:
        return True, f"Exact match in PRESERVE_EXACT: {rel_norm}"
    for prefix in PRESERVE_PREFIXES:
        if rel_norm == prefix or rel_norm.startswith(prefix + os.sep):
            return True, f"Prefix match in PRESERVE_PREFIXES: {prefix}"
    base = os.path.basename(rel_norm)
    if base.startswith(".env.bak."):
        return True, f"Env backup match: {base}"
    if base.startswith("PROMPT_") and base.endswith(".md"):
        return True, f"Prompt markdown match: {base}"
    return False, "Not whitelisted"

def scan_candidate_targets():
    candidates = {} # category -> list of (abs_path, rel_path, is_dir, file_count, total_bytes)

    # Cat 1: Python caches under build/
    cat1_files = []
    cat1_dirs = []
    build_dir = os.path.join(ROOT, "build")
    for r, dirs, files in os.walk(build_dir):
        if os.path.basename(r) == "__pycache__":
            cat1_dirs.append(r)
        for f in files:
            if f.endswith(".pyc"):
                cat1_files.append(os.path.join(r, f))
    # We will delete the __pycache__ directories
    candidates["1. Python Bytecode Caches (__pycache__ dirs & .pyc)"] = {
        "dirs": sorted(list(set(cat1_dirs))),
        "files": sorted(cat1_files)
    }

    # Cat 2: build/probe/node_modules/
    probe_nm = os.path.join(build_dir, "probe", "node_modules")
    candidates["2. Abandoned Dependencies (build/probe/node_modules)"] = {
        "dirs": [probe_nm] if os.path.exists(probe_nm) else [],
        "files": []
    }

    # Cat 3: build/p9/_backup_* (all 27 directories)
    p9_dir = os.path.join(build_dir, "p9")
    p9_backups = []
    if os.path.exists(p9_dir):
        for d in os.listdir(p9_dir):
            if d.startswith("_backup_") and os.path.isdir(os.path.join(p9_dir, d)):
                p9_backups.append(os.path.join(p9_dir, d))
    candidates["3. Legacy Agent Backups in build/p9 (27 _backup_* dirs)"] = {
        "dirs": sorted(p9_backups),
        "files": []
    }

    # Cat 4: Duplicate unzipped packs in build/p9/: agent-pack, argon_pack_v2, argon_round2, agent-pack.zip
    cat4_dirs = []
    cat4_files = []
    for item in ["agent-pack", "argon_pack_v2", "argon_round2"]:
        p = os.path.join(p9_dir, item)
        if os.path.exists(p) and os.path.isdir(p):
            cat4_dirs.append(p)
    p_zip = os.path.join(p9_dir, "agent-pack.zip")
    if os.path.exists(p_zip):
        cat4_files.append(p_zip)
    candidates["4. Duplicate Agent Packs in build/p9"] = {
        "dirs": sorted(cat4_dirs),
        "files": sorted(cat4_files)
    }

    # Cat 5: Dead phase folders: build/p4/..p8/, build/p6_temp/
    cat5_dirs = []
    for item in ["p4", "p5", "p6", "p6_temp", "p7", "p8"]:
        p = os.path.join(build_dir, item)
        if os.path.exists(p) and os.path.isdir(p):
            cat5_dirs.append(p)
    candidates["5. Dead Phase Folders (build/p4..p8, p6_temp)"] = {
        "dirs": sorted(cat5_dirs),
        "files": []
    }

    # Cat 6: Dead review folders: build/review_p4/..review_p9/
    cat6_dirs = []
    for d in os.listdir(build_dir):
        if d.startswith("review_p") and os.path.isdir(os.path.join(build_dir, d)):
            cat6_dirs.append(os.path.join(build_dir, d))
    candidates["6. Dead Review Folders (build/review_p*)"] = {
        "dirs": sorted(cat6_dirs),
        "files": []
    }

    # Cat 7: Temporary local python libraries: build/pylibs/
    pylibs = os.path.join(build_dir, "pylibs")
    candidates["7. Temporary Local Python Libraries (build/pylibs)"] = {
        "dirs": [pylibs] if os.path.exists(pylibs) else [],
        "files": []
    }

    # Cat 8: Legacy agent supervisor & worker notes/logs in build/p9/
    # (EYE_*.md, _EYE_*.log, notes_*.md, BRIEF_*.md, rust.txt, ts.txt, diff.txt)
    cat8_files = []
    if os.path.exists(p9_dir):
        for f in os.listdir(p9_dir):
            fp = os.path.join(p9_dir, f)
            if os.path.isfile(fp):
                if (f.startswith("EYE_") and f.endswith(".md")) or \
                   (f.startswith("_EYE_") and f.endswith(".log")) or \
                   (f.startswith("notes_") and f.endswith(".md")) or \
                   (f.startswith("BRIEF_") and f.endswith(".md")) or \
                   f in ("rust.txt", "ts.txt", "diff.txt"):
                    cat8_files.append(fp)
    candidates["8. Legacy Agent Supervisor & Worker Notes/Logs in build/p9"] = {
        "dirs": [],
        "files": sorted(cat8_files)
    }

    # Cat 9: Root scratch dump: off
    off_p = os.path.join(ROOT, "off")
    candidates["9. Root Scratch Output (off)"] = {
        "dirs": [],
        "files": [off_p] if os.path.exists(off_p) else []
    }

    # Cat 10: Stale root backup zips: dist-release*.zip.bak.20261101_165422 (3 files)
    cat10_files = []
    for f in os.listdir(ROOT):
        if f.startswith("dist-release") and ".bak.20261101_165422" in f:
            cat10_files.append(os.path.join(ROOT, f))
    candidates["10. Stale Root Backup Zips (dist-release*.bak.20261101_165422)"] = {
        "dirs": [],
        "files": sorted(cat10_files)
    }

    # Cat 11: Obsolete shell clutter: shell/g8b.*, shell/bin/run2.*, shell/bin/shell.*, shell/bin/argx-shell8b.exe, shell/bin/logs/*
    shell_dir = os.path.join(ROOT, "shell")
    cat11_files = []
    if os.path.exists(shell_dir):
        for f in os.listdir(shell_dir):
            if f.startswith("g8b."):
                cat11_files.append(os.path.join(shell_dir, f))
    shell_bin = os.path.join(shell_dir, "bin")
    if os.path.exists(shell_bin):
        for f in os.listdir(shell_bin):
            fp = os.path.join(shell_bin, f)
            if os.path.isfile(fp):
                if f.startswith("run2.") or f in ("shell.err", "shell.out", "argx-shell8b.exe"):
                    cat11_files.append(fp)
    shell_logs = os.path.join(shell_bin, "logs")
    if os.path.exists(shell_logs):
        for f in os.listdir(shell_logs):
            cat11_files.append(os.path.join(shell_logs, f))
    candidates["11. Obsolete Shell Clutter & Bin Logs"] = {
        "dirs": [],
        "files": sorted(cat11_files)
    }

    # Cat 12: Stale build logs: argx/build_gate.log, argx/build_tsc.log, dist-release/logs/*.log
    cat12_files = []
    for f in [os.path.join(ROOT, "argx", "build_gate.log"), os.path.join(ROOT, "argx", "build_tsc.log")]:
        if os.path.exists(f):
            cat12_files.append(f)
    dr_logs = os.path.join(ROOT, "dist-release", "logs")
    if os.path.exists(dr_logs):
        for f in os.listdir(dr_logs):
            if f.endswith(".log"):
                cat12_files.append(os.path.join(dr_logs, f))
    candidates["12. Stale Build & Dist-Release Logs"] = {
        "dirs": [],
        "files": sorted(cat12_files)
    }

    # Cat 13: Operational runtime logs: argx/data/logs/dashboard.log, paper.log (to truncate/empty)
    cat13_files = []
    for f in ["dashboard.log", "paper.log"]:
        fp = os.path.join(ROOT, "argx", "data", "logs", f)
        if os.path.exists(fp):
            cat13_files.append(fp)
    candidates["13. Runtime Logs to Truncate (preserve directory and argx.db)"] = {
        "dirs": [],
        "files": sorted(cat13_files),
        "action": "truncate"
    }

    return candidates

def measure_target(target_path, is_dir):
    if not os.path.exists(target_path):
        return 0, 0
    if not is_dir:
        return 1, os.path.getsize(target_path)
    fc = 0
    tb = 0
    for r, _, files in os.walk(target_path):
        for f in files:
            fp = os.path.join(r, f)
            fc += 1
            try:
                tb += os.path.getsize(fp)
            except OSError:
                pass
    return fc, tb

def run_audit():
    candidates = scan_candidate_targets()
    print("=" * 80)
    print("WORKSPACE CLEANUP AUDIT & SAFETY VERIFICATION")
    print("=" * 80)
    grand_files = 0
    grand_bytes = 0
    whitelist_violations = []

    for cat_name, items in candidates.items():
        cat_files = 0
        cat_bytes = 0
        dirs = items.get("dirs", [])
        files = items.get("files", [])
        action = items.get("action", "delete")

        print(f"\n### {cat_name} (Action: {action})")

        for d in dirs:
            rel = os.path.relpath(d, ROOT)
            is_wl, reason = is_whitelisted(rel)
            fc, tb = measure_target(d, is_dir=True)
            if is_wl:
                whitelist_violations.append((rel, reason))
                print(f"  [VIOLATION - WHITELISTED DIR] {rel}: {fc} files, {tb:,} bytes -> {reason}")
            else:
                cat_files += fc
                cat_bytes += tb
                print(f"  [DIR]  {rel:50} -> {fc:6} files, {tb:12,} bytes")

        for f in files:
            rel = os.path.relpath(f, ROOT)
            is_wl, reason = is_whitelisted(rel)
            fc, tb = measure_target(f, is_dir=False)
            if is_wl:
                whitelist_violations.append((rel, reason))
                print(f"  [VIOLATION - WHITELISTED FILE] {rel}: {fc} files, {tb:,} bytes -> {reason}")
            else:
                cat_files += fc
                cat_bytes += tb
                print(f"  [FILE] {rel:50} -> {fc:6} files, {tb:12,} bytes")

        print(f"  -> Subtotal: {cat_files:,} files, {cat_bytes:,} bytes ({cat_bytes / (1024*1024):.2f} MB)")
        grand_files += cat_files
        grand_bytes += cat_bytes

    print("\n" + "=" * 80)
    print("AUDIT SUMMARY:")
    print(f"Total Candidate Files: {grand_files:,}")
    print(f"Total Candidate Space: {grand_bytes:,} bytes ({grand_bytes / (1024*1024):.2f} MB)")
    print(f"Whitelist Violations: {len(whitelist_violations)}")
    if whitelist_violations:
        print("CRITICAL ERROR: Found whitelist violations! Aborting.")
        for v, r in whitelist_violations:
            print(f"  VIOLATION: {v} ({r})")
    else:
        print("ALL CANDIDATE TARGETS 100% CLEAR OF MASTER PRESERVE WHITELIST! SAFE TO PROCEED.")
    print("=" * 80)

if __name__ == "__main__":
    run_audit()
