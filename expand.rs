// SPDX-License-Identifier: AGPL-3.0-or-later
// Inline nested Form XObjects while keeping their resource namespaces distinct.
use lopdf::{
    content::Content, content::Operation as Op, Dictionary as Dict, Document as Doc, Object as O,
};
fn get<'a>(d: &'a Dict, k: &[u8], doc: &'a Doc) -> Option<&'a O> {
    d.get_deref(k, doc).ok()
}
// Supported PDF operators fit in three bytes. Keep them inline instead of
// retaining a heap allocation for every drawing command on the current page.
pub struct Command {
    code: [u8; 3],
    pub operands: Box<[O]>,
}

impl Command {
    fn pack(op: Op) -> Option<Self> {
        let mut code = [0; 3];
        if op.operator.as_bytes().contains(&0) {
            return None;
        }
        code.get_mut(..op.operator.len())?.copy_from_slice(op.operator.as_bytes());
        Some(Self { code, operands: op.operands.into_boxed_slice() })
    }

    pub fn operator(&self) -> &str {
        std::str::from_utf8(&self.code).unwrap().trim_end_matches('\0')
    }
}

pub fn expand(
    doc: &Doc,
    resources: &Dict,
    ops: Vec<Op>,
    merged: &mut Dict,
    output: &mut Vec<Command>,
    seq: &mut usize,
    depth: usize,
) -> Option<()> {
    if depth > 12 {
        return None;
    }
    let scope = *seq;
    for mut op in ops {
        if output.len() > 200_000 || *seq > 512 {
            return None;
        }
        let category = match op.operator.as_str() {
            "Do" => b"XObject".as_slice(),
            "Tf" => b"Font",
            "gs" => b"ExtGState",
            _ => {
                output.push(Command::pack(op)?);
                continue;
            }
        };
        let key = op.operands.first()?.as_name().ok()?;
        let dict = get(resources, category, doc)?.as_dict().ok()?;
        let raw = dict.get(key).ok()?;
        if category == b"XObject" {
            let stream = doc.dereference(raw).ok()?.1.as_stream().ok()?;
            if stream.dict.get(b"Subtype").and_then(O::as_name).ok()? == b"Form" {
                *seq += 1;
                output.push(Command::pack(Op::new("q", vec![]))?);
                if let Some(mat) = get(&stream.dict, b"Matrix", doc) {
                    output.push(Command::pack(Op::new("cm", mat.as_array().ok()?.clone()))?);
                }
                let b = get(&stream.dict, b"BBox", doc)?.as_array().ok()?;
                if b.len() != 4 {
                    return None;
                }
                let v = |i: usize| b[i].as_float().ok();
                output.push(Command::pack(Op::new(
                    "re",
                    vec![
                        b[0].clone(),
                        b[1].clone(),
                        (v(2)? - v(0)?).into(),
                        (v(3)? - v(1)?).into(),
                    ],
                ))?);
                output.push(Command::pack(Op::new("W", vec![]))?);
                output.push(Command::pack(Op::new("n", vec![]))?);
                let nested = get(&stream.dict, b"Resources", doc)
                    .and_then(|o| o.as_dict().ok())
                    .unwrap_or(resources);
                expand(
                    doc,
                    nested,
                    Content::decode(&stream.get_plain_content().ok()?)
                        .ok()?
                        .operations,
                    merged,
                    output,
                    seq,
                    depth + 1,
                )?;
                output.push(Command::pack(Op::new("Q", vec![]))?);
                continue;
            }
        }
        let mut renamed = format!("r{scope}_").into_bytes();
        renamed.extend_from_slice(key);
        if !merged.has(category) {
            merged.set(category, Dict::new())
        }
        merged
            .get_mut(category)
            .ok()?
            .as_dict_mut()
            .ok()?
            .set(renamed.clone(), raw.clone());
        op.operands[0] = O::Name(renamed);
        output.push(Command::pack(op)?);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_commands_preserve_names_and_operands() {
        for name in ["q", "T*", "BDC", "'", "B*"] {
            let cmd = Command::pack(Op::new(name, vec![42.into()])).unwrap();
            assert_eq!(cmd.operator(), name);
            assert_eq!(cmd.operands[0].as_i64().unwrap(), 42);
        }
        assert!(Command::pack(Op::new("long", vec![])).is_none());
        assert!(Command::pack(Op::new("q\0", vec![])).is_none());
        assert!(std::mem::size_of::<Command>() < std::mem::size_of::<Op>());
    }
}
