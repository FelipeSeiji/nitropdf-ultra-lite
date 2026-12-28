// Linux x86-64. Read pressure only on a rendering decision, never on a timer.
// Bits 0 and 1 mean low memory and CPU contention. Missing metrics are neutral.
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};
static SAMPLE: AtomicUsize = AtomicUsize::new(0);
fn sys(n: usize, a: usize, b: usize, c: usize) -> usize {
    let result;
    unsafe {
        core::arch::asm!("syscall",inlateout("rax") n=>result,in("rdi")a,in("rsi")b,in("rdx")c,lateout("rcx")_,lateout("r11")_,options(nostack));
    }
    result
}
fn number(path: &[u8], key: &[u8]) -> Option<usize> {
    let mut buf = [0u8; 256];
    let fd = sys(2, path.as_ptr() as _, 0x80000, 0);
    if (fd as isize) < 0 {
        return None;
    }
    let n = sys(0, fd, buf.as_mut_ptr() as _, buf.len());
    sys(3, fd, 0, 0);
    let data = buf
        .get(..n)?
        .split(|b| *b == 10)
        .find_map(|l| l.strip_prefix(key))?;
    let mut digits = data
        .iter()
        .skip_while(|b| **b == 32)
        .take_while(|b| b.is_ascii_digit())
        .peekable();
    digits.peek()?;
    Some(digits.fold(0usize, |v, b| {
        v.saturating_mul(10).saturating_add((b - 48) as usize)
    }))
}
pub fn pressure() -> usize {
    let mut ts = [0usize; 2];
    if sys(228, 1, ts.as_mut_ptr() as _, 0) != 0 {
        return 0;
    }
    let last = SAMPLE.load(Relaxed);
    if ts[0] < last >> 2 {
        return last & 3;
    }
    let low = number(b"/proc/meminfo\0", b"MemAvailable:").is_some_and(|kb| kb < 256 * 1024);
    let busy = number(b"/proc/pressure/cpu\0", b"some avg10=").is_some_and(|p| p >= 20);
    let flags = low as usize | ((busy as usize) << 1);
    SAMPLE.store(((ts[0] + 4) << 2) | flags, Relaxed);
    flags
}
