# Aeronautics Playtest Follow-up Plan

## Checkpoint on 15 December 2026

The seven follow-up groups are implemented through `56dc429916`. APK #34 targets `77e6607f2b`, including the release title update. Swivel Bearing landed separately in `7f779df0ad`. Use the matching executable and bundle when reproducing a result.

| Area | Regression coverage and remaining checks |
| --- | --- |
| Creative Motor | Six faces, signed RPM, persistence and connection to a shaft or gearbox. Check the hold gesture in a normal world. |
| Walking | No walk impulse on the single-block or 81-block iron hull. Explicit Staff and pilot input remain separate. |
| Placement | Steering wheel, propellers and drivetrain orientation have automated coverage. Inspect placed models in game. |
| Symmetric Sail | Preview and placement share the X, Y and Z direction rules. Check the touch gesture on hardware. |
| Models | The 1.3.3 CPU bake covers the four reported models and 24 bearing states plus six link orientations. Inspect the rendered textures in game. |
| Pilot | Seating gates controls, including the Android touch layout. Test the HUD and simultaneous touches on a device. |
| Smart Glue | Sneak-use Honey Glue to preview. Release both controls, then use the white starting block to confirm. Use a different block to cancel. The server rechecks the selection before writing. Test two live clients. |
| Swivel Bearing | The wrench assembles or lands the rotor. The cog drives the hinge, the back shaft powers onboard machinery, and redstone unlocks the hinge. Tests cover independent networks, removed power, release on base loss, rotated inventory, glue and reassembly. Check live rotation and the remaining locking modes. |

The four local suites recorded 45 physics, 2,622 kinetics, 74 Aeronautics and 174 Create passes, including the separate final Create run. Two tests were ignored. The 1.3.3 importer suite passed 10 tests. The isolated Windows #25 baseline exercised assembly, diagram navigation, dismissal and grid fallback. The physical LAN follow-up below supersedes the earlier multiplayer gap.

### Nubia Z2352N and Windows LAN on d4dc4b746b

APK Playtest #36 hosted a separate creative world on port 25674 with Create 6.0.10 and Aeronautics 1.3.3. Windows #27 joined headless in 7.56 s (49 chunks) and rejoined in 2.12 s (9 chunks). The listing went from one to two players and back each time. Chat worked in both directions. A gold block placed by the host was still visible on reconnect and disappeared when the host removed it.

A second run assembled a sticky X-axis chassis and a north-facing steering wheel. The guest held the only seat, disconnected, then rejoined while Android held the seat. The guest could take over after the host released it. Landing restored both original block states and left zero active vessels. These tests used chat commands. Simultaneous physical touches, Smart Glue, a driven swivel and external internet play remain separate checks.

The mobile HUD change addresses missing offline shortcut glyphs, overlapping top controls and the floating menu covering Pause. Use the optional private UI preview with Playtest enabled to compare builds without replacing existing saves.

## Original playtest checklist

Work on the Tachyon Create Aeronautics playtest fixes on branch `tachyon-aeronautics-kinetics`. Preserve local launcher changes, untracked files, archived caches, existing Aeronautics screens, and the current `create-kinetics` integration. Use GitHub Actions for APK and Windows builds because local storage is limited.

Implement in this order:

1. **Creative Motor and Create ValueBox**
   - Make Creative Motor in an ordinary Create world show the Create value box on the correct face.
   - Right-click/hold must open the RPM slider, not only work inside a vessel.
   - Keep desktop pointer behavior and Android sticky touch controls.
   - Persist the selected RPM through block entity save/load and vessel assembly, and feed it into the kinetics solver.
   - Regression-check Rotation Speed Controller and Analog Lever if they share the ValueBox path.

2. **Mass, collisions, and player movement**
   - A large or heavy vessel must not move merely because a player walks into it.
   - Remove or disable the ordinary-player `walk_pushes` impulse. Physics Staff deliberate grab/throw must remain available.
   - Verify mass, gravity, friction, colliders, wheels, landing, and player collision. Do not reduce mass as a workaround.
   - Add a behavior test proving that a stationary vessel receives no player walk impulse while pilot and Staff interactions still work.

3. **Block placement and orientation**
   - Steering Wheel must render after placement and follow the chosen direction.
   - Propeller, Smart Propeller, bearing, gearbox, and directional blocks must preserve facing/axis/ceiling/reversed state.
   - Placement hooks must be safe when the optional Simulated pack is absent. Do not directly request optional block keys during startup; use valid tags or importer-created tags.
   - When Creative Motor is placed beside a gearbox/shaft, choose a facing that connects to the nearest kinetic network unless the player explicitly overrides it with wrench or sneak placement.
   - Add placement tests for the main directions and motor/gearbox connection.

4. **Symmetric Sail placement preview**
   - Support horizontal and vertical axes like Create Aeronautics.
   - Add a hologram/preview with an arrow or clear axis indicator before placement.
   - Preview must follow PC mouse direction and Android tap direction, and must not alter the world before confirmation.
   - Use Create's `nearest_looking` placement rules as the reference and test X, Y, and Z axes.

5. **Missing models and textures**
   - Repair `simulated:merging_glue`, `simulated:paired_docking_connector`, `aeronautics:levitite_blend`, and `simulated:swivel_bearing_link_block`.
   - Preserve valid OBJ and partial models; do not replace them with empty cubes merely to pass declarations.
   - Add a regression check against the imported Aeronautics/Simulated 1.3.3 bundle for textures, parent, loader, blockstates, and baked geometry.

6. **PC and mobile vehicle controls**
   - Make the seat the primary entry point: click seat/steering wheel to sit, sneak to dismount, and enable vehicle input only while seated.
   - Improve PC controls toward Aeronautics: throttle forward/reverse, yaw/steer, pitch, roll, vertical movement, brake, and consistent mouse steering.
   - Add clear mobile buttons for pilot, throttle, steer, pitch/vertical, brake, and dismount. Do not depend on PC-only keybinds on Android.
   - Show an understandable control/status HUD. Test both compatibility fallback without a drivetrain and Create-driven RPM/stress control.

7. **Smarter glue tool**
   - Add a new glue item or glue mode that detects the connected vehicle/building component instead of requiring a manual cuboid.
   - Starting from one block, select connected solid blocks using deterministic rules for adjacency, chassis/sticky blocks, and existing Super Glue, subject to safe size and mass limits.
   - Preview selected blocks, rejected blocks, and the maximum boundary with distinct visual colors.
   - Require a clear confirm/cancel action. Adjacent but disconnected buildings must not merge.
   - Exclude water/lava, unmovable blocks, active vessels, and out-of-bounds areas. Save atomically and roll back on failure.
   - Preserve Honey Glue and Create Super Glue behavior; support assembly, disassembly, save/load, and multiplayer.
   - Add tests for connected components, adjacent separate buildings, size/mass limits, unmovable blocks, preview reversal, rollback, and two players.

8. **Next stage: Swivel Bearing**
   - After the playtest regressions pass, continue `simulated:swivel_bearing` and `simulated:swivel_bearing_link_block`.
   - Implement assembled/powered/facing state, link block, Create kinetics connection, contraption rotation, wrench interaction, and moving model rendering.
   - Preserve NBT, glue, inventory, orientation, landing, and reassembly.

## Required verification

- Use `RUSTFLAGS=-C debuginfo=0`, `CARGO_INCREMENTAL=0`, and `TEMP`/`TMP` under `E:\Experiment\_work`; run targeted `cargo test --offline --locked -j 1`.
- Run `git diff --check` and `python tools/check_public_tree.py`.
- For client/render/importer changes, run the 1.3.3 model regression and CPU-only geometry checks before packaging.
- Test an ordinary Create world, small and large vessels, seat, steering wheel, propeller directions, gearbox plus Creative Motor, all three sail axes, the four missing model cases, smart glue, landing, save/load, and two-client LAN.
- After source stabilizes, commit, push, run check/Android/Windows Actions, and verify checksums, startup, and artifacts. Do not claim visual fidelity, physical Android, or LAN success from unit tests alone.
