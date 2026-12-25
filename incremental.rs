// SPDX-License-Identifier: AGPL-3.0-or-later
//! Copy the source in bounded chunks, then append just the revised dictionaries.
use super::*;
use lopdf::content::{Content, Operation};
use std::{
    io::{self, Seek, Write},
    os::unix::fs::OpenOptionsExt,
};

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Documento inválido ou alterado")
}

// Use lopdf's PDF operand serializer for names, strings and references.
fn dictionary(file: &mut File, object: &O) -> io::Result<()> {
    if !matches!(object, O::Dictionary(_)) {
        return Err(invalid());
    }
    let bytes = Content {
        operations: [Operation::new("", vec![object.clone()])],
    }
    .encode()
    .map_err(|_| invalid())?;
    file.write_all(&bytes)
}

impl Source {
    pub fn record(&mut self, doc: &Document, widget: Id, field: Id) -> Option<()> {
        if self.state.is_some() || !self.valid() {
            return None;
        }
        for id in [widget, field] {
            let dict = doc.objects.get(&id)?.as_dict().ok()?;
            if !self.entries.contains_key(&id.0)
                || dict.has_type(b"Page")
                || dict.has_type(b"Pages")
            {
                return None;
            }
        }
        for id in [widget, field] {
            self.changes.insert(id, doc.objects.get(&id)?.clone());
        }
        Some(())
    }

    fn appearances(&self) -> Option<Option<(Id, O)>> {
        let root = self.trailer.get(b"Root").ok()?.as_reference().ok()?;
        let mut catalog = self.object(root, 0)?;
        let Ok(form) = catalog.as_dict_mut().ok()?.get_mut(b"AcroForm") else {
            return Some(None);
        };
        if let O::Reference(key) = form {
            let mut obj = self.object(*key, 0)?;
            obj.as_dict_mut().ok()?.set("NeedAppearances", true);
            Some(Some((*key, obj)))
        } else {
            form.as_dict_mut().ok()?.set("NeedAppearances", true);
            Some(Some((root, catalog)))
        }
    }

    pub fn save_copy(&self, path: &str) -> io::Result<()> {
        if self.state.is_some() || self.changes.is_empty() || !self.valid() {
            return Err(invalid());
        }
        let appearance = self.appearances().ok_or_else(invalid)?;
        let mut output = File::options()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(path)?;
        let result = self
            .write_revision(&mut output, appearance)
            .and_then(|_| output.sync_all());
        if result.is_err() {
            let _ = std::fs::remove_file(path);
        }
        result
    }

    fn write_revision(&self, file: &mut File, appearance: Option<(Id, O)>) -> io::Result<()> {
        let mut buf = vec![0; 65536];
        let mut pos = 0;
        while pos < self.stamp.0 {
            let n = (self.stamp.0 - pos).min(buf.len() as u64) as usize;
            self.file.read_exact_at(&mut buf[..n], pos)?;
            file.write_all(&buf[..n])?;
            pos += n as u64;
        }
        if !self.valid() {
            return Err(invalid());
        }
        writeln!(file)?;
        let mut refs = BTreeMap::new();
        for (&(num, generation), object) in self
            .changes
            .iter()
            .chain(appearance.iter().map(|(id, obj)| (id, obj)))
        {
            let offset = u32::try_from(file.stream_position()?).map_err(|_| invalid())?;
            if refs.insert(num, (offset, generation)).is_some() {
                return Err(invalid());
            }
            writeln!(file, "{num} {generation} obj")?;
            dictionary(file, object)?;
            writeln!(file, "\nendobj")?;
        }
        let xref = file.stream_position()?;
        writeln!(file, "xref")?;
        for (num, (offset, generation)) in refs {
            writeln!(file, "{num} 1\n{offset:010} {generation:05} n ")?;
        }
        let mut trailer = self.trailer.clone();
        trailer.set("Prev", i64::try_from(self.previous).map_err(|_| invalid())?);
        writeln!(file, "trailer")?;
        dictionary(file, &O::Dictionary(trailer))?;
        writeln!(file, "\nstartxref\n{xref}\n%%EOF")
    }
}
