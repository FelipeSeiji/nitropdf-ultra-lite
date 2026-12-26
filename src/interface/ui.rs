// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{
    dialog,
    reader::Reader,
    text::{bounds, rotate, Rect},
};
use std::{ffi::CString, path::PathBuf};
extern "C" {
    pub fn fullscreen();
    pub fn cancel_frame();
    fn mouse(y: *mut i32) -> i32;
    fn copy_text(s: *const i8);
}
pub fn pointer() -> [i32; 2] {
    let mut y = 0;
    let x = unsafe { mouse(&mut y) };
    [x, y]
}
pub fn copy(text: &str) {
    if text.len() > 8 << 20 {
        dialog(&["--error", "Selecione um trecho menor que 8 MiB."]);
        return;
    }
    if !text.is_empty() {
        let c = CString::new(text.replace('\0', "�")).unwrap();
        unsafe { copy_text(c.as_ptr()) }
    }
}
pub fn history(path: &str) -> Option<PathBuf> {
    use std::{
        hash::{DefaultHasher, Hash, Hasher},
        os::unix::fs::DirBuilderExt,
    };
    if std::env::var("NITRO_HISTORY").as_deref() == Ok("0") {
        return None;
    }
    let mut key = DefaultHasher::new();
    std::fs::canonicalize(path).ok()?.hash(&mut key);
    let meta = std::fs::metadata(path).ok()?;
    meta.len().hash(&mut key);
    meta.modified().ok()?.hash(&mut key);
    let dir = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))?
        .join("nitropdf");
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .ok()?;
    use std::os::unix::fs::MetadataExt;
    let old = dir.join(format!("{:016x}", key.finish()));
    if let Ok(birth) = meta.created() {
        let mut stable = DefaultHasher::new();
        (meta.dev(), meta.ino(), birth).hash(&mut stable);
        let p = dir.join(format!("{:016x}", stable.finish()));
        for (from, to) in [
            (&old, &p),
            (&old.with_extension("notes"), &p.with_extension("notes")),
        ] {
            if from.exists() {
                let _ = std::fs::hard_link(from, to);
            }
        }
        return Some(p);
    }
    Some(old)
}
pub fn read_pos(path: &Option<PathBuf>, total: i32) -> Option<[i32; 10]> {
    let text = std::fs::read_to_string(path.as_ref()?).ok()?;
    parse_pos(&text, total)
}
pub fn parse_pos(text: &str, total: i32) -> Option<[i32; 10]> {
    let mut v = text
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<Vec<i32>, _>>()
        .ok()?;
    if v.len() == 4 {
        v.resize(10, 0)
    }
    let a: [i32; 10] = v.try_into().ok()?;
    ((0..total).contains(&a[0])
        && (24..=768).contains(&a[3])
        && [0, 90, 180, 270].contains(&a[4])
        && (0..=2).contains(&a[5])
        && a[6..].iter().all(|v| (0..=1).contains(v)))
    .then_some(a)
}
pub fn write_pos(path: &Option<PathBuf>, state: [i32; 10]) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(p) = path {
        let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
        if let Ok(mut file) = std::fs::File::options()
            .create_new(true)
            .mode(0o600)
            .write(true)
            .open(&tmp)
        {
            if file
                .write_all(state.map(|i| i.to_string()).join(" ").as_bytes())
                .is_ok()
            {
                let _ = std::fs::rename(&tmp, p);
            } else {
                let _ = std::fs::remove_file(tmp);
            }
        }
    }
}
pub fn overlay(
    out: &mut [u32],
    w: i32,
    x: i32,
    y: i32,
    s: f32,
    pdf: &Reader,
    marks: &[Rect],
    selected: bool,
    dark: bool,
) {
    tint(
        out,
        w,
        x,
        y,
        s,
        pdf,
        marks,
        if selected { 0x53bfff } else { 0xffdf00 },
        dark,
    )
}
pub fn tint(
    out: &mut [u32],
    w: i32,
    x: i32,
    y: i32,
    s: f32,
    pdf: &Reader,
    marks: &[Rect],
    color: u32,
    dark: bool,
) {
    if dark {
        for p in out.iter_mut() {
            *p ^= 0xffffff
        }
    }
    let h = (out.len() / w as usize) as i32;
    for &[a, b, c, d] in marks {
        let [l, t, r, bot] = bounds(
            rotate([a, b], pdf.dim, pdf.rotation),
            rotate([c, d], pdf.dim, pdf.rotation),
        );
        let fx = |v: f32| ((v * s - x as f32).round() as i32).clamp(0, w);
        let fy = |v: f32| ((v * s - y as f32).round() as i32).clamp(0, h);
        for j in fy(t)..fy(bot) {
            for p in &mut out[(j * w + fx(l)) as usize..(j * w + fx(r)) as usize] {
                *p = 0xff000000 | ((*p & 0xfefefe) >> 1) + ((color & 0xfefefe) >> 1);
            }
        }
    }
}
