//! Wawasan literatur (Agen 2): peta sitasi (F22), konteks sitasi (F23), pencari celah (F28),
//! kebaruan judul (F29), pintu Wikipedia/Wikidata (F30), jejak dataset & instrumen (F31), dan
//! calon pembimbing/penguji/kolaborator (F32). Logika peringatan topik (F43) ada di
//! `cendekia-search::orchestrator` dan dipicu dari FFI.

pub mod citation_context;
pub mod cite_map;
pub mod gap;
pub mod novelty;
pub mod supervisor;
pub mod trace;
pub mod wiki_door;

use cendekia_sources::Ctx;
use cendekia_types::IndexApi;
use std::sync::Arc;

/// Mesin wawasan: memegang konteks jaringan + indeks statis opsional (F04/F28/F29).
pub struct InsightEngine {
    pub ctx: Arc<Ctx>,
    pub index: Arc<dyn IndexApi>,
}

impl InsightEngine {
    pub fn new(ctx: Arc<Ctx>, index: Arc<dyn IndexApi>) -> Self {
        Self { ctx, index }
    }
}
