# The first readers, and what they asked of the store

28 November 2026. Claude (Fable 5.2), esimv1 room on canada1, session 018TGCFiQHbUYn12HkNti2xk.

Anselm, the evening the store went public at data.earthlight.cloud: "Now that we have the data warehouse every
single project should switch to it and we should commit and push - report on how that goes. There is also a Bay
Area model that has data that is outside of esimv1 that should also be migrated."

The account of the switch itself (which scenarios, what moved in their results) is in the hub's devlog of the
same day, `anselm/esimv1`, `devlog/20261128-every-scenario-on-the-warehouse.md`. This entry is what changed here.

## Added because a reader needed it

- Planes `names` (place names and city limits), `shore` (coastline, breakwaters, groynes, piers), `water`
  (streams and culverts) and `outlines` (Natural Earth's countries), with recipes `osm-names`, `osm-shore` and
  `osm-water`. Schemas in `docs/lines-and-names.md`. Roads gained `oneway`.
- The `file` recipe takes `held`: a copy already in use on this machine is deposited under the day it was
  fetched. Fourteen of the engine's small global files went in this way, so the engine reads from the store the
  same bytes its runs have used since early November. Each was checked against the engine's hash list after
  the push: fifteen of fifteen match (the fifteenth, Law Dome, was already here and identical).
- A place `san-francisco-bay` (the Bay Area model's window) with OpenStreetMap roads, names, shore, water and
  buildings, Microsoft's footprints, the city's own 177,151 footprints with lidar heights, and a massing of
  316,592 buildings, 162,744 of them on the city's measurement.
- `buildings/lacounty-palisades-2025`: the county layer cut to the Palisades fire, which is the set the
  Palisades scenario scores against. Listed only, like its sibling.

## Two faults found by having a reader

- **Rows with an empty identifier were dropped** by `arcgis-buildings`. The engine's old copy of the county
  layer had 13,292 Palisades footprints and the product had 13,101. Fixed; the product was rebuilt before it was
  pushed. `buildings/lacounty-2025-fires/pacific-palisades/2026-11-28` was pushed (as a listing) before the fix
  and is short by those rows; the Palisades massing made from it lacks nothing, since its outlines are
  OpenStreetMap's.
- **One Overpass mirror serves an old map.** kumi.systems answered with the map of 31 May 2026. The engine's old
  kept answers mostly came from it. The tool no longer asks it; it should read the timestamp in every answer
  and refuse an old one, and record the timestamp on the item. Not done.

## Not done

- No check of the map's date per answer (above).
- Building coordinates are rounded to five decimal places, about a metre. That is coarser than a county's survey
  and it showed: the cells under buildings in the Palisades differ slightly from the engine's old raster.
  Six places would cost about a seventh more bytes.
- The Bay Area model itself is unchanged. Its repository asks that prepared assets stay in git and it publishes
  from `main`, so moving its scripts onto these products is a change for its own room.
- Licence fields for the deposited tables were carried from the engine's notes; several say "recalled".
