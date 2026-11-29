# Heights matched by size, and four more products for San Francisco Bay

29 November 2026 (UTC). Claude (Fable 5.2), esimv1 session on canada1.

Anselm, after the Bay Area model moved its buildings and roads here: "Fix those last two points". The two points
were that the model still fetched its own elevation, streams, vegetation and trees, and that a two-storey garage in
the San Francisco massing carried 115.7 m.

## The height fault

`massing` borrowed a height from another source by asking which of its outlines held our outline's middle. The
Golden Gateway Garage is the podium under One Maritime Plaza; its middle is inside the tower's outline, so it took
the tower's height. The matcher (`Finder::of` in `src/recipes.rs`) now compares areas; the order is written in
`docs/buildings.md`, Borrowing a height from another source's outline. Tests cover the podium and tower.

Looking at what changed turned up a second fault with the same survey: the city's lidar is from 2010 and gives the
Salesforce Tower 0.2 m, the Transamerica Pyramid 67.8 m (some lower part of it), 181 Fremont 5.3 m. A survey height
under half of what the map states, less 3 m, now gives way to the map.

`buildings/massing/san-francisco-bay/2026-11-29` against `2026-11-28` (316,592 outlines both):

- 17,574 heights changed, 174 by more than 10 m.
- The garage is 8.3 m (survey, from the city's own podium outline). One Maritime Plaza stays 115.7 m.
- 109 buildings went from `survey` to `tag`: Salesforce Tower 326 m, 181 Fremont 244.4 m, Transamerica 260 m.
- About 5,900 went from `ml` to `neighbours` or `estimate`. A sample of 1,500 showed nearly all are small outlines
  (median 14 m2) that had taken the height of a much larger Microsoft outline within 12 m: sheds borrowing from houses.
- 6,400 `neighbours` heights moved a little because their neighbours' heights did.

The 28 November item is left as it is; a reader that wants the corrected heights names the 29 November one. No
other place's massing was remade. The first build of the 29 November item, with a two-fifths cover threshold and
without the older-survey rule, was removed before anything was pushed and built again.

## Four products

A new recipe, `arcgis-features`, reads any ArcGIS layer over a place's window, paged by the layer's row number,
with the fields asked for, and keeps the source's own field names. With it and the `file` recipe, for the place
`san-francisco-bay`:

- `elevation/noaa-dem-mosaic`: NOAA NCEI's land and sea-floor mosaic as a 513 by 513 GeoTIFF. The bytes are the
  same as the ones the Bay Area model fetched for itself (same checksum).
- `water/nhdplus-v2`: 200 flowlines from EPA's NHDPlus V2.
- `landcover/marin-fine-scale-vegetation`: 15,075 patches, generalised by the server to about ten metres. The
  state's metadata for the dataset states CC BY 4.0 (read that day).
- `trees/sf-street-trees-2018`: 73,384 street trees from a public copy of the city's list last edited in 2018.
  New plane `trees`.

Not done: the elevation grid is the size the Bay model asked for, not a general product; the streams do not follow
the `water-1` schema; the tree copy is nine years old and the city's current list was not read.

## A globe and a search on the catalogue page (later the same day)

Anselm: "I would like that globe on the data site and also a simple user search", and that the store also answer at
data.digitaltwins.wiki. The page (`src/page.rs`, with `src/page/browse.js`, `globe.js`, `browse.css` built into it)
is still one static file and is whole without its scripts. They add a search box that hides what does not match
(every word must appear in a product's or its collection's text; `lat, lon` asks which places hold a point) and a
button a place. A first small globe with outlines, clickable, was built and replaced within the hour on his word ("I
liked that globe that was half visible - there is one on esimv1.exe.xyz"): the globe is now the esimv1 front page's
turning Earth, half off the right edge behind the page, with a light at each place, turning to a chosen place or a
searched point. It takes no clicks. Its picture, `view/earth.jpg`, is NASA's Blue Marble. The filter is kept in the
address (`?q=`, `?place=`). Looked at in light, dark and at phone width. Not done: a point cannot be picked on the globe, only typed; the search knows only the words
on the page, not the fields inside a product; a point is matched against the places' windows, so a world table is
never a hit for a point.
