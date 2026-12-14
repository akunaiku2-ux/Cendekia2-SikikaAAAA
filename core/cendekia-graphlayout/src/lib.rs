//! Tata letak graf. Gelombang 0 menempatkan node pada lingkaran deterministik sebagai pengganti
//! Fruchterman–Reingold yang dijadwalkan di Gelombang 1; kontrak dan keluaran sudah final.

use cendekia_types::GraphNode;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LayoutOpts {
    pub seed: u64,
    pub iterations: u32,
}

impl Default for LayoutOpts {
    fn default() -> Self {
        Self {
            seed: 42,
            iterations: 300,
        }
    }
}

/// Mengembalikan `(id, x, y)` untuk setiap node, dengan koordinat dalam rentang [-1, 1].
pub fn layout(
    nodes: &[GraphNode],
    _edges: &[cendekia_types::GraphEdge],
    _opts: LayoutOpts,
) -> Vec<(String, f32, f32)> {
    let n = nodes.len().max(1) as f32;
    nodes
        .iter()
        .enumerate()
        .map(|(i, node)| {
            let angle = std::f32::consts::TAU * (i as f32) / n;
            (node.id.clone(), angle.cos(), angle.sin())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_are_finite_and_bounded() {
        let nodes: Vec<GraphNode> = (0..5)
            .map(|i| GraphNode {
                id: format!("n{i}"),
                weight: 1.0,
            })
            .collect();
        let out = layout(&nodes, &[], LayoutOpts::default());
        assert_eq!(out.len(), 5);
        for (_, x, y) in out {
            assert!(x.is_finite() && y.is_finite());
            assert!((-1.0..=1.0).contains(&x) && (-1.0..=1.0).contains(&y));
        }
    }
}
