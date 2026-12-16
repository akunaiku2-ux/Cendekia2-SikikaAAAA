use cendekia_types::{Error, Result};
use std::collections::BTreeMap;

const MAX_CSV_BYTES: usize = 20 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct SampleEstimate { pub n: f64, pub formula: &'static str, pub assumptions: Vec<String> }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResearchGoal { Difference, Association, Prediction }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measurement { Nominal, Ordinal, Interval, Ratio }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestQuestion { pub goal: ResearchGoal, pub measurement: Measurement, pub groups: u32, pub paired: bool, pub normal: bool, pub n_per_group: u32 }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestRecommendation { pub name: &'static str, pub alternative: &'static str, pub assumptions: Vec<&'static str>, pub apa_template: &'static str }

#[derive(Debug, Clone, PartialEq)]
pub struct NumericSummary { pub column: String, pub count: usize, pub missing: usize, pub mean: f64, pub standard_deviation: f64, pub minimum: f64, pub median: f64, pub maximum: f64 }
#[derive(Debug, Clone, PartialEq)]
pub struct CategoryFrequency { pub value: String, pub count: usize }
#[derive(Debug, Clone, PartialEq)]
pub struct CategoricalSummary { pub column: String, pub count: usize, pub missing: usize, pub categories: Vec<CategoryFrequency>, pub other_count: usize }
#[derive(Debug, Clone, PartialEq)]
pub struct DatasetReport { pub headers: Vec<String>, pub rows: usize, pub numeric: Vec<NumericSummary>, pub categorical: Vec<CategoricalSummary> }
#[derive(Debug, Clone, PartialEq)]
pub struct LinearRegression { pub intercept: f64, pub slope: f64, pub r_squared: f64, pub standard_error_slope: f64, pub n: usize }

pub fn slovin(population:u64,margin:f64)->Result<SampleEstimate>{
    if population==0||!valid_margin(margin){return Err(Error::Invalid("populasi dan margin galat harus positif".into()));}
    Ok(SampleEstimate{n:population as f64/(1.0+population as f64*margin.powi(2)),formula:"n = N / (1 + N e²)",assumptions:vec!["Sampel acak sederhana".into(),"Rumus pendekatan; bukan analisis daya".into()]})
}
pub fn yamane(population:u64,margin:f64)->Result<SampleEstimate>{let mut r=slovin(population,margin)?;r.formula="n = N / (1 + N e²) (Yamane)";Ok(r)}
pub fn cochran_proportion(margin:f64,confidence_z:f64,proportion:f64,population:Option<u64>)->Result<SampleEstimate>{
    if !valid_margin(margin)||!confidence_z.is_finite()||confidence_z<=0.0||!(0.0..=1.0).contains(&proportion){return Err(Error::Invalid("parameter Cochran di luar rentang".into()));}
    let infinite=confidence_z.powi(2)*proportion*(1.0-proportion)/margin.powi(2);
    let n=if let Some(pop)=population{if pop==0{return Err(Error::Invalid("populasi harus positif".into()));}infinite/(1.0+(infinite-1.0)/pop as f64)}else{infinite};
    Ok(SampleEstimate{n:n.ceil(),formula:"n₀ = Z² p(1-p) / e²; koreksi populasi hingga bila N diberikan",assumptions:vec!["Sampel acak sederhana".into(),"p ditentukan dari studi terdahulu; p=0,5 paling konservatif".into()]})
}
pub fn cochran_mean(margin:f64,confidence_z:f64,standard_deviation:f64,population:Option<u64>)->Result<SampleEstimate>{
    if !valid_margin(margin)||!confidence_z.is_finite()||confidence_z<=0.0||!standard_deviation.is_finite()||standard_deviation<=0.0{return Err(Error::Invalid("parameter Cochran untuk rerata tidak valid".into()));}
    let infinite=(confidence_z*standard_deviation/margin).powi(2);
    let n=if let Some(pop)=population{if pop==0{return Err(Error::Invalid("populasi harus positif".into()));}infinite/(1.0+(infinite-1.0)/pop as f64)}else{infinite};
    Ok(SampleEstimate{n:n.ceil(),formula:"n₀ = (Z σ / e)²; koreksi populasi hingga bila N diberikan",assumptions:vec!["Simpangan baku σ berasal dari studi pendahuluan atau sumber yang dapat dilacak".into()]})
}
pub fn krejcie_morgan(population:u64,chi_square:f64,proportion:f64,margin:f64)->Result<SampleEstimate>{
    if population<2||!chi_square.is_finite()||chi_square<=0.0||!(0.0..=1.0).contains(&proportion)||!valid_margin(margin){return Err(Error::Invalid("parameter Krejcie-Morgan tidak valid".into()));}
    let p=proportion;let n=chi_square*population as f64*p*(1.0-p)/(margin.powi(2)*(population as f64-1.0)+chi_square*p*(1.0-p));
    Ok(SampleEstimate{n:n.ceil(),formula:"s = χ² N P(1-P) / [d²(N-1) + χ²P(1-P)]",assumptions:vec!["Tabel/kuantil χ² dan margin harus dipilih sesuai tingkat keyakinan".into()]})
}
fn valid_margin(e:f64)->bool{e.is_finite()&&e>0.0&&e<1.0}

pub fn recommend_test(q:TestQuestion)->TestRecommendation{
    if q.goal==ResearchGoal::Association && q.measurement==Measurement::Nominal{return TestRecommendation{name:"Uji chi-kuadrat independensi",alternative:"Fisher exact untuk tabel 2×2 dengan frekuensi harapan kecil",assumptions:vec!["Observasi independen","Frekuensi harapan memadai"],apa_template:"χ²(df, N) = ..., p = ..."};}
    if q.goal==ResearchGoal::Association && q.measurement!=Measurement::Nominal{return TestRecommendation{name:if q.normal{"Korelasi Pearson"}else{"Korelasi Spearman"},alternative:if q.normal{"Spearman bila asumsi linearitas/normalitas tidak terpenuhi"}else{"Kendall tau untuk data ordinal atau banyak ties"},assumptions:if q.normal{vec!["Hubungan linear","Tidak ada pencilan berpengaruh","Normalitas bivariat untuk inferensi"]}else{vec!["Hubungan monotonik","Observasi independen"]},apa_template:"r(df) = ..., p = ..."};}
    if q.goal==ResearchGoal::Prediction{return TestRecommendation{name:"Regresi linear",alternative:"Regresi logistik untuk luaran biner; model lain sesuai luaran",assumptions:vec!["Bentuk hubungan dan residu diperiksa","Tidak ada multikolinearitas berat","Observasi independen"],apa_template:"b = ..., SE = ..., t(df) = ..., p = ..., R² = ..."};}
    if q.groups<=1{return TestRecommendation{name:"Uji satu sampel sesuai skala",alternative:"Wilcoxon signed-rank atau uji tanda",assumptions:vec!["Nilai pembanding ditetapkan sebelum analisis"],apa_template:"t(df) = ..., p = ..."};}
    if q.groups==2&&q.paired{return TestRecommendation{name:if q.normal{"Uji t berpasangan"}else{"Wilcoxon signed-rank"},alternative:if q.normal{"Wilcoxon signed-rank"}else{"Uji t berpasangan bila selisih memenuhi asumsi"},assumptions:vec!["Pasangan observasi benar","Periksa distribusi selisih untuk uji t"],apa_template:"t(df) = ..., p = ..."};}
    if q.groups==2{return TestRecommendation{name:if q.normal{"Uji t independen Welch"}else{"Mann-Whitney U"},alternative:if q.normal{"Mann-Whitney U untuk data ordinal atau distribusi sangat tidak normal"}else{"Uji permutasi bila asumsi peringkat tidak sesuai"},assumptions:vec!["Kelompok independen","Periksa pencilan dan bentuk distribusi"],apa_template:"t(df) = ..., p = ..."};}
    TestRecommendation{name:if q.normal{"ANOVA satu arah Welch"}else{"Kruskal-Wallis"},alternative:if q.normal{"Kruskal-Wallis untuk data ordinal atau distribusi tidak memadai"}else{"ANOVA Welch bila asumsi parametrik dapat dipertanggungjawabkan"},assumptions:vec!["Kelompok independen","Perlu uji lanjut dengan koreksi multipel jika hasil omnibus signifikan"],apa_template:"F(df1, df2) = ..., p = ..."}
}

pub fn analyze_csv(bytes:&[u8])->Result<DatasetReport>{
    if bytes.len()>MAX_CSV_BYTES{return Err(Error::Invalid("berkas CSV melebihi 20 MiB".into()));}
    let text=std::str::from_utf8(bytes).map_err(|e|Error::Invalid(format!("CSV bukan UTF-8: {e}")))?;
    let rows=parse_csv(text)?;
    if rows.is_empty(){return Err(Error::Invalid("CSV kosong".into()));}
    let width=rows[0].len();if width==0{return Err(Error::Invalid("header CSV kosong".into()));}
    let headers=rows[0].iter().map(|v|v.trim().to_string()).collect::<Vec<_>>();
    let data=&rows[1..];
    if data.iter().any(|r|r.len()!=width){return Err(Error::Invalid("jumlah kolom antarbaris tidak konsisten".into()));}
    let mut numeric=Vec::new();
    let mut categorical=Vec::new();
    for col in 0..width{
        let values=data.iter().map(|r|r[col].trim().parse::<f64>().ok().filter(|v|v.is_finite())).collect::<Vec<_>>();
        let present=values.iter().filter(|v|v.is_some()).count();
        if present>0&&present*2>=data.len().max(1){
            let nums=values.iter().filter_map(|v|*v).collect::<Vec<_>>();
            let mean=nums.iter().sum::<f64>()/nums.len() as f64;
            let variance=if nums.len()>1{nums.iter().map(|v|(v-mean).powi(2)).sum::<f64>()/(nums.len()-1) as f64}else{0.0};
            let mut ordered=nums.clone();ordered.sort_by(f64::total_cmp);
            let median=if ordered.len()%2==0{(ordered[ordered.len()/2-1]+ordered[ordered.len()/2])/2.0}else{ordered[ordered.len()/2]};
            numeric.push(NumericSummary{column:headers[col].clone(),count:nums.len(),missing:data.len()-nums.len(),mean,standard_deviation:variance.sqrt(),minimum:ordered[0],median,maximum:*ordered.last().unwrap_or(&ordered[0])});
        }else{
            let mut counts=BTreeMap::<String,usize>::new();
            let mut missing=0;
            for row in data{
                let value=row[col].trim();
                if value.is_empty(){missing+=1;}else{*counts.entry(value.to_string()).or_default()+=1;}
            }
            if !counts.is_empty(){
                let mut ranked=counts.into_iter().collect::<Vec<_>>();
                ranked.sort_by(|a,b|b.1.cmp(&a.1).then_with(||a.0.cmp(&b.0)));
                let other_count=ranked.iter().skip(20).map(|(_,count)|*count).sum();
                let categories=ranked.into_iter().take(20).map(|(value,count)|CategoryFrequency{value,count}).collect();
                categorical.push(CategoricalSummary{column:headers[col].clone(),count:data.len()-missing,missing,categories,other_count});
            }
        }
    }
    Ok(DatasetReport{headers,rows:data.len(),numeric,categorical})
}

pub fn pearson(x:&[f64],y:&[f64])->Result<f64>{if x.len()!=y.len()||x.len()<2{return Err(Error::Invalid("dua kolom harus memiliki sedikitnya dua pasangan".into()));}let mx=x.iter().sum::<f64>()/x.len() as f64;let my=y.iter().sum::<f64>()/y.len() as f64;let cov=x.iter().zip(y).map(|(a,b)|(a-mx)*(b-my)).sum::<f64>();let sx=x.iter().map(|a|(a-mx).powi(2)).sum::<f64>();let sy=y.iter().map(|b|(b-my).powi(2)).sum::<f64>();if sx==0.0||sy==0.0{return Err(Error::Invalid("korelasi tidak terdefinisi untuk kolom konstan".into()));}Ok(cov/(sx*sy).sqrt())}

pub fn spearman(x:&[f64],y:&[f64])->Result<f64>{
    if x.len()!=y.len()||x.len()<2{return Err(Error::Invalid("dua kolom harus memiliki sedikitnya dua pasangan".into()));}
    pearson(&average_ranks(x)?,&average_ranks(y)?)
}

fn average_ranks(values:&[f64])->Result<Vec<f64>>{
    if values.iter().any(|value|!value.is_finite()){return Err(Error::Invalid("korelasi peringkat hanya menerima nilai hingga".into()));}
    let mut order=(0..values.len()).collect::<Vec<_>>();
    order.sort_by(|a,b|values[*a].total_cmp(&values[*b]));
    let mut ranks=vec![0.0;values.len()];
    let mut start=0;
    while start<order.len(){
        let mut end=start+1;
        while end<order.len()&&values[order[start]]==values[order[end]]{end+=1;}
        let average=((start+1+end) as f64)/2.0;
        for position in start..end{ranks[order[position]]=average;}
        start=end;
    }
    Ok(ranks)
}

pub fn ols(x:&[f64],y:&[f64])->Result<LinearRegression>{if x.len()!=y.len()||x.len()<3{return Err(Error::Invalid("OLS memerlukan minimal tiga pasangan".into()));}let mx=x.iter().sum::<f64>()/x.len() as f64;let my=y.iter().sum::<f64>()/y.len() as f64;let sxx=x.iter().map(|v|(v-mx).powi(2)).sum::<f64>();if sxx==0.0{return Err(Error::Invalid("prediktor konstan".into()));}let slope=x.iter().zip(y).map(|(a,b)|(a-mx)*(b-my)).sum::<f64>()/sxx;let intercept=my-slope*mx;let residual=y.iter().zip(x).map(|(b,a)|(b-(intercept+slope*a)).powi(2)).sum::<f64>();let total=y.iter().map(|b|(b-my).powi(2)).sum::<f64>();let r_squared=if total==0.0{1.0}else{1.0-residual/total};let standard_error_slope=(residual/(x.len()-2) as f64/sxx).sqrt();Ok(LinearRegression{intercept,slope,r_squared,standard_error_slope,n:x.len()})}

fn parse_csv(text:&str)->Result<Vec<Vec<String>>>{let mut rows=Vec::new();let mut row=Vec::new();let mut cell=String::new();let mut chars=text.chars().peekable();let mut quoted=false;while let Some(c)=chars.next(){match c{'"' if quoted&&chars.peek()==Some(&'"')=>{cell.push('"');chars.next();},'"'=>quoted=!quoted,',' if !quoted=>{row.push(std::mem::take(&mut cell));},'\n' if !quoted=>{row.push(std::mem::take(&mut cell));if row.iter().any(|v|!v.is_empty()){rows.push(std::mem::take(&mut row));}},'\r' if !quoted=>{},_=>cell.push(c)}}if quoted{return Err(Error::Invalid("kutip CSV tidak berpasangan".into()));}if !cell.is_empty()||!row.is_empty(){row.push(cell);rows.push(row);}Ok(rows)}

#[cfg(test)]mod tests{use super::*;
#[test]fn sample_estimators_are_positive_and_rounded(){let s=cochran_proportion(0.05,1.96,0.5,None).unwrap();assert_eq!(s.n,385.0);assert!(slovin(1000,0.05).unwrap().n>0.0);assert_eq!(yamane(1000,0.05).unwrap().n,slovin(1000,0.05).unwrap().n);assert!(krejcie_morgan(1000,3.841,0.5,0.05).unwrap().n>0.0);}
#[test]fn csv_summary_and_linear_fit(){let report=analyze_csv(b"x,y\n1,2\n2,4\n3,6\n").unwrap();assert_eq!(report.rows,3);assert_eq!(report.numeric[0].mean,2.0);let fit=ols(&[1.0,2.0,3.0],&[2.0,4.0,6.0]).unwrap();assert!((fit.slope-2.0).abs()<1e-12);assert!((fit.r_squared-1.0).abs()<1e-12);}
#[test]fn categorical_csv_reports_missing_and_ranked_frequencies(){let report=analyze_csv(b"score,group\n1,A\n2,B\n, A\n").unwrap();assert_eq!(report.numeric[0].missing,1);let group=&report.categorical[0];assert_eq!(group.column,"group");assert_eq!(group.missing,0);assert_eq!(group.categories[0],CategoryFrequency{value:"A".into(),count:2});assert_eq!(group.categories[1].count,1);}
#[test]fn categorical_output_caps_long_tail(){let mut csv=String::from("label\n");for index in 0..25{csv.push_str(&format!("category-{index:02}\n"));}let report=analyze_csv(csv.as_bytes()).unwrap();assert_eq!(report.categorical[0].categories.len(),20);assert_eq!(report.categorical[0].other_count,5);}
#[test]fn spearman_uses_average_ranks_for_ties(){assert!((spearman(&[1.0,1.0,2.0,2.0],&[10.0,10.0,20.0,20.0]).unwrap()-1.0).abs()<1e-12);assert_eq!(spearman(&[1.0,2.0,3.0],&[3.0,2.0,1.0]).unwrap(),-1.0);assert!(spearman(&[1.0,f64::NAN],&[1.0,2.0]).is_err());}
#[test]fn recommends_nonparametric_option_when_requested(){let rec=recommend_test(TestQuestion{goal:ResearchGoal::Difference,measurement:Measurement::Ordinal,groups:2,paired:false,normal:false,n_per_group:20});assert_eq!(rec.name,"Mann-Whitney U");}
}
