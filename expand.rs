// SPDX-License-Identifier: AGPL-3.0-or-later
// Inline nested Form XObjects while keeping their resource namespaces distinct.
use lopdf::{
    content::Content, content::Operation as Op, Dictionary as Dict, Document as Doc, Object as O,
};
fn get<'a>(d: &'a Dict, k: &[u8], doc: &'a Doc) -> Option<&'a O> {
    d.get_deref(k, doc).ok()
}
pub fn expand(
    doc: &Doc,
    resources: &Dict,
    ops: Vec<Op>,
    merged: &mut Dict,
    output: &mut Vec<Op>,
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
                output.push(op);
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
                output.push(Op::new("q", vec![]));
                if let Some(mat) = get(&stream.dict, b"Matrix", doc) {
                    output.push(Op::new("cm", mat.as_array().ok()?.clone()));
                }
                let b = get(&stream.dict, b"BBox", doc)?.as_array().ok()?;
                if b.len() != 4 {
                    return None;
                }
                let v = |i: usize| b[i].as_float().ok();
                output.push(Op::new(
                    "re",
                    vec![
                        b[0].clone(),
                        b[1].clone(),
                        (v(2)? - v(0)?).into(),
                        (v(3)? - v(1)?).into(),
                    ],
                ));
                output.push(Op::new("W", vec![]));
                output.push(Op::new("n", vec![]));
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
                output.push(Op::new("Q", vec![]));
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
        output.push(op);
    }
    Some(())
}
