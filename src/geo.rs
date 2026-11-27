//! Small geometry: where a point is, how big an outline is, and a plan-view picture of a product.

pub type P = (f64, f64); // lon, lat

pub fn middle(ring: &[P]) -> P {
    let n = ring.len().max(1) as f64;
    (ring.iter().map(|p| p.0).sum::<f64>() / n, ring.iter().map(|p| p.1).sum::<f64>() / n)
}
pub fn inside(p: P, ring: &[P]) -> bool {
    let (mut c, n) = (false, ring.len());
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 { c = !c; }
    }
    c
}
/// Degrees to metres on a flat sheet laid at one latitude; good to a part in a thousand over a town.
#[derive(Clone, Copy)]
pub struct Sheet { lon0: f64, lat0: f64, kx: f64, ky: f64 }
impl Sheet {
    pub fn at(lon0: f64, lat0: f64) -> Sheet { Sheet { lon0, lat0, kx: 111_320.0 * lat0.to_radians().cos(), ky: 110_574.0 } }
    pub fn m(&self, p: P) -> P { ((p.0 - self.lon0) * self.kx, (p.1 - self.lat0) * self.ky) }
    pub fn area_m2(&self, ring: &[P]) -> f64 {
        let n = ring.len();
        (0..n).map(|i| { let (a, b) = (self.m(ring[i]), self.m(ring[(i + 1) % n])); a.0 * b.1 - b.0 * a.1 }).sum::<f64>().abs() / 2.0
    }
}

/// A picture of a window from above, north up.
pub struct Canvas { pub w: usize, pub h: usize, px: Vec<u8>, bbox: [f64; 4] }
impl Canvas {
    pub fn new(bbox: [f64; 4], width: usize) -> Canvas {
        let aspect = (bbox[3] - bbox[1]) / ((bbox[2] - bbox[0]) * ((bbox[1] + bbox[3]) / 2.0).to_radians().cos());
        let h = ((width as f64 * aspect).round() as usize).clamp(64, 4096);
        let mut px = vec![0u8; width * h * 3];
        for c in px.chunks_exact_mut(3) { c.copy_from_slice(&[21, 23, 26]); }
        Canvas { w: width, h, px, bbox }
    }
    fn xy(&self, p: P) -> (f64, f64) {
        ((p.0 - self.bbox[0]) / (self.bbox[2] - self.bbox[0]) * self.w as f64, (self.bbox[3] - p.1) / (self.bbox[3] - self.bbox[1]) * self.h as f64)
    }
    fn set(&mut self, x: i64, y: i64, c: [u8; 3]) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h { let i = (y as usize * self.w + x as usize) * 3; self.px[i..i + 3].copy_from_slice(&c); }
    }
    pub fn fill(&mut self, ring: &[P], c: [u8; 3]) {
        let pts: Vec<(f64, f64)> = ring.iter().map(|p| self.xy(*p)).collect();
        let (lo, hi) = pts.iter().fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
        let n = pts.len();
        for y in (lo.floor().max(0.0) as i64)..=(hi.ceil().min(self.h as f64 - 1.0) as i64) {
            let yc = y as f64 + 0.5;
            let mut xs: Vec<f64> = (0..n).filter_map(|i| { let (a, b) = (pts[i], pts[(i + 1) % n]); if (a.1 > yc) != (b.1 > yc) { Some(a.0 + (yc - a.1) * (b.0 - a.0) / (b.1 - a.1)) } else { None } }).collect();
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            for pair in xs.chunks_exact(2) { for x in (pair[0].round() as i64)..=(pair[1].round() as i64 - 1).max(pair[0].round() as i64) { self.set(x, y, c); } }
        }
    }
    pub fn line(&mut self, pts: &[P], c: [u8; 3]) {
        for s in pts.windows(2) {
            let (a, b) = (self.xy(s[0]), self.xy(s[1]));
            let steps = ((b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil() as usize).clamp(1, 20000);
            for i in 0..=steps { let t = i as f64 / steps as f64; self.set((a.0 + (b.0 - a.0) * t) as i64, (a.1 + (b.1 - a.1) * t) as i64, c); }
        }
    }
    pub fn png(&self) -> Vec<u8> {
        use std::io::Write;
        let mut raw = Vec::with_capacity((self.w * 3 + 1) * self.h);
        for row in self.px.chunks_exact(self.w * 3) { raw.push(0); raw.extend_from_slice(row); }
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(9));
        z.write_all(&raw).unwrap();
        let idat = z.finish().unwrap();
        let mut out = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        let mut chunk = |kind: &[u8; 4], data: &[u8]| {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            let mut crc = flate2::Crc::new(); crc.update(kind); crc.update(data);
            out.extend_from_slice(kind); out.extend_from_slice(data); out.extend_from_slice(&crc.sum().to_be_bytes());
        };
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&(self.w as u32).to_be_bytes()); ihdr.extend_from_slice(&(self.h as u32).to_be_bytes()); ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        chunk(b"IHDR", &ihdr); chunk(b"IDAT", &idat); chunk(b"IEND", &[]);
        out
    }
}
/// Height in metres to a colour: dark blue at the ground through green to yellow at 30 m and above (viridis's stops).
pub fn ramp(h: f64) -> [u8; 3] {
    const S: [[f64; 3]; 5] = [[68.0, 1.0, 84.0], [59.0, 82.0, 139.0], [33.0, 145.0, 140.0], [94.0, 201.0, 98.0], [253.0, 231.0, 37.0]];
    let t = (h / 30.0).clamp(0.0, 1.0).sqrt() * 4.0;
    let (i, f) = ((t.floor() as usize).min(3), t - t.floor().min(3.0));
    [0, 1, 2].map(|k| (S[i][k] + (S[i + 1][k] - S[i][k]) * f) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_square() {
        let sq = [(0.0, 0.0), (0.001, 0.0), (0.001, 0.001), (0.0, 0.001)];
        assert!(inside((0.0005, 0.0005), &sq) && !inside((0.002, 0.0005), &sq));
        let a = Sheet::at(0.0, 0.0).area_m2(&sq);
        assert!((a - 111.32 * 110.574).abs() < 1.0, "{a}");
    }
    #[test]
    fn a_picture_is_a_png() {
        let mut c = Canvas::new([0.0, 0.0, 1.0, 1.0], 64);
        c.fill(&[(0.2, 0.2), (0.8, 0.2), (0.8, 0.8), (0.2, 0.8)], ramp(10.0));
        let p = c.png();
        assert_eq!(&p[1..4], b"PNG"); assert_eq!(&p[p.len() - 8..p.len() - 4], b"IEND");
    }
}
