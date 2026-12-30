use std::os::fd::IntoRawFd;
use std::sync::atomic::{AtomicI32, Ordering};

unsafe extern "C" {
    fn signal(which: i32, does: extern "C" fn(i32)) -> usize;
    fn write(fd: i32, from: *const std::ffi::c_void, n: usize) -> isize;
}

const SIGTERM: i32 = 15;
static TELL: AtomicI32 = AtomicI32::new(-1);

extern "C" fn told(_: i32) {
    unsafe { write(TELL.load(Ordering::Relaxed), [1u8].as_ptr().cast(), 1) };
}

pub fn start() {
    let Ok((mut wait, tell)) = std::io::pipe() else { return };
    TELL.store(tell.into_raw_fd(), Ordering::Relaxed);
    let waits = std::thread::Builder::new().name("end".into()).stack_size(256 * 1024).spawn(move || {
        if std::io::Read::read_exact(&mut wait, &mut [0]).is_ok() {
            crate::past::watch::save_now();
            std::process::exit(0);
        }
    });
    if waits.is_ok() {
        unsafe { signal(SIGTERM, told) };
    }
}
