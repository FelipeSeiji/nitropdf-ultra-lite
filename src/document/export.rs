// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{dialog, personal::Notes, reader::Reader, save::publish};
use lopdf::{dictionary, Document, Object as O};
use std::{
    io::{self, Error, Result},
    os::fd::AsRawFd,
};
fn invalid() -> Error {
    Error::new(io::ErrorKind::InvalidData, "Página ou intervalo inválido")
}
pub fn run(pdf: &Reader, notes: &mut Notes, import: bool, n: i32) -> Result<()> {
    if import {
        return notes.transfer(true);
    }
    let Some(kind) = dialog(&[
        "--menu",
        "Exportar uma cópia",
        "1",
        "PNG da página",
        "2",
        "JPEG da página",
        "3",
        "Extrair páginas",
        "4",
        "PDF com notas e destaques",
        "5",
        "Arquivo de notas",
    ]) else {
        return Ok(());
    };
    if kind == "5" {
        return notes.transfer(false);
    }
    if pdf.protected || pdf.dirty {
        return Err(Error::other(
            "Salve e reabra uma cópia sem proteção antes de exportar.",
        ));
    }
    let name = match kind.as_str() {
        "1" => "pagina.png",
        "2" => "pagina.jpg",
        "3" => "paginas.pdf",
        "4" => "anotado.pdf",
        _ => return Ok(()),
    };
    let Some(path) = dialog(&["--getsavefilename", name]) else {
        return Ok(());
    };
    if kind == "1" || kind == "2" {
        return image(pdf, &path, kind == "2");
    }
    let file = pdf
        .saved
        .as_ref()
        .or(pdf.original.as_ref())
        .ok_or_else(invalid)?;
    let mut doc = Document::load_from(file.checked()?).map_err(Error::other)?;
    if kind == "3" {
        let Some(raw) = dialog(&[
            "--inputbox",
            "Páginas na ordem original, por exemplo 1-3,5",
            &(n + 1).to_string(),
        ]) else {
            return Ok(());
        };
        extract(&mut doc, &raw)?
    } else {
        notes.refresh()?;
        embed(&mut doc, notes)?
    }
    file.checked()?;
    publish(&path, |f| doc.save_to(f).map(|_| ()))
}
fn extract(doc: &mut Document, raw: &str) -> Result<()> {
    let count = doc.get_pages().len() as i32;
    if !crate::files::pages(raw, count) {
        return Err(invalid());
    }
    let mut keep = vec![false; count as usize + 1];
    for part in raw.split(',') {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        keep[a.parse::<usize>().unwrap()..=b.parse::<usize>().unwrap()].fill(true)
    }
    let removed = doc
        .get_pages()
        .into_iter()
        .filter(|(i, _)| !keep[*i as usize])
        .map(|(_, id)| id)
        .collect::<std::collections::HashSet<_>>();
    for obj in doc.objects.values_mut() {
        if let Ok(d) = obj.as_dict_mut() {
            for key in [b"Dest".as_slice(), b"D", b"OpenAction"] {
                if d.get(key)
                    .ok()
                    .and_then(|o| o.as_array().ok())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_reference().ok())
                    .is_some_and(|id| removed.contains(&id))
                {
                    d.remove(key);
                    if key == b"D" && d.get(b"S").and_then(|v| v.as_name()).ok() == Some(b"GoTo") {
                        d.remove(b"S");
                    }
                }
            }
        }
    }
    doc.delete_pages(
        &(1..=count as u32)
            .filter(|&i| !keep[i as usize])
            .collect::<Vec<_>>(),
    );
    doc.prune_objects();
    Ok(())
}
fn embed(doc: &mut Document, notes: &Notes) -> Result<()> {
    let pages = doc.get_pages();
    for item in &notes.items {
        let id = *pages.get(&(item.page as u32 + 1)).ok_or_else(invalid)?;
        let bounds = crate::engine::inherited(doc, id, b"CropBox")
            .or_else(|| crate::engine::inherited(doc, id, b"MediaBox"))
            .and_then(|v| v.as_array().ok())
            .ok_or_else(invalid)?;
        let f = |i: usize| {
            bounds
                .get(i)
                .and_then(|v| v.as_float().ok())
                .ok_or_else(invalid)
        };
        let (x, y) = (f(0)?, f(3)?);
        let mut list = match doc.get_dictionary(id).map_err(Error::other)?.get(b"Annots") {
            Ok(v) => doc
                .dereference(v)
                .map_err(Error::other)?
                .1
                .as_array()
                .map_err(Error::other)?
                .clone(),
            Err(_) => vec![],
        };
        let mut data = vec![254, 255];
        data.extend(item.label.encode_utf16().flat_map(u16::to_be_bytes));
        let mut a = dictionary! {"Type"=>"Annot","Contents"=>O::string_literal(data),"F"=>4,"C"=>vec![1.into(),1.into(),0.into()]};
        let mut rect = [x + 12., y - 36., x + 36., y - 12.];
        if item.rects.is_empty() {
            a.set("Subtype", "Text")
        } else {
            a.set("Subtype", "Highlight");
            let mut quads = Vec::<O>::new();
            rect = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for &[l, t, r, b] in &item.rects {
                let (l, t, r, b) = (x + l, y - t, x + r, y - b);
                quads.extend([l, t, r, t, l, b, r, b].map(O::from));
                rect = [
                    rect[0].min(l),
                    rect[1].min(b),
                    rect[2].max(r),
                    rect[3].max(t),
                ]
            }
            a.set("QuadPoints", quads)
        }
        a.set("Rect", rect.map(O::from).to_vec());
        list.push(doc.add_object(a).into());
        doc.get_dictionary_mut(id)
            .map_err(Error::other)?
            .set("Annots", list)
    }
    Ok(())
}
fn image(pdf: &Reader, path: &str, jpg: bool) -> Result<()> {
    let [a, b] = if pdf.rotation % 180 == 0 {
        pdf.dim
    } else {
        [pdf.dim[1], pdf.dim[0]]
    };
    let s = 2f32.min(4800. / a.max(b));
    let (w, h) = ((a * s).ceil() as i32, (b * s).ceil() as i32);
    if w <= 0 || h <= 0 {
        return Err(invalid());
    }
    let mut buf = vec![u32::MAX; (w * h) as usize];
    pdf.paint(&mut buf, w, 0, 0, s).ok_or_else(invalid)?;
    let rgb = buf
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
        .collect::<Vec<_>>();
    extern "C" {
        fn encode(fd: i32, data: *const u8, w: i32, h: i32, jpg: i32) -> i32;
    }
    publish(path, |f| {
        if unsafe { encode(f.as_raw_fd(), rgb.as_ptr(), w, h, jpg as i32) } == 1 {
            Ok(())
        } else {
            Err(Error::other("Falha no codificador de imagem"))
        }
    })
}
#[test]
fn removed_target() {
    let mut doc = Document::load("fixtures/links.pdf").unwrap();
    extract(&mut doc, "2").unwrap();
    assert_eq!(doc.get_pages().len(), 1);
    assert!(!doc.get_dictionary((5, 0)).unwrap().has(b"Dest"))
}
#[test]
fn range_validation() {
    let mut doc = Document::load("fixtures/links.pdf").unwrap();
    assert!(extract(&mut doc, "3").is_err());
    assert_eq!(doc.get_pages().len(), 2)
}
#[test]
fn preserve_annots() {
    let mut doc = Document::load("fixtures/links.pdf").unwrap();
    let mut n = Notes::default();
    n.add(1, 104, "Abc", &[[10., 12., 20., 15.]]);
    embed(&mut doc, &n).unwrap();
    let a = doc
        .get_dictionary((4, 0))
        .unwrap()
        .get(b"Annots")
        .unwrap()
        .as_array()
        .unwrap();
    assert_eq!(a.len(), 2);
    let ann = doc.dereference(&a[1]).unwrap().1.as_dict().unwrap();
    let quads = ann.get(b"QuadPoints").unwrap().as_array().unwrap();
    assert_eq!(quads[1].as_float().unwrap(), 52.);
    assert_eq!(quads[7].as_float().unwrap(), 49.)
}
