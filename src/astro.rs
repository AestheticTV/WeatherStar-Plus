//! Sunrise/sunset and moon phases for the Almanac page, computed locally.

use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};

fn jd_to_utc(jd: f64) -> DateTime<Utc> {
    let secs = (jd - 2440587.5) * 86400.0;
    Utc.timestamp_opt(secs.floor() as i64, 0).single().unwrap_or_else(Utc::now)
}

/// Sunrise and sunset (UTC) for a calendar date at a place; None in polar day/night.
pub fn sun_times(date: NaiveDate, lat: f64, lon: f64) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    let noon = Utc.with_ymd_and_hms(date.year(), date.month(), date.day(), 12, 0, 0).single()?;
    let jd = noon.timestamp() as f64 / 86400.0 + 2440587.5;
    let n = (jd - 2451545.0 + 0.0008).round();
    let j_star = n - lon / 360.0;
    let m = (357.5291 + 0.98560028 * j_star).rem_euclid(360.0);
    let mr = m.to_radians();
    let c = 1.9148 * mr.sin() + 0.02 * (2.0 * mr).sin() + 0.0003 * (3.0 * mr).sin();
    let lambda = (m + c + 180.0 + 102.9372).rem_euclid(360.0).to_radians();
    let transit = 2451545.0 + j_star + 0.0053 * mr.sin() - 0.0069 * (2.0 * lambda).sin();
    let decl = (lambda.sin() * 23.4397f64.to_radians().sin()).asin();
    let phi = lat.to_radians();
    let cos_w = ((-0.833f64).to_radians().sin() - phi.sin() * decl.sin()) / (phi.cos() * decl.cos());
    if !(-1.0..=1.0).contains(&cos_w) {
        return None;
    }
    let w = cos_w.acos().to_degrees();
    Some((jd_to_utc(transit - w / 360.0), jd_to_utc(transit + w / 360.0)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    New,
    First,
    Full,
    Last,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::New => "New",
            Phase::First => "First",
            Phase::Full => "Full",
            Phase::Last => "Last",
        }
    }
}

/// Moment of a lunar phase (Meeus, Astronomical Algorithms ch. 49, main terms).
fn phase_jd(k: f64) -> f64 {
    let t = k / 1236.85;
    let e = 1.0 - 0.002516 * t;
    let jde = 2451550.09766 + 29.530588861 * k + 0.00015437 * t * t;
    let d = |x: f64| x.rem_euclid(360.0).to_radians();
    let m = d(2.5534 + 29.10535670 * k);
    let mp = d(201.5643 + 385.81693528 * k);
    let f = d(160.7108 + 390.67050284 * k);
    let frac = k - k.floor();
    let corr = if frac < 0.01 {
        -0.40720 * mp.sin() + 0.17241 * e * m.sin() + 0.01608 * (2.0 * mp).sin() + 0.01039 * (2.0 * f).sin()
            + 0.00739 * e * (mp - m).sin() - 0.00514 * e * (mp + m).sin() + 0.00208 * e * e * (2.0 * m).sin()
    } else if (frac - 0.5).abs() < 0.01 {
        -0.40614 * mp.sin() + 0.17302 * e * m.sin() + 0.01614 * (2.0 * mp).sin() + 0.01043 * (2.0 * f).sin()
            + 0.00734 * e * (mp - m).sin() - 0.00515 * e * (mp + m).sin() + 0.00209 * e * e * (2.0 * m).sin()
    } else {
        let c = -0.62801 * mp.sin() + 0.17172 * e * m.sin() - 0.01183 * e * (mp + m).sin()
            + 0.00862 * (2.0 * mp).sin() + 0.00804 * (2.0 * f).sin() + 0.00454 * e * (mp - m).sin()
            + 0.00204 * e * e * (2.0 * m).sin();
        let w = 0.00306 - 0.00038 * e * m.cos() + 0.00026 * mp.cos() - 0.00002 * (mp - m).cos()
            + 0.00002 * (mp + m).cos() + 0.00002 * (2.0 * f).cos();
        if frac < 0.5 { c + w } else { c - w }
    };
    jde + corr
}

/// The next four moon phases after `now`.
pub fn next_phases(now: DateTime<Utc>) -> Vec<(Phase, DateTime<Utc>)> {
    let year = now.year() as f64 + now.ordinal() as f64 / 365.25;
    let mut k = ((year - 2000.0) * 12.3685).floor() - 1.0;
    let mut out = Vec::new();
    while out.len() < 4 {
        for (q, p) in [(0.0, Phase::New), (0.25, Phase::First), (0.5, Phase::Full), (0.75, Phase::Last)] {
            let t = jd_to_utc(phase_jd(k + q));
            if t > now && out.len() < 4 {
                out.push((p, t));
            }
        }
        k += 1.0;
    }
    out
}
