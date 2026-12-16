#![no_std]
#![no_main]

extern crate alloc;

use core::panic::PanicInfo;
use rcommander::app::App;
use rcommander::win::{ExitProcess, WinHeap, current_dir};

#[global_allocator]
static ALLOC: WinHeap = WinHeap;

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    unsafe { ExitProcess(1) }
}

#[unsafe(no_mangle)]
pub extern "C" fn mainCRTStartup() -> ! {
    let exit_code = match App::new(current_dir()) {
        Ok(mut app) => {
            app.run();
            0
        }
        Err(_) => 1,
    };
    unsafe { ExitProcess(exit_code) }
}
