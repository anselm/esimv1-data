# Regions: how places are reached from the widest area down

A place here is a named window on the ground. This page says how places are gathered under named regions, so a
reader can go from "North America" to "California" to "Marin County" to "Sausalito", or search for "Bay Area".

## What changed and what did not

No address of any product changed. A product is still at `<plane>/<collection>/<place>/<date>/`, and a place is
still at `places/<place>/catalog.json`. Regions are catalogues that link to places. They hold no bytes.

## The model

- **A place lists the narrowest regions it lies in or overlaps**, the main one first (`within` on a `[[place]]` in
  `products.toml`). A window that crosses a county line lists both counties.
- **A region lists the regions it lies within** (`within` on a `[[region]]`). Everything wider follows from that, so a
  place in Marin County is also in California, the United States and North America without saying so.
- **More than one parent is allowed.** The regions form a graph with no loops, not a tree. Sausalito is in Marin
  County and in the Bay Area, and neither is inside the other.
- **Two schemes.** A `formal` region is a government's own unit. Its id is the ISO 3166 code where there is one
  (`us`, `us-ca`, `ca-ab`), followed by the unit's name below that (`us-ca-marin`). A `colloquial` region is a name
  people use that has no official edge (`bay-area`, `cascadia`, `southern-california`). Both carry `aliases`, which
  the page's search reads.
- **Four ranks**, widest first: `major`, `country`, `area`, `subarea`. A rank orders the list a reader sees. It does
  not limit what may lie within what.
- **No boundaries are held.** Which regions a place is in is written by hand in the list. A region's `esim:bbox` is
  only the box around the places beneath it.

## In the catalogue

    places/catalog.json                       the widest regions, and any place in no region
    places/regions/<region>/catalog.json      child links to the regions and places directly within it
    places/<place>/catalog.json               parent: its first region; related: its other regions
    places/regions.json, places/places.json   every region and every place in one file each

A place's catalogue carries `esim:within` (what it lists), `esim:regions` (everything above, narrowest first) and
`esim:inside`: other places whose window holds this one whole, worked out from the windows.

A STAC catalogue has one `parent` link. Where a place or region has several, the first listed is the parent and the
others are `related` links, so a crawler that follows `child` links still reaches everything.

After changing regions or a place's `within`: `esim-data index --list products.toml`. No build is needed.

## Where this came from

The ranks and the split between formal and colloquial naming follow
[DiveSight/dive-topology](https://github.com/DiveSight/dive-topology), which sorts the world's dive regions into
major, country, area and subarea and records that people's names for areas do not follow official lines. Its account
of finding a region for a point is the reason nothing here is looked up by point yet: polygons fail offshore, and a
lookup service gives the formal chain but not the names people use.

## Limits

- Membership is by hand. At thousands of places the formal chain should be worked out from boundary files (the
  store already holds Natural Earth's countries) and only the colloquial regions written by hand.
- Ids below the ISO level are our own spelling of the unit's name, not a code. County and municipality codes differ
  by country and none are recorded.
- A region id and a place id may not be the same word. A region cannot yet be asked for as a window to build for.
- "Overlaps" is not measured. Portland's window lists four counties in two states with no statement of how much of
  each it covers.
