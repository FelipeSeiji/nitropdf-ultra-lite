// SPDX-License-Identifier: AGPL-3.0-or-later
//! Seek to the cross-reference section, then resolve only the selected page.
use crate::lazy::stamp;
use lopdf::{
    xref::{decode_xref_stream, XrefEntry as Entry},
    Dictionary, Document, Object as O, ObjectId as Id, ObjectStream,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::File,
    os::unix::fs::FileExt,
};

#[path = "incremental.rs"]
mod incremental;

pub struct Source {
    pub(crate) trailer: Dictionary,
    previous: u64,
    state: Option<lopdf::EncryptionState>,
    changes: std::sync::RwLock<BTreeMap<Id, O>>,
    file: File,
    stamp: crate::lazy::Stamp,
    entries: BTreeMap<u32, Entry>,
    offsets: Vec<u64>,
    root: Id,
    pub count: i32,
}

// Give lopdf a single bounded object, with offsets relative to this buffer.
fn parse(bytes: &[u8], id: Id) -> Option<O> {
    let mut document = Document::new();
    document.reference_table.insert(
        id.0,
        Entry::Normal {
            offset: 0,
            generation: id.1,
        },
    );
    let reader = lopdf::Reader {
        buffer: bytes,
        document,
        encryption_state: None,
        raw_objects: Default::default(),
        password: None,
        strict: false,
    };
    reader.get_object(id, &mut HashSet::new()).ok()
}

fn read(file: &File, pos: u64, len: usize) -> Option<Vec<u8>> {
    let mut bytes = vec![0; len];
    file.read_exact_at(&mut bytes, pos).ok()?;
    Some(bytes)
}

fn word<'a>(data: &mut &'a [u8]) -> Option<&'a str> {
    *data = data.trim_ascii_start();
    let end = data
        .iter()
        .position(|b| b.is_ascii_whitespace() || *b == b'<')?;
    let (w, rest) = data.split_at(end);
    *data = rest;
    std::str::from_utf8(w).ok()
}

fn section(bytes: &[u8]) -> Option<(BTreeMap<u32, Entry>, Dictionary)> {
    let mut data = bytes;
    let first = word(&mut data)?;
    if first != "xref" {
        let id = (first.parse().ok()?, word(&mut data)?.parse().ok()?);
        let O::Stream(stream) = parse(bytes, id)? else {
            return None;
        };
        if stream.dict.get(b"Type").ok()?.as_name().ok()? != b"XRef" {
            return None;
        }
        for w in stream.dict.get(b"W").ok()?.as_array().ok()? {
            if !(0..=8).contains(&w.as_i64().ok()?) {
                return None;
            }
        }
        let (table, trailer) = decode_xref_stream(stream).ok()?;
        return Some((table.entries, trailer));
    }
    let mut table = BTreeMap::new();
    loop {
        let start = word(&mut data)?;
        if start == "trailer" {
            break;
        }
        let start: u32 = start.parse().ok()?;
        let count = word(&mut data)?.parse().ok()?;
        for num in start..start.checked_add(count)? {
            let offset = word(&mut data)?.parse().ok()?;
            let generation = word(&mut data)?.parse().ok()?;
            table.insert(
                num,
                match word(&mut data)? {
                    "n" => Entry::Normal { offset, generation },
                    "f" => Entry::Free,
                    _ => return None,
                },
            );
        }
    }
    let mut wrapped = b"1 0 obj\n".to_vec();
    wrapped.extend_from_slice(data);
    let O::Dictionary(dict) = parse(&wrapped, (1, 0))? else {
        return None;
    };
    Some((table, dict))
}

impl Source {
    pub fn open(path: &str, mut prompt: impl FnMut(bool) -> Option<String>) -> Option<Self> {
        let file = File::open(path).ok()?;
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        let initial = stamp(&file).ok()?;
        let len = initial.0;
        let tail = read(&file, len.saturating_sub(4096), len.min(4096) as usize)?;
        let at = tail.windows(9).rposition(|v| v == b"startxref")?;
        let mut pos: u64 = word(&mut &tail[at + 9..])?.parse().ok()?;
        let mut entries = BTreeMap::new();
        let mut offsets = vec![len];
        let previous = pos;
        let mut metadata = Dictionary::new();
        let mut root = None;
        loop {
            if pos >= len || offsets.contains(&pos) || offsets.len() > 256 {
                return None;
            }
            offsets.push(pos);
            let cap = (len - pos).min(128 << 20) as usize;
            let mut n = cap.min(8192);
            let (table, trailer) = loop {
                if let Some(result) = section(&read(&file, pos, n)?) {
                    break result;
                }
                if n == cap {
                    return None;
                }
                n = (2 * n).min(cap);
            };
            if trailer.has(b"XRefStm") {
                return None;
            }
            for key in [b"Root".as_slice(), b"Size", b"Info", b"ID", b"Encrypt"] {
                if !metadata.has(key) {
                    if let Ok(value) = trailer.get(key) {
                        metadata.set(key, value.clone());
                    }
                }
            }
            if root.is_none() {
                root = trailer.get(b"Root").and_then(O::as_reference).ok()
            }
            for (key, value) in table {
                entries.entry(key).or_insert(value);
            }
            let Ok(prev) = trailer.get(b"Prev") else {
                break;
            };
            pos = prev.as_i64().ok()?.try_into().ok()?;
        }
        offsets.extend(entries.values().filter_map(|e| match e {
            Entry::Normal { offset, .. } => Some(*offset as u64),
            _ => None,
        }));
        offsets.sort_unstable();
        let mut source = Self {
            previous,
            trailer: metadata,
            state: None,
            changes: Default::default(),
            file,
            stamp: initial,
            entries,
            offsets,
            root: root?,
            count: 0,
        };
        if let Ok(enc) = source.trailer.get(b"Encrypt") {
            let key = enc.as_reference().ok()?;
            let mut auth = Document::new();
            auth.trailer = source.trailer.clone();
            auth.objects.insert(key, source.object(key, 0)?);
            // Only the security dictionary and file ID are required by lopdf.
            lopdf::encryption::PasswordAlgorithm::try_from(&auth).ok()?;
            if auth.authenticate_password("").is_ok() {
                auth.decrypt("").ok()?;
            } else {
                let mut retry = false;
                loop {
                    let password = prompt(retry)?;
                    if auth.authenticate_password(&password).is_ok() {
                        auth.decrypt(&password).ok()?;
                        break;
                    }
                    retry = true;
                }
            }
            source.state = Some(auth.encryption_state.take()?);
        }
        let catalog = source.object(source.root, 0)?;
        let pages = catalog
            .as_dict()
            .ok()?
            .get(b"Pages")
            .ok()?
            .as_reference()
            .ok()?;
        let tree = source.object(pages, 0)?;
        source.root = pages;
        source.count = tree
            .as_dict()
            .ok()?
            .get(b"Count")
            .ok()?
            .as_i64()
            .ok()?
            .try_into()
            .ok()?;
        (source.count > 0 && source.valid()).then_some(source)
    }

    pub fn valid(&self) -> bool {
        stamp(&self.file).ok() == Some(self.stamp)
    }

    pub(crate) fn object(&self, id: Id, depth: usize) -> Option<O> {
        if depth > 12 {
            return None;
        }
        if let Some(value) = self.changes.read().ok()?.get(&id) {
            return Some(value.clone());
        }
        let pos = match *self.entries.get(&id.0)? {
            Entry::Normal { offset, generation } if generation == id.1 => offset as u64,
            Entry::Compressed { container, .. } if id.1 == 0 => {
                let O::Stream(mut stream) = self.object((container, 0), depth + 1)? else {
                    return None;
                };
                return ObjectStream::new(&mut stream).ok()?.objects.remove(&id);
            }
            _ => return None,
        };
        let end = *self
            .offsets
            .get(self.offsets.partition_point(|&p| p <= pos))?;
        let len = usize::try_from(end.min(self.stamp.0).checked_sub(pos)?).ok()?;
        let mut n = len.min(4096);
        let mut bytes = Vec::new();
        loop {
            let old = bytes.len();
            bytes.try_reserve_exact(n - old).ok()?;
            bytes.resize(n, 0);
            self.file
                .read_exact_at(&mut bytes[old..], pos + old as u64)
                .ok()?;
            if n == len || bytes.trim_ascii_end().ends_with(b"endobj") {
                let mut value = parse(&bytes, id)?;
                if let O::Stream(st) = &mut value {
                    if let Some(start) = st.start_position.take() {
                        let key = st.dict.get(b"Length").ok()?.as_reference().ok()?;
                        let size =
                            usize::try_from(self.object(key, depth + 1)?.as_i64().ok()?).ok()?;
                        st.content = bytes.get(start..start.checked_add(size)?)?.to_vec();
                    }
                }
                // The container of compressed objects is decrypted once, before
                // ObjectStream parses it. Its members already contain plaintext.
                if let Some(state) = &self.state {
                    lopdf::encryption::decrypt_object(state, id, &mut value).ok()?;
                }
                return Some(value);
            }
            n = (n * 2).min(len);
        }
    }

    // Parse just the dictionary of large images. Confirm the exact stream
    // boundary before letting the renderer read directly from the descriptor.
    fn image(&self, id: Id) -> Option<(O, (u64, usize))> {
        if self.state.is_some() {
            return None;
        }
        let Entry::Normal { offset, generation } = *self.entries.get(&id.0)? else {
            return None;
        };
        let pos = offset as u64;
        let end = *self
            .offsets
            .get(self.offsets.partition_point(|&p| p <= pos))?;
        if generation != id.1 || end.checked_sub(pos)? < 32768 {
            return None;
        }
        let bytes = read(&self.file, pos, 8192)?;
        let split = bytes.windows(6).position(|v| v == b"stream")?;
        let O::Dictionary(dict) = parse(&bytes[..split], id)? else {
            return None;
        };
        if dict.get(b"Subtype").ok()?.as_name().ok()? != b"Image" || dict.has(b"DecodeParms") {
            return None;
        }
        let size = usize::try_from(dict.get(b"Length").ok()?.as_i64().ok()?).ok()?;
        let mut start = split + 6;
        while matches!(bytes.get(start), Some(b' ' | b'\t')) {
            start += 1
        }
        if bytes.get(start) == Some(&b'\r') {
            start += 1
        }
        if bytes.get(start) != Some(&b'\n') {
            return None;
        }
        let at = pos + start as u64 + 1;
        let after = at.checked_add(size as u64)?;
        if after >= end
            || !read(&self.file, after, 11)?
                .trim_ascii_start()
                .starts_with(b"endstream")
        {
            return None;
        }
        Some((O::Stream(lopdf::Stream::with_position(dict, 0)), (at, size)))
    }

    // Keep only the path through the page tree. Inherited attributes remain
    // available, while lopdf sees exactly one page for rendering and search.
    pub fn page(&self, mut index: i32) -> Option<crate::engine::Pdf> {
        if !self.valid() || !(0..self.count).contains(&index) {
            return None;
        }
        let mut doc = Document::new();
        let mut id = self.root;
        let mut current = self.object(id, 0)?;
        let mut pending = Vec::new();
        let mut slots = HashMap::new();
        let mut inherited = HashMap::new();
        for _ in 0..64 {
            let dict = current.as_dict_mut().ok()?;
            for key in [b"Resources".as_slice(), b"MediaBox", b"CropBox", b"Rotate"] {
                if let Ok(o) = dict.get(key) {
                    inherited.insert(key, o.clone());
                }
            }
            if dict.get(b"Type").ok()?.as_name().ok()? == b"Page" {
                if index != 0 {
                    return None;
                }
                for value in inherited.values() {
                    references(value, &mut pending);
                }
                for key in [b"Contents".as_slice(), b"Annots"] {
                    if let Ok(o) = dict.get(key) {
                        references(o, &mut pending);
                    }
                }
                doc.objects.insert(id, current);
                while let Some(key) = pending.pop() {
                    if doc.objects.contains_key(&key) {
                        continue;
                    }
                    let obj = if let Some((image, range)) = self.image(key) {
                        slots.insert(key, range);
                        image
                    } else {
                        self.object(key, 0)?
                    };
                    references(&obj, &mut pending);
                    doc.objects.insert(key, obj);
                }
                let catalog = self.entries.keys().next_back()?.checked_add(1)?;
                doc.objects.insert(
                    (catalog, 0),
                    lopdf::dictionary! {
                        "Type"=>"Catalog", "Pages"=>self.root
                    }
                    .into(),
                );
                doc.trailer.set("Root", (catalog, 0));
                doc.max_id = catalog;
                // Soft masks are consumed directly, unlike ordinary XObjects.
                for obj in doc.objects.values() {
                    if let Ok(stream) = obj.as_stream() {
                        for name in [b"SMask".as_slice(), b"Mask"] {
                            if let Ok(mask) = stream.dict.get(name).and_then(O::as_reference) {
                                pending.push(mask);
                            }
                        }
                    }
                }
                for mask in pending {
                    if slots.remove(&mask).is_some() {
                        doc.objects.insert(mask, self.object(mask, 0)?);
                    }
                }
                let mut pdf = crate::engine::Pdf::from_doc(doc, self.state.is_some())?;
                if !slots.is_empty() {
                    pdf.images = Some(crate::lazy::Images::from_slots(
                        self.file.try_clone().ok()?,
                        self.stamp,
                        slots,
                    ));
                }
                return self.valid().then_some(pdf);
            }
            let kids = dict.get(b"Kids").ok()?.as_array().ok()?;
            let flat = dict.get(b"Count").ok()?.as_i64().ok()? == kids.len() as i64;
            let mut selected = None;
            for child in kids.iter().skip(if flat { index as usize } else { 0 }) {
                let key = child.as_reference().ok()?;
                let node = self.object(key, 0)?;
                let d = node.as_dict().ok()?;
                let count = if d.get(b"Type").ok()?.as_name().ok()? == b"Page" {
                    1
                } else {
                    i32::try_from(d.get(b"Count").ok()?.as_i64().ok()?).ok()?
                };
                if count < 0 {
                    return None;
                }
                if flat {
                    index = 0;
                }
                if index < count {
                    selected = Some((key, node));
                    break;
                }
                index -= count;
            }
            let (key, node) = selected?;
            dict.set("Kids", vec![O::Reference(key)]);
            dict.set("Count", 1);
            doc.objects.insert(id, current);
            id = key;
            current = node;
        }
        None
    }
}

fn references(o: &O, pending: &mut Vec<Id>) {
    match o {
        O::Reference(id) => pending.push(*id),
        O::Array(items) => {
            for item in items {
                references(item, pending);
            }
        }
        O::Stream(_) | O::Dictionary(_) => {
            let d = match o {
                O::Stream(s) => &s.dict,
                O::Dictionary(d) => d,
                _ => unreachable!(),
            };
            if matches!(
                d.get(b"Type").and_then(O::as_name),
                Ok(b"Page" | b"Pages" | b"Catalog")
            ) {
                return;
            }
            // Resource dictionaries can use arbitrary names, including /A and /P.
            let annotation = d.has(b"Rect") || d.has(b"FT") || d.has(b"Kids");
            for (key, value) in d.iter() {
                if !annotation
                    || !matches!(
                        key.as_slice(),
                        b"P" | b"Kids"
                            | b"Dest"
                            | b"Metadata"
                            | b"A"
                            | b"AA"
                            | b"AP"
                            | b"StructParent"
                    )
                {
                    references(value, pending);
                }
            }
        }
        _ => {}
    }
}
