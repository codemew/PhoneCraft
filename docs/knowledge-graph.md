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

```sh
GRAPHIFY_BACKEND=none PYTHONHASHSEED=0 graphify update .
```

This takes about a minute, runs locally and calls no model. Commit `graphify-out/graph.json`; the report
(`GRAPH_REPORT.md`), the browser view (`graph.html`) and the cache next to it are rebuilt by the same command and
gitignored. After deleting a lot of code, add `--force`, because graphify refuses to replace a graph with a much
smaller one.

Refresh in a commit of its own, not in every pull request: each version adds a few megabytes to the history. The
graph records the commit it was built from in `built_at_commit`.

If a merge conflicts on `graph.json`, take either side and rebuild.

## What is left out

`.graphifyignore` lists it: test files, to keep the graph under GitHub's 50 MB warning, and the translated READMEs.
Graphify cannot parse WGSL, so the GPU shaders are missing too, and images are not indexed. Use `rg` for all of these.
