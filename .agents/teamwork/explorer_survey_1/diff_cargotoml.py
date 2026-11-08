import zipfile, difflib, os, sys

sys.stdout.reconfigure(encoding='utf-8')

zip_path = r"C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip"
target_dir = r"c:\Users\Admin\Documents\local bot trade\bot_ban_moi"

with zipfile.ZipFile(zip_path, "r") as z:
    zip_cargotoml = z.read("Cargo.toml").decode("utf-8")

with open(os.path.join(target_dir, "Cargo.toml"), "r", encoding="utf-8") as f:
    disk_cargotoml = f.read()

diff = list(difflib.unified_diff(
    zip_cargotoml.splitlines(),
    disk_cargotoml.splitlines(),
    fromfile="zip/Cargo.toml",
    tofile="disk/Cargo.toml"
))
print("Diff lines in Cargo.toml:")
for line in diff:
    print(line)
