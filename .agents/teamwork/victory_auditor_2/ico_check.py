import struct
import os

ico_path = r'C:\Users\Admin\Documents\local bot trade\release\ATH-Bot\ath_bot.ico'
print(f"=== Inspecting ICO: {ico_path} ===")
with open(ico_path, 'rb') as f:
    reserved, ico_type, count = struct.unpack('<HHH', f.read(6))
    print(f"Type: {ico_type} (1=ICO), Entry count: {count}")
    for i in range(count):
        width, height, colors, reserved, planes, bpp, size, offset = struct.unpack('<BBBBHHII', f.read(16))
        w = 256 if width == 0 else width
        h = 256 if height == 0 else height
        print(f"  Entry {i+1}: {w}x{h}, bpp={bpp}, size={size} bytes, offset={offset}")

print("\n=== Verifying Icon Resource in ATH-Bot.exe ===")
exe_path = r'C:\Users\Admin\Documents\local bot trade\release\ATH-Bot\ATH-Bot.exe'
with open(exe_path, 'rb') as f:
    content = f.read()
    # Check if RT_ICON / RT_GROUP_ICON or icon signature exists
    # The syso object was compiled with ath_bot.ico
    # Let's check for VersionInfo strings
    for string_tag in [b"ATH Bot", b"1.0.0.0", b"ATH Bot Commercial", b"OriginalFilename"]:
        pos = content.find(string_tag)
        print(f"  Found '{string_tag.decode('latin1', errors='replace')}': {pos != -1} at pos={pos}")
