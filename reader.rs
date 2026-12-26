// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{dialog, engine::Pdf};
use lopdf::{Dictionary, Document, Object as O, ObjectId as Id};

fn password(retry: bool) -> Option<String> {
    dialog(&[
        "--password",
        if retry {
            "Senha incorreta. Tente novamente ou cancele."
        } else {
            "Senha do documento"
        },
    ])
}
pub struct Reader {
    pub pdf: Pdf,
    pub(crate) source: Option<std::sync::Arc<crate::demand::Source>>,
    pub(crate) current: i32,
    pub count: i32,
    pub dirty: bool,
    pub rotation: i32,
    pub turn: i32,
    scratch: std::cell::RefCell<Vec<u32>>,
    pub dim: [f32; 2],
}
impl std::ops::Deref for Reader {
    type Target = Pdf;
    fn deref(&self) -> &Pdf {
        &self.pdf
    }
}
struct Widget {
    widget: Id,
    field: Id,
    name: String,
    rect: [f64; 4],
    value: String,
    button: Option<Vec<u8>>,
    editable: bool,
}
fn field_value<'a>(doc: &'a Document, d: &'a Dictionary, key: &[u8]) -> Option<&'a O> {
    d.get_deref(key, doc).ok()
}
fn widgets(pdf: &Pdf) -> Vec<Widget> {
    let doc = &pdf.doc;
    let Some(ann) = doc
        .get_dictionary(pdf.id)
        .ok()
        .and_then(|d| field_value(doc, d, b"Annots"))
        .and_then(|o| o.as_array().ok())
    else {
        return vec![];
    };
    ann.iter()
        .filter_map(|a| {
            let widget = a.as_reference().ok()?;
            let d = doc.get_dictionary(widget).ok()?;
            if d.get(b"Subtype").ok()?.as_name().ok()? != b"Widget" {
                return None;
            }
            let field = d.get(b"Parent").and_then(O::as_reference).unwrap_or(widget);
            let fd = doc.get_dictionary(field).ok()?;
            let flags = fd.get(b"Ff").and_then(O::as_i64).unwrap_or(0);
            let name = fd
                .get(b"T")
                .ok()
                .and_then(|o| lopdf::decode_text_string(o).ok())
                .unwrap_or_default();
            let v = field_value(doc, fd, b"V");
            let (value, button) = match field_value(doc, fd, b"FT")?.as_name().ok()? {
                b"Tx" if flags & 8192 == 0 => (
                    v.and_then(|o| lopdf::decode_text_string(o).ok())
                        .unwrap_or_default(),
                    None,
                ),
                b"Btn" if flags & 49152 == 0 => {
                    let on = field_value(doc, d, b"AP")
                        .and_then(|o| o.as_dict().ok())
                        .and_then(|ap| field_value(doc, ap, b"N"))
                        .and_then(|o| o.as_dict().ok())
                        .and_then(|states| {
                            states
                                .iter()
                                .find(|(k, _)| k.as_slice() != b"Off")
                                .map(|(k, _)| k.clone())
                        })
                        .unwrap_or(b"Yes".to_vec());
                    (
                        if v.and_then(|a| a.as_name().ok()) == Some(&on) {
                            "X".to_owned()
                        } else {
                            String::new()
                        },
                        Some(on),
                    )
                }
                _ => return None,
            };
            let r = field_value(doc, d, b"Rect")?.as_array().ok()?;
            let rect = r
                .iter()
                .map(|o| o.as_float().ok().map(f64::from))
                .collect::<Option<Vec<_>>>()?
                .try_into()
                .ok()?;
            Some(Widget {
                widget,
                field,
                name,
                rect,
                value,
                button,
                editable: flags & 1 == 0,
            })
        })
        .collect()
}
pub fn draw_fields(pdf: &Pdf, out: &mut [u32], p: &mut crate::vector::Paths) {
    let doc = &pdf.doc;
    if let Some(ann) = doc
        .get_dictionary(pdf.id)
        .ok()
        .and_then(|d| field_value(doc, d, b"Annots"))
        .and_then(|o| o.as_array().ok())
    {
        for o in ann {
            let Some(d) = doc.dereference(o).ok().and_then(|(_, o)| o.as_dict().ok()) else {
                continue;
            };
            if d.get(b"F").and_then(O::as_i64).unwrap_or(0) & 35 != 0 {
                continue;
            }
            let Ok(kind) = d.get(b"Subtype").and_then(O::as_name) else {
                continue;
            };
            if !matches!(
                kind,
                b"Highlight" | b"Underline" | b"StrikeOut" | b"Square" | b"Text"
            ) {
                continue;
            }
            let Some(r) = field_value(doc, d, b"Rect")
                .and_then(|o| o.as_array().ok())
                .and_then(|a| {
                    a.iter()
                        .map(|o| o.as_float().ok().map(f64::from))
                        .collect::<Option<Vec<_>>>()
                })
            else {
                continue;
            };
            if r.len() != 4 {
                continue;
            }
            let (x, y, w, h) = (r[0], r[1], r[2] - r[0], r[3] - r[1]);
            let _ = p.cmd(out, "q", &[], 0, 0, [1.; 2]);
            let rect = match kind {
                b"Underline" => [x, y, w, 1.],
                b"StrikeOut" => [x, y + h / 2., w, 1.],
                _ => [x, y, w, h],
            };
            let _ = p.cmd(out, "re", &rect, 0, 0, [1.; 2]);
            let _ = p.cmd(
                out,
                if kind == b"Square" { "S" } else { "f" },
                &[],
                0xffbd00,
                0xba6500,
                [if kind == b"Highlight" { 0.32 } else { 0.85 }, 1.],
            );
            let _ = p.cmd(out, "Q", &[], 0, 0, [1.; 2]);
        }
    }
    for f in widgets(pdf) {
        p.field(out, f.rect, &f.value)
    }
}
impl Reader {
    pub fn open(path: &str) -> Option<Self> {
        let mut cancelled = false;
        let source = crate::demand::Source::open(path, |retry| {
            let value = password(retry);
            cancelled = value.is_none();
            value
        });
        if cancelled {
            return None;
        }
        let Some((pdf, source)) = source.and_then(|src| Some((src.page(0)?, src))) else {
            dialog(&[
                "--error",
                "Não foi possível abrir sob demanda. Para leitura integral, use --compat.",
            ]);
            return None;
        };
        let mut reader = Self::from_pdf(pdf);
        reader.count = source.count;
        reader.source = Some(source.into());
        Some(reader)
    }
    pub fn compatible(path: &str) -> Option<Self> {
        let loaded = crate::protected::load(path, password, true);
        match loaded {
            Ok(Some((doc, protected, images))) => {
                let mut r = Self::from_pdf(Pdf::from_doc(doc, protected)?);
                r.pdf.images = images;
                Some(r)
            }
            Ok(None) => None,
            Err(e) => {
                dialog(&["--error", &format!("Não foi possível abrir o PDF: {e}")]);
                None
            }
        }
    }
    fn from_pdf(pdf: Pdf) -> Self {
        Self {
            source: None,
            current: 0,
            count: pdf.pages.len() as i32,
            pdf,
            dirty: false,
            rotation: 0,
            turn: 0,
            scratch: Default::default(),
            dim: [0.; 2],
        }
    }
    pub fn mode(&self) -> &str {
        if self.source.is_some() && self.pdf.protected {
            "Sob demanda • protegido"
        } else if self.source.is_some() {
            "Sob demanda"
        } else {
            "Integral"
        }
    }
    pub fn load(&mut self, n: i32, size: &mut [f32; 2]) -> bool {
        let local = if let Some(source) = &self.source {
            if !source.valid() {
                return false;
            }
            if n != self.current || self.pdf.doc.objects.is_empty() {
                self.pdf.release_page();
                let Some(pdf) = source.page(n) else {
                    return false;
                };
                self.pdf = pdf;
            }
            0
        } else {
            n
        };
        self.current = n;
        if !self.pdf.load(local, size) {
            return false;
        }
        self.dim = *size;
        self.rotation = (self.pdf.rotation + self.turn) % 360;
        if self.rotation % 180 != 0 {
            size.swap(0, 1)
        }
        true
    }
    pub fn paint(&self, out: &mut [u32], w: i32, x: i32, y: i32, s: f32) -> Option<()> {
        if self.rotation == 0 {
            return self.pdf.paint(out, w, x, y, s);
        }
        let h = out.len() as i32 / w;
        let [pw, ph] = self.dim.map(|a| (a * s).ceil() as i32);
        let (u, v, rw) = match self.rotation {
            90 => (y, ph - x - w, h),
            180 => (pw - x - w, ph - y - h, w),
            270 => (pw - y - h, x, h),
            _ => return None,
        };
        if self.rotation == 180 {
            self.pdf.paint(out, rw, u, v, s)?;
            out.reverse();
            return Some(());
        }
        let mut buf = self.scratch.borrow_mut();
        buf.resize(out.len(), u32::MAX);
        buf.fill(u32::MAX);
        self.pdf.paint(&mut buf, rw, u, v, s)?;
        for j in 0..h {
            for i in 0..w {
                out[(j * w + i) as usize] = buf[match self.rotation {
                    90 => (w - 1 - i) * h + j,
                    _ => i * h + h - 1 - j,
                } as usize];
            }
        }
        Some(())
    }
    fn change(&mut self, f: Widget, value: &str) -> Option<()> {
        if !f.editable || self.pdf.protected {
            return None;
        }
        if self.source.as_ref().is_some_and(|s| !s.valid()) {
            return None;
        }
        let doc = &mut self.pdf.doc;
        let original = [f.widget, f.field].map(|id| (id, doc.objects.get(&id).cloned()));
        let val = if let Some(on) = f.button {
            let state = match value {
                "1" => on,
                "0" => b"Off".to_vec(),
                _ => return None,
            };
            doc.get_object_mut(f.widget)
                .ok()?
                .as_dict_mut()
                .ok()?
                .set("AS", O::Name(state.clone()));
            O::Name(state)
        } else {
            doc.get_object_mut(f.widget)
                .ok()?
                .as_dict_mut()
                .ok()?
                .remove(b"AP");
            lopdf::text_string(value)
        };
        doc.get_object_mut(f.field)
            .ok()?
            .as_dict_mut()
            .ok()?
            .set("V", val);
        if let Some(source) = &mut self.source {
            if source.record(doc, f.widget, f.field).is_none() {
                for (id, o) in original {
                    if let Some(o) = o {
                        doc.objects.insert(id, o);
                    }
                }
                return None;
            }
        } else if let Ok(root) = doc.trailer.get(b"Root").and_then(O::as_reference) {
            let form = doc
                .get_dictionary(root)
                .ok()?
                .get(b"AcroForm")
                .ok()
                .and_then(|o| o.as_reference().ok());
            if let Some(id) = form {
                doc.get_object_mut(id)
                    .ok()?
                    .as_dict_mut()
                    .ok()?
                    .set("NeedAppearances", true);
            } else if let Ok(d) = doc
                .get_object_mut(root)
                .and_then(O::as_dict_mut)
                .and_then(|d| d.get_mut(b"AcroForm"))
                .and_then(O::as_dict_mut)
            {
                d.set("NeedAppearances", true);
            }
        }
        self.dirty = true;
        Some(())
    }
    pub fn edit(&mut self) {
        if self.pdf.protected {
            dialog(&["--msgbox", "PDF protegido aberto somente para leitura."]);
            return;
        }
        let fields = widgets(&self.pdf);
        if !fields.iter().any(|f| f.editable) {
            dialog(&["--msgbox", "Nenhum campo editável nesta página."]);
            return;
        }
        let mut changed = false;
        for f in fields.into_iter().filter(|f| f.editable) {
            let suffix = if f.button.is_some() {
                " (1 marcar, 0 desmarcar)"
            } else {
                ""
            };
            if let Some(v) = crate::dialog_raw(&[
                "--inputbox",
                &format!("Campo {}{} — cancelar para pular", f.name, suffix),
                if f.button.is_some() {
                    if f.value.is_empty() {
                        "0"
                    } else {
                        "1"
                    }
                } else {
                    &f.value
                },
            ]) {
                changed |= self.change(f, &v).is_some()
            }
        }
        dialog(&[
            "--msgbox",
            if changed {
                "Use F3 para criar uma cópia."
            } else {
                "Nenhum campo alterado."
            },
        ]);
    }
    fn write(&mut self, path: &str) -> std::io::Result<()> {
        if self.pdf.protected || !self.dirty {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        if let Some(source) = &self.source {
            source.save_copy(path)?;
            self.dirty = false;
            return Ok(());
        }
        if let Some(index) = &self.pdf.images {
            index.restore(&mut self.pdf.doc)?;
            self.pdf.images = None;
        }
        crate::save::publish(path, |file| self.pdf.doc.save_to(file).map(|_| ()))?;
        self.dirty = false;
        Ok(())
    }
    pub fn save(&mut self) {
        if self.dirty {
            if let Some(v) = dialog(&["--getsavefilename", ".", "*.pdf"]) {
                if self.write(&v).is_err() {
                    dialog(&["--error", "Não foi possível salvar. Use um nome novo."]);
                }
            }
        }
    }
}

#[cfg(test)]
mod regression {
    use super::*;
    use lopdf::{dictionary, Stream};
    #[test]
    fn positions_rotation_links_and_recovery() {
        let mut doc = Document::new();
        let pages = doc.new_object_id();
        let stream = doc.add_object(Stream::new(
            dictionary! {},
            b"0 1 1 0 k BT /F 18 Tf 60 700 Td (Teste) Tj 0 -500 Td (Teste) Tj ET".to_vec(),
        ));
        let bad = doc.add_object(Stream::new(dictionary! {}, b"1 bogus".to_vec()));
        let second = doc.add_object(dictionary! {"Type"=>"Page","Parent"=>pages,"Contents"=>bad});
        let link=doc.add_object(dictionary!{"Type"=>"Annot","Subtype"=>"Link","Rect"=>vec![50.into(),690.into(),150.into(),730.into()],"Dest"=>vec![second.into(),"Fit".into()]});
        let first=doc.add_object(dictionary!{"Type"=>"Page","Parent"=>pages,"Contents"=>stream,"Annots"=>vec![link.into()],"Resources"=>dictionary!{"Font"=>dictionary!{"F"=>dictionary!{"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica","Encoding"=>"WinAnsiEncoding"}}}});
        doc.objects.insert(pages,dictionary!{"Type"=>"Pages","Kids"=>vec![first.into(),second.into()],"Count"=>2,"MediaBox"=>vec![0.into(),0.into(),600.into(),800.into()]}.into());
        let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
        doc.trailer.set("Root", root);
        let mut r = Reader::from_pdf(Pdf::from_doc(doc, false).unwrap());
        let mut size = [0.; 2];
        assert!(r.load(0, &mut size));
        let layout = r.layout().unwrap();
        let (next, marks) = layout.find("teste", 0).unwrap();
        assert_eq!(marks.len(), 5);
        assert_eq!(marks[0][0], 60.);
        assert!(layout.find("teste", next).unwrap().1[0][1] > 570.);
        assert_eq!(r.link([70., 100.]), Some(1));
        r.turn = 90;
        assert!(r.load(0, &mut size));
        assert_eq!(size, [800., 600.]);
        assert!(!r.load(1, &mut size));
        assert!(r.load(0, &mut size));
    }
}
