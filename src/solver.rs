//! CSP solver with backtracking search
//!
//! Implements:
//! - AC-3 preprocessing for domain reduction
//! - Recursive backtracking with MRV heuristic
//! - Forward checking (arc consistency propagation)
//! - Conflict-directed backjumping
//!
//! The solver takes a `CSP` definition and produces an `Assignment`,
//! or returns `None` if no satisfying assignment exists.

use crate::parser::{Check, Constraint};
use crate::types::*;
use std::collections::{HashMap, HashSet};

type Domains = HashMap<String, Vec<TernaryWeight>>;
/// For each variable, the assigned variables that removed values from its domain.
type Pruners = HashMap<String, HashSet<String>>;

/// Solve a CSP using full backtracking search with heuristics.
///
/// Returns `Some(Assignment)` if a satisfying assignment exists, `None` otherwise.
/// The same problem always gives the same answer.
///
/// A variable named by a constraint but never added has no value: an `Imply`
/// whose conclusion names it forces the premise to be false.
pub fn solve_csp(csp: &CSP) -> Option<Assignment> {
    // Phase 1: AC-3 preprocessing to reduce domains
    let mut domains = ac3_preprocess(csp);

    // If any domain is empty or missing, the problem is unsolvable
    if csp
        .variables
        .iter()
        .any(|v| domains.get(v).is_none_or(|d| d.is_empty()))
    {
        return None;
    }

    // Phase 2: Backtracking search with MRV, forward checking and backjumping
    let mut assignment = Assignment::new();
    backtrack(csp, &mut domains, &mut Pruners::new(), &mut assignment).ok()?;
    Some(assignment)
}

/// The two variables of a constraint.
fn endpoints(c: &CSPConstraint) -> (&str, &str) {
    match c {
        CSPConstraint::Imply { var1, var2, .. } | CSPConstraint::ForbidBoth { var1, var2, .. } => {
            (var1, var2)
        }
    }
}

/// Whether a constraint holds when `value_of` gives each variable its value,
/// or `None` for a variable that has no value.
fn satisfied(c: &CSPConstraint, value_of: impl Fn(&str) -> Option<TernaryWeight>) -> bool {
    match c {
        CSPConstraint::Imply {
            var1,
            val1,
            var2,
            val2,
        } => value_of(var1) != Some(*val1) || value_of(var2) == Some(*val2),
        CSPConstraint::ForbidBoth {
            var1,
            val1,
            var2,
            val2,
        } => !(value_of(var1) == Some(*val1) && value_of(var2) == Some(*val2)),
    }
}

/// AC-3 arc consistency preprocessing.
///
/// First applies the constraints that concern a single declared variable, then
/// repeatedly removes values that no value of a neighbour can support.
fn ac3_preprocess(csp: &CSP) -> Domains {
    let mut domains: Domains = csp.domains.clone();
    let declared: HashSet<&str> = csp.variables.iter().map(String::as_str).collect();
    let mut arcs: Vec<(&str, &str)> = Vec::new();

    for c in &csp.constraints {
        let (a, b) = endpoints(c);
        match (declared.contains(a), declared.contains(b)) {
            (true, true) if a != b => arcs.extend([(a, b), (b, a)]),
            (false, false) => {}
            (has_a, _) => {
                let only = if has_a { a } else { b };
                if let Some(domain) = domains.get_mut(only) {
                    domain.retain(|&v| satisfied(c, |name| (name == only).then_some(v)));
                }
            }
        }
    }

    let mut queue = arcs.clone();
    while let Some((xi, xj)) = queue.pop() {
        if revise(&mut domains, xi, xj, csp) {
            if domains.get(xi).is_none_or(|d| d.is_empty()) {
                break; // domain wiped out: inconsistent
            }
            queue.extend(arcs.iter().filter(|&&(_, to)| to == xi));
        }
    }

    domains
}

/// Revise domain of xi based on the constraints with xj.
/// Returns true if domain of xi was changed.
fn revise(domains: &mut Domains, xi: &str, xj: &str, csp: &CSP) -> bool {
    let (Some(values_xi), Some(values_xj)) = (domains.get(xi), domains.get(xj)) else {
        return false;
    };

    let new_domain: Vec<TernaryWeight> = values_xi
        .iter()
        .copied()
        .filter(|&vi| {
            values_xj
                .iter()
                .any(|&vj| check_consistency_pair(xi, vi, xj, vj, csp))
        })
        .collect();

    let changed = new_domain.len() != values_xi.len();
    if changed {
        domains.insert(xi.to_string(), new_domain);
    }
    changed
}

/// Check if a pair of assignments satisfies all constraints between xi and xj
fn check_consistency_pair(
    xi: &str,
    vi: TernaryWeight,
    xj: &str,
    vj: TernaryWeight,
    csp: &CSP,
) -> bool {
    csp.constraints
        .iter()
        .filter(|c| {
            let ends = endpoints(c);
            ends == (xi, xj) || ends == (xj, xi)
        })
        .all(|c| satisfied(c, |name| Some(if name == xi { vi } else { vj })))
}

/// Recursive backtracking with MRV, forward checking, and conflict-directed backjumping.
///
/// On failure, returns the assigned variables that together rule out every
/// solution. A caller whose variable is not among them can jump past it.
fn backtrack(
    csp: &CSP,
    domains: &mut Domains,
    pruners: &mut Pruners,
    assignment: &mut Assignment,
) -> Result<(), HashSet<String>> {
    let unassigned: Vec<&str> = csp
        .variables
        .iter()
        .filter(|v| !assignment.values.contains_key(v.as_str()))
        .map(|v| v.as_str())
        .collect();

    // Forward checking keeps every remaining value consistent with the
    // assigned ones, so a full assignment is a solution.
    if unassigned.is_empty() {
        return Ok(());
    }

    // MRV: pick the variable with smallest current domain
    let var = select_mrv_variable(domains, &unassigned);
    let values = domains[var].clone();

    // Values already missing from this domain are part of any failure here.
    let mut conflicts = pruners.get(var).cloned().unwrap_or_default();

    for value in values {
        assignment.values.insert(var.to_string(), value);
        let saved_pruners = pruners.clone();
        let (saved_domains, wiped) = forward_check(csp, domains, pruners, assignment, var);

        let outcome = match wiped {
            Some(other) => Err(pruners[&other].clone()),
            None => backtrack(csp, domains, pruners, assignment),
        };
        if outcome.is_ok() {
            return Ok(());
        }

        // Undo the assignment and the forward checking
        domains.extend(saved_domains);
        *pruners = saved_pruners;
        assignment.values.remove(var);

        if let Err(mut reason) = outcome {
            if !reason.remove(var) {
                // This variable played no part: jump straight back.
                return Err(reason);
            }
            conflicts.extend(reason);
        }
    }

    Err(conflicts)
}

/// MRV heuristic: select the unassigned variable with the smallest current domain.
fn select_mrv_variable<'a>(domains: &Domains, unassigned: &[&'a str]) -> &'a str {
    let mut best_var = unassigned[0];
    let mut best_size = usize::MAX;

    for &v in unassigned {
        if let Some(dom) = domains.get(v) {
            if dom.len() < best_size {
                best_size = dom.len();
                best_var = v;
            }
        }
    }

    best_var
}

/// Forward checking: after assigning `var`, prune domains of unassigned variables
/// that are connected to `var` by constraints.
///
/// Returns the old domains of the pruned variables, and the name of a variable
/// whose domain became empty, if any.
fn forward_check(
    csp: &CSP,
    domains: &mut Domains,
    pruners: &mut Pruners,
    assignment: &Assignment,
    var: &str,
) -> (Domains, Option<String>) {
    let mut saved = Domains::new();
    let value = assignment.values[var];

    for c in &csp.constraints {
        let (a, b) = endpoints(c);
        let other = if a == var {
            b
        } else if b == var {
            a
        } else {
            continue;
        };
        if other == var || assignment.values.contains_key(other) {
            continue;
        }
        let Some(domain) = domains.get_mut(other) else {
            continue; // never declared: handled by preprocessing
        };
        let before = domain.clone();
        domain.retain(|&v| satisfied(c, |name| Some(if name == var { value } else { v })));
        if domain.len() != before.len() {
            let empty = domain.is_empty();
            saved.entry(other.to_string()).or_insert(before);
            pruners
                .entry(other.to_string())
                .or_default()
                .insert(var.to_string());
            if empty {
                return (saved, Some(other.to_string()));
            }
        }
    }

    (saved, None)
}

/// Format the solver result as a human-readable string
pub fn format_assignment(assignment: &Assignment) -> String {
    let mut s = String::new();
    s.push_str("=== CSP Solution ===\n");
    let mut sorted: Vec<_> = assignment.values.iter().collect();
    sorted.sort_by_key(|(var, _)| *var);
    for (var, val) in sorted {
        s.push_str(&format!("  {} = {}\n", var, val.name()));
    }
    s
}

/// Legacy solver: compile GUARD constraints to assignment (stub with CSP bridge)
pub fn solve(constraints: &[Constraint]) -> Result<Assignment, String> {
    // Build a CSP from the constraints and solve it
    let mut csp = CSP::new();

    for c in constraints {
        for check in &c.checks {
            if let Check::Range { .. } = check {
                // Stub: one free variable for each range check. The bounds
                // are not turned into CSP constraints.
                csp.add_variable(
                    &format!("range_{}", c.name),
                    vec![TernaryWeight::Neg, TernaryWeight::Zero, TernaryWeight::Pos],
                );
            }
        }
    }

    // Run CSP solver
    match solve_csp(&csp) {
        Some(assignment) => Ok(assignment),
        None => Err("No satisfying assignment found".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solve_basic_imply() {
        let mut csp = CSP::new();
        csp.add_variable(
            "throttle",
            vec![TernaryWeight::Neg, TernaryWeight::Zero, TernaryWeight::Pos],
        );
        csp.add_variable(
            "engine_rpm",
            vec![TernaryWeight::Neg, TernaryWeight::Zero, TernaryWeight::Pos],
        );

        // Imply: throttle = Neg => engine_rpm = Neg
        csp.add_imply(
            "throttle",
            TernaryWeight::Neg,
            "engine_rpm",
            TernaryWeight::Neg,
        );

        let result = solve_csp(&csp);
        assert!(result.is_some(), "CSP should be solvable");
        let a = result.unwrap();
        // If throttle is Neg, engine_rpm must be Neg
        if a.values.get("throttle") == Some(&TernaryWeight::Neg) {
            assert_eq!(a.values.get("engine_rpm"), Some(&TernaryWeight::Neg));
        }
    }

    #[test]
    fn solve_forbid_both() {
        let mut csp = CSP::new();
        csp.add_variable("a", vec![TernaryWeight::Neg, TernaryWeight::Pos]);
        csp.add_variable("b", vec![TernaryWeight::Neg, TernaryWeight::Pos]);

        csp.add_forbid_both("a", TernaryWeight::Pos, "b", TernaryWeight::Pos);

        let result = solve_csp(&csp);
        assert!(result.is_some(), "CSP should be solvable");
        let a = result.unwrap();
        // a and b can't both be Pos
        assert!(
            !(a.values.get("a") == Some(&TernaryWeight::Pos)
                && a.values.get("b") == Some(&TernaryWeight::Pos))
        );
    }

    #[test]
    fn solve_unsatisfiable() {
        let mut csp = CSP::new();
        csp.add_variable("x", vec![TernaryWeight::Zero]);
        csp.add_variable("y", vec![TernaryWeight::Pos]);

        csp.add_imply("x", TernaryWeight::Zero, "y", TernaryWeight::Neg);
        // y can never be Neg since domain is [Pos]

        let result = solve_csp(&csp);
        assert!(result.is_none(), "Unexpectedly solvable");
    }

    #[test]
    fn solve_throttle_controller() {
        let mut csp = CSP::new();
        csp.add_variable(
            "throttle_position",
            vec![TernaryWeight::Neg, TernaryWeight::Zero, TernaryWeight::Pos],
        );
        csp.add_variable(
            "engine_rpm",
            vec![TernaryWeight::Neg, TernaryWeight::Zero, TernaryWeight::Pos],
        );
        csp.add_variable(
            "rudder_angle",
            vec![TernaryWeight::Neg, TernaryWeight::Zero, TernaryWeight::Pos],
        );

        csp.add_imply(
            "throttle_position",
            TernaryWeight::Neg,
            "engine_rpm",
            TernaryWeight::Neg,
        );
        csp.add_forbid_both(
            "throttle_position",
            TernaryWeight::Pos,
            "engine_rpm",
            TernaryWeight::Neg,
        );

        let result = solve_csp(&csp);
        assert!(result.is_some(), "Throttle CSP should be solvable");
    }

    #[test]
    fn test_ac3_preprocessing() {
        let mut csp = CSP::new();
        csp.add_variable("x", vec![TernaryWeight::Neg, TernaryWeight::Pos]);
        csp.add_variable("y", vec![TernaryWeight::Pos]);

        csp.add_imply("x", TernaryWeight::Neg, "y", TernaryWeight::Pos);

        let domains = ac3_preprocess(&csp);
        // x should still have both Neg and Pos (both work with y=Pos)
        assert_eq!(domains["x"].len(), 2);
        // y should still have Pos
        assert_eq!(domains["y"].len(), 1);
    }

    #[test]
    fn solve_empty_csp() {
        let csp = CSP::new();
        let result = solve_csp(&csp);
        assert!(result.is_some(), "Empty CSP should be solvable");
    }
}
