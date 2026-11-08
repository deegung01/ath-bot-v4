import os
import sys
import time
import subprocess
import ctypes
from ctypes import wintypes

# Win32 API constants
JobObjectExtendedLimitInformation = 9
JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE = 0x00002000
PROCESS_SET_QUOTA = 0x0100
PROCESS_TERMINATE = 0x0001

class JOBOBJECT_BASIC_LIMIT_INFORMATION(ctypes.Structure):
    _fields_ = [
        ("PerProcessUserTimeLimit", wintypes.LARGE_INTEGER),
        ("PerJobUserTimeLimit", wintypes.LARGE_INTEGER),
        ("LimitFlags", wintypes.DWORD),
        ("MinimumWorkingSetSize", ctypes.c_size_t),
        ("MaximumWorkingSetSize", ctypes.c_size_t),
        ("ActiveProcessLimit", wintypes.DWORD),
        ("Affinity", ctypes.c_size_t),
        ("PriorityClass", wintypes.DWORD),
        ("SchedulingClass", wintypes.DWORD),
    ]

class IO_COUNTERS(ctypes.Structure):
    _fields_ = [
        ("ReadOperationCount", wintypes.ULARGE_INTEGER),
        ("WriteOperationCount", wintypes.ULARGE_INTEGER),
        ("OtherOperationCount", wintypes.ULARGE_INTEGER),
        ("ReadTransferCount", wintypes.ULARGE_INTEGER),
        ("WriteTransferCount", wintypes.ULARGE_INTEGER),
        ("OtherTransferCount", wintypes.ULARGE_INTEGER),
    ]

class JOBOBJECT_EXTENDED_LIMIT_INFORMATION(ctypes.Structure):
    _fields_ = [
        ("BasicLimitInformation", JOBOBJECT_BASIC_LIMIT_INFORMATION),
        ("IoInfo", IO_COUNTERS),
        ("ProcessMemoryLimit", ctypes.c_size_t),
        ("JobMemoryLimit", ctypes.c_size_t),
        ("PeakProcessMemoryUsed", ctypes.c_size_t),
        ("PeakJobMemoryUsed", ctypes.c_size_t),
    ]

def is_pid_running(pid):
    kernel32 = ctypes.windll.kernel32
    PROCESS_QUERY_LIMITED_INFORMATION = 0x1000
    STILL_ACTIVE = 259
    h = kernel32.OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, False, pid)
    if not h:
        return False
    exit_code = wintypes.DWORD()
    kernel32.GetExitCodeProcess(h, ctypes.byref(exit_code))
    kernel32.CloseHandle(h)
    return exit_code.value == STILL_ACTIVE

def test_win32_job_object_contract():
    kernel32 = ctypes.windll.kernel32
    
    # 1. Create Job Object
    h_job = kernel32.CreateJobObjectW(None, None)
    assert h_job != 0, f"CreateJobObjectW failed with err: {kernel32.GetLastError()}"
    print(f"1. CreateJobObjectW succeeded, handle={h_job}")
    
    # 2. Set KILL_ON_JOB_CLOSE
    info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION()
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    ret = kernel32.SetInformationJobObject(
        h_job,
        JobObjectExtendedLimitInformation,
        ctypes.byref(info),
        ctypes.sizeof(info)
    )
    assert ret != 0, f"SetInformationJobObject failed: {kernel32.GetLastError()}"
    print("2. SetInformationJobObject with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE succeeded")
    
    # 3. Spawn child process (ath_bot.exe from release)
    release_dir = r"C:\Users\Admin\Documents\local bot trade\release\ATH-Bot"
    exe_path = os.path.join(release_dir, "ath_bot.exe")
    child = subprocess.Popen(
        [exe_path],
        cwd=release_dir,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        creationflags=0x08000000 | 0x00000200 # CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP
    )
    child_pid = child.pid
    print(f"3. Spawned child {exe_path}, PID={child_pid}")
    time.sleep(1.0)
    assert is_pid_running(child_pid), "Child failed to start!"
    
    # 4. Assign to Job Object
    h_proc = kernel32.OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, False, child_pid)
    assert h_proc != 0, f"OpenProcess failed: {kernel32.GetLastError()}"
    assign_ret = kernel32.AssignProcessToJobObject(h_job, h_proc)
    kernel32.CloseHandle(h_proc)
    assert assign_ret != 0, f"AssignProcessToJobObject failed: {kernel32.GetLastError()}"
    print(f"4. AssignProcessToJobObject(job, pid={child_pid}) succeeded")
    
    # 5. Simulate parent crash / termination by closing the job handle
    print("5. Closing Job Object handle (simulating parent launcher crash/exit)...")
    kernel32.CloseHandle(h_job)
    
    # 6. Verify Windows kernel immediately killed the child process
    time.sleep(1.0)
    running = is_pid_running(child_pid)
    print(f"6. Child PID {child_pid} running status after Job close: {running}")
    assert not running, f"ZOMBIE DETECTED! Process {child_pid} is still running after job close!"
    print("7. ZERO ZOMBIE VERIFICATION: Child process was instantly terminated by Windows kernel!")

if __name__ == "__main__":
    test_win32_job_object_contract()
