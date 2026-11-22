//! The original's city database (DB/Cities) and a short list of well-known
//! cities used to pick regional and travel cities automatically.

use crate::config::Place;

#[derive(Clone, Debug)]
pub struct City {
    pub name: String,
    pub country: String,
    pub state: String,
    pub zip: String,
    pub lat: f64,
    pub lon: f64,
}

impl City {
    pub fn place(&self) -> Place {
        Place { name: self.name.clone(), state: self.state.clone(), lat: self.lat, lon: self.lon }
    }
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn u64(&mut self) -> Option<u64> {
        let v = u64::from_le_bytes(self.b.get(self.i..self.i + 8)?.try_into().ok()?);
        self.i += 8;
        Some(v)
    }
    fn f32(&mut self) -> Option<f32> {
        let v = f32::from_le_bytes(self.b.get(self.i..self.i + 4)?.try_into().ok()?);
        self.i += 4;
        Some(v)
    }
    fn string(&mut self) -> Option<String> {
        let n = self.u64()? as usize;
        if n > 256 {
            return None;
        }
        let s = self.b.get(self.i..self.i + n)?;
        self.i += n;
        Some(String::from_utf8_lossy(s).trim_start_matches('\u{feff}').to_string())
    }
}

/// Layout: a 1-byte tag, a u64 count, 4 bytes of class information, then per
/// city four length-prefixed strings (name, country, state, ZIP) and two f32s
/// (longitude, latitude).
pub fn parse(b: &[u8]) -> Vec<City> {
    let mut r = Reader { b, i: 1 };
    let Some(count) = r.u64() else { return Vec::new() };
    r.i += 4;
    let mut out = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let rec = (|| {
            let name = r.string()?;
            let country = r.string()?;
            let state = r.string()?;
            let zip = r.string()?;
            let lon = r.f32()? as f64;
            let lat = r.f32()? as f64;
            Some(City { name, country, state, zip, lat, lon })
        })();
        match rec {
            Some(c) => out.push(c),
            None => break,
        }
    }
    out
}

pub fn search<'a>(cities: &'a [City], query: &str, limit: usize) -> Vec<&'a City> {
    let q = query.trim().to_lowercase();
    if q.len() < 2 {
        return Vec::new();
    }
    let (name_q, state_q) = match q.split_once(',') {
        Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
        None => (q.clone(), String::new()),
    };
    let mut hits: Vec<(u8, &City)> = cities
        .iter()
        .filter_map(|c| {
            if c.zip.starts_with(&q) {
                return Some((0, c));
            }
            let n = c.name.to_lowercase();
            if !state_q.is_empty() && !c.state.to_lowercase().starts_with(&state_q) {
                return None;
            }
            if n == name_q {
                Some((1, c))
            } else if n.starts_with(&name_q) {
                Some((2, c))
            } else if n.contains(&name_q) {
                Some((3, c))
            } else {
                None
            }
        })
        .collect();
    hits.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.name.cmp(&b.1.name)).then(a.1.state.cmp(&b.1.state)));
    hits.dedup_by(|a, b| a.1.name == b.1.name && a.1.state == b.1.state);
    hits.into_iter().take(limit).map(|h| h.1).collect()
}

/// Well-known cities (name, state, latitude, longitude).
pub const NOTABLE: &[(&str, &str, f64, f64)] = &[
    ("Seattle", "WA", 47.61, -122.33), ("Spokane", "WA", 47.66, -117.43), ("Portland", "OR", 45.52, -122.68),
    ("Eugene", "OR", 44.05, -123.09), ("Medford", "OR", 42.33, -122.87), ("Bend", "OR", 44.06, -121.31),
    ("Boise", "ID", 43.62, -116.21), ("Pocatello", "ID", 42.87, -112.45), ("San Francisco", "CA", 37.77, -122.42),
    ("Sacramento", "CA", 38.58, -121.49), ("Fresno", "CA", 36.74, -119.79), ("Los Angeles", "CA", 34.05, -118.24),
    ("San Diego", "CA", 32.72, -117.16), ("Redding", "CA", 40.59, -122.39), ("Eureka", "CA", 40.80, -124.16),
    ("Bakersfield", "CA", 35.37, -119.02), ("Reno", "NV", 39.53, -119.81), ("Las Vegas", "NV", 36.17, -115.14),
    ("Elko", "NV", 40.83, -115.76), ("Phoenix", "AZ", 33.45, -112.07), ("Tucson", "AZ", 32.22, -110.97),
    ("Flagstaff", "AZ", 35.20, -111.65), ("Salt Lake City", "UT", 40.76, -111.89), ("St. George", "UT", 37.10, -113.58),
    ("Denver", "CO", 39.74, -104.99), ("Grand Junction", "CO", 39.06, -108.55), ("Pueblo", "CO", 38.25, -104.61),
    ("Albuquerque", "NM", 35.08, -106.65), ("Roswell", "NM", 33.39, -104.52), ("El Paso", "TX", 31.76, -106.49),
    ("Cheyenne", "WY", 41.14, -104.82), ("Casper", "WY", 42.87, -106.31), ("Billings", "MT", 45.78, -108.50),
    ("Great Falls", "MT", 47.50, -111.30), ("Missoula", "MT", 46.87, -113.99), ("Bismarck", "ND", 46.81, -100.78),
    ("Fargo", "ND", 46.88, -96.79), ("Minot", "ND", 48.23, -101.30), ("Rapid City", "SD", 44.08, -103.23),
    ("Sioux Falls", "SD", 43.55, -96.73), ("Omaha", "NE", 41.26, -95.93), ("North Platte", "NE", 41.12, -100.77),
    ("Wichita", "KS", 37.69, -97.34), ("Dodge City", "KS", 37.75, -100.02), ("Topeka", "KS", 39.05, -95.68),
    ("Oklahoma City", "OK", 35.47, -97.52), ("Tulsa", "OK", 36.15, -95.99), ("Dallas", "TX", 32.78, -96.80),
    ("Houston", "TX", 29.76, -95.37), ("San Antonio", "TX", 29.42, -98.49), ("Austin", "TX", 30.27, -97.74),
    ("Amarillo", "TX", 35.22, -101.83), ("Lubbock", "TX", 33.58, -101.86), ("Midland", "TX", 31.99, -102.08),
    ("Corpus Christi", "TX", 27.80, -97.40), ("Brownsville", "TX", 25.90, -97.50), ("Abilene", "TX", 32.45, -99.73),
    ("Minneapolis", "MN", 44.98, -93.27), ("Duluth", "MN", 46.79, -92.10), ("Des Moines", "IA", 41.59, -93.62),
    ("Cedar Rapids", "IA", 41.98, -91.67), ("Kansas City", "MO", 39.10, -94.58), ("St. Louis", "MO", 38.63, -90.20),
    ("Springfield", "MO", 37.21, -93.29), ("Little Rock", "AR", 34.75, -92.29), ("Shreveport", "LA", 32.53, -93.75),
    ("New Orleans", "LA", 29.95, -90.07), ("Lake Charles", "LA", 30.23, -93.22), ("Jackson", "MS", 32.30, -90.18),
    ("Memphis", "TN", 35.15, -90.05), ("Nashville", "TN", 36.16, -86.78), ("Knoxville", "TN", 35.96, -83.92),
    ("Chicago", "IL", 41.88, -87.63), ("Springfield", "IL", 39.80, -89.64), ("Milwaukee", "WI", 43.04, -87.91),
    ("Green Bay", "WI", 44.51, -88.02), ("La Crosse", "WI", 43.80, -91.24), ("Detroit", "MI", 42.33, -83.05),
    ("Grand Rapids", "MI", 42.96, -85.67), ("Marquette", "MI", 46.54, -87.40), ("Traverse City", "MI", 44.76, -85.62),
    ("Indianapolis", "IN", 39.77, -86.16), ("Evansville", "IN", 37.97, -87.57), ("Louisville", "KY", 38.25, -85.76),
    ("Lexington", "KY", 38.04, -84.50), ("Columbus", "OH", 39.96, -83.00), ("Cleveland", "OH", 41.50, -81.69),
    ("Cincinnati", "OH", 39.10, -84.51), ("Pittsburgh", "PA", 40.44, -80.00), ("Philadelphia", "PA", 39.95, -75.17),
    ("Harrisburg", "PA", 40.27, -76.88), ("Erie", "PA", 42.13, -80.09), ("Buffalo", "NY", 42.89, -78.88),
    ("Albany", "NY", 42.65, -73.76), ("Syracuse", "NY", 43.05, -76.15), ("New York", "NY", 40.71, -74.01),
    ("Boston", "MA", 42.36, -71.06), ("Hartford", "CT", 41.76, -72.69), ("Providence", "RI", 41.82, -71.41),
    ("Burlington", "VT", 44.48, -73.21), ("Concord", "NH", 43.21, -71.54), ("Portland", "ME", 43.66, -70.26),
    ("Bangor", "ME", 44.80, -68.77), ("Caribou", "ME", 46.86, -68.01), ("Baltimore", "MD", 39.29, -76.61),
    ("Washington", "DC", 38.91, -77.04), ("Richmond", "VA", 37.54, -77.44), ("Norfolk", "VA", 36.85, -76.29),
    ("Roanoke", "VA", 37.27, -79.94), ("Charleston", "WV", 38.35, -81.63), ("Raleigh", "NC", 35.78, -78.64),
    ("Charlotte", "NC", 35.23, -80.84), ("Asheville", "NC", 35.60, -82.55), ("Wilmington", "NC", 34.23, -77.94),
    ("Columbia", "SC", 34.00, -81.03), ("Charleston", "SC", 32.78, -79.93), ("Atlanta", "GA", 33.75, -84.39),
    ("Savannah", "GA", 32.08, -81.09), ("Macon", "GA", 32.84, -83.63), ("Birmingham", "AL", 33.52, -86.80),
    ("Mobile", "AL", 30.69, -88.04), ("Montgomery", "AL", 32.38, -86.30), ("Jacksonville", "FL", 30.33, -81.66),
    ("Tallahassee", "FL", 30.44, -84.28), ("Orlando", "FL", 28.54, -81.38), ("Tampa", "FL", 27.95, -82.46),
    ("Miami", "FL", 25.76, -80.19), ("Key West", "FL", 24.56, -81.78), ("Pensacola", "FL", 30.42, -87.22),
];

/// Default travel cities, the 4000's nationwide list.
pub const TRAVEL_DEFAULT: &[&str] = &[
    "Atlanta", "Boston", "Chicago", "Dallas", "Denver", "Detroit", "Houston", "Las Vegas", "Los Angeles",
    "Miami", "Minneapolis", "New York", "Orlando", "Phoenix", "St. Louis", "San Francisco", "Seattle", "Washington",
];

pub fn notable_places() -> Vec<Place> {
    NOTABLE.iter().map(|(n, s, la, lo)| Place { name: n.to_string(), state: s.to_string(), lat: *la, lon: *lo }).collect()
}

pub fn travel_defaults() -> Vec<Place> {
    TRAVEL_DEFAULT
        .iter()
        .filter_map(|t| notable_places().into_iter().find(|p| p.name == *t))
        .collect()
}
