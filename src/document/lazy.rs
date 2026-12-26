// SPDX-License-Identifier: AGPL-3.0-or-later
//! Back large image streams with the original file after lopdf builds its index.
use lopdf::{xref::XrefEntry, Document, Object, ObjectId};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{self, Read},
    os::unix::fs::{FileExt, MetadataExt},
};
pub type Stamp = (u64, i64, i64, i64, i64);
pub fn stamp(f: &File) -> io::Result<Stamp> {
    let m = f.metadata()?;
    Ok((
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    ))
}
pub struct Images {
    file: File,
    stamp: Stamp,
    slots: HashMap<ObjectId, (u64, usize)>,
}
impl Images {
    pub fn duplicate(&self) -> Option<Self> {
        Some(Self::from_slots(
            self.file.try_clone().ok()?,
            self.stamp.clone(),
            self.slots.clone(),
        ))
    }
    pub fn from_slots(file: File, stamp: Stamp, slots: HashMap<ObjectId, (u64, usize)>) -> Self {
        Self { file, stamp, slots }
    }

    pub fn index(file: File, initial: Stamp, bytes: &[u8], doc: &mut Document) -> Option<Self> {
        if stamp(&file).ok()? != initial || !file.metadata().ok()?.is_file() {
            return None;
        }
        let mut slots = HashMap::new();
        // Masks may also be referenced independently of a Do operator.
        let masks: HashSet<_> = doc
            .objects
            .values()
            .filter_map(|o| o.as_stream().ok())
            .flat_map(|s| {
                [b"SMask".as_slice(), b"Mask"]
                    .into_iter()
                    .filter_map(move |k| s.dict.get(k).ok()?.as_reference().ok())
            })
            .collect();
        for (&id, obj) in &mut doc.objects {
            let Ok(s) = obj.as_stream_mut() else { continue };
            let n = s.content.len();
            if n < 32768
                || masks.contains(&id)
                || s.dict.has(b"DecodeParms")
                || s.dict.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Image")
            {
                continue;
            }
            let Some(XrefEntry::Normal { offset, .. }) = doc.reference_table.get(id.0) else {
                continue;
            };
            let start = *offset as usize;
            let Some(tail) = bytes.get(start..) else {
                continue;
            };
            let Some(i) = tail[..tail.len().min(8192)]
                .windows(6)
                .position(|v| v == b"stream")
            else {
                continue;
            };
            let mut pos = start + i + 6;
            if bytes.get(pos) == Some(&b'\r') {
                pos += 1
            }
            if bytes.get(pos) == Some(&b'\n') {
                pos += 1
            }
            if bytes.get(pos..pos + n) != Some(s.content.as_slice()) {
                continue;
            }
            slots.insert(id, (pos as u64, n));
            s.content = Vec::new();
        }
        (!slots.is_empty()).then_some(Self {
            file,
            stamp: initial,
            slots,
        })
    }
    pub fn open(&self, id: ObjectId) -> io::Result<Option<io::Take<Range<'_>>>> {
        let Some(&(pos, n)) = self.slots.get(&id) else {
            return Ok(None);
        };
        if stamp(&self.file)? != self.stamp {
            return Err(io::Error::other("PDF original alterado"));
        }
        Ok(Some(Range(&self.file, pos).take(n as u64)))
    }
    pub fn restore(&self, doc: &mut Document) -> io::Result<()> {
        for (&id, &(_, n)) in &self.slots {
            let mut data = vec![0; n];
            self.open(id)?.unwrap().read_exact(&mut data)?;
            doc.get_object_mut(id)
                .and_then(Object::as_stream_mut)
                .map_err(io::Error::other)?
                .content = data;
        }
        if stamp(&self.file)? != self.stamp {
            return Err(io::Error::other("PDF original alterado"));
        }
        Ok(())
    }
}
pub struct Range<'a>(&'a File, u64);
impl Read for Range<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read_at(out, self.1)?;
        self.1 += n as u64;
        Ok(n)
    }
}
