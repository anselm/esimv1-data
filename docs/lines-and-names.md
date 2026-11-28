# Roads, names, shore and water

Four planes hold what OpenStreetMap draws as lines and points. Each product is one gzipped GeoJSON
`FeatureCollection` for a named place. A line that leaves the place's window is kept whole, not cut, so a reader
that wants only the window clips it. Every feature's `id` is the map's own (`osm:way/123`, `osm:node/456`).

These planes were added on 28 November 2026 so that the esimv1 engine could stop asking OpenStreetMap itself.
Their fields are the ones its modules and the Sausalito model were already reading, no more.

## `roads-1`

Lines. Every way tagged `highway`, from motorways to footpaths.

| Property | Meaning |
|---|---|
| `class` | The map's `highway` value: `motorway`, `primary`, `residential`, `footway` and the rest |
| `name`, `ref` | The road's name and number, where it has them |
| `bridge`, `tunnel` | True where the map says so |
| `oneway` | True where the map says so. Present in products made from 28 November 2026 |
| `lanes` | A number, where the map states one |
| `surface` | The map's word, where it has one |

Coordinates are rounded to five decimal places, about one metre. Railways are not here, so a railway bridge is
in no product yet.

## `names-1`

Points and lines, in the collection `names/osm`.

- A **point** is a named place: `name`, `kind` (city, town, suburb, neighbourhood, village, quarter or hamlet)
  and `population` where the map states it.
- A **line** with `kind` of `limit` is a stretch of a city's or town's limit (administrative level 8), with the
  city's `name`. A limit is kept as the runs of it that pass through the window.

Limits are present only for windows smaller than a tenth of a square degree. Over a larger window the boundary
that comes back can be a whole rural municipality, which the query service will not answer; the item's lineage
says which case applied.

The plane also holds `names/natural-earth-110m-populated-places`, which is Natural Earth's own file of the
world's capitals and largest cities with its own fields, deposited as published.

## `shore-1`

Lines. `kind` is `coastline`, `breakwater`, `groyne` or `pier`; `name` where there is one. A coastline runs
with the land on its left, as the map draws it. A pier drawn as an area is a closed line. Coordinates are kept
at the map's own precision, because a shoreline model measures along them.

## `water-1`

Lines, in the direction of flow. `kind` is the map's `waterway` value (stream, river, drain, ditch, canal);
`name`; `tunnel` is true where the water runs in a culvert or a pipe; `intermittent` is true where the map says
so. The map holds the watercourses someone has drawn. In a town that is far from every pipe.

## Which server answered

OpenStreetMap is asked through the Overpass query service, and its public servers differ. On 28 November 2026
the French mirror answered in under a second with that day's map, and the main server failed most requests.
One mirror (kumi.systems) was serving the map as it stood on 31 May 2026, six months earlier, without saying so
anywhere but in a timestamp inside each answer. The tool no longer asks that mirror. It does not yet read the
timestamp and refuse an old map, which it should.
