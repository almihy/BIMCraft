# Materials: appearance

**Before the merge.** BIMCraft's own line has a `docs/areas/materials.md` too, about its Materials window (three columns, search, stars, a
cube, image fills, a material's parameters). It arrives with the merge. Keep both: that page's text first, this one under it. Nothing
here builds a second window; the Appearance tab goes into that one.

Built so far: `crates/model/src/appearance.rs`, without format 103's new fields. Everything below it is the plan, waiting for the files it touches to be free.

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

## Format 103: an appearance is an entry of the project's library

Agreed with the parity session on 29 December (its NOW.md, part 21), and to be built on WALLS STEADY, reviewed by it before anything is
saved. **What is said here of names and entries cannot be changed once a project is saved with it.**

1. **An appearance has a name of its own, in a list of its own: `Model::appearances`, beside `materials`.** A material names it:
   `Material::appearance: Option<String>`. Several materials may name one, and an edit of it changes them all, as in Revit (Leejam's 117
   materials stand on 99 appearances). The numbers are never inside a material.
2. **What it needs as any entry of the library:** make, rename (every material that names it follows), copy, purge (one that no material and no
   placed piece names), insert from another project (under a free name where the same name says something else), and an answer to deleting one in use, as
   task 31's sweep types give it. The places are those sweep types touch.
3. **Who wears it.** A material of the model, and a part of a piece placed in Visualise, by the appearance's name. "In 3 places" counts every one,
   through whatever material. "Duplicate for this one alone" makes a second entry and names it there only: for a wall that is a second
   material too, since a wall wears a material and not an appearance.
4. **A library's material taken into the project** becomes an entry with its name, `from` its slug, and only what differs from it: the first change
   makes it, never a look alone. The library is not changed.
5. **The average stays the material's own `color`**, and "use render appearance" is the material's yes or no, on unless a person set the colour by
   hand (`Material::color_from_appearance`). So a plan, a shaded view and a map that can't be had all draw the right colour.
6. **Class.** A person's Class on the material (`Material::parameters["Class"]`) wins; an appearance's `class` is where one starts.

### Its new fields

Each may be left out, and **the file never holds a number nobody chose**: a slider put back where it was takes the field away.

| Field | What | Range | Not said |
|---|---|---|---|
| `specular` | what is sent back head-on, of what is no metal: 0 to 1 for 0 to 8 % | 0 to 1 | drawn as 0.5 |
| `normal_strength` | times the normal map; under 0 its bumps are hollows | -2 to 2 | drawn as 1 |
| `ao` | how much of the hollows' map counts | 0 to 1 | all of it, but none where there is a normal map: not the same as 1 |
| `offset` | its pictures moved, mm, in `Texture::offset`'s sense | as `Texture`'s | not moved |
| `angle` | its pictures turned, degrees, as `Texture::angle` | as `Texture`'s | not turned |
| `openness` | the share that is holes too fine to see | 0 to 1 | none |
| `brushed`, `brushed_turn` | metal brushed in fine lines, and which way they run, degrees | 0 to 1; 0 to 360 | not brushed |
| `maps.glow` | an sRGB picture over `glow`: white glows fully, black not at all | a SHA-256; in `map_names()` | all of it glows |

Water's own (wind, run, clarity) come in one more list before the number is taken, and the lamps' if they are ready.

- **Two that could be said twice.** `specular` goes for what is sent back and `ior` only for bending. `openness` is taken first, then what is left lets
  light through by `transmission`.
- **`angle` and `offset` are the appearance's for Realistic, and `texture`'s for the shaded view.** Neither is copied into the other. The renderer's
  own word is `rotation` today; the feed says it so.
- **No `template`.** Which rows a panel shows is told by the class and by what is filled: height, "Displacement"; holes, "Custom Alpha"; a coat, "Car
  Paint". Glass, cloth, water and foliage are classes already (Glass, Fabric, Water, Plant), so choosing one of those sets `class`. Choosing a kind that
  is only a layout is the panel's own memory and is not saved. An unknown class reads as not said.
- Roughness, metal and hollows given as three files are packed into `orm`, and a picture turned round is turned round once, when it is brought in:
  neither needs a field.

### Open: where one face's pictures begin

Not part of 103: a face's own alignment takes a number of its own (NOW.md, part 22).

- **Today** only a floor's top has one: `Floor::pattern_origin` and `pattern_angle` (toposolids too), which the plan's surface pattern goes by. 0, 0 is what a
  new floor has, and "never aligned" cannot be told from it. A wall's, a ceiling's or a roof's face has none.
- **What the feed says from it** (agreed with the materials session on 29 December): each shape may list `faces`, each with its triangles, `origin`, `along` (to the
  right as one stands in front of it; the picture's height runs along normal x along), `angle` against the clock, and `round` for a curve. A floor's top always says its own; a wall begins at the
  foot of its start on both sides. That needs no format.
- **To settle for the number:** a list on the element, by the face's name as paint has it (`exterior`, `interior`, `top`, `bottom`, `all`), each with a shift, a turn and
  a size over the material's; whether the plan's pattern goes by the same (it should: one alignment, two pictures); whether a floor's two fields move into it; what
  becomes of it when a wall is split, joined or turned round; and "never aligned" as a thing that can be said.
- **The hand that sets it** is Visualise's "Place on surface" and the editor's Align and arrow keys on a pattern line. It may begin with floors, on the fields there are.

### Two people, and the file

- Live merge joins **an appearance field by field**: one changes the colour, the other the roughness, and both stand. `maps` is joined map by map, `glow`
  whole. A rename and a change of a field at once both stand.
- A new field an older version would drop is a change of format: the number is 103, one step for all of this. The step does nothing to a file from before:
  it has no appearances, and is drawn by `surface`. Nothing is converted, so nothing can be converted wrongly.
- Tests: an older file opens and says no `left_out`; a file with appearances opens and saves the same; one shared by two materials changes both; rename,
  purge and delete while in use; two people on two fields; a newer file is refused by its number.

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

`MaterialEntry` holds a `Material`, which only names its appearance: the entry takes that one with it. `deny_unknown_fields`: an older version refuses the
file. `version` goes up, and a newer file is told as newer. The maps stay by reference; a favourite used in another firm asks its own host, and
keeps its average colour if the host has none. Pictures of the project's own (`images`) go on as they do.

## Commands

`appearance` makes one or changes it by its name: the fields above, each `null` to leave it unsaid. `material` takes `appearance`, the name of one, or `null` for none. A map is given as its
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

**Shared, as in Revit.** Several materials may stand on one appearance, and an edit changes them all (Format 103, above). The tab says in how many
places it is, and has Duplicate for one alone.

## Order, once the files are free

1. `Model::appearances` and `Material::appearance`, their check, rename, purge and insert, the live merge field by field, the format number, the commands,
   favourites. Engine tests.
2. Texture coordinates and materials in `mesh_in.rs` and `Form`.
3. The host's map source in `crates/web` and in the window.
4. The window's tab.
5. glTF and IFC out.
