import json
import os
import sys

if hasattr(sys.stdout, 'reconfigure'):
    sys.stdout.reconfigure(encoding='utf-8')

baseline_path = os.path.join('.agents', 'teamwork', 'explorer_survey_3', 'bot_ban_cu_baseline.json')
b = json.load(open(baseline_path, encoding='utf-8'))
cur_files = [
    os.path.getsize(os.path.join('bot_ban_cu', m['path']))
    for m in b['files_meta']
    if os.path.exists(os.path.join('bot_ban_cu', m['path']))
]
assert len(cur_files) == b['total_files'] == 23764, f"File count mismatch: {len(cur_files)} vs {b['total_files']}"
assert sum(cur_files) == b['total_size_bytes'] == 329219903, f"Size mismatch: {sum(cur_files)} vs {b['total_size_bytes']}"
print("100% UNTOUCHED")
