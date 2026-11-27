//! The one grid every shared plane is cut on: the web's "slippy" tiles (z/x/y on the spherical Mercator square).
//! A window never names a product; the tiles it touches do, so two scenarios over the same ground share bytes.

use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tile { pub z: u32, pub x: u32, pub y: u32 }

/// A window as the manifests write it: south, north, west, east in degrees.
#[derive(Clone, Copy, Debug)]
pub struct Window { pub lat_s: f64, pub lat_n: f64, pub lon_w: f64, pub lon_e: f64 }

impl Window {
    pub fn from(v: &[f64]) -> Result<Window, String> {
        if v.len() != 4 { return Err("a window is [lat_s, lat_n, lon_w, lon_e]".into()); }
        let w = Window { lat_s: v[0], lat_n: v[1], lon_w: v[2], lon_e: v[3] };
        if !(w.lat_s < w.lat_n && w.lon_w < w.lon_e && w.lat_s > -85.0 && w.lat_n < 85.0) { return Err(format!("not a window: {v:?}")); }
        Ok(w)
    }
}

pub fn tile_at(z: u32, lon: f64, lat: f64) -> Tile {
    let n = (1u64 << z) as f64;
    let x = ((lon + 180.0) / 360.0 * n).floor();
    let r = lat.to_radians();
    let y = ((1.0 - (r.tan() + 1.0 / r.cos()).ln() / PI) / 2.0 * n).floor();
    Tile { z, x: x.clamp(0.0, n - 1.0) as u32, y: y.clamp(0.0, n - 1.0) as u32 }
}

impl Tile {
    /// West, south, east, north in degrees.
    pub fn bbox(&self) -> [f64; 4] {
        let n = (1u64 << self.z) as f64;
        let lon = |x: f64| x / n * 360.0 - 180.0;
        let lat = |y: f64| (PI * (1.0 - 2.0 * y / n)).sinh().atan().to_degrees();
        [lon(self.x as f64), lat(self.y as f64 + 1.0), lon(self.x as f64 + 1.0), lat(self.y as f64)]
    }
}

/// Every tile at zoom `z` that a window touches, in row order.
pub fn tiles_of(z: u32, w: &Window) -> Vec<Tile> {
    let a = tile_at(z, w.lon_w, w.lat_n);
    let b = tile_at(z, w.lon_e - 1e-9, w.lat_s + 1e-9);
    let mut out = Vec::new();
    for y in a.y..=b.y { for x in a.x..=b.x { out.push(Tile { z, x, y }); } }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_known_tile() {
        // the tile holding the Greenwich observatory at zoom 13, from the OpenStreetMap wiki's formula
        let t = tile_at(13, -0.0015, 51.4778);
        assert_eq!((t.x, t.y), (4095, 2725));
        let b = t.bbox();
        assert!(b[0] <= -0.0015 && -0.0015 < b[2] && b[1] <= 51.4778 && 51.4778 < b[3]);
    }
    #[test]
    fn a_window_is_covered_and_a_point_has_one_tile() {
        let w = Window::from(&[34.0, 34.16, -118.72, -118.46]).unwrap();
        let ts = tiles_of(13, &w);
        let (a, b) = (ts[0].bbox(), ts[ts.len() - 1].bbox());
        assert!(a[0] <= w.lon_w && a[3] >= w.lat_n && b[2] >= w.lon_e && b[1] <= w.lat_s);
        let t = tile_at(13, -118.6, 34.1);
        assert_eq!(ts.iter().filter(|x| **x == t).count(), 1);
    }
}

/// The Bing-style key of a tile, which some datasets are filed under.
pub fn quadkey(t: &Tile) -> String {
    (1..=t.z).rev().map(|i| { let m = 1u32 << (i - 1); char::from(b'0' + ((t.x & m != 0) as u8) + 2 * ((t.y & m != 0) as u8)) }).collect()
}
impl Window {
    /// West, south, east, north: the order GeoJSON and STAC write a box in.
    pub fn bbox(&self) -> [f64; 4] { [self.lon_w, self.lat_s, self.lon_e, self.lat_n] }
    pub fn holds(&self, lon: f64, lat: f64) -> bool { lon >= self.lon_w && lon <= self.lon_e && lat >= self.lat_s && lat <= self.lat_n }
}
#[cfg(test)]
mod more { use super::*; #[test] fn a_quadkey() { assert_eq!(quadkey(&Tile { z: 3, x: 3, y: 5 }), "213"); } }
