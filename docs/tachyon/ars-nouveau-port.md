# Ars Nouveau port for Tachyon

This branch adds the first native Ars Nouveau implementation for Tachyon. Tachyon is a Rust rewrite, so this port reimplements observable mechanics from Ars Nouveau 5.13.3 and imports the player's own JAR data. It does not copy the Java source, JAR, textures, models, sounds or other copyrighted assets into this repository.

## What is in this branch

- `mod-ars-nouveau` contains the standalone Source automation and spell compiler. Its state is serde-compatible so a world can save it without a JVM. Projectile-form augment validation and deterministic volley kinematics are covered by tests.
- `horizon-port-pack` preserves Ars custom recipe JSON, block-state properties and the 5.13.3 namespace when a user imports `ars_nouveau`.
- `tools/check_ars_nouveau.py` audits a local import against Ars 5.13.3 counts and rejects missing custom recipes, blockstates or item declarations.
- `.github/workflows/tachyon-ars-nouveau.yml` runs native crate tests, importer tests, client checks, Android compilation checks and a Windows desktop artifact build.

## Importing the reference mod

The import is user supplied. Run the normal Horizon/Tachyon port-pack importer against an Ars Nouveau 5.13.3 JAR. The audit expects the same local instance directory under which the JAR remains in `mods/`. It never downloads or embeds the JAR.

```text
python3 tools/check_ars_nouveau.py <horizon-port-pack-cli> <instance-directory>
```

The native implementation currently covers the spell-book data model, glyph validation, typed cast effects, impact-event resolution for Harm and Break, and projectile kinematics, Source jars and links, timed Imbuement Chamber processing, apparatus recipes, Scribe's Table crafting and Source events. The 100% parity target includes every glyph, augment interaction, block entity menu, renderer, sound, particle, mob, worldgen entry, recipe, advancement and network/save behavior. CI is the acceptance gate for each increment.

## Parity ledger

| Area | Current branch | Acceptance proof |
| --- | --- | --- |
| Import and namespace ownership | Implemented for 5.13.3 data | `check_ars_nouveau.py`, port-pack tests |
| Spell book and glyph rules | Native rules crate | `cargo test -p mod-ars-nouveau` |
| Source automation and crafting | Native rules crate | `cargo test -p mod-ars-nouveau` |
| Client/server wiring | Source block lifecycle bridge, persisted spell runtime and data-only impact bridge implemented. World effect execution remains incomplete | Tachyon client checks and playtest artifact |
| Rendering, sound and particles | Not yet complete | Dedicated playtest checks |
| Full 5.13.3 parity | Target | All rows above green plus feature ledger review |

### Glyph catalog audit

The Ars Nouveau 5.13.3 `GlyphLib` catalog contains 83 built-in IDs. The native spell validator now registers all 83 IDs, including all five cast methods,
action glyphs and augments. Costs, tiers and compatibility rules are represented in
the rules crate. Freeze, Slowfall, Snare, Smelt and Wither compile to typed effects.
The remaining registered actions compile to `Effect::Unsupported` until their
world-side executors are implemented, so they remain visible in validation and never
masquerade as another effect.

The catalog count is derived from `GlyphLib.java` in the local Ars 5.13.3 reference
JAR used for audit work. That JAR and its assets are not copied into this repository.

A branch build passing CI is a reproducible milestone. It is not treated as 100% parity until the remaining ledger rows are proven.
