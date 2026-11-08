import os

target_dir = r"c:\Users\Admin\Documents\local bot trade\bot_ban_moi"

for item in sorted(os.listdir(target_dir)):
    p = os.path.join(target_dir, item)
    if os.path.isdir(p):
        cnt = sum(len(f) for _, _, f in os.walk(p))
        print(f"DIR:  {item:20s} ({cnt} files)")
    else:
        print(f"FILE: {item:20s} ({os.path.getsize(p)} bytes)")
