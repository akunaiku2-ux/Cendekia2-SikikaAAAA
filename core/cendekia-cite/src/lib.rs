use cendekia_types::{CitationApi, CslItem, Error, ExportFormat, Record, Result, StyleInfo};
use serde_json::{json, Value};
use std::io::{Cursor, Read};
use zip::ZipArchive;

const BASIC_STYLES: &[(&str, &str)] = &[("apa", "APA (author-date)"), ("ieee", "IEEE numeric")];
const MAX_DOCX_ARCHIVE_BYTES: usize = 50 * 1024 * 1024;
const MAX_DOCX_XML_BYTES: u64 = 20 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BibliographyAudit {
    pub citations_found: usize,
    pub references_found: usize,
    pub unmatched_numeric_citations: Vec<u32>,
    pub uncited_numeric_references: Vec<u32>,
    pub author_year_citations_found: usize,
    pub unmatched_author_year_citations: Vec<String>,
    pub uncited_author_year_reference_indexes: Vec<usize>,
    pub duplicate_reference_indexes: Vec<(usize, usize)>,
    pub references_without_doi: usize,
    pub median_reference_age_years: Option<u32>,
    pub published_last_5_years: usize,
    pub published_last_10_years: usize,
}

pub struct CitationEngine;

impl CitationEngine {
    pub fn parse_identifier(input: &str) -> Option<(&'static str, String)> {
        let trimmed=input.trim();
        if trimmed.is_empty(){return None;}
        let lower=trimmed.to_ascii_lowercase();
        let value=if let Some(v)=lower.strip_prefix("https://doi.org/").or_else(||lower.strip_prefix("http://doi.org/")){v}
            else if let Some(v)=lower.strip_prefix("doi:"){v.trim()}
            else if let Some(v)=lower.strip_prefix("https://arxiv.org/abs/"){return Some(("arxiv",v.to_string()))}
            else {trimmed};
        let value=value.trim().trim_end_matches(|c:char|matches!(c,'.'|','|';'));
        if value.to_ascii_lowercase().starts_with("10.") && value.contains('/') {Some(("doi",value.to_ascii_lowercase()))}
        else if valid_isbn(value) { Some(("isbn",value.chars().filter(|c|c.is_ascii_digit()||*c=='X'||*c=='x').collect())) }
        else { None }
    }

    pub fn from_record(record:&Record)->CslItem {
        let author=record.authors.iter().map(|a| {
            let words=a.name.split_whitespace().collect::<Vec<_>>();
            if words.len()>1 {json!({"family":words.last().unwrap_or(&""),"given":words[..words.len()-1].join(" ")})} else {json!({"literal":a.name})}
        }).collect::<Vec<_>>();
        let mut item=json!({"id":if record.id_internal.is_empty(){record.doi.clone().unwrap_or_else(||record.title.clone())}else{record.id_internal.clone()},"type":csl_type(record),"title":record.title,"author":author});
        if let Some(year)=record.year{item["issued"]=json!({"date-parts":[[year]]});}
        if let Some(doi)=&record.doi{item["DOI"]=json!(doi);}
        if let Some(venue)=&record.venue{item["container-title"]=json!(venue);}
        if let Some(url)=record.urls.first(){item["URL"]=json!(url);}
        CslItem(item)
    }

    pub fn bibliography(items:&[CslItem], style:&str)->Result<String>{
        let style=style.to_ascii_lowercase();
        if !BASIC_STYLES.iter().any(|(id,_)|*id==style){return Err(Error::Invalid(format!("gaya sitasi tidak didukung: {style}")));}
        let mut lines=items.iter().map(|item|format_one(&item.0,&style)).collect::<Vec<_>>();
        if style=="apa" {lines.sort_by_key(|line|line.to_lowercase());}
        Ok(lines.join("\n"))
    }

    pub fn export(items:&[CslItem],format:ExportFormat)->Result<Vec<u8>>{
        let text=match format {
            ExportFormat::CslJson=>serde_json::to_string_pretty(&items.iter().map(|i|i.0.clone()).collect::<Vec<_>>()).map_err(|e|Error::Invalid(e.to_string()))?,
            ExportFormat::BibTeX=>items.iter().map(|item|to_bibtex(&item.0)).collect::<Vec<_>>().join("\n\n"),
            ExportFormat::Ris=>items.iter().map(|item|to_ris(&item.0)).collect::<Vec<_>>().join("\n"),
            ExportFormat::Csv=>to_csv(items),
        };
        Ok(text.into_bytes())
    }

    pub fn import_csl_json(bytes:&[u8])->Result<Vec<CslItem>>{
        let value:Value=serde_json::from_slice(bytes).map_err(|e|Error::Invalid(e.to_string()))?;
        let array=value.as_array().cloned().unwrap_or_else(||vec![value]);
        array.into_iter().map(|value|{
            if !value.is_object(){return Err(Error::Invalid("entri CSL-JSON harus objek".into()));}
            Ok(CslItem(value))
        }).collect()
    }

    pub fn import_ris(text:&str)->Result<Vec<CslItem>>{
        let mut items=Vec::new();let mut current:Option<Value>=None;
        for line in text.lines(){
            let Some((tag,value))=line.split_once("  - ") else{continue};
            let value=value.trim();
            if tag=="TY"{if let Some(item)=current.take(){items.push(CslItem(item));}current=Some(json!({"type":ris_type(value),"author":[]}));continue;}
            if tag=="ER"{if let Some(item)=current.take(){items.push(CslItem(item));}continue;}
            let Some(item)=current.as_mut() else{continue};
            match tag{
                "ID"=>item["id"]=json!(value),
                "TI"|"T1"=>item["title"]=json!(value),
                "AU"=>{if let Some(authors)=item["author"].as_array_mut(){authors.push(json!({"literal":value}));}},
                "PY"|"Y1"=>if let Some(year)=value.get(..4).and_then(|s|s.parse::<i32>().ok()){item["issued"]=json!({"date-parts":[[year]]});},
                "DO"=>item["DOI"]=json!(value),
                "JO"|"JA"|"T2"=>item["container-title"]=json!(value),
                "UR"=>item["URL"]=json!(value),
                _=>{}
            }
        }
        if let Some(item)=current{items.push(CslItem(item));}
        Ok(items)
    }

    pub fn import_csv(text:&str)->Result<Vec<CslItem>>{
        let rows=parse_csv(text)?;
        let Some(header)=rows.first() else{return Ok(Vec::new())};
        let index=header.iter().enumerate().map(|(i,name)|(name.trim().to_lowercase(),i)).collect::<std::collections::HashMap<_,_>>();
        let value_at=|row:&[String],name:&str|->String{index.get(name).and_then(|i|row.get(*i)).cloned().unwrap_or_default()};
        rows.iter().skip(1).filter(|row|row.iter().any(|cell|!cell.trim().is_empty())).map(|row|{
            let mut item=json!({"id":value_at(row,"id"),"title":value_at(row,"title"),"author":[]});
            let authors=value_at(row,"authors").split(';').map(str::trim).filter(|s|!s.is_empty()).map(|name|json!({"literal":name})).collect::<Vec<_>>();
            item["author"]=json!(authors);
            if let Ok(year)=value_at(row,"year").parse::<i32>(){item["issued"]=json!({"date-parts":[[year]]});}
            for (field,key) in [("doi","DOI"),("url","URL")]{let value=value_at(row,field);if !value.is_empty(){item[key]=json!(value);}}
            Ok(CslItem(item))
        }).collect()
    }

    pub fn import_bibtex(text:&str)->Result<Vec<CslItem>>{
        let mut result=Vec::new();
        for entry in text.split('@').skip(1){
            let (header,body)=entry.split_once('{').ok_or_else(||Error::Invalid("entri BibTeX tidak valid".into()))?;
            let (key,fields)=body.split_once(',').ok_or_else(||Error::Invalid("kunci BibTeX hilang".into()))?;
            let mut value=json!({"id":key.trim(),"type":bibtex_type(header.trim())});
            for (name,field) in parse_fields(fields){
                let key=match name.as_str(){"title"=>"title","author"=>"author","year"=>"issued","journal"=>"container-title","doi"=>"DOI","url"=>"URL",_=>continue};
                if key=="author" {value[key]=json!(field.split(" and ").map(|a|json!({"literal":a.trim()})).collect::<Vec<_>>());}
                else if key=="issued" {if let Ok(year)=field.parse::<i32>(){value[key]=json!({"date-parts":[[year]]});}}
                else {value[key]=json!(field);}
            }
            result.push(CslItem(value));
        }
        Ok(result)
    }
}

pub fn audit_docx(bytes:&[u8],current_year:u32)->Result<BibliographyAudit>{
    if bytes.len()>MAX_DOCX_ARCHIVE_BYTES{return Err(Error::Invalid("DOCX melebihi batas 50 MiB".into()));}
    let cursor=Cursor::new(bytes);
    let mut archive=ZipArchive::new(cursor).map_err(|e|Error::Invalid(format!("DOCX tidak valid: {e}")))?;
    let mut document=archive.by_name("word/document.xml").map_err(|_|Error::Invalid("DOCX tidak memuat word/document.xml".into()))?;
    if document.size()>MAX_DOCX_XML_BYTES{return Err(Error::Invalid("dokumen DOCX terlalu besar untuk dianalisis".into()));}
    let mut xml=String::new();
    document.read_to_string(&mut xml).map_err(|e|Error::Invalid(format!("XML DOCX tidak dapat dibaca: {e}")))?;
    let paragraphs=docx_paragraphs(&xml);
    let heading=paragraphs.iter().position(|p|is_bibliography_heading(p)).ok_or_else(||Error::Invalid("bagian daftar pustaka tidak ditemukan".into()))?;
    let body=paragraphs[..heading].join(" ");
    let references=paragraphs[heading+1..].iter().filter(|p|!p.trim().is_empty()).collect::<Vec<_>>();
    let citations=numeric_citations(&body);
    let reference_numbers=(1..=references.len() as u32).collect::<std::collections::BTreeSet<_>>();
    let unmatched_numeric_citations=citations.iter().filter(|n|!reference_numbers.contains(n)).copied().collect::<Vec<_>>();
    let uncited_numeric_references=if citations.is_empty(){Vec::new()}else{reference_numbers.difference(&citations).copied().collect()};
    let author_year_citations=author_year_keys(&body);
    let author_year_set=author_year_citations.iter().cloned().collect::<std::collections::BTreeSet<_>>();
    let author_year_references=references.iter().map(|reference|reference_author_year_key(reference)).collect::<Vec<_>>();
    let reference_author_year_set=author_year_references.iter().filter_map(|key|key.clone()).collect::<std::collections::BTreeSet<_>>();
    let unmatched_author_year_citations=author_year_set.difference(&reference_author_year_set).cloned().collect::<Vec<_>>();
    let uncited_author_year_reference_indexes=if author_year_citations.is_empty(){Vec::new()}else{author_year_references.iter().enumerate().filter_map(|(index,key)|key.as_ref().filter(|key|!author_year_set.contains(*key)).map(|_|index+1)).collect::<Vec<_>>()};
    let mut duplicates=Vec::new();
    let mut normalized=std::collections::HashMap::<String,usize>::new();
    let mut years=Vec::new();
    let mut references_without_doi=0;
    let mut recent5=0;let mut recent10=0;
    for (index,reference) in references.iter().enumerate(){
        let doi=extract_doi(reference);
        if doi.is_none(){references_without_doi+=1;}
        let key=doi.unwrap_or_else(||normalize_reference(reference));
        if let Some(previous)=normalized.insert(key,index+1){duplicates.push((previous,index+1));}
        if let Some(year)=extract_year(reference){
            if year<=current_year{let age=current_year-year;years.push(age);if age<=5{recent5+=1;}if age<=10{recent10+=1;}}
        }
    }
    years.sort_unstable();
    let median_reference_age_years=if years.is_empty(){None}else{Some(years[years.len()/2])};
    Ok(BibliographyAudit{citations_found:citations.len(),references_found:references.len(),unmatched_numeric_citations,uncited_numeric_references,author_year_citations_found:author_year_citations.len(),unmatched_author_year_citations,uncited_author_year_reference_indexes,duplicate_reference_indexes:duplicates,references_without_doi,median_reference_age_years,published_last_5_years:recent5,published_last_10_years:recent10})
}

pub fn audit_markdown(report:&BibliographyAudit)->String{
    format!(
        "# Pemeriksaan daftar pustaka\n\nBatas: hasil otomatis bersifat indikatif; periksa manual.\n\n- Kutipan numerik terdeteksi: {}\n- Entri referensi: {}\n- Kutipan numerik tanpa entri: {}\n- Entri tanpa kutipan numerik: {}\n- Sitasi author-year terdeteksi: {}\n- Sitasi author-year tanpa kandidat referensi: {}\n- Entri author-year tanpa sitasi: {}\n- Duplikat potensial: {}\n- Entri tanpa DOI: {}\n- Umur median referensi (tahun): {}\n- Terbit 5 tahun terakhir: {}\n- Terbit 10 tahun terakhir: {}\n",
        report.citations_found,report.references_found,report.unmatched_numeric_citations.len(),
        report.uncited_numeric_references.len(),report.author_year_citations_found,
        report.unmatched_author_year_citations.len(),report.uncited_author_year_reference_indexes.len(),
        report.duplicate_reference_indexes.len(),report.references_without_doi,
        report.median_reference_age_years.map(|v|v.to_string()).unwrap_or_else(||"tidak tersedia".into()),
        report.published_last_5_years,report.published_last_10_years,
    )
}

fn docx_paragraphs(xml:&str)->Vec<String>{
    let mut paragraphs=Vec::new();let mut cursor=0;
    while let Some(offset)=xml[cursor..].find("<w:p"){
        let start=cursor+offset;let boundary=start+4;
        if xml.as_bytes().get(boundary).is_some_and(|b|!b.is_ascii_whitespace()&&*b!=b'>'){cursor=boundary;continue;}
        let Some(open_rel)=xml[boundary..].find('>') else{break};
        let content_start=boundary+open_rel+1;
        let Some(close_rel)=xml[content_start..].find("</w:p>") else{break};
        let content=&xml[content_start..content_start+close_rel];
        let mut rest=content;let mut text=String::new();
        while let Some(tag_rel)=rest.find("<w:t"){
            let after=tag_rel+4;
            if rest.as_bytes().get(after).is_some_and(|b|!b.is_ascii_whitespace()&&*b!=b'>'){rest=&rest[after..];continue;}
            let Some(end_tag_rel)=rest[after..].find('>') else{break};
            let value_start=after+end_tag_rel+1;
            let Some(value_end)=rest[value_start..].find("</w:t>") else{break};
            text.push_str(&decode_xml(&rest[value_start..value_start+value_end]));
            text.push(' ');
            rest=&rest[value_start+value_end+6..];
        }
        let text=text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !text.is_empty(){paragraphs.push(text);}
        cursor=content_start+close_rel+6;
    }
    paragraphs
}

fn decode_xml(text:&str)->String{
    let mut out=String::new();let mut rest=text;
    while let Some(start)=rest.find('&'){
        out.push_str(&rest[..start]);let Some(end)=rest[start..].find(';')else{out.push_str(&rest[start..]);return out;};
        let entity=&rest[start+1..start+end];
        let decoded=match entity {
            "amp"=>Some('&'),"lt"=>Some('<'),"gt"=>Some('>'),"quot"=>Some('"'),"apos"=>Some('\''),
            _=>entity.strip_prefix("#x").and_then(|n|u32::from_str_radix(n,16).ok()).or_else(||entity.strip_prefix('#').and_then(|n|n.parse().ok())).and_then(char::from_u32)
        };
        if let Some(ch)=decoded{out.push(ch);}else{out.push_str(&rest[start..=start+end]);}
        rest=&rest[start+end+1..];
    }
    out.push_str(rest);out
}
fn is_bibliography_heading(text:&str)->bool{matches!(text.trim().trim_end_matches(':' ).to_lowercase().as_str(),"daftar pustaka"|"referensi"|"references"|"bibliography")}
fn numeric_citations(text:&str)->std::collections::BTreeSet<u32>{
    let mut result=std::collections::BTreeSet::new();let bytes=text.as_bytes();let mut i=0;
    while i<bytes.len(){if bytes[i]!=b'['{i+=1;continue;}let start=i+1;let Some(rel)=bytes[start..].iter().take(40).position(|b|*b==b']')else{i+=1;continue;};let end=start+rel;let inside=std::str::from_utf8(&bytes[start..end]).unwrap_or("");
        for part in inside.split(|c|c==','||c==';'){let piece=part.trim();if let Some((a,b))=piece.split_once('-').or_else(||piece.split_once('–')){if let(Ok(a),Ok(b))=(a.trim().parse::<u32>(),b.trim().parse::<u32>()){if b>=a&&b-a<=50{result.extend(a..=b);}}}else if let Ok(n)=piece.parse::<u32>(){result.insert(n);}}
        i=end+1;
    }result
}
fn normalize_reference(text:&str)->String{text.to_lowercase().chars().filter(|c|c.is_alphanumeric()).collect()}
fn extract_doi(text:&str)->Option<String>{let lower=text.to_lowercase();let start=lower.find("10.")?;let tail=&lower[start..];let end=tail.find(|c:char|c.is_whitespace()||matches!(c,','|';'|')'|']')).unwrap_or(tail.len());let doi=tail[..end].trim_end_matches('.');doi.contains('/').then(||doi.to_string())}
fn year_occurrences(text:&str)->Vec<(usize,u32)>{
    text.as_bytes().windows(4).enumerate().filter_map(|(index,window)|{
        if window.iter().all(|byte|byte.is_ascii_digit()){
            let year=std::str::from_utf8(window).ok()?.parse::<u32>().ok()?;
            (1800..=2099).contains(&year).then_some((index,year))
        }else{None}
    }).collect()
}
fn extract_year(text:&str)->Option<u32>{year_occurrences(text).first().map(|(_,year)|*year)}
fn normalize_author(text:&str)->String{text.to_lowercase().chars().filter(|c|c.is_alphanumeric()).collect()}
fn author_year_keys(text:&str)->Vec<String>{
    let mut keys=Vec::new();
    for(position,year)in year_occurrences(text){
        let prefix=&text[..position];let Some(open)=prefix.rfind('(')else{continue;};
        if position-open>80{continue;}
        let inside=prefix[open+1..].trim();
        let narrative=inside.is_empty();
        let mut names=if narrative{prefix[..open].trim().to_string()}else{inside.rsplit(';').next().unwrap_or(inside).trim().to_string()};
        let lower=names.to_ascii_lowercase();
        if let Some(et_al)=lower.find(" et al"){names.truncate(et_al);}
        let names=names.trim().trim_end_matches(',').trim();
        let candidates=if narrative{vec![names.split_whitespace().last().unwrap_or("")]}else{names.split('&').flat_map(|part|part.split(" and ")).collect::<Vec<_>>()};
        for candidate in candidates{
            let family=candidate.split(',').next().unwrap_or(candidate).trim();let family=normalize_author(family);
            if family.chars().count()>=2&&family.chars().all(|c|c.is_alphabetic()){keys.push(format!("{family}:{year}"));}
        }
    }
    keys
}
fn reference_author_year_key(text:&str)->Option<String>{
    let (position,year)=*year_occurrences(text).first()?;
    let prefix=text[..position].trim().trim_end_matches('(').trim();
    let author=prefix.split_once(']').map(|(_,rest)|rest).unwrap_or(prefix).split(',').next()?.trim();
    let normalized=normalize_author(author);
    (!normalized.is_empty()).then(||format!("{normalized}:{year}"))
}

impl CitationApi for CitationEngine {
    fn styles(&self)->Vec<StyleInfo>{BASIC_STYLES.iter().map(|(id,title)|StyleInfo{id:(*id).into(),title:(*title).into()}).collect()}
    fn from_record(&self,record:&Record)->CslItem{Self::from_record(record)}
    fn bibliography(&self,items:&[CslItem],style:&str)->Result<String>{Self::bibliography(items,style)}
    fn in_text(&self,item:&CslItem,style:&str)->Result<String>{
        let value=&item.0;
        let authors=value.get("author").and_then(Value::as_array).map(|a|a.iter().filter_map(author_name).collect::<Vec<_>>()).unwrap_or_default();
        let author=match authors.as_slice(){[]=>"Tanpa penulis".to_string(),[one]=>one.clone(),[first,second,..]=>format!("{first} & {second}")};
        let year=value.pointer("/issued/date-parts/0/0").map(|v|v.to_string()).unwrap_or_else(||"n.d.".into());
        match style.to_ascii_lowercase().as_str(){"apa"=>Ok(format!("({author}, {year})")),"ieee"=>Ok(format!("[{year}]")),_=>Err(Error::Invalid("gaya sitasi tidak didukung".into()))}
    }
    fn export(&self,items:&[CslItem],format:ExportFormat)->Result<Vec<u8>>{Self::export(items,format)}
}

fn valid_isbn(s:&str)->bool{
    let digits=s.chars().filter(|c|c.is_ascii_digit()||*c=='X'||*c=='x').collect::<String>();
    if digits.len()==13{return digits.bytes().enumerate().map(|(i,b)|((b-b'0') as u32)*if i%2==0{1}else{3}).sum::<u32>()%10==0;}
    if digits.len()==10{return digits.bytes().enumerate().map(|(i,b)|{let d=if b==b'X'||b==b'x'{10}else{(b-b'0') as u32};d*(10-i as u32)}).sum::<u32>()%11==0;}
    false
}
fn csl_type(r:&Record)->&'static str{match r.kind{cendekia_types::Kind::Book=>"book",cendekia_types::Kind::Dataset=>"dataset",cendekia_types::Kind::Thesis=>"thesis",cendekia_types::Kind::Gov=>"report",_=>"article-journal"}}
fn author_name(v:&Value)->Option<String>{Some(v.get("literal").and_then(Value::as_str).map(str::to_string).unwrap_or_else(||format!("{}{}",v.get("family").and_then(Value::as_str).unwrap_or(""),v.get("given").and_then(Value::as_str).map(|g|format!(", {g}")).unwrap_or_default())))}
fn field(v:&Value,key:&str)->String{v.get(key).and_then(Value::as_str).unwrap_or("").to_string()}
fn year(v:&Value)->String{v.pointer("/issued/date-parts/0/0").map(Value::to_string).unwrap_or_default()}
fn format_one(v:&Value,style:&str)->String{
    let authors=v.get("author").and_then(Value::as_array).map(|a|a.iter().filter_map(author_name).collect::<Vec<_>>()).unwrap_or_default();
    let separator=if style=="ieee"{", "}else{", "};
    let names=if authors.is_empty(){"Penulis tidak tersedia".to_string()}else{authors.join(separator)};
    let title=field(v,"title");let container=field(v,"container-title");let y=year(v);let doi=field(v,"DOI");
    if style=="ieee"{format!("{names}, \"{title},\" {container}, {y}. {}",if doi.is_empty(){String::new()}else{format!("doi: {doi}")})}
    else{format!("{names} ({y}). {title}. {}.{}",container,if doi.is_empty(){String::new()}else{format!(" https://doi.org/{doi}")})}
}
fn to_bibtex(v:&Value)->String{let key=field(v,"id");let title=field(v,"title");let authors=v.get("author").and_then(Value::as_array).map(|a|a.iter().filter_map(author_name).collect::<Vec<_>>().join(" and ")).unwrap_or_default();let doi=field(v,"DOI");format!("@article{{{key},\n  title = {{{title}}},\n  author = {{{authors}}},\n  year = {{{}}},\n  doi = {{{doi}}}\n}}",year(v))}
fn to_ris(v:&Value)->String{let mut out=String::from("TY  - JOUR\n");if !field(v,"id").is_empty(){out.push_str(&format!("ID  - {}\n",field(v,"id")));}for author in v.get("author").and_then(Value::as_array).into_iter().flatten().filter_map(author_name){out.push_str(&format!("AU  - {author}\n"));}out.push_str(&format!("TI  - {}\n",field(v,"title")));if !year(v).is_empty(){out.push_str(&format!("PY  - {}\n",year(v)));}if !field(v,"DOI").is_empty(){out.push_str(&format!("DO  - {}\n",field(v,"DOI")));}out.push_str("ER  - \n");out}
pub fn csv_cell(s:&str)->String{format!("\"{}\"",s.replace('"',"\"\""))}
fn to_csv(items:&[CslItem])->String{let mut rows=vec!["id,title,authors,year,doi,url".to_string()];for item in items{let v=&item.0;let authors=v.get("author").and_then(Value::as_array).map(|a|a.iter().filter_map(author_name).collect::<Vec<_>>().join("; ")).unwrap_or_default();rows.push([field(v,"id"),field(v,"title"),authors,year(v),field(v,"DOI"),field(v,"URL")].iter().map(|s|csv_cell(s)).collect::<Vec<_>>().join(","));}rows.join("\n")}
fn bibtex_type(s:&str)->&'static str{match s.to_ascii_lowercase().as_str(){"book"=>"book","inproceedings"=>"paper-conference","phdthesis"|"mastersthesis"=>"thesis",_=>"article-journal"}}
fn ris_type(s:&str)->&'static str{match s.to_ascii_uppercase().as_str(){"BOOK"=>"book","THES"=>"thesis","DATA"=>"dataset","RPRT"=>"report",_=>"article-journal"}}
fn parse_csv(text:&str)->Result<Vec<Vec<String>>>{
    let mut rows=Vec::new();let mut row=Vec::new();let mut cell=String::new();let mut chars=text.chars().peekable();let mut quoted=false;
    while let Some(ch)=chars.next(){match ch{
        '"' if quoted&&chars.peek()==Some(&'"')=>{cell.push('"');chars.next();},
        '"'=>quoted=!quoted,
        ',' if !quoted=>row.push(std::mem::take(&mut cell)),
        '\n' if !quoted=>{row.push(std::mem::take(&mut cell));if row.iter().any(|v|!v.is_empty()){rows.push(std::mem::take(&mut row));}},
        '\r' if !quoted=>{},
        _=>cell.push(ch),
    }}
    if quoted{return Err(Error::Invalid("kutip CSV tidak berpasangan".into()));}
    if !cell.is_empty()||!row.is_empty(){row.push(cell);rows.push(row);}
    Ok(rows)
}
fn parse_fields(text:&str)->Vec<(String,String)>{text.split(',').filter_map(|part|part.split_once('=')).map(|(k,v)|(k.trim().to_ascii_lowercase(),v.trim().trim_end_matches('}').trim().trim_matches(|c:char|matches!(c,'{'|'"')).to_string())).collect()}

#[cfg(test)]
mod tests{
    use super::*;use cendekia_types::{AuthorMeta,Kind};use std::io::Write;

    fn fixture_docx()->Vec<u8>{
        let xml=r#"<w:document xmlns:w="urn:w"><w:body><w:p><w:r><w:t>Methods cite [1]. Sari (2023) reports a related result.</w:t></w:r></w:p><w:p><w:r><w:t>References</w:t></w:r></w:p><w:p><w:r><w:t>[1] Sari, A. (2023). Study. doi:10.1234/test</w:t></w:r></w:p><w:p><w:r><w:t>[2] Sari, A. (2023). Duplicate. doi:10.1234/test</w:t></w:r></w:p></w:body></w:document>"#;
        let mut writer=zip::ZipWriter::new(Cursor::new(Vec::new()));
        writer.start_file("word/document.xml",zip::write::SimpleFileOptions::default()).unwrap();
        writer.write_all(xml.as_bytes()).unwrap();
        writer.finish().unwrap().into_inner()
    }

    #[test]fn audits_docx_numeric_citations_and_duplicate_dois(){
        let report=audit_docx(&fixture_docx(),2024).unwrap();
        assert_eq!(report.citations_found,1);
        assert_eq!(report.author_year_citations_found,1);
        assert!(report.unmatched_author_year_citations.is_empty());
        assert_eq!(report.references_found,2);
        assert_eq!(report.uncited_numeric_references,vec![2]);
        assert_eq!(report.duplicate_reference_indexes,vec![(1,2)]);
        assert_eq!(report.published_last_5_years,2);
        assert!(audit_markdown(&report).contains("indikatif"));
    }

    #[test]fn parses_supported_identifiers(){assert_eq!(CitationEngine::parse_identifier("https://doi.org/10.1234/ABC."),Some(("doi","10.1234/abc".into())));assert_eq!(CitationEngine::parse_identifier("9780306406157"),Some(("isbn","9780306406157".into())));}
    #[test]fn csl_and_export_roundtrip(){let r=Record{id_internal:"x".into(),kind:Kind::Article,title:"Local result".into(),authors:vec![AuthorMeta{name:"Ayu Sari".into(),..Default::default()}],year:Some(2024),doi:Some("10.1234/x".into()),..Default::default()};let item=CitationEngine::from_record(&r);assert!(CitationEngine::bibliography(&[item.clone()],"apa").unwrap().contains("Local result"));let bytes=CitationEngine::export(&[item.clone()],ExportFormat::CslJson).unwrap();assert_eq!(CitationEngine::import_csl_json(&bytes).unwrap().len(),1);let ris=String::from_utf8(CitationEngine::export(&[item.clone()],ExportFormat::Ris).unwrap()).unwrap();assert_eq!(CitationEngine::import_ris(&ris).unwrap()[0].0["DOI"],"10.1234/x");let csv=String::from_utf8(CitationEngine::export(&[item],ExportFormat::Csv).unwrap()).unwrap();assert_eq!(CitationEngine::import_csv(&csv).unwrap()[0].0["title"],"Local result");}
}
