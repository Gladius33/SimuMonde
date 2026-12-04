"""Read-only, handle-relative helpers for the Windows core-prefix audit.

NtOpenFile and NtQueryDirectoryFile use the WDK OBJECT_ATTRIBUTES,
IO_STATUS_BLOCK, and FILE_NAMES_INFORMATION layouts. A drive root is the
only Win32 path open; every later open is a single NT relative component.
This is not a filesystem snapshot nor a defense against a privileged OS.

https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntifs/nf-ntifs-ntopenfile
https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntifs/nf-ntifs-ntquerydirectoryfile
"""

from contextlib import ExitStack, contextmanager
import ctypes as C
from functools import lru_cache
import os
import re
import struct
from typing import NamedTuple


DWORD = C.c_uint32
HANDLE = C.c_void_p
USHORT = C.c_uint16
P = C.POINTER
READ_ACCESS = 0x00100081  # SYNCHRONIZE | FILE_READ_ATTRIBUTES | FILE_READ_DATA/LIST_DIRECTORY
SHARE_READ = 1  # Do not admit concurrent writable/deleting handles for the audited tree.
SHARE_ALL = 7  # Do not lock unrelated drive ancestors against other applications.
OPEN_REPARSE_POINT = 0x00200000
FILE_SYNCHRONOUS_IO_NONALERT = 0x20
DIRECTORY, DEVICE, REPARSE = 0x10, 0x40, 0x400
MAX_DEPTH = 256
MAX_LIST_ENTRIES = 65536
MAX_CONTENT_BYTES = 64 * 1024 * 1024


class _UnicodeString(C.Structure):
    _fields_ = [("length", USHORT), ("maximum_length", USHORT), ("buffer", C.c_void_p)]


class _ObjectAttributes(C.Structure):
    _fields_ = [
        ("length", DWORD), ("root_directory", HANDLE), ("name", P(_UnicodeString)),
        ("attributes", DWORD), ("security_descriptor", C.c_void_p),
        ("security_quality_of_service", C.c_void_p),
    ]


class _IoStatus(C.Structure):
    # First field is the pointer-sized Status/Pointer union.
    _fields_ = [("status_or_pointer", C.c_void_p), ("information", C.c_size_t)]


class _FileTime(C.Structure):
    _fields_ = [("low", DWORD), ("high", DWORD)]


class _FileInformation(C.Structure):
    _fields_ = [
        ("attributes", DWORD), ("creation", _FileTime), ("access", _FileTime),
        ("write", _FileTime), ("volume", DWORD), ("size_high", DWORD),
        ("size_low", DWORD), ("links", DWORD), ("index_high", DWORD), ("index_low", DWORD),
    ]


class FileInfo(NamedTuple):
    directory: bool
    reparse: bool
    device: bool
    size: int
    links: int
    identity: tuple[int, int]
    attributes: int
    creation_time: int
    last_write_time: int


@lru_cache(maxsize=1)
def _api():
    if os.name != "nt":
        raise OSError("Windows handle audit requires Windows")
    nt = C.WinDLL("ntdll", use_last_error=True)
    win = C.WinDLL("kernel32", use_last_error=True)
    for dll, name, args, restype in (
        (nt, "NtOpenFile", [P(HANDLE), DWORD, P(_ObjectAttributes), P(_IoStatus), DWORD, DWORD], DWORD),
        (nt, "NtQueryDirectoryFile",
         [HANDLE, HANDLE, C.c_void_p, C.c_void_p, P(_IoStatus), C.c_void_p,
          DWORD, DWORD, C.c_ubyte, P(_UnicodeString), C.c_ubyte], DWORD),
        (win, "QueryDosDeviceW", [C.c_wchar_p, C.c_void_p, DWORD], DWORD),
        (win, "GetDriveTypeW", [C.c_wchar_p], DWORD),
        (win, "CreateFileW", [C.c_wchar_p, DWORD, DWORD, C.c_void_p, DWORD, DWORD, HANDLE], HANDLE),
        (win, "GetFileType", [HANDLE], DWORD),
        (win, "GetFileInformationByHandle", [HANDLE, P(_FileInformation)], C.c_int),
        (win, "ReadFile", [HANDLE, C.c_void_p, DWORD, P(DWORD), C.c_void_p], C.c_int),
        (win, "CloseHandle", [HANDLE], C.c_int),
    ):
        function = getattr(dll, name)
        function.argtypes, function.restype = args, restype
    return nt, win


def _word(high, low):
    return (high << 32) | low


def info(handle):
    _, win = _api()
    result = _FileInformation()
    if not win.GetFileInformationByHandle(handle, C.byref(result)):
        raise C.WinError(C.get_last_error())
    attrs = result.attributes
    return FileInfo(
        bool(attrs & DIRECTORY), bool(attrs & REPARSE),
        bool(attrs & DEVICE) or win.GetFileType(handle) != 1,  # FILE_TYPE_DISK
        _word(result.size_high, result.size_low), result.links,
        (result.volume, _word(result.index_high, result.index_low)), attrs,
        _word(result.creation.high, result.creation.low), _word(result.write.high, result.write.low),
    )


def _component(name):
    if (not isinstance(name, str) or not name or name in (".", "..")
            or name.endswith((".", " "))
            or any(ord(char) < 32 or char in '<>:"/\\|?*' for char in name)
            or re.fullmatch(r"CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|(?:COM|LPT)[1-9¹²³]",
                            name.split(".", 1)[0].rstrip(" ").upper())):
        raise ValueError("use one ordinary exact Windows path component")
    raw = name.encode("utf-16-le")
    if len(raw) > 510:
        raise ValueError("Windows path component exceeds bound")
    return raw


def _ordinary_directory(handle):
    state = info(handle)
    if not state.directory or state.reparse or state.device:
        raise OSError("expected ordinary non-reparse Windows directory")
    return state


@contextmanager
def _child(handle, name, sharing, object_flags):
    raw = _component(name)
    parent = _ordinary_directory(handle)
    nt, win = _api()
    buf = C.create_string_buffer(raw + b"\0\0")
    label = _UnicodeString(len(raw), len(raw) + 2, C.addressof(buf))
    attrs = _ObjectAttributes(C.sizeof(_ObjectAttributes), handle, C.pointer(label), object_flags, None, None)
    iosb, opened = _IoStatus(), HANDLE()
    status = nt.NtOpenFile(C.byref(opened), READ_ACCESS, C.byref(attrs), C.byref(iosb),
                          sharing, OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT)
    if status != 0:
        raise OSError(f"NtOpenFile failed (NTSTATUS 0x{status:08x})")
    try:
        if info(opened.value).identity[0] != parent.identity[0]:
            raise OSError("Windows child changed volume")
        yield opened.value
    finally:
        win.CloseHandle(opened)


def child(handle, name):
    """Open an enumerated exact component relative to its held parent, without following links."""
    return _child(handle, name, SHARE_READ, 0)


@contextmanager
def open_prefix(path):
    """Hold an ordinary non-root local drive prefix and all its ancestors."""
    value = os.fspath(path)
    if (not isinstance(value, str) or len(value) > 32767 or
            not re.match(r"^[A-Za-z]:[\\/]", value)):
        raise ValueError("use an absolute local Windows drive prefix")
    drive, components = value[:2], re.split(r"[\\/]", value[3:])
    if len(components) > MAX_DEPTH:
        raise ValueError("Windows prefix too deep")
    for component in components:
        _component(component)
    _, win = _api()
    root = drive + "\\"
    device = C.create_unicode_buffer(4096)
    if (not win.QueryDosDeviceW(drive, device, len(device))
            or not re.fullmatch(r"\\Device\\HarddiskVolume[0-9]+", device.value)
            or win.GetDriveTypeW(root) != 3):  # DRIVE_FIXED; no SUBST / redirect / UNC
        raise OSError("Windows audit requires a fixed local volume drive")
    handle = win.CreateFileW(root, READ_ACCESS, SHARE_ALL, None, 3,
                             OPEN_REPARSE_POINT | 0x02000000, None)  # OPEN_EXISTING, BACKUP_SEMANTICS
    if handle in (None, C.c_void_p(-1).value):
        raise C.WinError(C.get_last_error())
    with ExitStack() as stack:
        stack.callback(win.CloseHandle, handle)
        _ordinary_directory(handle)
        for index, component in enumerate(components):
            sharing = SHARE_READ if index + 1 == len(components) else SHARE_ALL
            # The operator's prefix is Win32 spelling; names observed in
            # the audit itself are re-opened exactly as enumerated.
            handle = stack.enter_context(_child(handle, component, sharing, 0x40))  # OBJ_CASE_INSENSITIVE
            _ordinary_directory(handle)
        yield handle


def names(handle, limit):
    """Enumerate bounded names on the supplied ordinary directory handle."""
    if type(limit) is not int or not 0 <= limit <= MAX_LIST_ENTRIES:
        raise ValueError("invalid Windows enumeration bound")
    _ordinary_directory(handle)
    nt, _ = _api()
    # Single FILE_NAMES_INFORMATION record per call; 12-byte fixed prefix,
    # 510-byte valid component ceiling, with space for native alignment.
    buf = C.create_string_buffer(4096)
    result, pseudo = set(), set()
    restart = True
    while True:
        iosb = _IoStatus()
        status = nt.NtQueryDirectoryFile(handle, None, None, None, C.byref(iosb), buf,
                                         len(buf), 12, 1, None, restart)
        restart = False
        if status == 0x80000006:  # STATUS_NO_MORE_FILES
            return result
        if status != 0:
            raise OSError(f"NtQueryDirectoryFile failed (NTSTATUS 0x{status:08x})")
        written = iosb.information
        if not 12 <= written <= len(buf):
            raise OSError("invalid Windows directory record size")
        next_offset, _, name_bytes = struct.unpack_from("<III", buf)
        if next_offset or name_bytes % 2 or not 2 <= name_bytes <= min(510, written - 12):
            raise OSError("invalid Windows directory name record")
        name = bytes(buf[12:12 + name_bytes]).decode("utf-16-le")
        if name in (".", ".."):
            if name in pseudo:
                raise OSError("repeated Windows pseudo directory entry")
            pseudo.add(name)
            continue
        _component(name)
        if name in result:
            raise OSError("repeated Windows directory entry")
        if len(result) == limit:
            raise ValueError("Windows directory entry limit exceeded")
        result.add(name)


def contents(handle, limit):
    """Consume one newly opened regular, single-link file from its held handle."""
    if type(limit) is not int or not 0 <= limit <= MAX_CONTENT_BYTES:
        raise ValueError("invalid Windows file content bound")
    before = info(handle)
    if before.directory or before.reparse or before.device or before.links != 1 or before.size > limit:
        raise OSError("expected bounded ordinary single-link Windows file")
    _, win = _api()
    buf = C.create_string_buffer(65536)
    data = bytearray()
    while True:
        read = DWORD()
        requested = min(len(buf), limit + 1 - len(data))
        if not win.ReadFile(handle, buf, requested, C.byref(read), None):
            raise C.WinError(C.get_last_error())
        if read.value > requested:
            raise OSError("invalid Windows file read count")
        if read.value == 0:
            break
        if len(data) + read.value > limit:
            raise OSError("Windows file grew beyond audit bound")
        data.extend(buf[:read.value])
    if len(data) != before.size or info(handle) != before:
        raise OSError("Windows file changed during audit")
    return bytes(data)
