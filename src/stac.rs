//! The catalogue, written as a static STAC 1.1 catalogue (stacspec.org): plain JSON files in the store, joined by
//! relative links, so the whole tree can be copied anywhere and still read. No part of it names its own address.
//!
//!   catalog.json                                   the root
//!   <plane>/catalog.json                           a plane: one kind of thing (buildings, roads, tables ...)
//!   <plane>/<source>/collection.json               a collection: one source or method within the plane
//!   <plane>/<source>/items.json                    every item of the collection in one GeoJSON file
//!   <plane>/<source>/<place>/<date>/<id>.json      an item: one product, with its files beside it
//!   places/<place>/catalog.json                    a place: everything held for it, across planes
//!   places/regions/<region>/catalog.json           a region: the regions and places within it (docs/regions.md)
//!
//! An item is never changed once written. A newer answer is a new item with a newer date.

use crate::store::{sha256_hex, today, Store};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub const STAC: &str = "1.1.0";
const EXT_FILE: &str = "https://stac-extensions.github.io/file/v2.1.0/schema.json";
const EXT_PROC: &str = "https://stac-extensions.github.io/processing/v1.2.0/schema.json";

/// The planes: each is a contract a reader can rely on whatever the source.
pub const PLANES: &[(&str, &str, &str)] = &[
    ("buildings", "Buildings", "Building outlines as GeoJSON polygons (schema buildings-1). Each feature has `height_m` and `height_source`, which says where the height came from: survey, lidar, tag, levels, ml, neighbours, estimate, or null when the source states none."),
    ("roads", "Roads and paths", "Ways as GeoJSON lines (schema roads-1) with `class`, `name`, `ref`, `bridge`, `tunnel`, `oneway` (in products made from 28 November 2026) and `lanes`."),
    ("names", "Place names", "Named places as points and city limits as lines. Products made here follow schema names-1 (`name` and `kind`); a publisher's own file keeps its own fields, and its collection says so."),
    ("outlines", "Outlines", "The outlines of countries and other large areas over the whole globe, as their publisher serves them."),
    ("shore", "Coast and shore", "The coastline and the works built on it as GeoJSON lines (schema shore-1), with `kind` and `name`."),
    ("water", "Waterways", "Rivers, streams, drains and ditches as GeoJSON lines (schema water-1), with `kind`, `name` and `tunnel`."),
    ("elevation", "Elevation", "Height of the ground or the surface above a stated datum."),
    ("landcover", "Land cover", "What covers the ground, as classes on a grid or as mapped patches with a class each."),
    ("trees", "Trees", "Individual mapped trees as points, with what the inventory says of each (species, trunk size)."),
    ("weather", "Weather", "Wind, temperature, humidity and rain, observed or analysed."),
    ("tables", "Reference tables", "Small tables with no map: emissions, concentrations, temperature records."),
    ("records", "Records of events", "Files prepared by hand from an agency's archive for one event or place."),
];

pub struct Coll { pub meta: Value, pub items: BTreeMap<String, Value> }
#[derive(Default)]
pub struct Catalog { pub colls: BTreeMap<String, Coll>, pub places: BTreeMap<String, Value>,
    /// Named regions that places lie within: id to { title, rank, scheme, within, aliases, code }. docs/regions.md.
    pub regions: BTreeMap<String, Value> }

/// The ranks of a region, widest first. The four are those of github.com/DiveSight/dive-topology.
pub const RANKS: &[&str] = &["major", "country", "area", "subarea"];
fn strs(v: &Value) -> Vec<String> { v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() }

/// What a recipe says about the collection it writes into.
pub struct CollMeta<'a> {
    pub path: &'a str, pub title: &'a str, pub description: &'a str,
    /// An SPDX identifier, or "other" with the terms in `terms`.
    pub license: &'a str, pub terms: &'a str, pub attribution: &'a str,
    pub provider: &'a str, pub provider_url: &'a str,
    pub keywords: &'a [&'a str], pub related: &'a [(&'a str, &'a str)],
    /// snapshot, derivation, record or upstream: how its items stand in time.
    pub kind: &'a str, pub public: bool, pub extra: Value,
}

pub struct AssetIn<'a> { pub key: &'a str, pub file: &'a str, pub media: &'a str, pub roles: &'a [&'a str], pub title: &'a str, pub bytes: &'a [u8] }
pub struct ItemIn<'a> {
    pub coll: &'a str, pub dir: String, pub bbox: Option<[f64; 4]>, pub datetime: String,
    pub title: String, pub description: String, pub place: Option<&'a str>, pub props: Map<String, Value>,
    pub assets: Vec<AssetIn<'a>>, pub derived_from: Vec<String>, pub via: Option<&'a str>, pub request: &'a Value,
}

/// A relative address from a folder to a file, both written from the store's root.
pub fn rel(from_dir: &str, to: &str) -> String {
    let a: Vec<&str> = from_dir.split('/').filter(|s| !s.is_empty()).collect();
    let b: Vec<&str> = to.split('/').collect();
    let same = a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count().min(b.len() - 1);
    let mut out: Vec<&str> = vec![".."; a.len() - same];
    out.extend_from_slice(&b[same..]);
    if a.len() == same { format!("./{}", out.join("/")) } else { out.join("/") }
}
fn link(rel_: &str, from_dir: &str, to: &str, title: Option<&str>) -> Value {
    let mut l = json!({ "rel": rel_, "href": rel(from_dir, to), "type": if to.ends_with("items.json") { "application/geo+json" } else { "application/json" } });
    if let Some(t) = title { l["title"] = json!(t); }
    l
}
pub fn item_id(dir: &str) -> String { dir.replace('/', "-") }
pub fn item_json_path(coll: &str, dir: &str) -> String { format!("{coll}/{dir}/{}.json", item_id(dir)) }
fn box_polygon(b: &[f64; 4]) -> Value {
    json!({ "type": "Polygon", "coordinates": [[[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]], [b[0], b[1]]]] })
}

impl Catalog {
    pub fn load(store: &Store) -> Result<Catalog, String> {
        let mut c = Catalog::default();
        let Some(root) = store.get("catalog.json")? else { return Ok(c) };
        let root: Value = serde_json::from_slice(&root).map_err(|e| format!("catalog.json: {e}"))?;
        for p in root["esim:collections"].as_array().cloned().unwrap_or_default() {
            let path = p.as_str().unwrap_or_default().to_string();
            let meta = store.get(&format!("{path}/collection.json"))?.ok_or(format!("{path}/collection.json is listed and missing"))?;
            let meta: Value = serde_json::from_slice(&meta).map_err(|e| format!("{path}/collection.json: {e}"))?;
            let mut items = BTreeMap::new();
            if let Some(b) = store.get(&format!("{path}/items.json"))? {
                let fc: Value = serde_json::from_slice(&b).map_err(|e| format!("{path}/items.json: {e}"))?;
                for f in fc["features"].as_array().cloned().unwrap_or_default() { items.insert(f["id"].as_str().unwrap_or_default().to_string(), f); }
            }
            c.colls.insert(path, Coll { meta, items });
        }
        if let Some(b) = store.get("places/places.json")? {
            let v: Value = serde_json::from_slice(&b).map_err(|e| format!("places/places.json: {e}"))?;
            for (k, p) in v.as_object().cloned().unwrap_or_default() { c.places.insert(k, p); }
        }
        if let Some(b) = store.get("places/regions.json")? {
            let v: Value = serde_json::from_slice(&b).map_err(|e| format!("places/regions.json: {e}"))?;
            for (k, r) in v.as_object().cloned().unwrap_or_default() { c.regions.insert(k, r); }
        }
        Ok(c)
    }

    /// Make the collection if it is new; its stated terms and description are refreshed either way.
    pub fn collection(&mut self, m: &CollMeta) {
        let id = m.path.replace('/', "-");
        let mut meta = json!({
            "type": "Collection", "stac_version": STAC, "id": id, "title": m.title, "description": m.description, "license": m.license,
            "keywords": m.keywords, "providers": [{ "name": m.provider, "roles": ["licensor", "producer"], "url": m.provider_url },
                { "name": "esimv1-data", "roles": ["processor", "host"], "url": "https://github.com/anselm/esimv1-data" }],
            "esim:plane": m.path.split('/').next().unwrap_or(""), "esim:kind": m.kind, "esim:public": m.public, "esim:terms": m.terms, "esim:attribution": m.attribution,
            "esim:related": m.related.iter().map(|(t, u)| json!({ "title": t, "href": u })).collect::<Vec<_>>(),
        });
        if let Some(o) = m.extra.as_object() { for (k, v) in o { meta[k] = v.clone(); } }
        let created = self.colls.get(m.path).and_then(|c| c.meta["esim:created"].as_str().map(String::from)).unwrap_or_else(today);
        meta["esim:created"] = json!(created);
        match self.colls.get_mut(m.path) { Some(c) => c.meta = meta, None => { self.colls.insert(m.path.to_string(), Coll { meta, items: BTreeMap::new() }); } }
    }

    /// Write an item's files and its entry. Refuses to replace an item that exists: products are never changed in place.
    pub fn add_item(&mut self, store: &Store, it: ItemIn) -> Result<String, String> {
        let id = item_id(&it.dir);
        let coll = self.colls.get(it.coll).ok_or(format!("no collection {}", it.coll))?;
        if coll.items.contains_key(&id) { return Err(format!("{}/{} exists and is not rebuilt in place", it.coll, it.dir)); }
        let dir = format!("{}/{}", it.coll, it.dir);
        let now = format!("{}T00:00:00Z", today());
        let mut assets = Map::new();
        for a in &it.assets {
            store.put(&format!("{dir}/{}", a.file), a.bytes, a.media)?;
            assets.insert(a.key.to_string(), json!({ "href": format!("./{}", a.file), "type": a.media, "title": a.title, "roles": a.roles,
                "file:checksum": format!("1220{}", sha256_hex(a.bytes)), "file:size": a.bytes.len() }));
        }
        let mut props = it.props;
        props.insert("datetime".into(), json!(it.datetime));
        props.insert("created".into(), json!(now)); props.insert("updated".into(), json!(now));
        props.insert("title".into(), json!(it.title)); props.insert("description".into(), json!(it.description));
        props.insert("processing:software".into(), json!({ "esim-data": env!("CARGO_PKG_VERSION") }));
        props.insert("esim:dir".into(), json!(dir)); props.insert("esim:kind".into(), coll.meta["esim:kind"].clone());
        props.insert("esim:public".into(), coll.meta["esim:public"].clone());
        if let Some(p) = it.place { props.insert("esim:place".into(), json!(p)); }
        props.insert("esim:request".into(), it.request.clone());
        let mut links = vec![link("root", &dir, "catalog.json", None), link("parent", &dir, &format!("{}/collection.json", it.coll), None),
            link("collection", &dir, &format!("{}/collection.json", it.coll), None)];
        for d in &it.derived_from { links.push(link("derived_from", &dir, d, None)); }
        if let Some(v) = it.via { links.push(json!({ "rel": "via", "href": v })); }
        let mut item = json!({ "type": "Feature", "stac_version": STAC, "stac_extensions": [EXT_FILE, EXT_PROC], "id": id, "collection": coll.meta["id"],
            "geometry": it.bbox.as_ref().map(box_polygon), "properties": props, "links": links, "assets": assets });
        if let Some(b) = it.bbox { item["bbox"] = json!(b); }
        let path = item_json_path(it.coll, &it.dir);
        store.put(&path, serde_json::to_string_pretty(&item).unwrap().as_bytes(), "application/geo+json")?;
        self.colls.get_mut(it.coll).unwrap().items.insert(id, item);
        self.save(store)?;
        Ok(path)
    }

    /// Take the places of a list, with the regions each lies within, and the list's regions. The regions of the list
    /// replace those held; every `within` must name a region, and no region may lie within itself.
    pub fn take_places(&mut self, places: &BTreeMap<String, crate::recipes::Place>, topo: (BTreeMap<String, Value>, BTreeMap<String, Value>)) -> Result<(), String> {
        let (within, regions) = topo;
        for (id, r) in &regions {
            if !RANKS.contains(&r["rank"].as_str().unwrap_or("")) { return Err(format!("region {id}: rank is one of {}", RANKS.join(", "))); }
            if !["formal", "colloquial"].contains(&r["scheme"].as_str().unwrap_or("")) { return Err(format!("region {id}: scheme is formal or colloquial")); }
            if r["title"].as_str().is_none() { return Err(format!("region {id}: needs a title")); }
            for w in strs(&r["within"]) { if !regions.contains_key(&w) { return Err(format!("region {id}: within {w}, which is not a region in the list")); } }
            if regions.contains_key(id) && places.contains_key(id) { return Err(format!("{id} is both a place and a region")); }
        }
        self.regions = regions;
        for id in self.regions.keys() { if self.above(&strs(&self.regions[id]["within"])).contains(id) { return Err(format!("region {id} lies within itself")); } }
        for (id, p) in places {
            let w = strs(&within[id]);
            for r in &w { if !self.regions.contains_key(r) { return Err(format!("place {id}: within {r}, which is not a region in the list")); } }
            self.places.insert(id.clone(), json!({ "title": p.title, "bbox": p.window.bbox(), "within": w }));
        }
        Ok(())
    }

    /// The regions named and every region above them, each once, narrowest rank first.
    pub fn above(&self, direct: &[String]) -> Vec<String> {
        let (mut out, mut todo): (Vec<String>, Vec<String>) = (Vec::new(), direct.to_vec());
        while let Some(id) = todo.pop() {
            if out.contains(&id) || !self.regions.contains_key(&id) { continue; }
            todo.extend(strs(&self.regions[&id]["within"]));
            out.push(id);
        }
        let rank = |id: &String| RANKS.iter().position(|r| Some(*r) == self.regions[id]["rank"].as_str()).unwrap_or(0);
        out.sort_by_key(|id| (std::cmp::Reverse(rank(id)), self.regions[id]["scheme"].as_str() != Some("formal"), id.clone()));
        out
    }

    /// Write every listing: collections, planes, places, the root and the page. Items themselves are written once, when made.
    pub fn save(&self, store: &Store) -> Result<(), String> {
        let put = |path: &str, v: &Value| store.put(path, serde_json::to_string_pretty(v).unwrap().as_bytes(), "application/json");
        let mut by_plane: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for (path, c) in &self.colls {
            by_plane.entry(path.split('/').next().unwrap_or("").to_string()).or_default().push(path);
            let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
            let mut times: Vec<&str> = Vec::new();
            for i in c.items.values() {
                if let Some(x) = i["bbox"].as_array() { let x: Vec<f64> = x.iter().filter_map(|v| v.as_f64()).collect(); if x.len() == 4 { b = [b[0].min(x[0]), b[1].min(x[1]), b[2].max(x[2]), b[3].max(x[3])]; } }
                if let Some(t) = i["properties"]["datetime"].as_str() { times.push(t); }
            }
            times.sort();
            let mut doc = c.meta.clone();
            doc["stac_extensions"] = json!([]);
            doc["extent"] = json!({ "spatial": { "bbox": [if b[0] == f64::MAX { [-180.0, -90.0, 180.0, 90.0] } else { b }] },
                "temporal": { "interval": [[times.first(), times.last()]] } });
            let mut links = vec![link("root", path, "catalog.json", None), link("parent", path, &format!("{}/catalog.json", doc["esim:plane"].as_str().unwrap_or("")), None)];
            if !c.items.is_empty() { links.push(link("items", path, &format!("{path}/items.json"), Some("Every item in one file"))); }
            for (id, i) in &c.items { links.push(link("item", path, &format!("{}/{id}.json", i["properties"]["esim:dir"].as_str().unwrap_or("")), i["properties"]["title"].as_str())); }
            for r in doc["esim:related"].as_array().cloned().unwrap_or_default() { links.push(json!({ "rel": "related", "href": r["href"], "title": r["title"] })); }
            doc["links"] = json!(links);
            put(&format!("{path}/collection.json"), &doc)?;
            put(&format!("{path}/items.json"), &json!({ "type": "FeatureCollection", "features": c.items.values().collect::<Vec<_>>() }))?;
        }
        let mut root_links = vec![json!({ "rel": "root", "href": "./catalog.json", "type": "application/json" })];
        for (plane, colls) in &by_plane {
            let (title, desc) = PLANES.iter().find(|p| p.0 == plane).map(|p| (p.1, p.2)).unwrap_or((plane.as_str(), "A plane without a written contract yet."));
            let mut links = vec![link("root", plane, "catalog.json", None), link("parent", plane, "catalog.json", None)];
            for c in colls { links.push(link("child", plane, &format!("{c}/collection.json"), self.colls[*c].meta["title"].as_str())); }
            put(&format!("{plane}/catalog.json"), &json!({ "type": "Catalog", "stac_version": STAC, "id": plane, "title": title, "description": desc, "links": links }))?;
            root_links.push(link("child", "", &format!("{plane}/catalog.json"), Some(title)));
        }
        // a place gathers items across planes; the same items stay in their collections
        let mut place_links = vec![link("root", "places", "catalog.json", None), link("parent", "places", "catalog.json", None)];
        let bbox_of = |p: &Value| -> Option<[f64; 4]> { let b: Vec<f64> = p["bbox"].as_array()?.iter().filter_map(|x| x.as_f64()).collect(); (b.len() == 4).then(|| [b[0], b[1], b[2], b[3]]) };
        for (id, p) in &self.places {
            let dir = format!("places/{id}");
            let within = strs(&p["within"]);
            // the catalogue above a place is its first region; a place in no region hangs from the list of places
            let up = within.first().map(|r| format!("places/regions/{r}/catalog.json")).unwrap_or("places/catalog.json".into());
            let mut links = vec![link("root", &dir, "catalog.json", None), link("parent", &dir, &up, None)];
            for r in within.iter().skip(1) { links.push(link("related", &dir, &format!("places/regions/{r}/catalog.json"), self.regions[r]["title"].as_str())); }
            // another place whose window holds this one whole
            let inside: Vec<&String> = self.places.iter().filter(|(o, q)| *o != id && match (bbox_of(p), bbox_of(q)) { (Some(a), Some(b)) => b[0] <= a[0] && b[1] <= a[1] && b[2] >= a[2] && b[3] >= a[3], _ => false }).map(|(o, _)| o).collect();
            for o in &inside { links.push(link("related", &dir, &format!("places/{o}/catalog.json"), Some(&format!("A wider window that holds this one: {}", self.places[*o]["title"].as_str().unwrap_or(o))))); }
            for (path, c) in &self.colls { for (iid, i) in &c.items {
                if i["properties"]["esim:place"].as_str() == Some(id) { links.push(link("item", &dir, &format!("{}/{iid}.json", i["properties"]["esim:dir"].as_str().unwrap_or("")), Some(&format!("{path}: {}", i["properties"]["title"].as_str().unwrap_or(""))))); }
            } }
            put(&format!("{dir}/catalog.json"), &json!({ "type": "Catalog", "stac_version": STAC, "id": format!("place-{id}"), "title": p["title"],
                "description": format!("Everything held for {}, across planes.", p["title"].as_str().unwrap_or(id)), "esim:bbox": p["bbox"],
                "esim:within": within, "esim:regions": self.above(&within), "esim:inside": inside, "links": links }))?;
            if within.is_empty() { place_links.push(link("child", "places", &format!("{dir}/catalog.json"), p["title"].as_str())); }
        }
        // a region gathers the regions and places that say they lie within it
        for (id, r) in &self.regions {
            let dir = format!("places/regions/{id}");
            let within = strs(&r["within"]);
            let up = within.first().map(|w| format!("places/regions/{w}/catalog.json")).unwrap_or("places/catalog.json".into());
            let mut links = vec![link("root", &dir, "catalog.json", None), link("parent", &dir, &up, None)];
            for w in within.iter().skip(1) { links.push(link("related", &dir, &format!("places/regions/{w}/catalog.json"), self.regions[w]["title"].as_str())); }
            for (o, q) in &self.regions { if strs(&q["within"]).contains(id) { links.push(link("child", &dir, &format!("places/regions/{o}/catalog.json"), q["title"].as_str())); } }
            let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
            for (o, p) in &self.places {
                let w = strs(&p["within"]);
                if w.contains(id) { links.push(link("child", &dir, &format!("places/{o}/catalog.json"), p["title"].as_str())); }
                if self.above(&w).contains(id) { if let Some(x) = bbox_of(p) { b = [b[0].min(x[0]), b[1].min(x[1]), b[2].max(x[2]), b[3].max(x[3])]; } }
            }
            put(&format!("{dir}/catalog.json"), &json!({ "type": "Catalog", "stac_version": STAC, "id": format!("region-{id}"), "title": r["title"],
                "description": format!("{}: the regions and places held that lie within it. A {} region ({}).", r["title"].as_str().unwrap_or(id), r["scheme"].as_str().unwrap_or(""), r["rank"].as_str().unwrap_or("")),
                "esim:rank": r["rank"], "esim:scheme": r["scheme"], "esim:code": r["code"], "esim:aliases": r["aliases"], "esim:within": within,
                "esim:bbox": if b[0] == f64::MAX { Value::Null } else { json!(b) }, "links": links }))?;
            if within.is_empty() { place_links.push(link("child", "places", &format!("{dir}/catalog.json"), r["title"].as_str())); }
        }
        if !self.places.is_empty() {
            put("places/catalog.json", &json!({ "type": "Catalog", "stac_version": STAC, "id": "places", "title": "Places", "description": "Named windows on the ground, reached through the regions they lie within, widest region first. A product made for a place carries the place's name in its address. Every place in one file: places.json; every region: regions.json.", "links": place_links }))?;
            put("places/places.json", &json!(self.places))?;
            put("places/regions.json", &json!(self.regions))?;
            root_links.push(link("child", "", "places/catalog.json", Some("Places")));
        }
        put("catalog.json", &json!({ "type": "Catalog", "stac_version": STAC, "id": "esimv1-data", "title": "Terrestrial simulation data warehouse",
            "description": "Small data products made from open sources for whole-system simulations: building outlines with heights, roads, reference tables, records of events. Each product has a fixed address, a stated source and terms, and a checksum.",
            "esim:collections": self.colls.keys().collect::<Vec<_>>(), "esim:updated": today(), "links": root_links }))?;
        // the one-file 3D reader the page links each buildings product to
        store.put("view/massing.html", include_str!("../examples/massing.html").as_bytes(), "text/html; charset=utf-8")?;
        // the picture of the Earth the page's globe wears: NASA's Blue Marble, public domain
        store.put("view/earth.jpg", include_bytes!("page/earth.jpg"), "image/jpeg")?;
        // questions about the store, and what it might become
        store.put("faq.html", include_str!("page/faq.html").as_bytes(), "text/html; charset=utf-8")?;
        store.put("index.html", crate::page::render(self).as_bytes(), "text/html; charset=utf-8")
    }

    /// The newest item of a collection made for a place (not after `as_of`, when given).
    pub fn latest(&self, coll: &str, place: &str, as_of: Option<&str>) -> Option<&Value> {
        let mut v: Vec<&Value> = self.colls.get(coll)?.items.values().filter(|i| i["properties"]["esim:place"].as_str() == Some(place))
            .filter(|i| as_of.map_or(true, |d| i["properties"]["datetime"].as_str().map_or(true, |t| &t[..t.len().min(10)] <= d))).collect();
        v.sort_by_key(|i| i["properties"]["datetime"].as_str().unwrap_or("").to_string());
        v.pop()
    }

    /// Items of a plane (`buildings`) or one collection (`buildings/osm`) that hold a whole window, best first:
    /// by the order of `prefer` (collection paths), then newest.
    pub fn find(&self, what: &str, w: &crate::tile::Window, prefer: &[String], as_of: Option<&str>) -> Vec<(&str, &Value)> {
        let mut v: Vec<(&str, &Value)> = Vec::new();
        for (path, c) in &self.colls {
            if !(path == what || path.starts_with(&format!("{what}/"))) { continue; }
            for i in c.items.values() {
                let b: Vec<f64> = i["bbox"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
                if b.len() != 4 || b[0] > w.lon_w + 1e-9 || b[1] > w.lat_s + 1e-9 || b[2] < w.lon_e - 1e-9 || b[3] < w.lat_n - 1e-9 { continue; }
                if let Some(d) = as_of { if i["properties"]["datetime"].as_str().map_or(false, |t| &t[..10] > d) { continue; } }
                v.push((path, i));
            }
        }
        v.sort_by_key(|(p, i)| (prefer.iter().position(|x| x == p).unwrap_or(usize::MAX), std::cmp::Reverse(i["properties"]["datetime"].as_str().unwrap_or("").to_string())));
        v
    }
}

/// The store path and SHA-256 of an item's asset.
pub fn asset(item: &Value, key: &str) -> Option<(String, String)> {
    let a = &item["assets"][key];
    let href = a["href"].as_str()?.trim_start_matches("./");
    Some((format!("{}/{href}", item["properties"]["esim:dir"].as_str()?), a["file:checksum"].as_str()?.strip_prefix("1220")?.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relative_addresses() {
        assert_eq!(rel("buildings/osm/sausalito/2026-11-27", "catalog.json"), "../../../../catalog.json");
        assert_eq!(rel("buildings/osm", "buildings/osm/items.json"), "./items.json");
        assert_eq!(rel("buildings/osm", "buildings/catalog.json"), "../catalog.json");
        assert_eq!(rel("", "buildings/catalog.json"), "./buildings/catalog.json");
        assert_eq!(rel("buildings/massing/p/d", "buildings/osm/p/d/p-d.json"), "../../../osm/p/d/p-d.json");
    }
    #[test]
    fn an_item_is_found_by_window_and_never_replaced() {
        let dir = std::env::temp_dir().join(format!("esim-data-test-{}", std::process::id()));
        let store = Store::open(dir.to_str().unwrap()).unwrap();
        let mut c = Catalog::default();
        c.collection(&CollMeta { path: "buildings/osm", title: "t", description: "d", license: "ODbL-1.0", terms: "", attribution: "", provider: "p", provider_url: "https://example.org",
            keywords: &[], related: &[], kind: "snapshot", public: true, extra: json!({}) });
        let req = json!({});
        let mk = |dir: &str| ItemIn { coll: "buildings/osm", dir: dir.into(), bbox: Some([-1.0, -1.0, 1.0, 1.0]), datetime: format!("{}T00:00:00Z", &dir[2..]), title: "x".into(), description: "y".into(),
            place: Some("p"), props: Map::new(), assets: vec![AssetIn { key: "data", file: "a.txt", media: "text/plain", roles: &["data"], title: "a", bytes: b"hello" }], derived_from: vec![], via: None, request: &req };
        c.add_item(&store, mk("p/2026-11-01")).unwrap();
        c.add_item(&store, mk("p/2026-11-27")).unwrap();
        assert!(c.add_item(&store, mk("p/2026-11-27")).is_err());
        let back = Catalog::load(&store).unwrap();
        let w = crate::tile::Window::from(&[-0.5, 0.5, -0.5, 0.5]).unwrap();
        let f = back.find("buildings", &w, &[], None);
        assert_eq!(f.len(), 2); assert_eq!(f[0].1["id"], "p-2026-11-27");
        assert_eq!(back.find("buildings", &w, &[], Some("2026-11-10"))[0].1["id"], "p-2026-11-01");
        assert!(back.find("buildings", &crate::tile::Window::from(&[-2.0, 0.5, -0.5, 0.5]).unwrap(), &[], None).is_empty());
        let (path, sha) = asset(f[0].1, "data").unwrap();
        assert_eq!(path, "buildings/osm/p/2026-11-27/a.txt");
        assert_eq!(sha, sha256_hex(b"hello"));
        assert_eq!(back.latest("buildings/osm", "p", None).unwrap()["id"], "p-2026-11-27");
        std::fs::remove_dir_all(dir).ok();
    }
}

#[cfg(test)]
mod region_tests {
    use super::*;
    fn region(rank: &str, scheme: &str, within: &[&str]) -> Value { json!({ "title": "x", "rank": rank, "scheme": scheme, "within": within }) }
    #[test]
    fn a_place_is_within_everything_above_its_regions_narrowest_first() {
        let mut c = Catalog::default();
        let regions: BTreeMap<String, Value> = [("na", region("major", "colloquial", &[])), ("us", region("country", "formal", &["na"])), ("us-ca", region("area", "formal", &["us"])),
            ("bay", region("area", "colloquial", &["us-ca"])), ("us-ca-marin", region("subarea", "formal", &["us-ca"]))].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        c.take_places(&BTreeMap::new(), (BTreeMap::new(), regions)).unwrap();
        assert_eq!(c.above(&["us-ca-marin".into(), "bay".into()]), ["us-ca-marin", "us-ca", "bay", "us", "na"]);
    }
    #[test]
    fn a_region_within_itself_or_within_nothing_known_is_refused() {
        let ring: BTreeMap<String, Value> = [("a", region("area", "formal", &["b"])), ("b", region("area", "formal", &["a"]))].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        assert!(Catalog::default().take_places(&BTreeMap::new(), (BTreeMap::new(), ring)).is_err());
        let lost: BTreeMap<String, Value> = [("a", region("area", "formal", &["nowhere"]))].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        assert!(Catalog::default().take_places(&BTreeMap::new(), (BTreeMap::new(), lost)).is_err());
    }
}
