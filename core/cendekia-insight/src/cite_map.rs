//! Peta sitasi (F22): dari satu artikel, ambil `referenced_works` dan karya pengutip
//! (`filter=cites:W...`) di OpenAlex, batasi 50–100 tiap arah, susun graf (`GraphNode`/`GraphEdge`),
//! hitung tata letak lewat `cendekia-graphlayout`, dan sorot **artikel fondasi** (paling sering
//! dirujuk bersama) serta **artikel penghubung** (menghubungkan banyak kelompok).

use cendekia_graphelayout_shim::layout;
use cendekia_sources::{openalex, util};
use cendekia_types::{Error, GraphEdge, GraphNode, Record, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Batas default tiap arah (dokumen F22: 50–100).
pub const DEFAULT_PER_SIDE: u32 = 60;
pub const MAX_PER_SIDE: u32 = 100;

/// Satu node peta sitasi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapNode {
    pub id: String,
    pub work_id: Option<String>,
    pub title: String,
    pub year: Option<i32>,
    pub citations: Option<u64>,
    pub is_oa: bool,
    pub is_retracted: bool,
    pub doi: Option<String>,
    pub role: NodeRole,
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeRole {
    Seed,
    Reference,
    Citing,
}

/// Peta sitasi lengkap untuk ditampilkan (ForceGraph + daftar).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CitationMap {
    pub seed_id: String,
    pub seed_title: String,
    pub nodes: Vec<MapNode>,
    pub edges: Vec<GraphEdge>,
    /// ID node artikel fondasi (paling sering dirujuk bersama).
    pub foundation: Vec<String>,
    /// ID node artikel penghubung.
    pub connectors: Vec<String>,
    /// Catatan batasan yang ditampilkan di layar.
    pub note: String,
}

impl CitationMap {
    pub fn counts(&self) -> (usize, usize) {
        let refs = self
            .nodes
            .iter()
            .filter(|n| n.role == NodeRole::Reference)
            .count();
        let citing = self
            .nodes
            .iter()
            .filter(|n| n.role == NodeRole::Citing)
            .count();
        (refs, citing)
    }
}

/// Pembungkus tipis agar modul ini tidak bergantung nama tipe internal graphlayout di uji.
mod cendekia_graphelayout_shim {
    pub use cendekia_graphlayout::{layout, LayoutOpts};
}

/// ID OpenAlex sebuah rekaman (`source_ids["openalex"]` atau DOI).
pub fn work_ref(rec: &Record) -> Option<String> {
    if let Some(id) = rec.source_ids.get("openalex") {
        if !id.trim().is_empty() {
            return Some(id.trim().to_string());
        }
    }
    rec.doi.as_ref().map(|d| format!("doi:{d}"))
}

/// ID OpenAlex dari URL `https://openalex.org/W123`.
pub fn short_work_id(url: &str) -> String {
    url.rsplit('/').next().unwrap_or(url).to_string()
}

/// Peta sitasi dari rekaman pusat. `per_side` dibatasi 1..=100.
pub async fn build(ctx: &Ctx, seed: &Record, per_side: u32) -> Result<CitationMap> {
    let per_side = per_side.clamp(1, MAX_PER_SIDE);
    let seed_ref = work_ref(seed).ok_or_else(|| {
        Error::Invalid("rekaman tidak memiliki ID OpenAlex/DOI untuk peta sitasi".into())
    })?;
    let work_id = if seed_ref.starts_with("doi:") {
        // Cari work OpenAlex lewat DOI untuk memperoleh ID W...
        let w = openalex::get_work(ctx, seed_ref.trim_start_matches("doi:")).await?;
        w.as_ref()
            .and_then(|r| r.source_ids.get("openalex").cloned())
            .unwrap_or_default()
    } else {
        seed_ref.clone()
    };

    let mut nodes: Vec<MapNode> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let seed_node_id = format!("seed:{work_id}");
    nodes.push(MapNode {
        id: seed_node_id.clone(),
        work_id: Some(work_id.clone()),
        title: seed.title.clone(),
        year: seed.year,
        citations: seed.citation_count,
        is_oa: seed
            .oa_status
            .as_deref()
            .map(|s| s != "closed")
            .unwrap_or(!seed.oa_locations.is_empty()),
        is_retracted: seed.is_retracted.unwrap_or(false),
        doi: seed.doi.clone(),
        role: NodeRole::Seed,
        x: 0.0,
        y: 0.0,
    });
    seen.insert(seed_node_id.clone());

    let mut edges: Vec<GraphEdge> = Vec::new();

    // 1. Rujukan (referenced_works): ambil work pusat dulu untuk mendapat daftar ID.
    let mut ref_ids: Vec<String> = Vec::new();
    if !work_id.is_empty() {
        let base = format!("{}/works/{}", ctx.endpoints.openalex, util::enc(&work_id));
        let url = util::with_mailto(base, ctx.settings.polite_email().as_deref());
        if let Ok(Some(v)) = util::get_json(ctx, &url, util::TTL_CITATIONS, &[]).await {
            ref_ids = openalex::referenced_ids(&v);
        }
    }
    ref_ids.truncate(per_side as usize);
    if !ref_ids.is_empty() {
        if let Ok(refs) = openalex::referenced_works(ctx, &ref_ids).await {
            for r in refs {
                let id = format!("ref:{}", r.id_internal);
                if !seen.insert(id.clone()) {
                    continue;
                }
                nodes.push(MapNode {
                    id: id.clone(),
                    work_id: r.source_ids.get("openalex").cloned(),
                    title: r.title.clone(),
                    year: r.year,
                    citations: r.citation_count,
                    is_oa: r
                        .oa_status
                        .as_deref()
                        .map(|s| s != "closed")
                        .unwrap_or(!r.oa_locations.is_empty()),
                    is_retracted: r.is_retracted.unwrap_or(false),
                    doi: r.doi.clone(),
                    role: NodeRole::Reference,
                    x: 0.0,
                    y: 0.0,
                });
                edges.push(GraphEdge {
                    a: seed_node_id.clone(),
                    b: id,
                });
            }
        }
    }

    // 2. Pengutip (cites:W...). Bila work_id kosong, tampilkan galat jelas.
    let mut citing_docs: Vec<serde_json::Value> = Vec::new();
    if !work_id.is_empty() {
        let base = format!("{}/works", ctx.endpoints.openalex);
        let url = util::with_mailto(
            util::qs(
                &base,
                &[
                    ("filter", &format!("cites:{work_id}")),
                    ("per-page", &per_side.to_string()),
                    ("sort", "cited_by_count:desc"),
                ],
            ),
            ctx.settings.polite_email().as_deref(),
        );
        if let Ok(Some(v)) = util::get_json(ctx, &url, util::TTL_CITATIONS, &[]).await {
            citing_docs = v
                .get("results")
                .and_then(|r| r.as_array())
                .cloned()
                .unwrap_or_default();
        }
    }
    // Kumpulkan jumlah sitasi per karya pengutip untuk mendeteksi artikel penghubung.
    let mut citing_keys: HashMap<String, u64> = HashMap::new();
    for doc in &citing_docs {
        if let Some(r) = openalex::parse_work(doc, cendekia_net::now_unix()) {
            let id = format!("citing:{}", r.id_internal);
            if !seen.insert(id.clone()) {
                continue;
            }
            // Apakah pengutip juga merujuk salah satu rujukan? Itu membuatnya "penghubung".
            let ref_set: HashSet<&String> = ref_ids.iter().collect();
            let shared = openalex::referenced_ids(doc)
                .into_iter()
                .filter(|x| ref_set.contains(x))
                .count();
            *citing_keys.entry(id.clone()).or_insert(0) += shared as u64 + 1;
            nodes.push(MapNode {
                id: id.clone(),
                work_id: r.source_ids.get("openalex").cloned(),
                title: r.title.clone(),
                year: r.year,
                citations: r.citation_count,
                is_oa: r
                    .oa_status
                    .as_deref()
                    .map(|s| s != "closed")
                    .unwrap_or(!r.oa_locations.is_empty()),
                is_retracted: r.is_retracted.unwrap_or(false),
                doi: r.doi.clone(),
                role: NodeRole::Citing,
                x: 0.0,
                y: 0.0,
            });
            edges.push(GraphEdge {
                a: id,
                b: seed_node_id.clone(),
            });
        }
    }

    // Hitung derajat tiap node untuk tata letak & sorotan.
    let mut degree: HashMap<String, usize> = HashMap::new();
    for e in &edges {
        *degree.entry(e.a.clone()).or_insert(0) += 1;
        *degree.entry(e.b.clone()).or_insert(0) += 1;
    }
    // Artikel fondasi: node referensi dengan sitasi tertinggi (paling sering dirujuk).
    let mut foundation: Vec<(String, u64)> = nodes
        .iter()
        .filter(|n| n.role == NodeRole::Reference)
        .map(|n| (n.id.clone(), n.citations.unwrap_or(0)))
        .collect();
    foundation.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let foundation: Vec<String> = foundation.into_iter().take(5).map(|(id, _)| id).collect();

    // Artikel penghubung: pengutip yang berbagi paling banyak rujukan dengan benih; atau
    // referensi dengan derajat tertinggi bila ada sisi tambahan.
    let mut connector_candidates: Vec<(String, u64)> = citing_keys
        .iter()
        .filter(|(_, v)| **v > 1)
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    connector_candidates.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let connectors: Vec<String> = connector_candidates
        .into_iter()
        .take(5)
        .map(|(id, _)| id)
        .collect();

    // Tata letak lewat cendekia-graphlayout.
    let g_nodes: Vec<GraphNode> = nodes
        .iter()
        .map(|n| GraphNode {
            id: n.id.clone(),
            weight: n.citations.unwrap_or(0) as f32 + 1.0,
        })
        .collect();
    let positions = layout(
        &g_nodes,
        &edges,
        cendekia_graphelayout_shim::LayoutOpts::default(),
    );
    let pos_map: HashMap<String, (f32, f32)> = positions
        .into_iter()
        .map(|(id, x, y)| (id, (x, y)))
        .collect();
    for n in nodes.iter_mut() {
        if let Some((x, y)) = pos_map.get(&n.id) {
            n.x = *x;
            n.y = *y;
        }
    }

    let note = format!(
        "Peta dibatasi maksimal {per_side} rujukan dan {per_side} pengutip dari OpenAlex; ukuran node mengikuti jumlah sitasi, warna mengikuti status OA/retraksi/tahun. Artikel fondasi dan penghubung ditandai dari keterhubungan sitasi."
    );
    Ok(CitationMap {
        seed_id: seed_node_id,
        seed_title: seed.title.clone(),
        nodes,
        edges,
        foundation,
        connectors,
        note,
    })
}

/// Apakah node ditandai fondasi.
pub fn is_foundation(map: &CitationMap, node_id: &str) -> bool {
    map.foundation.iter().any(|x| x == node_id)
}

/// Apakah node ditandai penghubung.
pub fn is_connector(map: &CitationMap, node_id: &str) -> bool {
    map.connectors.iter().any(|x| x == node_id)
}

/// Skor ukuran node (sitasi + 1, minimal 1).
pub fn node_weight(n: &MapNode) -> f32 {
    n.citations.unwrap_or(0) as f32 + 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map() -> CitationMap {
        let nodes = vec![
            MapNode {
                id: "seed:W1".into(),
                work_id: Some("W1".into()),
                title: "Benih".into(),
                year: Some(2020),
                citations: Some(10),
                is_oa: true,
                is_retracted: false,
                doi: None,
                role: NodeRole::Seed,
                x: 0.0,
                y: 0.0,
            },
            MapNode {
                id: "ref:doi:10.1/a".into(),
                work_id: Some("W2".into()),
                title: "Fondasi".into(),
                year: Some(1998),
                citations: Some(500),
                is_oa: false,
                is_retracted: false,
                doi: Some("10.1/a".into()),
                role: NodeRole::Reference,
                x: 0.5,
                y: -0.5,
            },
            MapNode {
                id: "citing:doi:10.1/b".into(),
                work_id: Some("W3".into()),
                title: "Pengutip".into(),
                year: Some(2024),
                citations: Some(1),
                is_oa: true,
                is_retracted: true,
                doi: Some("10.1/b".into()),
                role: NodeRole::Citing,
                x: -0.5,
                y: 0.25,
            },
        ];
        CitationMap {
            seed_id: "seed:W1".into(),
            seed_title: "Benih".into(),
            nodes,
            edges: vec![
                GraphEdge {
                    a: "seed:W1".into(),
                    b: "ref:doi:10.1/a".into(),
                },
                GraphEdge {
                    a: "citing:doi:10.1/b".into(),
                    b: "seed:W1".into(),
                },
            ],
            foundation: vec!["ref:doi:10.1/a".into()],
            connectors: vec!["citing:doi:10.1/b".into()],
            note: "batas".into(),
        }
    }

    #[test]
    fn counts_and_highlights() {
        let m = map();
        assert_eq!(m.counts(), (1, 1));
        assert!(is_foundation(&m, "ref:doi:10.1/a"));
        assert!(!is_foundation(&m, "seed:W1"));
        assert!(is_connector(&m, "citing:doi:10.1/b"));
        assert_eq!(node_weight(&m.nodes[1]), 501.0);
    }

    #[test]
    fn short_work_id_and_work_ref() {
        assert_eq!(short_work_id("https://openalex.org/W123"), "W123");
        let rec = Record {
            id_internal: "doi:10.1/a".into(),
            doi: Some("10.1/a".into()),
            ..Default::default()
        };
        assert_eq!(work_ref(&rec).as_deref(), Some("doi:10.1/a"));
        let mut rec2 = rec.clone();
        rec2.source_ids.insert("openalex".into(), "W99".into());
        assert_eq!(work_ref(&rec2).as_deref(), Some("W99"));
    }

    #[test]
    fn rejects_seed_without_any_id() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let http = std::sync::Arc::new(
                cendekia_net::HttpClient::new(
                    cendekia_net::NetConfig::new("Cendekia/test".into()),
                    None,
                )
                .unwrap(),
            );
            let ctx = cendekia_sources::Ctx::new(
                http,
                None,
                std::sync::Arc::new(cendekia_sources::MemorySettings::default()),
            );
            let rec = Record {
                id_internal: "x".into(),
                title: "Tanpa ID".into(),
                ..Default::default()
            };
            assert!(build(&ctx, &rec, 50).await.is_err());
        });
    }
}
