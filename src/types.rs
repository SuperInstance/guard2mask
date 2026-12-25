//! Core types for GUARD DSL, CSP solver, and mask compilation.

use std::collections::{BTreeMap, HashMap};

/// Ternary weight values: -1, 0, +1
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TernaryWeight {
    Neg,
    Zero,
    Pos,
}

impl TernaryWeight {
    pub fn name(&self) -> &str {
        match self {
            TernaryWeight::Neg => "Neg",
            TernaryWeight::Zero => "Zero",
            TernaryWeight::Pos => "Pos",
        }
    }
}

/// CSP variable assignment
#[derive(Debug, Clone, Default)]
pub struct Assignment {
    pub values: HashMap<String, TernaryWeight>,
}

impl Assignment {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Via pattern for GDSII output
#[derive(Debug, Clone, PartialEq)]
pub struct ViaPattern {
    pub x: i64,
    pub y: i64,
    pub layer: u32,
    pub width: u64,
    pub height: u64,
}

/// GDSII output structure
#[derive(Debug, Clone, Default)]
pub struct GDSIIOutput {
    pub patterns: Vec<ViaPattern>,
    pub metadata: HashMap<String, String>,
}

impl GDSIIOutput {
    pub fn new() -> Self {
        Self::default()
    }
}

// ============================================================
// CSP (Constraint Satisfaction Problem) types
// ============================================================

/// CSP constraint types for the solver
#[derive(Debug, Clone)]
pub enum CSPConstraint {
    /// If var1 == val1, then var2 must be == val2
    Imply {
        var1: String,
        val1: TernaryWeight,
        var2: String,
        val2: TernaryWeight,
    },
    /// Forbid both var1 == val1 AND var2 == val2 simultaneously
    ForbidBoth {
        var1: String,
        val1: TernaryWeight,
        var2: String,
        val2: TernaryWeight,
    },
}

impl CSPConstraint {
    /// Get all variable names involved in this constraint
    pub fn variables(&self) -> Vec<&str> {
        match self {
            CSPConstraint::Imply { var1, var2, .. } => vec![var1.as_str(), var2.as_str()],
            CSPConstraint::ForbidBoth { var1, var2, .. } => vec![var1.as_str(), var2.as_str()],
        }
    }
}

/// A constraint satisfaction problem
#[derive(Debug, Clone)]
pub struct CSP {
    pub variables: Vec<String>,
    pub domains: HashMap<String, Vec<TernaryWeight>>,
    pub constraints: Vec<CSPConstraint>,
}

impl Default for CSP {
    fn default() -> Self {
        Self::new()
    }
}

impl CSP {
    pub fn new() -> Self {
        CSP {
            variables: Vec::new(),
            domains: HashMap::new(),
            constraints: Vec::new(),
        }
    }

    /// Add a variable with its allowed domain values
    pub fn add_variable(&mut self, name: &str, domain: Vec<TernaryWeight>) {
        self.variables.push(name.to_string());
        self.domains.insert(name.to_string(), domain);
    }

    /// Add an implication constraint: if var1 == val1 then var2 == val2
    pub fn add_imply(&mut self, var1: &str, val1: TernaryWeight, var2: &str, val2: TernaryWeight) {
        self.constraints.push(CSPConstraint::Imply {
            var1: var1.to_string(),
            val1,
            var2: var2.to_string(),
            val2,
        });
    }

    /// Add a forbid-both constraint: forbid var1 == val1 AND var2 == val2 simultaneously
    pub fn add_forbid_both(
        &mut self,
        var1: &str,
        val1: TernaryWeight,
        var2: &str,
        val2: TernaryWeight,
    ) {
        self.constraints.push(CSPConstraint::ForbidBoth {
            var1: var1.to_string(),
            val1,
            var2: var2.to_string(),
            val2,
        });
    }
}

// ============================================================
// GDSII Binary Writer
// ============================================================

// Each constant is the record type byte followed by the data type byte.
const HEADER: u16 = 0x0002;
const BGNLIB: u16 = 0x0102;
const LIBNAME: u16 = 0x0206;
const UNITS: u16 = 0x0305;
const ENDLIB: u16 = 0x0400;
const BGNSTR: u16 = 0x0502;
const STRNAME: u16 = 0x0606;
const ENDSTR: u16 = 0x0700;
const BOUNDARY: u16 = 0x0800;
const SREF: u16 = 0x0A00;
const LAYER: u16 = 0x0D02;
const DATATYPE: u16 = 0x0E02;
const XY: u16 = 0x1003;
const ENDEL: u16 = 0x1100;
const SNAME: u16 = 0x1206;

/// Modification and access time written to the file: 1970-01-01 00:00:00.
/// It is fixed so that the same patterns always give the same bytes.
const TIMESTAMP: [i16; 12] = [1970, 1, 1, 0, 0, 0, 1970, 1, 1, 0, 0, 0];

/// Write one record. `data` must already have an even length.
fn write_record(buf: &mut Vec<u8>, kind: u16, data: &[u8]) {
    debug_assert!(data.len() & 1 == 0);
    let total_len = (4 + data.len()) as u16;
    buf.extend_from_slice(&total_len.to_be_bytes());
    buf.extend_from_slice(&kind.to_be_bytes());
    buf.extend_from_slice(data);
}

fn write_int2(buf: &mut Vec<u8>, kind: u16, values: &[i16]) {
    let data: Vec<u8> = values.iter().flat_map(|v| v.to_be_bytes()).collect();
    write_record(buf, kind, &data);
}

fn write_xy(buf: &mut Vec<u8>, values: &[i32]) {
    let data: Vec<u8> = values.iter().flat_map(|v| v.to_be_bytes()).collect();
    write_record(buf, XY, &data);
}

/// Write an ASCII string, padded with one null to an even length.
fn write_string(buf: &mut Vec<u8>, kind: u16, s: &str) {
    let mut data = s.as_bytes().to_vec();
    if data.len() & 1 == 1 {
        data.push(0);
    }
    write_record(buf, kind, &data);
}

/// Encode a GDSII 8-byte real: a sign bit, a 7-bit excess-64 exponent of 16,
/// and a 56-bit fraction. This is not IEEE 754. The conversion is exact.
///
/// Returns `None` for infinities, NaN and magnitudes of 16^63 or more.
/// Magnitudes too small for the format become zero.
fn real8(val: f64) -> Option<[u8; 8]> {
    if !val.is_finite() {
        return None;
    }
    let bits = val.to_bits();
    let ieee_exp = ((bits >> 52) & 0x7ff) as i32;
    if ieee_exp == 0 {
        // Zero and subnormals are below the smallest GDSII real.
        return Some([0; 8]);
    }
    let significand = (bits & ((1 << 52) - 1)) | (1 << 52);
    // val = significand * 2^power = (significand << shift) * 2^-56 * 16^exp
    let power = ieee_exp - 1023 - 52;
    let shift = (power + 56).rem_euclid(4);
    let exp = (power - shift + 56) / 4 + 64;
    if exp > 127 {
        return None;
    }
    if exp < 0 {
        return Some([0; 8]);
    }
    let mut out = (significand << shift).to_be_bytes();
    out[0] = ((bits >> 63) as u8) << 7 | exp as u8;
    Some(out)
}

/// The five points of a closed rectangle, or why the pattern cannot be stored.
fn rectangle(p: &ViaPattern) -> Result<(i16, [i32; 10]), String> {
    let layer = i16::try_from(p.layer).map_err(|_| format!("layer {} is above 32767", p.layer))?;
    if p.width == 0 || p.height == 0 {
        return Err(format!("empty via: {}x{}", p.width, p.height));
    }
    let edge = |start: i64, size: u64| -> Option<(i32, i32)> {
        let end = start.checked_add(i64::try_from(size).ok()?)?;
        Some((i32::try_from(start).ok()?, i32::try_from(end).ok()?))
    };
    let (Some((x0, x1)), Some((y0, y1))) = (edge(p.x, p.width), edge(p.y, p.height)) else {
        return Err(format!(
            "via at ({}, {}) of size {}x{} does not fit 32-bit coordinates",
            p.x, p.y, p.width, p.height
        ));
    };
    Ok((layer, [x0, y0, x1, y0, x1, y1, x0, y1, x0, y0]))
}

/// Generate binary GDSII from via patterns.
///
/// One database unit is 1 nm and one user unit is 1 um.
///
/// # Panics
///
/// If a pattern cannot be stored in GDSII. See [`try_generate_gdsii`].
pub fn generate_gdsii(output: &GDSIIOutput) -> Vec<u8> {
    match try_generate_gdsii(output) {
        Ok(data) => data,
        Err(e) => panic!("cannot write GDSII: {e}"),
    }
}

/// Like [`generate_gdsii`], but returns an error for a pattern with a zero
/// size, a layer above 32767 or a corner outside the 32-bit range.
pub fn try_generate_gdsii(output: &GDSIIOutput) -> Result<Vec<u8>, String> {
    // Sorted by layer, so the file does not depend on hash order.
    let mut layers: BTreeMap<i16, Vec<[i32; 10]>> = BTreeMap::new();
    for p in &output.patterns {
        let (layer, xy) = rectangle(p)?;
        layers.entry(layer).or_default().push(xy);
    }

    let mut buf = Vec::new();
    write_int2(&mut buf, HEADER, &[600]);
    write_int2(&mut buf, BGNLIB, &TIMESTAMP);
    write_string(&mut buf, LIBNAME, "guard2mask_lib");
    // The size of a database unit in user units, then in meters.
    let mut units = Vec::new();
    for value in [1e-3, 1e-9] {
        units.extend_from_slice(&real8(value).expect("unit is in range"));
    }
    write_record(&mut buf, UNITS, &units);

    // One structure for each layer
    for (layer, rectangles) in &layers {
        write_int2(&mut buf, BGNSTR, &TIMESTAMP);
        write_string(&mut buf, STRNAME, &format!("VIA_LAYER_{layer}"));
        for xy in rectangles {
            write_record(&mut buf, BOUNDARY, &[]);
            write_int2(&mut buf, LAYER, &[*layer]);
            write_int2(&mut buf, DATATYPE, &[0]);
            write_xy(&mut buf, xy);
            write_record(&mut buf, ENDEL, &[]);
        }
        write_record(&mut buf, ENDSTR, &[]);
    }

    // Top-level structure placing all layer structures
    write_int2(&mut buf, BGNSTR, &TIMESTAMP);
    write_string(&mut buf, STRNAME, "TOP");
    for layer in layers.keys() {
        write_record(&mut buf, SREF, &[]);
        write_string(&mut buf, SNAME, &format!("VIA_LAYER_{layer}"));
        write_xy(&mut buf, &[0, 0]);
        write_record(&mut buf, ENDEL, &[]);
    }
    write_record(&mut buf, ENDSTR, &[]);
    write_record(&mut buf, ENDLIB, &[]);

    Ok(buf)
}

/// Write GDSII binary to file
pub fn write_gdsii_file(path: &str, data: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, data)
}

/// Get a human-readable summary of a GDSII output
pub fn format_gdsii_summary(output: &GDSIIOutput) -> String {
    let mut s = String::new();
    s.push_str("=== GDSII Layout Summary ===\n");
    s.push_str(&format!("Total vias: {}\n", output.patterns.len()));
    for (i, p) in output.patterns.iter().enumerate() {
        s.push_str(&format!(
            "  Via {}: layer={}, pos=({},{}), size={}x{}\n",
            i, p.layer, p.x, p.y, p.width, p.height
        ));
    }
    if !output.metadata.is_empty() {
        s.push_str("Metadata:\n");
        let sorted: BTreeMap<_, _> = output.metadata.iter().collect();
        for (k, v) in sorted {
            s.push_str(&format!("  {}: {}\n", k, v));
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decoder written from the format description, apart from `real8`.
    fn decode(b: [u8; 8]) -> f64 {
        let mut fraction = 0.0;
        for (i, byte) in b[1..].iter().enumerate() {
            fraction += f64::from(*byte) * 256f64.powi(-(i as i32) - 1);
        }
        let sign = if b[0] >= 0x80 { -1.0 } else { 1.0 };
        sign * fraction * 16f64.powi(i32::from(b[0] % 0x80) - 64)
    }

    fn round_trip(v: f64) {
        let b = real8(v).unwrap_or_else(|| panic!("{v} rejected"));
        assert_eq!(decode(b).to_bits(), v.to_bits(), "{v} -> {b:02x?}");
        assert!(b[1] >= 0x10, "{v} is not normalized: {b:02x?}");
    }

    #[test]
    fn real8_known_values() {
        for (value, bytes) in [
            (0.0, 0x0000_0000_0000_0000_u64),
            (1.0, 0x4110_0000_0000_0000),
            (-1.0, 0xC110_0000_0000_0000),
            (2.0, 0x4120_0000_0000_0000),
            (0.5, 0x4080_0000_0000_0000),
            (16.0, 0x4210_0000_0000_0000),
            (-118.625, 0xC276_A000_0000_0000),
            (1e-3, 0x3E41_8937_4BC6_A7F0),
            (1e-9, 0x3944_B82F_A09B_5A54),
        ] {
            assert_eq!(real8(value), Some(bytes.to_be_bytes()), "{value}");
        }
    }

    #[test]
    fn real8_round_trips_many_values() {
        for e in -255..=251 {
            for m in [1.0, 1.25, 1.999_999_999_999_999_8] {
                round_trip(m * 2f64.powi(e));
                round_trip(-m * 2f64.powi(e));
            }
        }
        for e in -76..=75 {
            round_trip(10f64.powi(e));
        }
        for i in 1..=10_000 {
            round_trip(f64::from(i));
            round_trip(1.0 / f64::from(i));
        }
        let mut bits: u64 = 0x0123_4567_89ab_cdef;
        let mut tried = 0;
        while tried < 100_000 {
            bits = bits.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            // Keep the binary exponent inside the GDSII range.
            let exp = 1023 - 250 + (bits >> 40) % 500;
            round_trip(f64::from_bits((bits & 0x800f_ffff_ffff_ffff) | (exp << 52)));
            tried += 1;
        }
    }

    #[test]
    fn real8_range_limits() {
        for v in [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
            16f64.powi(63),
            1e80,
        ] {
            assert_eq!(real8(v), None, "{v}");
        }
        round_trip(16f64.powi(62) * 15.0);
        round_trip(16f64.powi(-65));
        assert_eq!(real8(16f64.powi(-66)), Some([0; 8]));
        assert_eq!(real8(f64::MIN_POSITIVE / 2.0), Some([0; 8]));
    }

    #[test]
    fn gdsii_rejects_what_it_cannot_store() {
        let good = ViaPattern {
            x: 0,
            y: 0,
            layer: 1,
            width: 500,
            height: 500,
        };
        let bad = [
            ViaPattern {
                layer: 32_768,
                ..good.clone()
            },
            ViaPattern {
                width: 0,
                ..good.clone()
            },
            ViaPattern {
                height: 0,
                ..good.clone()
            },
            ViaPattern {
                x: i64::from(i32::MAX) - 499,
                ..good.clone()
            },
            ViaPattern {
                y: i64::from(i32::MIN) - 1,
                ..good.clone()
            },
            ViaPattern {
                x: i64::MAX,
                ..good.clone()
            },
            ViaPattern {
                width: u64::MAX,
                ..good.clone()
            },
        ];
        for p in bad {
            let mut out = GDSIIOutput::new();
            out.patterns.push(p.clone());
            assert!(try_generate_gdsii(&out).is_err(), "{p:?}");
        }
    }

    #[test]
    fn gdsii_empty_library() {
        let output = GDSIIOutput::new();
        let data = generate_gdsii(&output);
        // Should have header, bgnlib, libname, units, bgnstr, endstr, endlib at minimum
        assert!(
            data.len() > 40,
            "GDSII data too short: {} bytes",
            data.len()
        );
        // HEADER holds one 2-byte version number, so its length is 4 + 2 = 6
        assert_eq!(data[0..2], [0x00, 0x06], "Header record length wrong");
    }

    #[test]
    fn gdsii_with_vias() {
        let mut output = GDSIIOutput::new();
        output.patterns.push(ViaPattern {
            x: 0,
            y: 0,
            layer: 1,
            width: 500,
            height: 500,
        });
        output.patterns.push(ViaPattern {
            x: 1000,
            y: 1000,
            layer: 2,
            width: 500,
            height: 500,
        });
        let data = generate_gdsii(&output);
        assert!(
            data.len() > 100,
            "GDSII data too short: {} bytes",
            data.len()
        );
        // Should contain layer structures
        let ascii = String::from_utf8_lossy(&data);
        assert!(ascii.contains("VIA_LAYER_1"), "Missing VIA_LAYER_1");
        assert!(ascii.contains("VIA_LAYER_2"), "Missing VIA_LAYER_2");
        assert!(ascii.contains("TOP"), "Missing TOP structure");
    }
}
