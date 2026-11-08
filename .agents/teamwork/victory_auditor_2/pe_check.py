import struct
import os

def inspect_pe(path):
    print(f"=== Inspecting PE: {path} ===")
    if not os.path.exists(path):
        print("File does not exist!")
        return
    size = os.path.getsize(path)
    print(f"File size: {size:,} bytes")
    with open(path, 'rb') as f:
        data = f.read(1024)
        if data[:2] != b'MZ':
            print("Not MZ header!")
            return
        e_lfanew = struct.unpack('<I', data[0x3c:0x40])[0]
        f.seek(e_lfanew)
        pe_sig = f.read(4)
        if pe_sig != b'PE\x00\x00':
            print("Not PE signature!")
            return
        coff_header = f.read(20)
        machine, num_sections, timedatestamp, ptr_sym, num_sym, opt_hdr_sz, characteristics = struct.unpack('<HHIIIHH', coff_header)
        magic = struct.unpack('<H', f.read(2))[0]
        is_pe32_plus = (magic == 0x20b)
        print(f"Machine: {hex(machine)} (AMD64=0x8664: {machine == 0x8664})")
        print(f"Sections count: {num_sections}")
        print(f"PE32+ (64-bit): {is_pe32_plus}")
        
        # Subsystem offset:
        # Standard fields: 28 bytes (magic=2, major=1, minor=1, code_sz=4, init_data=4, uninit_data=4, entry_pt=4, code_base=4, data_base=4 if PE32)
        # Windows specific: image_base=8 (PE32+) or 4 (PE32), sec_align=4, file_align=4, os_maj=2, os_min=2, user_maj=2, user_min=2, sub_maj=2, sub_min=2, win32_val=4, img_sz=4, hdr_sz=4, chksum=4, subsystem=2
        subsystem_offset = (e_lfanew + 4 + 20 + 24 + 44) if is_pe32_plus else (e_lfanew + 4 + 20 + 28 + 40)
        f.seek(subsystem_offset)
        subsystem = struct.unpack('<H', f.read(2))[0]
        subsystem_str = {1: 'NATIVE', 2: 'WINDOWS_GUI', 3: 'WINDOWS_CUI (Console)', 7: 'POSIX_CUI'}.get(subsystem, str(subsystem))
        print(f"Subsystem: {subsystem} ({subsystem_str})")
        
        # Section headers
        f.seek(e_lfanew + 4 + 20 + opt_hdr_sz)
        section_names = []
        for i in range(num_sections):
            sec = f.read(40)
            sec_name = sec[:8].rstrip(b'\x00').decode('latin1')
            section_names.append(sec_name)
        print(f"Sections: {section_names}")
        print(f"Has .rsrc section: {'.rsrc' in section_names}")

inspect_pe(r'C:\Users\Admin\Documents\local bot trade\release\ATH-Bot\ATH-Bot.exe')
print()
inspect_pe(r'C:\Users\Admin\Documents\local bot trade\release\ATH-Bot\ath_bot.exe')
