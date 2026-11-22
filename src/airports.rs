//! Airports for the Weatherscan airport packages: the FAA's National Airspace System status
//! (nasstatus.faa.gov/api/airport-events: ground stops, ground delays, arrival and departure
//! delays, closures) and each airport's own NWS observation station for its weather.

use crate::config::Place;
use crate::nws::Obs;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::collections::HashMap;

pub const FAA_EVENTS: &str = "https://nasstatus.faa.gov/api/airport-events";
/// The same feed relayed by WeatherSTAR Plus's own host (service mode), for the web version:
/// the FAA lets no web page read it directly.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub const RELAY: &str = "api/airport-events";

/// (IATA code, ICAO code = its NWS station, name as Weatherscan shows it, latitude, longitude).
pub type Airport = (&'static str, &'static str, &'static str, f64, f64);

/// The national list Weatherscan v1 and v2 page through, four at a time (their config airport.national).
pub const NATIONAL: [Airport; 16] = [
    ("LGA", "KLGA", "New York / LaGuardia", 40.7769, -73.8740),
    ("ORD", "KORD", "Chicago O'Hare Int'l", 41.9786, -87.9048),
    ("LAX", "KLAX", "Los Angeles Int'l", 33.9416, -118.4085),
    ("ATL", "KATL", "Atlanta International", 33.6367, -84.4281),
    ("DFW", "KDFW", "Dallas / Ft. Worth Int'l", 32.8998, -97.0403),
    ("DEN", "KDEN", "Denver International", 39.8617, -104.6731),
    ("BOS", "KBOS", "Boston / Logan Int'l", 42.3656, -71.0096),
    ("SLC", "KSLC", "Salt Lake City Int'l", 40.7884, -111.9778),
    ("MIA", "KMIA", "Miami International", 25.7959, -80.2870),
    ("PHX", "KPHX", "Phoenix / Sky Harbor", 33.4343, -112.0116),
    ("MSP", "KMSP", "Minneapolis - St. Paul", 44.8848, -93.2223),
    ("IAD", "KIAD", "Washington Dulles Int'l", 38.9531, -77.4565),
    ("SFO", "KSFO", "San Francisco Int'l", 37.6213, -122.3790),
    ("PHL", "KPHL", "Philadelphia Int'l", 39.8744, -75.2424),
    ("SEA", "KSEA", "Seattle - Tacoma Int'l", 47.4502, -122.3088),
    ("STL", "KSTL", "Lambert - St. Louis Int'l", 38.7487, -90.3700),
];

/// The national list Weatherscan Local shows, on two pages of four (its data.js nationalAirports).
pub const NATIONAL_LOCAL: [Airport; 8] = [
    ("LAX", "KLAX", "Los Angeles Intl.", 33.9422, -118.4036),
    ("DEN", "KDEN", "Denver Intl.", 39.8494, -104.6729),
    ("DFW", "KDFW", "Dallas/Ft. Worth", 32.8990, -97.0336),
    ("ORD", "KORD", "Chicago/O'Hare", 41.9803, -87.9090),
    ("ATL", "KATL", "Atlanta Intl.", 33.6324, -84.4333),
    ("JFK", "KJFK", "New York/JFK", 40.6446, -73.7797),
    ("SFO", "KSFO", "San Francisco Intl.", 37.6191, -122.3816),
    ("SEA", "KSEA", "Sea-Tac Intl.", 47.4484, -122.3086),
];

/// Airports with scheduled airline service, from which the two nearest to home are the "local"
/// ones (the sources ask weather.com for the nearest major airports; this list stands in for it).
const MAJOR: [Airport; 72] = [
    ("ABQ", "KABQ", "Albuquerque Int'l", 35.0402, -106.6090),
    ("ALB", "KALB", "Albany Int'l", 42.7483, -73.8017),
    ("ANC", "PANC", "Anchorage Int'l", 61.1743, -149.9963),
    ("ATL", "KATL", "Atlanta International", 33.6367, -84.4281),
    ("AUS", "KAUS", "Austin-Bergstrom Int'l", 30.1945, -97.6699),
    ("BDL", "KBDL", "Hartford / Bradley Int'l", 41.9389, -72.6832),
    ("BHM", "KBHM", "Birmingham Int'l", 33.5629, -86.7535),
    ("BNA", "KBNA", "Nashville Int'l", 36.1263, -86.6774),
    ("BOI", "KBOI", "Boise Air Terminal", 43.5644, -116.2228),
    ("BOS", "KBOS", "Boston / Logan Int'l", 42.3656, -71.0096),
    ("BUF", "KBUF", "Buffalo Niagara Int'l", 42.9405, -78.7322),
    ("BUR", "KBUR", "Burbank / Hollywood", 34.2007, -118.3585),
    ("BWI", "KBWI", "Baltimore / Washington Int'l", 39.1754, -76.6683),
    ("CHS", "KCHS", "Charleston Int'l", 32.8986, -80.0405),
    ("CLE", "KCLE", "Cleveland Hopkins Int'l", 41.4117, -81.8498),
    ("CLT", "KCLT", "Charlotte / Douglas Int'l", 35.2140, -80.9431),
    ("CMH", "KCMH", "Columbus Int'l", 39.9980, -82.8919),
    ("CVG", "KCVG", "Cincinnati / N. Kentucky", 39.0488, -84.6678),
    ("DAL", "KDAL", "Dallas Love Field", 32.8471, -96.8518),
    ("DCA", "KDCA", "Washington National", 38.8512, -77.0402),
    ("DEN", "KDEN", "Denver International", 39.8617, -104.6731),
    ("DFW", "KDFW", "Dallas / Ft. Worth Int'l", 32.8998, -97.0403),
    ("DSM", "KDSM", "Des Moines Int'l", 41.5340, -93.6631),
    ("DTW", "KDTW", "Detroit Metro Wayne Co.", 42.2162, -83.3554),
    ("ELP", "KELP", "El Paso Int'l", 31.8072, -106.3778),
    ("EWR", "KEWR", "Newark Liberty Int'l", 40.6895, -74.1745),
    ("FLL", "KFLL", "Ft. Lauderdale Int'l", 26.0742, -80.1506),
    ("GRR", "KGRR", "Grand Rapids / Ford Int'l", 42.8808, -85.5228),
    ("GSO", "KGSO", "Greensboro / Piedmont Triad", 36.0978, -79.9373),
    ("HNL", "PHNL", "Honolulu Int'l", 21.3187, -157.9225),
    ("HOU", "KHOU", "Houston Hobby", 29.6454, -95.2789),
    ("IAD", "KIAD", "Washington Dulles Int'l", 38.9531, -77.4565),
    ("IAH", "KIAH", "Houston Bush Int'l", 29.9902, -95.3368),
    ("IND", "KIND", "Indianapolis Int'l", 39.7173, -86.2944),
    ("JAX", "KJAX", "Jacksonville Int'l", 30.4941, -81.6879),
    ("JFK", "KJFK", "New York / JFK Int'l", 40.6413, -73.7781),
    ("LAS", "KLAS", "Las Vegas / Harry Reid Int'l", 36.0840, -115.1537),
    ("LAX", "KLAX", "Los Angeles Int'l", 33.9416, -118.4085),
    ("LGA", "KLGA", "New York / LaGuardia", 40.7769, -73.8740),
    ("LIT", "KLIT", "Little Rock National", 34.7294, -92.2243),
    ("MCI", "KMCI", "Kansas City Int'l", 39.2976, -94.7139),
    ("MCO", "KMCO", "Orlando International", 28.4312, -81.3081),
    ("MDW", "KMDW", "Chicago Midway", 41.7868, -87.7522),
    ("MEM", "KMEM", "Memphis International", 35.0424, -89.9767),
    ("MIA", "KMIA", "Miami International", 25.7959, -80.2870),
    ("MKE", "KMKE", "Milwaukee / Mitchell Int'l", 42.9472, -87.8966),
    ("MSN", "KMSN", "Madison / Dane County", 43.1399, -89.3375),
    ("MSP", "KMSP", "Minneapolis - St. Paul", 44.8848, -93.2223),
    ("MSY", "KMSY", "New Orleans Int'l", 29.9934, -90.2580),
    ("OAK", "KOAK", "Oakland International", 37.7126, -122.2197),
    ("OKC", "KOKC", "Oklahoma City / Will Rogers", 35.3931, -97.6007),
    ("OMA", "KOMA", "Omaha / Eppley Airfield", 41.3032, -95.8941),
    ("ONT", "KONT", "Ontario International", 34.0560, -117.6012),
    ("ORD", "KORD", "Chicago O'Hare Int'l", 41.9786, -87.9048),
    ("PBI", "KPBI", "Palm Beach International", 26.6832, -80.0956),
    ("PDX", "KPDX", "Portland International", 45.5898, -122.5951),
    ("PHL", "KPHL", "Philadelphia Int'l", 39.8744, -75.2424),
    ("PHX", "KPHX", "Phoenix / Sky Harbor", 33.4343, -112.0116),
    ("PIT", "KPIT", "Pittsburgh International", 40.4915, -80.2329),
    ("PVD", "KPVD", "Providence / T.F. Green", 41.7240, -71.4282),
    ("RDU", "KRDU", "Raleigh-Durham Int'l", 35.8801, -78.7880),
    ("RIC", "KRIC", "Richmond International", 37.5052, -77.3197),
    ("RNO", "KRNO", "Reno / Tahoe Int'l", 39.4991, -119.7681),
    ("ROC", "KROC", "Rochester International", 43.1189, -77.6724),
    ("RSW", "KRSW", "Ft. Myers / SW Florida", 26.5362, -81.7552),
    ("SAN", "KSAN", "San Diego / Lindbergh", 32.7338, -117.1933),
    ("SAT", "KSAT", "San Antonio Int'l", 29.5337, -98.4698),
    ("SEA", "KSEA", "Seattle - Tacoma Int'l", 47.4502, -122.3088),
    ("SFO", "KSFO", "San Francisco Int'l", 37.6213, -122.3790),
    ("SLC", "KSLC", "Salt Lake City Int'l", 40.7884, -111.9778),
    ("SMF", "KSMF", "Sacramento International", 38.6951, -121.5908),
    ("TPA", "KTPA", "Tampa International", 27.9772, -82.5311),
];

/// The two airports nearest home (within about 250 miles), nearest first.
pub fn nearest(home: &Place) -> Vec<Airport> {
    let miles = |a: &Airport| {
        let (la1, lo1, la2, lo2) = (home.lat.to_radians(), home.lon.to_radians(), a.3.to_radians(), a.4.to_radians());
        let h = ((la2 - la1) / 2.0).sin().powi(2) + la1.cos() * la2.cos() * ((lo2 - lo1) / 2.0).sin().powi(2);
        3958.8 * 2.0 * h.sqrt().asin()
    };
    let mut list: Vec<(f64, Airport)> = MAJOR.iter().map(|a| (miles(a), *a)).filter(|(d, _)| *d < 250.0).collect();
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    list.into_iter().take(2).map(|(_, a)| a).collect()
}

/// One airport's delays as the FAA reports them, worded as Weatherscan shows them.
#[derive(Clone, Debug, Default)]
pub struct Delays {
    /// "No Delay", "45 min", "1 hr 15 min" or "Closed".
    pub arrival: String,
    pub arrival_reason: String,
    pub departure: String,
    pub departure_reason: String,
}

impl Delays {
    pub fn none() -> Delays {
        Delays { arrival: "No Delay".into(), departure: "No Delay".into(), ..Default::default() }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AirportWx {
    pub iata: String,
    pub name: String,
    pub obs: Option<Obs>,
    pub delays: Delays,
}

/// Minutes from a number, or from text such as "1 hour and 15 minutes" or "45 minutes".
fn minutes(v: &Value) -> Option<f64> {
    if let Some(n) = v.as_f64() {
        return Some(n);
    }
    let s = v.as_str()?.to_lowercase();
    let mut total = 0.0;
    let mut last: Option<f64> = None;
    let mut found = false;
    for word in s.split(|c: char| !c.is_ascii_alphanumeric() && c != '.') {
        if let Ok(n) = word.parse::<f64>() {
            last = Some(n);
        } else if let Some(n) = last.take() {
            if word.starts_with("hour") || word.starts_with("hr") {
                total += n * 60.0;
                found = true;
            } else if word.starts_with("min") {
                total += n;
                found = true;
            }
        }
    }
    found.then_some(total)
}

/// "45 min", "1 hr", "1 hr 15 min" (the sources' formatMinutes).
pub fn format_minutes(m: f64) -> String {
    let m = m.round().max(0.0) as i64;
    match (m / 60, m % 60) {
        (0, min) => format!("{min} min"),
        (h, 0) => format!("{h} hr"),
        (h, min) => format!("{h} hr {min} min"),
    }
}

/// The longest delay a block reports: `averageDelay`/`avgDelay`, else the `max` of its range.
fn delay_of(block: &Value) -> Option<f64> {
    ["averageDelay", "avgDelay", "maxDelay"]
        .iter()
        .find_map(|k| minutes(&block[*k]))
        .or_else(|| minutes(&block["arrivalDeparture"]["max"]))
        .or_else(|| minutes(&block["arrivalDeparture"]["min"]))
}

fn reason_of(block: &Value) -> String {
    ["impactingCondition", "reason"].iter().find_map(|k| block[*k].as_str()).unwrap_or_default().trim().to_string()
}

/// Reads the FAA airport events into delays by IATA code (the sources' grabAirportDelays: a ground
/// stop counts as a departure delay until it ends; a closure makes departures "Closed").
pub fn parse_events(v: &Value, now: DateTime<Utc>) -> HashMap<String, Delays> {
    let mut out = HashMap::new();
    for e in v.as_array().map(|a| a.as_slice()).unwrap_or_default() {
        let Some(id) = e["airportId"].as_str() else { continue };
        let (mut arr, mut dep) = (0.0_f64, 0.0_f64);
        let (mut arr_reason, mut dep_reasons) = (String::new(), Vec::<String>::new());
        let gs = &e["groundStop"];
        if !gs.is_null() {
            let left = gs["endTime"].as_str().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|t| (t.with_timezone(&Utc) - now).num_minutes() as f64);
            dep = dep.max(left.unwrap_or(0.0));
            dep_reasons.push(reason_of(gs));
        }
        let gd = &e["groundDelay"];
        if !gd.is_null() {
            dep = dep.max(delay_of(gd).unwrap_or(0.0));
            dep_reasons.push(reason_of(gd));
        }
        let ad = &e["arrivalDelay"];
        if !ad.is_null() {
            arr = arr.max(delay_of(ad).unwrap_or(0.0));
            arr_reason = reason_of(ad);
        }
        let dd = &e["departureDelay"];
        if !dd.is_null() {
            dep = dep.max(delay_of(dd).unwrap_or(0.0));
            dep_reasons.push(reason_of(dd));
        }
        let closed = !e["airportClosure"].is_null();
        let word = |m: f64| if m >= 1.0 { format_minutes(m) } else { "No Delay".to_string() };
        dep_reasons.retain(|r| !r.is_empty());
        dep_reasons.dedup();
        out.insert(
            id.to_string(),
            Delays {
                arrival: word(arr),
                arrival_reason: arr_reason,
                departure: if closed { "Closed".into() } else { word(dep) },
                departure_reason: if closed { String::new() } else { dep_reasons.join(", ") },
            },
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_delays() {
        let now = DateTime::parse_from_rfc3339("2026-11-19T12:00:00Z").unwrap().with_timezone(&Utc);
        let v: Value = serde_json::from_str(
            r#"[{"airportId":"SFO","groundDelay":{"impactingCondition":"Low Ceilings","avgDelay":75},"groundStop":null,"airportClosure":null,"arrivalDelay":{"reason":"WX:Wind","arrivalDeparture":{"min":"16 minutes","max":"30 minutes"}},"departureDelay":null},
                {"airportId":"EWR","groundStop":{"impactingCondition":"Thunderstorms","endTime":"2026-11-19T12:45:00Z"},"groundDelay":null,"airportClosure":null,"arrivalDelay":null,"departureDelay":null},
                {"airportId":"PNS","groundStop":null,"groundDelay":null,"airportClosure":{"text":"closed"},"arrivalDelay":null,"departureDelay":null}]"#,
        )
        .unwrap();
        let d = parse_events(&v, now);
        assert_eq!(d["SFO"].departure, "1 hr 15 min");
        assert_eq!(d["SFO"].departure_reason, "Low Ceilings");
        assert_eq!(d["SFO"].arrival, "30 min");
        assert_eq!(d["EWR"].departure, "45 min");
        assert_eq!(d["PNS"].departure, "Closed");
        assert_eq!(minutes(&Value::from("1 hour and 15 minutes")), Some(75.0));
    }

    #[test]
    fn nearest_to_pittsburgh() {
        let home = Place { name: "Pittsburgh".into(), state: "PA".into(), lat: 40.44, lon: -80.0 };
        assert_eq!(nearest(&home)[0].0, "PIT");
    }
}

