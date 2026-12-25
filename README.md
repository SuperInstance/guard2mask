# guard2mask

**GUARD DSL to GDSII mask compiler — compiles safety constraints to silicon via patterns.**

Translates human-readable safety constraints (GUARD DSL) into FLUX bytecode, and writes solved CSPs as GDSII via patterns for FLUX-LUCID hardware.

The GDSII layout is one square for each variable. It is a picture of the answer, not a circuit.

## GUARD DSL Example

```guard
constraint eVTOL_altitude @priority(HARD) {
    range(0, 150)
    whitelist(HOVER, ASCEND, DESCEND, LAND, EMERGENCY)
    bitmask(0x3F)
    thermal(2.5)
}
```

## Constraint Types

| Check | Syntax | Compiles To |
|-------|--------|-------------|
| Range bounds | `range(min, max)` | BITMASK_RANGE + ASSERT |
| Allowed values | `whitelist(v1, v2)` | Sequential EQ + OR |
| Bit mask | `bitmask(mask)` | AND + ASSERT |
| Power budget | `thermal(budget_w)` | CMP_GE + ASSERT |
| Active neurons | `sparsity(min_count)` | CMP_GE + ASSERT |

The bytecode compiler is incomplete. It stores each number in one byte, so `range(0, 15000)` becomes 0 to 255 and `thermal(2.5)` becomes 2. Unknown checks are skipped without an error.

## Priority Levels

- `@priority(HARD)` — Never relax, always enforced
- `@priority(SOFT)` — May weaken under conflict
- `@priority(DEFAULT)` — Relax first under resource pressure

The priorities are read and counted. Nothing relaxes a constraint yet.

## Usage

```rust,no_run
use guard2mask::{compile, generate_gdsii_file, parse_guard, solve_csp, CSP, TernaryWeight};

// GUARD source to FLUX bytecode
let items = parse_guard("constraint alt @priority(HARD) { range(0, 150) }").unwrap();
let program = compile(&items);
assert_eq!(program.constraint_count, 1);

// CSP to GDSII
let mut csp = CSP::new();
csp.add_variable("throttle", vec![TernaryWeight::Neg, TernaryWeight::Pos]);
let assignment = solve_csp(&csp).expect("no solution");
generate_gdsii_file(&assignment, "out.gds")?;
# Ok::<(), std::io::Error>(())
```

GUARD constraints are not yet turned into CSP constraints. `solve(&constraints)` makes one free variable for each `range` check and ignores the bounds.

## Checks

```bash
cargo test   # includes a strict GDSII reader and a brute-force test of the solver
cargo run --example write_gdsii -- /tmp
python tests/check_gdstk.py /tmp   # needs: pip install gdstk
```

## License

MIT OR Apache-2.0
