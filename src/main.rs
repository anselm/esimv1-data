//! esim-data: builds data products from a list of requests, keeps them in a store, and catalogues them.
//!
//! There are two doors. Reading is files: a folder, a bucket or a web address, with no program on the far side.
//! Building is this command, run by whoever can write to the store, on requests written in a list that lives in
//! git. Nobody can make the service work by calling it, because the only thing listening is a file server.

mod geo;
mod net;
mod page;
mod recipes;
mod stac;
mod store;
mod tile;

use recipes::Place;
use stac::Catalog;
use std::collections::BTreeMap;
use store::Store;

const HELP: &str = "esim-data <command>

  build [--list products.toml] [--only text] [--refresh]   make every product the list asks for that the store lacks
  find <plane or collection> (--place id | --window lat_s,lat_n,lon_w,lon_e) [--prefer a,b] [--as-of 2026-11-27]
                                                           the products that hold a window, best first, with checksums (JSON)
  get <path> [--to file] [--unzip]                         fetch one file from the first store that has it; check it
  list                                                     what the store holds
  push <store>                                             copy this store's catalogue and its public products to another
  index                                                    rewrite the catalogue's listings and its page
  recipes                                                  what a request may ask for

  --store <store>    the store to build into and read (default $ESIM_DATA_STORE, else ./store)
  --stores a,b,c     for `get` and `find`: stores to try in order (default $ESIM_DATA_STORES, else the build store)
  A store is a folder, an http(s) address, or s3:<credentials file>[:prefix].";

struct Args { pos: Vec<String>, opt: BTreeMap<String, String> }
fn args() -> Args {
    let mut a = Args { pos: Vec::new(), opt: Default::default() };
    let mut it = std::env::args().skip(1).peekable();
    while let Some(x) = it.next() {
        if let Some(k) = x.strip_prefix("--") {
            let v = if matches!(k, "refresh" | "unzip") { "true".into() } else { it.next().unwrap_or_default() };
            a.opt.insert(k.to_string(), v);
        } else { a.pos.push(x); }
    }
    a
}

fn main() {
    if let Err(e) = real() { eprintln!("esim-data: {e}"); std::process::exit(1); }
}

/// The list: places, what to build for each, and other requests.
/// A place may say which regions it lies `within`; `[[region]]` tables name those regions and what each lies within
/// in turn (see docs/regions.md). The third value is the places' `within` lists and the regions, for the catalogue.
fn read_list(file: &str) -> Result<(BTreeMap<String, Place>, Vec<serde_json::Value>, (BTreeMap<String, serde_json::Value>, BTreeMap<String, serde_json::Value>)), String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let doc: toml::Value = toml::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
    let doc = serde_json::to_value(&doc).map_err(|e| e.to_string())?;
    let (mut places, mut wants) = (BTreeMap::new(), Vec::new());
    let (mut within, mut regions) = (BTreeMap::new(), BTreeMap::new());
    for r in doc["region"].as_array().cloned().unwrap_or_default() {
        let id = r["id"].as_str().ok_or("a region needs an id")?.to_string();
        if !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') { return Err(format!("{id}: a region id is lower-case letters, digits and hyphens")); }
        let mut r = r; r.as_object_mut().unwrap().remove("id");
        regions.insert(id, r);
    }
    for p in doc["place"].as_array().cloned().unwrap_or_default() {
        let id = p["id"].as_str().ok_or("a place needs an id")?.to_string();
        if !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') { return Err(format!("{id}: a place id is lower-case letters, digits and hyphens")); }
        let w: Vec<f64> = p["window"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
        places.insert(id.clone(), Place { title: p["title"].as_str().unwrap_or(&id).to_string(), window: tile::Window::from(&w).map_err(|e| format!("{id}: {e}"))? });
        within.insert(id.clone(), p.get("within").cloned().unwrap_or(serde_json::json!([])));
        for r in p["build"].as_array().cloned().unwrap_or_default() { wants.push(serde_json::json!({ "recipe": r, "place": id })); }
    }
    wants.extend(doc["want"].as_array().cloned().unwrap_or_default());
    Ok((places, wants, (within, regions)))
}

fn real() -> Result<(), String> {
    let a = args();
    let spec = a.opt.get("store").cloned().or_else(|| std::env::var("ESIM_DATA_STORE").ok()).unwrap_or_else(|| "store".into());
    let readers = a.opt.get("stores").cloned().or_else(|| std::env::var("ESIM_DATA_STORES").ok()).unwrap_or_else(|| spec.clone());
    match a.pos.first().map(|s| s.as_str()) {
        Some("build") => {
            let store = Store::open(&spec)?;
            let mut cat = Catalog::load(&store)?;
            let (places, wants, topo) = read_list(a.opt.get("list").map(|s| s.as_str()).unwrap_or("products.toml"))?;
            cat.take_places(&places, topo)?;
            let cache = std::path::PathBuf::from(std::env::var("ESIM_DATA_CACHE").unwrap_or_else(|_| "cache".into()));
            let (mut failed, mut done) = (0, 0);
            for req in wants {
                let label = format!("{} {}", req["recipe"].as_str().unwrap_or("?"), req["place"].as_str().or(req["collection"].as_str()).unwrap_or(""));
                if let Some(only) = a.opt.get("only") { if !label.contains(only.as_str()) { continue; } }
                eprintln!("{label}");
                let mut ctx = recipes::Ctx { store: &store, cat: &mut cat, places: &places, refresh: a.opt.contains_key("refresh"), cache: cache.clone() };
                match recipes::run(&mut ctx, &req) {
                    Ok(m) => { done += 1; eprintln!("    {m}"); }
                    Err(e) => { failed += 1; eprintln!("    FAILED: {e}"); }
                }
            }
            cat.save(&store)?;
            eprintln!("{done} requests met, {failed} failed; store {}", store.name());
            if failed > 0 { return Err(format!("{failed} requests failed")); }
        }
        Some("index") => {
            let store = Store::open(&spec)?;
            let mut cat = Catalog::load(&store)?;
            // with --list, the places and regions of the list are taken first, so a change to them needs no build
            if let Some(list) = a.opt.get("list") { let (places, _, topo) = read_list(list)?; cat.take_places(&places, topo)?; }
            cat.save(&store)?;
        }
        Some("list") => {
            let cat = Catalog::load(&Store::open(&spec)?)?;
            for (path, c) in &cat.colls {
                println!("{path:<28} {:<10} {}", c.meta["esim:kind"].as_str().unwrap_or(""), c.meta["title"].as_str().unwrap_or(""));
                for (id, i) in &c.items {
                    let bytes: u64 = i["assets"].as_object().into_iter().flatten().map(|(_, x)| x["file:size"].as_u64().unwrap_or(0)).sum();
                    println!("    {id:<36} {bytes:>10} bytes {}", i["properties"]["esim:features"].as_u64().map(|n| format!("{n} features")).unwrap_or_default());
                }
            }
        }
        Some("find") => {
            let what = a.pos.get(1).ok_or("find <plane or collection>")?;
            let prefer: Vec<String> = a.opt.get("prefer").map(|p| p.split(',').map(String::from).collect()).unwrap_or_default();
            let mut last = String::from("no store answered");
            for s in readers.split(',') {
                let store = Store::open(s)?;
                let cat = match Catalog::load(&store) { Ok(c) => c, Err(e) => { last = e; continue; } };
                let w = match (a.opt.get("place"), a.opt.get("window")) {
                    (Some(p), _) => { let b: Vec<f64> = cat.places.get(p).ok_or(format!("{}: no place named {p}", store.name()))?["bbox"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
                        tile::Window::from(&[b[1], b[3], b[0], b[2]])? }
                    (None, Some(w)) => tile::Window::from(&w.split(',').map(|x| x.trim().parse::<f64>().map_err(|_| format!("{x}: not a number"))).collect::<Result<Vec<_>, _>>()?)?,
                    _ => return Err("find needs --place or --window".into()),
                };
                let hits = cat.find(what, &w, &prefer, a.opt.get("as-of").map(|s| s.as_str()));
                if hits.is_empty() { last = format!("{}: nothing in {what} holds that window", store.name()); continue; }
                let out: Vec<_> = hits.iter().map(|(path, i)| serde_json::json!({ "collection": path, "item": i["id"], "date": i["properties"]["datetime"], "bbox": i["bbox"],
                    "public": i["properties"]["esim:public"], "quality": i["properties"]["esim:quality"],
                    "files": i["assets"].as_object().into_iter().flatten().map(|(k, _)| { let (p, h) = stac::asset(i, k).unwrap_or_default(); (k.clone(), serde_json::json!({ "path": p, "sha256": h })) }).collect::<serde_json::Map<_, _>>() })).collect();
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "store": store.name(), "products": out })).unwrap());
                return Ok(());
            }
            return Err(last);
        }
        Some("get") => {
            let path = a.pos.get(1).ok_or("get <path>")?;
            let mut last = format!("{path}: no store lists it");
            for s in readers.split(',') {
                let store = Store::open(s)?;
                let cat = match Catalog::load(&store) { Ok(c) => c, Err(e) => { last = e; continue; } };
                let want = cat.colls.values().flat_map(|c| c.items.values()).flat_map(|i| i["assets"].as_object().into_iter().flatten().filter_map(move |(k, _)| stac::asset(i, k))).find(|(p, _)| p == path);
                let Some((_, sha)) = want else { continue };
                let Some(bytes) = store.get(path)? else { last = format!("{path}: listed in {} and its bytes are not there", store.name()); continue };
                let h = store::sha256_hex(&bytes);
                if h != sha { return Err(format!("{path}: {} holds bytes with checksum {h}, the catalogue says {sha}", store.name())); }
                let bytes = if a.opt.contains_key("unzip") { store::gunzip(&bytes)? } else { bytes };
                match a.opt.get("to") {
                    Some(f) => std::fs::write(f, &bytes).map_err(|e| format!("{f}: {e}"))?,
                    None => { use std::io::Write; std::io::stdout().write_all(&bytes).map_err(|e| e.to_string())?; }
                }
                eprintln!("{path}: {} bytes from {}, checksum matched", bytes.len(), store.name());
                return Ok(());
            }
            return Err(last);
        }
        Some("push") => {
            let from = Store::open(&spec)?;
            let to = Store::open(a.pos.get(1).ok_or("push <store>")?)?;
            let cat = Catalog::load(&from)?;
            let there = Catalog::load(&to)?;
            let (mut sent, mut bytes, mut home) = (0, 0u64, 0);
            for (path, c) in &cat.colls {
                let public = c.meta["esim:public"].as_bool().unwrap_or(true);
                for (id, i) in &c.items {
                    if there.colls.get(path).map_or(false, |t| t.items.get(id) == Some(i)) { continue; }
                    for (k, _) in i["assets"].as_object().into_iter().flatten() {
                        let (p, sha) = stac::asset(i, k).ok_or(format!("{path}/{id}: asset {k} has no checksum"))?;
                        if !public { home += 1; continue; }
                        let b = from.get(&p)?.ok_or(format!("{p}: listed and missing"))?;
                        if store::sha256_hex(&b) != sha { return Err(format!("{p}: the bytes here no longer match the catalogue")); }
                        to.put(&p, &b, store::content_type(&p))?;
                        sent += 1; bytes += b.len() as u64;
                    }
                    let ip = format!("{}/{id}.json", i["properties"]["esim:dir"].as_str().unwrap_or(""));
                    to.put(&ip, &from.get(&ip)?.ok_or(format!("{ip}: missing"))?, "application/geo+json")?;
                }
            }
            cat.save(&to)?;
            eprintln!("{sent} files ({bytes} bytes) sent to {}; {home} files listed only, kept here", to.name());
        }
        Some("recipes") => for (n, d) in recipes::RECIPES { println!("{n}\n    {d}"); },
        _ => println!("{HELP}"),
    }
    Ok(())
}
