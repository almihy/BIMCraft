# Materials: appearance

**Before the merge.** BIMCraft's own line has a `docs/areas/materials.md` too, about its Materials window (three columns, search, stars, a
cube, image fills, a material's parameters). It arrives with the merge. Keep both: that page's text first, this one under it. Nothing
here builds a second window; the Appearance tab goes into that one.

Built so far: `crates/model/src/appearance.rs`. Everything below it is the plan, waiting for the files it touches to be free.

## What there is

`Appearance` says what a material is like in light: `class`, `color`, `roughness`, `metalness`, `ior`, `transmission`, `thin`,
`tint_distance`, `glow`, `coat`, `coat_roughness`, `sheen`, `translucency`, `tile`, `relief`, `maps`, `licence`. Metal and roughness as
glTF has them. The same names are a library's `material.json`.

- **Every field may be left out.** `Appearance::surface(name, &Material)` gives a renderer a `Surface` with every number there: what is said
  stands, the rest comes from the class's usual, then words of the name ("polished", "painted", "frosted"). The class is said, or told by
  the name's words in the interface's languages, or by the texture's kind, or, for one half clear or more, glass.
- **Maps multiply.** With a map of roughness and metalness, what isn't said is 1. With a colour map, a colour not said is white.
- **Maps are files elsewhere.** A project holds each map's SHA-256, never a path or an address (`is_sha256`). `with_maps` turns a library's
  file names into them.
- **Checked** by `Appearance::check`: finite, in range, texts capped. `surface` holds to the ranges even for one that was not checked.

## How it joins `Material` (`model.rs`)

1. `pub appearance: Option<Appearance>`, left out of a file when none. One material: colour, patterns, `texture` and `transparency` stay what
   drawings and the shaded view read.
2. `Model::check` calls `appearance.check()`, saying which material.
3. **The average is the material's own `color`.** Giving a material a library's appearance sets `Material::color` to the library's `average`
   (`index.json`), and `transparency` from how much light passes. So a plan, a shaded view and a map that can't be had all draw the right
   colour, and no field is needed for it. This is Revit's "Use Render Appearance" on the Graphics tab: a yes or no, on unless a person sets
   the colour by hand (`Material::color_from_appearance`).
4. **Class.** After the merge a material has a Class parameter (`Material::parameters["Class"]`, Revit's Identity tab). A person's class
   there wins; `Class::named` reads it, Revit's own names too. An appearance's `class` is where one starts.
5. **Turned and moved.** The agreed fields have a tile and no angle or offset. `Texture` has both. Either `Appearance` gains `angle` and
   `offset`, or a material with an appearance reads them from its `texture`. The first is the cleaner one, and is the lead's to decide.

## The file

A new field an older version would drop is a change of format. One number: `MERGED_FORMAT` up by one in `convert/lineage.rs`, and `merge::FORMAT`
beside it, **the number given by the parity session**, not taken here. The step itself does nothing: a file from before has no appearance,
and is drawn by `surface`. Nothing is converted, so nothing can be converted wrongly. Tests: an older file opens and says no `left_out`; a file
with an appearance opens and saves the same; a newer one is refused by its number.

Live merge joins a library entry field by field; `appearance` is one field, taken whole. Two people editing one material's roughness and
colour at once: the later wins, as for `texture` today.

## The maps, and who has them

The model knows numbers and names. The host gives the bytes.

- `trait MapSource { fn bytes(&self, sha256: &str) -> Option<Arc<[u8]>>; }`, asked by the renderer only, never by the model or a command. The
  browser's host answers from the library's address or the firm's file store; the window's from a folder.
- What comes is hostile. The host hashes it and refuses what isn't its name. The decoder has caps of its own: 64 MB, 8,192 px a side, and PNG,
  JPEG and later KTX2, by their first bytes.
- A map not there yet, or not to be had, leaves the plain numbers and the average colour, and the picture says nothing false.
- `prune_images` is not concerned: nothing is held. The firm's store keeps a map while any saved version of a project names it; `Model::map_names()`
  lists them for the server.
- **The core gets no hashing crate.** The host hashes; the core checks 64 characters.
- Exports: glTF out writes `Surface` as glTF's own material and extensions, with maps only when the host gives them. IFC writes the colour and
  transparency it does now, and roughness as `IfcSurfaceStyleRendering`'s specular roughness.

## Favourites (`favorites.rs`)

`MaterialEntry` holds a `Material`, so an appearance travels with it with no change but `deny_unknown_fields`: an older version refuses the
file. `version` goes up, and a newer file is told as newer. The maps stay by reference; a favourite used in another firm asks its own host, and
keeps its average colour if the host has none. Pictures of the project's own (`images`) go on as they do.

## Commands

`material` takes `appearance`: an object of the fields above, each `null` to leave it unsaid; or `null`, to take it all away. A map is given as its
SHA-256, or `{"path": …}` to a file the host has given, which it hashes and stores. `{"library": "oak-planks-natural"}` takes a library's whole,
with the name and class if the material is new. Two more, read only: `material_surface` (what a material comes to, and which numbers are worked
out) and `material_library` (slug, name, class, tile, average; by words and class), for the agent to choose by.

## Models read (`mesh_in.rs`)

It leaves out textures and texture coordinates today and keeps a name and a colour.

1. `Part` gains `uv: Vec<[[f32; 2]; 3]>`, empty or one for each triangle, from `TEXCOORD_0` (floats, or normalised bytes and shorts) and an OBJ's `vt`;
   finite, within ±1e6, else the part has none. `Material` gains the glTF numbers it can say (`metallicFactor`, `roughnessFactor`, `alphaMode`, and the
   extensions for transmission, ior, sheen, clearcoat, emissive strength and volume) as an `Appearance`.
2. `extras.material`, a slug, wins over all of that: the library's appearance by name, asked of the host. A slug nobody knows leaves the file's numbers.
3. `Form` gains `uv: Arc<Vec<[[f32; 2]; 3]>>` beside `mesh`, left out when empty; `Form`'s check asks for one a triangle or none. That is a change of the
   family's shape, in the same format step. At 100,000 triangles it is 2.4 MB in memory, and about 6 MB as JSON: store it packed (base64 of `f32`), as
   a mesh should be too.
4. **Units.** A library model's coordinates count tiles: 1.0 is one repeat of its material's `tile`. So a sofa in linen may be given leather, and the
   leather's grain comes out at its own size, if the renderer scales by the two tiles.
5. A family's material is still a name, so a type's material parameter, paint and phases work on a chair as on a wall.

## The Materials window

Revit's, from Autodesk's public help: the Identity tab is the description, maker and cost; Graphics is how it is drawn where a view isn't realistic,
with "Use Render Appearance" taking the average of the appearance; Appearance is how it renders, with Replace to take another asset from the browser
([Graphics](https://help.autodesk.com/cloudhelp/2024/ENU/Revit-Customize/files/GUID-5DFA9F47-B6FF-4D79-A240-FA27BEA7C7AB.htm),
[Appearance](https://help.autodesk.com/view/RVT/2024/ENU/?guid=GUID-03A2730E-AAEE-42F6-88BC-3C9718B9F5DD)). Words, layout and pictures are our own.

- **Identity**: comes with the merge.
- **Graphics**: comes with the merge; add "Use render appearance" beside the shading colour.
- **Appearance**: a ball in the renderer's own light at the top (the cube until the renderer is there); Replace, opening the library by class with
  pictures and a search; then the numbers in groups that open: Colour and picture (with the tile's size, across and up), Finish (roughness, metal, lacquer),
  Light through it, Light from it, Relief, Cloth. A number worked out shows grey with "from its name" and turns solid when typed; a small arrow gives it
  back. Whose it is stands at the foot, for a scan.

**To check in Revit, then for the owner.** From memory, not from a page read: in Revit several materials may use one appearance asset, and an edit then
changes them all. Here each material has its own numbers, and only pictures are shared, by their SHA-256. The editor is meant to behave as Revit does, so
if Revit does share, either assets become entries of the library that a material names, or the owner agrees to the difference.

## Order, once the files are free

1. `Material::appearance`, its check, the format number, the `material` command, favourites. Engine tests.
2. Texture coordinates and materials in `mesh_in.rs` and `Form`.
3. The host's map source in `crates/web` and in the window.
4. The window's tab.
5. glTF and IFC out.
