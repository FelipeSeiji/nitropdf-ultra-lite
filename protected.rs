// SPDX-License-Identifier: AGPL-3.0-or-later
//! Password-aware loading uses the same Rust parser as ordinary documents.
use lopdf::{Document, Error};

#[cfg(test)]
pub fn read(
    path: &str,
    prompt: impl FnMut(bool) -> Option<String>,
) -> lopdf::Result<Option<(Document, bool)>> {
    load(path, prompt, false).map(|opt| opt.map(|(d, p, _)| (d, p)))
}
pub fn load(
    path: &str,
    mut prompt: impl FnMut(bool) -> Option<String>,
    lazy: bool,
) -> lopdf::Result<Option<(Document, bool, Option<crate::lazy::Images>)>> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let initial = crate::lazy::stamp(&file)?;
    let mut data = Vec::new();
    file.read_to_end(&mut data)?;
    let mut doc = Document::load_mem(&data)?;
    if !doc.is_encrypted() {
        let protected = doc.was_encrypted();
        let images = if lazy && !protected {
            crate::lazy::Images::index(file, initial, &data, &mut doc)
        } else {
            None
        };
        return Ok(Some((doc, protected, images)));
    }
    drop(doc);
    let mut retry = false;
    loop {
        let Some(password) = prompt(retry) else {
            return Ok(None);
        };
        let loaded =
            Document::load_mem_with_options(&data, lopdf::LoadOptions::with_password(&password));
        drop(password);
        match loaded {
            Ok(doc) if !doc.get_pages().is_empty() => return Ok(Some((doc, true, None))),
            Ok(_) => return Err(Error::InvalidPassword),
            Err(Error::InvalidPassword) => retry = true,
            Err(err) => return Err(err),
        }
    }
}
