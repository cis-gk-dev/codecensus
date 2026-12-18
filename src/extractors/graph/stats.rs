//! Degree and cycle statistics of one graph level: raw numbers, no thresholds.

use std::collections::BTreeSet;

use crate::report::{Cycles, Distribution, LevelStats};

/// Statistics of a graph of `nodes` nodes numbered `0..nodes` and the distinct
/// `edges` between them. Self-edges are not cycles and are left out by callers.
pub(super) fn level(nodes: usize, edges: &BTreeSet<(usize, usize)>) -> LevelStats {
    let mut successors = vec![Vec::new(); nodes];
    let mut out_degree = vec![0u64; nodes];
    let mut in_degree = vec![0u64; nodes];
    for &(from, to) in edges {
        successors[from].push(to);
        out_degree[from] += 1;
        in_degree[to] += 1;
    }
    let sizes = component_sizes(&successors);
    let cyclic: Vec<u64> = sizes.iter().copied().filter(|s| *s > 1).collect();
    LevelStats {
        nodes: nodes as u64,
        edges: edges.len() as u64,
        out_degree: Distribution::of(out_degree),
        in_degree: Distribution::of(in_degree),
        cycles: Cycles {
            components: sizes.len() as u64,
            cyclic_components: cyclic.len() as u64,
            nodes_in_cycles: cyclic.iter().sum(),
            cyclic_sizes: Distribution::of(cyclic),
        },
    }
}

/// Sizes of the strongly connected components, by Tarjan's algorithm, run
/// without recursion so a long dependency chain cannot overflow the stack.
fn component_sizes(successors: &[Vec<usize>]) -> Vec<u64> {
    const UNSEEN: usize = usize::MAX;
    let n = successors.len();
    let mut order = vec![UNSEEN; n];
    let mut low = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut next_order = 0;
    let mut sizes = Vec::new();

    for root in 0..n {
        if order[root] != UNSEEN {
            continue;
        }
        // Each frame is a node and how many of its successors are done.
        let mut calls = vec![(root, 0usize)];
        order[root] = next_order;
        low[root] = next_order;
        next_order += 1;
        stack.push(root);
        on_stack[root] = true;
        while let Some(frame) = calls.last_mut() {
            let node = frame.0;
            if let Some(&next) = successors[node].get(frame.1) {
                frame.1 += 1;
                if order[next] == UNSEEN {
                    order[next] = next_order;
                    low[next] = next_order;
                    next_order += 1;
                    stack.push(next);
                    on_stack[next] = true;
                    calls.push((next, 0));
                } else if on_stack[next] {
                    low[node] = low[node].min(order[next]);
                }
            } else {
                calls.pop();
                if let Some(&(parent, _)) = calls.last() {
                    low[parent] = low[parent].min(low[node]);
                }
                if low[node] == order[node] {
                    let mut size = 0;
                    while let Some(member) = stack.pop() {
                        on_stack[member] = false;
                        size += 1;
                        if member == node {
                            break;
                        }
                    }
                    sizes.push(size);
                }
            }
        }
    }
    sizes
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::level;
    use crate::report::LevelStats;

    fn edges(list: &[(usize, usize)]) -> BTreeSet<(usize, usize)> {
        list.iter().copied().collect()
    }

    #[test]
    fn an_acyclic_graph_has_only_single_node_components() {
        let stats = level(3, &edges(&[(0, 1), (1, 2)]));
        assert_eq!(stats.cycles.components, 3);
        assert_eq!(stats.cycles.cyclic_components, 0);
        assert_eq!(stats.cycles.nodes_in_cycles, 0);
        assert_eq!(stats.edges, 2);
    }

    #[test]
    fn finds_two_cycles_of_different_sizes_and_leaves_the_tail_out() {
        // 0 <-> 1, 2 -> 3 -> 4 -> 2, and 1 -> 2 joins them without merging.
        let stats = level(6, &edges(&[(0, 1), (1, 0), (2, 3), (3, 4), (4, 2), (1, 2)]));
        assert_eq!(stats.cycles.components, 3);
        assert_eq!(stats.cycles.cyclic_components, 2);
        assert_eq!(stats.cycles.nodes_in_cycles, 5);
        assert_eq!(stats.cycles.cyclic_sizes.min, 2);
        assert_eq!(stats.cycles.cyclic_sizes.max, 3);
    }

    #[test]
    fn degrees_cover_every_node_including_isolated_ones() {
        let stats = level(4, &edges(&[(0, 1), (0, 2), (2, 1)]));
        assert_eq!(stats.out_degree.count, 4);
        assert_eq!(stats.out_degree.max, 2);
        assert_eq!(stats.in_degree.max, 2);
        assert_eq!(stats.in_degree.min, 0);
        assert_eq!(stats.in_degree.sum, 3);
    }

    #[test]
    fn a_long_chain_does_not_overflow_the_stack() {
        let n = 200_000;
        let chain: Vec<(usize, usize)> = (0..n - 1).map(|i| (i, i + 1)).collect();
        let stats = level(n, &edges(&chain));
        assert_eq!(stats.cycles.components, n as u64);
        let mut ring = chain;
        ring.push((n - 1, 0));
        let stats = level(n, &edges(&ring));
        assert_eq!(stats.cycles.cyclic_components, 1);
        assert_eq!(stats.cycles.cyclic_sizes.max, n as u64);
    }

    #[test]
    fn an_empty_graph_is_all_zero() {
        let stats = level(0, &edges(&[]));
        assert_eq!(stats, LevelStats::default());
    }
}
