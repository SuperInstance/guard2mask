//! A strict reader for the GDSII stream format, written apart from the writer.
//! It shares no code or constants with `src/`.

use guard2mask::*;
use std::collections::{BTreeMap, BTreeSet};

const HEADER: (u8, u8) = (0x00, 0x02);
const BGNLIB: (u8, u8) = (0x01, 0x02);
const LIBNAME: (u8, u8) = (0x02, 0x06);
const UNITS: (u8, u8) = (0x03, 0x05);
const ENDLIB: (u8, u8) = (0x04, 0x00);
const BGNSTR: (u8, u8) = (0x05, 0x02);
const STRNAME: (u8, u8) = (0x06, 0x06);
const ENDSTR: (u8, u8) = (0x07, 0x00);
const BOUNDARY: (u8, u8) = (0x08, 0x00);
const SREF: (u8, u8) = (0x0a, 0x00);
const LAYER: (u8, u8) = (0x0d, 0x02);
const DATATYPE: (u8, u8) = (0x0e, 0x02);
const XY: (u8, u8) = (0x10, 0x03);
const ENDEL: (u8, u8) = (0x11, 0x00);
const SNAME: (u8, u8) = (0x12, 0x06);

/// (layer, datatype, five points)
type Boundary = (i16, i16, Vec<(i32, i32)>);

#[derive(Default, Debug)]
struct Structure {
    boundaries: Vec<Boundary>,
    refs: Vec<(String, (i32, i32))>,
}

struct Records<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Records<'a> {
    fn next(&mut self) -> ((u8, u8), &'a [u8]) {
        let at = self.pos;
        assert!(at + 4 <= self.data.len(), "truncated header at {at}");
        let len = u16::from_be_bytes([self.data[at], self.data[at + 1]]) as usize;
        assert!(len >= 4, "record length {len} at {at}");
        assert!(len & 1 == 0, "odd record length {len} at {at}");
        assert!(at + len <= self.data.len(), "record past end at {at}");
        self.pos += len;
        let kind = (self.data[at + 2], self.data[at + 3]);
        (kind, &self.data[at + 4..at + len])
    }

    fn expect(&mut self, kind: (u8, u8), len: usize) -> &'a [u8] {
        let at = self.pos;
        let (got, body) = self.next();
        assert_eq!(got, kind, "wrong record at {at}");
        assert_eq!(body.len(), len, "wrong length for {kind:?} at {at}");
        body
    }

    fn string(&mut self, kind: (u8, u8)) -> String {
        let (got, body) = self.next();
        assert_eq!(got, kind);
        text(body)
    }
}

fn text(body: &[u8]) -> String {
    let body = body.strip_suffix(&[0]).unwrap_or(body);
    assert!(!body.is_empty(), "empty string");
    assert!(
        body.iter().all(|b| b.is_ascii_graphic()),
        "bad string {body:?}"
    );
    String::from_utf8(body.to_vec()).unwrap()
}

fn int2(body: &[u8]) -> Vec<i16> {
    body.chunks(2)
        .map(|c| i16::from_be_bytes(c.try_into().unwrap()))
        .collect()
}

fn points(body: &[u8]) -> Vec<(i32, i32)> {
    body.chunks(8)
        .map(|c| {
            (
                i32::from_be_bytes(c[..4].try_into().unwrap()),
                i32::from_be_bytes(c[4..].try_into().unwrap()),
            )
        })
        .collect()
}

/// Excess-64, base-16 real with a 56-bit mantissa.
fn real8(b: &[u8]) -> f64 {
    let sign = if b[0] & 0x80 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from(b[0] & 0x7f) - 64;
    let mut mantissa = 0u64;
    for &byte in &b[1..8] {
        mantissa = (mantissa << 8) | u64::from(byte);
    }
    sign * (mantissa as f64 / 2f64.powi(56)) * 16f64.powi(exp)
}

fn check_date(body: &[u8]) {
    for t in int2(body).chunks(6) {
        assert!(t[0] >= 70, "year {}", t[0]);
        assert!((1..=12).contains(&t[1]), "month {}", t[1]);
        assert!((1..=31).contains(&t[2]), "day {}", t[2]);
        assert!((0..24).contains(&t[3]) && (0..60).contains(&t[4]) && (0..60).contains(&t[5]));
    }
}

fn parse(data: &[u8]) -> BTreeMap<String, Structure> {
    let mut r = Records { data, pos: 0 };
    r.expect(HEADER, 2);
    check_date(r.expect(BGNLIB, 24));
    r.string(LIBNAME);
    let units = r.expect(UNITS, 16);
    let close = |a: f64, b: f64| ((a - b) / b).abs() < 1e-12;
    assert!(close(real8(&units[..8]), 1e-3), "{}", real8(&units[..8]));
    assert!(close(real8(&units[8..]), 1e-9), "{}", real8(&units[8..]));

    let mut structures = BTreeMap::new();
    loop {
        let (kind, body) = r.next();
        if kind == ENDLIB {
            assert!(body.is_empty());
            break;
        }
        assert_eq!(kind, BGNSTR);
        assert_eq!(body.len(), 24, "BGNSTR length");
        check_date(body);
        let name = r.string(STRNAME);
        let mut s = Structure::default();
        loop {
            let (kind, body) = r.next();
            assert!(kind == ENDSTR || body.is_empty());
            if kind == ENDSTR {
                break;
            } else if kind == BOUNDARY {
                let layer = int2(r.expect(LAYER, 2))[0];
                let datatype = int2(r.expect(DATATYPE, 2))[0];
                let xy = points(r.expect(XY, 40));
                assert_eq!(xy[0], xy[4], "boundary not closed");
                r.expect(ENDEL, 0);
                s.boundaries.push((layer, datatype, xy));
            } else if kind == SREF {
                let target = r.string(SNAME);
                let at = points(r.expect(XY, 8))[0];
                r.expect(ENDEL, 0);
                s.refs.push((target, at));
            } else {
                panic!("unexpected record {kind:?} in structure {name}");
            }
        }
        assert!(structures.insert(name, s).is_none(), "duplicate structure");
    }
    assert_eq!(r.pos, data.len(), "bytes after ENDLIB");

    for s in structures.values() {
        for (target, _) in &s.refs {
            assert!(structures.contains_key(target), "missing {target}");
        }
    }
    structures
}

/// The polygons in TOP must be exactly the patterns asked for.
fn check(output: &GDSIIOutput) {
    let structures = parse(&generate_gdsii(output));
    let top = &structures["TOP"];
    assert!(top.boundaries.is_empty());

    let mut got = Vec::new();
    let mut referenced = BTreeSet::new();
    for (target, at) in &top.refs {
        assert_eq!(*at, (0, 0));
        assert!(referenced.insert(target.clone()), "placed twice");
        let s = &structures[target];
        assert!(s.refs.is_empty());
        for (layer, datatype, xy) in &s.boundaries {
            assert_eq!(*datatype, 0);
            got.push((i64::from(*layer), xy.clone()));
        }
    }
    assert_eq!(referenced.len() + 1, structures.len(), "orphan structure");

    let mut want: Vec<(i64, Vec<(i32, i32)>)> = output
        .patterns
        .iter()
        .map(|p| {
            let (x0, y0) = (p.x as i32, p.y as i32);
            let (x1, y1) = (x0 + p.width as i32, y0 + p.height as i32);
            (
                i64::from(p.layer),
                vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)],
            )
        })
        .collect();
    got.sort();
    want.sort();
    assert_eq!(got, want);
}

fn assignment(pairs: &[(&str, TernaryWeight)]) -> Assignment {
    let mut a = Assignment::new();
    for (name, v) in pairs {
        a.values.insert(name.to_string(), *v);
    }
    a
}

fn many(n: usize) -> Vec<(String, TernaryWeight)> {
    let w = [TernaryWeight::Neg, TernaryWeight::Zero, TernaryWeight::Pos];
    (0..n).map(|i| (format!("v{i:03}"), w[i % 3])).collect()
}

fn many_assignment(n: usize, reverse: bool) -> Assignment {
    let mut pairs = many(n);
    if reverse {
        pairs.reverse();
    }
    let mut a = Assignment::new();
    a.values.extend(pairs);
    a
}

#[test]
fn empty_library() {
    check(&GDSIIOutput::new());
}

#[test]
fn generated_patterns_of_many_sizes() {
    for n in [1, 2, 3, 4, 11, 12, 40] {
        let a = many_assignment(n, false);
        check(&generate_patterns(&a));
        for size in [1, 7, 500, 1000, 65_537] {
            check(&generate_patterns_with_size(&a, size));
        }
    }
}

#[test]
fn hand_made_patterns_keep_their_coordinates() {
    let mut out = GDSIIOutput::new();
    for (x, y, layer, width, height) in [
        (1, 3, 1, 500, 500),
        (-501, 777, 2, 1, 9),
        (1_000_000, -1_000_000, 63, 250, 125),
        (-2_147_483_648, 2_147_483_146, 32_767, 500, 501),
    ] {
        out.patterns.push(ViaPattern {
            x,
            y,
            layer,
            width,
            height,
        });
    }
    check(&out);
}

#[test]
fn layer_follows_variable_name() {
    let a = assignment(&[
        ("c", TernaryWeight::Pos),
        ("a", TernaryWeight::Neg),
        ("b", TernaryWeight::Zero),
    ]);
    let p = generate_patterns(&a);
    let got: Vec<_> = p.patterns.iter().map(|p| (p.layer, p.x, p.y)).collect();
    assert_eq!(got, [(1, -500, 0), (2, 0, 1000), (3, 500, 2000)]);
}

#[test]
fn output_is_the_same_every_time() {
    let first = generate_gdsii(&generate_patterns(&many_assignment(40, false)));
    for i in 0..50 {
        let again = generate_gdsii(&generate_patterns(&many_assignment(40, i % 2 == 0)));
        assert!(again == first, "run {i} differs");
    }
}

/// Fixed bytes, so that a change between two processes or builds is caught too.
#[test]
fn golden_bytes() {
    let mut out = GDSIIOutput::new();
    out.patterns.push(ViaPattern {
        x: 0,
        y: 0,
        layer: 1,
        width: 500,
        height: 500,
    });
    let hex: String = generate_gdsii(&out)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    // 1970-01-01 00:00:00, for both modification and access.
    let date = "07b200010001000000000000".repeat(2);
    let want = [
        "000600020258",
        &format!("001c0102{date}"),
        "00120206",
        "6775617264326d61736b5f6c6962",
        "001403053e4189374bc6a7f03944b82fa09b5a54",
        &format!("001c0502{date}"),
        "00100606",
        "5649415f4c415945525f3100",
        "00040800",
        "00060d020001",
        "00060e020000",
        "002c1003",
        "0000000000000000",
        "000001f400000000",
        "000001f4000001f4",
        "00000000000001f4",
        "0000000000000000",
        "00041100",
        "00040700",
        &format!("001c0502{date}"),
        "00080606",
        "544f5000",
        "00040a00",
        "00101206",
        "5649415f4c415945525f3100",
        "000c10030000000000000000",
        "00041100",
        "00040700",
        "00040400",
    ]
    .concat();
    assert_eq!(hex, want);
}
