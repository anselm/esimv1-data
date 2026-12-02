# The catalogue page as a list of places

2 December 2026. Written by Claude (Fable 5.2) in the esimv1 room, on Anselm's review of the page.

Anselm, on the page as it stood: "I don't understand why we bother to list examples of search strings underneath
search; please remove." "just put search at the top; leave it up there - don't belabor each asset, this is just not
scaleable to thousands of assets." "let's not call it esimv1-data; lets just call it something like terrestrial
simulation data warehouse. underneath that it is ok to say that we have say 68 products or so on and link to the
source repo, and can say it is a STAC catalog page." "the home page paints the same subjects several times in a row
... the whole home page feels bespoke, highly custom, instead of a scaleable data warehouse."

What the page is now (`src/page.rs`, `src/page/browse.js`):

- A title, one line of counts with the catalogue and the source repository, and a search box.
- One line per place: its name, how many products, which kinds. A place opens to one line per product (collection,
  date, features, file, terms). Products tied to no place are under "The whole world".
- Only the newest date of a product is shown, with a count of earlier ones.
- No pictures, no place buttons, no per-collection prose. The collections are one closed list at the foot.
- The products travel as one JSON table inside the page and the script draws fifty places at a time.

Limits. The whole table is still in the page: at roughly 150 bytes a product that is fine to some tens of thousands
of products, and past that the page should fetch an index in parts. Without scripts the page shows only the title
and links to the STAC catalogue. Search matches the place's name, the collection's path, title, source and terms,
or a point typed as `lat, lon`.

Not done, on his word ("don't do anything here yet"): any change to the addresses. His question was whether the
store should be organised by place first. The store already has a by-place catalogue (`places/<id>/catalog.json`)
that links to the same items; the counsel given is in the hub's conversation of this day and comes to: keep one
address for the bytes, make the place catalogues the main way in, and let places nest in the catalogue, not in
the paths.
