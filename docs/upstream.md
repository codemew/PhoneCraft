# Taking LightCraft's updates

PhoneCraft is a fork of [LightCraft](https://github.com/storytold/lightcraft) by the ArtCraft team. LightCraft moves
fast, often dozens of commits a day, so the fork is kept so that its updates merge with little work.

## Update

Once, tell git where the original is:

```sh
git remote add upstream https://github.com/storytold/lightcraft
```

Then, for each update:

```sh
git fetch upstream main
git switch -c update-lightcraft
git merge upstream/main
cargo xtask ci --quick          # what the update touched still builds and passes
git push -u origin update-lightcraft
```

Open a pull request from that branch, so that CI runs all tests before the update reaches `main`. Refresh the
knowledge graph last (`docs/knowledge-graph.md`).

**Merge, don't rebase.** `git pull --rebase upstream main` would rewrite every commit of ours, and `main` is public:
the rewritten one could only be pushed by force, and every clone and release tag would point to commits that are gone.
A merge keeps both histories, and git remembers what is merged already, so the next update brings only what is new.

Smaller steps are easier: once a week conflicts less than once a quarter.

## Conflicts to expect

| File | What to do |
|---|---|
| `README.md` | Keep ours: `git checkout --ours README.md && git add README.md` |
| `README.zh-hans.md`, `README.zh-hant.md`, `docs/brand/*`, `assets/app-icon/lightcraft-small.svg` | Ours doesn't have them: `git rm` them again |
| `assets/app-icon/*`, `packaging/icons.sh`, `packaging/nightly-icons.py` | Keep ours: they are PhoneCraft's icon |
| `docs/whats-new.md` | None: git keeps the lines of both (`.gitattributes`) |
| `graphify-out/graph.json` | Take either side, then refresh the graph |

Anything else is a real conflict between two changes to the same code: read both.

A new test of theirs may spell out a message with LightCraft in it as it is shown on the screen, and fail here. Write
PhoneCraft in that test; the message itself stays as it is.

## Where the name is

The code, its messages and their translations go on saying LightCraft, because renaming them would touch thousands of
lines that the original keeps editing. What a person sees says PhoneCraft:

- **Messages** change on their way to the screen, in `crates/ui-egui/src/brand.rs`. A new message of LightCraft's needs
  nothing. Text that is drawn without `i18n::tr` or `tr_format!` needs `brand::renamed`.
- **Links** (`crates/ui-egui/src/links.rs`), the updater (`UPDATE_APP` in `crates/ui-egui/src/lib.rs`), the map's and
  downloads' User-Agent and the software name in exported photos name this project.
- **The icon** is `assets/app-icon/`, and for Android `apps/lightcraft-android/res/`.
- **Android**: `AndroidManifest.xml`, the library's folder in `src/app.rs`, and `.github/workflows/android-release.yml`.

These still carry the original's name, and changing them would lose people's data or break the merge: the crates and
programs (`lightcraft`, `lightcraft-cli`), the settings folder, the `LIGHTCRAFT_*` variables, the app id
`ai.storyteller.lightcraft`, the desktop's default library folder, the desktop installers in `packaging/`, the software
name in DNG files (it is read back) and the documentation taken over from LightCraft.

## The original's brand

LightCraft's code is under MIT or Apache-2.0. The ArtCraft name and logos are trademarks and are not: its brand
licence asks a published, changed version to leave the logos out and not to present itself as an ArtCraft product, and
allows it to say in plain words that it is based on LightCraft by the ArtCraft team. Keep it so when an update brings
new uses of them, for example a link to the ArtCraft community in a menu.
