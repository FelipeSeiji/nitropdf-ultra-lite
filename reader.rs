// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{dialog, engine::Pdf};
use lopdf::{Dictionary, Document, Object as O, ObjectId as Id};
use std::os::unix::fs::OpenOptionsExt;
pub struct Reader {
    pub pdf: Pdf,
    pub count: i32,
    pub dirty: bool,
    rotation: i32,
    dim: [f32; 2],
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
        let loaded = crate::protected::load(
            path,
            |retry| {
                dialog(&[
                    "--password",
                    if retry {
                        "Senha incorreta. Tente novamente ou cancele."
                    } else {
                        "Senha do documento"
                    },
                ])
            },
            true,
        );
        match loaded {
            Ok(Some((doc, protected, images))) => {
                let mut r = Self::from_doc(doc, protected)?;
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
    fn from_doc(doc: Document, protected: bool) -> Option<Self> {
        let pdf = Pdf::from_doc(doc, protected)?;
        Some(Self {
            count: pdf.pages.len() as i32,
            pdf,
            dirty: false,
            rotation: 0,
            dim: [0.; 2],
        })
    }
    pub fn mode(&self) -> &str {
        "Rust"
    }
    pub fn load(&mut self, n: i32, size: &mut [f32; 2]) -> bool {
        if !self.pdf.load(n, size) {
            return false;
        }
        self.dim = *size;
        self.rotation = self.pdf.rotation;
        if self.rotation % 180 != 0 {
            size.swap(0, 1)
        }
        true
    }
    pub fn paint(&self, out: &mut [u32], w: i32, x: i32, y: i32, s: f32, gray: bool) -> Option<()> {
        if self.rotation == 0 {
            return self.pdf.paint(out, w, x, y, s, gray);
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
            self.pdf.paint(out, rw, u, v, s, gray)?;
            out.reverse();
            return Some(());
        }
        let mut buf = vec![u32::MAX; out.len()];
        self.pdf.paint(&mut buf, rw, u, v, s, gray)?;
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
        let doc = &mut self.pdf.doc;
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
        if let Ok(root) = doc.trailer.get(b"Root").and_then(O::as_reference) {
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
        let mut changed = false;
        for f in widgets(&self.pdf).into_iter().filter(|f| f.editable) {
            let suffix = if f.button.is_some() {
                " (1 marcar, 0 desmarcar)"
            } else {
                ""
            };
            if let Some(v) = dialog(&[
                "--inputbox",
                &format!("Campo {}{} — cancelar para pular", f.name, suffix),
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
        if let Some(index) = &self.pdf.images {
            index.restore(&mut self.pdf.doc)?;
            self.pdf.images = None;
        }
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(path)?;
        self.pdf.doc.save_to(&mut file)?;
        file.sync_all()?;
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
mod tests {
    use super::*;
    fn raster(r: &mut Reader) -> Vec<u32> {
        let mut size = [0., 0.];
        assert!(r.load(0, &mut size));
        let mut out = vec![u32::MAX; 400 * 240];
        r.paint(&mut out, 400, 0, 0, 1., false).unwrap();
        out
    }
    #[test]
    fn cid() {
        let mut r = Reader::open("cid.pdf").unwrap();
        assert!(raster(&mut r).iter().filter(|v| (**v & 255) < 200).count() > 250);
        assert!(r.find(0, "Пример", &mut [0., 0.]));
    }
    #[test]
    fn form() {
        let mut r = Reader::open("campos.pdf").unwrap();
        assert!(r.load(0, &mut [0., 0.]));
        let field = widgets(&r).pop().unwrap();
        r.change(field, "Alteração 42").unwrap();
        let path = std::env::temp_dir().join(format!("nitropdf-{}-form.pdf", std::process::id()));
        let name = path.to_str().unwrap();
        r.write(name).unwrap();
        r.dirty = true;
        assert!(r.write(name).is_err());
        let saved = Reader::open(name).unwrap();
        assert_eq!(widgets(&saved)[0].value, "Alteração 42");
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn password() {
        let mut tries = 0;
        let (doc, protected) = crate::protected::read("protegido.pdf", |retry| {
            tries += 1;
            assert_eq!(retry, tries == 2);
            Some(if retry { "amostra" } else { "incorreta" }.to_owned())
        })
        .unwrap()
        .unwrap();
        assert_eq!(tries, 2);
        assert!(protected);
        let mut r = Reader::from_doc(doc, protected).unwrap();
        assert_eq!(r.count, 6);
        assert!(raster(&mut r).iter().any(|v| *v & 255 < 200));
        assert!(r.load(5, &mut [0., 0.]));
        r.dirty = true;
        assert_eq!(
            r.write("nao-gravar.pdf").unwrap_err().kind(),
            std::io::ErrorKind::PermissionDenied
        );
    }
    #[test]
    fn cancel() {
        assert!(crate::protected::read("protegido.pdf", |_| None)
            .unwrap()
            .is_none());
    }
    #[test]
    fn ordinary() {
        let (_, p) = crate::protected::read("vetores.pdf", |_| panic!())
            .unwrap()
            .unwrap();
        assert!(!p);
    }
    #[test]
    fn deferred_jpeg_and_save() {
        let mut r = Reader::open("jpeg.pdf").unwrap();
        assert!(r.images.is_some());
        assert!(r.load(0, &mut [0., 0.]));
        let mut pixels = vec![u32::MAX; 300 * 400];
        r.paint(&mut pixels, 300, 0, 0, 0.5, false).unwrap();
        assert_ne!(pixels[0], pixels[399 * 300]);
        assert_eq!(
            r.doc
                .objects
                .values()
                .filter_map(|o| o.as_stream().ok())
                .filter(|s| s.content.is_empty())
                .count(),
            6
        );
        let name = std::env::temp_dir().join(format!("nitro-jpeg-{}.pdf", std::process::id()));
        r.dirty = true;
        r.write(name.to_str().unwrap()).unwrap();
        let original = Document::load("jpeg.pdf").unwrap();
        let saved = Document::load(&name).unwrap();
        std::fs::remove_file(name).unwrap();
        for (id, obj) in original.objects {
            if let Ok(s) = obj.as_stream() {
                assert_eq!(
                    saved.get_object(id).unwrap().as_stream().unwrap().content,
                    s.content
                )
            }
        }
    }
}
