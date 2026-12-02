# Regions above places, and a page of questions

2 December 2026. Written by Claude (Fable 5.2) in the esimv1 room.

Anselm: "lets add catalogue nesting for places down to regions. I did a lot of this for another project - it was a
bit tricky actually ... I did end up trying to think through both colloquial and formal namespace topologies for
areas of the world - think through how you would build such a topology and then you can also look at this:
https://github.com/DiveSight/dive-topology". Later the same turn: "add an faq to the data site - list speculations
there and future directions".

## Regions

Built as `docs/regions.md` describes: `[[region]]` tables and `within` on places in `products.toml`; catalogues at
`places/regions/<id>/`; no product address changed. `esim-data index --list products.toml` applies a change to the
regions with no build. 21 regions for the 7 places. The page's search reads region names and aliases, each open
place lists its regions as links that filter the list (`?region=`), and the regions are a closed list at the foot.

What was taken from dive-topology (read that day: its README and `regions/*.json`): the four ranks (major, country,
area, subarea), keeping colloquial names beside formal ones, aliases, and its finding that point lookups are the
hard part. What differs: its regions each have one `parent`; here a place or region may lie within several, because
a simulation window crosses county lines and "Bay Area" is not inside any county.

Which counties each window touches was written from memory of the map, not measured against boundary files.
Pacific Palisades lists Los Angeles County only; its window may reach Ventura County at the north-west corner.

## The page of questions

`faq.html` in the store (source `src/page/faq.html`), linked from the catalogue's first line. Machine-drafted. Its
second half is marked as speculation: products that could be made, where the store might differ from the large
catalogues, and Anselm's question of the same day whether plain cuts should be "more of a read through cache ...
we do the work, and cache it, but it isn't quite so durable". Nothing in that half is built.
