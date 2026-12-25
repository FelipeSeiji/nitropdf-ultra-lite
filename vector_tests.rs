// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
fn run(ops: &[(&str, &[f64])]) -> Vec<u32> {
    let mut p = Paths::new(16, 16, 0., 16., 1.);
    let mut out = vec![0xffffffff; 256];
    for (op, v) in ops {
        p.cmd(&mut out, op, v, 0xff0000, 0x0000ff, [1.; 2]).unwrap();
    }
    out
}
#[test]
fn clip_restore_and_orientation() {
    let b = run(&[
        ("q", &[]),
        ("re", &[0., 0., 4., 8.]),
        ("W", &[]),
        ("n", &[]),
        ("re", &[0., 0., 16., 16.]),
        ("f", &[]),
        ("Q", &[]),
        ("re", &[10., 10., 4., 4.]),
        ("f", &[]),
    ]);
    assert_eq!(b[14 * 16 + 1], 0xffff0000);
    assert_eq!(b[2 * 16 + 1], 0xffffffff);
    assert_eq!(b[4 * 16 + 11], 0xffff0000);
}
#[test]
fn even_odd_and_translation() {
    let b = run(&[
        ("cm", &[1., 0., 0., 1., 4., 0.]),
        ("re", &[0., 0., 10., 16.]),
        ("re", &[2., 2., 6., 12.]),
        ("f*", &[]),
    ]);
    assert_eq!(b[8 * 16 + 1], 0xffffffff);
    assert_eq!(b[8 * 16 + 5], 0xffff0000);
    assert_eq!(b[8 * 16 + 8], 0xffffffff);
}
#[test]
fn alpha_and_clip() {
    let mut p = Paths::new(16, 16, 0., 16., 1.);
    let mut out = vec![0xffffffff; 256];
    p.set_mask(&[0x80000000; 256], 16, 16, false).unwrap();
    for (op, v) in [
        ("re", &[0., 0., 8., 16.][..]),
        ("W", &[]),
        ("n", &[]),
        ("re", &[0., 0., 16., 16.]),
        ("f", &[]),
    ] {
        p.cmd(&mut out, op, v, 0x0000ff, 0, [1.; 2]).unwrap();
    }
    assert_eq!(out[1], 0xff7f7fff);
    assert_eq!(out[12], 0xffffffff);
}
#[test]
fn field_bounds() {
    let mut p = Paths::new(64, 32, 0., 32., 1.);
    let mut out = vec![0xffffffff; 64 * 32];
    p.field(&mut out, [4., 4., 32., 24.], "Teste longo");
    assert!(out.iter().any(|&v| v != 0xffffffff));
    assert!(out
        .chunks(64)
        .all(|row| row[32..].iter().all(|&v| v == 0xffffffff)));
}
#[test]
fn invisible_field_skips_font() {
    let mut p = Paths::new(64, 32, 0., 32., 1.);
    let mut out = vec![u32::MAX; 64 * 32];
    p.field(&mut out, [4., -40., 32., -10.], "Teste");
    assert!(p.font.is_none());
    assert!(out.iter().all(|v| *v == u32::MAX));
}
#[test]
fn rectangle_fast_path_and_fallback() {
    let mut buf = [0; 16];
    let rect = PathBuilder::from_rect(Rect::from_xywh(-2., 1., 4., 2.).unwrap());
    assert!(solid_rect(
        &mut buf,
        4,
        4,
        &rect,
        Transform::identity(),
        0x112233
    ));
    assert_eq!(buf.iter().filter(|v| **v == 0xff112233).count(), 4);
    assert!(!solid_rect(
        &mut buf,
        4,
        4,
        &rect,
        Transform::from_translate(0.5, 0.),
        0
    ));
}
