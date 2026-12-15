use cendekia_types::{Error, Result};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestKind { T, F, ChiSquare, Correlation, Z }

#[derive(Debug, Clone, PartialEq)]
pub struct StatisticalCheck {
    pub kind: TestKind,
    pub statistic: f64,
    pub df1: Option<f64>,
    pub df2: Option<f64>,
    pub p_reported: Option<f64>,
    pub p_calculated: Option<f64>,
    pub mismatch: Option<bool>,
    pub decision_error: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GrimCheck {
    pub mean: f64,
    pub sample_size: u32,
    pub decimals: u32,
    pub plausible: bool,
    pub nearest_integer_sum: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SimilarityReport {
    pub shared_shingles: usize,
    pub source_shingles: usize,
    pub paraphrase_shingles: usize,
    pub containment: f64,
    pub jaccard: f64,
    pub longest_common_words: usize,
    pub similar_sentences: Vec<String>,
}

pub fn grim(mean: f64, sample_size: u32, decimals: u32) -> Result<GrimCheck> {
    if !mean.is_finite() || sample_size == 0 || decimals > 8 {
        return Err(Error::Invalid("rata-rata, ukuran sampel, atau presisi tidak valid".into()));
    }
    let scale = 10_f64.powi(decimals as i32);
    let half_rounding = 0.5 / scale;
    let lower = ((mean - half_rounding) * sample_size as f64).ceil() as i64;
    let upper = ((mean + half_rounding) * sample_size as f64).floor() as i64;
    let nearest = (mean * sample_size as f64).round() as i64;
    Ok(GrimCheck { mean, sample_size, decimals, plausible: lower <= upper, nearest_integer_sum: nearest })
}

/// Memeriksa statistik yang dikenali. Hasil selalu bersifat indikatif, bukan penilaian integritas.
pub fn check_statistics(text: &str) -> Vec<StatisticalCheck> {
    let normalized=text.to_lowercase().replace('χ',"chi").replace('²',"2").replace('–',"-").replace('−',"-");
    let bytes=normalized.as_bytes();
    let mut out=Vec::new();
    let mut i=0;
    while i<bytes.len() {
        let (kind, token_len)=if bytes[i..].starts_with(b"chi2("){(TestKind::ChiSquare,5)}
            else if bytes[i..].starts_with(b"t("){(TestKind::T,2)}
            else if bytes[i..].starts_with(b"f("){(TestKind::F,2)}
            else if bytes[i..].starts_with(b"r("){(TestKind::Correlation,2)}
            else if bytes[i..].starts_with(b"z="){(TestKind::Z,2)}
            else {i+=1;continue};
        let start=i+token_len;
        let (df1,df2,stat_pos,statistic)=if kind==TestKind::Z {
            match number_at(bytes,start){Some((v,end))=>(None,None,end,Some(v)),None=>{i+=token_len;continue}}
        } else {
            let close=match bytes[start..].iter().position(|b|*b==b')'){Some(n)=>start+n,None=>{i+=token_len;continue}};
            let inside=std::str::from_utf8(&bytes[start..close]).unwrap_or("");
            let mut dfs=inside.split(',').filter_map(|s|s.trim().parse::<f64>().ok());
            let d1=dfs.next(); let d2=dfs.next();
            let (stat_pos,value)=match number_after_equal(bytes,close+1){Some(v)=>v,None=>{i=close+1;continue}};
            (d1,d2,stat_pos,Some(value))
        };
        let statistic=statistic.unwrap_or_default();
        let report_end=(stat_pos+100).min(bytes.len());
        let reported=find_reported_p(bytes,stat_pos,report_end);
        let calculated=match kind {
            TestKind::T=>df1.map(|df|two_sided_t(statistic,df)),
            TestKind::F=>match(df1,df2){(Some(a),Some(b))=>Some(f_upper(statistic,a,b)),_=>None},
            TestKind::ChiSquare=>df1.map(|df|gamma_q(df/2.0,statistic.max(0.0)/2.0)),
            TestKind::Correlation=>df1.filter(|df|*df>0.0).map(|df|{let r=statistic.clamp(-0.999999,0.999999);two_sided_t(r*(df/(1.0-r*r)).sqrt(),df)}),
            TestKind::Z=>Some((1.0-erf_approx(statistic.abs()/std::f64::consts::SQRT_2)).clamp(0.0,1.0)),
        };
        let mismatch=reported.zip(calculated).map(|(given,actual)|{
            let decimals=p_decimals(bytes,stat_pos,report_end).unwrap_or(2);
            (given-actual).abs()>0.5*10_f64.powi(-(decimals as i32))+0.0005
        });
        let decision_error=reported.zip(calculated).map(|(given,actual)|(given<0.05)!=(actual<0.05));
        out.push(StatisticalCheck{kind,statistic,df1,df2,p_reported:reported,p_calculated:calculated,mismatch,decision_error});
        i=stat_pos.saturating_add(1);
    }
    out
}

pub fn similarity(paraphrase:&str,source:&str,shingle_words:usize,threshold:f64)->Result<SimilarityReport>{
    if shingle_words==0 || !(0.0..=1.0).contains(&threshold){return Err(Error::Invalid("parameter kemiripan tidak valid".into()));}
    let p_words=words(paraphrase); let s_words=words(source);
    let p_set=shingles(&p_words,shingle_words);let s_set=shingles(&s_words,shingle_words);
    let shared=p_set.intersection(&s_set).count();
    let denominator=p_set.len().min(s_set.len());
    let containment=if denominator==0{0.0}else{shared as f64/denominator as f64};
    let union=p_set.union(&s_set).count();
    let jaccard=if union==0{0.0}else{shared as f64/union as f64};
    let source_sentences=sentences(source);
    let similar_sentences=sentences(paraphrase).into_iter().filter(|sentence|{
        let w=words(sentence);let current=shingles(&w,shingle_words);let total=current.len();
        total>0 && current.intersection(&s_set).count() as f64/total as f64>=threshold
    }).collect();
    Ok(SimilarityReport{shared_shingles:shared,source_shingles:s_set.len(),paraphrase_shingles:p_set.len(),containment,jaccard,longest_common_words:longest_common_words(&p_words,&s_words),similar_sentences})
}

fn words(text:&str)->Vec<String>{text.split(|c:char|!c.is_alphanumeric()).filter(|s|!s.is_empty()).map(|s|s.to_lowercase()).collect()}
fn shingles(words:&[String],size:usize)->BTreeSet<String>{if words.len()<size{return BTreeSet::new()} words.windows(size).map(|w|w.join(" ")).collect()}
fn sentences(text:&str)->Vec<String>{text.split(|c:char|matches!(c,'.'|'!'|'?'|'\n')).map(str::trim).filter(|s|!s.is_empty()).map(str::to_string).collect()}
fn longest_common_words(a:&[String],b:&[String])->usize{let (short,long)=if a.len()<b.len(){(a,b)}else{(b,a)};let mut prev=vec![0;short.len()+1];let mut best=0;for word in long{let mut curr=vec![0;short.len()+1];for(j,other)in short.iter().enumerate(){if word==other{curr[j+1]=prev[j]+1;best=best.max(curr[j+1]);}}prev=curr;}best}
fn number_at(bytes:&[u8],mut i:usize)->Option<(f64,usize)>{while i<bytes.len()&&(bytes[i].is_ascii_whitespace()||matches!(bytes[i],b'='|b'<'|b'>')){i+=1;}let start=i;if i<bytes.len()&&matches!(bytes[i],b'+'|b'-'){i+=1;}while i<bytes.len()&&(bytes[i].is_ascii_digit()||matches!(bytes[i],b'.'|b'e'|b'E'|b'+'|b'-')){i+=1;}if i==start{return None;}std::str::from_utf8(&bytes[start..i]).ok()?.parse().ok().map(|v|(v,i))}
fn number_after_equal(bytes:&[u8],mut i:usize)->Option<(usize,f64)>{while i<bytes.len()&&bytes[i]!=b'='{i+=1;}if i==bytes.len(){return None;}let (v,end)=number_at(bytes,i+1)?;Some((end,v))}
fn p_marker(bytes:&[u8],start:usize,end:usize)->Option<usize>{let mut i=start;while i<end{if bytes[i]==b'p'&&(i==0||!bytes[i-1].is_ascii_alphabetic()){let mut j=i+1;while j<end&&bytes[j].is_ascii_whitespace(){j+=1;}if j<end&&matches!(bytes[j],b'='|b'<'|b'>'){return Some(j+1)}}i+=1;}None}
fn find_reported_p(bytes:&[u8],start:usize,end:usize)->Option<f64>{let marker=p_marker(bytes,start,end)?;let (value,_)=number_at(bytes,marker)?;Some(value)}
fn p_decimals(bytes:&[u8],start:usize,end:usize)->Option<u32>{let marker=p_marker(bytes,start,end)?;let tail=&bytes[marker..end];let dot=tail.iter().position(|b|*b==b'.')?;Some(tail[dot+1..].iter().take_while(|b|b.is_ascii_digit()).count() as u32)}
fn two_sided_t(t:f64,df:f64)->f64{if df<=0.0{return f64::NAN}regularized_beta(df/(df+t*t),df/2.0,0.5).clamp(0.0,1.0)}
fn f_upper(f:f64,d1:f64,d2:f64)->f64{if f<0.0||d1<=0.0||d2<=0.0{return f64::NAN}regularized_beta(d2/(d2+d1*f),d2/2.0,d1/2.0).clamp(0.0,1.0)}
fn regularized_beta(x:f64,a:f64,b:f64)->f64{if x<=0.0{return 0.0}if x>=1.0{return 1.0}let bt=(ln_gamma(a+b)-ln_gamma(a)-ln_gamma(b)+a*x.ln()+b*(1.0-x).ln()).exp();if x<(a+1.0)/(a+b+2.0){bt*beta_fraction(x,a,b)/a}else{1.0-bt*beta_fraction(1.0-x,b,a)/b}}
fn beta_fraction(x:f64,a:f64,b:f64)->f64{let qab=a+b;let qap=a+1.0;let qam=a-1.0;let mut c=1.0;let mut d=1.0-qab*x/qap;if d.abs()<1e-30{d=1e-30}d=1.0/d;let mut h=d;for m in 1..=200{let m2=2.0*m as f64;let mut aa=m as f64*(b-m as f64)*x/((qam+m2)*(a+m2));d=1.0+aa*d;if d.abs()<1e-30{d=1e-30}c=1.0+aa/c;if c.abs()<1e-30{c=1e-30}d=1.0/d;h*=d*c;aa=-(a+m as f64)*(qab+m as f64)*x/((a+m2)*(qap+m2));d=1.0+aa*d;if d.abs()<1e-30{d=1e-30}c=1.0+aa/c;if c.abs()<1e-30{c=1e-30}d=1.0/d;let delta=d*c;h*=delta;if (delta-1.0).abs()<3e-14{break}}h}
fn gamma_q(a:f64,x:f64)->f64{if x<=0.0{return 1.0}if a<=0.0{return f64::NAN}if x<a+1.0{1.0-gamma_series(a,x)}else{let mut b=x+1.0-a;let mut c=1e30;let mut d=1.0/b;let mut h=d;for i in 1..=200{let an=-(i as f64)*(i as f64-a);b+=2.0;d=an*d+b;if d.abs()<1e-30{d=1e-30}c=b+an/c;if c.abs()<1e-30{c=1e-30}d=1.0/d;let delta=d*c;h*=delta;if(delta-1.0).abs()<3e-14{break}}h*(-x+a*x.ln()-ln_gamma(a)).exp()}}
fn gamma_series(a:f64,x:f64)->f64{let mut sum=1.0/a;let mut term=sum;let mut ap=a;for _ in 0..200{ap+=1.0;term*=x/ap;sum+=term;if term.abs()<sum.abs()*3e-14{break}}sum*(-x+a*x.ln()-ln_gamma(a)).exp()}
fn ln_gamma(z:f64)->f64{const P:[f64;9]=[0.99999999999980993,676.5203681218851,-1259.1392167224028,771.32342877765313,-176.61502916214059,12.507343278686905,-0.13857109526572012,9.9843695780195716e-6,1.5056327351493116e-7];if z<0.5{return std::f64::consts::PI.ln()-(std::f64::consts::PI*z).sin().ln()-ln_gamma(1.0-z)}let x=z-1.0;let mut sum=P[0];for(i,p)in P.iter().enumerate().skip(1){sum+=p/(x+i as f64)}let t=x+7.5;0.5*(2.0*std::f64::consts::PI).ln()+(x+0.5)*t.ln()-t+sum.ln()}
fn erf_approx(x:f64)->f64{let sign=if x<0.0{-1.0}else{1.0};let x=x.abs();let t=1.0/(1.0+0.3275911*x);let y=1.0-(((((1.061405429*t-1.453152027)*t)+1.421413741)*t-0.284496736)*t+0.254829592)*t*(-x*x).exp();sign*y}

#[cfg(test)]mod tests{use super::*;
#[test]fn grim_detects_incompatible_reported_mean(){assert!(!grim(2.53,10,2).unwrap().plausible);assert!(grim(2.50,10,2).unwrap().plausible);}
#[test]fn similarity_finds_reused_shingles(){let report=similarity("This is a sentence copied from the original source.","This is a sentence copied from the original source and then edited.",5,0.5).unwrap();assert!(report.containment>0.5);assert!(!report.similar_sentences.is_empty());}
#[test]fn statcheck_recomputes_t_probability(){let result=check_statistics("t(10) = 2.23, p = .049");assert_eq!(result.len(),1);assert!(result[0].p_calculated.unwrap()<0.06);}
}
