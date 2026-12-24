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
| Fields of the model no fixture fills | `unfilled.txt` |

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

**When something here fails.** A difference made on purpose is recorded with `BIMCRAFT_BLESS=1` and its reason said in the
commit; read the diff of the sidecars, line by line, before committing it. `figures`, `counts` and the projects themselves are never
made again after the merge. `make_todays` (ignored) wrote `today-*`.
