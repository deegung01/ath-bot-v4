#![windows_subsystem = "windows"]

mod app;
mod connectivity;
mod envfile;
mod keys;
mod paths;
mod process;
mod settings;

use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, MessageBoxW, SetForegroundWindow, ShowWindow, MB_ICONINFORMATION, MB_OK,
    SW_RESTORE,
};

/// Named mutex giới hạn 1 instance launcher trong phiên đăng nhập hiện tại.
/// Dùng namespace `Local\` (không cần quyền admin như `Global\`) và không phụ thuộc check port.
pub const SINGLE_INSTANCE_MUTEX: &str = "Local\\ATH_BOT_DESKTOP_SINGLE_INSTANCE";
const LAUNCHER_WINDOW_TITLE: &str = "ATH Bot — Control Center";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SingleInstanceError {
    /// Đã có instance khác đang giữ named mutex.
    AlreadyRunning,
    /// `CreateMutexW` thất bại với mã lỗi Win32.
    Win32(u32),
}

/// RAII guard giữ handle named mutex; đóng handle đúng cách khi launcher thoát.
pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if self.handle != 0 {
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = 0;
        }
    }
}

/// Tạo (hoặc mở) Win32 named mutex để chặn mở 2 bản launcher.
/// `CreateMutexW` trả handle kèm `ERROR_ALREADY_EXISTS` nếu instance khác đang sở hữu tên này
/// ⇒ đóng ngay handle vừa mở và trả [`SingleInstanceError::AlreadyRunning`].
pub fn acquire_single_instance(name: &str) -> Result<SingleInstanceGuard, SingleInstanceError> {
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let handle = unsafe { CreateMutexW(ptr::null(), 0, wide.as_ptr()) };
    if handle == 0 {
        return Err(SingleInstanceError::Win32(unsafe { GetLastError() }));
    }
    // Đọc last error NGAY sau CreateMutexW, trước mọi lời gọi Win32 khác.
    let last_error = unsafe { GetLastError() };
    if last_error == ERROR_ALREADY_EXISTS {
        unsafe {
            CloseHandle(handle);
        }
        return Err(SingleInstanceError::AlreadyRunning);
    }
    Ok(SingleInstanceGuard { handle })
}

/// Focus cửa sổ launcher cũ nếu còn mở; nếu không tìm thấy thì hiện thông báo rõ ràng.
fn notify_existing_instance() {
    let title_wide: Vec<u16> = LAUNCHER_WINDOW_TITLE
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let existing = unsafe { FindWindowW(ptr::null(), title_wide.as_ptr()) };
    if existing != 0 {
        unsafe {
            ShowWindow(existing, SW_RESTORE);
            SetForegroundWindow(existing);
        }
        return;
    }

    let caption: Vec<u16> = "ATH Bot".encode_utf16().chain(std::iter::once(0)).collect();
    let message: Vec<u16> =
        "ATH Bot đang chạy từ một cửa sổ khác. Vui lòng chuyển sang cửa sổ đó thay vì mở thêm bản mới."
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
    unsafe {
        MessageBoxW(
            0,
            message.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn main() {
    match acquire_single_instance(SINGLE_INSTANCE_MUTEX) {
        Ok(guard) => {
            // Giữ mutex suốt vòng đời launcher; Drop đóng handle khi app::run_app() kết thúc.
            let _guard = guard;
            app::run_app();
        }
        Err(SingleInstanceError::AlreadyRunning) => {
            notify_existing_instance();
        }
        Err(SingleInstanceError::Win32(code)) => {
            // Không chặn người dùng nếu OS từ chối tạo mutex (hiếm), nhưng ghi rõ mã lỗi.
            eprintln!(
                "launcher: không tạo được single-instance mutex (Win32 error {}); tiếp tục khởi động.",
                code
            );
            app::run_app();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn unique_test_mutex(tag: &str) -> String {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        format!(
            "Local\\ATH_BOT_TEST_SINGLE_INSTANCE_{}_{}_{}",
            std::process::id(),
            tag,
            COUNTER.fetch_add(1, Ordering::Relaxed)
        )
    }

    #[test]
    fn single_instance_mutex_name_is_local_and_desktop_scoped() {
        assert!(SINGLE_INSTANCE_MUTEX.starts_with("Local\\"));
        assert!(SINGLE_INSTANCE_MUTEX.contains("ATH_BOT_DESKTOP_SINGLE_INSTANCE"));
    }

    #[test]
    fn named_mutex_blocks_second_instance_and_releases_handle_on_drop() {
        let name = unique_test_mutex("block");
        let first = acquire_single_instance(&name).expect("first instance must acquire mutex");
        assert!(
            matches!(
                acquire_single_instance(&name),
                Err(SingleInstanceError::AlreadyRunning)
            ),
            "second instance phải nhận AlreadyRunning"
        );

        drop(first);
        let second = acquire_single_instance(&name).expect("mutex phải được giải phóng sau Drop");
        assert!(matches!(
            acquire_single_instance(&name),
            Err(SingleInstanceError::AlreadyRunning)
        ));

        drop(second);
        let third = acquire_single_instance(&name).expect("mutex phải mở lại được sau Drop lần 2");
        drop(third);
        let fourth = acquire_single_instance(&name).expect("mutex phải mở lại được sau Drop lần 3");
        drop(fourth);
    }

    #[test]
    fn distinct_mutex_names_do_not_block_each_other() {
        let a = unique_test_mutex("a");
        let b = unique_test_mutex("b");
        let guard_a = acquire_single_instance(&a).expect("a");
        let guard_b = acquire_single_instance(&b).expect("b");
        drop(guard_a);
        drop(guard_b);
    }
}
