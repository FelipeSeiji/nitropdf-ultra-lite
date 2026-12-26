// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use std::{fs, io::Write, rc::Rc};
use text::Layout;
struct Temp(std::path::PathBuf);
impl Temp {
    fn new(id: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("nitro-{id}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
    fn file(&self) -> String {
        self.0.join("sample.pdf").to_str().unwrap().into()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn file_replacement() {
    let d = Temp::new("replacement");
    let p = d.file();
    fs::write(&p, "A").unwrap();
    let id = files::Identity::read(&p).unwrap();
    fs::rename(&p, d.0.join("old")).unwrap();
    fs::write(&p, "B").unwrap();
    assert!(id.checked().is_err());
}
#[test]
fn file_modified() {
    let d = Temp::new("modified");
    let p = d.file();
    fs::write(&p, "A").unwrap();
    let id = files::Identity::read(&p).unwrap();
    fs::write(&p, "altered").unwrap();
    assert!(id.checked().is_err());
}
#[test]
fn keep_original() {
    let d = Temp::new("save");
    let p = d.file();
    fs::write(&p, "A").unwrap();
    assert!(save::publish(&p, |f| f.write_all(b"B")).is_err());
    assert_eq!(fs::read(&p).unwrap(), b"A");
    assert_eq!(fs::read_dir(&d.0).unwrap().count(), 1)
}
#[test]
fn private_copy() {
    use std::os::unix::fs::PermissionsExt;
    let d = Temp::new("private");
    let p = d.file();
    save::publish(&p, |f| f.write_all(b"ok")).unwrap();
    assert_eq!(
        fs::metadata(&p).unwrap().permissions().mode() & 0o777,
        0o600
    );
}
#[test]
fn valid_print_ranges() {
    for p in ["1", "2,4-8", "1-9", "9"] {
        assert!(files::pages(p, 9))
    }
}
#[test]
fn invalid_print_ranges() {
    for p in [
        "",
        "0",
        "-1",
        "2-1",
        "1,",
        "1--2",
        "4-10",
        "1 2",
        "1-999999999999999",
    ] {
        assert!(!files::pages(p, 9))
    }
}
#[test]
fn old_history() {
    assert_eq!(
        ui::parse_pos("1 12 9 96", 2),
        Some([1, 12, 9, 96, 0, 0, 0, 0, 0, 0])
    );
}
#[test]
fn invalid_history() {
    for p in ["2 0 0 96", "0 0 0 5", "0 0 0 96 75 1 0 0 0 1", "1 2"] {
        assert_eq!(ui::parse_pos(p, 2), None)
    }
}
#[test]
fn history_roundtrip() {
    let d = Temp::new("history");
    let p = Some(d.0.join("hist"));
    let state = [4, 10, 20, 192, 90, 1, 1, 1, 0, 1];
    ui::write_pos(&p, state);
    assert_eq!(ui::read_pos(&p, 6), Some(state));
}
#[test]
fn note_roundtrip() {
    let d = Temp::new("notes");
    let p = Some(d.0.join("hist"));
    let mut n = personal::Notes::open(&p);
    n.add(0, 109, "", &[]);
    n.add(1, 104, "seleção", &[[1., 2., 3., 4.]]);
    let n = personal::Notes::open(&p);
    assert_eq!(n.count(0), 1);
    assert_eq!(n.page(1), vec![[1., 2., 3., 4.]]);
}
#[test]
fn zoom_point() {
    assert_eq!(zoom_anchor(40, 80, 800, 800, 800, 2.), 160);
    assert_eq!(zoom_anchor(0, 400, 800, 600, 800, 2.), 200)
}
#[test]
fn thumbnail_hits() {
    assert_eq!(views::index(900, 600, 3, 3, [780, 510]), 8);
    assert_eq!(views::index(900, 600, 2, 1, [500, 30]), 1)
}
#[test]
fn rotations() {
    for r in [0, 90, 180, 270] {
        let dim = [400., 650.];
        let p = [24., 62.];
        let q = text::rotate(p, dim, r);
        assert_eq!(
            text::rotate(
                q,
                if r % 180 == 0 { dim } else { [650., 400.] },
                (360 - r) % 360
            ),
            p
        )
    }
}
fn layout() -> Layout {
    let mut l = Layout::default();
    l.word_box("Ação", [0., 10., 40., 20.]);
    l.word_box("ação", [50., 10., 90., 20.]);
    l
}
#[test]
fn accent_search() {
    let l = layout();
    assert_eq!(l.occurrences("ACAO", true).len(), 2);
    assert_eq!(l.occurrences("acao", false).len(), 0);
    assert_eq!(l.occurrences("Ação", false)[1][0][0], 50.)
}
#[test]
fn exact_word() {
    assert_eq!(layout().word([25., 15.]).unwrap().0, "Ação");
    assert!(layout().word([98., 20.]).is_none())
}
#[test]
fn partial_pages() {
    assert_eq!(layout().edge([25., 15.], true).unwrap().0, "ão ação");
    assert_eq!(layout().edge([65., 15.], false).unwrap().0, "Ação aç")
}
#[test]
fn columns() {
    let mut l = Layout::default();
    for i in 0..3 {
        let y = i as f32 * 20.;
        l.push("a", [5., y, 15., y + 10.]);
        l.push("b", [150., y, 160., y + 10.]);
    }
    l.columns();
    assert_eq!(l.text, "a\na\na\nb\nb\nb")
}
#[test]
fn cache_budget() {
    let mut c = cache::Cache::new(3);
    c.insert(1, Rc::new(2), 4);
    assert!(c.get(&1).is_none());
    c.insert(1, Rc::new(3), 3);
    c.insert(1, Rc::new(4), 2);
    c.insert(2, Rc::new(5), 1);
    assert_eq!(*c.get(&1).unwrap(), 4)
}
#[test]
fn empty_terms() {
    assert!(layout().occurrences("", false).is_empty());
    assert!(layout().occurrences("\u{301}", true).is_empty())
}
#[test]
fn concurrent_notes() {
    let d = Temp::new("merge");
    let path = Some(d.0.join("doc"));
    let mut a = personal::Notes::open(&path);
    let mut b = personal::Notes::open(&path);
    a.add(0, 109, "", &[]);
    b.add(1, 109, "", &[]);
    let c = personal::Notes::open(&path);
    assert_eq!((c.count(0), c.count(1)), (1, 1))
}
#[test]
fn undo_keeps_other_window() {
    let d = Temp::new("undo");
    let p = Some(d.0.join("doc"));
    let mut a = personal::Notes::open(&p);
    let mut b = personal::Notes::open(&p);
    a.add(0, 109, "", &[]);
    b.add(0, 109, "", &[]);
    a.undo(false);
    assert_eq!(a.count(0), 1);
    a.undo(true);
    assert_eq!(personal::Notes::open(&p).count(0), 2)
}
#[test]
fn undo_branches() {
    let mut a = personal::Notes::default();
    a.add(0, 109, "", &[]);
    a.undo(false);
    a.add(1, 109, "", &[]);
    a.undo(true);
    assert_eq!(a.count(0), 0)
}
#[test]
fn old_notes() {
    let d = Temp::new("legacy");
    let p = Some(d.0.join("doc"));
    fs::write(d.0.join("doc.notes"), "0\tCafé\t1,2,3,4\n").unwrap();
    let mut n = personal::Notes::open(&p);
    n.add(1, 109, "", &[]);
    let n = personal::Notes::open(&p);
    assert_eq!(n.page(0), [[1., 2., 3., 4.]]);
    assert_eq!(n.items[0].label, "Café")
}
#[test]
fn history_after_rename() {
    let d = Temp::new("move");
    let p = d.file();
    fs::write(&p, "A").unwrap();
    if fs::metadata(&p).unwrap().created().is_ok() {
        let a = ui::history(&p);
        let q = format!("{p}.pdf");
        fs::rename(p, &q).unwrap();
        assert_eq!(a, ui::history(&q))
    }
}
#[test]
fn concurrent_writers() {
    let d = Temp::new("writers");
    let p = Some(d.0.join("doc"));
    std::thread::scope(|scope| {
        for i in 0..8 {
            let p = &p;
            scope.spawn(move || personal::Notes::open(p).add(i, 109, "", &[]));
        }
    });
    assert_eq!(personal::Notes::open(&p).items.len(), 8)
}
#[test]
fn sepia_white() {
    let mut data = [0xffffffff];
    commands::sepia(&mut data);
    assert_eq!(data, [0xfff9edcf])
}
#[test]
fn sepia_black() {
    let mut data = [0xff000000];
    commands::sepia(&mut data);
    assert_eq!(data, [0xff000000])
}
#[test]
fn repeated_hits() {
    let mut l = Layout::default();
    l.push("café CAFÉ café", [1., 2., 3., 4.]);
    assert_eq!(l.hits("cafe", true), 3);
    assert_eq!(l.hits("cafe", false), 0)
}
#[test]
fn empty_hit_count() {
    assert_eq!(Layout::default().hits("", false), 0)
}
#[test]
fn cached_ocr() {
    let mut s = search::Search::default();
    let mut l = Layout::default();
    l.push("OCR", [0., 1., 2., 3.]);
    s.install(0, l.clone());
    s.install(1, l);
    s.reset();
    assert!(!s.busy());
    assert!(s.term.is_empty())
}
fn render(name: &str) -> Vec<u32> {
    let mut p = reader::Reader::open(&format!("fixtures/{name}.pdf")).unwrap();
    assert!(p.load(0, &mut [0.; 2]));
    assert!(!p.external);
    let mut v = vec![u32::MAX; 64 * 64];
    p.paint(&mut v, 64, 0, 0, 1.).unwrap();
    v
}
#[test]
fn monochrome() {
    let v = render("mono");
    assert_eq!((v[0], v[63]), (0xff000000, u32::MAX))
}
#[test]
fn indexed_rgb() {
    let v = render("indexed");
    assert_eq!((v[0], v[63]), (0xff00ff00, 0xffff0000))
}
#[test]
fn jpeg2000() {
    let v = render("jpx");
    assert_ne!(v[0], v[63 * 64])
}
#[test]
fn cmyk_jpeg() {
    let v = render("cmyk");
    assert!(
        v[0] & 0xff0000 > 0xe00000 && v[0] & 65535 < 0x1010,
        "{:08x}",
        v[0]
    )
}
#[test]
fn fax_g3() {
    let v = render("fax");
    assert_eq!((v[0], v[63]), (u32::MAX, 0xff000000))
}
#[test]
fn fax_g4() {
    let v = render("group4");
    assert_eq!((v[0], v[63]), (0xff000000, u32::MAX))
}
#[test]
fn linear_gradient() {
    let v = render("grad2");
    assert!(v[0] & 255 > 250 && v[63] & 255 < 5)
}
#[test]
fn radial_gradient() {
    let v = render("grad3");
    assert!(v[32 * 64 + 32] & 255 > 240 && v[0] & 255 == 0)
}
#[test]
fn vertical_text() {
    let v = render("affine");
    assert!(v.iter().filter(|&&c| c != u32::MAX).count() > 25)
}
#[test]
fn vertical_layout() {
    let mut p = reader::Reader::open("fixtures/affine.pdf").unwrap();
    assert!(p.load(0, &mut [0.; 2]));
    let l = p.layout().unwrap();
    let r = l.all();
    assert!(r[0][1] > r[2][1]);
}
#[test]
fn interrupted_save() {
    let d = Temp::new("pending");
    let p = Some(d.0.join("doc"));
    fs::write(d.0.join("doc.ready"), "@15\t0\tRestaurar\n").unwrap();
    let a = personal::Notes::open(&p);
    assert_eq!(a.count(0), 1);
    assert!(d.0.join("doc.notes").exists())
}
#[test]
fn interrupted_write() {
    let d = Temp::new("incomplete");
    let p = Some(d.0.join("doc"));
    let mut n = personal::Notes::open(&p);
    n.add(0, 109, "", &[]);
    fs::write(d.0.join("doc.writing"), "invalid").unwrap();
    let mut n = personal::Notes::open(&p);
    n.add(1, 109, "", &[]);
    assert_eq!(n.items.len(), 2)
}
#[test]
fn glyph_clip() {
    let v = render("clip");
    assert!(v.contains(&0xffff0000));
    assert_eq!(v[0], u32::MAX)
}
#[test]
fn prefer_unicode() {
    let mut p = reader::Reader::open("fixtures/unicode.pdf").unwrap();
    assert!(p.load(0, &mut [0.; 2]));
    assert_eq!(p.layout().unwrap().text, "Ω")
}
#[test]
fn stencil_ink() {
    let v = render("stencil");
    assert_eq!((v[0], v[63]), (u32::MAX, 0xffff0000))
}
