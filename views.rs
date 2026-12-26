// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{personal::Notes, reader::Reader, ui};
pub fn index(w: i32, h: i32, cols: i32, rows: i32, [x, y]: [i32; 2]) -> i32 {
    (x * cols / w).clamp(0, cols - 1) + (y * rows / h).clamp(0, rows - 1) * cols
}
pub fn board(
    pdf: &mut Reader,
    notes: &Notes,
    n: i32,
    ww: i32,
    wh: i32,
    grid: bool,
    dark: bool,
) -> Option<Vec<u32>> {
    let (cols, rows) = if grid { (3, 3) } else { (2, 1) };
    let (cw, ch) = (ww / cols, wh / rows);
    if ww as usize * wh as usize > 16777216 || cw < 10 || ch < 36 {
        return None;
    }
    let mut out = vec![0xff20252c; ww as usize * wh as usize];
    for j in 0..(cols * rows).min(pdf.count - n) {
        let mut dim = [0.; 2];
        if !pdf.load(n + j, &mut dim) {
            continue;
        }
        let s = ((cw - 8) as f32 / dim[0]).min((ch - 32) as f32 / dim[1]);
        let w = ((dim[0] * s).floor() as i32).clamp(1, cw);
        let h = ((dim[1] * s).floor() as i32).clamp(1, ch);
        let mut page = vec![u32::MAX; w as usize * h as usize];
        if pdf.paint(&mut page, w, 0, 0, s).is_none() {
            continue;
        }
        ui::overlay(&mut page, w, 0, 0, s, pdf, &notes.page(n + j), false, dark);
        let left = j % cols * cw + (cw - w) / 2;
        let top = j / cols * ch + (ch - h) / 2 + 12;
        for (y, row) in page.chunks_exact(w as usize).enumerate() {
            let i = (top as usize + y) * ww as usize + left as usize;
            out[i..i + row.len()].copy_from_slice(row)
        }
    }
    pdf.load(n, &mut [0.; 2]).then_some(out)
}
