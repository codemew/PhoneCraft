# Knowledge graph

`graphify-out/graph.json` is a queryable map of this repository built by
[graphify](https://github.com/Graphify-Labs/graphify) (Apache-2.0): symbols, calls, imports and types from the
code, and headings and links from the Markdown docs. It is a developer tool; nothing in the build or the app
depends on it.

Every edge is tagged `EXTRACTED` (read from the source) or `INFERRED` (resolved by graphify). Treat an inferred
edge as a lead and check it in the source.

## Install

```sh
uv tool install "graphifyy[leiden]==0.9.133"
```

The PyPI package is `graphifyy`, with two `y`s. Use this version so that rebuilds stay comparable; a version bump
rewrites the whole graph, so give it its own commit.

## Query

Run these from the repository root:

```sh
graphify query "how does export render a photo"   # the part of the graph around a question
graphify explain CommandSpec                      # one symbol and its connections
graphify callers str_param                        # call sites
graphify path render_photo crates/develop/src/settings.rs::DevelopSettings   # how two things connect
```

A name that matches several nodes is refused and the candidates are listed; pass `<file>::<symbol>`, as in the last
line, or one of the listed ids.

## Refresh

Refresh the graph after every change to a function or file, and after merging a pull request or `main`. Commit the
change first, because the graph records the commit it was built from in `built_at_commit`, then run:

```sh
GRAPHIFY_BACKEND=none PYTHONHASHSEED=0 graphify update .
git add graphify-out/graph.json
git commit -m "chore: refresh the knowledge graph"
```

This takes under a minute, runs locally and calls no model. The report (`GRAPH_REPORT.md`), the browser view
(`graph.html`) and the cache next to the graph are rebuilt by the same command and gitignored. After deleting a lot
of code, add `--force` if graphify refuses to replace the graph with a much smaller one.

Keep the refresh in a commit of its own, on the same branch as the change. One refresh covers all the changes of a
task. A small change adds about 0.2 MB to the history.

Two branches that both refresh the graph will conflict on `graph.json`. Take either side, finish the merge and
refresh again.

## What is left out

`.graphifyignore` lists it: test files, to keep the graph under GitHub's 50 MB warning, and the translated READMEs.
Graphify cannot parse WGSL, so the GPU shaders are missing too, and images are not indexed. Use `rg` for all of these.
