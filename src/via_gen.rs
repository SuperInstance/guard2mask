//! Via pattern generator for GDSII output.
//!
//! Lays out one square for each assigned variable: 500nm × 500nm by default,
//! on layers 1-3. The result is a picture of the assignment, not a circuit.

use crate::types::*;
use std::collections::BTreeMap;

/// Default via size in database units (500nm at 1nm/DBU = 500 DBU)
const VIA_SIZE: u64 = 500;

/// Generate via patterns from a CSP assignment.
/// Each variable becomes one square via. Variables are taken in name order,
/// which fixes the layer and position of each one.
pub fn generate_patterns(assignment: &Assignment) -> GDSIIOutput {
    generate_patterns_with_size(assignment, VIA_SIZE)
}

/// Generate via patterns with custom via size
pub fn generate_patterns_with_size(assignment: &Assignment, via_size_nm: u64) -> GDSIIOutput {
    let mut output = GDSIIOutput::new();
    let size = via_size_nm as i64;
    let mut x: i64 = 0;
    let mut y: i64 = 0;

    let sorted: BTreeMap<_, _> = assignment.values.iter().collect();
    for (i, val) in sorted.values().enumerate() {
        let layer = ((i as u32) % 3) + 1; // Alternate layers 1-3
        let offset = match val {
            TernaryWeight::Neg => -size, // left of center
            TernaryWeight::Zero => 0,    // centered
            TernaryWeight::Pos => size,  // right of center
        };

        output.patterns.push(ViaPattern {
            x: x + offset,
            y,
            layer,
            width: via_size_nm,
            height: via_size_nm,
        });

        // Move up, and start a new column after 11 vias
        y += size * 2;
        if y > size * 20 {
            y = 0;
            x += size * 6; // horizontal spacing between columns
        }
    }

    // Add metadata
    output
        .metadata
        .insert("via_size_nm".to_string(), via_size_nm.to_string());
    output.metadata.insert(
        "total_vias".to_string(),
        assignment.values.len().to_string(),
    );
    output
        .metadata
        .insert("library".to_string(), "guard2mask_lib".to_string());

    output
}

/// Generate a GDSII binary file from a solved assignment
pub fn generate_gdsii_file(assignment: &Assignment, path: &str) -> std::io::Result<()> {
    let patterns = generate_patterns(assignment);
    let gdsii = try_generate_gdsii(&patterns)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    write_gdsii_file(path, &gdsii)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_empty() {
        let result = generate_patterns(&Assignment::new());
        assert!(result.patterns.is_empty());
    }

    #[test]
    fn generate_single_via() {
        let mut assign = Assignment::new();
        assign
            .values
            .insert("throttle".to_string(), TernaryWeight::Zero);
        let result = generate_patterns(&assign);
        assert_eq!(result.patterns.len(), 1);
        let p = &result.patterns[0];
        assert_eq!(p.width, VIA_SIZE);
        assert_eq!(p.height, VIA_SIZE);
        assert_eq!(p.layer, 1);
        // Zero value should be centered
        assert_eq!(p.x, 0);
        assert_eq!(p.y, 0);
    }

    #[test]
    fn generate_three_vias_different_layers() {
        let mut assign = Assignment::new();
        assign.values.insert("a".to_string(), TernaryWeight::Neg);
        assign.values.insert("b".to_string(), TernaryWeight::Zero);
        assign.values.insert("c".to_string(), TernaryWeight::Pos);
        let result = generate_patterns(&assign);
        assert_eq!(result.patterns.len(), 3);
        // Layers should be 1, 2, 3
        for (i, p) in result.patterns.iter().enumerate() {
            assert_eq!(p.layer, ((i as u32) % 3) + 1);
        }
    }

    #[test]
    fn generate_gdsii_binary() {
        let mut assign = Assignment::new();
        assign
            .values
            .insert("throttle".to_string(), TernaryWeight::Neg);
        assign
            .values
            .insert("engine_rpm".to_string(), TernaryWeight::Zero);
        assign
            .values
            .insert("rudder".to_string(), TernaryWeight::Pos);
        let patterns = generate_patterns(&assign);
        let binary = generate_gdsii(&patterns);
        assert!(binary.len() > 100, "GDSII binary too short");
        // Verify ASCII strings are present
        let ascii = String::from_utf8_lossy(&binary);
        assert!(ascii.contains("guard2mask_lib"), "Missing library name");
        assert!(ascii.contains("VIA_LAYER_1"), "Missing VIA_LAYER_1");
        assert!(ascii.contains("TOP"), "Missing TOP structure");
    }

    #[test]
    fn generate_with_custom_size() {
        let mut assign = Assignment::new();
        assign.values.insert("x".to_string(), TernaryWeight::Pos);
        let result = generate_patterns_with_size(&assign, 1000);
        assert_eq!(result.patterns[0].width, 1000);
        assert_eq!(result.patterns[0].height, 1000);
        // Pos should be offset right
        assert_eq!(result.patterns[0].x, 1000);
    }
}
