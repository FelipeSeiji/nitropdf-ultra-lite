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
