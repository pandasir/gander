//! Tree-view construction.
//!
//! Matches htop's behaviour: rows whose parent is missing (or is itself) become
//! roots, and cycles are broken instead of hanging the program.

use std::collections::HashMap;

use crate::row::Row;
use crate::Pid;

/// Fill `depth`, `has_children`, `is_last_child` on every row, in tree order.
///
/// Returns the row indices in depth-first display order. The input slice is not
/// reordered; only the tree metadata on each row is updated.
///
/// Thread rows nest under their leader via `tgid`. Linux puts the TID in the
/// thread's `pid` field, while macOS and FreeBSD share the leader's PID.
pub fn build(rows: &mut [Row]) -> Vec<usize> {
    // A thread sharing a PID would overwrite the process entry in the parent map.
    let mut by_pid: HashMap<Pid, usize> = HashMap::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        if !row.is_thread {
            by_pid.insert(row.pid, idx);
        }
    }

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); rows.len()];
    let mut is_root = vec![true; rows.len()];

    for idx in 0..rows.len() {
        if rows[idx].is_thread {
            // Attach to the leader if it is present; otherwise leave it a root so
            // it still appears in the list instead of vanishing.
            match by_pid.get(&rows[idx].tgid).copied() {
                Some(p) if p != idx => {
                    children[p].push(idx);
                    is_root[idx] = false;
                }
                _ => is_root[idx] = true,
            }
            continue;
        }

        let ppid = rows[idx].ppid;
        let parent = by_pid.get(&ppid).copied();
        match parent {
            Some(p) if p != idx => {
                children[p].push(idx);
                is_root[idx] = false;
            }
            // Missing parent, or the degenerate self-parent case: treat as root.
            _ => is_root[idx] = true,
        }
    }

    // Break cycles: anything not reachable from a root becomes a root itself.
    let mut seen = vec![false; rows.len()];
    let mut order = Vec::with_capacity(rows.len());

    for root in 0..rows.len() {
        if is_root[root] {
            rows[root].is_last_child = false;
            walk(root, 0, &children, rows, &mut order, &mut seen);
        }
    }
    // Any remaining node sits on a cycle. Promote and walk it.
    for idx in 0..rows.len() {
        if !seen[idx] {
            rows[idx].depth = 0;
            rows[idx].is_last_child = false;
            walk(idx, 0, &children, rows, &mut order, &mut seen);
        }
    }

    order
}

fn walk(
    idx: usize,
    depth: u16,
    children: &[Vec<usize>],
    rows: &mut [Row],
    order: &mut Vec<usize>,
    seen: &mut [bool],
) {
    if seen[idx] {
        return;
    }
    seen[idx] = true;

    let kids = &children[idx];
    rows[idx].depth = depth;
    rows[idx].has_children = !kids.is_empty();
    // `is_last_child` is assigned by the caller (the parent's loop), or left
    // false for roots; assigning it here would erase the parent's decision.
    order.push(idx);

    let n = kids.len();
    for (i, &child) in kids.iter().enumerate() {
        if seen[child] {
            continue;
        }
        rows[child].is_last_child = i + 1 == n;
        walk(child, depth.saturating_add(1), children, rows, order, seen);
    }
}

/// PIDs of the sampled process and its descendant processes, root first.
pub fn subtree(rows: &[Row], pid: Pid) -> Vec<Pid> {
    subtree_rows(rows, pid)
        .into_iter()
        .map(|row| row.pid)
        .collect()
}

/// Return process rows in root-first order so callers retain each start time.
/// A missing process root yields no rows, even if some threads share its PID.
pub fn subtree_rows(rows: &[Row], pid: Pid) -> Vec<&Row> {
    let mut unvisited = HashMap::new();
    let mut children: HashMap<Pid, Vec<Pid>> = HashMap::new();
    for row in rows.iter().filter(|row| !row.is_thread) {
        unvisited.insert(row.pid, row);
        if row.pid != row.ppid {
            children.entry(row.ppid).or_default().push(row.pid);
        }
    }

    let mut out = Vec::new();
    let mut stack = vec![pid];
    while let Some(p) = stack.pop() {
        // A cycle ends this edge only. Other branches on the stack still matter.
        let Some(row) = unvisited.remove(&p) else {
            continue;
        };
        out.push(row);
        if let Some(kids) = children.get(&p) {
            stack.extend(kids.iter().copied());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(pid: Pid, ppid: Pid) -> Row {
        let mut r = Row::default_for_test(pid);
        r.ppid = ppid;
        r
    }

    #[test]
    fn depth_first_order() {
        // 1 -> (2 -> 4, 3)
        let mut rows = vec![row(1, 0), row(2, 1), row(3, 1), row(4, 2)];
        let order = build(&mut rows);
        let pids: Vec<Pid> = order.iter().map(|&i| rows[i].pid).collect();
        assert_eq!(pids, vec![1, 2, 4, 3]);
        assert_eq!(rows[0].depth, 0, "pid 1 is the root");
        assert_eq!(rows[1].depth, 1, "pid 2 is a child of 1");
        assert_eq!(rows[3].depth, 2, "pid 4 is a child of 2");
        assert!(rows[1].has_children);
        assert!(!rows[0].is_last_child);
        // Sibling order follows discovery order in the input slice, so pid 3 is
        // not necessarily last; only the structure is asserted here.
        assert!(!rows[2].has_children);
        assert!(order.iter().any(|&i| rows[i].pid == 3));
    }

    #[test]
    fn orphan_is_a_root() {
        let mut rows = vec![row(10, 999)];
        let order = build(&mut rows);
        assert_eq!(order.len(), 1);
        assert_eq!(rows[0].depth, 0);
    }

    #[test]
    fn self_parent_does_not_loop() {
        let mut rows = vec![row(7, 7)];
        let order = build(&mut rows);
        assert_eq!(order.len(), 1);
    }

    #[test]
    fn cycle_does_not_hang() {
        // 1 -> 2 -> 3 -> 1
        let mut rows = vec![row(1, 3), row(2, 1), row(3, 2)];
        let order = build(&mut rows);
        assert_eq!(order.len(), 3, "every node must appear exactly once");
    }

    #[test]
    fn subtree_walk() {
        let rows = vec![row(1, 0), row(2, 1), row(3, 1), row(4, 2)];
        let mut got = subtree(&rows, 1);
        got.sort_unstable();
        assert_eq!(got, vec![1, 2, 3, 4]);
    }

    fn thread_row(pid: Pid, tgid: Pid, id: u64) -> Row {
        let mut r = Row::default_for_test(pid);
        r.tgid = tgid;
        r.ppid = tgid;
        r.is_thread = true;
        r.thread_id = Some(id);
        r
    }

    #[test]
    fn subtree_uses_only_process_edges_in_either_sample_order() {
        let mut rows = [
            row(10, 1),
            row(11, 10),
            row(12, 10),
            row(13, 11),
            row(14, 9001),
            thread_row(9001, 10, 9001),
            thread_row(10, 10, 101),
            thread_row(10, 10, 102),
        ];
        for _ in 0..2 {
            let mut pids = subtree(&rows, 10);
            pids.sort_unstable();
            assert_eq!(pids, [10, 11, 12, 13]);
            rows.reverse();
        }
    }

    #[test]
    fn subtree_requires_a_sampled_process_root() {
        let rows = [
            thread_row(10, 10, 101),
            thread_row(9001, 10, 9001),
            row(11, 10),
        ];
        assert!(subtree(&rows, 10).is_empty());
        assert!(subtree(&rows, 9001).is_empty());
    }

    #[test]
    fn subtree_visits_each_branch_once_despite_cycles() {
        let mut rows = [row(10, 10), row(11, 10), row(12, 10), row(13, 12)];
        for parent in [10, 12] {
            rows[0].ppid = parent;
            let mut pids = subtree(&rows, 10);
            pids.sort_unstable();
            assert_eq!(pids, [10, 11, 12, 13]);
        }
    }

    /// A thread nests under its leader even though `by_pid` is keyed by `pid`.
    #[test]
    fn threads_nest_under_their_leader() {
        let mut rows = vec![row(1, 0), thread_row(9001, 1, 1), row(2, 1)];
        let order = build(&mut rows);
        let pids: Vec<Pid> = order.iter().map(|&i| rows[i].pid).collect();
        // 1, then its thread, then the child process 2.
        assert_eq!(pids[0], 1);
        assert_eq!(pids.len(), 3, "every row appears exactly once");
        let thread_pos = order
            .iter()
            .position(|&i| rows[i].is_thread)
            .expect("thread present");
        assert_eq!(
            rows[order[thread_pos]].depth, 1,
            "one level under the leader"
        );
    }

    /// A thread whose pid collides with an unrelated process must not re-parent it.
    ///
    /// Linux tids live in the same namespace as pids, so a tid can equal a
    /// different process's pid. Before this was fixed, `by_pid` was built from
    /// every row, so the thread silently became that process's tree node.
    #[test]
    fn a_thread_pid_does_not_reparent_an_unrelated_process() {
        let mut rows = vec![
            row(1, 0),
            // pid 2 is a real child of 1
            row(2, 1),
            // a thread of pid 1 whose tid happens to be 3
            thread_row(3, 1, 3),
            // pid 3 is a real process whose parent is 2
            row(3, 2),
        ];
        // The duplicate pid 3 means one of them cannot be in `by_pid`; the thread
        // must be the one excluded.
        let order = build(&mut rows);
        assert_eq!(order.len(), 4);

        let real_3 = order
            .iter()
            .position(|&i| rows[i].pid == 3 && !rows[i].is_thread)
            .expect("the real process 3 must be in the tree");
        assert_eq!(
            rows[order[real_3]].depth, 2,
            "process 3 must still be a child of 2, not of the thread"
        );
    }

    /// A thread whose leader is missing still appears rather than vanishing.
    #[test]
    fn an_orphan_thread_is_a_root() {
        let mut rows = vec![thread_row(9001, 424242, 1)];
        let order = build(&mut rows);
        assert_eq!(order.len(), 1);
        assert_eq!(rows[0].depth, 0);
    }
}
