//! Graph theory helpers for the `graph` diagram kind and its checks (ADR-021 §2, plan A.2).
//!
//! Vertices are indices `0..n`. An edge `(a, a)` is a loop and adds 2 to the degree of `a` (the convention of the
//! Hungarian textbooks: the degree sum is twice the edge count). Directed edges count once at each end, so the
//! degree of a vertex in a directed graph is its in-degree plus its out-degree.

use std::fmt;

/// Degree of every vertex; edges with an endpoint `>= n` are ignored.
pub fn degrees(n: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    let mut d = vec![0; n];
    for &(a, b) in edges {
        if a < n && b < n {
            d[a] += 1;
            d[b] += 1;
        }
    }
    d
}

/// True when there are no loops and no multiple edges (undirected sense).
pub fn is_simple(edges: &[(usize, usize)]) -> bool {
    let mut seen: Vec<(usize, usize)> = Vec::with_capacity(edges.len());
    for &(a, b) in edges {
        if a == b {
            return false;
        }
        let e = (a.min(b), a.max(b));
        if seen.contains(&e) {
            return false;
        }
        seen.push(e);
    }
    true
}

/// True when every vertex is reachable from vertex 0 (edges taken undirected). The empty graph counts as connected.
pub fn is_connected(n: usize, edges: &[(usize, usize)]) -> bool {
    if n == 0 {
        return true;
    }
    let mut seen = vec![false; n];
    let mut stack = vec![0usize];
    seen[0] = true;
    while let Some(v) = stack.pop() {
        for &(a, b) in edges {
            for (x, y) in [(a, b), (b, a)] {
                if x == v && y < n && !seen[y] {
                    seen[y] = true;
                    stack.push(y);
                }
            }
        }
    }
    seen.into_iter().all(|s| s)
}

/// Why a degree sequence has no simple graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SequenceError {
    /// The degree sum is odd (it must be twice the edge count).
    OddSum,
    /// A degree is at least the number of vertices (a simple graph allows at most `n − 1`).
    DegreeTooLarge { vertex: usize, degree: usize },
    /// Havel–Hakimi got stuck: the sum is even and every degree is small enough, but no simple graph exists.
    NotGraphic,
}

impl SequenceError {
    /// Teacher-facing Hungarian explanation (no jargon).
    pub fn detail_hu(&self) -> String {
        match self {
            SequenceError::OddSum => {
                "Nincs ilyen gráf: a fokszámok összege páratlan, pedig minden él két fokszámot növel, így az összegnek \
                 párosnak kell lennie."
                    .into()
            }
            SequenceError::DegreeTooLarge { degree, .. } => format!(
                "Nincs ilyen egyszerű gráf: van {degree} fokú csúcs, de egy csúcs legfeljebb az összes többivel lehet \
                 összekötve."
            ),
            SequenceError::NotGraphic => "Nincs ilyen egyszerű gráf: a fokszámok összege páros, de az éleket nem lehet \
                 úgy behúzni, hogy ne legyen hurokél vagy többszörös él."
                .into(),
        }
    }
}

impl fmt::Display for SequenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SequenceError::OddSum => write!(f, "degree sum is odd"),
            SequenceError::DegreeTooLarge { vertex, degree } => {
                write!(
                    f,
                    "vertex {vertex} has degree {degree}, at least the vertex count"
                )
            }
            SequenceError::NotGraphic => write!(f, "sequence is not graphic"),
        }
    }
}

impl std::error::Error for SequenceError {}

/// Builds a simple graph with the given degree sequence (Havel–Hakimi), or explains why none exists.
///
/// Deterministic: the vertex with the largest remaining degree (lowest index on ties) is joined to the next
/// largest ones (lowest index on ties). Edges are returned as `(a, b)` with `a < b`, sorted.
pub fn havel_hakimi(seq: &[usize]) -> Result<Vec<(usize, usize)>, SequenceError> {
    let n = seq.len();
    // Parity from the odd degrees: summing could overflow on absurd input.
    if seq.iter().filter(|d| *d % 2 == 1).count() % 2 == 1 {
        return Err(SequenceError::OddSum);
    }
    if let Some((vertex, &degree)) = seq.iter().enumerate().find(|(_, d)| **d >= n.max(1)) {
        return Err(SequenceError::DegreeTooLarge { vertex, degree });
    }
    let mut rest: Vec<usize> = seq.to_vec();
    let mut edges = Vec::new();
    loop {
        let mut order: Vec<usize> = (0..n).filter(|&i| rest[i] > 0).collect();
        if order.is_empty() {
            break;
        }
        order.sort_by(|&x, &y| rest[y].cmp(&rest[x]).then(x.cmp(&y)));
        let v = order[0];
        let d = rest[v];
        if d > order.len() - 1 {
            return Err(SequenceError::NotGraphic);
        }
        rest[v] = 0;
        for &u in &order[1..=d] {
            rest[u] -= 1;
            edges.push((v.min(u), v.max(u)));
        }
    }
    edges.sort_unstable();
    Ok(edges)
}

/// Edges of the complete graph on `n` vertices.
pub fn complete(n: usize) -> Vec<(usize, usize)> {
    (0..n).flat_map(|a| (a + 1..n).map(move |b| (a, b))).collect()
}

/// Edges of the cycle on `n ≥ 3` vertices (empty below 3).
pub fn cycle(n: usize) -> Vec<(usize, usize)> {
    if n < 3 {
        return Vec::new();
    }
    (0..n).map(|i| (i, (i + 1) % n)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_count_twice_and_sum_is_twice_the_edges() {
        let e = [(0, 1), (1, 2), (2, 2), (0, 1)];
        let d = degrees(3, &e);
        assert_eq!(d, vec![2, 3, 3]);
        assert_eq!(d.iter().sum::<usize>(), 2 * e.len());
        assert!(!is_simple(&e));
        assert!(is_simple(&[(0, 1), (1, 2)]));
    }

    #[test]
    fn connectivity() {
        assert!(is_connected(3, &[(0, 1), (2, 1)]));
        assert!(!is_connected(4, &[(0, 1), (2, 3)]));
        assert!(is_connected(1, &[]));
    }

    #[test]
    fn havel_hakimi_builds_a_graph_with_the_sequence() {
        for seq in [
            vec![3, 3, 2, 2, 2],
            vec![2, 2, 2],
            vec![0, 0],
            vec![4, 4, 4, 4, 4],
            vec![1, 1, 1, 1],
        ] {
            let e = havel_hakimi(&seq).expect("graphic");
            assert!(is_simple(&e));
            assert_eq!(degrees(seq.len(), &e), seq);
        }
    }

    #[test]
    fn havel_hakimi_explains_failures() {
        assert_eq!(havel_hakimi(&[3, 2, 2]), Err(SequenceError::OddSum));
        assert_eq!(
            havel_hakimi(&[1, 1, 2, 4]),
            Err(SequenceError::DegreeTooLarge { vertex: 3, degree: 4 })
        );
        assert_eq!(havel_hakimi(&[3, 3, 1, 1]), Err(SequenceError::NotGraphic));
        // Absurd degrees do not overflow.
        assert!(matches!(
            havel_hakimi(&[usize::MAX - 1, usize::MAX - 1]),
            Err(SequenceError::DegreeTooLarge { vertex: 0, .. })
        ));
        assert!(SequenceError::NotGraphic.detail_hu().contains("hurokél"));
    }

    #[test]
    fn presets() {
        assert_eq!(complete(4).len(), 6);
        assert_eq!(degrees(5, &cycle(5)), vec![2; 5]);
        assert!(cycle(2).is_empty());
    }
}
