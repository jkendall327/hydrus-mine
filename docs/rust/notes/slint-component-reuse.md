# Sharing more of the Slint UI between windows (an option, not started)

Written 2026-12-10, from reading Slint 1.18.1's compiler
(`i-slint-compiler/passes/inlining.rs`). Nothing here has been tried or
measured; it is a possible way to make the compiled UI smaller, which is what
its build time and memory follow.

## Why it might be worth doing

The compiled UI is 102.6 MB of generated Rust in six crates, ~10 minutes and
up to 4.7 GB to build from nothing. 127 windows; the median one is 1.39 MB of
Rust (`ui-crate-sizes.md`). Locally the interpreted UI (`interpreted-ui.md`)
takes that cost away, so this would now pay off mainly in CI (~25 minutes a
run) and release builds.

## What Slint shares and what it copies

Slint generates a component once and instantiates it by reference, unless it
has to inline it, in which case every user gets its own copy of the code.

**Shared**: a component used as a plain element and fed properties, models and
callbacks. `Btn`, `TipButton` and `ListTable` are already this: a `Button`
written out costs ~4 KB of Rust each time, `Btn` once. The whole UI in one
crate was 87.9 MB against 196.7 MB with each window compiled alone, which is
the shared components being generated once. Components made by a `for` are
never inlined.

**Copied into each user** (inlined):

- the use site gives the component children (content for its `@children`), so
  a generic frame with a content slot saves nothing;
- the component is a `PopupWindow`, or its root is a `Flickable`;
- its root binds `opacity`, `visible`, `cache-rendering-hint`, a drop or inner
  shadow, or a percentage `width`/`height`;
- the use site sets `clip`, or sets `padding`/`spacing`/`alignment` on a
  component whose root is a layout that does not bind them itself, or animates
  a property the component does not bind;
- every exported window, which is always generated in full.

## What that means here

- **Data-driven windows shrink the UI; content-slot frames do not.** The
  options window's rows (row kinds as integers, one repeater) are the pattern:
  one window type whose content is a model. A family of dialogs that are a
  list, some fields and a row of buttons could be one window type fed by data.
- **The cost is on the Rust side.** Each window type has its own typed
  accessors (`set_rows`, `on_entered`); many dialogs sharing one window type
  share one set of generic properties, so their `*_window.rs` and their tests
  change with them. It is a refactor of both sides, dialog family by dialog
  family, not a `.slint` tidy-up.
- **Smaller steps exist.** A shared component that is inlined today because
  its root binds `visible` or `opacity`, or because users set `spacing` on
  it, can be made shareable by moving that binding inside (wrap the root) or
  binding the property itself. Finding which shared components are inlined
  most often would be the first thing to look for.

## How to measure before doing any of it

`target/tools/debug/slint-check FILE.slint OUT.rs` writes the Rust a file
generates, in seconds; the size of `OUT.rs` is the figure. Compare a window
before and after a change, or count how often a component's code appears in
a group's output to see whether it is being inlined. Setting
`SLINT_INLINING=true` inlines everything and shows the worst case.
