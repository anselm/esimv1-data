//! The recipes: each turns one request from the products list into an item in the catalogue.
//! A recipe is the only place that knows a source's address and oddities; readers see planes and schemas.
//! Products are whole regions, one file for a place, so nothing has a seam.

use crate::geo::{inside, middle, ramp, Canvas, Sheet, P};
use crate::stac::{asset, item_json_path, AssetIn, Catalog, CollMeta, ItemIn};
use crate::store::{gunzip, gzip, sha256_hex, today, Store};
use crate::tile::{quadkey, tiles_of, Window};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::BufRead;

pub struct Place { pub title: String, pub window: Window }
pub struct Ctx<'a> { pub store: &'a Store, pub cat: &'a mut Catalog, pub places: &'a BTreeMap<String, Place>, pub refresh: bool, pub cache: std::path::PathBuf }

pub const RECIPES: &[(&str, &str)] = &[
    ("osm-buildings", "buildings/osm: OpenStreetMap building outlines for a place, with a height where one is tagged."),
    ("osm-roads", "roads/osm: every OpenStreetMap way tagged `highway` in a place."),
    ("osm-names", "names/osm: the named places of a window (city, town, suburb, neighbourhood, village, hamlet) as points, and for a small window its city limits as lines."),
    ("osm-water", "water/osm: the mapped rivers, streams, drains and ditches of a window as lines, with whether each runs in a culvert or tunnel."),
    ("osm-shore", "shore/osm: the coastline of a window and the works built on it (breakwaters, groynes, piers) as lines."),
    ("microsoft-buildings", "buildings/microsoft-ml: Microsoft's machine-drawn outlines for a place, with its height estimates where it has them."),
    ("arcgis-buildings", "buildings/<name>: a county's or city's surveyed outlines from an ArcGIS feature layer. Needs `name`, `url`, `title`, `license`; takes `where`, `id_field`, `height_field`, `height_unit`, `levels_field`, `oid_field`, `keep`, `public`."),
    ("arcgis-features", "<collection>: the features of an ArcGIS layer over a place's window, as the layer gives them, with the fields asked for. Needs `collection`, `url`, `title`, `description`, `source`, `license`; takes `where`, `keep` (fields), `id_field`, `oid_field`, `class_field` (counted, and colours the picture), `max_offset` (degrees, asks the server to generalise outlines), `as` (the file's name), `public`."),
    ("massing", "buildings/massing: one height for every outline of a place, taken from the best source held (survey, tag, levels, Microsoft, neighbours, a rule), each marked with where it came from. Takes `base`, the collection whose outlines to use (default buildings/osm), and `survey`, a collection whose heights to prefer."),
    ("file", "deposit one file as it is into `collection`, from a local path or an address. Needs `collection`, `title`, `description`, `from`, `source`, `license`; takes `date`, `as` (the file's name), `place`, and `held`, a copy already on this machine that was fetched from `from` on `date`."),
    ("upstream", "list files a third party already serves by range; nothing is copied. Needs `collection`, `title`, `description`, `url_template`, `source`, `license`."),
];

pub fn run(ctx: &mut Ctx, req: &Value) -> Result<String, String> {
    match need(req, "recipe")? {
        "osm-buildings" => osm_buildings(ctx, req),
        "osm-roads" => osm_roads(ctx, req),
        "osm-names" => osm_names(ctx, req),
        "osm-shore" => osm_shore(ctx, req),
        "osm-water" => osm_water(ctx, req),
        "microsoft-buildings" => microsoft_buildings(ctx, req),
        "arcgis-buildings" => arcgis_buildings(ctx, req),
        "arcgis-features" => arcgis_features(ctx, req),
        "massing" => massing(ctx, req),
        "file" => file(ctx, req),
        "upstream" => upstream(ctx, req),
        other => Err(format!("no recipe named {other}")),
    }
}

fn s<'a>(req: &'a Value, k: &str) -> Option<&'a str> { req.get(k).and_then(|v| v.as_str()) }
fn need<'a>(req: &'a Value, k: &str) -> Result<&'a str, String> { s(req, k).ok_or(format!("the request needs `{k}`")) }
fn strs(req: &Value, k: &str) -> Vec<String> { req.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() }
fn r5(x: f64) -> f64 { (x * 1e5).round() / 1e5 }
fn r1(x: f64) -> f64 { (x * 10.0).round() / 10.0 }
fn place<'a>(places: &'a BTreeMap<String, Place>, req: &'a Value) -> Result<(&'a str, &'a Place), String> {
    let id = need(req, "place")?;
    Ok((id, places.get(id).ok_or(format!("no place named {id} in the list"))?))
}
/// Is there nothing to do: the place already has an item of this collection over the same box (or one made today)?
fn held(ctx: &Ctx, coll: &str, place: &str, w: &Window) -> bool {
    match ctx.cat.latest(coll, place, None) {
        None => false,
        Some(i) => {
            let same_box = i["bbox"].as_array().map_or(false, |b| b.iter().zip(w.bbox()).all(|(a, b)| a.as_f64().map_or(false, |a| (a - b).abs() < 1e-9)));
            let made_today = i["properties"]["datetime"].as_str().map_or(false, |t| t.starts_with(&today()));
            made_today || (same_box && !ctx.refresh)
        }
    }
}
fn now() -> String { format!("{}T00:00:00Z", today()) }

// ---- buildings in memory and on disk ------------------------------------------------------------------------

#[derive(Clone)]
pub struct B { id: String, ring: Vec<P>, h: Option<f64>, from: Option<String>, levels: Option<f64>, kind: Option<String>, name: Option<String>, extra: Map<String, Value> }

fn closed(ring: &[P]) -> Value {
    let mut r: Vec<P> = ring.iter().map(|p| (r5(p.0), r5(p.1))).collect();
    r.dedup();
    if r.first() != r.last() { if let Some(f) = r.first().copied() { r.push(f); } }
    json!([r.iter().map(|p| json!([p.0, p.1])).collect::<Vec<_>>()])
}
fn building_feature(b: &B) -> Value {
    let mut p = json!({ "height_m": b.h.map(r1), "height_source": b.from, "levels": b.levels, "kind": b.kind, "name": b.name });
    for (k, v) in &b.extra { p[k] = v.clone(); }
    json!({ "type": "Feature", "id": b.id, "geometry": { "type": "Polygon", "coordinates": closed(&b.ring) }, "properties": p })
}
fn building_of(f: &Value) -> Option<B> {
    let ring: Vec<P> = f["geometry"]["coordinates"][0].as_array()?.iter().filter_map(|c| Some((c[0].as_f64()?, c[1].as_f64()?))).collect();
    let p = &f["properties"];
    let known = ["height_m", "height_source", "levels", "kind", "name"];
    Some(B { id: f["id"].as_str()?.to_string(), ring, h: p["height_m"].as_f64(), from: p["height_source"].as_str().map(String::from), levels: p["levels"].as_f64(),
        kind: p["kind"].as_str().map(String::from), name: p["name"].as_str().map(String::from),
        extra: p.as_object().map(|o| o.iter().filter(|(k, _)| !known.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default() })
}
/// A GeoJSON file, gzipped: features sorted by id, with a note of what it is at the top.
fn geojson(schema: &str, coll: &str, place: &str, w: &Window, licence: &str, attribution: &str, mut feats: Vec<Value>) -> Vec<u8> {
    feats.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    feats.dedup_by(|a, b| a["id"] == b["id"]);
    gzip(serde_json::to_string(&json!({ "type": "FeatureCollection", "name": format!("{coll}/{place}"), "bbox": w.bbox(),
        "esim": { "schema": schema, "collection": coll, "place": place, "date": today(), "licence": licence, "attribution": attribution },
        "features": feats })).unwrap().as_bytes())
}
fn read_buildings(ctx: &Ctx, item: &Value) -> Result<Vec<B>, String> {
    let (path, sha) = asset(item, "data").ok_or("the item has no data file")?;
    let gz = ctx.store.get(&path)?.ok_or(format!("{path}: listed, and its bytes are not in this store"))?;
    if sha256_hex(&gz) != sha { return Err(format!("{path}: the bytes do not match the item's checksum")); }
    let v: Value = serde_json::from_slice(&gunzip(&gz)?).map_err(|e| format!("{path}: {e}"))?;
    Ok(v["features"].as_array().map(|a| a.iter().filter_map(building_of).collect()).unwrap_or_default())
}
fn picture(w: &Window, bs: &[B]) -> Vec<u8> {
    let mut c = Canvas::new(w.bbox(), 1000);
    let mut order: Vec<&B> = bs.iter().collect();
    order.sort_by(|a, b| a.h.unwrap_or(-1.0).partial_cmp(&b.h.unwrap_or(-1.0)).unwrap());   // the tall ones drawn last
    for b in order { c.fill(&b.ring, b.h.map(ramp).unwrap_or([96, 100, 108])); }
    c.png()
}
fn height_summary(bs: &[B]) -> Value {
    let mut by: BTreeMap<String, u64> = BTreeMap::new();
    for b in bs { *by.entry(b.from.clone().unwrap_or_else(|| "none".into())).or_default() += 1; }
    let mut hs: Vec<f64> = bs.iter().filter_map(|b| b.h).collect();
    hs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |f: f64| if hs.is_empty() { Value::Null } else { json!(r1(hs[((hs.len() - 1) as f64 * f) as usize])) };
    json!({ "buildings": bs.len(), "height_source": by, "height_m": { "median": q(0.5), "p95": q(0.95), "max": q(1.0) } })
}
#[allow(clippy::too_many_arguments)]
fn put_buildings(ctx: &mut Ctx, coll: &str, place_id: &str, pl: &Place, bs: &[B], licence: &str, attribution: &str, description: String, lineage: &str,
                 derived_from: Vec<String>, via: Option<&str>, req: &Value) -> Result<String, String> {
    // a source may give two outlines one identifier (a building in parts); the later ones get ~2, ~3 so none is lost
    let mut seen: HashMap<String, u32> = HashMap::new();
    let bs: Vec<B> = bs.iter().cloned().map(|mut b| { let n = seen.entry(b.id.clone()).or_default(); *n += 1; if *n > 1 { b.id = format!("{}~{n}", b.id); } b }).collect();
    let bs = &bs[..];
    let data = geojson("buildings-1", coll, place_id, &pl.window, licence, attribution, bs.iter().map(building_feature).collect());
    let png = picture(&pl.window, bs);
    let q = height_summary(bs);
    let mut props = Map::new();
    props.insert("esim:features".into(), json!(bs.len()));
    props.insert("esim:quality".into(), q.clone());
    props.insert("processing:lineage".into(), json!(lineage));
    props.insert("license".into(), json!(licence));
    props.insert("esim:attribution".into(), json!(attribution));
    ctx.cat.add_item(ctx.store, ItemIn { coll, dir: format!("{place_id}/{}", today()), bbox: Some(pl.window.bbox()), datetime: now(),
        title: format!("{}, {}", pl.title, today()), description, place: Some(place_id), props,
        assets: vec![
            AssetIn { key: "data", file: "buildings.geojson.gz", media: "application/geo+json", roles: &["data"], title: "Building outlines (GeoJSON, gzip)", bytes: &data },
            AssetIn { key: "thumbnail", file: "preview.png", media: "image/png", roles: &["thumbnail"], title: "Plan view, coloured by height (grey where none is stated)", bytes: &png }],
        derived_from, via, request: req })?;
    Ok(format!("{} buildings, {} bytes; heights {}", bs.len(), data.len(), q["height_source"]))
}

// ---- OpenStreetMap ------------------------------------------------------------------------------------------

const OSM: (&str, &str, &str) = ("ODbL-1.0", "Open Database License 1.0: use and share with attribution; a database made from it is shared under the same terms.", "© OpenStreetMap contributors");
// Servers that answer Overpass queries, best first as found on 2026-11-28: the French mirror answered in under a
// second with that day's map, the mail.ru mirror in seven, the main server in twenty when it answered at all. The
// kumi.systems mirror is left out: that day it was serving the map of 31 May 2026.
const OVERPASS: &[&str] = &["https://overpass.openstreetmap.fr/api/interpreter", "https://maps.mail.ru/osm/tools/overpass/api/interpreter", "https://overpass-api.de/api/interpreter"];

/// One Overpass answer, asked of the servers in turn with waits between rounds. An answer is kept in the cache for the day, so a build that stops half
/// way picks up where it was.
fn overpass(cache: &std::path::Path, query: &str) -> Result<Value, String> {
    let kept = cache.join(format!("overpass-{}-{}.json", today(), &sha256_hex(query.as_bytes())[..16]));
    if let Ok(b) = std::fs::read(&kept) { if let Ok(v) = serde_json::from_slice::<Value>(&b) { return Ok(v); } }
    let tries: [(&str, u64, u64); 6] = [(OVERPASS[0], 200, 0), (OVERPASS[1], 200, 5), (OVERPASS[0], 200, 20), (OVERPASS[2], 200, 5), (OVERPASS[1], 200, 45), (OVERPASS[0], 200, 90)];
    let mut last = String::new();
    for (host, secs, wait) in tries {
        if wait > 0 { std::thread::sleep(std::time::Duration::from_secs(wait)); }
        match crate::net::post_form(host, "data", query, secs) {
            Ok(raw) => match serde_json::from_slice::<Value>(&raw) {
                Ok(v) => match v.get("remark").and_then(|r| r.as_str()) {
                    Some(r) if r.contains("error") => last = format!("{host}: {r}"),
                    _ => { std::fs::create_dir_all(cache).ok(); std::fs::write(&kept, &raw).ok(); return Ok(v); }
                },
                Err(e) => last = format!("{host}: not JSON ({e})"),
            },
            Err(e) => last = e,
        }
        eprintln!("    {}; trying again", last.chars().take(110).collect::<String>());
    }
    Err(last)
}
/// Ask Overpass for a window in pieces (so no one answer is huge) and gather the elements once each.
fn overpass_window(cache: &std::path::Path, w: &Window, query: &dyn Fn(f64, f64, f64, f64) -> String) -> Result<Vec<Value>, String> {
    let blocks = tiles_of(12, w);
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (i, t) in blocks.iter().enumerate() {
        let b = t.bbox();
        let (s_, w_, n_, e_) = (b[1].max(w.lat_s), b[0].max(w.lon_w), b[3].min(w.lat_n), b[2].min(w.lon_e));
        let t0 = std::time::Instant::now();
        let v = overpass(cache, &query(s_, w_, n_, e_))?;
        if t0.elapsed().as_millis() > 50 { std::thread::sleep(std::time::Duration::from_secs(3)); }   // only after a real request
        let els = v["elements"].as_array().cloned().unwrap_or_default();
        eprintln!("    piece {} of {}: {} elements", i + 1, blocks.len(), els.len());
        for e in els { if seen.insert((e["type"].as_str().unwrap_or("").to_string(), e["id"].as_i64().unwrap_or(0))) { out.push(e); } }
    }
    Ok(out)
}
fn geometry(e: &Value) -> Vec<P> { e["geometry"].as_array().map(|a| a.iter().filter_map(|g| Some((g["lon"].as_f64()?, g["lat"].as_f64()?))).collect()).unwrap_or_default() }
fn tag<'a>(e: &'a Value, k: &str) -> Option<&'a str> { e["tags"][k].as_str() }
/// A length tag in metres: "12", "12.5 m", "40 ft", "40'".
pub fn metres(t: &str) -> Option<f64> {
    let t = t.trim();
    let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    let v: f64 = t[..end].parse().ok()?;
    let unit = t[end..].trim();
    if unit.starts_with("ft") || unit.starts_with('\'') || unit.starts_with("feet") { Some(v * 0.3048) } else if unit.is_empty() || unit.starts_with('m') { Some(v) } else { None }
}

fn osm_buildings(ctx: &mut Ctx, req: &Value) -> Result<String, String> {
    let (pid, pl) = place(ctx.places, req)?;
    let coll = "buildings/osm";
    if held(ctx, coll, pid, &pl.window) { return Ok("already held".into()); }
    let els = overpass_window(&ctx.cache, &pl.window, &|s, w, n, e| format!("[out:json][timeout:180];(way[\"building\"]({s},{w},{n},{e});relation[\"building\"][\"type\"=\"multipolygon\"]({s},{w},{n},{e}););out geom;"))?;
    let (mut bs, mut open) = (Vec::new(), 0);
    for e in &els {
        let id = e["id"].as_i64().unwrap_or(0);
        let mut rings: Vec<(String, Vec<P>)> = Vec::new();
        if e["type"] == "way" { rings.push((format!("osm:way/{id}"), geometry(e))); }
        else if e["type"] == "relation" {
            // each closed outer way is one outline; holes are dropped, and an outer made of several ways is not joined
            for (k, m) in e["members"].as_array().cloned().unwrap_or_default().iter().enumerate() {
                if m["role"] != "outer" { continue; }
                let g = geometry(m);
                if g.len() >= 4 && g.first() == g.last() { rings.push((format!("osm:relation/{id}#{k}"), g)); } else { open += 1; }
            }
        }
        let levels = tag(e, "building:levels").and_then(|l| l.trim().parse::<f64>().ok());
        let (h, from) = match (tag(e, "height").and_then(metres), levels) { (Some(h), _) => (Some(h), Some("tag")), (None, Some(l)) => (Some(l * 3.0), Some("levels")), _ => (None, None) };
        for (fid, mut ring) in rings {
            if ring.len() < 4 { continue; }
            ring.pop();
            if !ring.iter().any(|p| pl.window.holds(p.0, p.1)) { continue; }
            bs.push(B { id: fid, ring, h, from: from.map(String::from), levels, kind: tag(e, "building").filter(|k| *k != "yes").map(String::from), name: tag(e, "name").map(String::from), extra: Map::new() });
        }
    }
    ctx.cat.collection(&CollMeta { path: coll, title: "Buildings from OpenStreetMap",
        description: "Building outlines as volunteers have drawn them in OpenStreetMap, fetched through the Overpass API. A height is given only where the map states one: `tag` from a `height` tag, `levels` from `building:levels` at 3 m a storey. Most outlines have neither. Outlines made of several joined ways and the holes in courtyards are left out.",
        license: OSM.0, terms: OSM.1, attribution: OSM.2, provider: "OpenStreetMap contributors", provider_url: "https://www.openstreetmap.org/copyright",
        keywords: &["buildings", "footprints", "openstreetmap", "vector"],
        related: &[("Overture Maps buildings", "https://docs.overturemaps.org/guides/buildings/"), ("Microsoft Global ML Building Footprints", "https://github.com/microsoft/GlobalMLBuildingFootprints")],
        kind: "snapshot", public: true, extra: json!({ "esim:schema": "buildings-1" }) });
    let note = if open > 0 { format!("; {open} outlines made of several ways left out") } else { String::new() };
    let m = put_buildings(ctx, coll, pid, pl, &bs, OSM.0, OSM.2, format!("OpenStreetMap's building outlines in {} as the map stood on {}.", pl.title, today()),
        "Overpass query for ways and multipolygon relations tagged building, asked in zoom-12 pieces; outlines with a point in the window kept whole.", vec![], Some("https://www.openstreetmap.org/"), req)?;
    Ok(format!("{m}{note}"))
}

fn osm_roads(ctx: &mut Ctx, req: &Value) -> Result<String, String> {
    let (pid, pl) = place(ctx.places, req)?;
    let coll = "roads/osm";
    if held(ctx, coll, pid, &pl.window) { return Ok("already held".into()); }
    let els = overpass_window(&ctx.cache, &pl.window, &|s, w, n, e| format!("[out:json][timeout:180];way[\"highway\"]({s},{w},{n},{e});out geom;"))?;
    let mut feats = Vec::new();
    let mut c = Canvas::new(pl.window.bbox(), 1000);
    let mut by: BTreeMap<String, u64> = BTreeMap::new();
    for e in &els {
        let line = geometry(e);
        if e["type"] != "way" || line.len() < 2 || !line.iter().any(|p| pl.window.holds(p.0, p.1)) { continue; }
        let class = tag(e, "highway").unwrap_or("");
        *by.entry(class.to_string()).or_default() += 1;
        c.line(&line, match class { "motorway" | "trunk" | "primary" | "motorway_link" | "trunk_link" => [253, 231, 37], "secondary" | "tertiary" => [94, 201, 98],
            "residential" | "unclassified" | "service" | "living_street" => [70, 130, 150], _ => [80, 84, 92] });
        feats.push(json!({ "type": "Feature", "id": format!("osm:way/{}", e["id"].as_i64().unwrap_or(0)),
            "geometry": { "type": "LineString", "coordinates": line.iter().map(|p| json!([r5(p.0), r5(p.1)])).collect::<Vec<_>>() },
            "properties": { "class": class, "name": tag(e, "name"), "ref": tag(e, "ref"), "bridge": tag(e, "bridge").map_or(false, |b| b != "no"),
                "tunnel": tag(e, "tunnel").map_or(false, |b| b != "no"), "oneway": tag(e, "oneway").map_or(false, |b| b == "yes" || b == "-1"), "lanes": tag(e, "lanes").and_then(|l| l.parse::<f64>().ok()), "surface": tag(e, "surface") } }));
    }
    ctx.cat.collection(&CollMeta { path: coll, title: "Roads and paths from OpenStreetMap",
        description: "Every way tagged `highway` in OpenStreetMap, from motorways to footpaths, with its class so a reader can keep the ones it wants. Ways that leave the window are kept whole, not cut.",
        license: OSM.0, terms: OSM.1, attribution: OSM.2, provider: "OpenStreetMap contributors", provider_url: "https://www.openstreetmap.org/copyright",
        keywords: &["roads", "paths", "transport", "openstreetmap", "vector"], related: &[("Overture Maps transportation", "https://docs.overturemaps.org/guides/transportation/")],
        kind: "snapshot", public: true, extra: json!({ "esim:schema": "roads-1" }) });
    let n = feats.len();
    let data = geojson("roads-1", coll, pid, &pl.window, OSM.0, OSM.2, feats);
    let png = c.png();
    let mut props = Map::new();
    props.insert("esim:features".into(), json!(n));
    props.insert("esim:quality".into(), json!({ "ways": n, "class": by }));
    props.insert("processing:lineage".into(), json!("Overpass query for ways tagged highway, asked in zoom-12 pieces; ways with a point in the window kept whole."));
    ctx.cat.add_item(ctx.store, ItemIn { coll, dir: format!("{pid}/{}", today()), bbox: Some(pl.window.bbox()), datetime: now(), title: format!("{}, {}", pl.title, today()),
        description: format!("OpenStreetMap's roads and paths in {} as the map stood on {}.", pl.title, today()), place: Some(pid), props,
        assets: vec![AssetIn { key: "data", file: "roads.geojson.gz", media: "application/geo+json", roles: &["data"], title: "Ways (GeoJSON, gzip)", bytes: &data },
            AssetIn { key: "thumbnail", file: "preview.png", media: "image/png", roles: &["thumbnail"], title: "Plan view; main roads brightest", bytes: &png }],
        derived_from: vec![], via: Some("https://www.openstreetmap.org/"), request: req })?;
    Ok(format!("{n} ways, {} bytes", data.len()))
}

// ---- Microsoft's machine-drawn footprints -------------------------------------------------------------------

const MS_LINKS: &str = "https://minedbuildings.z5.web.core.windows.net/global-buildings/dataset-links.csv";

fn cached(ctx: &Ctx, name: &str, url: &str) -> Result<std::path::PathBuf, String> {
    let p = ctx.cache.join(name);
    if !p.exists() {
        std::fs::create_dir_all(&ctx.cache).map_err(|e| e.to_string())?;
        eprintln!("    fetching {url}");
        let b = crate::net::get(url)?;
        let part = p.with_extension("part");
        std::fs::write(&part, &b).and_then(|_| std::fs::rename(&part, &p)).map_err(|e| e.to_string())?;
    }
    Ok(p)
}

fn microsoft_buildings(ctx: &mut Ctx, req: &Value) -> Result<String, String> {
    let (pid, pl) = place(ctx.places, req)?;
    let coll = "buildings/microsoft-ml";
    if held(ctx, coll, pid, &pl.window) { return Ok("already held".into()); }
    let links = std::fs::read_to_string(cached(ctx, &format!("ms-dataset-links-{}.csv", today()), MS_LINKS)?).map_err(|e| e.to_string())?;
    let keys: BTreeSet<String> = tiles_of(9, &pl.window).iter().map(|t| quadkey(t).trim_start_matches('0').to_string()).collect();
    let (mut bs, mut release, mut files) = (Vec::new(), String::new(), 0);
    for row in links.lines().skip(1) {
        let c: Vec<&str> = row.split(',').collect();
        if c.len() < 3 || !keys.contains(c[1].trim_start_matches('0')) { continue; }
        files += 1;
        release = c[2].split("global-buildings/").nth(1).and_then(|r| r.split('/').next()).unwrap_or("").to_string();
        let path = cached(ctx, &format!("ms-{release}-{}-{}.csv.gz", c[0], c[1]), c[2])?;
        let f = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        for (n, line) in std::io::BufReader::new(flate2::read::MultiGzDecoder::new(f)).lines().enumerate() {
            let line = line.map_err(|e| format!("{}: {e}", path.display()))?;
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            let mut ring: Vec<P> = v["geometry"]["coordinates"][0].as_array().map(|a| a.iter().filter_map(|c| Some((c[0].as_f64()?, c[1].as_f64()?))).collect()).unwrap_or_default();
            if ring.len() < 4 || !ring.iter().any(|p| pl.window.holds(p.0, p.1)) { continue; }
            ring.pop();
            let h = v["properties"]["height"].as_f64().filter(|h| *h > 0.0);
            let mut extra = Map::new();
            if let Some(cf) = v["properties"]["confidence"].as_f64().filter(|c| *c >= 0.0) { extra.insert("confidence".into(), json!(cf)); }
            bs.push(B { id: format!("ms:{release}:{}:{n}", c[1]), ring, h, from: h.map(|_| "ml".to_string()), levels: None, kind: None, name: None, extra });
        }
    }
    if files == 0 { return Err("Microsoft lists no file over this window".into()); }
    ctx.cat.collection(&CollMeta { path: coll, title: "Buildings drawn by machine: Microsoft Global ML Building Footprints",
        description: "Outlines Microsoft's model drew from aerial and satellite pictures, with the height it estimated where it gives one (`ml`). Microsoft does not state the method or the date of the picture for each building. Against one-metre lidar over 3,346 buildings in Sausalito, California the estimates were 0.4 m low at the median, half within 1.2 m and nine tenths within 3.3 m; that is one town and says nothing certain about another.",
        license: "CDLA-Permissive-2.0", terms: "Community Data License Agreement, Permissive, 2.0: use, change and share freely; keep the notice.", attribution: "Microsoft Global ML Building Footprints",
        provider: "Microsoft", provider_url: "https://github.com/microsoft/GlobalMLBuildingFootprints", keywords: &["buildings", "footprints", "heights", "machine learning", "vector"],
        related: &[("Overture Maps buildings", "https://docs.overturemaps.org/guides/buildings/"), ("Google Open Buildings", "https://sites.research.google/open-buildings/")],
        kind: "snapshot", public: true, extra: json!({ "esim:schema": "buildings-1" }) });
    put_buildings(ctx, coll, pid, pl, &bs, "CDLA-Permissive-2.0", "Microsoft Global ML Building Footprints",
        format!("Microsoft's outlines and height estimates in {}, from its release of {release}.", pl.title),
        &format!("Release {release}, the zoom-9 quadkey files over the window ({files}); outlines with a point in the window kept; a height of -1 written as none."),
        vec![], Some("https://github.com/microsoft/GlobalMLBuildingFootprints"), req)
}

// ---- ArcGIS feature layers ----------------------------------------------------------------------------------

fn arcgis_buildings(ctx: &mut Ctx, req: &Value) -> Result<String, String> {
    let (pid, pl) = place(ctx.places, req)?;
    let (name, url) = (need(req, "name")?, need(req, "url")?.trim_end_matches('/'));
    let coll = format!("buildings/{name}");
    if held(ctx, &coll, pid, &pl.window) { return Ok("already held".into()); }
    let id_field = s(req, "id_field").unwrap_or("OBJECTID");
    let height_field = s(req, "height_field");
    let to_m = match s(req, "height_unit").unwrap_or("m") { "ft" => 0.3048, "m" => 1.0, u => return Err(format!("height_unit {u}: ft or m")) };
    let keep = strs(req, "keep");
    let levels_field = s(req, "levels_field");
    let mut fields: Vec<&str> = vec![id_field];
    if let Some(h) = height_field { fields.push(h); }
    if let Some(l) = levels_field { fields.push(l); }
    for k in &keep { fields.push(k); }
    let w = &pl.window;
    // pages are walked by the layer's row number, each asking for the rows after the last one seen: asking for
    // "the next 2,000 after skipping N" makes the server sort everything again and grows slower with N
    let oid = s(req, "oid_field").unwrap_or("OBJECTID");
    if !fields.contains(&oid) { fields.push(oid); }
    let (mut bs, mut offset, mut after) = (Vec::new(), 0, -1i64);
    loop {
        let q = format!("{url}/query?where={}&geometry={},{},{},{}&geometryType=esriGeometryEnvelope&inSR=4326&spatialRel=esriSpatialRelIntersects&outFields={}&outSR=4326&geometryPrecision=6&f=geojson&orderByFields={}&resultRecordCount=2000",
            crate::net::enc(&format!("({}) AND {oid} > {after}", s(req, "where").unwrap_or("1=1"))), w.lon_w, w.lat_s, w.lon_e, w.lat_n, crate::net::enc(&fields.join(",")), crate::net::enc(oid));
        // a page is kept for the day, so a long fetch that stops picks up where it was
        let kept = ctx.cache.join(format!("arcgis-{}-{}.json", today(), &sha256_hex(q.as_bytes())[..16]));
        let (raw, fresh) = match std::fs::read(&kept) { Ok(b) => (b, false), Err(_) => {
            // a long walk meets the odd refusal; wait and ask again before giving up
            let mut got = Err(String::new());
            for wait in [0, 15, 45, 120] {
                if wait > 0 { eprintln!("    {}; waiting {wait} s", got.as_ref().err().map(|e: &String| e.chars().rev().take(60).collect::<String>().chars().rev().collect::<String>()).unwrap_or_default()); std::thread::sleep(std::time::Duration::from_secs(wait)); }
                got = crate::net::get(&q);
                if got.is_ok() { break; }
            }
            (got?, true) } };
        let v: Value = serde_json::from_slice(&raw).map_err(|e| format!("{name}: not JSON ({e})"))?;
        if let Some(e) = v.get("error") { return Err(format!("{name}: {e}")); }
        if fresh { std::fs::create_dir_all(&ctx.cache).ok(); std::fs::write(&kept, &raw).ok(); std::thread::sleep(std::time::Duration::from_millis(500)); }
        let feats = v["features"].as_array().cloned().unwrap_or_default();
        for f in &feats {
            let p = &f["properties"];
            if let Some(n) = p[oid].as_i64() { after = after.max(n); }
            // a row whose own identifier is empty is still a building: it is named by the layer's row number
            // (until 28 November 2026 such rows were dropped: 191 of the 13,292 Palisades footprints)
            let fid = match &p[id_field] { Value::String(x) if !x.trim().is_empty() => x.clone(), Value::Number(x) => x.to_string(), _ => format!("row/{}", p[oid].as_i64().unwrap_or(-1)) };
            let polys: Vec<&Value> = match f["geometry"]["type"].as_str() {
                Some("Polygon") => vec![&f["geometry"]["coordinates"]],
                Some("MultiPolygon") => f["geometry"]["coordinates"].as_array().map(|a| a.iter().collect()).unwrap_or_default(),
                _ => continue,
            };
            let h = height_field.and_then(|h| p[h].as_f64()).filter(|h| *h > 0.0).map(|h| h * to_m);
            let extra: Map<String, Value> = keep.iter().filter(|k| !p[k.as_str()].is_null()).map(|k| (k.clone(), p[k.as_str()].clone())).collect();
            for (k, poly) in polys.iter().enumerate() {
                let mut ring: Vec<P> = poly[0].as_array().map(|a| a.iter().filter_map(|c| Some((c[0].as_f64()?, c[1].as_f64()?))).collect()).unwrap_or_default();
                if ring.len() < 4 { continue; }
                ring.pop();
                bs.push(B { id: if polys.len() > 1 { format!("{name}:{fid}#{k}") } else { format!("{name}:{fid}") }, ring, h, from: h.map(|_| "survey".to_string()),
                    levels: levels_field.and_then(|l| p[l].as_f64()).filter(|l| *l > 0.0), kind: None, name: None, extra: extra.clone() });
            }
        }
        offset += feats.len();
        if offset % 20000 < feats.len() { eprintln!("    {offset} features"); }
        if feats.is_empty() { break; }   // a server may give fewer rows a page than asked, so only an empty page is the end
    }
    let license = need(req, "license")?;
    ctx.cat.collection(&CollMeta { path: &coll, title: need(req, "title")?, description: need(req, "description")?, license, terms: s(req, "terms").unwrap_or(""),
        attribution: s(req, "attribution").unwrap_or(""), provider: need(req, "source")?, provider_url: url, keywords: &["buildings", "footprints", "survey", "vector"], related: &[],
        kind: "snapshot", public: req.get("public").and_then(|p| p.as_bool()).unwrap_or(true), extra: json!({ "esim:schema": "buildings-1" }) });
    put_buildings(ctx, &coll, pid, pl, &bs, license, s(req, "attribution").unwrap_or(""), format!("{} in {}, as the layer answered on {}.", need(req, "title")?, pl.title, today()),
        "ArcGIS feature layer query over the window, paged; the outer ring of each polygon kept; heights converted to metres.", vec![], Some(url), req)
}

// ---- any layer of an ArcGIS server: points, lines or outlines with the fields asked for ---------------------------

fn round5(v: &Value) -> Value {
    match v { Value::Array(a) => Value::Array(a.iter().map(round5).collect()), Value::Number(n) => json!(r5(n.as_f64().unwrap_or(0.0))), o => o.clone() }
}
fn arcgis_features(ctx: &mut Ctx, req: &Value) -> Result<String, String> {
    let (pid, pl) = place(ctx.places, req)?;
    let (coll, url) = (need(req, "collection")?, need(req, "url")?.trim_end_matches('/'));
    let name = coll.split_once('/').filter(|(a, b)| !a.is_empty() && !b.is_empty() && !b.contains('/') && !coll.contains("..")).ok_or(format!("{coll}: a collection is <plane>/<name>"))?.1;
    if held(ctx, coll, pid, &pl.window) { return Ok("already held".into()); }
    let oid = s(req, "oid_field").unwrap_or("OBJECTID");
    let id_field = s(req, "id_field").unwrap_or(oid);
    let class_field = s(req, "class_field");
    let keep = strs(req, "keep");
    let mut fields: Vec<&str> = keep.iter().map(|k| k.as_str()).collect();
    for f in [Some(oid), Some(id_field), class_field].into_iter().flatten() { if !fields.contains(&f) { fields.push(f); } }
    let general = req.get("max_offset").and_then(|m| m.as_f64()).map(|m| format!("&maxAllowableOffset={m}")).unwrap_or_default();
    let w = &pl.window;
    let (mut feats, mut after) = (Vec::new(), -1i64);
    let mut c = Canvas::new(w.bbox(), 1000);
    let mut by: BTreeMap<String, u64> = BTreeMap::new();
    // a field's name as the server spells it in its answer, which may differ in case from the request
    let get = |p: &Value, k: &str| -> Value { p.get(k).cloned().or_else(|| p.as_object().and_then(|o| o.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.clone()))).unwrap_or(Value::Null) };
    loop {
        let q = format!("{url}/query?where={}&geometry={},{},{},{}&geometryType=esriGeometryEnvelope&inSR=4326&spatialRel=esriSpatialRelIntersects&outFields={}&outSR=4326&geometryPrecision=5{general}&f=geojson&orderByFields={}&resultRecordCount=2000",
            crate::net::enc(&format!("({}) AND {oid} > {after}", s(req, "where").unwrap_or("1=1"))), w.lon_w, w.lat_s, w.lon_e, w.lat_n, crate::net::enc(&fields.join(",")), crate::net::enc(oid));
        let kept = ctx.cache.join(format!("arcgis-{}-{}.json", today(), &sha256_hex(q.as_bytes())[..16]));
        let (raw, fresh) = match std::fs::read(&kept) { Ok(b) => (b, false), Err(_) => {
            let mut got = Err(String::new());
            for wait in [0, 15, 45, 120] {
                if wait > 0 { std::thread::sleep(std::time::Duration::from_secs(wait)); }
                got = crate::net::get(&q);
                if got.is_ok() { break; }
            }
            (got?, true) } };
        let v: Value = serde_json::from_slice(&raw).map_err(|e| format!("{coll}: not JSON ({e})"))?;
        if let Some(e) = v.get("error") { return Err(format!("{coll}: {e}")); }
        if fresh { std::fs::create_dir_all(&ctx.cache).ok(); std::fs::write(&kept, &raw).ok(); std::thread::sleep(std::time::Duration::from_millis(500)); }
        let page = v["features"].as_array().cloned().unwrap_or_default();
        let before = after;
        for f in &page {
            let p = &f["properties"];
            if let Some(n) = get(p, oid).as_i64() { after = after.max(n); }
            let g = &f["geometry"];
            if g.is_null() { continue; }
            let fid = match get(p, id_field) { Value::String(x) if !x.trim().is_empty() => x, Value::Number(x) => x.to_string(), _ => format!("row/{}", get(p, oid).as_i64().unwrap_or(-1)) };
            let class = class_field.map(|k| match get(p, k) { Value::String(x) => x, Value::Null => String::new(), o => o.to_string() });
            if let Some(k) = &class { *by.entry(k.clone()).or_default() += 1; }
            // the picture: a colour a class, from the class's name, so the same class is the same colour everywhere
            let hue = class.as_deref().map(|k| { let h = sha256_hex(k.as_bytes()); let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(128) / 2 + 90; [b(0), b(2), b(4)] }).unwrap_or([120, 190, 160]);
            let pts = |a: &Value| -> Vec<P> { a.as_array().map(|a| a.iter().filter_map(|c| Some((c[0].as_f64()?, c[1].as_f64()?))).collect()).unwrap_or_default() };
            match g["type"].as_str() {
                Some("Point") => { let (x, y) = (g["coordinates"][0].as_f64().unwrap_or(0.0), g["coordinates"][1].as_f64().unwrap_or(0.0)); c.line(&[(x, y), (x + 1e-5, y)], hue); }
                Some("LineString") => c.line(&pts(&g["coordinates"]), hue),
                Some("MultiLineString") => for l in g["coordinates"].as_array().into_iter().flatten() { c.line(&pts(l), hue); },
                Some("Polygon") => c.fill(&pts(&g["coordinates"][0]), hue),
                Some("MultiPolygon") => for poly in g["coordinates"].as_array().into_iter().flatten() { c.fill(&pts(&poly[0]), hue); },
                _ => continue,
            }
            let props: Map<String, Value> = keep.iter().map(|k| (k.clone(), get(p, k))).collect();
            feats.push(json!({ "type": "Feature", "id": format!("{name}:{fid}"), "geometry": { "type": g["type"], "coordinates": round5(&g["coordinates"]) }, "properties": props }));
        }
        if feats.len() % 20000 < page.len() { eprintln!("    {} features", feats.len()); }
        if page.is_empty() { break; }
        if after == before { return Err(format!("{coll}: the layer's answer carries no {oid}, so its pages cannot be walked")); }
    }
    if feats.is_empty() { return Err(format!("{coll}: the layer has nothing in the window")); }
    let (license, attribution) = (need(req, "license")?, s(req, "attribution").unwrap_or(""));
    let kw = strs(req, "keywords");
    ctx.cat.collection(&CollMeta { path: coll, title: need(req, "title")?, description: need(req, "description")?, license, terms: s(req, "terms").unwrap_or(""),
        attribution, provider: need(req, "source")?, provider_url: s(req, "source_url").unwrap_or(url), keywords: &kw.iter().map(|k| k.as_str()).collect::<Vec<_>>(), related: &[],
        kind: "snapshot", public: req.get("public").and_then(|p| p.as_bool()).unwrap_or(true), extra: json!({}) });
    let n = feats.len();
    let data = geojson("features", coll, pid, w, license, attribution, feats);
    let png = c.png();
    let file = s(req, "as").unwrap_or("features.geojson.gz");
    let mut props = Map::new();
    props.insert("esim:features".into(), json!(n));
    props.insert("esim:quality".into(), json!({ "features": n, "class": by }));
    props.insert("processing:lineage".into(), json!(format!("ArcGIS layer query over the window, paged by {oid}; features that touch the window kept whole; coordinates to five decimals{}; fields kept: {}.",
        req.get("max_offset").and_then(|m| m.as_f64()).map(|m| format!("; the server asked to generalise outlines to {m} degrees")).unwrap_or_default(), keep.join(", "))));
    ctx.cat.add_item(ctx.store, ItemIn { coll, dir: format!("{pid}/{}", today()), bbox: Some(w.bbox()), datetime: now(), title: format!("{}: {}, {}", need(req, "title")?, pl.title, today()),
        description: format!("{} in {}, as the layer answered on {}.", need(req, "title")?, pl.title, today()), place: Some(pid), props,
        assets: vec![AssetIn { key: "data", file, media: "application/geo+json", roles: &["data"], title: "Features (GeoJSON, gzip)", bytes: &data },
            AssetIn { key: "thumbnail", file: "preview.png", media: "image/png", roles: &["thumbnail"], title: "Plan view, a colour a class", bytes: &png }],
        derived_from: vec![], via: Some(url), request: req })?;
    Ok(format!("{n} features, {} bytes", data.len()))
}

// ---- massing: one height for every outline --------------------------------------------------------------------

/// Outlines from another source, findable by where they are.
struct Row { m: P, mid: P, ring: Vec<P>, h: f64, area: f64 }   // middle in metres and in degrees, ring in degrees
struct Finder { sheet: Sheet, cell: f64, grid: HashMap<(i64, i64), Vec<usize>>, cover: HashMap<(i64, i64), Vec<usize>>, rows: Vec<Row> }
impl Finder {
    fn new(sheet: Sheet, cell: f64, bs: &[B]) -> Finder {
        let mut f = Finder { sheet, cell, grid: HashMap::new(), cover: HashMap::new(), rows: Vec::new() };
        for b in bs { if let Some(h) = b.h {
            let mid = middle(&b.ring);
            let m = sheet.m(mid);
            f.grid.entry(f.key(m)).or_default().push(f.rows.len());
            // every cell the outline's box touches, so a long outline is found from a point far from its middle
            let (lo, hi) = f.span(&b.ring);
            for x in lo.0..=hi.0 { for y in lo.1..=hi.1 { f.cover.entry((x, y)).or_default().push(f.rows.len()); } }
            f.rows.push(Row { m, mid, ring: b.ring.clone(), h, area: sheet.area_m2(&b.ring) });
        } }
        f
    }
    fn key(&self, m: P) -> (i64, i64) { ((m.0 / self.cell).floor() as i64, (m.1 / self.cell).floor() as i64) }
    fn span(&self, ring: &[P]) -> ((i64, i64), (i64, i64)) {
        let ms: Vec<P> = ring.iter().map(|p| self.sheet.m(*p)).collect();
        let lo = (ms.iter().map(|p| p.0).fold(f64::MAX, f64::min), ms.iter().map(|p| p.1).fold(f64::MAX, f64::min));
        let hi = (ms.iter().map(|p| p.0).fold(f64::MIN, f64::max), ms.iter().map(|p| p.1).fold(f64::MIN, f64::max));
        (self.key(lo), self.key(hi))
    }
    /// Outlines whose middle is in the nine cells about a point.
    fn near(&self, m: P) -> impl Iterator<Item = &Row> {
        let (cx, cy) = self.key(m);
        (-1..=1).flat_map(move |dx| (-1..=1).map(move |dy| (cx + dx, cy + dy))).filter_map(|k| self.grid.get(&k)).flatten().map(|i| &self.rows[*i])
    }
    /// The height this source gives an outline of ours. Until 29 November 2026 the rule was the height of whichever
    /// outline held our middle, which gave a wide low building the height of a tower standing on it (a two-storey
    /// garage in San Francisco carried 115.7 m). Now the sizes must agree:
    ///   1. an outline that holds our middle, or whose middle we hold, and is of like size (within two and a half
    ///      times ours either way): the one closest in size;
    ///   2. else an outline that holds our middle and is larger than that: we are a part of it;
    ///   3. else the smaller outlines whose middles we hold, if together they cover a quarter of ours: their
    ///      middle height, weighted by area;
    ///   4. else, if something of theirs overlaps us and none of the above held, no height from this source;
    ///   5. with nothing overlapping, the nearest middle within 12 m, if within four times our size (the rule the
    ///      Sausalito scenario used and checked against lidar, now with the size test).
    fn of(&self, ring: &[P]) -> Option<f64> {
        let (mid, area) = (middle(ring), self.sheet.area_m2(ring).max(1.0));
        let m = self.sheet.m(mid);
        let like = |a: f64, k: f64| a > area / k && a < area * k;
        let off = |r: &&Row| (r.area / area).ln().abs();
        let closest = |v: &[&Row]| v.iter().filter(|r| like(r.area, 2.5)).min_by(|a, b| off(a).partial_cmp(&off(b)).unwrap()).map(|r| r.h);
        let holders: Vec<&Row> = self.cover.get(&self.key(m)).into_iter().flatten().map(|i| &self.rows[*i]).filter(|r| inside(mid, &r.ring)).collect();
        let (lo, hi) = self.span(ring);
        let held: Vec<&Row> = (lo.0..=hi.0).flat_map(|x| (lo.1..=hi.1).map(move |y| (x, y))).filter_map(|k| self.grid.get(&k)).flatten().map(|i| &self.rows[*i]).filter(|r| inside(r.mid, ring)).collect();
        if let Some(h) = closest(&holders).or(closest(&held)) { return Some(h); }
        if let Some(r) = holders.iter().filter(|r| r.area >= area * 2.5).min_by(|a, b| a.area.partial_cmp(&b.area).unwrap()) { return Some(r.h); }
        let mut small: Vec<&Row> = held.iter().filter(|r| r.area <= area / 2.5).copied().collect();
        let sum: f64 = small.iter().map(|r| r.area).sum();
        if sum >= area * 0.25 {
            small.sort_by(|a, b| a.h.partial_cmp(&b.h).unwrap());
            let mut run = 0.0;
            for r in &small { run += r.area; if run >= sum / 2.0 { return Some(r.h); } }
        }
        if !holders.is_empty() || !held.is_empty() { return None; }
        self.near(m).filter(|r| like(r.area, 4.0)).map(|r| ((r.m.0 - m.0).powi(2) + (r.m.1 - m.1).powi(2), r.h)).filter(|d| d.0 <= 144.0).min_by(|a, b| a.0.partial_cmp(&b.0).unwrap()).map(|d| d.1)
    }
}
/// A height from nothing but what the building is called and how big its outline is. A declared guess.
fn rule(kind: Option<&str>, area: f64) -> f64 {
    match kind.unwrap_or("") {
        "garage" | "garages" | "shed" | "carport" | "roof" | "hut" | "greenhouse" | "cabin" => 3.0,
        "houseboat" | "static_caravan" | "bungalow" => 4.5,
        "house" | "detached" | "semidetached_house" | "terrace" | "residential" => 6.5,
        "apartments" | "dormitory" | "hotel" => 12.0,
        "retail" | "kindergarten" => 6.0,
        "commercial" | "office" | "school" | "church" | "civic" | "public" | "university" | "college" => 9.0,
        "industrial" | "warehouse" | "hangar" | "hospital" => 9.0,
        _ => if area < 40.0 { 3.0 } else if area < 400.0 { 6.5 } else if area < 2500.0 { 8.0 } else { 10.0 },
    }
}

fn massing(ctx: &mut Ctx, req: &Value) -> Result<String, String> {
    let (pid, pl) = place(ctx.places, req)?;
    let coll = "buildings/massing";
    if held(ctx, coll, pid, &pl.window) { return Ok("already held".into()); }
    let base = s(req, "base").unwrap_or("buildings/osm");
    let base_item = ctx.cat.latest(base, pid, None).ok_or(format!("massing needs {base} for the place first"))?.clone();
    let mut bs = read_buildings(ctx, &base_item)?;
    let dir_of = |c: &str, i: &Value| item_json_path(c, i["properties"]["esim:dir"].as_str().unwrap_or("").trim_start_matches(&format!("{c}/")));
    let mut from = vec![dir_of(base, &base_item)];
    let base_licence = base_item["properties"]["license"].as_str().unwrap_or("other").to_string();
    let sheet = Sheet::at((pl.window.lon_w + pl.window.lon_e) / 2.0, (pl.window.lat_s + pl.window.lat_n) / 2.0);
    // other sources held for the place, best first: a named survey, then Microsoft's estimates
    let mut others: Vec<(&str, Finder)> = Vec::new();
    let mut names = vec![base_item["properties"]["esim:attribution"].as_str().or(ctx.cat.colls[base].meta["esim:attribution"].as_str()).unwrap_or(base).to_string()];
    for (c, label) in [(s(req, "survey"), "survey"), (Some("buildings/microsoft-ml"), "ml")] {
        let Some(c) = c else { continue };
        let Some(item) = ctx.cat.latest(c, pid, None).cloned() else { if label == "survey" { return Err(format!("no item of {c} for {pid}")); } continue };
        others.push((label, Finder::new(sheet, 60.0, &read_buildings(ctx, &item)?)));
        if c == base { continue; }
        from.push(dir_of(c, &item));
        names.push(ctx.cat.colls[c].meta["esim:attribution"].as_str().unwrap_or(c).to_string());
    }
    // the order: a survey's measurement, the map's own height tag, the map's storey count, a machine's estimate
    for b in bs.iter_mut() {
        let survey = others.iter().find(|o| o.0 == "survey").and_then(|o| o.1.of(&b.ring));
        let ml = others.iter().find(|o| o.0 == "ml").and_then(|o| o.1.of(&b.ring));
        // what the map itself states, as a height: a survey flown before a building went up reads the ground or
        // what stood there before (San Francisco's 2010 lidar gives the 61-storey Salesforce Tower 0.2 m), so a
        // survey height under half the stated one, less 3 m, gives way to the map
        let stated = match b.from.as_deref() { Some("tag" | "levels") => b.h, _ => b.levels.map(|l| l * 3.0) };
        let survey = survey.filter(|h| stated.map_or(true, |t| t < 2.0 * h + 6.0));
        let (h, f) = match (survey, b.from.as_deref(), ml) {
            (_, Some("survey"), _) => (b.h, Some("survey")),
            (Some(h), _, _) => (Some(h), Some("survey")),
            (None, Some("tag"), _) => (b.h, Some("tag")),
            (None, Some("levels"), _) => (b.h, Some("levels")),
            (None, None, _) if b.levels.is_some() => (b.levels.map(|l| l * 3.0), Some("levels")),
            (None, _, Some(h)) => (Some(h), Some("ml")),
            _ => (None, None),
        };
        b.h = h; b.from = f.map(String::from);
    }
    // what is left: the middle height of at least three known neighbours of like size within about 150 m, else the rule
    let known = Finder::new(sheet, 150.0, &bs);
    for b in bs.iter_mut().filter(|b| b.h.is_none()) {
        let (m, area) = (sheet.m(middle(&b.ring)), sheet.area_m2(&b.ring));
        let mut hs: Vec<f64> = known.near(m).filter(|r| (r.m.0 - m.0).hypot(r.m.1 - m.1) <= 150.0 && r.area > area * 0.5 && r.area < area * 2.0).map(|r| r.h).collect();
        if hs.len() >= 3 && !matches!(b.kind.as_deref(), Some("garage" | "garages" | "shed" | "carport" | "roof" | "houseboat")) {
            hs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            b.h = Some(hs[hs.len() / 2]); b.from = Some("neighbours".into());
        } else { b.h = Some(rule(b.kind.as_deref(), area)); b.from = Some("estimate".into()); }
    }
    ctx.cat.collection(&CollMeta { path: coll, title: "Building massing: every outline with a height",
        description: "Building outlines, each given one height so a town can be drawn as volumes. The outlines are a city's or county's own where the request names them as the base, and OpenStreetMap's otherwise. `height_source` says where each height came from, best first: `survey` (a county's or city's measurement at the same spot), `tag` and `levels` (stated on the map), `ml` (Microsoft's estimate at the same spot), `neighbours` (the middle height of at least three buildings of similar outline within 150 m), `estimate` (a rule from the building's kind and area). The last two are guesses for drawing, not measurements; each item's quality block counts how many buildings rest on each. Heights from lidar are the next source to add and would go first.",
        license: "other", terms: "Each item carries the terms of its outlines in its `license` field: the Open Database License 1.0 where they are OpenStreetMap's, the city's or county's terms where they are its. Heights marked ml are Microsoft's (CDLA Permissive 2.0).", attribution: "Each item names its sources.",
        provider: "esimv1-data, from OpenStreetMap and other open sources", provider_url: "https://github.com/anselm/esimv1-data",
        keywords: &["buildings", "heights", "massing", "3d", "vector"], related: &[("Overture Maps buildings", "https://docs.overturemaps.org/guides/buildings/")],
        kind: "derivation", public: true, extra: json!({ "esim:schema": "buildings-1" }) });
    put_buildings(ctx, coll, pid, pl, &bs, &base_licence, &names.join("; "), format!("Every building outline in {} with one height, from the sources held on {}. Outlines: {base}.", pl.title, today()),
        "Heights by order of trust: survey, tag, levels, ml, neighbours, estimate. A height from another source is that of its outline of like size at the same place (within two and a half times this one's area), else of a larger outline holding this one's middle, else the area-weighted middle height of smaller outlines inside this one, else the nearest of like size within 12 m. A survey height under half of what the map states for the building (its height tag or storeys) is set aside as older than the building.",
        from, None, req)
}

/// Put a product of points or lines from OpenStreetMap: the collection, the file, a plan-view picture, the item.
#[allow(clippy::too_many_arguments)]
fn put_osm(ctx: &mut Ctx, coll: &'static str, meta: CollMeta, schema: &str, file: &str, pid: &str, pl: &Place, feats: Vec<Value>, c: Canvas, by: BTreeMap<String, u64>, what: &str, lineage: &str, req: &Value) -> Result<String, String> {
    ctx.cat.collection(&meta);
    let n = feats.len();
    let data = geojson(schema, coll, pid, &pl.window, OSM.0, OSM.2, feats);
    let png = c.png();
    let mut props = Map::new();
    props.insert("esim:features".into(), json!(n));
    props.insert("esim:quality".into(), json!({ "features": n, "kind": by }));
    props.insert("processing:lineage".into(), json!(lineage));
    ctx.cat.add_item(ctx.store, ItemIn { coll, dir: format!("{pid}/{}", today()), bbox: Some(pl.window.bbox()), datetime: now(), title: format!("{}, {}", pl.title, today()),
        description: format!("OpenStreetMap's {what} in {} as the map stood on {}.", pl.title, today()), place: Some(pid), props,
        assets: vec![AssetIn { key: "data", file, media: "application/geo+json", roles: &["data"], title: "Features (GeoJSON, gzip)", bytes: &data },
            AssetIn { key: "thumbnail", file: "preview.png", media: "image/png", roles: &["thumbnail"], title: "Plan view", bytes: &png }],
        derived_from: vec![], via: Some("https://www.openstreetmap.org/"), request: req })?;
    Ok(format!("{n} features, {} bytes", data.len()))
}

fn osm_names(ctx: &mut Ctx, req: &Value) -> Result<String, String> {
    let (pid, pl) = place(ctx.places, req)?;
    let coll = "names/osm";
    if held(ctx, coll, pid, &pl.window) { return Ok("already held".into()); }
    let w = &pl.window;
    let mut els = overpass_window(&ctx.cache, w, &|s, w, n, e| format!("[out:json][timeout:180];node[\"place\"~\"^(city|town|suburb|neighbourhood|village|quarter|hamlet)$\"]({s},{w},{n},{e});out;"))?;
    // City limits come back whole, and over a large window the relation is a whole rural municipality (Wood Buffalo
    // around Fort McMurray is 63,000 square km), which Overpass will not answer. So limits are asked for small windows only.
    let small = (w.lat_n - w.lat_s) * (w.lon_e - w.lon_w) < 0.1;
    if small {
        let q = format!("[out:json][timeout:180];relation[\"boundary\"=\"administrative\"][\"admin_level\"=\"8\"]({},{},{},{});out geom;", w.lat_s, w.lon_w, w.lat_n, w.lon_e);
        els.extend(overpass(&ctx.cache, &q)?["elements"].as_array().cloned().unwrap_or_default());
    }
    let mut feats = Vec::new();
    let mut c = Canvas::new(w.bbox(), 1000);
    let mut by: BTreeMap<String, u64> = BTreeMap::new();
    let near = |p: &P| p.0 >= w.lon_w - 0.01 && p.0 <= w.lon_e + 0.01 && p.1 >= w.lat_s - 0.01 && p.1 <= w.lat_n + 0.01;
    for e in &els {
        let id = e["id"].as_i64().unwrap_or(0);
        if e["type"] == "node" {
            let (Some(lon), Some(lat), Some(name)) = (e["lon"].as_f64(), e["lat"].as_f64(), tag(e, "name")) else { continue };
            if !w.holds(lon, lat) { continue; }
            let kind = tag(e, "place").unwrap_or("");
            *by.entry(kind.to_string()).or_default() += 1;
            c.line(&[(lon - 0.0006, lat), (lon + 0.0006, lat)], [253, 231, 37]); c.line(&[(lon, lat - 0.0005), (lon, lat + 0.0005)], [253, 231, 37]);
            feats.push(json!({ "type": "Feature", "id": format!("osm:node/{id}"), "geometry": { "type": "Point", "coordinates": [r5(lon), r5(lat)] },
                "properties": { "name": name, "kind": kind, "population": tag(e, "population").and_then(|p| p.replace(',', "").parse::<f64>().ok()) } }));
        } else if e["type"] == "relation" {
            // keep the runs of each member way that pass through the window
            let name = tag(e, "name").unwrap_or("");
            let mut k = 0;
            for m in e["members"].as_array().into_iter().flatten() {
                if m["type"] != "way" { continue; }
                let mut run: Vec<P> = Vec::new();
                for p in geometry(m).into_iter().chain(std::iter::once((f64::NAN, f64::NAN))) {
                    if p.0.is_finite() && near(&p) { run.push(p); continue; }
                    if run.len() > 1 {
                        c.line(&run, [94, 201, 98]);
                        *by.entry("limit".to_string()).or_default() += 1;
                        feats.push(json!({ "type": "Feature", "id": format!("osm:relation/{id}#{k:04}"), "geometry": { "type": "LineString", "coordinates": run.iter().map(|p| json!([r5(p.0), r5(p.1)])).collect::<Vec<_>>() },
                            "properties": { "name": name, "kind": "limit" } }));
                        k += 1;
                    }
                    run.clear();
                }
            }
        }
    }
    let lineage = if small { "Overpass query for place nodes of seven kinds and for administrative boundaries of level 8; a boundary is kept as the runs of it that pass through the window." } else { "Overpass query for place nodes of seven kinds. The window is too large to ask for city limits, so it has none." };
    put_osm(ctx, coll, CollMeta { path: coll, title: "Place names and city limits from OpenStreetMap",
        description: "The named places of a window as points (`kind` is city, town, suburb, neighbourhood, village, quarter or hamlet), and the limits of its cities and towns as lines (`kind` is `limit`). Enough to label a map. Limits are present only for windows under a tenth of a square degree.",
        license: OSM.0, terms: OSM.1, attribution: OSM.2, provider: "OpenStreetMap contributors", provider_url: "https://www.openstreetmap.org/copyright",
        keywords: &["names", "places", "boundaries", "openstreetmap", "vector"], related: &[("GeoNames", "https://www.geonames.org/")],
        kind: "snapshot", public: true, extra: json!({ "esim:schema": "names-1" }) }, "names-1", "names.geojson.gz", pid, pl, feats, c, by, "place names and city limits", lineage, req)
}

fn osm_shore(ctx: &mut Ctx, req: &Value) -> Result<String, String> {
    let (pid, pl) = place(ctx.places, req)?;
    let coll = "shore/osm";
    if held(ctx, coll, pid, &pl.window) { return Ok("already held".into()); }
    let els = overpass_window(&ctx.cache, &pl.window, &|s, w, n, e| format!("[out:json][timeout:180];(way[\"natural\"=\"coastline\"]({s},{w},{n},{e});way[\"man_made\"~\"^(breakwater|groyne|pier)$\"]({s},{w},{n},{e}););out geom;"))?;
    let mut feats = Vec::new();
    let mut c = Canvas::new(pl.window.bbox(), 1000);
    let mut by: BTreeMap<String, u64> = BTreeMap::new();
    for e in &els {
        let line = geometry(e);
        if e["type"] != "way" || line.len() < 2 || !line.iter().any(|p| pl.window.holds(p.0, p.1)) { continue; }
        let kind = tag(e, "man_made").unwrap_or("coastline");
        *by.entry(kind.to_string()).or_default() += 1;
        c.line(&line, if kind == "coastline" { [70, 130, 150] } else { [253, 231, 37] });
        // full precision: a shoreline model measures along these lines
        feats.push(json!({ "type": "Feature", "id": format!("osm:way/{}", e["id"].as_i64().unwrap_or(0)),
            "geometry": { "type": "LineString", "coordinates": line.iter().map(|p| json!([p.0, p.1])).collect::<Vec<_>>() },
            "properties": { "kind": kind, "name": tag(e, "name") } }));
    }
    put_osm(ctx, coll, CollMeta { path: coll, title: "Coastline and shore works from OpenStreetMap",
        description: "The coastline of a window as OpenStreetMap draws it (land on the left of each line's direction), and the works built on it: `kind` is coastline, breakwater, groyne or pier. Lines that leave the window are kept whole.",
        license: OSM.0, terms: OSM.1, attribution: OSM.2, provider: "OpenStreetMap contributors", provider_url: "https://www.openstreetmap.org/copyright",
        keywords: &["coast", "shoreline", "breakwater", "openstreetmap", "vector"], related: &[("OSM coastline data", "https://osmdata.openstreetmap.de/data/coastlines.html")],
        kind: "snapshot", public: true, extra: json!({ "esim:schema": "shore-1" }) }, "shore-1", "shore.geojson.gz", pid, pl, feats, c, by, "coastline and shore works",
        "Overpass query for ways tagged natural=coastline or man_made breakwater, groyne or pier, asked in zoom-12 pieces; ways with a point in the window kept whole, at the map's own precision.", req)
}

fn osm_water(ctx: &mut Ctx, req: &Value) -> Result<String, String> {
    let (pid, pl) = place(ctx.places, req)?;
    let coll = "water/osm";
    if held(ctx, coll, pid, &pl.window) { return Ok("already held".into()); }
    let els = overpass_window(&ctx.cache, &pl.window, &|s, w, n, e| format!("[out:json][timeout:180];way[\"waterway\"]({s},{w},{n},{e});out geom;"))?;
    let mut feats = Vec::new();
    let mut c = Canvas::new(pl.window.bbox(), 1000);
    let mut by: BTreeMap<String, u64> = BTreeMap::new();
    for e in &els {
        let line = geometry(e);
        if e["type"] != "way" || line.len() < 2 || !line.iter().any(|p| pl.window.holds(p.0, p.1)) { continue; }
        let kind = tag(e, "waterway").unwrap_or("");
        let covered = tag(e, "tunnel").map_or(false, |t| t != "no");
        *by.entry(kind.to_string()).or_default() += 1;
        c.line(&line, if covered { [253, 231, 37] } else { [70, 130, 150] });
        feats.push(json!({ "type": "Feature", "id": format!("osm:way/{}", e["id"].as_i64().unwrap_or(0)),
            "geometry": { "type": "LineString", "coordinates": line.iter().map(|p| json!([p.0, p.1])).collect::<Vec<_>>() },
            "properties": { "kind": kind, "name": tag(e, "name"), "tunnel": covered, "intermittent": tag(e, "intermittent").map_or(false, |t| t == "yes") } }));
    }
    put_osm(ctx, coll, CollMeta { path: coll, title: "Waterways from OpenStreetMap",
        description: "The rivers, streams, drains, ditches and canals of a window as OpenStreetMap draws them, each a line in the direction of flow. `kind` is the map's `waterway` value; `tunnel` is true where the water runs in a culvert or a pipe. The map knows the watercourses someone has drawn, which in a town is far from every pipe.",
        license: OSM.0, terms: OSM.1, attribution: OSM.2, provider: "OpenStreetMap contributors", provider_url: "https://www.openstreetmap.org/copyright",
        keywords: &["water", "streams", "culverts", "drainage", "openstreetmap", "vector"], related: &[("USGS National Hydrography Dataset", "https://www.usgs.gov/national-hydrography")],
        kind: "snapshot", public: true, extra: json!({ "esim:schema": "water-1" }) }, "water-1", "water.geojson.gz", pid, pl, feats, c, by, "waterways",
        "Overpass query for ways tagged waterway, asked in zoom-12 pieces; ways with a point in the window kept whole, at the map's own precision.", req)
}

// ---- deposits and pointers ----------------------------------------------------------------------------------

fn file(ctx: &mut Ctx, req: &Value) -> Result<String, String> {
    let (coll, from) = (need(req, "collection")?, need(req, "from")?);
    if coll.split('/').count() != 2 || coll.contains("..") { return Err(format!("{coll}: a collection is <plane>/<name>")); }
    let dir = match s(req, "place") { Some(p) => format!("{p}/{}", s(req, "date").map(String::from).unwrap_or_else(today)), None => s(req, "date").map(String::from).unwrap_or_else(today) };
    if ctx.cat.colls.get(coll).map_or(false, |c| c.items.contains_key(&crate::stac::item_id(&dir)) || (!ctx.refresh && !c.items.is_empty() && s(req, "date").is_none())) { return Ok("already held".into()); }
    // `held` names a copy already on this machine, fetched from `from` on `date`: it is deposited as it is, so the
    // product is the bytes that were in use, not what the source serves today. Without it the source is asked.
    let bytes = match s(req, "held").filter(|h| std::path::Path::new(h).is_file()) {
        Some(h) => std::fs::read(h).map_err(|e| format!("{h}: {e}"))?,
        None if s(req, "held").is_some() && s(req, "date").is_some() => return Err(format!("{}: the held copy is not on this machine, and the source would give today's bytes under an older date", s(req, "held").unwrap_or(""))),
        None => if from.starts_with("http://") || from.starts_with("https://") { crate::net::get(from)? } else { std::fs::read(from).map_err(|e| format!("{from}: {e}"))? },
    };
    let day = s(req, "date").map(String::from).unwrap_or_else(today);
    if bytes.is_empty() { return Err(format!("{from}: empty")); }
    let name = s(req, "as").map(String::from).unwrap_or_else(|| from.rsplit('/').next().unwrap_or("data").split('?').next().unwrap_or("data").to_string());
    let kw = strs(req, "keywords");
    ctx.cat.collection(&CollMeta { path: coll, title: need(req, "title")?, description: need(req, "description")?, license: need(req, "license")?, terms: s(req, "terms").unwrap_or(""),
        attribution: s(req, "attribution").unwrap_or(""), provider: need(req, "source")?, provider_url: s(req, "source_url").unwrap_or(if from.starts_with("http") { from } else { "" }),
        keywords: &kw.iter().map(|k| k.as_str()).collect::<Vec<_>>(), related: &[], kind: s(req, "kind").unwrap_or("record"),
        public: req.get("public").and_then(|p| p.as_bool()).unwrap_or(true), extra: json!({}) });
    let places = ctx.places;
    let pl = s(req, "place").and_then(|p| places.get(p));
    let mut props = Map::new();
    if let (Some(a), Some(b)) = (s(req, "start"), s(req, "end")) { props.insert("start_datetime".into(), json!(a)); props.insert("end_datetime".into(), json!(b)); }
    ctx.cat.add_item(ctx.store, ItemIn { coll, dir, bbox: pl.map(|p| p.window.bbox()), datetime: format!("{day}T00:00:00Z"), title: format!("{}, {day}", need(req, "title")?),
        description: format!("As fetched on {day}."), place: s(req, "place"), props,
        assets: vec![AssetIn { key: "data", file: &name, media: crate::store::content_type(&name), roles: &["data"], title: &name, bytes: &bytes }],
        derived_from: vec![], via: if from.starts_with("http") { Some(from) } else { None }, request: req })?;
    Ok(format!("{} bytes", bytes.len()))
}

fn upstream(ctx: &mut Ctx, req: &Value) -> Result<String, String> {
    let kw = strs(req, "keywords");
    ctx.cat.collection(&CollMeta { path: need(req, "collection")?, title: need(req, "title")?, description: need(req, "description")?, license: need(req, "license")?,
        terms: s(req, "terms").unwrap_or(""), attribution: s(req, "attribution").unwrap_or(""), provider: need(req, "source")?, provider_url: s(req, "source_url").unwrap_or(""),
        keywords: &kw.iter().map(|k| k.as_str()).collect::<Vec<_>>(), related: &[], kind: "upstream", public: true,
        extra: json!({ "esim:url_template": need(req, "url_template")?, "esim:format": s(req, "format") }) });
    ctx.cat.save(ctx.store)?;
    Ok("listed; nothing copied".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lengths() {
        assert_eq!(metres("12"), Some(12.0));
        assert_eq!(metres("12.5 m"), Some(12.5));
        assert!((metres("40 ft").unwrap() - 12.192).abs() < 1e-9);
        assert!((metres("40'").unwrap() - 12.192).abs() < 1e-9);
        assert_eq!(metres("tall"), None);
        assert_eq!(metres("3 storeys"), None);
    }
    #[test]
    fn a_building_survives_the_file() {
        let b = B { id: "osm:way/1".into(), ring: vec![(1.0, 2.0), (1.001, 2.0), (1.001, 2.001)], h: Some(7.26), from: Some("tag".into()), levels: Some(2.0), kind: Some("house".into()), name: None, extra: Map::new() };
        let f = building_feature(&b);
        assert_eq!(f["geometry"]["coordinates"][0].as_array().unwrap().len(), 4);
        let back = building_of(&f).unwrap();
        assert_eq!(back.ring.len(), 4); assert_eq!(back.h, Some(7.3)); assert_eq!(back.from.as_deref(), Some("tag"));
    }
    fn sq(x: f64, side: f64, h: f64) -> B { B { id: String::new(), ring: vec![(x, 0.0), (x + side, 0.0), (x + side, side), (x, side)], h: Some(h), from: None, levels: None, kind: None, name: None, extra: Map::new() } }
    #[test]
    fn a_height_is_found_at_the_same_place_or_close_by() {
        let f = Finder::new(Sheet::at(0.0, 0.0), 60.0, &[sq(0.0, 0.0001, 5.0), sq(0.001, 0.0001, 20.0)]);
        assert_eq!(f.of(&sq(0.0, 0.0001, 0.0).ring), Some(5.0));
        assert_eq!(f.of(&sq(0.001, 0.0001, 0.0).ring), Some(20.0));
        assert_eq!(f.of(&sq(0.000105, 0.0001, 0.0).ring), Some(5.0));  // beside the first, middles under 12 m apart
        assert_eq!(f.of(&sq(0.0005, 0.0001, 0.0).ring), None);
    }
    #[test]
    fn a_podium_does_not_take_its_tower() {
        // theirs: a tower 22 m square standing in the middle of a podium 110 m square, and nothing else
        let tower = B { ring: vec![(0.0004, 0.0004), (0.0006, 0.0004), (0.0006, 0.0006), (0.0004, 0.0006)], ..sq(0.0, 0.0, 115.7) };
        let f = Finder::new(Sheet::at(0.0, 0.0), 60.0, &[tower.clone()]);
        assert_eq!(f.of(&sq(0.0, 0.001, 0.0).ring), None);              // our podium: the tower covers a twenty-fifth of it
        assert_eq!(f.of(&tower.ring), Some(115.7));                     // our tower
        // with their own podium outline as well, each of ours finds its like
        let f = Finder::new(Sheet::at(0.0, 0.0), 60.0, &[tower.clone(), sq(0.0, 0.001, 9.0)]);
        assert_eq!(f.of(&sq(0.0, 0.001, 0.0).ring), Some(9.0));
        assert_eq!(f.of(&tower.ring), Some(115.7));
        // a small part of ours inside a large outline of theirs takes its height
        assert_eq!(f.of(&[(0.0001, 0.0001), (0.0002, 0.0001), (0.0002, 0.0002), (0.0001, 0.0002)]), Some(9.0));
    }
}
