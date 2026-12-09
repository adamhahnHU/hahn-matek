//! Descriptive statistics with the Hungarian school conventions (ADR-022).
//!
//! One implementation for the chart renderer, the verifier checks, the AI consistency checker and answer keys, so
//! a chart, its problem text and its solution can never disagree. Values are exact rationals; only the standard
//! deviation (a square root) is returned as `f64` next to the exact variance.
//!
//! - **Quartiles** use the half-median method: Q2 is the median, Q1 the median of the lower half, Q3 the median of
//!   the upper half; for an odd count the median belongs to neither half.
//! - **Standard deviation** is the population form (divide by n).
//! - **Mode**: every value with the highest frequency; none when all values occur equally often (unless there is a
//!   single distinct value, which is then the mode).

use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{Signed, Zero};

use crate::eval::{exact_root, parse_rational, rat_to_f64};

/// Exact rational from a JSON / `f64` data value, using its shortest decimal form (`0.1` → 1/10, not the binary
/// approximation). `None` for non-finite values.
pub fn from_f64(v: f64) -> Option<BigRational> {
    if !v.is_finite() {
        return None;
    }
    parse_rational(&format!("{v}"))
}

/// Converts a data list; `None` if any value is non-finite.
pub fn from_f64_slice(data: &[f64]) -> Option<Vec<BigRational>> {
    data.iter().map(|&v| from_f64(v)).collect()
}

fn sorted(data: &[BigRational]) -> Vec<BigRational> {
    let mut v = data.to_vec();
    v.sort();
    v
}

fn count(n: usize) -> BigRational {
    BigRational::from_integer(BigInt::from(n))
}

/// Arithmetic mean ("átlag").
pub fn mean(data: &[BigRational]) -> Option<BigRational> {
    if data.is_empty() {
        return None;
    }
    let sum: BigRational = data.iter().cloned().sum();
    Some(sum / count(data.len()))
}

fn median_sorted(v: &[BigRational]) -> Option<BigRational> {
    let n = v.len();
    if n == 0 {
        return None;
    }
    Some(if n % 2 == 1 {
        v[n / 2].clone()
    } else {
        (v[n / 2 - 1].clone() + v[n / 2].clone()) / count(2)
    })
}

/// Median ("medián").
pub fn median(data: &[BigRational]) -> Option<BigRational> {
    median_sorted(&sorted(data))
}

/// Lower quartile, median, upper quartile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quartiles {
    pub q1: BigRational,
    pub q2: BigRational,
    pub q3: BigRational,
}

/// Quartiles by the half-median method (ADR-022 §1). A single value is all three quartiles.
pub fn quartiles(data: &[BigRational]) -> Option<Quartiles> {
    let v = sorted(data);
    let n = v.len();
    let q2 = median_sorted(&v)?;
    if n == 1 {
        return Some(Quartiles {
            q1: q2.clone(),
            q3: q2.clone(),
            q2,
        });
    }
    let half = n / 2;
    let q1 = median_sorted(&v[..half])?;
    let q3 = median_sorted(&v[n - half..])?;
    Some(Quartiles { q1, q2, q3 })
}

/// Minimum, quartiles and maximum (the box-plot summary).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiveNumber {
    pub min: BigRational,
    pub q1: BigRational,
    pub median: BigRational,
    pub q3: BigRational,
    pub max: BigRational,
}

pub fn five_number(data: &[BigRational]) -> Option<FiveNumber> {
    let q = quartiles(data)?;
    let v = sorted(data);
    Some(FiveNumber {
        min: v.first()?.clone(),
        q1: q.q1,
        median: q.q2,
        q3: q.q3,
        max: v.last()?.clone(),
    })
}

/// Range ("terjedelem"): maximum − minimum.
pub fn range(data: &[BigRational]) -> Option<BigRational> {
    let v = sorted(data);
    Some(v.last()?.clone() - v.first()?.clone())
}

/// Interquartile range ("félterjedelem"): Q3 − Q1.
pub fn iqr(data: &[BigRational]) -> Option<BigRational> {
    let q = quartiles(data)?;
    Some(q.q3 - q.q1)
}

/// Distinct values with their frequencies, in increasing value order ("gyakorisági táblázat").
pub fn frequency_table(data: &[BigRational]) -> Vec<(BigRational, usize)> {
    let mut out: Vec<(BigRational, usize)> = Vec::new();
    for x in sorted(data) {
        match out.last_mut() {
            Some((v, c)) if *v == x => *c += 1,
            _ => out.push((x, 1)),
        }
    }
    out
}

/// Distinct values with their relative frequencies (exact fractions summing to 1).
pub fn relative_frequencies(data: &[BigRational]) -> Vec<(BigRational, BigRational)> {
    let n = count(data.len());
    frequency_table(data)
        .into_iter()
        .map(|(v, c)| (v, count(c) / n.clone()))
        .collect()
}

/// Mode(s) ("módusz"), in increasing order. Empty when every value occurs equally often and there are at least two
/// distinct values.
pub fn modes(data: &[BigRational]) -> Vec<BigRational> {
    let table = frequency_table(data);
    let Some(top) = table.iter().map(|(_, c)| *c).max() else {
        return Vec::new();
    };
    if table.len() > 1 && table.iter().all(|(_, c)| *c == top) {
        return Vec::new();
    }
    table
        .into_iter()
        .filter(|(_, c)| *c == top)
        .map(|(v, _)| v)
        .collect()
}

/// Population variance (mean of squared deviations; divide by n).
pub fn population_variance(data: &[BigRational]) -> Option<BigRational> {
    let m = mean(data)?;
    let ss: BigRational = data.iter().map(|x| (x - &m) * (x - &m)).sum();
    Some(ss / count(data.len()))
}

/// Population standard deviation ("szórás"): exact when the variance is a perfect square, otherwise `f64`.
#[derive(Debug, Clone, PartialEq)]
pub struct StdDev {
    pub variance: BigRational,
    pub exact: Option<BigRational>,
    pub value: f64,
}

pub fn population_sd(data: &[BigRational]) -> Option<StdDev> {
    let variance = population_variance(data)?;
    let exact = exact_root(&variance, 2);
    let value = match &exact {
        Some(e) => rat_to_f64(e),
        None => rat_to_f64(&variance).sqrt(),
    };
    Some(StdDev {
        variance,
        exact,
        value,
    })
}

/// Pie-chart central angles in degrees for non-negative values with a positive sum (exact).
pub fn pie_angles(values: &[BigRational]) -> Option<Vec<BigRational>> {
    if values.iter().any(Signed::is_negative) {
        return None;
    }
    let sum: BigRational = values.iter().cloned().sum();
    if sum.is_zero() {
        return None;
    }
    Some(values.iter().map(|v| v * count(360) / sum.clone()).collect())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::eval::rat;

    fn q(v: &[f64]) -> Vec<BigRational> {
        from_f64_slice(v).unwrap()
    }

    #[test]
    fn quartiles_even_count_2024_minta_item_9() {
        // 2024 középszintű minta, 9. feladat: 1, 1, 2, 2, 3, 3, 3, 5 → Q1 = 1,5; Q3 = 3.
        let qs = quartiles(&q(&[1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 3.0, 5.0])).unwrap();
        assert_eq!(qs.q1, rat(3, 2));
        assert_eq!(qs.q2, rat(5, 2));
        assert_eq!(qs.q3, rat(3, 1));
    }

    /// Official answers from published scoring guides (javítási-értékelési útmutató), ADR-022 §1.
    #[test]
    fn quartiles_match_the_official_scoring_guides() {
        let five = |v: &[f64]| {
            let f = five_number(&q(v)).unwrap();
            (f.min, f.q1, f.median, f.q3, f.max)
        };
        let r = |n: i64| rat(n, 1);
        // 2025. május, középszint, 8.: 14 lakás ára (millió Ft) → 50; 55; 75; 110; 145.
        // (Interpolating methods give a different Q3, e.g. 105 or 111,25.)
        let flats = [
            50.0, 50.0, 55.0, 55.0, 55.0, 70.0, 70.0, 80.0, 80.0, 90.0, 110.0, 115.0, 130.0, 145.0,
        ];
        assert_eq!(five(&flats), (r(50), r(55), r(75), r(110), r(145)));
        // 2025. október, középszint, 15. a): 14 lány magassága (cm) → 153; 162; 168; 174; 177.
        let heights = [
            153.0, 156.0, 160.0, 162.0, 162.0, 164.0, 167.0, 169.0, 169.0, 172.0, 174.0, 174.0, 175.0, 177.0,
        ];
        assert_eq!(five(&heights), (r(153), r(162), r(168), r(174), r(177)));
        // 2024. október, középszint, 17. d): 32 csapat pontszáma gyakorisági táblázatból → 0; 3; 4; 6; 7.
        let freq = [
            (0.0, 2),
            (1.0, 3),
            (3.0, 4),
            (4.0, 10),
            (5.0, 2),
            (6.0, 8),
            (7.0, 3),
        ];
        let points: Vec<f64> = freq
            .iter()
            .flat_map(|&(x, k)| std::iter::repeat_n(x, k))
            .collect();
        assert_eq!(points.len(), 32);
        assert_eq!(five(&points), (r(0), r(3), r(4), r(6), r(7)));
    }

    #[test]
    fn quartiles_odd_count_excludes_the_median() {
        let qs = quartiles(&q(&[7.0, 1.0, 3.0, 5.0, 2.0, 6.0, 4.0])).unwrap();
        assert_eq!((qs.q1, qs.q2, qs.q3), (rat(2, 1), rat(4, 1), rat(6, 1)));
        let qs = quartiles(&q(&[1.0, 2.0, 3.0, 4.0, 5.0])).unwrap();
        assert_eq!((qs.q1, qs.q3), (rat(3, 2), rat(9, 2)));
        let one = quartiles(&q(&[4.0])).unwrap();
        assert_eq!((one.q1, one.q3), (rat(4, 1), rat(4, 1)));
        assert!(quartiles(&[]).is_none());
    }

    #[test]
    fn mean_median_range_iqr_exact_decimals() {
        let d = q(&[0.1, 0.2, 0.3]);
        assert_eq!(mean(&d).unwrap(), rat(1, 5));
        assert_eq!(median(&q(&[3.0, 1.0, 2.0, 10.0])).unwrap(), rat(5, 2));
        assert_eq!(range(&q(&[3.0, -1.5, 2.0])).unwrap(), rat(9, 2));
        assert_eq!(iqr(&q(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0])).unwrap(), rat(4, 1));
    }

    #[test]
    fn modes_follow_the_school_rule() {
        assert_eq!(
            modes(&q(&[1.0, 2.0, 2.0, 3.0, 3.0, 4.0])),
            vec![rat(2, 1), rat(3, 1)]
        );
        assert!(modes(&q(&[1.0, 2.0, 3.0])).is_empty());
        assert!(modes(&q(&[1.0, 1.0, 2.0, 2.0])).is_empty());
        assert_eq!(modes(&q(&[5.0, 5.0])), vec![rat(5, 1)]);
        assert!(modes(&[]).is_empty());
    }

    #[test]
    fn population_standard_deviation() {
        let sd = population_sd(&q(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0])).unwrap();
        assert_eq!(sd.variance, rat(4, 1));
        assert_eq!(sd.exact, Some(rat(2, 1)));
        let sd = population_sd(&q(&[1.0, 2.0, 3.0, 4.0])).unwrap();
        assert_eq!(sd.variance, rat(5, 4));
        assert!(sd.exact.is_none());
        assert!((sd.value - 1.118_034).abs() < 1e-6);
    }

    #[test]
    fn frequencies_and_pie_angles() {
        let d = q(&[3.0, 1.0, 3.0, 2.0]);
        assert_eq!(
            frequency_table(&d),
            vec![(rat(1, 1), 1), (rat(2, 1), 1), (rat(3, 1), 2)]
        );
        let rel: BigRational = relative_frequencies(&d).into_iter().map(|(_, r)| r).sum();
        assert_eq!(rel, rat(1, 1));
        assert_eq!(
            pie_angles(&q(&[1.0, 1.0, 2.0])).unwrap(),
            vec![rat(90, 1), rat(90, 1), rat(180, 1)]
        );
        assert!(pie_angles(&q(&[0.0, 0.0])).is_none());
        assert!(pie_angles(&q(&[1.0, -1.0])).is_none());
        assert!(from_f64(f64::NAN).is_none());
    }
}
