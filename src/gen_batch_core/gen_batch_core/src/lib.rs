//! Batch gen planner: the pure changeset compiler core.
//!
//! Pure functions that turn a candidate module set into a stale set, a
//! conflict-domain assignment, ordered concurrency waves, a halted set, and a
//! per-module verdict report. No filesystem, no clock, no randomness.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// One candidate module of a sweep, as gathered by the wave driver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleInput {
    /// The module's name, the identity used everywhere in the outputs.
    pub name: String,
    /// The names this module declares as dependencies; only edges between two
    /// stale modules order the batch.
    pub deps: Vec<String>,
    /// The module's planned write set: the domain-owned paths a gen would stage.
    pub writes: Vec<String>,
    /// The structural-diff verdict: true when the module must regenerate.
    pub stale: bool,
}

/// A stale module together with the id of the conflict domain it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainAssignment {
    pub module: String,
    /// The domain id: the lexicographically smallest member name.
    pub domain: String,
}

/// The complete batch plan: the stale set, the domain assignment, and the
/// ordered concurrency waves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchPlan {
    /// The stale module names, sorted ascending.
    pub stale: Vec<String>,
    /// One assignment per stale module, sorted ascending by module name.
    pub domains: Vec<DomainAssignment>,
    /// The waves in order, each wave sorted ascending by name.
    pub waves: Vec<Vec<String>>,
}

/// The one way a batch plan can fail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchError {
    /// The stale modules contain a dependency cycle; carries the names still
    /// unplaced, sorted ascending.
    DependencyCycle(Vec<String>),
}

/// The outcome recorded for a stale module of a sweep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The module's gen ran and succeeded.
    Passed,
    /// The module's own gen ran and failed.
    Failed,
    /// The module never ran because a module it transitively depends on failed.
    Halted,
}

/// One stale module's verdict in the per-module report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleVerdict {
    pub module: String,
    pub verdict: Verdict,
}

/// Returns the names of the modules whose stale flag is true, sorted ascending.
pub fn stale_set(modules: &[ModuleInput]) -> Vec<String> {
    let mut names: Vec<String> = modules
        .iter()
        .filter(|m| m.stale)
        .map(|m| m.name.clone())
        .collect();
    names.sort();
    names
}

/// Groups the stale modules into conflict domains by transitive write-set
/// overlap, returning one assignment per stale module sorted ascending by name.
pub fn assign_domains(modules: &[ModuleInput]) -> Vec<DomainAssignment> {
    let stale: Vec<&ModuleInput> = sorted_stale(modules);
    let mut parent: Vec<usize> = (0..stale.len()).collect();
    let mut owner: BTreeMap<&str, usize> = BTreeMap::new();
    for (index, module) in stale.iter().enumerate() {
        for path in &module.writes {
            match owner.get(path.as_str()) {
                Some(&other) => union(&mut parent, index, other),
                None => {
                    owner.insert(path.as_str(), index);
                }
            }
        }
    }
    let mut id: BTreeMap<usize, String> = BTreeMap::new();
    for (index, module) in stale.iter().enumerate() {
        let root = find(&mut parent, index);
        let entry = id.entry(root).or_insert_with(|| module.name.clone());
        if module.name < *entry {
            *entry = module.name.clone();
        }
    }
    (0..stale.len())
        .map(|index| {
            let root = find(&mut parent, index);
            DomainAssignment {
                module: stale[index].name.clone(),
                domain: id[&root].clone(),
            }
        })
        .collect()
}

/// Produces the complete batch plan, or the dependency-cycle error when the
/// stale modules admit no valid ordering.
pub fn plan_batch(modules: &[ModuleInput]) -> Result<BatchPlan, BatchError> {
    let stale = sorted_stale(modules);
    let names: BTreeSet<&str> = stale.iter().map(|m| m.name.as_str()).collect();
    let domains = assign_domains(modules);
    let domain_of: BTreeMap<&str, &str> = domains
        .iter()
        .map(|d| (d.module.as_str(), d.domain.as_str()))
        .collect();

    let mut unplaced: Vec<&ModuleInput> = stale.clone();
    let mut placed: BTreeSet<&str> = BTreeSet::new();
    let mut waves: Vec<Vec<String>> = Vec::new();
    while !unplaced.is_empty() {
        let ready: Vec<&ModuleInput> = unplaced
            .iter()
            .copied()
            .filter(|m| {
                m.deps
                    .iter()
                    .filter(|d| names.contains(d.as_str()))
                    .all(|d| placed.contains(d.as_str()))
            })
            .collect();
        if ready.is_empty() {
            let mut stuck: Vec<String> = unplaced.iter().map(|m| m.name.clone()).collect();
            stuck.sort();
            return Err(BatchError::DependencyCycle(stuck));
        }
        let mut occupied: BTreeSet<&str> = BTreeSet::new();
        let mut wave: Vec<String> = Vec::new();
        for module in ready {
            let domain = domain_of[module.name.as_str()];
            if occupied.insert(domain) {
                wave.push(module.name.clone());
            }
        }
        for name in &wave {
            placed.insert(
                names
                    .get(name.as_str())
                    .copied()
                    .expect("wave members are stale modules"),
            );
        }
        unplaced.retain(|m| !placed.contains(m.name.as_str()));
        waves.push(wave);
    }
    Ok(BatchPlan {
        stale: stale_set(modules),
        domains,
        waves,
    })
}

/// Returns the stale modules that must be halted: every stale module that
/// transitively depends on a failed module and is not itself failed.
pub fn halted_modules(modules: &[ModuleInput], failed: &[String]) -> Vec<String> {
    let stale = sorted_stale(modules);
    let names: BTreeSet<&str> = stale.iter().map(|m| m.name.as_str()).collect();
    let mut dependents: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for module in &stale {
        for dep in &module.deps {
            if names.contains(dep.as_str()) {
                dependents
                    .entry(dep.as_str())
                    .or_default()
                    .push(module.name.as_str());
            }
        }
    }
    let failed_set: BTreeSet<&str> = failed.iter().map(|f| f.as_str()).collect();
    let mut queue: VecDeque<&str> = failed_set
        .iter()
        .copied()
        .filter(|f| names.contains(f))
        .collect();
    let mut reached: BTreeSet<&str> = queue.iter().copied().collect();
    while let Some(current) = queue.pop_front() {
        for next in dependents.get(current).into_iter().flatten() {
            if reached.insert(next) {
                queue.push_back(next);
            }
        }
    }
    reached
        .into_iter()
        .filter(|name| !failed_set.contains(name))
        .map(|name| name.to_string())
        .collect()
}

/// Returns one verdict for every stale module, sorted ascending by name.
pub fn classify_batch(modules: &[ModuleInput], failed: &[String]) -> Vec<ModuleVerdict> {
    let halted: BTreeSet<String> = halted_modules(modules, failed).into_iter().collect();
    let failed_set: BTreeSet<&str> = failed.iter().map(|f| f.as_str()).collect();
    stale_set(modules)
        .into_iter()
        .map(|name| {
            let verdict = if failed_set.contains(name.as_str()) {
                Verdict::Failed
            } else if halted.contains(&name) {
                Verdict::Halted
            } else {
                Verdict::Passed
            };
            ModuleVerdict {
                module: name,
                verdict,
            }
        })
        .collect()
}

fn sorted_stale(modules: &[ModuleInput]) -> Vec<&ModuleInput> {
    let mut stale: Vec<&ModuleInput> = modules.iter().filter(|m| m.stale).collect();
    stale.sort_by(|a, b| a.name.cmp(&b.name));
    stale
}

fn find(parent: &mut [usize], index: usize) -> usize {
    let mut root = index;
    while parent[root] != root {
        root = parent[root];
    }
    let mut walk = index;
    while parent[walk] != root {
        let next = parent[walk];
        parent[walk] = root;
        walk = next;
    }
    root
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let root_a = find(parent, a);
    let root_b = find(parent, b);
    if root_a != root_b {
        parent[root_b] = root_a;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(name: &str, deps: &[&str], writes: &[&str], stale: bool) -> ModuleInput {
        ModuleInput {
            name: name.to_string(),
            deps: deps.iter().map(|d| d.to_string()).collect(),
            writes: writes.iter().map(|w| w.to_string()).collect(),
            stale,
        }
    }

    fn names(list: &[String]) -> String {
        list.join(",")
    }

    fn render_waves(waves: &[Vec<String>]) -> String {
        waves
            .iter()
            .map(|wave| wave.join(","))
            .collect::<Vec<String>>()
            .join("|")
    }

    fn render_domains(domains: &[DomainAssignment]) -> String {
        domains
            .iter()
            .map(|d| format!("{}={}", d.module, d.domain))
            .collect::<Vec<String>>()
            .join(",")
    }

    fn render_verdicts(verdicts: &[ModuleVerdict]) -> String {
        verdicts
            .iter()
            .map(|v| {
                let word = match v.verdict {
                    Verdict::Passed => "passed",
                    Verdict::Failed => "failed",
                    Verdict::Halted => "halted",
                };
                format!("{}={}", v.module, word)
            })
            .collect::<Vec<String>>()
            .join(",")
    }

    fn failed(list: &[&str]) -> Vec<String> {
        list.iter().map(|f| f.to_string()).collect()
    }

    fn g_independent() -> Vec<ModuleInput> {
        vec![
            module("a", &[], &["a/lib.rs"], true),
            module("b", &[], &["b/lib.rs"], true),
            module("c", &[], &["c/lib.rs"], true),
        ]
    }

    fn g_linear() -> Vec<ModuleInput> {
        vec![
            module("a", &[], &["a/lib.rs"], true),
            module("b", &["a"], &["b/lib.rs"], true),
            module("c", &["b"], &["c/lib.rs"], true),
        ]
    }

    fn g_diamond() -> Vec<ModuleInput> {
        vec![
            module("a", &[], &["a/lib.rs"], true),
            module("b", &["a"], &["b/lib.rs"], true),
            module("c", &["a"], &["c/lib.rs"], true),
            module("d", &["b", "c"], &["d/lib.rs"], true),
        ]
    }

    fn g_grouped() -> Vec<ModuleInput> {
        vec![
            module("a", &[], &["grp/lib.rs"], true),
            module("b", &[], &["grp/lib.rs"], true),
        ]
    }

    fn g_grouped2() -> Vec<ModuleInput> {
        vec![
            module("m", &[], &["grp/lib.rs"], true),
            module("b", &[], &["grp/lib.rs"], true),
        ]
    }

    fn g_chain_domain() -> Vec<ModuleInput> {
        vec![
            module("a", &[], &["p"], true),
            module("b", &[], &["p", "q"], true),
            module("c", &[], &["q"], true),
        ]
    }

    fn g_emptywrites() -> Vec<ModuleInput> {
        vec![module("a", &[], &[], true), module("b", &[], &[], true)]
    }

    fn g_grouped_dep() -> Vec<ModuleInput> {
        vec![
            module("a", &[], &["grp/lib.rs"], true),
            module("b", &[], &["grp/lib.rs"], true),
            module("c", &["a"], &["c/lib.rs"], true),
        ]
    }

    fn g_mixed_stale() -> Vec<ModuleInput> {
        vec![
            module("a", &[], &["a/lib.rs"], true),
            module("b", &[], &["b/lib.rs"], false),
            module("c", &["b"], &["c/lib.rs"], true),
            module("d", &[], &["d/lib.rs"], false),
        ]
    }

    fn g_none_stale() -> Vec<ModuleInput> {
        vec![
            module("a", &[], &["a/lib.rs"], false),
            module("b", &[], &["b/lib.rs"], false),
            module("c", &[], &["c/lib.rs"], false),
        ]
    }

    fn g_new() -> Vec<ModuleInput> {
        vec![module("x", &[], &["x/lib.rs"], true)]
    }

    fn g_cycle() -> Vec<ModuleInput> {
        vec![
            module("a", &["b"], &["a/lib.rs"], true),
            module("b", &["a"], &["b/lib.rs"], true),
        ]
    }

    fn g_halt() -> Vec<ModuleInput> {
        vec![
            module("a", &[], &["a/lib.rs"], true),
            module("b", &["a"], &["b/lib.rs"], true),
            module("c", &["a"], &["c/lib.rs"], true),
            module("d", &[], &["d/lib.rs"], true),
        ]
    }

    fn g_twochain() -> Vec<ModuleInput> {
        vec![
            module("a", &[], &["a/lib.rs"], true),
            module("b", &["a"], &["b/lib.rs"], true),
            module("c", &[], &["c/lib.rs"], true),
            module("d", &["c"], &["d/lib.rs"], true),
        ]
    }

    fn g_nonstale_share() -> Vec<ModuleInput> {
        vec![
            module("a", &[], &["grp/lib.rs"], true),
            module("b", &[], &["grp/lib.rs"], false),
        ]
    }

    fn waves_of(modules: &[ModuleInput]) -> String {
        render_waves(&plan_batch(modules).expect("plan").waves)
    }

    #[test]
    fn stale_set_mixed_flags() {
        assert_eq!(names(&stale_set(&g_mixed_stale())), "a,c");
    }

    #[test]
    fn stale_set_none_stale() {
        assert_eq!(names(&stale_set(&g_none_stale())), "");
    }

    #[test]
    fn stale_set_all_stale() {
        assert_eq!(names(&stale_set(&g_independent())), "a,b,c");
    }

    #[test]
    fn domains_disjoint() {
        assert_eq!(
            render_domains(&assign_domains(&g_independent())),
            "a=a,b=b,c=c"
        );
    }

    #[test]
    fn domains_two_module_group() {
        assert_eq!(render_domains(&assign_domains(&g_grouped())), "a=a,b=a");
    }

    #[test]
    fn domains_transitive_group() {
        assert_eq!(
            render_domains(&assign_domains(&g_chain_domain())),
            "a=a,b=a,c=a"
        );
    }

    #[test]
    fn domains_empty_write_sets() {
        assert_eq!(render_domains(&assign_domains(&g_emptywrites())), "a=a,b=b");
    }

    #[test]
    fn domains_smallest_name_id() {
        assert_eq!(render_domains(&assign_domains(&g_grouped2())), "b=b,m=b");
    }

    #[test]
    fn domains_stale_only_grouping() {
        assert_eq!(render_domains(&assign_domains(&g_nonstale_share())), "a=a");
    }

    #[test]
    fn waves_single_independent_wave() {
        assert_eq!(waves_of(&g_independent()), "a,b,c");
    }

    #[test]
    fn waves_linear_chain() {
        assert_eq!(waves_of(&g_linear()), "a|b|c");
    }

    #[test]
    fn waves_diamond() {
        assert_eq!(waves_of(&g_diamond()), "a|b,c|d");
    }

    #[test]
    fn waves_grouped_serialization() {
        assert_eq!(waves_of(&g_grouped()), "a|b");
    }

    #[test]
    fn waves_transitive_domain_serialization() {
        assert_eq!(waves_of(&g_chain_domain()), "a|b|c");
    }

    #[test]
    fn waves_domain_plus_dependency() {
        assert_eq!(waves_of(&g_grouped_dep()), "a|b,c");
    }

    #[test]
    fn waves_empty_stale_set() {
        assert_eq!(waves_of(&g_none_stale()), "");
    }

    #[test]
    fn waves_new_module() {
        assert_eq!(waves_of(&g_new()), "x");
    }

    #[test]
    fn waves_non_stale_dependency() {
        assert_eq!(waves_of(&g_mixed_stale()), "a,c");
    }

    #[test]
    fn whole_plan_grouped_dep() {
        let plan = plan_batch(&g_grouped_dep()).expect("plan");
        assert_eq!(names(&plan.stale), "a,b,c");
        assert_eq!(render_domains(&plan.domains), "a=a,b=a,c=c");
        assert_eq!(render_waves(&plan.waves), "a|b,c");
    }

    #[test]
    fn cycle_rejected() {
        assert_eq!(
            plan_batch(&g_cycle()),
            Err(BatchError::DependencyCycle(vec![
                "a".to_string(),
                "b".to_string()
            ]))
        );
    }

    #[test]
    fn cycle_member_names_sorted() {
        let BatchError::DependencyCycle(members) = plan_batch(&g_cycle()).unwrap_err();
        assert_eq!(names(&members), "a,b");
    }

    #[test]
    fn halted_direct_dependents() {
        assert_eq!(names(&halted_modules(&g_halt(), &failed(&["a"]))), "b,c");
    }

    #[test]
    fn halted_transitive_dependents() {
        assert_eq!(names(&halted_modules(&g_linear(), &failed(&["a"]))), "b,c");
    }

    #[test]
    fn halted_mid_chain_failure() {
        assert_eq!(names(&halted_modules(&g_linear(), &failed(&["b"]))), "c");
    }

    #[test]
    fn halted_no_failures() {
        assert_eq!(names(&halted_modules(&g_linear(), &failed(&[]))), "");
    }

    #[test]
    fn halted_non_member_failure() {
        assert_eq!(names(&halted_modules(&g_linear(), &failed(&["z"]))), "");
    }

    #[test]
    fn verdicts_all_pass() {
        assert_eq!(
            render_verdicts(&classify_batch(&g_halt(), &failed(&[]))),
            "a=passed,b=passed,c=passed,d=passed"
        );
    }

    #[test]
    fn verdicts_isolated_failure() {
        assert_eq!(
            render_verdicts(&classify_batch(&g_halt(), &failed(&["a"]))),
            "a=failed,b=halted,c=halted,d=passed"
        );
    }

    #[test]
    fn verdicts_chain_failure() {
        assert_eq!(
            render_verdicts(&classify_batch(&g_linear(), &failed(&["a"]))),
            "a=failed,b=halted,c=halted"
        );
    }

    #[test]
    fn verdicts_mid_chain_failure() {
        assert_eq!(
            render_verdicts(&classify_batch(&g_linear(), &failed(&["b"]))),
            "a=passed,b=failed,c=halted"
        );
    }

    #[test]
    fn verdicts_two_chain_double_failure() {
        assert_eq!(
            render_verdicts(&classify_batch(&g_twochain(), &failed(&["a", "c"]))),
            "a=failed,b=halted,c=failed,d=halted"
        );
    }
}
