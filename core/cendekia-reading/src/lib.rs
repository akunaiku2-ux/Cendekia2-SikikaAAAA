use cendekia_types::{Error, ReadingApi, Record, Result, ThreePassCards};
use async_trait::async_trait;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage { pub section: String, pub text: String, pub score: i32 }

pub fn extract_passages(text:&str)->Vec<Passage>{
    let mut current="Teks".to_string();
    let mut candidates=Vec::new();
    for block in text.lines(){
        let line=block.trim();
        if line.is_empty(){continue;}
        if let Some(section)=section_name(line){current=section.to_string();continue;}
        for sentence in split_sentences(line){
            let lower=sentence.to_lowercase();
            let mut score=0;
            if lower.split_whitespace().count()>=8{score+=1;}
            if lower.contains("tujuan")||lower.contains("aim")||lower.contains("objective"){score+=5;}
            if lower.contains("metode")||lower.contains("method")||lower.contains("sample")||lower.contains("participants"){score+=4;}
            if lower.contains("hasil")||lower.contains("result")||lower.contains("we found")||lower.contains("temuan"){score+=5;}
            if lower.contains("keterbatasan")||lower.contains("limitation")||lower.contains("limitations"){score+=5;}
            if lower.contains("conclusion")||lower.contains("kesimpulan"){score+=3;}
            if sentence.chars().count()>380{score-=2;}
            candidates.push(Passage{section:current.clone(),text:sentence,score});
        }
    }
    candidates
}

pub fn jats_to_text(xml:&str)->Result<String>{
    use quick_xml::events::Event;
    use quick_xml::Reader;

    let mut reader=Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut output=String::new();
    loop {
        match reader.read_event(){
            Ok(Event::Start(event))=>{
                match event.name().as_ref(){
                    b"title"=>output.push('\n'),
                    b"p"|b"sec"|b"abstract"=>output.push('\n'),
                    _=>(),
                }
            }
            Ok(Event::End(event))=>{
                match event.name().as_ref(){
                    b"title"=>output.push('\n'),
                    b"p"|b"sec"|b"abstract"=>output.push('\n'),
                    _=>(),
                }
            }
            Ok(Event::Text(event))=>{
                let decoded=event.decode().map_err(|error|Error::Invalid(format!("JATS encoding tidak valid: {error}")))?;
                let text=quick_xml::escape::unescape(&decoded).map_err(|error|Error::Invalid(format!("entitas XML JATS tidak valid: {error}")))?;
                output.push_str(text.trim());
                output.push(' ');
            }
            Ok(Event::CData(event))=>{
                let text=event.decode().map_err(|error|Error::Invalid(format!("CDATA JATS tidak valid: {error}")))?;
                output.push_str(text.trim());
                output.push(' ');
            }
            Ok(Event::Eof)=>break,
            Ok(_)=>(),
            Err(error)=>return Err(Error::Invalid(format!("JATS/XML tidak valid: {error}"))),
        }
    }
    Ok(output.lines().map(str::trim).filter(|line|!line.is_empty()).collect::<Vec<_>>().join("\n"))
}

pub fn three_pass_from_jats(title:&str,xml:&str)->Result<ThreePassCards>{
    let text=jats_to_text(xml)?;
    Ok(three_pass_from_text(title,&text,Some(&text)))
}

pub fn three_pass_from_text(title:&str,abstract_text:&str,full_text:Option<&str>)->ThreePassCards{
    let corpus=full_text.filter(|t|!t.trim().is_empty()).unwrap_or(abstract_text);
    let passages=extract_passages(corpus);
    let summary=best(&passages,&["pendahuluan","introduction","abstrak","abstract"],&["tujuan","aim","objective"])
        .or_else(||best(&passages,&[],&[]));
    let method=best(&passages,&["metode","method","materials"],&["metode","method","sample","participants"]);
    let takeaway=best(&passages,&["hasil","results","kesimpulan","conclusion"],&["hasil","result","we found","temuan","conclusion"]);
    let limitations=best(&passages,&["keterbatasan","limitations"],&["limitation"]);
    ThreePassCards{
        summary:card("Masalah / tujuan",title,summary),
        method:card("Metode",title,method),
        takeaway:format!("{}\n{}",card("Temuan utama",title,takeaway),card("Keterbatasan",title,limitations)),
    }
}

fn best(passages:&[Passage],sections:&[&str],hints:&[&str])->Option<String>{
    passages.iter().filter(|p|sections.is_empty()||sections.iter().any(|s|p.section.to_lowercase().contains(s))).max_by_key(|p|{
        p.score + if hints.iter().any(|h|p.text.to_lowercase().contains(h)){4}else{0}
    }).map(|p|format!("{} — {}",p.section,p.text))
}
fn card(label:&str,title:&str,excerpt:Option<String>)->String{match excerpt{Some(text)=>format!("{label}: {text}"),None=>format!("{label}: tidak tersedia pada teks yang diberikan ({title}).")}}
fn section_name(line:&str)->Option<&'static str>{let normalized=line.trim_matches(|c:char|!c.is_alphanumeric()).to_lowercase();match normalized.as_str(){"abstract"|"abstrak"=>Some("Abstrak"),"introduction"|"pendahuluan"|"latar belakang"=>Some("Pendahuluan"),"methods"|"method"|"materials and methods"|"metode"|"metodologi"=>Some("Metode"),"results"|"hasil"=>Some("Hasil"),"discussion"|"pembahasan"=>Some("Pembahasan"),"conclusion"|"conclusions"|"kesimpulan"=>Some("Kesimpulan"),"limitations"|"keterbatasan"=>Some("Keterbatasan"),_=>None}}
fn split_sentences(line:&str)->Vec<String>{let mut result=Vec::new();let mut start=0;for(index,ch)in line.char_indices(){if matches!(ch,'.'|'!'|'?'){let end=index+ch.len_utf8();let sentence=line[start..end].trim();if !sentence.is_empty(){result.push(sentence.to_string());}start=end;}}let tail=line[start..].trim();if !tail.is_empty(){result.push(tail.to_string());}result}

pub struct ReadingEngine;

#[async_trait]
impl ReadingApi for ReadingEngine {
    async fn three_pass(&self,record:&Record)->Result<ThreePassCards>{
        let abstract_text=record.r#abstract.as_deref().filter(|s|!s.trim().is_empty()).ok_or_else(||Error::Unavailable("rekaman tidak memiliki abstrak atau teks lengkap".into()))?;
        Ok(three_pass_from_text(&record.title,abstract_text,None))
    }
}

#[cfg(test)]mod tests{use super::*;
#[test]fn reads_jats_sections_and_unescapes_entities(){let xml=include_str!("../tests/fixtures/minimal.jats.xml");let cards=three_pass_from_jats("Study",xml).unwrap();assert!(cards.summary.contains("assess reading access"));assert!(cards.method.contains("120 students & analyzed"));assert!(cards.takeaway.contains("improved weekly reading time"));}
#[test]fn rejects_malformed_jats(){assert!(jats_to_text("<article><p>missing end").is_err());}
#[test]fn extracts_sections_without_generating_unseen_claims(){let text="Introduction\nThis study aims to examine student reading habits in local universities.\nMethods\nWe surveyed 240 students using a validated questionnaire.\nResults\nWe found that access was associated with weekly reading time.\nLimitations\nThe sample came from one region.";let cards=three_pass_from_text("Reading habits",text,Some(text));assert!(cards.summary.contains("student reading habits"));assert!(cards.method.contains("240 students"));assert!(cards.takeaway.contains("associated with weekly reading time"));assert!(cards.takeaway.contains("one region"));}
#[test]fn reports_unavailable_sections_explicitly(){let cards=three_pass_from_text("A title","A short abstract.",None);assert!(cards.takeaway.contains("tidak tersedia"));}
}
