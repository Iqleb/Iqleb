pub fn attach_parent_console() {
    use windows_sys::Win32::Foundation::{
        GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Console::{
        AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE,
        STD_OUTPUT_HANDLE,
    };

    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }

        let absent = |kind: u32| -> bool {
            let handle: HANDLE = GetStdHandle(kind);
            handle.is_null() || handle == INVALID_HANDLE_VALUE
        };
        if !absent(STD_OUTPUT_HANDLE) && !absent(STD_ERROR_HANDLE) {
            return;
        }

        let conout: Vec<u16> = "CONOUT$\0".encode_utf16().collect();
        let console = CreateFileW(
            conout.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        );
        if console != INVALID_HANDLE_VALUE {
            if absent(STD_OUTPUT_HANDLE) {
                SetStdHandle(STD_OUTPUT_HANDLE, console);
            }
            if absent(STD_ERROR_HANDLE) {
                SetStdHandle(STD_ERROR_HANDLE, console);
            }
        }
    }
}
