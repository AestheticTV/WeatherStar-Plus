//! The two tiled maps in the resource pack and how latitude/longitude land on
//! them (see MECHANICS.md, "Maps").

#[derive(Clone, Copy, PartialEq)]
pub enum Projection {
    /// x = x0 + kx * lon, y = y0 - ky * lat (degrees).
    Flat { x0: f64, kx: f64, y0: f64, ky: f64 },
    /// x = kx * (lon - lon0), y = y0 - ky * ln(tan(pi/4 + lat/2)).
    Mercator { lon0: f64, kx: f64, y0: f64, ky: f64 },
}

#[derive(Clone, Copy)]
pub struct Atlas {
    pub prefix: &'static str,
    pub overlay: Option<&'static str>,
    pub cols: usize,
    pub rows: usize,
    pub tile_w: f64,
    pub tile_h: f64,
    pub proj: Projection,
}

pub const RADAR: Atlas = Atlas {
    prefix: "Radar/RadarMapBG_",
    overlay: Some("Radar/RadarMapOverlay_"),
    cols: 11,
    rows: 9,
    tile_w: 676.0,
    tile_h: 494.0,
    proj: Projection::Flat { x0: 14751.0, kx: 115.56, y0: 7669.5, ky: 148.3 },
};

pub const REGIONAL: Atlas = Atlas {
    prefix: "Regional/map",
    overlay: None,
    cols: 6,
    rows: 5,
    tile_w: 800.0,
    tile_h: 600.0,
    proj: Projection::Mercator { lon0: -137.55, kx: 57.35, y0: 3846.4, ky: 3164.6 },
};

impl Atlas {
    pub fn width(&self) -> f64 {
        self.cols as f64 * self.tile_w
    }
    pub fn height(&self) -> f64 {
        self.rows as f64 * self.tile_h
    }

    pub fn to_px(&self, lat: f64, lon: f64) -> (f64, f64) {
        match self.proj {
            Projection::Flat { x0, kx, y0, ky } => (x0 + kx * lon, y0 - ky * lat),
            Projection::Mercator { lon0, kx, y0, ky } => {
                let m = (std::f64::consts::FRAC_PI_4 + lat.to_radians() / 2.0).tan().ln();
                (kx * (lon - lon0), y0 - ky * m)
            }
        }
    }

    pub fn to_latlon(&self, x: f64, y: f64) -> (f64, f64) {
        match self.proj {
            Projection::Flat { x0, kx, y0, ky } => ((y0 - y) / ky, (x - x0) / kx),
            Projection::Mercator { lon0, kx, y0, ky } => {
                let m = (y0 - y) / ky;
                ((2.0 * m.exp().atan() - std::f64::consts::FRAC_PI_2).to_degrees(), x / kx + lon0)
            }
        }
    }

    /// Top-left atlas pixel of a `w` x `h` view centred on a place, kept inside the map.
    pub fn view_origin(&self, lat: f64, lon: f64, w: f64, h: f64) -> (f64, f64) {
        let (x, y) = self.to_px(lat, lon);
        ((x - w / 2.0).clamp(0.0, self.width() - w), (y - h / 2.0).clamp(0.0, self.height() - h))
    }

    /// Tiles touching a view: (tile index, tile left, tile top) in atlas pixels.
    pub fn tiles_in(&self, x: f64, y: f64, w: f64, h: f64) -> Vec<(usize, f64, f64)> {
        let mut v = Vec::new();
        let c0 = (x / self.tile_w).floor().max(0.0) as usize;
        let c1 = (((x + w) / self.tile_w).ceil() as usize).min(self.cols);
        let r0 = (y / self.tile_h).floor().max(0.0) as usize;
        let r1 = (((y + h) / self.tile_h).ceil() as usize).min(self.rows);
        for r in r0..r1 {
            for c in c0..c1 {
                v.push((r * self.cols + c, c as f64 * self.tile_w, r as f64 * self.tile_h));
            }
        }
        v
    }
}
