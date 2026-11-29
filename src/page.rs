//! The catalogue as one static page, written into the store beside the JSON. No server. The page is whole without
//! its scripts; they add a search box, a filter by place and a small globe of the places (src/page/).

use crate::stac::{Catalog, PLANES};
use serde_json::Value;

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
/// Escaped text with `code` spans turned into code elements.
fn prose(s: &str) -> String {
    esc(s).split('`').enumerate().map(|(i, part)| if i % 2 == 1 { format!("<code>{part}</code>") } else { part.to_string() }).collect()
}
fn st<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }

pub fn render(cat: &Catalog) -> String {
    let mut body = String::new();
    let (mut n_items, mut total) = (0u64, 0u64);
    let mut planes: Vec<&str> = PLANES.iter().map(|p| p.0).collect();
    for path in cat.colls.keys() { let p = path.split('/').next().unwrap_or(""); if !planes.contains(&p) { planes.push(p); } }
    for plane in planes {
        let colls: Vec<_> = cat.colls.iter().filter(|(p, _)| p.split('/').next() == Some(plane)).collect();
        if colls.is_empty() { continue; }
        let (title, desc) = PLANES.iter().find(|p| p.0 == plane).map(|p| (p.1, p.2)).unwrap_or((plane, ""));
        body.push_str(&format!("<section id=\"{plane}\"><h2>{}</h2><p class=\"dim\">{}</p>", esc(title), prose(desc)));
        for (path, c) in colls {
            let m = &c.meta;
            let public = m["esim:public"].as_bool().unwrap_or(true);
            body.push_str(&format!("<article><h3><a href=\"{path}/collection.json\">{}</a> <code>{path}</code></h3><p>{}</p><p class=\"dim\"><span class=\"tag\">{}</span> Source: {}. Terms: {}{} {}</p>",
                esc(st(m, "title")), prose(st(m, "description")), esc(st(m, "esim:kind")), esc(m["providers"][0]["name"].as_str().unwrap_or("")),
                if st(m, "license") == "other" { String::new() } else { format!("<b>{}</b>. ", esc(st(m, "license"))) }, prose(st(m, "esim:terms")),
                if public { String::new() } else { "<span class=\"flag\">Listed only: the source's terms do not allow passing the bytes on. The request on each item rebuilds them.</span>".to_string() }));
            if let Some(t) = m["esim:url_template"].as_str() { body.push_str(&format!("<p><code class=\"wrap\">{}</code><br><span class=\"dim\">{}</span></p>", esc(t), esc(st(m, "esim:format")))); }
            if !c.items.is_empty() {
                body.push_str("<div class=\"items\">");
                let mut items: Vec<&Value> = c.items.values().collect();
                items.sort_by_key(|i| (st(&i["properties"], "esim:place").to_string(), std::cmp::Reverse(st(&i["properties"], "datetime").to_string())));
                for i in items {
                    let p = &i["properties"];
                    let dir = st(p, "esim:dir");
                    n_items += 1;
                    let mut files = String::new();
                    let mut thumb = String::new();
                    for (k, a) in i["assets"].as_object().into_iter().flatten() {
                        let href = format!("{dir}/{}", st(a, "href").trim_start_matches("./"));
                        let bytes = a["file:size"].as_u64().unwrap_or(0);
                        if k == "thumbnail" { if public { thumb = format!("<a href=\"{href}\"><img loading=\"lazy\" src=\"{href}\" alt=\"{}\"></a>", esc(st(a, "title"))); } continue; }
                        total += bytes;
                        files.push_str(&if public { format!("<a href=\"{href}\">{}</a> <span class=\"dim\">{}</span> ", esc(href.rsplit('/').next().unwrap_or("")), size(bytes)) }
                            else { format!("<span class=\"dim\">{} {}</span> ", esc(href.rsplit('/').next().unwrap_or("")), size(bytes)) });
                    }
                    if public && plane == "buildings" { if let Some(h) = i["assets"]["data"]["href"].as_str() { files.push_str(&format!("<a href=\"view/massing.html?src=../{dir}/{}\">3D</a> ", h.trim_start_matches("./"))); } }
                    let q = &p["esim:quality"]["height_source"];
                    let heights = q.as_object().map(|o| o.iter().map(|(k, v)| format!("{k} {}", thousands(v.as_u64().unwrap_or(0)))).collect::<Vec<_>>().join(", ")).unwrap_or_default();
                    body.push_str(&format!("<div class=\"item\" data-place=\"{}\">{thumb}<div><b>{}</b><br><span class=\"dim\">{}</span><br>{}{}<br>{files}<a class=\"dim\" href=\"{dir}/{}.json\">item</a></div></div>",
                        esc(st(p, "esim:place")), esc(st(p, "title")), esc(st(p, "description")),
                        p["esim:features"].as_u64().map(|n| format!("<span class=\"n\">{}</span> features", thousands(n))).unwrap_or_default(),
                        if heights.is_empty() { String::new() } else { format!("<br><span class=\"dim\">heights from: {}</span>", esc(&heights)) }, esc(st(i, "id"))));
                }
                body.push_str("</div>");
            }
            body.push_str("</article>");
        }
        body.push_str("</section>");
    }
    let places = cat.places.iter().map(|(id, p)| format!("<a href=\"places/{id}/catalog.json\">{}</a>", esc(st(p, "title")))).collect::<Vec<_>>().join(" · ");
    // what the scripts need to know of the places: where each is and how many products it has
    let count = |id: &str| cat.colls.values().flat_map(|c| c.items.values()).filter(|i| st(&i["properties"], "esim:place") == id).count();
    let places_json = serde_json::to_string(&cat.places.iter().map(|(id, p)| serde_json::json!({ "id": id, "title": st(p, "title"), "bbox": p["bbox"], "n": count(id) })).collect::<Vec<_>>()).unwrap().replace("</", "<\\/");
    // the newest country outlines held, for the globe
    let outlines = cat.colls.get("outlines/natural-earth-110m-countries").and_then(|c| c.items.values().last()).and_then(|i| Some(format!("{}/{}", st(&i["properties"], "esim:dir"), i["assets"]["data"]["href"].as_str()?.trim_start_matches("./")))).unwrap_or_default();
    format!(r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>esimv1 data</title>
<style>
:root {{ --bg:#fbfbf9; --fg:#1c1d1f; --dim:#63666c; --line:#dcdcd6; --accent:#0b6e75; --flag:#8a5a00; --card:#f3f3ef; }}
@media (prefers-color-scheme: dark) {{ :root {{ --bg:#141517; --fg:#e7e7e3; --dim:#9a9da3; --line:#2c2e33; --accent:#5cc4cb; --flag:#e0b057; --card:#1b1d20; }} }}
* {{ box-sizing:border-box; }}
body {{ margin:0; background:var(--bg); color:var(--fg); font:15px/1.5 system-ui, -apple-system, "Segoe UI", sans-serif; }}
main {{ max-width:980px; margin:0 auto; padding:28px 16px 64px; }}
h1 {{ font-size:22px; margin:0 0 6px; font-weight:600; }}
h2 {{ font-size:14px; margin:44px 0 4px; font-weight:600; letter-spacing:.04em; text-transform:uppercase; color:var(--accent); }}
h3 {{ font-size:16px; margin:0 0 4px; font-weight:600; }}
h3 code {{ font-weight:400; color:var(--dim); margin-left:6px; }}
p {{ max-width:72ch; margin:6px 0; }}
article {{ border-top:1px solid var(--line); padding:14px 0 6px; }}
.dim {{ color:var(--dim); font-size:13px; }}
.flag {{ color:var(--flag); display:block; margin-top:4px; }}
.tag {{ border:1px solid var(--line); border-radius:3px; padding:0 5px; font-size:12px; }}
a {{ color:var(--accent); }}
code {{ font:13px ui-monospace, SFMono-Regular, Menlo, monospace; }}
code.wrap {{ word-break:break-all; }}
.items {{ display:grid; grid-template-columns:repeat(auto-fill, minmax(290px, 1fr)); gap:10px; margin:10px 0; }}
.item {{ display:flex; gap:10px; background:var(--card); border-radius:4px; padding:8px; font-size:14px; }}
.item img {{ width:84px; height:84px; object-fit:cover; border-radius:3px; display:block; }}
.n {{ font-variant-numeric:tabular-nums; }}
dl {{ display:grid; grid-template-columns:max-content 1fr; gap:4px 14px; max-width:72ch; margin:14px 0; font-size:14px; }}
dt {{ font-weight:600; }} dd {{ margin:0; color:var(--dim); }}
{css}
</style></head><body><main>
<div class="top"><div>
<h1>esimv1 data</h1>
<p>Small data products made from open sources, for simulations of whole places: building outlines with heights, roads, elevation, vegetation, reference tables, records of events. Each product is made for a named place, has a fixed address here, states its source and terms, and carries a checksum.</p>
<p class="dim">{n} products, {total}. This page is a view of a <a href="https://stacspec.org/">STAC</a> catalogue whose root is <a href="catalog.json">catalog.json</a>; tools that read STAC can open it. Made with <a href="https://github.com/anselm/esimv1-data">esimv1-data</a>, which anyone can run to keep a store of their own.</p>
<p class="dim">Each place as a catalogue: {places}</p>
</div>
<div id="globe" data-outlines="{outlines}" aria-label="A globe of the places held; a click on a place lists its products, a click elsewhere asks what holds that point"><div class="cap">drag to turn · click a place or a point</div></div>
</div>
<div class="find" role="search">
<input id="q" type="search" autocomplete="off" spellcheck="false" placeholder="Search: a place, a kind of data, a source, or a point as lat, lon" aria-label="Search the products">
<div class="chips" aria-label="Places"></div>
<p id="status" class="dim" aria-live="polite"></p>
</div>
{body}
<section><h2>Kinds of product</h2>
<dl>
<dt>snapshot</dt><dd>An answer from a source that changes, kept under the day it was taken. It is never changed; a newer answer is a new product with a newer date.</dd>
<dt>derivation</dt><dd>Computed from products held here, which it names.</dd>
<dt>record</dt><dd>A file someone prepared and deposited.</dd>
<dt>upstream</dt><dd>Files a third party already serves well. Listed with their address; nothing is copied.</dd>
</dl>
</section>
</main>
<script type="application/json" id="places">{places_json}</script>
<script>{browse}</script>
<script type="importmap">{importmap}</script>
<script type="module">{globe}</script>
</body></html>
"#, n = thousands(n_items), total = size(total), places = places, body = body, places_json = places_json, outlines = esc(&outlines),
        css = include_str!("page/browse.css"), browse = include_str!("page/browse.js"), globe = include_str!("page/globe.js"),
        importmap = r#"{ "imports": { "three": "https://cdn.jsdelivr.net/npm/three@0.170.0/build/three.module.js", "three/addons/": "https://cdn.jsdelivr.net/npm/three@0.170.0/examples/jsm/" } }"#)
}
