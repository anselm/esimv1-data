# Buildings and their heights

A map of outlines is hard for a person to read. The same outlines drawn as volumes are a town. So the `buildings`
plane treats height as the thing to get right, and says for every building where its height came from.

## The schema, `buildings-1`

A product is a GeoJSON `FeatureCollection`. Each feature is one outline, a `Polygon` with one ring.

| Property | Meaning |
|---|---|
| `id` (on the feature) | The source's own identifier with a prefix: `osm:way/123`, `portland-city:1N1E34CC-7000-B1` |
| `height_m` | Height above the ground in metres, or null where the source states none |
| `height_source` | Where the height came from; see below |
| `levels` | Storeys, where the source states them |
| `kind` | The source's word for what the building is, where it has one |
| `name` | A name, where the source has one |
| others | Fields the request asked to keep from the source, under their own names |

## Where a height can come from

In order of trust, best first:

| `height_source` | What it is |
|---|---|
| `survey` | Measured by a city or county (lidar, photogrammetry, permits), taken from its own footprint layer |
| `lidar` | Read from a lidar surface by this tool. Not built yet |
| `tag` | A `height` tag on the map |
| `levels` | Storeys stated by the source, times 3 m |
| `ml` | Estimated by Microsoft's model from pictures taken from above |
| `neighbours` | The middle height of at least three buildings of similar outline within 150 m |
| `estimate` | A rule from the building's kind and the area of its outline |

The last two are guesses for drawing. They are not measurements, and a model that needs a building's height for a
calculation should leave those buildings out or say that it used them.

## The collections

- `buildings/osm`: outlines as OpenStreetMap has them. Few carry a height.
- `buildings/microsoft-ml`: outlines a model drew, with its height estimate where it gives one.
- `buildings/<a city or county>`: surveyed outlines from an ArcGIS feature layer, where one is published.
- `buildings/massing`: one set of outlines with a height on every one. The request names the outlines to use
  (`base`, by default OpenStreetMap's) and may name a survey whose heights to prefer. How a height is borrowed from another
  source is the next section.

## Borrowing a height from another source's outline

Two sources rarely draw the same building the same way, so a height has to be carried from their outline to ours.
Since 29 November 2026 the sizes of the two outlines must agree, in this order:

1. Their outline holds our middle, or we hold theirs, and its area is within two and a half times ours either way.
   The closest in area wins.
2. Otherwise their outline holds our middle and is larger than that: ours is a part of it and takes its height.
3. Otherwise the smaller outlines of theirs whose middles lie inside ours, if together they cover a quarter of
   ours: their middle height, weighted by area.
4. Otherwise, if something of theirs overlaps ours, no height from that source.
5. With nothing overlapping, the nearest middle within 12 m, if its area is within four times ours.

Until that day the rule was only "the outline that holds our middle, else the nearest within 12 m". It gave a wide
low building the height of a tower standing on it: in San Francisco the two-storey Golden Gateway Garage, the podium
under One Maritime Plaza, carried the tower's 115.7 m. It also gave garden sheds the height of the house beside
them. In the San Francisco Bay product about 5,900 small outlines (median area 14 m2) lost a borrowed Microsoft
height this way and now carry a guess from their kind and size.

A survey can also be older than the building. San Francisco's lidar was flown in 2010 and reads 0.2 m for the
61-storey Salesforce Tower, finished in 2018. So a survey height under half of what the map itself states for the
building (its `height` tag, or its storeys at 3 m each), less 3 m, is set aside and the map's statement is used.
In the San Francisco Bay product this moved 109 buildings from `survey` to `tag` or `levels`. A building the map
says nothing about has no such check, so a new building with no tags can still carry an old, low survey height.

The other direction is not checked: 17 buildings there have a surveyed height more than three times what their
mapped storeys would give, and whether the storeys or the match is wrong in each is not known.

Products made before 29 November 2026 keep the heights they were made with. No other place's massing has been
remade.

A surveyed layer's row whose own identifier is empty is still a building and is named by its row number
(`lacounty-palisades-2025:row/5121`). Until 28 November 2026 such rows were dropped without a word, which lost
191 of the 13,292 Palisades footprints; `buildings/lacounty-2025-fires` of that day was made before the fix and
is short by those rows.

Each item's `esim:quality` block counts its buildings by `height_source`, so a reader can see at once how much of
a town is measured and how much is guessed.

## Two towns, as built on 27 November 2026

| | Outlines from | Buildings | survey | tag or levels | ml | neighbours | estimate |
|---|---|---|---|---|---|---|---|
| Portland, Oregon | the city's inventory | 354,413 | 308,056 | 13,721 | 23,805 | 5,409 | 3,422 |
| Sausalito, California | OpenStreetMap | 6,592 | 0 | 43 | 5,595 | 266 | 688 |

Portland rests on measurement for 87 percent of its buildings. Sausalito rests on Microsoft's estimates for 85
percent and on guesses for 14 percent, until lidar heights are built here.

![Downtown Portland coloured by where each height came from](img/portland-massing-by-source.png)

*Downtown Portland by height source: green measured by the city, blue from storeys, yellow Microsoft's estimate,
orange and red guessed.*

## What is known about the estimates

The Sausalito scenario compared Microsoft's estimates with one-metre lidar over 3,346 buildings: the estimates
were 0.4 m low at the median, half were within 1.2 m and nine tenths within 3.3 m. That is one town on a hillside
of houses. It says nothing certain about towers or about another country. The 12 m distance in the matching rule comes from the
same work; the size tests added on 29 November 2026 have not been checked against lidar.

The `neighbours` and `estimate` rules have not been checked against anything.

## Not yet

- Heights from lidar, which exists as open point clouds for much of the United States and would outrank the rest.
- Buildings in parts (a tower on a podium). The city of Portland publishes these as a second layer.
- Roof shapes.
- Overture Maps as a source, which already combines several of these.
