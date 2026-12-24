# The baseline before upstream's merge

Made-up projects and records of what the engine did on 24 December 2026, at `f39ae28a8`, so that a merge can prove that no
saved work is lost. Everything here is invented; nothing comes from a real project or from Autodesk.

| What | Where |
|---|---|
| The projects as scripts, run by any version as far as it can | `scenes/*.scene` (`scene.rs` says how a line reads); the files they read are `assets/` |
| The same scenes saved by each version | `saved/<who>-<version>-<scene>.bimcraft.gz` |
| What each file held, by the engine that saved it, and what opening it here changes | the `.json` beside it |
| Every command and its parameters | `commands.json` |
| Pictures of plans, a ceiling plan, sections, 3D views and a sheet | `pictures/` |
| Kinds and fields of the model no fixture holds, with why | `unfilled.txt` |
| Stairs, the rows of the two points, property lines and a storefront, the heights spots and level heads print, IFC's GUIDs, walls' outlines to the last bit (`extra.rs`) | `figures-extra.json` |
| Every solid, plan mark and opening of every family, by type | `families.json`, `families-odd.json`; the families as files, `families/*.json` |
| What the conversion of a family from before makes of each of those files, by a seed that is always the same | `converted-families.json`, written once by `the_converters_output_is_the_recorded_one` (`src/convert_tests.rs`) with `BIMCRAFT_BLESS=1`, where there is none |

**Who saved them.** `today` is this repository's engine at the baseline, and `today-*-kept` the same projects as merge
entries, `{"revision", "elements": {guid: json}, "project": {key: json}, "ids": {guid: id}}`. `ours-18` to `ours-33` are the engines
published on this fork's releases, named by the newest format each reads; `made_by` has the commit. A project is written in the
lowest format it needs, so the number a file really holds is its `format`; together they hold 18, 19, 20, 22, 24, 25 and 27 to 33
(21, 23 and 26 were never published). `upstream-17`, `-20` and `-21` are upstream's releases 0.11.0, 0.12.0 and 1.0.0-pre.1, and
`-22` its commit 77029ecb9; their `-own` project is made of upstream's own commands (`upstream.scene`).

**A sidecar.** `counts`, `library`, `figures` (the sums of `elements`' areas, volumes, lengths and weights) and `mesh` (the 3D's
area and box, read out of the glTF) are the saving engine's, measured in its own file opened again; `refused` is what that version
could not make. `on_opening` is what today's engine finds otherwise, and must go on finding: `changed` figures as
`[then, now]`, what was `left_out`, how many elements' GUIDs are gone (`elements_lost`), or why the file is `refused`.

**Families** (`families.rs`). `scenes/families.scene` has a family for each kind of form on each of its planes, solid and as a void,
and one each for what sizes, nests, cuts, hides and styles them, all lopsided; `families-odd.scene` has those the engine opens and
upstream's check would refuse, in a project of their own so that one refused loses no others. The record has each solid's
volume, centre, box and second moments, so a solid mirrored or turned over within its box is seen, and each family once more at a
width no type has. It is compared with the families come by four ways: the project saved, its entries, the family files and the
scene run again. A solid is the same to 1 in 1,000,000 of its volume and 0.01 mm. `make_todays_families` (ignored, run by the
same `make_todays` filter) wrote `saved/today-families*` and `families/*.json`; `BIMCRAFT_BLESS=1` writes the record from the saved
project, so after the merge read its diff before keeping it.

**What comes through entries** (`today-*-kept`, each project told as entries and taken in again) has tests of its own, ignored
until entries of before are converted as files are (step 0.6). `record.rs` and `measure.rs` are also read by
`src/convert_tests.rs`, which asks of the conversion what these ask of the whole engine.

**When something here fails.** A difference made on purpose is recorded with `BIMCRAFT_BLESS=1` and its reason said in the
commit; read the diff of the sidecars, line by line, before committing it. `figures`, `counts`, `figures-extra.json` and the projects themselves are never
made again after the merge. `make_todays` (ignored) wrote `today-*`.

**Tests that already failed** on 24 December, before the merge: `model_tests::view3d_gpu::picking_the_mesh_through_a_section_box...`,
`..._in_hidden_line...` and `..._with_a_scan...` (85, 85 and 105 of 34,240 pixels), and in the interface
`curtain::a_duplicate_of_a_curtain_wall_type...` (the copy loses `embed`) and `popup::popup_actions_and_close_stay_visible...`.
