// SPDX-License-Identifier: AGPL-3.0-or-later
//! Release replaceable data after reading pauses. Never modify PDF data,
//! annotations, undo history, OCR results or the window's visible surface.
use libc::{PF_R, PF_X, PT_LOAD};
use std::ffi::{c_void, CStr};

// dl_iterate_phdr keeps the loaded objects stable during this callback.
// Only whole pages of immutable, file-backed ELF segments are eligible.
// Never discard writable segments, including RELRO and relocated pointers.
unsafe extern "C" fn release(info: *mut libc::dl_phdr_info, _: usize, arg: *mut c_void) -> i32 {
    let module = &*info;
    if module.dlpi_name.is_null() {
        return 0;
    }
    let path = CStr::from_ptr(module.dlpi_name).to_bytes();
    let main = path.is_empty();
    if !main {
        if !(path.starts_with(b"/lib/") || path.starts_with(b"/usr/lib/")) {
            return 0;
        }
        let name = path.rsplit(|&c| c == b'/').next().unwrap_or_default();
        if ![
            "libc.so.",
            "libm.so.",
            "libfreetype.so.",
            "libX11.so.",
            "libXext.so.",
            "libxcb.so.",
            "libpng16.so.",
            "libz.so.",
            "libbz2.so.",
            "libgcc_s.so.",
        ]
        .iter()
        .any(|n| name.starts_with(n.as_bytes()))
        {
            return 0;
        }
    }
    let page = *(arg as *const usize);
    for i in 0..module.dlpi_phnum as usize {
        let hdr = &*module.dlpi_phdr.add(i);
        if hdr.p_type != PT_LOAD
            || !(hdr.p_flags == (PF_R | PF_X) || hdr.p_flags == PF_R)
            || hdr.p_filesz != hdr.p_memsz
        {
            continue;
        }
        let addr = (module.dlpi_addr + hdr.p_vaddr) as usize;
        // Retain the ELF header and loader metadata on the first page.
        let start = addr.next_multiple_of(page) + if hdr.p_offset == 0 { page } else { 0 };
        let end = (addr + hdr.p_filesz as usize) / page * page;
        if end <= start {
            continue;
        }
        // PAGEOUT requests reclamation of our own executable's cold pages.
        // For system libraries drop only this process's mappings. Other
        // clients and the kernel's shared file cache are left alone.
        let advice = if main {
            libc::MADV_PAGEOUT
        } else {
            libc::MADV_DONTNEED
        };
        libc::madvise(start as *mut c_void, end - start, advice);
    }
    0
}
pub fn trim() {
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::malloc_trim(0);
    }
    // Avoid interfering with debuggers or instrumented code.
    if std::env::var_os("LD_PRELOAD").is_some() || std::env::var_os("LD_AUDIT").is_some() {
        return;
    }
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return;
    };
    if !status.lines().any(|s| {
        s.strip_prefix("TracerPid:")
            .is_some_and(|v| v.trim() == "0")
    }) {
        return;
    }
    drop(status);
    unsafe {
        let size = libc::sysconf(libc::_SC_PAGESIZE);
        if size > 0 {
            let mut bytes = size as usize;
            libc::dl_iterate_phdr(Some(release), (&mut bytes as *mut usize).cast());
        }
    }
}
