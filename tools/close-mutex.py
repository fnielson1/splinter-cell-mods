"""Closes the game's "already running" mutex inside a running copy, so that
another copy can be started. Usage: python -I close-mutex.py <pid>"""
import ctypes
import sys
from ctypes import wintypes as w

NAME = "SplinterCell3UnrealIsRunning"

k = ctypes.WinDLL("kernel32", use_last_error=True)
n = ctypes.WinDLL("ntdll")
k.OpenProcess.restype = w.HANDLE
k.GetCurrentProcess.restype = w.HANDLE
k.DuplicateHandle.argtypes = [w.HANDLE, w.HANDLE, w.HANDLE, ctypes.POINTER(w.HANDLE), w.DWORD, w.BOOL, w.DWORD]
n.NtQueryObject.argtypes = [w.HANDLE, ctypes.c_int, ctypes.c_void_p, w.ULONG, ctypes.c_void_p]


class UnicodeString(ctypes.Structure):
    _fields_ = [("length", w.USHORT), ("maximum", w.USHORT), ("buffer", ctypes.c_void_p)]


def query(handle, what):
    data = ctypes.create_string_buffer(4096)
    if n.NtQueryObject(handle, what, data, len(data), None):
        return ""
    s = UnicodeString.from_buffer(data)
    return ctypes.wstring_at(s.buffer, s.length // 2) if s.buffer else ""


DUP_HANDLE, CLOSE_SOURCE, SAME_ACCESS, NAME_INFO, TYPE_INFO = 0x40, 1, 2, 1, 2
process = k.OpenProcess(DUP_HANDLE, False, int(sys.argv[1]))
me = k.GetCurrentProcess()
for value in range(4, 0x10000, 4):
    copy = w.HANDLE()
    if not k.DuplicateHandle(process, value, me, ctypes.byref(copy), 0, False, SAME_ACCESS):
        continue
    found = query(copy, TYPE_INFO) == "Mutant" and query(copy, NAME_INFO).endswith("\\" + NAME)
    k.CloseHandle(copy)
    if found:
        closed = w.HANDLE()
        k.DuplicateHandle(process, value, me, ctypes.byref(closed), 0, False, CLOSE_SOURCE | SAME_ACCESS)
        k.CloseHandle(closed)
        print("closed", NAME)
        sys.exit(0)
sys.exit(f"{NAME} not found")
