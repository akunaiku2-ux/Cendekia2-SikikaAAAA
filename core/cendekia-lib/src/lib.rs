use cendekia_cite::{csv_cell, CitationEngine};
use cendekia_store::Store;
use cendekia_types::{
    CslItem, DataPorter, Dependent, Error, ExportScope, GraphEdge, GraphNode, ImportReport,
    LibraryApi, LinkRef, MergeMode, PortBundle, Record, Result, WorkMeta,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA: &str = include_str!("../../cendekia-store/migrations/a3/0001_library.sql");
const CHECKLIST_TEMPLATES: &str = include_str!("../../../data/checklists/templates.json");
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}

fn make_id(prefix: &str) -> String {
    format!("{prefix}-{}-{}", unix_now(), NEXT_ID.fetch_add(1, Ordering::Relaxed))
}

fn invalid(error: impl std::fmt::Display) -> Error {
    Error::Invalid(error.to_string())
}

fn slug(text:&str)->String{
    let mut result=String::new();let mut dash=false;
    for ch in text.chars().flat_map(char::to_lowercase){
        if ch.is_alphanumeric(){result.push(ch);dash=false;}
        else if !result.is_empty()&&!dash{result.push('-');dash=true;}
        if result.chars().count()>=60{break;}
    }
    let trimmed=result.trim_matches('-').to_string();
    if trimmed.is_empty(){"note".into()}else{trimmed}
}

fn wiki_targets(text:&str)->Vec<String>{
    text.split("[[").skip(1).filter_map(|part|part.split_once("]]"))
        .map(|(title,_)|title.trim().to_string()).filter(|title|!title.is_empty()).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LibrarySnapshot {
    records: Vec<Record>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChecklistTemplate { pub id:String, pub title:String, pub items:Vec<String> }

#[derive(Debug,Clone,PartialEq,Eq)]
pub struct ThesisProgress { pub chapter_count:u32, pub target_words:u64, pub current_words:u64, pub due_chapters:u32 }

#[derive(Debug,Clone,PartialEq,Eq)]
pub struct ThesisMeeting { pub id:String, pub meeting_at:i64, pub supervisor:String, pub notes:String, pub follow_up:String }

#[derive(Debug,Clone,PartialEq,Eq)]
pub struct ChecklistProgress { pub checked:u32, pub total:u32 }

#[derive(Debug,Clone,PartialEq,Eq)]
pub struct ZoteroSyncState { pub item_id:String, pub local_revision:u64, pub remote_version:Option<u64>, pub synced_at:i64 }

#[derive(Debug,Clone,PartialEq,Eq)]
pub enum ZoteroSyncAction {
    UpToDate,
    CreateRemote,
    PushLocal { if_unmodified_since_version:u64 },
    PullRemote { remote_version:u64 },
    KeepBothConflict { remote_version:u64 },
    RemoteDeletionNeedsReview { last_remote_version:u64 },
    LocalEditAfterRemoteDeletion { last_remote_version:u64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReviewSchedule { pub interval_days: u32, pub ease: f64, pub repetitions: u32 }

#[derive(Debug,Clone,PartialEq)]
pub struct DiversityAudit {
    pub source:String,
    pub fetched_at:i64,
    pub works:usize,
    pub countries:BTreeMap<String,usize>,
    pub languages:BTreeMap<String,usize>,
    pub years:BTreeMap<i32,usize>,
    pub open_access_share:Option<f64>,
    pub indonesia_author_share:Option<f64>,
}

pub fn diversity_audit(metadata:&[WorkMeta],source:&str,fetched_at:i64)->Result<DiversityAudit>{
    if source.trim().is_empty()||fetched_at<=0{return Err(Error::Invalid("sumber dan waktu ambil metadata wajib dicatat".into()));}
    let mut countries=BTreeMap::new();let mut languages=BTreeMap::new();let mut years=BTreeMap::new();
    let mut oa_known=0;let mut oa_count=0;let mut author_known=0;let mut indonesia_authors=0;
    for work in metadata{
        for country in &work.countries{let country=country.trim();if !country.is_empty(){*countries.entry(country.to_string()).or_insert(0)+=1;}}
        if let Some(lang)=work.lang.as_deref().map(str::trim).filter(|s|!s.is_empty()){*languages.entry(lang.to_lowercase()).or_insert(0)+=1;}
        if let Some(year)=work.year{*years.entry(year).or_insert(0)+=1;}
        if let Some(oa)=work.is_oa{oa_known+=1;if oa{oa_count+=1;}}
        for author in &work.authors{if let Some(country)=author.country.as_deref().map(str::trim).filter(|s|!s.is_empty()){
            author_known+=1;if matches!(country.to_ascii_lowercase().as_str(),"id"|"idn"|"indonesia"){indonesia_authors+=1;}
        }}
    }
    Ok(DiversityAudit{source:source.trim().to_string(),fetched_at,works:metadata.len(),countries,languages,years,open_access_share:(oa_known>0).then_some(oa_count as f64/oa_known as f64),indonesia_author_share:(author_known>0).then_some(indonesia_authors as f64/author_known as f64)})
}

impl DiversityAudit {
    pub fn export_csv(&self)->String{
        let mut rows=vec!["category,value,count,source,fetched_at".to_string()];
        for (category,values) in [("country",&self.countries),("language",&self.languages)]{for(value,count)in values{rows.push(format!("{category},\"{}\",{count},\"{}\",{}",value.replace('"',"\"\""),self.source.replace('"',"\"\""),self.fetched_at));}}
        for(year,count)in &self.years{rows.push(format!("year,{year},{count},\"{}\",{}",self.source.replace('"',"\"\""),self.fetched_at));}
        rows.join("\n")
    }

    pub fn summary_markdown(&self)->String{
        format!("Ringkasan deskriptif {} karya. OA: {} (hanya metadata yang diketahui); penulis berafiliasi Indonesia: {} (hanya negara afiliasi yang diketahui). Sumber: {}; diambil: {}. Kategori tidak diketahui tidak dihitung.",self.works,percent(self.open_access_share),percent(self.indonesia_author_share),self.source,self.fetched_at)
    }
}

fn percent(value:Option<f64>)->String{value.map(|v|format!("{:.1}%",v*100.0)).unwrap_or_else(||"tidak tersedia".into())}

/// Merencanakan satu item Zotero tanpa melakukan jaringan atau mengubah data bibliografi.
pub fn plan_zotero_sync(local_revision:u64,baseline:Option<&ZoteroSyncState>,current_remote_version:Option<u64>)->ZoteroSyncAction{
    let local_changed=baseline.map_or(local_revision>0,|state|local_revision!=state.local_revision);
    let baseline_remote_version=baseline.and_then(|state|state.remote_version);
    match (baseline_remote_version,current_remote_version){
        (None,None)=>if local_changed{ZoteroSyncAction::CreateRemote}else{ZoteroSyncAction::UpToDate},
        (None,Some(remote_version))=>if local_changed{ZoteroSyncAction::KeepBothConflict{remote_version}}else{ZoteroSyncAction::PullRemote{remote_version}},
        (Some(last_remote_version),None)=>if local_changed{ZoteroSyncAction::LocalEditAfterRemoteDeletion{last_remote_version}}else{ZoteroSyncAction::RemoteDeletionNeedsReview{last_remote_version}},
        (Some(last_remote_version),Some(remote_version))=>{
            let remote_changed=remote_version!=last_remote_version;
            match (local_changed,remote_changed){
                (false,false)=>ZoteroSyncAction::UpToDate,
                (true,false)=>ZoteroSyncAction::PushLocal{if_unmodified_since_version:remote_version},
                (false,true)=>ZoteroSyncAction::PullRemote{remote_version},
                (true,true)=>ZoteroSyncAction::KeepBothConflict{remote_version},
            }
        }
    }
}

pub fn sm2_schedule(previous: ReviewSchedule, quality: u8) -> Result<ReviewSchedule> {
    if quality > 5 || !previous.ease.is_finite() || previous.ease < 1.3 {
        return Err(Error::Invalid("nilai SM-2 harus 0–5 dan ease minimal 1,3".into()));
    }
    let ease = (previous.ease + 0.1 - (5 - quality) as f64 * (0.08 + (5 - quality) as f64 * 0.02)).max(1.3);
    if quality < 3 {
        return Ok(ReviewSchedule { interval_days: 1, ease, repetitions: 0 });
    }
    let interval_days = match previous.repetitions { 0 => 1, 1 => 6, _ => (previous.interval_days as f64 * ease).round().clamp(1.0, u32::MAX as f64) as u32 };
    Ok(ReviewSchedule { interval_days, ease, repetitions: previous.repetitions.saturating_add(1) })
}

/// Layanan perpustakaan lokal. Setiap perubahan disimpan langsung ke SQLite perangkat.
pub struct LibraryService {
    store: Arc<Store>,
}

impl LibraryService {
    pub fn new(store: Arc<Store>) -> Result<Self> {
        store.with_conn(|connection| connection.execute_batch(SCHEMA))?;
        Ok(Self { store })
    }

    /// Catat baseline hanya setelah satu operasi Zotero jarak jauh berhasil dikonfirmasi.
    pub fn save_zotero_sync_state(&self,item_id:&str,local_revision:u64,remote_version:Option<u64>)->Result<()> {
        let item_id=item_id.trim();
        if item_id.is_empty()||local_revision>i64::MAX as u64{return Err(Error::Invalid("ID item atau revisi Zotero tidak valid".into()));}
        let remote_version=remote_version.map(i64::try_from).transpose().map_err(invalid)?;
        self.store.with_conn(|connection|connection.execute(
            "INSERT INTO lib_zotero_state(key,value,remote_version,synced_at) VALUES (?1,?2,?3,?4) ON CONFLICT(key) DO UPDATE SET value=excluded.value,remote_version=excluded.remote_version,synced_at=excluded.synced_at",
            params![item_id,local_revision.to_string(),remote_version,unix_now()],
        ))?;
        Ok(())
    }

    pub fn zotero_sync_state(&self,item_id:&str)->Result<Option<ZoteroSyncState>>{
        let stored=self.store.with_conn(|connection|connection.query_row(
            "SELECT value,remote_version,synced_at FROM lib_zotero_state WHERE key=?1",
            [item_id.trim()],
            |row|Ok((row.get::<_,String>(0)?,row.get::<_,Option<i64>>(1)?,row.get::<_,i64>(2)?)),
        ).optional())?;
        stored.map(|(value,remote_version,synced_at)|{
            let local_revision=value.parse::<u64>().map_err(invalid)?;
            let remote_version=remote_version.map(u64::try_from).transpose().map_err(invalid)?;
            Ok(ZoteroSyncState{item_id:item_id.trim().to_string(),local_revision,remote_version,synced_at})
        }).transpose()
    }

    pub fn create_collection(&self, name: &str) -> Result<String> {
        let normalized = name.trim();
        if normalized.is_empty() {
            return Err(Error::Invalid("nama koleksi kosong".into()));
        }
        let id = make_id("collection");
        self.store.with_conn(|connection| {
            connection.execute(
                "INSERT INTO lib_collections(id, name, created_at) VALUES (?1, ?2, ?3)",
                params![id, normalized, unix_now()],
            )
        })?;
        Ok(id)
    }

    pub fn add_tag(&self, item_id: &str, tag: &str) -> Result<()> {
        let tag = tag.trim();
        if tag.is_empty() {
            return Err(Error::Invalid("tag kosong".into()));
        }
        self.store.with_conn(|connection| {
            connection.execute(
                "INSERT INTO lib_tags(id, name) VALUES (?1, ?2) ON CONFLICT(name) DO NOTHING",
                params![make_id("tag"), tag],
            )?;
            connection.execute(
                "INSERT OR IGNORE INTO lib_item_tags(item_id, tag_id)
                 SELECT ?1, id FROM lib_tags WHERE name = ?2",
                params![item_id, tag],
            )
        })?;
        Ok(())
    }

    pub fn add_note(&self, item_id: Option<&str>, title: &str, body: &str) -> Result<String> {
        if body.trim().is_empty() {
            return Err(Error::Invalid("isi catatan kosong".into()));
        }
        let id = make_id("note");
        let now = unix_now();
        let wiki_links=wiki_targets(body);
        self.store.with_conn(|connection| {
            connection.execute(
                "INSERT INTO lib_notes(id,item_id,title,body,created_at,updated_at) VALUES (?1,?2,?3,?4,?5,?5)",
                params![id, item_id, title.trim(), body, now],
            )?;
            connection.execute(
                "INSERT INTO lib_notes_fts(note_id,title,body) VALUES (?1,?2,?3)",
                params![id, title.trim(), body],
            )?;
            for target_title in &wiki_links {
                let target: Option<String>=connection.query_row("SELECT id FROM lib_notes WHERE lower(title)=lower(?1) AND id<>?2 LIMIT 1",params![target_title,id],|row|row.get(0)).optional()?;
                if let Some(target)=target { connection.execute("INSERT OR IGNORE INTO lib_note_links(source_id,target_id) VALUES (?1,?2)",params![id,target])?; }
            }
            if let Some(item_id) = item_id {
                let (title, authors, abstract, highlights): (String,String,String,String) = connection.query_row(
                    "SELECT title,authors,abstract,highlights FROM lib_fts WHERE item_id=?1",
                    [item_id],
                    |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
                ).optional()?.unwrap_or_default();
                let note_text: String = connection.query_row("SELECT group_concat(body,' ') FROM lib_notes WHERE item_id=?1",[item_id],|row|row.get::<_,Option<String>>(0))?.unwrap_or_default();
                connection.execute("DELETE FROM lib_fts WHERE item_id=?1",[item_id])?;
                connection.execute("INSERT INTO lib_fts(item_id,title,authors,abstract,notes,highlights) VALUES (?1,?2,?3,?4,?5,?6)",params![item_id,title,authors,abstract,note_text,highlights])?;
            }
            Ok(())
        })?;
        Ok(id)
    }

    pub fn add_highlight(&self, item_id: &str, page: Option<u32>, quote: &str, note: &str) -> Result<String> {
        if quote.trim().is_empty() {
            return Err(Error::Invalid("kutipan sorotan kosong".into()));
        }
        let id = make_id("highlight");
        self.store.with_conn(|connection| {
            connection.execute(
                "INSERT INTO lib_highlights(id,item_id,page,quote,note,created_at) VALUES (?1,?2,?3,?4,?5,?6)",
                params![id, item_id, page, quote.trim(), note.trim(), unix_now()],
            )?;
            let (title, authors, abstract, notes): (String, String, String, String) = connection.query_row(
                "SELECT title,authors,abstract,notes FROM lib_fts WHERE item_id=?1 LIMIT 1",
                [item_id],
                |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?,row.get(3)?)),
            ).optional()?.unwrap_or_default();
            let highlights: String = connection.query_row(
                "SELECT group_concat(quote,' ') FROM lib_highlights WHERE item_id=?1",
                [item_id],
                |row| row.get::<_,Option<String>>(0),
            )?.unwrap_or_default();
            connection.execute("DELETE FROM lib_fts WHERE item_id=?1",[item_id])?;
            connection.execute(
                "INSERT INTO lib_fts(item_id,title,authors,abstract,notes,highlights) VALUES (?1,?2,?3,?4,?5,?6)",
                params![item_id,title,authors,abstract,notes,highlights],
            )
        })?;
        Ok(id)
    }

    pub fn search(&self, query: &str, limit: u32) -> Result<Vec<String>> {
        let q = query.trim();
        if q.is_empty() { return Ok(Vec::new()); }
        let phrase = format!("\"{}\"", q.replace('"', "\"\""));
        self.store.with_conn(|connection| {
            let mut statement = connection.prepare(
                "SELECT item_id FROM lib_fts WHERE lib_fts MATCH ?1 ORDER BY rank LIMIT ?2",
            )?;
            let rows = statement.query_map(params![phrase, limit.clamp(1, 500)], |row| row.get(0))?;
            rows.collect()
        })
    }

    pub fn search_notes(&self, query: &str, limit: u32) -> Result<Vec<(String, String)>> {
        let q=query.trim();
        if q.is_empty(){return Ok(Vec::new());}
        let phrase=format!("\"{}\"",q.replace('"',"\"\""));
        self.store.with_conn(|connection|{
            let mut statement=connection.prepare("SELECT note_id,title FROM lib_notes_fts WHERE lib_notes_fts MATCH ?1 ORDER BY rank LIMIT ?2")?;
            let rows=statement.query_map(params![phrase,limit.clamp(1,500)],|row|Ok((row.get(0)?,row.get(1)?)))?;
            rows.collect()
        })
    }

    pub fn set_read_status(&self, item_id: &str, status: &str, favorite: bool) -> Result<()> {
        const STATUSES:&[&str]=&["unread","reading","read","paused"];
        if !STATUSES.contains(&status){return Err(Error::Invalid("status baca tidak dikenal".into()));}
        self.store.with_conn(|connection|connection.execute("UPDATE lib_items SET status=?1,favorite=?2,updated_at=?3 WHERE id=?4",params![status,favorite,unix_now(),item_id]))?;
        Ok(())
    }

    pub fn attach_file(&self, item_id: &str, file_ref: &str, media_type: Option<&str>) -> Result<String> {
        if file_ref.trim().is_empty(){return Err(Error::Invalid("referensi berkas kosong".into()));}
        let id=make_id("file");
        self.store.with_conn(|connection|connection.execute("INSERT INTO lib_files(id,item_id,file_ref,media_type,created_at) VALUES (?1,?2,?3,?4,?5)",params![id,item_id,file_ref,media_type,unix_now()]))?;
        Ok(id)
    }

    pub fn add_flashcard(&self, item_id: Option<&str>, front: &str, back: &str) -> Result<String> {
        if front.trim().is_empty() || back.trim().is_empty() {
            return Err(Error::Invalid("sisi depan dan belakang kartu wajib diisi".into()));
        }
        let id=make_id("card");
        self.store.with_conn(|connection|connection.execute("INSERT INTO lib_flashcards(id,item_id,front,back,due_at) VALUES (?1,?2,?3,?4,?5)",params![id,item_id,front.trim(),back.trim(),unix_now()]))?;
        Ok(id)
    }

    pub fn export_flashcards_anki(&self)->Result<Vec<u8>>{
        let cards=self.store.with_conn(|connection|{
            let mut statement=connection.prepare("SELECT front,back FROM lib_flashcards ORDER BY due_at,id")?;
            let rows=statement.query_map([],|row|Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        let mut csv=String::from("front,back\n");
        for(front,back)in cards{csv.push_str(&format!("{},{}\n",csv_cell(&front),csv_cell(&back)));}
        Ok(csv.into_bytes())
    }

    pub fn review_flashcard(&self, card_id: &str, quality: u8) -> Result<ReviewSchedule> {
        let (interval,ease,repetitions):(u32,f64,u32)=self.store.with_conn(|connection|connection.query_row("SELECT interval_days,ease,repetitions FROM lib_flashcards WHERE id=?1",[card_id],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?))))?;
        let schedule=sm2_schedule(ReviewSchedule{interval_days:interval,ease,repetitions},quality)?;
        let reviewed_at=unix_now();
        self.store.with_conn(|connection|{
            connection.execute("UPDATE lib_flashcards SET interval_days=?1,ease=?2,repetitions=?3,due_at=?4 WHERE id=?5",params![schedule.interval_days,schedule.ease,schedule.repetitions,reviewed_at+schedule.interval_days as i64*86_400,card_id])?;
            connection.execute("INSERT INTO lib_card_reviews(id,card_id,quality,reviewed_at,interval_days,ease) VALUES (?1,?2,?3,?4,?5,?6)",params![make_id("review"),card_id,quality,reviewed_at,schedule.interval_days,schedule.ease])
        })?;
        Ok(schedule)
    }

    pub fn new_thesis_project(&self, title: &str) -> Result<String> {
        if title.trim().is_empty(){return Err(Error::Invalid("judul proyek kosong".into()));}
        let id=make_id("thesis");
        self.store.with_conn(|connection|connection.execute("INSERT INTO lib_thesis_projects(id,title,created_at) VALUES (?1,?2,?3)",params![id,title.trim(),unix_now()]))?;
        Ok(id)
    }

    pub fn add_thesis_chapter(&self, project_id:&str, title:&str, target_words:u32, due_at:Option<i64>)->Result<String>{
        if title.trim().is_empty(){return Err(Error::Invalid("judul bab kosong".into()));}
        let id=make_id("chapter");
        self.store.with_conn(|connection|connection.execute("INSERT INTO lib_thesis_chapters(id,project_id,title,target_words,due_at) VALUES (?1,?2,?3,?4,?5)",params![id,project_id,title.trim(),target_words,due_at]))?;
        Ok(id)
    }

    pub fn update_chapter_words(&self, chapter_id:&str, current_words:u32)->Result<()> {
        self.store.with_conn(|connection|connection.execute("UPDATE lib_thesis_chapters SET current_words=?1 WHERE id=?2",params![current_words,chapter_id]))?;
        Ok(())
    }

    pub fn add_thesis_meeting(&self,project_id:&str,meeting_at:i64,supervisor:&str,notes:&str,follow_up:&str)->Result<String>{
        if meeting_at<=0{return Err(Error::Invalid("waktu bimbingan tidak valid".into()));}
        let id=make_id("meeting");
        self.store.with_conn(|connection|connection.execute("INSERT INTO lib_thesis_meetings(id,project_id,meeting_at,supervisor,notes,follow_up) VALUES (?1,?2,?3,?4,?5,?6)",params![id,project_id,meeting_at,supervisor.trim(),notes.trim(),follow_up.trim()]))?;
        Ok(id)
    }

    pub fn thesis_meetings(&self,project_id:&str)->Result<Vec<ThesisMeeting>>{
        self.store.with_conn(|connection|{
            let mut statement=connection.prepare("SELECT id,meeting_at,supervisor,notes,follow_up FROM lib_thesis_meetings WHERE project_id=?1 ORDER BY meeting_at")?;
            let rows=statement.query_map([project_id],|row|Ok(ThesisMeeting{id:row.get(0)?,meeting_at:row.get(1)?,supervisor:row.get(2)?,notes:row.get(3)?,follow_up:row.get(4)?}))?;
            rows.collect()
        })
    }

    pub fn thesis_progress(&self,project_id:&str)->Result<ThesisProgress>{
        self.store.with_conn(|connection|connection.query_row("SELECT count(*),coalesce(sum(target_words),0),coalesce(sum(current_words),0),coalesce(sum(CASE WHEN due_at IS NOT NULL AND due_at>=?2 THEN 1 ELSE 0 END),0) FROM lib_thesis_chapters WHERE project_id=?1",params![project_id,unix_now()],|row|{let count:i64=row.get(0)?;let target:i64=row.get(1)?;let current:i64=row.get(2)?;let due:i64=row.get(3)?;Ok(ThesisProgress{chapter_count:count.max(0) as u32,target_words:target.max(0) as u64,current_words:current.max(0) as u64,due_chapters:due.max(0) as u32})}))
    }

    pub fn link_item_to_chapter(&self,item_id:&str,chapter_id:&str)->Result<()> {
        self.store.with_conn(|connection|connection.execute("INSERT OR IGNORE INTO lib_item_chapter_links(item_id,chapter_id) VALUES (?1,?2)",params![item_id,chapter_id]))?;
        Ok(())
    }

    pub fn create_matrix_project(&self,name:&str)->Result<String>{
        if name.trim().is_empty(){return Err(Error::Invalid("nama matriks kosong".into()));}
        let id=make_id("matrix");
        self.store.with_conn(|connection|connection.execute("INSERT INTO lib_matrix_projects(id,name) VALUES (?1,?2)",params![id,name.trim()]))?;
        for (position,title) in ["Tujuan","Teori","Metode","Sampel","Lokasi","Temuan","Keterbatasan","Relevansi"].iter().enumerate(){
            self.add_matrix_column(&id,title,position as u32)?;
        }
        Ok(id)
    }

    pub fn add_matrix_column(&self,project_id:&str,title:&str,position:u32)->Result<String>{
        if title.trim().is_empty(){return Err(Error::Invalid("nama kolom kosong".into()));}
        let id=make_id("column");
        self.store.with_conn(|connection|connection.execute("INSERT INTO lib_matrix_columns(id,project_id,title,position) VALUES (?1,?2,?3,?4)",params![id,project_id,title.trim(),position]))?;
        Ok(id)
    }

    pub fn matrix_columns(&self,project_id:&str)->Result<Vec<(String,String)>>{
        self.store.with_conn(|connection|{
            let mut statement=connection.prepare("SELECT id,title FROM lib_matrix_columns WHERE project_id=?1 ORDER BY position")?;
            let rows=statement.query_map([project_id],|row|Ok((row.get(0)?,row.get(1)?)))?;
            rows.collect()
        })
    }

    pub fn set_matrix_cell(&self,project_id:&str,item_id:&str,column_id:&str,body:&str)->Result<()>{
        self.store.with_conn(|connection|connection.execute("INSERT INTO lib_matrix_cells(project_id,item_id,column_id,body) VALUES (?1,?2,?3,?4) ON CONFLICT(project_id,item_id,column_id) DO UPDATE SET body=excluded.body",params![project_id,item_id,column_id,body]))?;
        Ok(())
    }

    pub fn export_matrix_csv(&self,project_id:&str)->Result<Vec<u8>>{
        let columns=self.matrix_columns(project_id)?;
        let rows=self.store.with_conn(|connection|{
            let mut statement=connection.prepare("SELECT json_extract(i.record_json,'$.title'),c.id,m.body FROM lib_matrix_cells m JOIN lib_items i ON i.id=m.item_id JOIN lib_matrix_columns c ON c.id=m.column_id WHERE m.project_id=?1 ORDER BY i.created_at,c.position")?;
            let cells=statement.query_map([project_id],|row|Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?)))?;
            cells.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        let mut data=BTreeMap::<String,BTreeMap<String,String>>::new();
        for(title,column,body)in rows{data.entry(title).or_default().insert(column,body);}
        let mut output=vec![std::iter::once("Judul".to_string()).chain(columns.iter().map(|(_,title)|title.clone())).map(|v|csv_cell(&v)).collect::<Vec<_>>().join(",")];
        for(title,cells)in data{output.push(std::iter::once(title).chain(columns.iter().map(|(id,_)|cells.get(id).cloned().unwrap_or_default())).map(|v|csv_cell(&v)).collect::<Vec<_>>().join(","));}
        Ok(output.join("\n").into_bytes())
    }

    pub fn checklist_templates()->Result<Vec<ChecklistTemplate>>{
        serde_json::from_str(CHECKLIST_TEMPLATES).map_err(invalid)
    }

    pub fn instantiate_checklist(&self,template_id:&str)->Result<String>{
        let template=Self::checklist_templates()?.into_iter().find(|t|t.id==template_id).ok_or_else(||Error::Invalid("templat checklist tidak dikenal".into()))?;
        let id=self.create_checklist(&template.title,Some(&template.id))?;
        for (position,title) in template.items.iter().enumerate(){self.add_checklist_item(&id,title,position as u32)?;}
        Ok(id)
    }

    pub fn create_checklist(&self,title:&str,template_id:Option<&str>)->Result<String>{
        if title.trim().is_empty(){return Err(Error::Invalid("nama checklist kosong".into()));}
        let id=make_id("checklist");
        self.store.with_conn(|connection|connection.execute("INSERT INTO lib_checklists(id,title,template_id) VALUES (?1,?2,?3)",params![id,title.trim(),template_id]))?;
        Ok(id)
    }

    pub fn add_checklist_item(&self,checklist_id:&str,title:&str,position:u32)->Result<String>{
        if title.trim().is_empty(){return Err(Error::Invalid("butir checklist kosong".into()));}
        let id=make_id("checkitem");
        self.store.with_conn(|connection|connection.execute("INSERT INTO lib_checklist_items(id,checklist_id,title,position) VALUES (?1,?2,?3,?4)",params![id,checklist_id,title.trim(),position]))?;
        Ok(id)
    }

    pub fn set_checklist_item(&self,item_id:&str,checked:bool)->Result<()>{
        self.store.with_conn(|connection|connection.execute("UPDATE lib_checklist_items SET checked=?1 WHERE id=?2",params![checked,item_id]))?;
        Ok(())
    }

    pub fn checklist_progress(&self,checklist_id:&str)->Result<ChecklistProgress>{
        self.store.with_conn(|connection|connection.query_row("SELECT coalesce(sum(checked),0),count(*) FROM lib_checklist_items WHERE checklist_id=?1",[checklist_id],|row|{let checked:i64=row.get(0)?;let total:i64=row.get(1)?;Ok(ChecklistProgress{checked:checked.max(0) as u32,total:total.max(0) as u32})}))
    }

    pub fn save_note_link(&self, source_id: &str, target_id: &str) -> Result<()> {
        if source_id == target_id { return Err(Error::Invalid("catatan tidak dapat menaut ke dirinya sendiri".into())); }
        self.store.with_conn(|connection| {
            connection.execute("INSERT OR IGNORE INTO lib_note_links(source_id,target_id) VALUES (?1,?2)", params![source_id,target_id])
        })?;
        Ok(())
    }

    pub fn note_backlinks(&self,note_id:&str)->Result<Vec<(String,String)>>{
        self.store.with_conn(|connection|{
            let mut statement=connection.prepare("SELECT n.id,n.title FROM lib_notes n JOIN lib_note_links l ON l.source_id=n.id WHERE l.target_id=?1 ORDER BY n.updated_at DESC")?;
            let rows=statement.query_map([note_id],|row|Ok((row.get(0)?,row.get(1)?)))?;
            rows.collect()
        })
    }

    pub fn note_graph(&self)->Result<(Vec<GraphNode>,Vec<GraphEdge>)>{
        let nodes=self.store.with_conn(|connection|{
            let mut statement=connection.prepare("SELECT n.id,1.0+count(l.target_id) FROM lib_notes n LEFT JOIN lib_note_links l ON l.target_id=n.id GROUP BY n.id")?;
            let rows=statement.query_map([],|row|Ok(GraphNode{id:row.get(0)?,weight:row.get::<_,f64>(1)? as f32}))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        let edges=self.store.with_conn(|connection|{
            let mut statement=connection.prepare("SELECT source_id,target_id FROM lib_note_links")?;
            let rows=statement.query_map([],|row|Ok(GraphEdge{a:row.get(0)?,b:row.get(1)?}))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        Ok((nodes,edges))
    }

    pub fn export_notes_zip(&self)->Result<Vec<u8>>{
        let notes=self.store.with_conn(|connection|{
            let mut statement=connection.prepare("SELECT id,title,body FROM lib_notes ORDER BY created_at,id")?;
            let rows=statement.query_map([],|row|Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?,row.get::<_,String>(2)?)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })?;
        let mut archive=zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (id,title,body) in notes{
            let stem=slug(&title);
            let safe_id=id.as_bytes().iter().map(|byte|format!("{byte:02x}")).collect::<String>();
            let path=format!("notes/{stem}-{safe_id}.md");
            archive.start_file(path,zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).map_err(invalid)?;
            writeln!(archive,"# {title}").map_err(invalid)?;
            archive.write_all(body.as_bytes()).map_err(invalid)?;
            archive.write_all(b"\n").map_err(invalid)?;
        }
        archive.finish().map(|cursor|cursor.into_inner()).map_err(invalid)
    }

    fn records(&self, collection: Option<&str>) -> Result<Vec<Record>> {
        self.store.with_conn(|connection| {
            let mut statement = if collection.is_some() {
                connection.prepare("SELECT i.record_json FROM lib_items i JOIN lib_item_collections ic ON ic.item_id=i.id WHERE ic.collection_id=?1 ORDER BY i.created_at DESC")?
            } else {
                connection.prepare("SELECT record_json FROM lib_items ORDER BY created_at DESC")?
            };
            let rows = if let Some(collection) = collection {
                statement.query_map([collection], |row| row.get::<_, String>(0))?
            } else {
                statement.query_map([], |row| row.get::<_, String>(0))?
            };
            rows.map(|row| {
                let raw = row?;
                serde_json::from_str(&raw).map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
            }).collect::<rusqlite::Result<Vec<Record>>>()
        })
    }
    pub fn citing_items(&self,retracted_doi:&str,metadata:&[WorkMeta])->Result<Vec<Dependent>>{
        let target=retracted_doi.trim().to_lowercase();
        let mut affected=Vec::new();
        for work in metadata.iter().filter(|work|work.referenced_dois.iter().any(|doi|doi.trim().eq_ignore_ascii_case(&target))){
            let item:Option<(String,String)>=self.store.with_conn(|connection|connection.query_row(
                "SELECT id,json_extract(record_json,'$.title') FROM lib_items WHERE lower(json_extract(record_json,'$.doi'))=lower(?1) LIMIT 1",
                params![work.doi],|row|Ok((row.get(0)?,row.get(1)?)),
            ).optional())?;
            if let Some((id,title))=item{
                affected.push(Dependent{kind:"citing_item".into(),id,label:title});
                affected.extend(self.dependents_of(&work.doi)?);
            }
        }
        affected.sort_by(|a,b|a.kind.cmp(&b.kind).then(a.id.cmp(&b.id)));
        affected.dedup_by(|a,b|a.kind==b.kind&&a.id==b.id);
        Ok(affected)
    }
}

impl LibraryApi for LibraryService {
    fn save_record(&self, rec: &Record, collection: Option<String>) -> Result<String> {
        if rec.title.trim().is_empty() { return Err(Error::Invalid("judul rekaman kosong".into())); }
        let id = if rec.id_internal.trim().is_empty() { make_id("item") } else { rec.id_internal.clone() };
        let mut stored_record = rec.clone();
        stored_record.id_internal = id.clone();
        let record_json = serde_json::to_string(&stored_record).map_err(invalid)?;
        let csl = CitationEngine::from_record(&stored_record);
        let csl_json = serde_json::to_string(&csl).map_err(invalid)?;
        let now = unix_now();
        self.store.with_conn(|connection| {
            connection.execute(
                "INSERT INTO lib_items(id,record_json,csl_json,created_at,updated_at) VALUES (?1,?2,?3,?4,?4)
                 ON CONFLICT(id) DO UPDATE SET record_json=excluded.record_json,csl_json=excluded.csl_json,updated_at=excluded.updated_at",
                params![id,record_json,csl_json,now],
            )?;
            connection.execute("DELETE FROM lib_fts WHERE item_id=?1", [&id])?;
            connection.execute(
                "INSERT INTO lib_fts(item_id,title,authors,abstract,notes,highlights) VALUES (?1,?2,?3,?4,'','')",
                params![id,rec.title,rec.authors.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join("; "),rec.r#abstract.as_deref().unwrap_or("")],
            )?;
            if let Some(name) = collection.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                connection.execute("INSERT INTO lib_collections(id,name,created_at) VALUES (?1,?2,?3) ON CONFLICT(name) DO NOTHING", params![make_id("collection"),name,now])?;
                connection.execute("INSERT OR IGNORE INTO lib_item_collections(item_id,collection_id) SELECT ?1,id FROM lib_collections WHERE name=?2", params![id,name])?;
            }
            Ok(())
        })?;
        Ok(id)
    }

    fn all_dois(&self) -> Result<Vec<String>> {
        self.store.with_conn(|connection| {
            let mut statement = connection.prepare("SELECT DISTINCT json_extract(record_json,'$.doi') FROM lib_items WHERE json_extract(record_json,'$.doi') IS NOT NULL ORDER BY 1")?;
            let rows = statement.query_map([], |row| row.get(0))?;
            rows.collect()
        })
    }

    fn dependents_of(&self, doi: &str) -> Result<Vec<Dependent>> {
        self.store.with_conn(|connection| {
            let item_id: Option<String> = connection.query_row("SELECT id FROM lib_items WHERE lower(json_extract(record_json,'$.doi'))=lower(?1)", [doi], |row| row.get(0)).optional()?;
            let Some(item_id) = item_id else { return Ok(Vec::new()); };
            let mut out = Vec::new();
            for (table, kind, sql) in [
                ("lib_notes", "note", "SELECT id,title FROM lib_notes WHERE item_id=?1"),
                ("lib_highlights", "highlight", "SELECT id,quote FROM lib_highlights WHERE item_id=?1"),
            ] {
                let _ = table;
                let mut statement = connection.prepare(sql)?;
                let rows = statement.query_map([&item_id], |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))?;
                for row in rows { let (id,label)=row?; out.push(Dependent { kind: kind.into(), id, label }); }
            }
            let mut statement=connection.prepare("SELECT id,title FROM lib_thesis_chapters WHERE id IN (SELECT chapter_id FROM lib_item_chapter_links WHERE item_id=?1)")?;
            let rows=statement.query_map([&item_id], |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))?;
            for row in rows { let (id,label)=row?; out.push(Dependent { kind:"chapter".into(),id,label }); }
            let mut statement=connection.prepare("SELECT project_id, body FROM lib_matrix_cells WHERE item_id=?1")?;
            let rows=statement.query_map([&item_id], |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)))?;
            for row in rows { let (id,label)=row?; out.push(Dependent { kind:"matrix_cell".into(),id,label }); }
            Ok(out)
        })
    }

    fn library_snapshot(&self, collection: Option<&str>) -> Result<Vec<CslItem>> {
        self.store.with_conn(|connection| {
            let mut statement=if collection.is_some(){connection.prepare("SELECT i.csl_json FROM lib_items i JOIN lib_item_collections c ON c.item_id=i.id WHERE c.collection_id=?1 ORDER BY i.created_at")?}else{connection.prepare("SELECT csl_json FROM lib_items ORDER BY created_at")?};
            let rows=if let Some(id)=collection { statement.query_map([id],|r|r.get::<_,String>(0))? } else { statement.query_map([],|r|r.get::<_,String>(0))? };
            rows.map(|r| { let raw=r?; serde_json::from_str(&raw).map(CslItem).map_err(|e|rusqlite::Error::FromSqlConversionFailure(0,rusqlite::types::Type::Text,Box::new(e))) }).collect::<rusqlite::Result<Vec<_>>>()
        })
    }

    fn all_links(&self) -> Result<Vec<LinkRef>> {
        self.store.with_conn(|connection| {
            let mut statement=connection.prepare("SELECT lib_items.id, json_each.value FROM lib_items, json_each(lib_items.record_json,'$.urls') WHERE json_each.value IS NOT NULL")?;
            let rows=statement.query_map([],|row|Ok(LinkRef{item_id:row.get(0)?,url:row.get(1)?}))?;
            rows.collect()
        })
    }

    fn attach_archive_url(&self, url: &str, archive_url: &str) -> Result<()> {
        self.store.with_conn(|connection| {
            connection.execute("UPDATE lib_items SET archive_url=?1,updated_at=?2 WHERE id IN (SELECT lib_items.id FROM lib_items, json_each(lib_items.record_json,'$.urls') WHERE json_each.value=?3)",params![archive_url,unix_now(),url])
        })?;
        Ok(())
    }
}

impl DataPorter for LibraryService {
    fn domain(&self) -> &'static str { "library" }

    fn export(&self, _scope: &ExportScope) -> Result<PortBundle> {
        let snapshot=LibrarySnapshot { records:self.records(None)? };
        Ok(PortBundle { schema_version:1, domain:self.domain().into(), items:serde_json::to_value(snapshot).map_err(invalid)?, files:Vec::new() })
    }

    fn import(&self, bundle: PortBundle, mode: MergeMode) -> Result<ImportReport> {
        if bundle.domain != self.domain() || bundle.schema_version != 1 { return Err(Error::Invalid("paket bukan ekspor perpustakaan versi 1".into())); }
        let snapshot:LibrarySnapshot=serde_json::from_value(bundle.items).map_err(invalid)?;
        let mut report=ImportReport::default();
        for record in snapshot.records {
            let exists=self.store.with_conn(|connection|connection.query_row("SELECT EXISTS(SELECT 1 FROM lib_items WHERE id=?1)",[&record.id_internal],|row|row.get::<_,bool>(0)))?;
            if exists && mode==MergeMode::SkipExisting { report.skipped+=1; continue; }
            match self.save_record(&record,None) { Ok(_)=>report.imported+=1,Err(error)=>report.errors.push(error.to_string()) }
        }
        Ok(report)
    }

    fn wipe(&self) -> Result<()> {
        self.store.with_conn(|connection|connection.execute_batch("DELETE FROM lib_note_links; DELETE FROM lib_notes; DELETE FROM lib_items; DELETE FROM lib_collections; DELETE FROM lib_tags; DELETE FROM lib_flashcards; DELETE FROM lib_matrix_projects; DELETE FROM lib_thesis_projects; DELETE FROM lib_checklists; DELETE FROM lib_zotero_state; DELETE FROM lib_translation_cache; DELETE FROM lib_fts; DELETE FROM lib_notes_fts;"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cendekia_store::{Migration,Store};
    use cendekia_types::{AuthorMeta,Kind,WorkMeta};
    use std::io::Read;

    fn service() -> LibraryService {
        let migrations: &[Migration]=&[];
        LibraryService::new(Arc::new(Store::open_in_memory(migrations).unwrap())).unwrap()
    }

    fn record() -> Record {
        Record { id_internal:"r1".into(),kind:Kind::Article,title:"Offline library example".into(),authors:vec![AuthorMeta{name:"Ayu Sari".into(),..Default::default()}],year:Some(2025),doi:Some("10.1234/example".into()),..Default::default() }
    }

    #[test]
    fn saves_searches_and_exports_offline_record() {
        let service=service();
        let id=service.save_record(&record(),Some("Methods")).unwrap();
        assert_eq!(id,"r1");
        assert_eq!(service.all_dois().unwrap(),vec!["10.1234/example"]);
        assert_eq!(service.search("Offline",10).unwrap(),vec!["r1"]);
        assert_eq!(service.library_snapshot(None).unwrap().len(),1);
        let bundle=service.export(&ExportScope::default()).unwrap();
        let other=service();
        assert_eq!(other.import(bundle,MergeMode::SkipExisting).unwrap().imported,1);
    }

    #[test]
    fn diversity_audit_reports_known_values_with_provenance() {
        let work=WorkMeta{doi:"10.1234/a".into(),year:Some(2025),countries:vec!["Indonesia".into()],lang:Some("id".into()),is_oa:Some(true),authors:vec![AuthorMeta{country:Some("ID".into()),..Default::default()}],..Default::default()};
        let audit=diversity_audit(&[work],"IntegrityApi fixture",1_765_000_000).unwrap();
        assert_eq!(audit.open_access_share,Some(1.0));assert_eq!(audit.indonesia_author_share,Some(1.0));
        assert!(audit.summary_markdown().contains("IntegrityApi fixture"));assert!(audit.export_csv().contains("fetched_at"));
    }

    #[test]
    fn impact_scan_finds_library_items_that_cite_a_retracted_work() {
        let service=service();
        let mut retracted=record();retracted.id_internal="retracted".into();retracted.doi=Some("10.1234/retracted".into());
        let mut citing=record();citing.id_internal="citing".into();citing.doi=Some("10.1234/citing".into());
        service.save_record(&retracted,None).unwrap();service.save_record(&citing,None).unwrap();
        let metadata=WorkMeta{doi:"10.1234/citing".into(),referenced_dois:vec!["10.1234/retracted".into()],..Default::default()};
        let impact=service.citing_items("10.1234/retracted",&[metadata]).unwrap();
        assert_eq!(impact.len(),1);assert_eq!(impact[0].kind,"citing_item");assert_eq!(impact[0].id,"citing");
    }

    #[test]
    fn local_project_matrix_checklist_and_flashcard_records_work() {
        let service=service();
        let project=service.new_thesis_project("Tesis lokal").unwrap();
        let chapter=service.add_thesis_chapter(&project,"Metode",5000,None).unwrap();
        service.update_chapter_words(&chapter,1200).unwrap();
        service.add_thesis_meeting(&project,1_765_000_000,"Dosen","Bahas metode","Revisi instrumen").unwrap();
        let progress=service.thesis_progress(&project).unwrap();assert_eq!(progress.current_words,1200);assert_eq!(progress.target_words,5000);
        assert_eq!(service.thesis_meetings(&project).unwrap().len(),1);
        let item=service.save_record(&record(),None).unwrap();
        service.link_item_to_chapter(&item,&chapter).unwrap();
        assert_eq!(service.dependents_of("10.1234/example").unwrap()[0].kind,"chapter");
        let matrix=service.create_matrix_project("Tinjauan").unwrap();
        assert_eq!(service.matrix_columns(&matrix).unwrap().len(),8);
        service.set_matrix_cell(&matrix,&item,&service.matrix_columns(&matrix).unwrap()[0].0,"Tujuan penelitian").unwrap();
        let matrix_csv=String::from_utf8(service.export_matrix_csv(&matrix).unwrap()).unwrap();
        assert!(matrix_csv.contains("Tujuan penelitian"));
        let checklist=service.instantiate_checklist("thesis-quantitative").unwrap();
        let checklist_count:i64=service.store.with_conn(|connection|connection.query_row("SELECT count(*) FROM lib_checklist_items WHERE checklist_id=?1",[&checklist],|row|row.get(0))).unwrap();
        assert!(checklist_count>=5);
        let before=service.checklist_progress(&checklist).unwrap();assert_eq!(before.checked,0);
        let first_checkitem:String=service.store.with_conn(|connection|connection.query_row("SELECT id FROM lib_checklist_items WHERE checklist_id=?1 ORDER BY position LIMIT 1",[&checklist],|row|row.get(0))).unwrap();
        service.set_checklist_item(&first_checkitem,true).unwrap();assert_eq!(service.checklist_progress(&checklist).unwrap().checked,1);
        let card=service.add_flashcard(Some(&item),"Apa tujuan?","Mencatat jawaban.").unwrap();
        assert_eq!(service.review_flashcard(&card,5).unwrap().interval_days,1);
        assert!(String::from_utf8(service.export_flashcards_anki().unwrap()).unwrap().contains("Mencatat jawaban."));
        service.add_note(None,"Graph note","A Markdown note.").unwrap();
        let (nodes,edges)=service.note_graph().unwrap();assert_eq!(nodes.len(),1);assert!(edges.is_empty());
        let mut zip=zip::ZipArchive::new(Cursor::new(service.export_notes_zip().unwrap())).unwrap();
        let mut markdown=String::new();zip.by_index(0).unwrap().read_to_string(&mut markdown).unwrap();
        assert!(markdown.contains("A Markdown note."));
    }

    #[test]
    fn zotero_sync_planner_uses_optimistic_version_and_never_silently_deletes(){
        let baseline=ZoteroSyncState{item_id:"r1".into(),local_revision:3,remote_version:Some(12),synced_at:1};
        assert_eq!(plan_zotero_sync(3,Some(&baseline),Some(12)),ZoteroSyncAction::UpToDate);
        assert_eq!(plan_zotero_sync(4,Some(&baseline),Some(12)),ZoteroSyncAction::PushLocal{if_unmodified_since_version:12});
        assert_eq!(plan_zotero_sync(3,Some(&baseline),Some(13)),ZoteroSyncAction::PullRemote{remote_version:13});
        assert_eq!(plan_zotero_sync(4,Some(&baseline),Some(13)),ZoteroSyncAction::KeepBothConflict{remote_version:13});
        assert_eq!(plan_zotero_sync(3,Some(&baseline),None),ZoteroSyncAction::RemoteDeletionNeedsReview{last_remote_version:12});
        assert_eq!(plan_zotero_sync(4,Some(&baseline),None),ZoteroSyncAction::LocalEditAfterRemoteDeletion{last_remote_version:12});
        assert_eq!(plan_zotero_sync(1,None,None),ZoteroSyncAction::CreateRemote);
        assert_eq!(plan_zotero_sync(0,None,Some(5)),ZoteroSyncAction::PullRemote{remote_version:5});
    }

    #[test]
    fn zotero_sync_state_roundtrips_local_revision_and_remote_version(){
        let service=service();
        assert!(service.zotero_sync_state("item-1").unwrap().is_none());
        service.save_zotero_sync_state(" item-1 ",7,Some(42)).unwrap();
        let state=service.zotero_sync_state("item-1").unwrap().unwrap();
        assert_eq!(state.item_id,"item-1");assert_eq!(state.local_revision,7);assert_eq!(state.remote_version,Some(42));assert!(state.synced_at>0);
        service.save_zotero_sync_state("item-1",8,None).unwrap();
        let updated=service.zotero_sync_state("item-1").unwrap().unwrap();assert_eq!(updated.local_revision,8);assert_eq!(updated.remote_version,None);
        assert!(service.save_zotero_sync_state("",1,None).is_err());
    }

    #[test]
    fn sm2_resets_failed_cards_and_increases_successful_intervals() {
        let first=sm2_schedule(ReviewSchedule{interval_days:0,ease:2.5,repetitions:0},5).unwrap();
        assert_eq!(first.interval_days,1);
        let second=sm2_schedule(ReviewSchedule{interval_days:1,ease:first.ease,repetitions:1},4).unwrap();
        assert_eq!(second.interval_days,6);
        let failed=sm2_schedule(second,2).unwrap();
        assert_eq!(failed.repetitions,0);
        assert_eq!(failed.interval_days,1);
    }

    #[test]
    fn wiki_links_create_backlinks_when_target_exists() {
        let service=service();
        let target=service.add_note(None,"Study design","Independent variables").unwrap();
        let source=service.add_note(None,"Research question","See [[Study design]] for context.").unwrap();
        assert_eq!(service.note_backlinks(&target).unwrap(),vec![(source,"Research question".into())]);
    }

    #[test]
    fn notes_and_highlights_are_dependents() {
        let service=service();
        let item=service.save_record(&record(),None).unwrap();
        service.add_note(Some(&item),"Method","A local note").unwrap();
        service.add_highlight(&item,Some(4),"A quotation","context").unwrap();
        let dependents=service.dependents_of("10.1234/example").unwrap();
        assert_eq!(dependents.len(),2);
    }
}
