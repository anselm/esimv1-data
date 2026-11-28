# esimv1-data

A builder and a catalogue for small data products made from open sources: building outlines with heights, roads,
reference tables, records of events. It exists so that a simulation of a place can ask for "the buildings of
Sausalito" and get a file with a fixed address, a stated source, stated terms and a checksum, where today each
scenario fetches, cuts and stores its own copy.

A public store built with this tool is at <https://data.earthlight.cloud/>: the catalogue page, the STAC root at
`/catalog.json`, and a 3D view of each buildings product. The address is meant to stay; what serves it may change.

It was written for the [esimv1](https://github.com/anselm/esimv1) simulator and does not depend on it. Anyone can
run it to keep a store of their own.

![Downtown Portland drawn as blocks from one product](docs/img/portland-massing.png)

*Downtown Portland from `buildings/massing/portland`: 354,413 outlines from the city's own inventory, 87 percent
with a height the city measured. Drawn by `examples/massing.html`, a reader in one file. The ground is flat here;
the product holds buildings only.*

## What it is, and what it is not

These are lightly refined products: a map extract cut to a place, a county's footprints put into a common shape,
a table copied on a known day, heights gathered from several sources onto one set of outlines. They are the
inputs a simulation starts from. A simulation's own output (a run) is a different thing, made by the simulator
and kept with it.

There are two doors, and they are deliberately different.

- **Reading is files.** A store is a tree of files: a folder, an object bucket, or any web address that serves the
  tree. Nothing runs on the far side, so there is nothing for a stranger to overload.
- **Building is a command.** `esim-data build` reads a list of requests (`products.toml`), makes what the store
  lacks, and writes the catalogue. Whoever can write to a store runs it. To ask for a product in someone else's
  store, propose a change to their list.

## The catalogue

The catalogue is a static [STAC](https://stacspec.org/) 1.1 catalogue: JSON files joined by relative links, so the
tree can be copied anywhere and still read. Every file passes `stac-validator`; it has not yet been opened in QGIS
or STAC Browser.
`index.html` at the root is a plain page over the same files.

```
catalog.json                                   the root
<plane>/catalog.json                           a plane: one kind of thing (buildings, roads, tables ...)
<plane>/<source>/collection.json               a collection: one source or method within the plane
<plane>/<source>/items.json                    every item of the collection, in one GeoJSON file
<plane>/<source>/<place>/<date>/<id>.json      an item: one product
<plane>/<source>/<place>/<date>/<files>        its files, for example buildings.geojson.gz and preview.png
places/<place>/catalog.json                    a place: everything held for it, across planes
```

For example `buildings/massing/portland/2026-11-27/buildings.geojson.gz`.

Each item says what it covers (a box and a day), what it was made from (links to its inputs and its source), who
made the source and under what terms, how good it is where that can be counted (for buildings, how many heights
come from a survey, a tag, a machine's estimate or a guess), the request that made it, and the SHA-256 of every
file. A picture of the product sits beside it.

Four rules keep addresses good for a long time. They are explained in [docs/design.md](docs/design.md).

1. A product is never changed in place. A newer answer is a new item with a newer date.
2. A place's id is chosen once and never reused for different ground.
3. A plane is a contract: every source in the `buildings` plane writes the same fields.
4. Nothing in the tree names its own address, so a store can move or be mirrored.

## Using it

```sh
cargo build --release

esim-data recipes                         # what a request may ask for
esim-data build                           # make what products.toml asks for and the store lacks
esim-data list                            # what the store holds
esim-data find buildings --place portland --prefer buildings/massing
esim-data get buildings/massing/portland/2026-11-27/buildings.geojson.gz --unzip --to portland.geojson
esim-data push s3:/path/to/credentials    # copy the catalogue and the public products to a bucket
```

`--store` names the store to build into (a folder; default `./store`). `find` and `get` take `--stores a,b,c` and
try each in turn: a folder, an `https://` address, or `s3:<credentials file>[:prefix]`. `get` refuses bytes whose
checksum differs from the catalogue's.

A reader that wants the buildings for a window asks `find` for the items that hold the whole window, takes the
first, records its path and checksum with the run, and from then on fetches by path and checks the checksum.

## The recipes so far

| Recipe | Writes | From |
|---|---|---|
| `osm-buildings` | `buildings/osm` | OpenStreetMap through Overpass |
| `osm-roads` | `roads/osm` | OpenStreetMap through Overpass |
| `osm-names` | `names/osm` | OpenStreetMap: named places as points, city limits as lines |
| `osm-shore` | `shore/osm` | OpenStreetMap: coastline, breakwaters, groynes, piers |
| `osm-water` | `water/osm` | OpenStreetMap: streams, drains and ditches, with culverts marked |
| `microsoft-buildings` | `buildings/microsoft-ml` | Microsoft Global ML Building Footprints |
| `arcgis-buildings` | `buildings/<name>` | a city's or county's ArcGIS feature layer |
| `massing` | `buildings/massing` | the products above, combined |
| `file` | any collection | one file, deposited as it is; `held` deposits a copy already in use, under the day it was fetched |
| `upstream` | any collection | a pointer to files a third party already serves by range |

`massing` gives every outline one height so a town can be drawn as volumes, and marks each height with where it
came from. See [docs/buildings.md](docs/buildings.md). The line and point planes are in
[docs/lines-and-names.md](docs/lines-and-names.md).

## Terms

The code is MIT. Each product carries its source's terms. Where a source does not allow its bytes to be passed
on, the product is still listed, with the request that rebuilds it, and `push` leaves its bytes at home.

## Limits, as of version 0.1

- Vector products are GeoJSON, gzipped. A city of 350,000 buildings is tens of megabytes. A format that can be
  read in part (FlatGeobuf, GeoParquet) can be added as a second file on the same item without renaming anything.
- There are no raster recipes yet. Elevation, land cover and weather are listed as pointers to the third parties
  that serve them.
- Heights from lidar are not built. They are the best source and would go first in `massing`.
- Building outlines made of several joined ways in OpenStreetMap, and courtyards, are left out.
- Nothing builds on a schedule or on a merged change. A person runs the command.
- The public store at data.earthlight.cloud is served for now through a small server that reads a private bucket,
  not from a public bucket of its own. The addresses will not change when that does.
- OpenStreetMap's query servers differ in speed and in how old a map they serve. The tool asks the ones found
  good on 28 November 2026 and does not yet check the map's date in each answer
  ([docs/lines-and-names.md](docs/lines-and-names.md), Which server answered).
- Licence fields for the deposited global tables were mostly carried over from notes, not reread on the day; each
  collection's terms say which.
