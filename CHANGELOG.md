## 0.1.6

- Licence: MIT, everywhere and only MIT.
- Visitor-facing README: install, latest release, version history.

# Changelog

## [0.1.5] - 2026-12-25

### Documentation

- README: install instructions, the latest version, and a version history.

## 0.1.4 — 2026-12-24

GDSII output was corrupt. Files from earlier versions should be written again.

- Record lengths count the padding byte, so no record has an odd length.
- HEADER, BGNLIB and BGNSTR have the right number of fields.
- UNITS are GDSII reals, not IEEE doubles, and say 1 nm database units and 1 um user units.
- References use SNAME, not STRNAME.
- Positions are no longer divided by two.
- Fixed timestamps, and variables and layers in sorted order: the same input gives the same bytes.
- New `try_generate_gdsii` returns an error for a zero size, a layer above 32767 or a corner outside 32 bits. `generate_gdsii` now panics on these instead of writing a wrong file.

The CSP solver missed solutions.

- `Imply` was also applied backwards in AC-3 and forward checking.
- Backjumping dropped the variables that had caused a failure.
- A constraint between a variable and itself is now handled.
- `solve_csp` may return a different (valid) solution than before.

`format_assignment` and `format_gdsii_summary` list entries in sorted order.

## 0.1.3 — 2026-05-04
- GUARD parser rewrite: cleaner tokenizer, better error spans
- Conflict resolution for overlapping mask regions
- Improved GDSII output layer assignment

## 0.1.2 — 2026-05-01
- Bug fixes in polygon boolean operations

## 0.1.1 — 2026-04-29
- Added boundary constraint support

## 0.1.0 — 2026-04-28
- Initial release: GUARD DSL to GDSII mask compiler
