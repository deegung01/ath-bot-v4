import hashlib
import os
import sys

if hasattr(sys.stdout, 'reconfigure'):
    sys.stdout.reconfigure(encoding='utf-8')

root = 'bot_ban_moi'
manifest = os.path.join(root, 'MANIFEST.sha256')
count = 0
for line in open(manifest, encoding='utf-8'):
    if line.startswith('#') or not line.strip():
        continue
    sha, sz, nl, p = line.strip().split('\t')
    full_p = os.path.join(root, p)
    with open(full_p, 'rb') as f:
        real_sha = hashlib.sha256(f.read()).hexdigest()
    assert sha == real_sha, f'Lệch hash: {p}'
    count += 1
print(f'✅ 100% tệp ({count} tệp) khớp chính xác mã băm MANIFEST.sha256!')
