# Share the D2 grid and floating panel across shell modes

Accepted · [#17](https://github.com/ziacik/amelie-desktop/issues/17) · Extends [ADR 0009](0009-focus.md) and [ADR 0050](0050-controls.md). Supersedes the panel renderer choice in [ADR 0040](0040-focus-alpha.md).

## Rationale

Focus starts a fresh process on each Super tap. A stable home needs explicit pin order and local counts that survive that process. The [D2 reference](../design/context/README.md) keeps the query above the grid. The floating panel needs transparent margins even though the pill itself is opaque.

## Consequences

- Resolve optional pin IDs and launch counts against the [current catalog](../../src/catalog.rs). Count successful GIO launches from the launcher only. Store IDs and counts locally without queries or timestamps. Missing state falls back to alphabetical order. A failed write must still let the launcher close.
- Use one [layout](../../src/grid.rs) for pointer targets, arrow movement and keyboard scrolling. On wide displays the full catalog scrolls beneath the pins. If the pins need several rows or leave too little room, scroll the whole body. Keep the query and shortcuts fixed. Tab toggles the catalog on an empty field. [ADR 0053](0053-focus-search.md) adds window group selection and counts explicit new-window launches.
- Reserve 69 logical pixels on the panel output. Prefer wgpu for both installed surfaces. Keep the tiny-skia fallback usable even when its XRGB buffers obscure the wallpaper in transparent areas. Keep the panel out of keyboard focus and the first logout click reversible.
- Compare [fixed renders](../../README.md#try-the-iced-gallery) separately from the [installed session](../../README.md#test-the-d2-launcher-and-panel). The fixed renders use the no-blur fallback and letter icons so local icon packages cannot change them.
