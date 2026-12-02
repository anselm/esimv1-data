# Design: who this is for and how it stays put

This page records the thinking behind esimv1-data, so that a later change can be weighed against the reasons.

## Where it came from

The esimv1 simulator grew to eight scenarios, and each got its ground its own way. One fetched OpenStreetMap
buildings and reduced them in the engine. One read a county's footprints. One cut a state agency's geodatabase by
hand and committed the cut. One, kept in its own repository, turned 6.5 GB of downloads into 7.7 MB for its 3D view
with a script of its own. The same hillside could be fetched, cut and drawn three ways.

The project's lead proposed a consolidator of these lower-level products: a thing anyone can stand up, that makes
the carve-outs, keeps them at durable addresses, lists what it has, holds nothing secret, and cannot be made to do
arbitrary work by strangers. And he set the bar: "Everything is predicated on data ... The condition we want to
avoid is having to massively refactor the structure of this service, locations or naming of data items in the
future."

## Who uses it

1. **A simulation's modules.** They want the data for a window, the same bytes every time, and they must work
   offline. They need: lookup by window, a checksum to pin, files small enough to cache.
2. **A 3D view in a browser.** It wants one address to fetch, a format it can read without a library, and a
   picture that has no seams. It needs: plain files over HTTP, whole regions.
3. **Someone writing a new scenario**, a person or a language model. They want to see what exists for a place and
   ask for what does not. They need: a readable catalogue, a list to add a line to.
4. **A researcher or GIS user from outside.** They want to open a product in their own tools, know its terms,
   and cite it. They need: standard formats and a standard catalogue.
5. **Someone running a mirror or their own store.** They need: a tree that works when copied, and a builder with
   no dependence on ours.
6. **Whoever asks, two years on, what a run read.** They need: products that were never changed, and checksums.

## The decisions

### A standard catalogue, not our own index

The first draft had a home-made `index.json`. It is replaced by STAC, the SpatioTemporal Asset Catalog, in its
static form: collections, items and assets as JSON files with links. STAC already has a place for nearly
everything asked for:

| Wanted | In STAC |
|---|---|
| Description, title | `title`, `description` on catalogues, collections and items |
| Provenance | `providers` with roles; `derived_from` and `via` links; `processing:lineage`, `processing:software` |
| Created and updated | `created`, `updated` |
| Bounds in space and time | `bbox`, `geometry`, `datetime` or `start_datetime` and `end_datetime`; a collection's `extent` |
| Depiction | an asset with the role `thumbnail` |
| Tags | `keywords` |
| Similar datasets | links with `rel: related` |
| Collections and grouping | catalogues within catalogues; here planes, collections and places |
| Resources by path or by address | an asset's `href`, relative for files held here, absolute for files elsewhere |
| Integrity | `file:checksum`, `file:size` |
| Terms | `license` with SPDX identifiers |

Quality has no standard field. It is `esim:quality`, a small block whose content depends on the plane. Every field
of ours is prefixed `esim:` so it cannot collide with a later standard one.

STAC was chosen over DCAT and Frictionless Data Packages because it is the one built for data with a place and a
time, it works as plain files with no server, and GIS tools read it. Tables with no map are items with a null
geometry, which STAC allows.

### Whole regions, not tiles

A first draft cut shared planes into web-map tiles, so two scenarios over overlapping ground would share bytes. It
was dropped, for these reasons.

- The users above want a region. A module wants its window; a 3D view wants one mesh with no seams at tile edges.
  With tiles, every reader has to join pieces and remove duplicates.
- The sharing that tiles buy is small here. Scenarios are mostly of different places, or the same place with
  different settings, and a place's products are megabytes. The data that is truly large and global (elevation,
  land cover, weather grids) is already served as range-readable tiles by third parties, and the catalogue points
  at those.
- Tiles multiply the catalogue: a town becomes dozens of items for each source.

So a product is made for a **place**, a named window. Tiles can be added later as another file on an item or as
another collection, without renaming what exists.

### Names

An address is `<plane>/<source>/<place>/<date>/<file>`.

- **Plane** says what kind of thing it is, and fixes the fields. Adding a plane is rare and deliberate.
- **Source** is where it came from or how it was made: `osm`, `portland-city`, `massing`.
- **Place** is a short id, lower-case with hyphens, for a named window. The id is chosen once. If a place's window
  must change, later items simply carry the new box (each item states its own), and the id still means the same
  town. An id is never reused for different ground.
- **Date** is the day the product was made, in UTC. A product is never changed in place. "The latest" is found by
  asking the catalogue, not by an address that moves.

No address contains a version of this tool, a scenario's name, a person's name or a server's name.

A product with no place (a global table) is `<plane>/<source>/<date>/<file>`. Three top-level names are not
planes and are reserved: `places/` (a catalogue of items by place, with the regions places lie within under `places/regions/`; see regions.md), `view/` (pages that read products, such as
the 3D building view) and the root's own `catalog.json` and `index.html`.

The planes on 28 November 2026: `buildings`, `roads`, `names`, `shore`, `water`, `outlines`, `elevation`,
`landcover`, `weather`, `tables`, `records`. `names`, `shore`, `water` and `outlines` were added that day, when
the first scenarios moved onto the store and needed them. A field may be added to a plane's schema in new
products (roads gained `oneway`); a field is never removed or given a new meaning without a new schema number.
`trees` was added on 29 November 2026 for inventories of single trees as points. `landcover` also holds mapped
patches with a class each, and `elevation` holds grids that include the sea floor where the source has it. A layer
read whole from an ArcGIS server with the `arcgis-features` recipe keeps the source's own field names and carries
no schema of ours; its collection's description says what the fields are.

### Four kinds of product

- **snapshot**: an answer from a source that changes (a live map, a city's layer, an API). It cannot be
  regenerated to the same bytes, so the stored copy is the archive.
- **derivation**: computed from products held here, which it links to. It can be recomputed.
- **record**: a file someone prepared by hand and deposited.
- **upstream**: a pointer to files a third party serves well. Nothing is copied.

"A cache that is rebuilt on demand" is true only of derivations. That is why snapshots are dated and kept.

### Reading and building are separate

Reading is static files. Building is a command run by someone with write access, driven by a list kept in git.
This answers the worry about strangers causing work: there is no endpoint that does work. It also means the
service has no machine to keep alive. The standing part is a bucket.

### No central copy

Links inside the tree are relative, and a run should record a product's path and checksum, not a full address.
A reader is given a list of stores to try. Then our store, a mirror and a folder on a laptop are equally good,
and if our address ever changes nothing that was recorded breaks.

### Terms travel with the data

Every collection states its licence and its source's own words where there is no standard licence. A product
whose source does not allow passing the bytes on is listed with the request that rebuilds it, and its bytes are
not pushed to a public store.

## Open questions

- **The public address.** A bucket needs a web address to be read by browsers. Which domain is the lead's choice.
  Because runs record paths and not addresses, the choice can be changed later.
- **Who builds.** Today a person runs the command. A build on each accepted change to the list is the natural
  next step.
- **Partial reads of large vector files**, by adding FlatGeobuf or GeoParquet beside the GeoJSON.
- **Rasters cut to a place** (one-metre elevation, canopy height), which need a GeoTIFF writer.
- **A search interface.** STAC defines one (STAC API). A static catalogue of this size does not need it.
