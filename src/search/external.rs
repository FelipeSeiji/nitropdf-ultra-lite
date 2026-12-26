// SPDX-License-Identifier: AGPL-3.0-or-later
//! Opt-in helpers. Send a verified file through stdin, never the user path or password.
use crate::{files::Identity, text::Layout};
use std::process::Command;
pub fn raster(
    file: &Identity,
    n: i32,
    out: &mut [u32],
    w: i32,
    x: i32,
    y: i32,
    s: f32,
) -> Option<()> {
    let h = out.len() as i32 / w;
    if h == 0 {
        return Some(());
    }
    let page = (n + 1).to_string();
    let result = Command::new("pdftoppm")
        .args([
            "-singlefile",
            "-cropbox",
            "-f",
            &page,
            "-l",
            &page,
            "-r",
            &(72. * s).to_string(),
            "-x",
            &x.max(0).to_string(),
            "-y",
            &y.max(0).to_string(),
            "-W",
            &w.to_string(),
            "-H",
            &h.to_string(),
            "-",
        ])
        .stdin(file.checked().ok()?)
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    ppm(&result.stdout, out, w as usize)
}
fn ppm(data: &[u8], out: &mut [u32], stride: usize) -> Option<()> {
    let mut parts = data.splitn(4, |v| *v == 10);
    if parts.next()? != b"P6" {
        return None;
    }
    let mut dim = std::str::from_utf8(parts.next()?).ok()?.split_whitespace();
    let w = dim.next()?.parse::<usize>().ok()?;
    let h = dim.next()?.parse::<usize>().ok()?;
    if parts.next()? != b"255" || w == 0 || w > stride || h > out.len() / stride {
        return None;
    }
    let pixels = parts.next()?;
    if pixels.len() != 3 * w * h {
        return None;
    }
    for (r, row) in pixels.chunks_exact(3 * w).enumerate() {
        for (dst, p) in out[r * stride..].iter_mut().zip(row.chunks_exact(3)) {
            *dst = u32::from_be_bytes([255, p[0], p[1], p[2]])
        }
    }
    Some(())
}
pub fn layout(file: &Identity, n: i32) -> Option<Layout> {
    let p = (n + 1).to_string();
    let data = Command::new("pdftotext")
        .args(["-raw", "-bbox", "-cropbox", "-f", &p, "-l", &p, "-", "-"])
        .stdin(file.checked().ok()?)
        .output()
        .ok()?;
    if !data.status.success() {
        return None;
    }
    let mut l = Layout::default();
    for line in std::str::from_utf8(&data.stdout)
        .ok()?
        .lines()
        .map(str::trim)
        .filter(|s| s.starts_with("<word "))
    {
        let field = |attr: &str| {
            line.split_once(attr)?
                .1
                .split('"')
                .next()?
                .parse::<f32>()
                .ok()
        };
        let r = [
            field("xMin=\"")?,
            field("yMin=\"")?,
            field("xMax=\"")?,
            field("yMax=\"")?,
        ];
        let word = line
            .split_once('>')?
            .1
            .split_once("</word>")?
            .0
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&amp;", "&");
        l.word_box(&word, r);
    }
    l.columns();
    Some(l)
}
pub fn ocr(
    pdf: &crate::reader::Reader,
    lang: &str,
    cancel: &std::sync::atomic::AtomicBool,
    region: Option<[f32; 4]>,
) -> Option<Layout> {
    use std::io::Write;
    use std::process::Stdio;
    let [a, b] = pdf.dim;
    let [left, top, right, bottom] = region.unwrap_or([0., 0., a, b]);
    let (left, top) = (left.max(0.), top.max(0.));
    let (a, b) = (right.min(a) - left, bottom.min(b) - top);
    if !(a > 0. && b > 0.) {
        return None;
    }
    let s = (3000. / a.max(b)).min(3.);
    let (w, h) = ((a * s).ceil() as usize, (b * s).ceil() as usize);
    let mut gray = Vec::with_capacity(w * h);
    let mut pixels = vec![u32::MAX; w * 96];
    for y in (0..h).step_by(96) {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return None;
        }
        let band = &mut pixels[..w * (h - y).min(96)];
        band.fill(u32::MAX);
        pdf.raw(
            band,
            w as i32,
            (left * s) as i32,
            (top * s) as i32 + y as i32,
            s,
        )?;
        gray.extend(
            band.iter().map(|p| {
                (((p >> 16 & 255) * 77 + (p >> 8 & 255) * 150 + (p & 255) * 29) >> 8) as u8
            }),
        );
    }
    if !lang
        .chars()
        .all(|c| c.is_ascii_alphabetic() || c == '+' || c == '_')
    {
        return None;
    }
    let mut child = Command::new("tesseract")
        .args(["stdin", "stdout", "-l", &lang, "tsv"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut input = child.stdin.take()?;
    let writer = std::thread::spawn(move || -> std::io::Result<()> {
        write!(input, "P5\n{w} {h}\n255\n")?;
        input.write_all(&gray)
    });
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        use std::io::Read;
        let mut data = vec![];
        stdout.read_to_end(&mut data).map(|_| data)
    });
    let status = loop {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        if let Some(v) = child.try_wait().ok()? {
            break v;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    };
    writer.join().ok()?.ok()?;
    if !status.success() {
        return None;
    }
    let data = reader.join().ok()?.ok()?;
    let mut l = Layout::default();
    for line in std::str::from_utf8(&data)
        .ok()?
        .lines()
        .filter(|l| l.starts_with("5\t"))
    {
        let f = line.splitn(12, '\t').collect::<Vec<_>>();
        let num = |i: usize| Some(f.get(i)?.parse::<f32>().ok()? / s);
        let (x, y) = (left + num(6)?, top + num(7)?);
        l.word_box(f.get(11)?, [x, y, x + num(8)?, y + num(9)?]);
    }
    (!l.text.is_empty()).then_some(l)
}
#[test]
fn ppm_color() {
    let mut p = [0; 2];
    ppm(b"P6\n1 1\n255\n\x01\x02\x03", &mut p, 2).unwrap();
    assert_eq!(p, [0xff010203, 0]);
}
#[test]
fn truncated() {
    assert!(ppm(b"P6\n1 1\n255\n\x01", &mut [0], 1).is_none())
}
