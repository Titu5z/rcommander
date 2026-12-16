#![allow(non_snake_case, non_camel_case_types, dead_code)]

use alloc::string::String;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::ffi::c_void;
use core::ptr;

pub type HANDLE = *mut c_void;
pub type HWND = *mut c_void;
pub type HINSTANCE = *mut c_void;
pub type BOOL = i32;
pub type DWORD = u32;
pub type WORD = u16;
pub type WCHAR = u16;

pub const INVALID_HANDLE_VALUE: HANDLE = -1isize as HANDLE;
pub const STD_INPUT_HANDLE: DWORD = (-10i32) as DWORD;
pub const STD_OUTPUT_HANDLE: DWORD = (-11i32) as DWORD;

pub const GENERIC_READ: DWORD = 0x8000_0000;
pub const GENERIC_WRITE: DWORD = 0x4000_0000;
pub const FILE_SHARE_READ: DWORD = 0x0000_0001;
pub const FILE_SHARE_WRITE: DWORD = 0x0000_0002;
pub const FILE_SHARE_DELETE: DWORD = 0x0000_0004;
pub const CREATE_NEW: DWORD = 1;
pub const CREATE_ALWAYS: DWORD = 2;
pub const OPEN_EXISTING: DWORD = 3;
pub const FILE_ATTRIBUTE_READONLY: DWORD = 0x0000_0001;
pub const FILE_ATTRIBUTE_HIDDEN: DWORD = 0x0000_0002;
pub const FILE_ATTRIBUTE_SYSTEM: DWORD = 0x0000_0004;
pub const FILE_ATTRIBUTE_DIRECTORY: DWORD = 0x0000_0010;
pub const FILE_ATTRIBUTE_ARCHIVE: DWORD = 0x0000_0020;
pub const FILE_ATTRIBUTE_REPARSE_POINT: DWORD = 0x0000_0400;
pub const INVALID_FILE_ATTRIBUTES: DWORD = 0xFFFF_FFFF;

pub const FILE_BEGIN: DWORD = 0;
pub const FILE_CURRENT: DWORD = 1;
pub const FILE_END: DWORD = 2;

pub const MOVEFILE_REPLACE_EXISTING: DWORD = 0x1;
pub const MOVEFILE_COPY_ALLOWED: DWORD = 0x2;

pub const ENABLE_PROCESSED_INPUT: DWORD = 0x0001;
pub const ENABLE_LINE_INPUT: DWORD = 0x0002;
pub const ENABLE_ECHO_INPUT: DWORD = 0x0004;
pub const ENABLE_WINDOW_INPUT: DWORD = 0x0008;
pub const ENABLE_MOUSE_INPUT: DWORD = 0x0010;
pub const ENABLE_QUICK_EDIT_MODE: DWORD = 0x0040;
pub const ENABLE_EXTENDED_FLAGS: DWORD = 0x0080;
pub const ENABLE_VIRTUAL_TERMINAL_PROCESSING: DWORD = 0x0004;

pub const KEY_EVENT: WORD = 0x0001;
pub const MOUSE_EVENT: WORD = 0x0002;
pub const WINDOW_BUFFER_SIZE_EVENT: WORD = 0x0004;

pub const MOUSE_MOVED: DWORD = 0x0001;
pub const DOUBLE_CLICK: DWORD = 0x0002;
pub const MOUSE_WHEELED: DWORD = 0x0004;
pub const FROM_LEFT_1ST_BUTTON_PRESSED: DWORD = 0x0001;
pub const RIGHTMOST_BUTTON_PRESSED: DWORD = 0x0002;

pub const RIGHT_ALT_PRESSED: DWORD = 0x0001;
pub const LEFT_ALT_PRESSED: DWORD = 0x0002;
pub const RIGHT_CTRL_PRESSED: DWORD = 0x0004;
pub const LEFT_CTRL_PRESSED: DWORD = 0x0008;
pub const SHIFT_PRESSED: DWORD = 0x0010;

pub const VK_BACK: WORD = 0x08;
pub const VK_TAB: WORD = 0x09;
pub const VK_RETURN: WORD = 0x0D;
pub const VK_ESCAPE: WORD = 0x1B;
pub const VK_SPACE: WORD = 0x20;
pub const VK_PRIOR: WORD = 0x21; // Page Up
pub const VK_NEXT: WORD = 0x22; // Page Down
pub const VK_END: WORD = 0x23;
pub const VK_HOME: WORD = 0x24;
pub const VK_LEFT: WORD = 0x25;
pub const VK_UP: WORD = 0x26;
pub const VK_RIGHT: WORD = 0x27;
pub const VK_DOWN: WORD = 0x28;
pub const VK_INSERT: WORD = 0x2D;
pub const VK_DELETE: WORD = 0x2E;
pub const VK_MULTIPLY: WORD = 0x6A;
pub const VK_ADD: WORD = 0x6B;
pub const VK_SUBTRACT: WORD = 0x6D;
pub const VK_F1: WORD = 0x70;
pub const VK_F2: WORD = 0x71;
pub const VK_F3: WORD = 0x72;
pub const VK_F4: WORD = 0x73;
pub const VK_F5: WORD = 0x74;
pub const VK_F6: WORD = 0x75;
pub const VK_F7: WORD = 0x76;
pub const VK_F8: WORD = 0x77;
pub const VK_F9: WORD = 0x78;
pub const VK_F10: WORD = 0x79;

pub const INFINITE: DWORD = 0xFFFF_FFFF;
pub const WAIT_OBJECT_0: DWORD = 0;

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct COORD {
    pub X: i16,
    pub Y: i16,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct SMALL_RECT {
    pub Left: i16,
    pub Top: i16,
    pub Right: i16,
    pub Bottom: i16,
}

#[repr(C)]
#[derive(Copy, Clone, Default, PartialEq, Eq)]
pub struct CHAR_INFO {
    pub UnicodeChar: WCHAR,
    pub Attributes: WORD,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct CONSOLE_SCREEN_BUFFER_INFO {
    pub dwSize: COORD,
    pub dwCursorPosition: COORD,
    pub wAttributes: WORD,
    pub srWindow: SMALL_RECT,
    pub dwMaximumWindowSize: COORD,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct CONSOLE_CURSOR_INFO {
    pub dwSize: DWORD,
    pub bVisible: BOOL,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct KEY_EVENT_RECORD {
    pub bKeyDown: BOOL,
    pub wRepeatCount: WORD,
    pub wVirtualKeyCode: WORD,
    pub wVirtualScanCode: WORD,
    pub UnicodeChar: WCHAR,
    pub dwControlKeyState: DWORD,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct MOUSE_EVENT_RECORD {
    pub dwMousePosition: COORD,
    pub dwButtonState: DWORD,
    pub dwControlKeyState: DWORD,
    pub dwEventFlags: DWORD,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct WINDOW_BUFFER_SIZE_RECORD {
    pub dwSize: COORD,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub union INPUT_EVENT_UNION {
    pub KeyEvent: KEY_EVENT_RECORD,
    pub MouseEvent: MOUSE_EVENT_RECORD,
    pub WindowBufferSizeEvent: WINDOW_BUFFER_SIZE_RECORD,
    pub Raw: [u32; 4],
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct INPUT_RECORD {
    pub EventType: WORD,
    pub _pad: WORD,
    pub Event: INPUT_EVENT_UNION,
}

impl Default for INPUT_RECORD {
    fn default() -> Self {
        Self {
            EventType: 0,
            _pad: 0,
            Event: INPUT_EVENT_UNION { Raw: [0; 4] },
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct FILETIME {
    pub dwLowDateTime: DWORD,
    pub dwHighDateTime: DWORD,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct SYSTEMTIME {
    pub wYear: WORD,
    pub wMonth: WORD,
    pub wDayOfWeek: WORD,
    pub wDay: WORD,
    pub wHour: WORD,
    pub wMinute: WORD,
    pub wSecond: WORD,
    pub wMilliseconds: WORD,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct WIN32_FIND_DATAW {
    pub dwFileAttributes: DWORD,
    pub ftCreationTime: FILETIME,
    pub ftLastAccessTime: FILETIME,
    pub ftLastWriteTime: FILETIME,
    pub nFileSizeHigh: DWORD,
    pub nFileSizeLow: DWORD,
    pub dwReserved0: DWORD,
    pub dwReserved1: DWORD,
    pub cFileName: [WCHAR; 260],
    pub cAlternateFileName: [WCHAR; 14],
}

impl Default for WIN32_FIND_DATAW {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}

#[repr(C)]
pub struct STARTUPINFOW {
    pub cb: DWORD,
    pub lpReserved: *mut WCHAR,
    pub lpDesktop: *mut WCHAR,
    pub lpTitle: *mut WCHAR,
    pub dwX: DWORD,
    pub dwY: DWORD,
    pub dwXSize: DWORD,
    pub dwYSize: DWORD,
    pub dwXCountChars: DWORD,
    pub dwYCountChars: DWORD,
    pub dwFillAttribute: DWORD,
    pub dwFlags: DWORD,
    pub wShowWindow: WORD,
    pub cbReserved2: WORD,
    pub lpReserved2: *mut u8,
    pub hStdInput: HANDLE,
    pub hStdOutput: HANDLE,
    pub hStdError: HANDLE,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct SYSTEM_INFO {
    pub wProcessorArchitecture: WORD,
    pub wReserved: WORD,
    pub dwPageSize: DWORD,
    pub lpMinimumApplicationAddress: *mut c_void,
    pub lpMaximumApplicationAddress: *mut c_void,
    pub dwActiveProcessorMask: usize,
    pub dwNumberOfProcessors: DWORD,
    pub dwProcessorType: DWORD,
    pub dwAllocationGranularity: DWORD,
    pub wProcessorLevel: WORD,
    pub wProcessorRevision: WORD,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
pub struct MEMORYSTATUSEX {
    pub dwLength: DWORD,
    pub dwMemoryLoad: DWORD,
    pub ullTotalPhys: u64,
    pub ullAvailPhys: u64,
    pub ullTotalPageFile: u64,
    pub ullAvailPageFile: u64,
    pub ullTotalVirtual: u64,
    pub ullAvailVirtual: u64,
    pub ullAvailExtendedVirtual: u64,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct OSVERSIONINFOW {
    pub dwOSVersionInfoSize: DWORD,
    pub dwMajorVersion: DWORD,
    pub dwMinorVersion: DWORD,
    pub dwBuildNumber: DWORD,
    pub dwPlatformId: DWORD,
    pub szCSDVersion: [WCHAR; 128],
}

impl Default for OSVERSIONINFOW {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Default)]
pub struct PROCESS_INFORMATION {
    pub hProcess: HANDLE,
    pub hThread: HANDLE,
    pub dwProcessId: DWORD,
    pub dwThreadId: DWORD,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    pub fn GetProcessHeap() -> HANDLE;
    pub fn HeapAlloc(hHeap: HANDLE, dwFlags: DWORD, dwBytes: usize) -> *mut u8;
    pub fn HeapReAlloc(hHeap: HANDLE, dwFlags: DWORD, lpMem: *mut u8, dwBytes: usize) -> *mut u8;
    pub fn HeapFree(hHeap: HANDLE, dwFlags: DWORD, lpMem: *mut u8) -> BOOL;
    pub fn ExitProcess(uExitCode: u32) -> !;
    pub fn GetLastError() -> DWORD;
    pub fn Sleep(dwMilliseconds: DWORD);

    pub fn GetStdHandle(nStdHandle: DWORD) -> HANDLE;
    pub fn GetConsoleMode(hConsoleHandle: HANDLE, lpMode: *mut DWORD) -> BOOL;
    pub fn SetConsoleMode(hConsoleHandle: HANDLE, dwMode: DWORD) -> BOOL;
    pub fn GetConsoleScreenBufferInfo(
        hConsoleOutput: HANDLE,
        lpConsoleScreenBufferInfo: *mut CONSOLE_SCREEN_BUFFER_INFO,
    ) -> BOOL;
    pub fn GetConsoleCursorInfo(
        hConsoleOutput: HANDLE,
        lpConsoleCursorInfo: *mut CONSOLE_CURSOR_INFO,
    ) -> BOOL;
    pub fn GetConsoleOutputCP() -> DWORD;
    pub fn SetConsoleOutputCP(wCodePageID: DWORD) -> BOOL;
    pub fn GetModuleFileNameW(hModule: HANDLE, lpFilename: *mut WCHAR, nSize: DWORD) -> DWORD;
    pub fn SetConsoleCursorInfo(
        hConsoleOutput: HANDLE,
        lpConsoleCursorInfo: *const CONSOLE_CURSOR_INFO,
    ) -> BOOL;
    pub fn SetConsoleCursorPosition(hConsoleOutput: HANDLE, dwCursorPosition: COORD) -> BOOL;
    pub fn SetConsoleTitleW(lpConsoleTitle: *const WCHAR) -> BOOL;
    pub fn WriteConsoleW(
        hConsoleOutput: HANDLE,
        lpBuffer: *const WCHAR,
        nNumberOfCharsToWrite: DWORD,
        lpNumberOfCharsWritten: *mut DWORD,
        lpReserved: *mut c_void,
    ) -> BOOL;
    pub fn WriteConsoleOutputW(
        hConsoleOutput: HANDLE,
        lpBuffer: *const CHAR_INFO,
        dwBufferSize: COORD,
        dwBufferCoord: COORD,
        lpWriteRegion: *mut SMALL_RECT,
    ) -> BOOL;
    pub fn ReadConsoleInputW(
        hConsoleInput: HANDLE,
        lpBuffer: *mut INPUT_RECORD,
        nLength: DWORD,
        lpNumberOfEventsRead: *mut DWORD,
    ) -> BOOL;
    pub fn GetNumberOfConsoleInputEvents(
        hConsoleInput: HANDLE,
        lpcNumberOfEvents: *mut DWORD,
    ) -> BOOL;
    pub fn FlushConsoleInputBuffer(hConsoleInput: HANDLE) -> BOOL;
    pub fn SetConsoleCtrlHandler(
        HandlerRoutine: Option<unsafe extern "system" fn(DWORD) -> BOOL>,
        Add: BOOL,
    ) -> BOOL;

    pub fn GetCurrentDirectoryW(nBufferLength: DWORD, lpBuffer: *mut WCHAR) -> DWORD;
    pub fn SetCurrentDirectoryW(lpPathName: *const WCHAR) -> BOOL;
    pub fn GetLogicalDrives() -> DWORD;
    pub fn GetDriveTypeW(lpRootPathName: *const WCHAR) -> DWORD;
    pub fn GetDiskFreeSpaceExW(
        lpDirectoryName: *const WCHAR,
        lpFreeBytesAvailableToCaller: *mut u64,
        lpTotalNumberOfBytes: *mut u64,
        lpTotalNumberOfFreeBytes: *mut u64,
    ) -> BOOL;
    pub fn GetVolumeInformationW(
        lpRootPathName: *const WCHAR,
        lpVolumeNameBuffer: *mut WCHAR,
        nVolumeNameSize: DWORD,
        lpVolumeSerialNumber: *mut DWORD,
        lpMaximumComponentLength: *mut DWORD,
        lpFileSystemFlags: *mut DWORD,
        lpFileSystemNameBuffer: *mut WCHAR,
        nFileSystemNameSize: DWORD,
    ) -> BOOL;

    pub fn FindFirstFileW(lpFileName: *const WCHAR, lpFindFileData: *mut WIN32_FIND_DATAW) -> HANDLE;
    pub fn FindNextFileW(hFindFile: HANDLE, lpFindFileData: *mut WIN32_FIND_DATAW) -> BOOL;
    pub fn FindClose(hFindFile: HANDLE) -> BOOL;

    pub fn GetFileAttributesW(lpFileName: *const WCHAR) -> DWORD;
    pub fn SetFileAttributesW(lpFileName: *const WCHAR, dwFileAttributes: DWORD) -> BOOL;
    pub fn CreateDirectoryW(lpPathName: *const WCHAR, lpSecurityAttributes: *mut c_void) -> BOOL;
    pub fn RemoveDirectoryW(lpPathName: *const WCHAR) -> BOOL;
    pub fn DeleteFileW(lpFileName: *const WCHAR) -> BOOL;
    pub fn MoveFileExW(lpExistingFileName: *const WCHAR, lpNewFileName: *const WCHAR, dwFlags: DWORD) -> BOOL;
    pub fn CopyFileW(lpExistingFileName: *const WCHAR, lpNewFileName: *const WCHAR, bFailIfExists: BOOL) -> BOOL;

    pub fn CreateFileW(
        lpFileName: *const WCHAR,
        dwDesiredAccess: DWORD,
        dwShareMode: DWORD,
        lpSecurityAttributes: *mut c_void,
        dwCreationDisposition: DWORD,
        dwFlagsAndAttributes: DWORD,
        hTemplateFile: HANDLE,
    ) -> HANDLE;
    pub fn ReadFile(
        hFile: HANDLE,
        lpBuffer: *mut u8,
        nNumberOfBytesToRead: DWORD,
        lpNumberOfBytesRead: *mut DWORD,
        lpOverlapped: *mut c_void,
    ) -> BOOL;
    pub fn WriteFile(
        hFile: HANDLE,
        lpBuffer: *const u8,
        nNumberOfBytesToWrite: DWORD,
        lpNumberOfBytesWritten: *mut DWORD,
        lpOverlapped: *mut c_void,
    ) -> BOOL;
    pub fn GetFileSizeEx(hFile: HANDLE, lpFileSize: *mut i64) -> BOOL;
    pub fn SetFilePointerEx(
        hFile: HANDLE,
        liDistanceToMove: i64,
        lpNewFilePointer: *mut i64,
        dwMoveMethod: DWORD,
    ) -> BOOL;
    pub fn CloseHandle(hObject: HANDLE) -> BOOL;

    pub fn FileTimeToLocalFileTime(lpFileTime: *const FILETIME, lpLocalFileTime: *mut FILETIME) -> BOOL;
    pub fn FileTimeToSystemTime(lpFileTime: *const FILETIME, lpSystemTime: *mut SYSTEMTIME) -> BOOL;
    pub fn GetEnvironmentVariableW(lpName: *const WCHAR, lpBuffer: *mut WCHAR, nSize: DWORD) -> DWORD;
    pub fn GetLocalTime(lpSystemTime: *mut SYSTEMTIME);
    pub fn GetUserDefaultUILanguage() -> WORD;
    pub fn GetTickCount64() -> u64;
    pub fn GetSystemInfo(lpSystemInfo: *mut SYSTEM_INFO);
    pub fn GlobalMemoryStatusEx(lpBuffer: *mut MEMORYSTATUSEX) -> BOOL;
    pub fn GetComputerNameW(lpBuffer: *mut WCHAR, nSize: *mut DWORD) -> BOOL;
    pub fn GetSystemTimes(
        lpIdleTime: *mut FILETIME,
        lpKernelTime: *mut FILETIME,
        lpUserTime: *mut FILETIME,
    ) -> BOOL;
    pub fn DeviceIoControl(
        hDevice: HANDLE,
        dwIoControlCode: DWORD,
        lpInBuffer: *const c_void,
        nInBufferSize: DWORD,
        lpOutBuffer: *mut c_void,
        nOutBufferSize: DWORD,
        lpBytesReturned: *mut DWORD,
        lpOverlapped: *mut c_void,
    ) -> BOOL;
    pub fn LoadLibraryA(lpLibFileName: *const u8) -> HANDLE;
    pub fn GetProcAddress(hModule: HANDLE, lpProcName: *const u8) -> *const c_void;
    pub fn FreeLibrary(hLibModule: HANDLE) -> BOOL;
    pub fn CreateThread(
        lpThreadAttributes: *mut c_void,
        dwStackSize: usize,
        lpStartAddress: unsafe extern "system" fn(*mut c_void) -> DWORD,
        lpParameter: *mut c_void,
        dwCreationFlags: DWORD,
        lpThreadId: *mut DWORD,
    ) -> HANDLE;

    pub fn CreateProcessW(
        lpApplicationName: *const WCHAR,
        lpCommandLine: *mut WCHAR,
        lpProcessAttributes: *mut c_void,
        lpThreadAttributes: *mut c_void,
        bInheritHandles: BOOL,
        dwCreationFlags: DWORD,
        lpEnvironment: *mut c_void,
        lpCurrentDirectory: *const WCHAR,
        lpStartupInfo: *const STARTUPINFOW,
        lpProcessInformation: *mut PROCESS_INFORMATION,
    ) -> BOOL;
    pub fn WaitForSingleObject(hHandle: HANDLE, dwMilliseconds: DWORD) -> DWORD;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    pub fn RtlGetVersion(lpVersionInformation: *mut OSVERSIONINFOW) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    pub fn ShellExecuteW(
        hwnd: HWND,
        lpOperation: *const WCHAR,
        lpFile: *const WCHAR,
        lpParameters: *const WCHAR,
        lpDirectory: *const WCHAR,
        nShowCmd: i32,
    ) -> HINSTANCE;
}

/// Global allocator backed directly by Win32 Process Heap.
/// Handles arbitrary alignments safely while keeping `align <= 16` zero-overhead.
pub struct WinHeap;

unsafe impl GlobalAlloc for WinHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let heap = unsafe { GetProcessHeap() };
        if layout.align() <= 16 {
            unsafe { HeapAlloc(heap, 0, layout.size().max(1)) }
        } else {
            let align = layout.align();
            let total = layout.size() + align + core::mem::size_of::<usize>();
            let raw = unsafe { HeapAlloc(heap, 0, total) };
            if raw.is_null() {
                return ptr::null_mut();
            }
            let addr = (raw as usize) + core::mem::size_of::<usize>();
            let aligned = (addr + align - 1) & !(align - 1);
            unsafe {
                *((aligned - core::mem::size_of::<usize>()) as *mut usize) = raw as usize;
            }
            aligned as *mut u8
        }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if ptr.is_null() {
            return;
        }
        let heap = unsafe { GetProcessHeap() };
        if layout.align() <= 16 {
            unsafe { HeapFree(heap, 0, ptr) };
        } else {
            let raw = unsafe { *((ptr as usize - core::mem::size_of::<usize>()) as *const usize) };
            unsafe { HeapFree(heap, 0, raw as *mut u8) };
        }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if layout.align() <= 16 {
            let heap = unsafe { GetProcessHeap() };
            unsafe { HeapReAlloc(heap, 0, ptr, new_size.max(1)) }
        } else {
            let new_layout = match Layout::from_size_align(new_size, layout.align()) {
                Ok(l) => l,
                Err(_) => return ptr::null_mut(),
            };
            let new_ptr = unsafe { self.alloc(new_layout) };
            if !new_ptr.is_null() && !ptr.is_null() {
                unsafe {
                    ptr::copy_nonoverlapping(ptr, new_ptr, layout.size().min(new_size));
                    self.dealloc(ptr, layout);
                }
            }
            new_ptr
        }
    }
}

pub fn to_wide(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

pub fn from_wide_slice(w: &[u16]) -> String {
    let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    let mut s = String::new();
    for ch in char::decode_utf16(w[..end].iter().copied()) {
        match ch {
            Ok(c) => s.push(c),
            Err(_) => s.push('\u{FFFD}'),
        }
    }
    s
}

pub fn current_dir() -> String {
    let mut buf = [0u16; 512];
    let len = unsafe { GetCurrentDirectoryW(buf.len() as DWORD, buf.as_mut_ptr()) };
    if len == 0 {
        return String::from("C:\\");
    }
    if (len as usize) < buf.len() {
        from_wide_slice(&buf[..len as usize])
    } else {
        let mut big = alloc::vec![0u16; len as usize + 1];
        let len2 = unsafe { GetCurrentDirectoryW(big.len() as DWORD, big.as_mut_ptr()) };
        from_wide_slice(&big[..len2 as usize])
    }
}

pub fn get_env(name: &str) -> Option<String> {
    let wname = to_wide(name);
    let mut buf = [0u16; 512];
    let len = unsafe { GetEnvironmentVariableW(wname.as_ptr(), buf.as_mut_ptr(), buf.len() as DWORD) };
    if len == 0 || (len as usize) >= buf.len() {
        None
    } else {
        Some(from_wide_slice(&buf[..len as usize]))
    }
}

pub fn set_title(title: &str) {
    let w = to_wide(title);
    unsafe {
        SetConsoleTitleW(w.as_ptr());
    }
}

pub static EXIT_REQUESTED: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);

unsafe extern "system" fn console_ctrl_handler(ctrl_type: DWORD) -> BOOL {
    // 0=CTRL_C, 1=CTRL_BREAK, 2=CTRL_CLOSE, 5=CTRL_LOGOFF, 6=CTRL_SHUTDOWN
    if ctrl_type == 2 || ctrl_type == 5 || ctrl_type == 6 {
        EXIT_REQUESTED.store(true, core::sync::atomic::Ordering::SeqCst);
        // Give main loop a brief moment to flush state and restore console
        unsafe { Sleep(150) };
        return 1;
    }
    0
}

pub fn current_exe_path() -> Option<String> {
    let mut buf = [0u16; 512];
    let len = unsafe { GetModuleFileNameW(ptr::null_mut(), buf.as_mut_ptr(), buf.len() as DWORD) };
    if len > 0 {
        Some(from_wide_slice(&buf[..len as usize]))
    } else {
        None
    }
}

pub fn launch_detached(exe_path: &str) -> Result<(), &'static str> {
    let mut cmd = to_wide(exe_path);
    let si = STARTUPINFOW {
        cb: core::mem::size_of::<STARTUPINFOW>() as DWORD,
        lpReserved: ptr::null_mut(),
        lpDesktop: ptr::null_mut(),
        lpTitle: ptr::null_mut(),
        dwX: 0,
        dwY: 0,
        dwXSize: 0,
        dwYSize: 0,
        dwXCountChars: 0,
        dwYCountChars: 0,
        dwFillAttribute: 0,
        dwFlags: 0,
        wShowWindow: 0,
        cbReserved2: 0,
        lpReserved2: ptr::null_mut(),
        hStdInput: ptr::null_mut(),
        hStdOutput: ptr::null_mut(),
        hStdError: ptr::null_mut(),
    };
    let mut pi = PROCESS_INFORMATION::default();
    let ok = unsafe {
        CreateProcessW(
            ptr::null(),
            cmd.as_mut_ptr(),
            ptr::null_mut(),
            ptr::null_mut(),
            0,
            0,
            ptr::null_mut(),
            ptr::null(),
            &si,
            &mut pi,
        )
    };
    if ok == 0 {
        return Err("Failed to restart executable");
    }
    unsafe {
        CloseHandle(pi.hProcess);
        CloseHandle(pi.hThread);
    }
    Ok(())
}

pub fn install_ctrl_handler() {
    unsafe {
        SetConsoleCtrlHandler(Some(console_ctrl_handler), 1);
    }
}

pub fn filetime_to_dos_parts(ft: FILETIME) -> (u16, u8, u8, u8, u8) {
    let mut local = FILETIME::default();
    let mut st = SYSTEMTIME::default();
    unsafe {
        if FileTimeToLocalFileTime(&ft, &mut local) != 0 && FileTimeToSystemTime(&local, &mut st) != 0 {
            return (
                st.wYear,
                st.wMonth as u8,
                st.wDay as u8,
                st.wHour as u8,
                st.wMinute as u8,
            );
        }
    }
    (1980, 1, 1, 0, 0)
}

pub fn local_time_now() -> SYSTEMTIME {
    let mut st = SYSTEMTIME::default();
    unsafe {
        GetLocalTime(&mut st);
    }
    st
}

pub fn is_system_hungarian() -> bool {
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    (lang_id & 0x03FF) == 0x0E
}

pub fn computer_name() -> String {
    let mut buf = [0u16; 64];
    let mut len = buf.len() as DWORD;
    if unsafe { GetComputerNameW(buf.as_mut_ptr(), &mut len) } != 0 && len > 0 {
        from_wide_slice(&buf[..len as usize])
    } else {
        String::from("WINDOWS-PC")
    }
}

pub fn cpu_brand_string() -> String {
    #[cfg(target_arch = "x86_64")]
    {
        use core::arch::x86_64::__cpuid;
        let max_ext = __cpuid(0x8000_0000).eax;
        if max_ext >= 0x8000_0004 {
            let mut bytes = [0u8; 48];
            for (i, leaf) in [0x8000_0002u32, 0x8000_0003, 0x8000_0004].iter().enumerate() {
                let r = __cpuid(*leaf);
                let base = i * 16;
                bytes[base..base + 4].copy_from_slice(&r.eax.to_le_bytes());
                bytes[base + 4..base + 8].copy_from_slice(&r.ebx.to_le_bytes());
                bytes[base + 8..base + 12].copy_from_slice(&r.ecx.to_le_bytes());
                bytes[base + 12..base + 16].copy_from_slice(&r.edx.to_le_bytes());
            }
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            if let Ok(s) = core::str::from_utf8(&bytes[..end]) {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    return String::from(trimmed);
                }
            }
        }
    }
    String::from("x86_64 CPU")
}
