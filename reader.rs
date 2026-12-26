// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::{dialog, engine::Pdf};
use lopdf::{Dictionary, Document, Object as O, ObjectId as Id};
use std::os::unix::fs::OpenOptionsExt;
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
    source: Option<crate::demand::Source>,
    current: i32,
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
        reader.source = Some(source);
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
            if n != self.current {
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
        self.rotation = self.pdf.rotation;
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
        let mut buf = vec![u32::MAX; out.len()];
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
        if let Some(source) = &mut self.source {
            source.record(doc, f.widget, f.field)?;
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
    pub fn find_lowercase(&self, i: i32, term: &str, xy: &mut [f32; 2]) -> Option<bool> {
        let Some(source) = &self.source else {
            return Some(self.pdf.find_lowercase(i, term, xy));
        };
        if i == self.current {
            return Some(self.pdf.find_lowercase(0, term, xy));
        }
        Some(source.page(i)?.find_lowercase(0, term, xy))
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
        if let Some(source) = &self.source {
            source.save_copy(path)?;
            self.dirty = false;
            return Ok(());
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
    use lopdf::{dictionary, Stream};
    #[test]
    fn page_lifetime_and_complete_form_copy() {
        let dir = std::env::temp_dir().join(format!("nitro-page-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("source.pdf");
        let copy = dir.join("copy.pdf");
        let mut doc = Document::new();
        let pages = doc.new_object_id();
        let field = doc.add_object(dictionary! {
            "Type"=>"Annot","Subtype"=>"Widget","FT"=>"Tx","T"=>lopdf::text_string("Name"),
            "Rect"=>vec![1.into(),1.into(),80.into(),25.into()]
        });
        let image = doc.add_object(Stream::new(
            dictionary! {
                "Type"=>"XObject","Subtype"=>"Image","Width"=>256,"Height"=>256,
                "BitsPerComponent"=>8,"ColorSpace"=>"DeviceGray"
            },
            vec![7; 65536],
        ));
        let a = doc.add_object(Stream::new(
            dictionary! {},
            b"q 256 0 0 256 0 0 cm /Im Do Q".to_vec(),
        ));
        let b = doc.add_object(Stream::new(dictionary! {}, b"0 g 0 0 10 10 re f".to_vec()));
        let first = doc.add_object(dictionary! {"Type"=>"Page","Parent"=>pages,"Contents"=>a,
        "Resources"=>dictionary!{"XObject"=>dictionary!{"Im"=>image}}});
        let last = doc.add_object(dictionary! {"Type"=>"Page","Parent"=>pages,"Contents"=>b,
        "Annots"=>vec![field.into()]});
        doc.objects.insert(pages,dictionary!{"Type"=>"Pages","Count"=>2,
            "Kids"=>vec![first.into(),last.into()],"MediaBox"=>vec![0.into(),0.into(),256.into(),256.into()]}.into());
        let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages,
        "AcroForm"=>dictionary!{"Fields"=>vec![field.into()]}});
        doc.trailer.set("Root", root);
        doc.save(&path).unwrap();
        let mut reader = Reader::open(path.to_str().unwrap()).unwrap();
        assert_eq!(reader.count, 2);
        assert!(!reader.doc.objects.contains_key(&b));
        assert!(reader.images.is_some());
        let mut size = [0.; 2];
        assert!(reader.load(0, &mut size));
        let mut out = vec![u32::MAX; 256 * 256];
        reader.paint(&mut out, 256, 0, 0, 1.).unwrap();
        assert_eq!(out[0], 0xff070707);
        assert!(reader.load(1, &mut size));
        assert!(!reader.doc.objects.contains_key(&a));
        assert!(!reader.doc.objects.contains_key(&image));
        assert_eq!(size, [256., 256.]);
        assert!(reader.load(0, &mut size));
        assert!(reader.load(1, &mut size));

        let widget = widgets(&reader.pdf).pop().unwrap();
        reader.change(widget, "Felipe").unwrap();
        assert!(reader.load(0, &mut size));
        assert!(reader.load(1, &mut size));
        assert_eq!(widgets(&reader.pdf)[0].value, "Felipe");
        assert!(!reader.doc.objects.contains_key(&image));
        assert!(reader.write(path.to_str().unwrap()).is_err());
        assert!(reader.dirty);
        reader.write(copy.to_str().unwrap()).unwrap();
        assert!(std::fs::read(&copy)
            .unwrap()
            .starts_with(&std::fs::read(&path).unwrap()));
        let mut reopened = Reader::open(copy.to_str().unwrap()).unwrap();
        assert!(reopened.load(1, &mut size));
        assert_eq!(widgets(&reopened.pdf)[0].value, "Felipe");
        let saved = Document::load(&copy).unwrap();
        assert_eq!(saved.get_pages().len(), 2);
        assert_eq!(
            saved
                .get_dictionary(field)
                .unwrap()
                .get(b"V")
                .unwrap()
                .as_str()
                .unwrap(),
            b"Felipe"
        );
        assert_eq!(
            saved
                .get_object(image)
                .unwrap()
                .as_stream()
                .unwrap()
                .content
                .len(),
            65536
        );
        // The encrypted fixture uses the same page tree, image and form.
        let locked = dir.join("protected.pdf");
        let mut original = Document::load(&path).unwrap();
        let id = O::string_literal("1234567890123456");
        original.trailer.set("ID", vec![id.clone(), id]);
        use lopdf::encryption::crypt_filters::{Aes128CryptFilter, CryptFilter};
        let filter: std::sync::Arc<dyn CryptFilter> = std::sync::Arc::new(Aes128CryptFilter);
        fn temporary_password() -> String {
            use std::io::Read;
            let mut bytes = [0u8; 16];
            std::fs::File::open("/dev/urandom")
                .unwrap()
                .read_exact(&mut bytes)
                .unwrap();
            format!("{:032x}", u128::from_be_bytes(bytes))
        }
        let owner = temporary_password();
        let user = temporary_password();
        let state = lopdf::EncryptionState::try_from(lopdf::EncryptionVersion::V4 {
            document: &original,
            encrypt_metadata: true,
            crypt_filters: std::collections::BTreeMap::from([(b"StdCF".to_vec(), filter)]),
            stream_filter: b"StdCF".to_vec(),
            string_filter: b"StdCF".to_vec(),
            owner_password: &owner,
            user_password: &user,
            permissions: lopdf::Permissions::all(),
        })
        .unwrap();
        original.encrypt(&state).unwrap();
        original.save(&locked).unwrap();
        let path_str = locked.to_str().unwrap();
        assert!(crate::demand::Source::open(path_str, |_| None).is_none());
        let mut prompts = 0;
        let source = crate::demand::Source::open(path_str, |retry| {
            prompts += 1;
            assert!(prompts <= 2);
            Some(if retry {
                user.clone()
            } else {
                "incorrect".to_owned()
            })
        })
        .unwrap();
        assert_eq!(prompts, 2);
        let mut protected = Reader::from_pdf(source.page(0).unwrap());
        protected.count = source.count;
        protected.source = Some(source);
        assert!(protected.protected);
        assert!(!protected.doc.objects.contains_key(&b));
        assert!(protected.load(0, &mut size));
        out.fill(u32::MAX);
        protected.paint(&mut out, 256, 0, 0, 1.).unwrap();
        assert_eq!(out[0], 0xff070707);
        assert!(protected.load(1, &mut size));
        assert!(!protected.doc.objects.contains_key(&image));
        let widget = widgets(&protected.pdf).pop().unwrap();
        assert_eq!(widget.name, "Name");
        assert!(protected.change(widget, "test").is_none());
        let mut changed = Reader::open(path.to_str().unwrap()).unwrap();
        std::fs::write(&path, b"changed").unwrap();
        assert!(!changed.load(1, &mut size));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
