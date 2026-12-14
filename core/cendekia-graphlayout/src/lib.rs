//! Tata letak graf Fruchterman–Reingold. Deterministik untuk benih yang sama, dengan batas iterasi
//! dan koordinat yang selalu berhingga dan berada di dalam [-1, 1].

use cendekia_types::{GraphEdge, GraphNode};
use std::collections::HashMap;

const MAX_ITERATIONS: u32 = 300;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutOpts {
    pub seed: u64,
    pub iterations: u32,
}

impl Default for LayoutOpts {
    fn default() -> Self {
        Self {
            seed: 42,
            iterations: 200,
        }
    }
}

/// Mengembalikan `(id, x, y)` untuk setiap node. Edge yang merujuk node tak dikenal diabaikan.
#[allow(clippy::needless_range_loop)] // kernel numerik: indeks dipakai di beberapa slice sekaligus
pub fn layout(
    nodes: &[GraphNode],
    edges: &[GraphEdge],
    opts: LayoutOpts,
) -> Vec<(String, f32, f32)> {
    let n = nodes.len();
    match n {
        0 => return Vec::new(),
        1 => return vec![(nodes[0].id.clone(), 0.0, 0.0)],
        _ => {}
    }

    let index: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, node)| (node.id.as_str(), i))
        .collect();
    let links: Vec<(usize, usize)> = edges
        .iter()
        .filter_map(|e| Some((*index.get(e.a.as_str())?, *index.get(e.b.as_str())?)))
        .filter(|(a, b)| a != b)
        .collect();

    let mut rng = Lcg::new(opts.seed);
    let mut pos: Vec<(f64, f64)> = (0..n)
        .map(|_| (rng.unit() * 2.0 - 1.0, rng.unit() * 2.0 - 1.0))
        .collect();

    let k = (4.0 / n as f64).sqrt();
    let iterations = opts.iterations.min(MAX_ITERATIONS).max(1);
    for it in 0..iterations {
        let temperature = 0.1 * (1.0 - f64::from(it) / f64::from(iterations)) + 1e-3;
        let mut disp = vec![(0.0f64, 0.0f64); n];

        for i in 0..n {
            for j in (i + 1)..n {
                let (dx, dy) = (pos[i].0 - pos[j].0, pos[i].1 - pos[j].1);
                let d = (dx * dx + dy * dy).sqrt().max(1e-4);
                let f = k * k / d;
                disp[i].0 += dx / d * f;
                disp[i].1 += dy / d * f;
                disp[j].0 -= dx / d * f;
                disp[j].1 -= dy / d * f;
            }
        }
        for &(a, b) in &links {
            let (dx, dy) = (pos[a].0 - pos[b].0, pos[a].1 - pos[b].1);
            let d = (dx * dx + dy * dy).sqrt().max(1e-4);
            let f = d * d / k;
            disp[a].0 -= dx / d * f;
            disp[a].1 -= dy / d * f;
            disp[b].0 += dx / d * f;
            disp[b].1 += dy / d * f;
        }

        for i in 0..n {
            let len = (disp[i].0 * disp[i].0 + disp[i].1 * disp[i].1)
                .sqrt()
                .max(1e-9);
            let step = len.min(temperature);
            pos[i].0 = (pos[i].0 + disp[i].0 / len * step).clamp(-1.0, 1.0);
            pos[i].1 = (pos[i].1 + disp[i].1 / len * step).clamp(-1.0, 1.0);
        }
    }

    nodes
        .iter()
        .zip(pos)
        .map(|(node, (x, y))| (node.id.clone(), x as f32, y as f32))
        .collect()
}

/// Generator bilangan semu sederhana (LCG) agar hasil stabil lintas platform.
struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1))
    }

    fn unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str) -> GraphNode {
        GraphNode {
            id: id.into(),
            weight: 1.0,
        }
    }

    fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
    }

    #[test]
    fn positions_are_finite_and_bounded_for_large_graph() {
        let nodes: Vec<GraphNode> = (0..300).map(|i| node(&format!("n{i}"))).collect();
        let edges: Vec<GraphEdge> = (1..300)
            .map(|i| GraphEdge {
                a: format!("n{}", i - 1),
                b: format!("n{i}"),
            })
            .collect();
        let out = layout(&nodes, &edges, LayoutOpts::default());
        assert_eq!(out.len(), 300);
        for (_, x, y) in out {
            assert!(x.is_finite() && y.is_finite());
            assert!((-1.0..=1.0).contains(&x) && (-1.0..=1.0).contains(&y));
        }
    }

    #[test]
    fn linked_nodes_end_up_closer_than_unlinked_ones() {
        let nodes: Vec<GraphNode> = ["a1", "a2", "a3", "b1", "b2", "b3"]
            .iter()
            .map(|id| node(*id))
            .collect();
        let edges = vec![
            GraphEdge {
                a: "a1".into(),
                b: "a2".into(),
            },
            GraphEdge {
                a: "a2".into(),
                b: "a3".into(),
            },
            GraphEdge {
                a: "a1".into(),
                b: "a3".into(),
            },
            GraphEdge {
                a: "b1".into(),
                b: "b2".into(),
            },
            GraphEdge {
                a: "b2".into(),
                b: "b3".into(),
            },
            GraphEdge {
                a: "b1".into(),
                b: "b3".into(),
            },
        ];
        let out = layout(&nodes, &edges, LayoutOpts::default());
        let p = |id: &str| {
            let (_, x, y) = out.iter().find(|(n, _, _)| n == id).expect("node");
            (*x, *y)
        };
        let intra = dist(p("a1"), p("a2")) + dist(p("b1"), p("b2"));
        let inter = dist(p("a1"), p("b1")) + dist(p("a2"), p("b2"));
        assert!(intra < inter, "intra={intra} inter={inter}");
    }

    #[test]
    fn same_seed_gives_same_layout() {
        let nodes: Vec<GraphNode> = (0..10).map(|i| node(&format!("n{i}"))).collect();
        let a = layout(
            &nodes,
            &[],
            LayoutOpts {
                seed: 7,
                iterations: 50,
            },
        );
        let b = layout(
            &nodes,
            &[],
            LayoutOpts {
                seed: 7,
                iterations: 50,
            },
        );
        assert_eq!(a, b);
    }
}
