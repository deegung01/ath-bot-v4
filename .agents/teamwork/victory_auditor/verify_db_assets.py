import sqlite3, os, json

db_path = 'argx/data/argx.db'
print(f'=== CHECKING {db_path} ===')
assert os.path.exists(db_path), 'DB does not exist!'
size = os.path.getsize(db_path)
print(f'Size: {size} bytes')

conn = sqlite3.connect(db_path)
cursor = conn.cursor()

integrity = cursor.execute('PRAGMA integrity_check;').fetchall()
print(f'PRAGMA integrity_check: {integrity}')
assert integrity == [('ok',)], f'Integrity check failed: {integrity}'

fk = cursor.execute('PRAGMA foreign_key_check;').fetchall()
print(f'PRAGMA foreign_key_check: {fk}')
assert fk == [], f'Foreign key check failed: {fk}'

tables = cursor.execute("SELECT name FROM sqlite_master WHERE type='table';").fetchall()
table_names = [t[0] for t in tables]
print(f'Tables ({len(table_names)}): {table_names}')

counts = {}
for t in table_names:
    c = cursor.execute(f'SELECT count(*) FROM "{t}";').fetchone()[0]
    counts[t] = c
print(f'Table row counts: {counts}')

conn.close()

# Check kanban.db
k_path = 'argx/data/kanban.db'
print(f'\n=== CHECKING {k_path} ===')
assert os.path.exists(k_path), 'kanban.db does not exist!'
k_size = os.path.getsize(k_path)
print(f'Size: {k_size} bytes')
k_conn = sqlite3.connect(k_path)
k_integrity = k_conn.cursor().execute('PRAGMA integrity_check;').fetchall()
print(f'PRAGMA integrity_check: {k_integrity}')
k_conn.close()

# Check paper-summary.json
p_path = 'argx/data/paper-summary.json'
print(f'\n=== CHECKING {p_path} ===')
assert os.path.exists(p_path), 'paper-summary.json does not exist!'
p_size = os.path.getsize(p_path)
print(f'Size: {p_size} bytes')
with open(p_path, 'r', encoding='utf-8') as f:
    p_data = json.load(f)
print(f'Keys in paper-summary.json: {list(p_data.keys())}')
print('\n[DATABASE AND DATA ASSETS: PASS]')
