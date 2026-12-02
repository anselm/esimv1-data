//! The catalogue as one static page, written into the store beside the JSON. No server. The page is a title, a
//! search box and a list of places, one line each; a place opens to its products. It is written to stay the same
//! size on screen whether the store holds eight places or eight thousand: the products travel as one compact table
//! in the page and the script (src/page/browse.js) draws only what is asked for. Behind the page turns the Earth of
//! the esimv1 front page with a light at each place (src/page/globe.js).

use crate::stac::{Catalog, PLANES};
use serde_json::{json, Value};

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
fn size(b: u64) -> String {
    if b >= 1 << 20 { format!("{:.1} MB", b as f64 / (1u64 << 20) as f64) } else if b >= 1024 { format!("{:.0} kB", b as f64 / 1024.0) } else { format!("{b} B") }
}
fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(','); } o.push(c); }
    o
}
fn st<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }

pub fn render(cat: &Catalog) -> String {
    let (mut n_items, mut total) = (0u64, 0u64);
    let (mut products, mut colls_html) = (Vec::new(), String::new());
    let mut planes: Vec<&str> = PLANES.iter().map(|p| p.0).collect();
    for path in cat.colls.keys() { let p = path.split('/').next().unwrap_or(""); if !planes.contains(&p) { planes.push(p); } }
    let mut coll_meta = serde_json::Map::new();
    for plane in planes {
        for (path, c) in cat.colls.iter().filter(|(p, _)| p.split('/').next() == Some(plane)) {
            let m = &c.meta;
            let public = m["esim:public"].as_bool().unwrap_or(true);
            let license = if st(m, "license") == "other" { "terms in the collection" } else { st(m, "license") };
            let provider = m["providers"][0]["name"].as_str().unwrap_or("");
            coll_meta.insert(path.clone(), json!({ "t": st(m, "title"), "k": st(m, "esim:kind"), "l": license, "s": provider, "pub": public }));
            colls_html.push_str(&format!("<li><a href=\"{path}/collection.json\"><code>{path}</code></a> {} <span class=\"dim\">· {} · {} · {}{}</span></li>",
                esc(st(m, "title")), esc(st(m, "esim:kind")), esc(provider), esc(license),
                if c.items.is_empty() { " · files kept by the source".to_string() } else { format!(" · {}", c.items.len()) }));
            for i in c.items.values() {
                let p = &i["properties"];
                let dir = st(p, "esim:dir");
                n_items += 1;
                let mut files = Vec::new();
                for (k, a) in i["assets"].as_object().into_iter().flatten() {
                    if k == "thumbnail" { continue; }
                    let bytes = a["file:size"].as_u64().unwrap_or(0);
                    total += bytes;
                    files.push(json!([st(a, "href").trim_start_matches("./"), size(bytes)]));
                }
                let view = if public && plane == "buildings" { i["assets"]["data"]["href"].as_str().map(|h| h.trim_start_matches("./").to_string()) } else { None };
                products.push(json!({ "c": path, "p": st(p, "esim:place"), "d": st(p, "datetime").get(..10).unwrap_or(""), "dir": dir, "id": st(i, "id"),
                    "n": p["esim:features"], "f": files, "v": view }));
            }
        }
    }
    let places: Vec<Value> = cat.places.iter().map(|(id, p)| json!({ "id": id, "title": st(p, "title"), "bbox": p["bbox"], "w": p["within"] })).collect();
    let regions: serde_json::Map<String, Value> = cat.regions.iter().map(|(id, r)| (id.clone(), json!({ "t": r["title"], "r": r["rank"], "s": r["scheme"], "w": r["within"], "a": r["aliases"] }))).collect();
    let data = serde_json::to_string(&json!({ "places": places, "regions": regions, "colls": coll_meta, "products": products })).unwrap().replace("</", "<\\/");
    format!(r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Terrestrial simulation data warehouse</title>
<style>
:root {{ --bg:#fbfbf9; --fg:#1c1d1f; --dim:#63666c; --line:#dcdcd6; --accent:#0b6e75; --flag:#8a5a00; --card:#f3f3ef; }}
@media (prefers-color-scheme: dark) {{ :root {{ --bg:#141517; --fg:#e7e7e3; --dim:#9a9da3; --line:#2c2e33; --accent:#5cc4cb; --flag:#e0b057; --card:#1b1d20; }} }}
* {{ box-sizing:border-box; }}
body {{ margin:0; background:var(--bg); color:var(--fg); font:15px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif; }}
main {{ max-width:980px; margin:0 auto; padding:28px 16px 64px; }}
h1 {{ font-size:22px; margin:0 0 4px; font-weight:600; }}
p {{ max-width:72ch; margin:6px 0; }}
.dim {{ color:var(--dim); font-size:13px; }}
a {{ color:var(--accent); }}
code {{ font:13px ui-monospace, SFMono-Regular, Menlo, monospace; }}
.n {{ font-variant-numeric:tabular-nums; }}
{css}
</style></head><body><main>
<div id="globe" data-earth="view/earth.jpg" aria-hidden="true"></div>
<div class="col">
<h1>Terrestrial simulation data warehouse</h1>
<p class="dim">{n} products for {np} places, {total}. A <a href="https://stacspec.org/">STAC</a> catalogue: <a href="catalog.json">catalog.json</a>. Source: <a href="https://github.com/anselm/esimv1-data">github.com/anselm/esimv1-data</a>. <a href="faq.html">Questions</a>.</p>
<input id="q" type="search" autocomplete="off" spellcheck="false" placeholder="Search" aria-label="Search the products">
<p id="status" class="dim" aria-live="polite"></p>
<div id="list"></div>
<noscript><p>The list needs scripts. Without them, the catalogue is <a href="catalog.json">catalog.json</a> and the places are in <a href="places/catalog.json">places/catalog.json</a>.</p></noscript>
<details class="colls" id="regions" hidden><summary></summary><ul></ul></details>
<details class="colls"><summary>{nc} collections, by kind of data</summary>
<ul>{colls}</ul>
<p class="dim">A <b>snapshot</b> is an answer from a source that changes, kept under the day it was taken and never changed. A <b>derivation</b> is computed from products held here, which it names. A <b>record</b> is a file someone prepared and deposited. An <b>upstream</b> collection lists files a third party already serves; nothing is copied.</p>
</details>
</div>
</main>
<script type="application/json" id="data">{data}</script>
<script>{browse}</script>
<script type="importmap">{importmap}</script>
<script type="module">{globe}</script>
</body></html>
"#, n = thousands(n_items), np = cat.places.len(), nc = cat.colls.len(), total = size(total), colls = colls_html, data = data,
        css = include_str!("page/browse.css"), browse = include_str!("page/browse.js"), globe = include_str!("page/globe.js"),
        importmap = r#"{ "imports": { "three": "https://cdn.jsdelivr.net/npm/three@0.170.0/build/three.module.js", "three/addons/": "https://cdn.jsdelivr.net/npm/three@0.170.0/examples/jsm/" } }"#)
}
