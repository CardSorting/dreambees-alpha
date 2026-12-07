// [LAYER: DOMAIN]
use std::path::PathBuf;

/// Side-effect classification of a scheduled tool call for MEOW dependency analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionEffect {
    /// Non-mutating read, search, diagnostic, or provably read-only inspection command.
    ReadOnly,
    /// Mutating operation whose affected filesystem paths are known and bounded.
    TargetedMutation,
    /// Operation with global or unbounded side effects that acts as a strict ordering barrier.
    GlobalBarrier,
}

/// A single node in a MEOW (Model-Efficient Order-aware Workflow) dependency DAG.
#[derive(Debug, Clone)]
pub struct MeowScheduleNode {
    pub index: usize,
    pub canonical_name: String,
    pub effect: ExecutionEffect,
    pub resources: Vec<PathBuf>,
    pub dependencies: Vec<usize>,
    pub dependents: Vec<usize>,
    pub critical_depth: usize,
    pub coalesce_key: Option<String>,
}

/// Compiled dependency-aware execution plan for a batch of tool calls.
#[derive(Debug, Clone)]
pub struct MeowBatchPlan {
    pub nodes: Vec<MeowScheduleNode>,
    pub serialized_edges: usize,
}

impl MeowBatchPlan {
    /// Builds a conflict-safe DAG over ordered tool descriptors `(canonical_name, effect, resources, coalesce_key)`.
    /// Every conflict pair `(j < i)` produces a directed edge `j -> i`, while independent calls have no edges
    /// and can execute concurrently as soon as their own prerequisites complete.
    pub fn build(
        descriptors: Vec<(String, ExecutionEffect, Vec<PathBuf>, Option<String>)>,
    ) -> Self {
        let n = descriptors.len();
        let mut nodes: Vec<MeowScheduleNode> = descriptors
            .into_iter()
            .enumerate()
            .map(
                |(index, (canonical_name, effect, resources, coalesce_key))| MeowScheduleNode {
                    index,
                    canonical_name,
                    effect,
                    resources,
                    dependencies: Vec::new(),
                    dependents: Vec::new(),
                    critical_depth: 0,
                    coalesce_key,
                },
            )
            .collect();

        let mut serialized_edges = 0usize;
        let mut reachable = vec![vec![false; n]; n];
        for i in 0..n {
            for j in (0..i).rev() {
                if !reachable[j][i] && nodes_conflict(&nodes[j], &nodes[i]) {
                    nodes[i].dependencies.push(j);
                    nodes[j].dependents.push(i);
                    serialized_edges += 1;
                    reachable[j][i] = true;
                    for k in 0..j {
                        if reachable[k][j] {
                            reachable[k][i] = true;
                        }
                    }
                }
            }
            // Keep dependencies sorted in ascending index order for deterministic coalescing signatures.
            nodes[i].dependencies.sort_unstable();
        }

        // Compute critical-path depth (longest downstream dependency chain) in reverse topological order.
        for i in (0..n).rev() {
            let max_child = nodes[i]
                .dependents
                .iter()
                .map(|&d| nodes[d].critical_depth + 1)
                .max()
                .unwrap_or(0);
            nodes[i].critical_depth = max_child;
        }

        Self {
            nodes,
            serialized_edges,
        }
    }

    /// Returns indices of all nodes that have zero unmet dependencies and can start immediately.
    pub fn initial_ready(&self) -> Vec<usize> {
        self.nodes
            .iter()
            .filter(|n| n.dependencies.is_empty())
            .map(|n| n.index)
            .collect()
    }
}

/// Returns `true` if `earlier` (`j`) and `later` (`i`, `j < i`) must be serialized to preserve
/// sequential semantics and filesystem safety.
pub fn nodes_conflict(earlier: &MeowScheduleNode, later: &MeowScheduleNode) -> bool {
    match (earlier.effect, later.effect) {
        (ExecutionEffect::GlobalBarrier, _) | (_, ExecutionEffect::GlobalBarrier) => true,
        (ExecutionEffect::ReadOnly, ExecutionEffect::ReadOnly) => false,
        (ExecutionEffect::TargetedMutation, ExecutionEffect::TargetedMutation) => {
            earlier.resources.is_empty()
                || later.resources.is_empty()
                || paths_overlap(&earlier.resources, &later.resources)
        }
        (ExecutionEffect::TargetedMutation, ExecutionEffect::ReadOnly) => {
            earlier.resources.is_empty()
                || later.resources.is_empty()
                || paths_overlap(&earlier.resources, &later.resources)
        }
        (ExecutionEffect::ReadOnly, ExecutionEffect::TargetedMutation) => {
            earlier.resources.is_empty()
                || later.resources.is_empty()
                || paths_overlap(&earlier.resources, &later.resources)
        }
    }
}

/// Returns `true` if any path in `a` equals, is an ancestor of, or is a descendant of any path in `b`.
pub fn paths_overlap(a: &[PathBuf], b: &[PathBuf]) -> bool {
    a.iter().any(|pa| {
        b.iter()
            .any(|pb| pa == pb || pa.starts_with(pb) || pb.starts_with(pa))
    })
}

/// Conservatively classifies whether a shell command string is provably read-only (no redirections,
/// pipes, chaining, command substitution, or mutating subcommands/flags).
pub fn is_provably_readonly_shell_command(cmd: &str) -> bool {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains('\n')
        || trimmed.contains('\r')
        || trimmed.contains('\0')
        || trimmed.contains('>')
        || trimmed.contains('<')
        || trimmed.contains('|')
        || trimmed.contains(';')
        || trimmed.contains('&')
        || trimmed.contains('`')
        || trimmed.contains("$(")
        || trimmed.contains("${")
    {
        return false;
    }
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let Some(&prog) = tokens.first() else {
        return false;
    };
    let rest = &tokens[1..];
    match prog {
        "pwd" | "whoami" | "id" | "uname" | "which" | "ls" | "wc" | "head" | "tail" | "stat"
        | "file" | "du" | "df" | "cat" => !rest
            .iter()
            .any(|t| t.starts_with("--output") || *t == "-o" || *t == "--in-place"),
        "rg" | "grep" => !rest.iter().any(|t| {
            t.starts_with("--pre")
                || t.starts_with("--output")
                || t.starts_with("--exec")
                || t.starts_with("--open-files-in-pager")
        }),
        "git" => match rest.first().copied() {
            Some(
                "status" | "log" | "show" | "rev-parse" | "describe" | "ls-files" | "blame"
                | "shortlog",
            ) => !rest.iter().any(|t| {
                t.starts_with("--output")
                    || t.starts_with("--ext-diff")
                    || t.starts_with("--textconv")
                    || t.starts_with("--exec")
            }),
            Some("diff") => !rest.iter().any(|t| {
                t.starts_with("--output")
                    || *t == "-o"
                    || t.starts_with("--ext-diff")
                    || t.starts_with("--textconv")
            }),
            Some("branch") => {
                rest.len() == 1
                    || rest[1..].iter().all(|t| {
                        matches!(
                            *t,
                            "--show-current" | "--list" | "-a" | "--all" | "-r" | "-v" | "-vv"
                        )
                    })
            }
            Some("tag") => {
                rest.len() == 1
                    || rest[1..]
                        .iter()
                        .all(|t| matches!(*t, "-l" | "--list" | "-n"))
            }
            _ => false,
        },
        "rustc" | "cargo" | "node" | "npm" | "swift" | "python3" => {
            rest.len() == 1 && matches!(rest[0], "--version" | "-V")
        }
        _ => false,
    }
}
