use cendekia_types::{Error, Result};
use std::collections::BTreeMap;

const MAX_CSV_BYTES: usize = 20 * 1024 * 1024;
const MIN_POWER_ALPHA: f64 = 0.0001;
const MAX_POWER_ALPHA: f64 = 0.2;

#[derive(Debug, Clone, PartialEq)]
pub struct SampleEstimate { pub n: f64, pub formula: &'static str, pub assumptions: Vec<String> }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TTestDesign { Independent, Paired }
#[derive(Debug, Clone, PartialEq)]
pub struct TTestPowerEstimate { pub design: TTestDesign, pub sample_size: u32, pub degrees_freedom: u32, pub effect_size: f64, pub alpha: f64, pub target_power: f64, pub achieved_power: f64, pub formula: &'static str, pub assumptions: Vec<String> }
#[derive(Debug, Clone, PartialEq)]
pub struct AnovaPowerEstimate { pub groups: u32, pub sample_size_per_group: u32, pub degrees_freedom_between: u32, pub degrees_freedom_within: u32, pub effect_f: f64, pub alpha: f64, pub target_power: f64, pub achieved_power: f64, pub formula: &'static str, pub assumptions: Vec<String> }
#[derive(Debug, Clone, PartialEq)]
pub struct CorrelationPowerEstimate { pub sample_size:u32, pub degrees_freedom:u32, pub population_rho:f64, pub alpha:f64, pub target_power:f64, pub achieved_power:f64, pub formula:&'static str, pub assumptions:Vec<String> }
#[derive(Debug, Clone, PartialEq)]
pub struct ChiSquarePowerEstimate { pub sample_size:u32, pub degrees_freedom:u32, pub effect_w:f64, pub alpha:f64, pub target_power:f64, pub achieved_power:f64, pub formula:&'static str, pub assumptions:Vec<String> }
#[derive(Debug, Clone, PartialEq)]
pub struct RegressionPowerEstimate { pub sample_size:u32, pub degrees_freedom_error:u32, pub population_r_squared:f64, pub alpha:f64, pub target_power:f64, pub achieved_power:f64, pub formula:&'static str, pub assumptions:Vec<String> }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResearchGoal { Difference, Association, Prediction }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Measurement { Nominal, Ordinal, Interval, Ratio }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestQuestion { pub goal: ResearchGoal, pub measurement: Measurement, pub groups: u32, pub paired: bool, pub normal: bool, pub n_per_group: u32 }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestRecommendation { pub name: &'static str, pub alternative: &'static str, pub assumptions: Vec<&'static str>, pub apa_template: &'static str }
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestInterpretation { pub test_name:String, pub conclusion:&'static str, pub apa_p_value:String, pub reminders:Vec<&'static str> }

#[derive(Debug, Clone, PartialEq)]
pub struct NumericSummary { pub column: String, pub count: usize, pub missing: usize, pub mean: f64, pub standard_deviation: f64, pub minimum: f64, pub median: f64, pub maximum: f64 }
#[derive(Debug, Clone, PartialEq)]
pub struct CategoryFrequency { pub value: String, pub count: usize }
#[derive(Debug, Clone, PartialEq)]
pub struct CategoricalSummary { pub column: String, pub count: usize, pub missing: usize, pub categories: Vec<CategoryFrequency>, pub other_count: usize }
#[derive(Debug, Clone, PartialEq)]
pub struct DatasetReport { pub headers: Vec<String>, pub rows: usize, pub numeric: Vec<NumericSummary>, pub categorical: Vec<CategoricalSummary> }
#[derive(Debug, Clone, PartialEq)]
pub struct LinearRegression { pub intercept: f64, pub slope: f64, pub r_squared: f64, pub standard_error_slope: f64, pub degrees_freedom: usize, pub p_value_slope: f64, pub n: usize }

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
/// Menghitung power dua sisi untuk uji-t satu sampel berpasangan atau dua kelompok independen.
/// Uji independen mengasumsikan ukuran kelompok sama dan ragam gabungan.
pub fn t_test_power(design:TTestDesign,sample_size:u32,effect_size:f64,alpha:f64)->Result<f64>{
    validate_power_inputs(sample_size,effect_size,alpha)?;
    let degrees_freedom=match design{TTestDesign::Independent=>2.0*(sample_size as f64)-2.0,TTestDesign::Paired=>sample_size as f64-1.0};
    let noncentrality=match design{TTestDesign::Independent=>effect_size*(sample_size as f64/2.0).sqrt(),TTestDesign::Paired=>effect_size*(sample_size as f64).sqrt()};
    let critical=student_t_quantile(1.0-alpha/2.0,degrees_freedom);
    Ok(noncentral_t_two_sided_power(critical,degrees_freedom,noncentrality))
}

/// Mencari ukuran sampel minimum sampai `max_sample_size`; untuk dua kelompok,
/// ukuran ini berlaku per kelompok. Mengembalikan galat bila batas tidak mencukupi.
pub fn solve_t_test_sample_size(design:TTestDesign,effect_size:f64,alpha:f64,target_power:f64,max_sample_size:u32)->Result<TTestPowerEstimate>{
    if !effect_size.is_finite()||effect_size<=0.0||!alpha.is_finite()||alpha<MIN_POWER_ALPHA||alpha>MAX_POWER_ALPHA||!target_power.is_finite()||target_power<=alpha||target_power>=1.0||max_sample_size<2||max_sample_size>100_000{
        return Err(Error::Invalid("parameter analisis daya uji-t tidak valid".into()));
    }
    let mut low=1u32;
    let mut high=2u32.min(max_sample_size);
    while t_test_power(design,high,effect_size,alpha)?<target_power&&high<max_sample_size{
        low=high;
        high=high.saturating_mul(2).min(max_sample_size);
    }
    let high_power=t_test_power(design,high,effect_size,alpha)?;
    if high_power<target_power{return Err(Error::Invalid("batas ukuran sampel tidak mencapai power target".into()));}
    while low+1<high{
        let mid=low+(high-low)/2;
        if t_test_power(design,mid,effect_size,alpha)? >= target_power{high=mid;}else{low=mid;}
    }
    let degrees_freedom=match design{TTestDesign::Independent=>2*high-2,TTestDesign::Paired=>high-1};
    let (formula,assumptions)=match design{
        TTestDesign::Independent=>("δ = d√(n/2), df = 2n−2; power dua sisi dari distribusi t non-sentral",vec!["Ukuran kelompok sama dan observasi independen".into(),"Ragam gabungan; ukuran efek Cohen d".into(),"Data tiap kelompok mendekati normal atau sampel cukup besar".into()]),
        TTestDesign::Paired=>("δ = d√n, df = n−1; power dua sisi dari distribusi t non-sentral",vec!["Pasangan observasi cocok dan independen antar-pasangan".into(),"Selisih dalam pasangan mendekati normal".into(),"Ukuran efek Cohen d atas skor selisih".into()]),
    };
    Ok(TTestPowerEstimate{design,sample_size:high,degrees_freedom,effect_size,alpha,target_power,achieved_power:t_test_power(design,high,effect_size,alpha)?,formula,assumptions})
}

/// Power dan ukuran sampel untuk ANOVA satu arah seimbang dengan distribusi F non-sentral.
pub fn one_way_anova_power(groups:u32,sample_size_per_group:u32,effect_f:f64,alpha:f64)->Result<f64>{
    validate_anova_inputs(groups,sample_size_per_group,effect_f,alpha)?;
    let df_between=groups-1;
    let df_within=groups.checked_mul(sample_size_per_group-1).ok_or_else(||Error::Invalid("derajat kebebasan ANOVA melampaui batas".into()))?;
    let noncentrality=groups as f64*sample_size_per_group as f64*effect_f.powi(2);
    let critical=f_critical_value(1.0-alpha,df_between as f64,df_within as f64);
    Ok(1.0-noncentral_f_cdf(critical,df_between as f64,df_within as f64,noncentrality))
}

pub fn solve_one_way_anova_sample_size(groups:u32,effect_f:f64,alpha:f64,target_power:f64,max_sample_size_per_group:u32)->Result<AnovaPowerEstimate>{
    if !target_power.is_finite()||target_power<=alpha||target_power>=1.0||max_sample_size_per_group<2||max_sample_size_per_group>100_000{
        return Err(Error::Invalid("target power atau batas ukuran sampel ANOVA tidak valid".into()));
    }
    validate_anova_inputs(groups,2,effect_f,alpha)?;
    let mut low=1u32;let mut high=2u32.min(max_sample_size_per_group);
    while one_way_anova_power(groups,high,effect_f,alpha)?<target_power&&high<max_sample_size_per_group{
        low=high;high=high.saturating_mul(2).min(max_sample_size_per_group);
    }
    if one_way_anova_power(groups,high,effect_f,alpha)?<target_power{return Err(Error::Invalid("batas ukuran sampel tidak mencapai power target".into()));}
    while low+1<high{
        let mid=low+(high-low)/2;
        if one_way_anova_power(groups,mid,effect_f,alpha)? >= target_power{high=mid;}else{low=mid;}
    }
    let df_between=groups-1;let df_within=groups*(high-1);
    Ok(AnovaPowerEstimate{groups,sample_size_per_group:high,degrees_freedom_between:df_between,degrees_freedom_within:df_within,effect_f,alpha,target_power,achieved_power:one_way_anova_power(groups,high,effect_f,alpha)?,formula:"λ = N f²; F distribution non-sentral, df₁ = k−1, df₂ = N−k",assumptions:vec!["ANOVA satu arah dengan kelompok seimbang".into(),"Observasi independen dan ragam populasi setara".into(),"Efek dinyatakan sebagai Cohen f".into()]})
}

/// Aproksimasi power uji korelasi Pearson melalui statistik t non-sentral.
pub fn correlation_power(sample_size:u32,population_rho:f64,alpha:f64)->Result<f64>{
    if !(4..=100_000).contains(&sample_size)||!population_rho.is_finite()||population_rho==0.0||population_rho.abs()>=1.0||!alpha.is_finite()||alpha<MIN_POWER_ALPHA||alpha>MAX_POWER_ALPHA{
        return Err(Error::Invalid("parameter power korelasi tidak valid (n 4–100000, 0<|rho|<1, α 0,0001–0,2)".into()));
    }
    let df=(sample_size-2) as f64;
    let noncentrality=population_rho*(df/(1.0-population_rho.powi(2))).sqrt();
    let critical=student_t_quantile(1.0-alpha/2.0,df);
    Ok(noncentral_t_two_sided_power(critical,df,noncentrality))
}

pub fn solve_correlation_sample_size(population_rho:f64,alpha:f64,target_power:f64,max_sample_size:u32)->Result<CorrelationPowerEstimate>{
    if !target_power.is_finite()||target_power<=alpha||target_power>=1.0||max_sample_size<4||max_sample_size>100_000{
        return Err(Error::Invalid("target power atau batas ukuran sampel korelasi tidak valid".into()));
    }
    let _=correlation_power(4,population_rho,alpha)?;
    let mut low=3u32;let mut high=4u32;
    while correlation_power(high,population_rho,alpha)?<target_power&&high<max_sample_size{
        low=high;high=high.saturating_mul(2).min(max_sample_size);
    }
    if correlation_power(high,population_rho,alpha)?<target_power{return Err(Error::Invalid("batas ukuran sampel tidak mencapai power target".into()));}
    while low+1<high{
        let mid=low+(high-low)/2;
        if correlation_power(mid,population_rho,alpha)? >= target_power{high=mid;}else{low=mid;}
    }
    Ok(CorrelationPowerEstimate{sample_size:high,degrees_freedom:high-2,population_rho,alpha,target_power,achieved_power:correlation_power(high,population_rho,alpha)?,formula:"δ ≈ ρ√((n−2)/(1−ρ²)); df = n−2; power dua sisi noncentral-t",assumptions:vec!["Aproksimasi statistik t untuk uji H₀: ρ = 0".into(),"Pasangan observasi independen dan hubungan linear".into(),"Tidak ada koreksi untuk ties atau data hilang".into()]})
}

/// Power uji chi-square goodness-of-fit/kemandirian dengan efek Cohen w.
pub fn chi_square_power(degrees_freedom:u32,sample_size:u32,effect_w:f64,alpha:f64)->Result<f64>{
    validate_chi_square_inputs(degrees_freedom,sample_size,effect_w,alpha)?;
    let critical=chi_square_critical_value(1.0-alpha,degrees_freedom as f64);
    let noncentrality=sample_size as f64*effect_w.powi(2);
    Ok((1.0-noncentral_chi_square_cdf(critical,degrees_freedom as f64,noncentrality)).clamp(0.0,1.0))
}

pub fn solve_chi_square_sample_size(degrees_freedom:u32,effect_w:f64,alpha:f64,target_power:f64,max_sample_size:u32)->Result<ChiSquarePowerEstimate>{
    if !target_power.is_finite()||target_power<=alpha||target_power>=1.0||max_sample_size<1||max_sample_size>100_000{
        return Err(Error::Invalid("target power atau batas ukuran sampel chi-square tidak valid".into()));
    }
    validate_chi_square_inputs(degrees_freedom,1,effect_w,alpha)?;
    let mut low=0u32;let mut high=1u32;
    while chi_square_power(degrees_freedom,high,effect_w,alpha)?<target_power&&high<max_sample_size{
        low=high;high=high.saturating_mul(2).min(max_sample_size);
    }
    if chi_square_power(degrees_freedom,high,effect_w,alpha)?<target_power{return Err(Error::Invalid("batas ukuran sampel tidak mencapai power target".into()));}
    while low+1<high{
        let mid=low+(high-low)/2;
        if chi_square_power(degrees_freedom,mid,effect_w,alpha)? >= target_power{high=mid;}else{low=mid;}
    }
    Ok(ChiSquarePowerEstimate{sample_size:high,degrees_freedom,effect_w,alpha,target_power,achieved_power:chi_square_power(degrees_freedom,high,effect_w,alpha)?,formula:"λ = Nw²; χ² non-sentral, uji satu sisi atas dengan df tetap",assumptions:vec!["Observasi independen dan frekuensi harapan memadai".into(),"Efek Cohen w ditentukan dari hipotesis/proyek".into(),"Tidak ada koreksi desain untuk tabel kompleks atau klaster".into()]})
}

/// Power uji F keseluruhan untuk regresi linear sederhana (satu prediktor).
pub fn simple_regression_power(sample_size:u32,population_r_squared:f64,alpha:f64)->Result<f64>{
    validate_regression_inputs(sample_size,population_r_squared,alpha)?;
    let df_error=sample_size-2;
    let noncentrality=sample_size as f64*population_r_squared/(1.0-population_r_squared);
    let critical=f_critical_value(1.0-alpha,1.0,df_error as f64);
    Ok((1.0-noncentral_f_cdf(critical,1.0,df_error as f64,noncentrality)).clamp(0.0,1.0))
}

pub fn solve_simple_regression_sample_size(population_r_squared:f64,alpha:f64,target_power:f64,max_sample_size:u32)->Result<RegressionPowerEstimate>{
    if !target_power.is_finite()||target_power<=alpha||target_power>=1.0||max_sample_size<3||max_sample_size>100_000{
        return Err(Error::Invalid("target power atau batas ukuran sampel regresi tidak valid".into()));
    }
    validate_regression_inputs(3,population_r_squared,alpha)?;
    let mut low=2u32;let mut high=3u32;
    while simple_regression_power(high,population_r_squared,alpha)?<target_power&&high<max_sample_size{
        low=high;high=high.saturating_mul(2).min(max_sample_size);
    }
    if simple_regression_power(high,population_r_squared,alpha)?<target_power{return Err(Error::Invalid("batas ukuran sampel tidak mencapai power target".into()));}
    while low+1<high{
        let mid=low+(high-low)/2;
        if simple_regression_power(mid,population_r_squared,alpha)? >= target_power{high=mid;}else{low=mid;}
    }
    Ok(RegressionPowerEstimate{sample_size:high,degrees_freedom_error:high-2,population_r_squared,alpha,target_power,achieved_power:simple_regression_power(high,population_r_squared,alpha)?,formula:"f² = R²/(1−R²), λ = Nf²; F non-sentral dengan df₁=1, df₂=N−2",assumptions:vec!["Regresi linear dengan satu prediktor dan intersep".into(),"Observasi independen, linearitas dan homoskedastisitas".into(),"R² yang dimasukkan adalah nilai populasi yang direncanakan".into()]})
}

fn validate_regression_inputs(sample_size:u32,r_squared:f64,alpha:f64)->Result<()>{
    if !(3..=100_000).contains(&sample_size)||!r_squared.is_finite()||r_squared<=0.0||r_squared>=1.0||!alpha.is_finite()||alpha<MIN_POWER_ALPHA||alpha>MAX_POWER_ALPHA{
        return Err(Error::Invalid("parameter regresi harus: n 3–100000, 0<R²<1, α 0,0001–0,2".into()));
    }
    Ok(())
}

fn validate_chi_square_inputs(degrees_freedom:u32,sample_size:u32,effect_w:f64,alpha:f64)->Result<()>{
    if !(1..=10_000).contains(&degrees_freedom)||!(1..=100_000).contains(&sample_size)||!effect_w.is_finite()||effect_w<=0.0||effect_w>10.0||!alpha.is_finite()||alpha<MIN_POWER_ALPHA||alpha>MAX_POWER_ALPHA{
        return Err(Error::Invalid("parameter chi-square harus: df 1–10000, N 1–100000, w (0,10], α 0,0001–0,2".into()));
    }
    Ok(())
}

fn chi_square_critical_value(probability:f64,df:f64)->f64{
    let mut low=0.0;let mut high=df.max(1.0);
    while regularized_gamma_p(df/2.0,high/2.0)<probability&&high<1.0e8{high*=2.0;}
    for _ in 0..80{let mid=(low+high)/2.0;if regularized_gamma_p(df/2.0,mid/2.0)<probability{low=mid;}else{high=mid;}}
    (low+high)/2.0
}

fn noncentral_chi_square_cdf(value:f64,df:f64,noncentrality:f64)->f64{
    if noncentrality<=1.0e-12{return regularized_gamma_p(df/2.0,value/2.0);}
    let mean=noncentrality/2.0;
    if mean>100_000.0{return 0.0;}
    // Memotong ekor Poisson di ±12 simpangan baku untuk membatasi biaya komputasi.
    let radius=(12.0*(mean+1.0).sqrt()).ceil() as usize;
    let start=(mean.floor() as usize).saturating_sub(radius);
    let end=mean.ceil() as usize+radius;
    let log_mean=mean.ln();let mut terms=Vec::with_capacity(end-start+1);let mut max_log=f64::NEG_INFINITY;
    for index in start..=end{
        let log_weight=if index==0{-mean}else{-mean+index as f64*log_mean-ln_gamma(index as f64+1.0)};
        max_log=max_log.max(log_weight);terms.push((index,log_weight));
    }
    let mut weight_sum=0.0;let mut cdf_sum=0.0;
    for (index,log_weight) in terms{
        let weight=(log_weight-max_log).exp();weight_sum+=weight;
        cdf_sum+=weight*regularized_gamma_p(df/2.0+index as f64,value/2.0);
    }
    if weight_sum==0.0{1.0}else{(cdf_sum/weight_sum).clamp(0.0,1.0)}
}

fn regularized_gamma_p(a:f64,x:f64)->f64{
    if x<=0.0{return 0.0;}
    let factor=(-x+a*x.ln()-ln_gamma(a)).exp();
    if x<a+1.0{
        let mut ap=a;let mut term=1.0/a;let mut sum=term;
        for _ in 0..1_000{ap+=1.0;term*=x/ap;sum+=term;if term.abs()<sum.abs()*3.0e-14{break;}}
        (sum*factor).clamp(0.0,1.0)
    }else{(1.0-regularized_gamma_q_continued(a,x)*factor).clamp(0.0,1.0)}
}

fn regularized_gamma_q_continued(a:f64,x:f64)->f64{
    let mut b=x+1.0-a;let mut c=1.0/1.0e-30;
    if b.abs()<1.0e-30{b=1.0e-30;}
    let mut d=1.0/b;let mut h=d;
    for index in 1..=1_000{
        let i=index as f64;let an=-i*(i-a);b+=2.0;d=an*d+b;
        if d.abs()<1.0e-30{d=1.0e-30;}
        c=b+an/c;if c.abs()<1.0e-30{c=1.0e-30;}
        d=1.0/d;let delta=d*c;h*=delta;if(delta-1.0).abs()<3.0e-14{break;}
    }
    h
}

fn validate_anova_inputs(groups:u32,sample_size_per_group:u32,effect_f:f64,alpha:f64)->Result<()>{
    if !(2..=1_000).contains(&groups)||!(2..=100_000).contains(&sample_size_per_group)||!effect_f.is_finite()||effect_f<=0.0||effect_f>10.0||!alpha.is_finite()||alpha<MIN_POWER_ALPHA||alpha>MAX_POWER_ALPHA{
        return Err(Error::Invalid("parameter ANOVA harus: 2–1000 kelompok, n 2–100000, f (0,10], α 0,0001–0,2".into()));
    }
    if groups.checked_mul(sample_size_per_group-1).is_none(){return Err(Error::Invalid("derajat kebebasan ANOVA melampaui batas".into()));}
    Ok(())
}

fn f_critical_value(probability:f64,df1:f64,df2:f64)->f64{
    let mut low=0.0;let mut high=1.0;
    while regularized_beta(df1*high/(df1*high+df2),df1/2.0,df2/2.0)<probability&&high<1.0e12{high*=2.0;}
    for _ in 0..80{let mid=(low+high)/2.0;let cdf=regularized_beta(df1*mid/(df1*mid+df2),df1/2.0,df2/2.0);if cdf<probability{low=mid;}else{high=mid;}}
    (low+high)/2.0
}

fn noncentral_f_cdf(value:f64,df1:f64,df2:f64,noncentrality:f64)->f64{
    if noncentrality<=1.0e-12{return regularized_beta(df1*value/(df1*value+df2),df1/2.0,df2/2.0);}
    let mean=noncentrality/2.0;
    // Large noncentrality is far beyond the critical region for the supported ANOVA bounds.
    if mean>100_000.0{return 0.0;}
    // The omitted Poisson tails beyond twelve standard deviations are negligible for this screening estimate.
    let radius=(12.0*(mean+1.0).sqrt()).ceil() as usize;
    let start=(mean.floor() as usize).saturating_sub(radius);
    let end=mean.ceil() as usize+radius;
    let log_mean=mean.ln();
    let mut terms=Vec::with_capacity(end-start+1);
    let mut max_log=f64::NEG_INFINITY;
    for index in start..=end{
        let log_weight=if index==0{-mean}else{-mean+index as f64*log_mean-ln_gamma(index as f64+1.0)};
        max_log=max_log.max(log_weight);terms.push((index,log_weight));
    }
    let x=df1*value/(df1*value+df2);
    let mut weight_sum=0.0;let mut cdf_sum=0.0;
    for (index,log_weight) in terms{
        let weight=(log_weight-max_log).exp();
        weight_sum+=weight;
        cdf_sum+=weight*regularized_beta(x,df1/2.0+index as f64,df2/2.0);
    }
    if weight_sum==0.0{1.0}else{(cdf_sum/weight_sum).clamp(0.0,1.0)}
}

fn validate_power_inputs(sample_size:u32,effect_size:f64,alpha:f64)->Result<()>{
    if sample_size<2||!effect_size.is_finite()||effect_size<=0.0||!alpha.is_finite()||alpha<MIN_POWER_ALPHA||alpha>MAX_POWER_ALPHA{return Err(Error::Invalid("parameter analisis daya uji-t tidak valid (alpha harus 0,0001–0,2)".into()));}
    Ok(())
}

fn noncentral_t_two_sided_power(critical:f64,df:f64,delta:f64)->f64{
    let upper=(1.0+12.0/(2.0*df).sqrt()).min(8.0);
    let steps=4096usize;
    let width=upper/steps as f64;
    let density_constant=((1.0-df/2.0)*std::f64::consts::LN_2+(df/2.0)*df.ln()-ln_gamma(df/2.0)).exp();
    let integrand=|z:f64|{
        let density=if z==0.0{if (df-1.0).abs()<f64::EPSILON{density_constant}else{0.0}}else{(density_constant.ln()+(df-1.0)*z.ln()-df*z*z/2.0).exp()};
        let lower=normal_cdf(-critical*z-delta);
        let upper_tail=1.0-normal_cdf(critical*z-delta);
        density*(lower+upper_tail)
    };
    let mut sum=integrand(0.0)+integrand(upper);
    for index in 1..steps{
        sum+=if index%2==0{2.0}else{4.0}*integrand(index as f64*width);
    }
    (sum*width/3.0).clamp(0.0,1.0)
}

fn student_t_quantile(probability:f64,df:f64)->f64{
    let mut low=0.0;let mut high=1.0;
    while student_t_cdf(high,df)<probability&&high<1.0e6{high*=2.0;}
    for _ in 0..80{let mid=(low+high)/2.0;if student_t_cdf(mid,df)<probability{low=mid;}else{high=mid;}}
    (low+high)/2.0
}

fn student_t_cdf(t:f64,df:f64)->f64{
    let x=df/(df+t*t);
    let tail=0.5*regularized_beta(x,df/2.0,0.5);
    if t>=0.0{1.0-tail}else{tail}
}

fn normal_cdf(value:f64)->f64{0.5*(1.0+erf_approx(value/std::f64::consts::SQRT_2))}
fn erf_approx(value:f64)->f64{
    let sign=if value<0.0{-1.0}else{1.0};let x=value.abs();let t=1.0/(1.0+0.3275911*x);
    let polynomial=(((((1.061405429*t-1.453152027)*t)+1.421413741)*t-0.284496736)*t+0.254829592)*t;
    sign*(1.0-polynomial*(-x*x).exp())
}
fn regularized_beta(x:f64,a:f64,b:f64)->f64{
    if x<=0.0{return 0.0;}if x>=1.0{return 1.0;}
    let factor=(ln_gamma(a+b)-ln_gamma(a)-ln_gamma(b)+a*x.ln()+b*(1.0-x).ln()).exp();
    if x<(a+1.0)/(a+b+2.0){factor*beta_fraction(x,a,b)/a}else{1.0-factor*beta_fraction(1.0-x,b,a)/b}
}
fn beta_fraction(x:f64,a:f64,b:f64)->f64{
    let qab=a+b;let qap=a+1.0;let qam=a-1.0;let mut c=1.0;let mut d=1.0-qab*x/qap;
    if d.abs()<1.0e-30{d=1.0e-30;}d=1.0/d;let mut h=d;
    for m in 1..=200{
        let m_f=m as f64;let m2=2.0*m_f;
        let mut aa=m_f*(b-m_f)*x/((qam+m2)*(a+m2));
        d=1.0+aa*d;if d.abs()<1.0e-30{d=1.0e-30;}c=1.0+aa/c;if c.abs()<1.0e-30{c=1.0e-30;}d=1.0/d;h*=d*c;
        aa=-(a+m_f)*(qab+m_f)*x/((a+m2)*(qap+m2));
        d=1.0+aa*d;if d.abs()<1.0e-30{d=1.0e-30;}c=1.0+aa/c;if c.abs()<1.0e-30{c=1.0e-30;}d=1.0/d;
        let delta=d*c;h*=delta;if(delta-1.0).abs()<3.0e-14{break;}
    }
    h
}
fn ln_gamma(z:f64)->f64{
    const COEFFICIENTS:[f64;9]=[0.99999999999980993,676.5203681218851,-1259.1392167224028,771.32342877765313,-176.61502916214059,12.507343278686905,-0.13857109526572012,9.9843695780195716e-6,1.5056327351493116e-7];
    let shifted=z-1.0;let mut sum=COEFFICIENTS[0];
    for(index,coefficient)in COEFFICIENTS.iter().enumerate().skip(1){sum+=coefficient/(shifted+index as f64);}
    let t=shifted+7.5;0.5*(2.0*std::f64::consts::PI).ln()+(shifted+0.5)*t.ln()-t+sum.ln()
}

fn valid_margin(e:f64)->bool{e.is_finite()&&e>0.0&&e<1.0}

pub fn recommend_test(q:TestQuestion)->TestRecommendation{
    let mut recommendation=if q.goal==ResearchGoal::Prediction{
        match q.measurement{
            Measurement::Nominal=>TestRecommendation{name:"Regresi logistik",alternative:"Regresi multinomial untuk luaran nominal >2 kategori; jangan gunakan OLS untuk luaran biner",assumptions:vec!["Luaran nominal dikodekan dengan jelas","Observasi independen","Kecukupan sampel per parameter diperiksa"],apa_template:"OR = ..., 95% CI [..., ...], p = ..."},
            Measurement::Ordinal=>TestRecommendation{name:"Regresi ordinal",alternative:"Regresi multinomial bila asumsi proportional odds tidak sesuai",assumptions:vec!["Urutan kategori bermakna","Asumsi proportional odds diperiksa","Observasi independen"],apa_template:"OR = ..., 95% CI [..., ...], p = ..."},
            Measurement::Interval|Measurement::Ratio=>TestRecommendation{name:"Regresi linear",alternative:"Regresi robust atau model sesuai distribusi luaran",assumptions:vec!["Bentuk hubungan dan residu diperiksa","Tidak ada multikolinearitas berat","Observasi independen"],apa_template:"b = ..., SE = ..., t(df) = ..., p = ..., R² = ..."},
        }
    }else if q.goal==ResearchGoal::Association{
        if q.measurement==Measurement::Nominal{
            TestRecommendation{name:"Uji chi-kuadrat independensi",alternative:"Fisher exact untuk tabel 2×2 dengan frekuensi harapan kecil",assumptions:vec!["Observasi independen","Frekuensi harapan memadai"],apa_template:"χ²(df, N) = ..., p = ..."}
        }else{
            TestRecommendation{name:if q.normal&&q.measurement!=Measurement::Ordinal{"Korelasi Pearson"}else{"Korelasi Spearman"},alternative:if q.normal&&q.measurement!=Measurement::Ordinal{"Spearman bila hubungan tidak linear atau ada pencilan"}else{"Kendall tau untuk data ordinal atau banyak ties"},assumptions:if q.normal&&q.measurement!=Measurement::Ordinal{vec!["Hubungan linear","Tidak ada pencilan berpengaruh","Normalitas bivariat untuk inferensi"]}else{vec!["Hubungan monotonik","Observasi independen"]},apa_template:"r(df) = ..., p = ..."}
        }
    }else if q.groups==0{
        TestRecommendation{name:"Lengkapi desain penelitian",alternative:"Tentukan jumlah kelompok atau kondisi sebelum memilih uji",assumptions:vec!["Jumlah kelompok belum diisi"],apa_template:"Belum tersedia"}
    }else if q.measurement==Measurement::Nominal{
        if q.paired&&q.groups==2{
            TestRecommendation{name:"Uji McNemar",alternative:"McNemar exact untuk sedikit pasangan discordant",assumptions:vec!["Dua pengukuran kategorik berpasangan","Pasangan independen satu sama lain"],apa_template:"χ²(1, N) = ..., p = ..."}
        }else if q.paired&&q.groups>2{
            TestRecommendation{name:"Uji Cochran Q",alternative:"Uji post-hoc berpasangan dengan koreksi multipel",assumptions:vec!["Luaran biner diukur pada subjek yang sama","Subjek independen satu sama lain"],apa_template:"Q(k−1) = ..., p = ..."}
        }else if q.groups==1{
            TestRecommendation{name:"Uji chi-kuadrat goodness-of-fit",alternative:"Uji binomial exact untuk luaran biner atau multinomial exact bila tersedia",assumptions:vec!["Frekuensi harapan memadai untuk pendekatan chi-kuadrat","Proporsi acuan ditetapkan sebelumnya"],apa_template:"χ²(df) = ..., p = ..."}
        }else{
            TestRecommendation{name:"Uji chi-kuadrat homogenitas",alternative:"Fisher exact atau uji exact lain bila frekuensi harapan kecil",assumptions:vec!["Kelompok independen","Frekuensi harapan memadai"],apa_template:"χ²(df, N) = ..., p = ..."}
        }
    }else if q.groups<=1{
        if q.measurement==Measurement::Ordinal||!q.normal{
            TestRecommendation{name:"Wilcoxon satu sampel / uji tanda",alternative:"Uji t satu sampel bila asumsi selisih/normalitas layak",assumptions:vec!["Nilai pembanding ditetapkan sebelumnya","Observasi independen"],apa_template:"V = ..., p = ..."}
        }else{
            TestRecommendation{name:"Uji t satu sampel",alternative:"Wilcoxon satu sampel bila pencilan atau distribusi kuat tidak normal",assumptions:vec!["Variabel kontinu","Nilai pembanding ditetapkan sebelumnya","Normalitas diperiksa"],apa_template:"t(df) = ..., p = ..."}
        }
    }else if q.paired&&q.groups==2{
        if q.measurement==Measurement::Ordinal||!q.normal{
            TestRecommendation{name:"Wilcoxon signed-rank",alternative:"Uji t berpasangan bila selisih cukup normal",assumptions:vec!["Pasangan observasi cocok","Distribusi selisih relatif simetris untuk interpretasi median"],apa_template:"V = ..., p = ..."}
        }else{
            TestRecommendation{name:"Uji t berpasangan",alternative:"Wilcoxon signed-rank bila asumsi distribusi selisih tidak layak",assumptions:vec!["Pasangan observasi cocok","Periksa distribusi selisih"],apa_template:"t(df) = ..., p = ..."}
        }
    }else if q.paired{
        if q.measurement==Measurement::Ordinal||!q.normal{
            TestRecommendation{name:"Uji Friedman",alternative:"Uji post-hoc berpasangan dengan koreksi multipel",assumptions:vec!["Pengukuran berulang pada subjek yang sama","Subjek independen satu sama lain"],apa_template:"χ²(k−1, N) = ..., p = ..."}
        }else{
            TestRecommendation{name:"ANOVA pengukuran berulang",alternative:"Uji Friedman bila asumsi parametrik tidak layak",assumptions:vec!["Pengukuran berulang pada subjek yang sama","Sphericity diperiksa atau koreksi digunakan"],apa_template:"F(df1, df2) = ..., p = ..."}
        }
    }else if q.groups==2{
        if q.measurement==Measurement::Ordinal||!q.normal{
            TestRecommendation{name:"Mann-Whitney U",alternative:"Uji permutasi bila bentuk distribusi sangat berbeda",assumptions:vec!["Kelompok independen","Skala ordinal atau lebih tinggi","Bandingkan bentuk distribusi sebelum menafsirkan median"],apa_template:"U = ..., p = ..."}
        }else{
            TestRecommendation{name:"Uji t independen Welch",alternative:"Mann-Whitney U bila data ordinal atau asumsi tidak layak",assumptions:vec!["Kelompok independen","Periksa pencilan dan distribusi"],apa_template:"t(df) = ..., p = ..."}
        }
    }else if q.measurement==Measurement::Ordinal||!q.normal{
        TestRecommendation{name:"Kruskal-Wallis",alternative:"Uji post-hoc dengan koreksi multipel; Welch ANOVA bila asumsi parametrik layak",assumptions:vec!["Kelompok independen","Skala ordinal atau lebih tinggi","Uji omnibus tidak menunjukkan pasangan mana yang berbeda"],apa_template:"H(df) = ..., p = ..."}
    }else{
        TestRecommendation{name:"ANOVA satu arah Welch",alternative:"Kruskal-Wallis untuk data ordinal atau asumsi parametrik tidak layak",assumptions:vec!["Kelompok independen","Pencilan dan residu diperiksa","Perlu uji lanjut dengan koreksi multipel bila omnibus signifikan"],apa_template:"F(df1, df2) = ..., p = ..."}
    };
    if q.n_per_group==0{recommendation.assumptions.push("Ukuran sampel belum diisi; ketepatan dan power belum dinilai.");}
    else if q.n_per_group<5{recommendation.assumptions.push("Ukuran per kelompok sangat kecil; pertimbangkan prosedur exact/permutasi yang sesuai.");}
    recommendation
}

/// Menghasilkan pembacaan p-value yang berhati-hati; bukan kesimpulan sebab-akibat.
pub fn interpret_test_result(question:TestQuestion,p_value:f64,alpha:f64)->Result<TestInterpretation>{
    if !p_value.is_finite()||!(0.0..=1.0).contains(&p_value)||!alpha.is_finite()||alpha<=0.0||alpha>=1.0{
        return Err(Error::Invalid("p-value harus 0–1 dan alpha harus antara 0–1".into()));
    }
    let recommendation=recommend_test(question);
    let (conclusion,apa_p_value)=if p_value<alpha{
        ("Hasil memberi bukti statistik terhadap hipotesis nol pada ambang yang dipilih; ini tidak menunjukkan besar atau kepentingan praktis efek.",if p_value<0.001{"p < .001".to_string()}else{format!("p = {:.3}",p_value)})
    }else{
        ("Bukti belum cukup untuk menolak hipotesis nol pada ambang yang dipilih; ini bukan bukti bahwa efek tidak ada.",format!("p = {:.3}",p_value))
    };
    let mut reminders=recommendation.assumptions;
    reminders.push("Periksa ukuran efek, interval kepercayaan, desain, dan asumsi sebelum menyimpulkan.");
    Ok(TestInterpretation{test_name:recommendation.name.into(),conclusion,apa_p_value,reminders})
}

pub fn analyze_csv(bytes:&[u8])->Result<DatasetReport>{
    if bytes.len()>MAX_CSV_BYTES{return Err(Error::Invalid("berkas CSV melebihi 20 MiB".into()));}
    let text=std::str::from_utf8(bytes).map_err(|e|Error::Invalid(format!("CSV bukan UTF-8: {e}")))?;
    let text=text.strip_prefix('\u{feff}').unwrap_or(text);
    let rows=parse_csv(text)?;
    if rows.is_empty(){return Err(Error::Invalid("CSV kosong".into()));}
    let width=rows[0].len();if width==0{return Err(Error::Invalid("header CSV kosong".into()));}
    let headers=rows[0].iter().map(|v|v.trim().to_string()).collect::<Vec<_>>();
    if headers.iter().any(String::is_empty){return Err(Error::Invalid("nama kolom CSV tidak boleh kosong".into()));}
    let mut unique_headers=headers.clone();unique_headers.sort();unique_headers.dedup();
    if unique_headers.len()!=headers.len(){return Err(Error::Invalid("nama kolom CSV harus unik".into()));}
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

pub fn ols(x:&[f64],y:&[f64])->Result<LinearRegression>{
    if x.len()!=y.len()||x.len()<3{return Err(Error::Invalid("OLS memerlukan minimal tiga pasangan".into()));}
    if x.iter().chain(y).any(|value|!value.is_finite()){return Err(Error::Invalid("OLS hanya menerima nilai hingga".into()));}
    let mean_x=x.iter().sum::<f64>()/x.len() as f64;let mean_y=y.iter().sum::<f64>()/y.len() as f64;
    let sum_squares_x=x.iter().map(|value|(value-mean_x).powi(2)).sum::<f64>();
    if !sum_squares_x.is_finite()||sum_squares_x==0.0{return Err(Error::Invalid("prediktor OLS konstan atau di luar rentang numerik".into()));}
    let slope=x.iter().zip(y).map(|(a,b)|(a-mean_x)*(b-mean_y)).sum::<f64>()/sum_squares_x;
    let intercept=mean_y-slope*mean_x;
    let residual=y.iter().zip(x).map(|(observed,predictor)|(observed-(intercept+slope*predictor)).powi(2)).sum::<f64>();
    let total=y.iter().map(|observed|(observed-mean_y).powi(2)).sum::<f64>();
    if !residual.is_finite()||!total.is_finite()||total==0.0{return Err(Error::Invalid("variansi residual atau luaran OLS tidak dapat dihitung".into()));}
    let r_squared=(1.0-residual/total).clamp(0.0,1.0);
    let degrees_freedom=x.len()-2;
    let standard_error_slope=(residual/degrees_freedom as f64/sum_squares_x).sqrt();
    let t_statistic=if standard_error_slope==0.0{f64::INFINITY}else{slope/standard_error_slope};
    let p_value_slope=(2.0*(1.0-student_t_cdf(t_statistic.abs(),degrees_freedom as f64))).clamp(0.0,1.0);
    if !intercept.is_finite()||!slope.is_finite()||!standard_error_slope.is_finite(){return Err(Error::Invalid("hasil regresi OLS di luar rentang numerik".into()));}
    Ok(LinearRegression{intercept,slope,r_squared,standard_error_slope,degrees_freedom,p_value_slope,n:x.len()})
}

fn parse_csv(text:&str)->Result<Vec<Vec<String>>>{
    let mut rows=Vec::new();let mut row=Vec::new();let mut cell=String::new();
    let mut chars=text.chars().peekable();let mut quoted=false;let mut after_quote=false;
    while let Some(character)=chars.next(){
        if quoted{
            match character{
                '"' if chars.peek()==Some(&'"')=>{cell.push('"');chars.next();}
                '"'=>{quoted=false;after_quote=true;}
                _=>cell.push(character),
            }
            continue;
        }
        if after_quote{
            match character{
                ','=>{row.push(std::mem::take(&mut cell));after_quote=false;}
                '\n'=>{row.push(std::mem::take(&mut cell));if row.iter().any(|value|!value.is_empty()){rows.push(std::mem::take(&mut row));}after_quote=false;}
                '\r'=>{if chars.peek()==Some(&'\n'){chars.next();}row.push(std::mem::take(&mut cell));if row.iter().any(|value|!value.is_empty()){rows.push(std::mem::take(&mut row));}after_quote=false;}
                _=>return Err(Error::Invalid("karakter setelah kutip penutup CSV tidak valid".into())),
            }
            continue;
        }
        match character{
            ','=>row.push(std::mem::take(&mut cell)),
            '\n'=>{row.push(std::mem::take(&mut cell));if row.iter().any(|value|!value.is_empty()){rows.push(std::mem::take(&mut row));}}
            '\r'=>{if chars.peek()==Some(&'\n'){chars.next();}row.push(std::mem::take(&mut cell));if row.iter().any(|value|!value.is_empty()){rows.push(std::mem::take(&mut row));}}
            '"' if cell.is_empty()=>quoted=true,
            '"'=>return Err(Error::Invalid("kutip CSV hanya boleh membuka field kosong".into())),
            _=>cell.push(character),
        }
    }
    if quoted{return Err(Error::Invalid("kutip CSV tidak berpasangan".into()));}
    if after_quote||!cell.is_empty()||!row.is_empty(){row.push(cell);if row.iter().any(|value|!value.is_empty()){rows.push(row);}}
    Ok(rows)
}

#[cfg(test)]mod tests{use super::*;
#[test]fn interpretation_is_cautious_and_formats_apa_p_values(){let question=TestQuestion{goal:ResearchGoal::Difference,measurement:Measurement::Ratio,groups:2,paired:false,normal:true,n_per_group:40};let significant=interpret_test_result(question,0.0004,0.05).unwrap();assert_eq!(significant.apa_p_value,"p < .001");assert!(significant.conclusion.contains("bukti statistik"));let nonsignificant=interpret_test_result(question,0.2,0.05).unwrap();assert_eq!(nonsignificant.apa_p_value,"p = 0.200");assert!(nonsignificant.conclusion.contains("bukan bukti"));assert!(interpret_test_result(question,f64::NAN,0.05).is_err());}
#[test]fn regression_power_matches_noncentral_f_reference(){let power=simple_regression_power(82,0.09,0.05).unwrap();assert!((power-0.80330453).abs()<1e-6);let estimate=solve_simple_regression_sample_size(0.09,0.05,0.8,500).unwrap();assert_eq!(estimate.sample_size,82);assert!(simple_regression_power(81,0.09,0.05).unwrap()<0.8);assert!(estimate.achieved_power>=0.8);}
#[test]fn chi_square_power_matches_noncentral_reference_and_minimum_n(){let power=chi_square_power(2,108,0.3,0.05).unwrap();assert!((power-0.80369390).abs()<1e-6);let estimate=solve_chi_square_sample_size(2,0.3,0.05,0.8,500).unwrap();assert_eq!(estimate.sample_size,108);assert!(chi_square_power(2,107,0.3,0.05).unwrap()<0.8);assert!(estimate.achieved_power>=0.8);}
#[test]fn correlation_power_approximation_and_minimum_n_match_reference(){let positive=correlation_power(84,0.3,0.05).unwrap();let negative=correlation_power(84,-0.3,0.05).unwrap();assert!((positive-0.80353758).abs()<1e-6);assert!((positive-negative).abs()<1e-12);let estimate=solve_correlation_sample_size(0.3,0.05,0.8,500).unwrap();assert_eq!(estimate.sample_size,84);assert!(correlation_power(83,0.3,0.05).unwrap()<0.8);assert!(estimate.achieved_power>=0.8);}
#[test]fn t_test_power_and_minimum_n_are_consistent(){let independent=t_test_power(TTestDesign::Independent,64,0.5,0.05).unwrap();assert!((independent-0.80145956).abs()<1e-6);let paired=t_test_power(TTestDesign::Paired,34,0.5,0.05).unwrap();assert!((paired-0.80777750).abs()<1e-6);let estimate=solve_t_test_sample_size(TTestDesign::Independent,0.5,0.05,0.8,500).unwrap();assert!(estimate.achieved_power>=0.8);assert!(t_test_power(TTestDesign::Independent,estimate.sample_size-1,0.5,0.05).unwrap()<0.8);}
#[test]fn power_rejects_invalid_inputs_and_insufficient_limit(){assert!(t_test_power(TTestDesign::Paired,1,0.5,0.05).is_err());assert!(solve_t_test_sample_size(TTestDesign::Independent,0.5,0.05,0.8,2).is_err());}
#[test]fn anova_power_matches_independent_noncentral_f_reference(){let power=one_way_anova_power(3,53,0.25,0.05).unwrap();assert!((power-0.80488729).abs()<1e-6);let estimate=solve_one_way_anova_sample_size(3,0.25,0.05,0.8,500).unwrap();assert_eq!(estimate.sample_size_per_group,53);assert!(one_way_anova_power(3,52,0.25,0.05).unwrap()<0.8);assert!(estimate.achieved_power>=0.8);}
#[test]fn sample_estimators_are_positive_and_rounded(){let s=cochran_proportion(0.05,1.96,0.5,None).unwrap();assert_eq!(s.n,385.0);assert!(slovin(1000,0.05).unwrap().n>0.0);assert_eq!(yamane(1000,0.05).unwrap().n,slovin(1000,0.05).unwrap().n);assert!(krejcie_morgan(1000,3.841,0.5,0.05).unwrap().n>0.0);}
#[test]fn csv_summary_and_linear_fit(){let report=analyze_csv(b"x,y\n1,2\n2,4\n3,6\n").unwrap();assert_eq!(report.rows,3);assert_eq!(report.numeric[0].mean,2.0);let fit=ols(&[1.0,2.0,3.0],&[2.0,4.0,6.0]).unwrap();assert!((fit.slope-2.0).abs()<1e-12);assert!((fit.r_squared-1.0).abs()<1e-12);assert_eq!(fit.degrees_freedom,1);assert_eq!(fit.p_value_slope,0.0);}
#[test]fn ols_reports_t_test_p_value_and_rejects_undefined_input(){let fit=ols(&[1.0,2.0,3.0,4.0],&[1.0,2.0,2.0,4.0]).unwrap();assert!(fit.standard_error_slope>0.0);assert!((fit.p_value_slope-0.0766194831).abs()<1e-6);assert_eq!(fit.degrees_freedom,2);assert!(ols(&[1.0,2.0,3.0],&[4.0,4.0,4.0]).is_err());assert!(ols(&[1.0,f64::NAN,3.0],&[1.0,2.0,3.0]).is_err());}
#[test]fn csv_parser_handles_escaped_quotes_multiline_fields_and_crlf(){let report=analyze_csv(b"label,n\r\n\"a,b\",1\r\n\"say \"\"hi\"\"\",2\r\n\"multi\nline\",3\r\n").unwrap();assert_eq!(report.rows,3);let categories=&report.categorical[0].categories;assert!(categories.iter().any(|category|category.value=="a,b"));assert!(categories.iter().any(|category|category.value=="say \"hi\""));assert!(categories.iter().any(|category|category.value=="multi\nline"));assert_eq!(report.numeric[0].mean,2.0);}
#[test]fn csv_parser_rejects_malformed_quoting(){assert!(analyze_csv(b"label,n\n\"closed\"x,1\n").is_err());assert!(analyze_csv(b"label,n\npart\"way,1\n").is_err());assert!(analyze_csv(b"label,n\n\"never closed,1\n").is_err());}
#[test]fn csv_headers_handle_bom_and_reject_empty_or_duplicate_names(){let report=analyze_csv(b"\xef\xbb\xbfscore,group\n1,A\n2,B\n").unwrap();assert_eq!(report.headers[0],"score");assert!(analyze_csv(b"score,,group\n1,2,A\n").is_err());assert!(analyze_csv(b"score,score\n1,2\n").is_err());}
#[test]fn categorical_csv_reports_missing_and_ranked_frequencies(){ let report=analyze_csv(b"score,group\n1,A\n2,B\n, A\n").unwrap();assert_eq!(report.numeric[0].missing,1);let group=&report.categorical[0];assert_eq!(group.column,"group");assert_eq!(group.missing,0);assert_eq!(group.categories[0],CategoryFrequency{value:"A".into(),count:2});assert_eq!(group.categories[1].count,1);}
#[test]fn categorical_output_caps_long_tail(){let mut csv=String::from("label\n");for index in 0..25{csv.push_str(&format!("category-{index:02}\n"));}let report=analyze_csv(csv.as_bytes()).unwrap();assert_eq!(report.categorical[0].categories.len(),20);assert_eq!(report.categorical[0].other_count,5);}
#[test]fn spearman_uses_average_ranks_for_ties(){assert!((spearman(&[1.0,1.0,2.0,2.0],&[10.0,10.0,20.0,20.0]).unwrap()-1.0).abs()<1e-12);assert_eq!(spearman(&[1.0,2.0,3.0],&[3.0,2.0,1.0]).unwrap(),-1.0);assert!(spearman(&[1.0,f64::NAN],&[1.0,2.0]).is_err());}
#[test]fn recommends_nonparametric_option_when_requested(){let rec=recommend_test(TestQuestion{goal:ResearchGoal::Difference,measurement:Measurement::Ordinal,groups:2,paired:false,normal:false,n_per_group:20});assert_eq!(rec.name,"Mann-Whitney U");}
#[test]fn test_selector_respects_pairing_scale_and_prediction_outcome(){let nominal_paired=recommend_test(TestQuestion{goal:ResearchGoal::Difference,measurement:Measurement::Nominal,groups:2,paired:true,normal:false,n_per_group:30});assert_eq!(nominal_paired.name,"Uji McNemar");let repeated=recommend_test(TestQuestion{goal:ResearchGoal::Difference,measurement:Measurement::Ordinal,groups:4,paired:true,normal:false,n_per_group:25});assert_eq!(repeated.name,"Uji Friedman");let binary_repeated=recommend_test(TestQuestion{goal:ResearchGoal::Difference,measurement:Measurement::Nominal,groups:3,paired:true,normal:false,n_per_group:25});assert_eq!(binary_repeated.name,"Uji Cochran Q");let one_sample=recommend_test(TestQuestion{goal:ResearchGoal::Difference,measurement:Measurement::Nominal,groups:1,paired:false,normal:false,n_per_group:40});assert_eq!(one_sample.name,"Uji chi-kuadrat goodness-of-fit");let incomplete=recommend_test(TestQuestion{goal:ResearchGoal::Difference,measurement:Measurement::Ratio,groups:0,paired:false,normal:true,n_per_group:0});assert_eq!(incomplete.name,"Lengkapi desain penelitian");let binary_prediction=recommend_test(TestQuestion{goal:ResearchGoal::Prediction,measurement:Measurement::Nominal,groups:2,paired:false,normal:false,n_per_group:0});assert_eq!(binary_prediction.name,"Regresi logistik");assert!(binary_prediction.assumptions.iter().any(|assumption|assumption.contains("belum diisi")));let numeric_prediction=recommend_test(TestQuestion{goal:ResearchGoal::Prediction,measurement:Measurement::Ratio,groups:2,paired:false,normal:true,n_per_group:50});assert_eq!(numeric_prediction.name,"Regresi linear");let tiny=recommend_test(TestQuestion{goal:ResearchGoal::Difference,measurement:Measurement::Ratio,groups:2,paired:false,normal:true,n_per_group:4});assert!(tiny.assumptions.iter().any(|assumption|assumption.contains("sangat kecil")));}
}
