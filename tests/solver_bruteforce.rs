//! Compare `solve_csp` with exhaustive search on many small random problems.

use guard2mask::*;

const W: [TernaryWeight; 3] = [TernaryWeight::Neg, TernaryWeight::Zero, TernaryWeight::Pos];

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 32) % n
    }
}

#[derive(Clone, Copy)]
struct Shape {
    min_vars: u64,
    max_vars: u64,
    max_constraints: u64,
    /// Allow constraints of a variable with itself and with undeclared names.
    odd_names: bool,
}

fn random_csp(rng: &mut Rng, shape: Shape) -> CSP {
    let mut csp = CSP::new();
    let n = shape.min_vars + rng.below(shape.max_vars - shape.min_vars + 1);
    for i in 0..n {
        let mut domain = W.to_vec();
        domain.rotate_left(rng.below(3) as usize);
        let size = match rng.below(20) {
            0 => 0,
            1..=2 => 1,
            3..=7 => 2,
            _ => 3,
        };
        domain.truncate(size);
        csp.add_variable(&format!("v{i}"), domain);
    }
    for _ in 0..rng.below(shape.max_constraints + 1) {
        let (a, b) = if shape.odd_names {
            (rng.below(n + 1), rng.below(n + 1))
        } else if n < 2 {
            break;
        } else {
            let a = rng.below(n);
            (a, (a + 1 + rng.below(n - 1)) % n)
        };
        let (a, b) = (format!("v{a}"), format!("v{b}"));
        let (x, y) = (W[rng.below(3) as usize], W[rng.below(3) as usize]);
        if rng.below(2) == 0 {
            csp.add_imply(&a, x, &b, y);
        } else {
            csp.add_forbid_both(&a, x, &b, y);
        }
    }
    csp
}

/// The meaning of the constraints, stated here and not taken from the solver.
fn holds(csp: &CSP, a: &Assignment) -> bool {
    csp.constraints.iter().all(|c| match c {
        CSPConstraint::Imply {
            var1,
            val1,
            var2,
            val2,
        } => a.values.get(var1) != Some(val1) || a.values.get(var2) == Some(val2),
        CSPConstraint::ForbidBoth {
            var1,
            val1,
            var2,
            val2,
        } => !(a.values.get(var1) == Some(val1) && a.values.get(var2) == Some(val2)),
    })
}

fn brute_force(csp: &CSP, i: usize, a: &mut Assignment) -> bool {
    if i == csp.variables.len() {
        return holds(csp, a);
    }
    let name = &csp.variables[i];
    for &v in &csp.domains[name] {
        a.values.insert(name.clone(), v);
        if brute_force(csp, i + 1, a) {
            return true;
        }
    }
    a.values.remove(name);
    false
}

fn run(seed: u64, count: usize, shape: Shape) {
    let mut rng = Rng(seed);
    let (mut sat, mut unsound, mut missed, mut unstable) = (0, 0, 0, 0);
    for _ in 0..count {
        let csp = random_csp(&mut rng, shape);
        let exists = brute_force(&csp, 0, &mut Assignment::new());
        sat += usize::from(exists);
        let got = solve_csp(&csp);
        match &got {
            Some(a) => {
                let in_domains = a.values.len() == csp.variables.len()
                    && a.values.iter().all(|(k, v)| csp.domains[k].contains(v));
                if !in_domains || !holds(&csp, a) {
                    unsound += 1;
                }
            }
            None => missed += usize::from(exists),
        }
        let again = solve_csp(&csp.clone());
        if got.map(|a| a.values) != again.map(|a| a.values) {
            unstable += 1;
        }
    }
    println!("{count} problems, {sat} satisfiable: {unsound} unsound, {missed} missed, {unstable} unstable");
    assert_eq!((unsound, missed, unstable), (0, 0, 0));
    assert!(
        sat > count / 20 && sat < count - count / 20,
        "one-sided sample"
    );
}

#[test]
fn small_problems() {
    run(
        0x9e37_79b9_7f4a_7c15,
        20_000,
        Shape {
            min_vars: 1,
            max_vars: 5,
            max_constraints: 10,
            odd_names: false,
        },
    );
}

#[test]
fn small_problems_with_self_and_undeclared_names() {
    run(
        0xd1b5_4a32_d192_ed03,
        20_000,
        Shape {
            min_vars: 1,
            max_vars: 5,
            max_constraints: 10,
            odd_names: true,
        },
    );
}

#[test]
fn larger_tighter_problems() {
    run(
        0x2545_f491_4f6c_dd1d,
        5_000,
        Shape {
            min_vars: 6,
            max_vars: 9,
            max_constraints: 40,
            odd_names: false,
        },
    );
}

#[test]
fn imply_is_one_way() {
    // x = Neg => y = Neg does not force x when y is Neg.
    let mut csp = CSP::new();
    csp.add_variable("x", vec![TernaryWeight::Pos]);
    csp.add_variable("y", vec![TernaryWeight::Neg]);
    csp.add_imply("x", TernaryWeight::Neg, "y", TernaryWeight::Neg);
    assert!(solve_csp(&csp).is_some());
}
