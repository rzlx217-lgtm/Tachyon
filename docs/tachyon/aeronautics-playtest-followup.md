# Aeronautics Playtest Follow-up Plan

## M101 - warna aliran

Ulangi M97 dengan air, antifreeze, profreeze dan minyak jarak. Bandingkan warna kilatan di darat, di kapal dan dari klien LAN kedua, baik dengan model segmen dari JAR maupun garis cadangan. Perhatikan apakah tint model terbaca pada bahan selang. Warna belum pernah dilihat di dalam game.

## M100 - mulut knalpot

Nyalakan satu mesin dari tiap keluarga tanpa muffler dan perhatikan semburan saat starter selesai. Bandingkan titik keluarnya dengan pipa pada model, terutama Radial 14 silinder ke atas, Large Radial dan mesin banked tiga blok. Ulangi di kapal miring dan dari klien LAN kedua. Posisi belum pernah dilihat di dalam game.

## M99 - selang dengan ujung di luar jarak muat

Sambungkan dua port yang berjauhan melintasi batas chunk di Survival. Pergi sampai satu ujung keluar dari jarak simulasi, hancurkan ujung yang dekat, lalu simpan dan masuk ulang. Dekati ujung yang jauh. Harus jatuh tepat satu selang di sana dan port itu bisa disambungkan lagi. Ulangi di Creative tanpa drop. Belum pernah dijalankan dalam sesi bermain, termasuk kapan tepatnya item muncul setelah chunk dimuat.

## M98 - pratinjau jalur selang

Klik radiator dengan fuel hose lalu bidik pengait. Bandingkan posisi garis kuning dengan selang setelah klik kedua. Coba di kapal miring dan di darat. Bidik radiator kedua, kapal lain atau port yang sudah terhubung. Garis harus hilang. Ganti item di tangan utama atau merunduk untuk menyembunyikan panduan.

## M97 - indikator aliran selang

Amati dari klien kedua selama pengujian M96. Kilatan pertama bergerak dari radiator ke pengait, lalu dari pengait ke mesin. Pastikan kilatan tetap mengikuti lengkungan saat kapal miring dan padam setelah tiga tick tanpa transfer. Putus dan sambungkan kembali selang ke mesin penuh. Sambungan baru harus tetap gelap sampai ada cairan yang berpindah.

## M96 - pasokan melalui selang

Dengan mesin mati dan manifold kosong, isi radiator dengan 500 mB air lalu matikan pompa. Sambungkan langsung ke manifold. Setelah satu tick, ukur 419 mB di radiator dan 81 mB di mesin. Setelah tujuh tick, mesin harus berisi 500 mB. Coba lagi dengan 493 mB di mesin. Radiator hanya boleh kehilangan 7 mB. Ulangi dengan antifreeze di radiator dan air di mesin untuk memastikan keduanya tidak bercampur.

Di kapal, pasang satu pengait di antara radiator dan manifold. Simpan dan muat ulang saat masih ada cairan di pengait. Setelah mendarat, periksa jumlah total di ketiga tangki dengan mesin tetap mati.

## M95 - tampilan selang

Buat jalur radiator melalui pengait di seberang batas chunk. Periksa dari klien kedua setelah masuk LAN. Pindah sampai satu ujung keluar dari jarak muat lalu kembali. Kedua ruas harus kembali tanpa duplikat. Rakit kapal dan miringkan badan, lalu lepas selang tanpa mengubah bentuk kapal. Periksa bahwa titik sambungan mengikuti blok dan ruas yang dilepas langsung hilang. Coba juga sambungan vertikal dan periksa baling-baling tetap berputar.

## M94 - pembongkaran

Hancurkan pengait di antara dua ruas saat keduanya dimuat. Harapkan dua selang di Survival dan nol di Creative. Ulangi dengan melepas manifold menggunakan ratchet. Periksa bahwa radiator dapat disambungkan kembali. Pada sambungan lintas chunk, uji bahwa ratchet tidak menghapus catatan ketika ujung lain belum dimuat.

## M93 - selang radiator

Pasang manifold lalu pilih mesin dan pengait dengan fuel hose. Pilih pengait lagi, lalu radiator yang terpisah dari mesin. Pastikan dua item terpakai di Survival. Muat ulang kapal dan tunggu pemeriksaan pendinginan berikutnya. Lepas satu sambungan dengan ratchet sambil merunduk. Pastikan hanya satu item kembali dan radiator terputus dari mesin. Ulangi di Creative tanpa biaya atau pengembalian.

## M92 - knalpot dan muffler

Nyalakan dua mesin yang identik, satu dengan muffler. Bandingkan semburan api ketika starter selesai lalu turunkan sinyal dari 15 ke 5 setelah knalpot panas. Mesin dengan muffler harus tetap memberikan RPM yang sama tanpa semburan. Ulangi pada kapal yang miring dan amati posisi partikel dari klien LAN kedua.

## M91 - panas dan pelumasan

1. Isi bahan bakar pada mesin baru lalu nyalakan redstone. Bahan bakar harus tetap utuh sampai mesin mendapat oli. Coba juga mesin lama tanpa tag oli.
2. Pasang manifold, isi air dan sambungkan dua radiator. Bawa satu radiator saat merakit kapal. Setelah 40 tick, hanya radiator yang ikut terbang yang boleh dihitung.
3. Bandingkan mesin panas dengan mesin dingin pada sinyal yang sama. Periksa kapasitas beban, RPM, tekanan oli dan sisa cairan. Matikan mesin, muat ulang lalu daratkan kapal. Panas harus turun secara bertahap.
4. Di lingkungan dingin, bandingkan air dan antifreeze. Setelah air membeku, pertahankan sinyal selama 600 tick untuk mencairkannya. Periksa juga pelepasan manifold saat beku.

## M90 - pengisian tiga tangki

Isi bahan bakar dan oli pada mesin kosong. Pasang manifold, isi air hingga 500 mB lalu coba tambahkan antifreeze. Campuran harus ditolak. Lepas manifold lalu pasang lagi dan periksa bahwa air tetap ada. Setelah perakitan kapal, port di posisi lama harus menolak transfer. Muat ulang dan daratkan kapal, lalu periksa isi ketiga tangki dengan mesin mati.

## M88 - Aviate refit drops

Pasang starter, muffler, cooling manifold dan filter oli pada engine Aviate, lalu hancurkan engine dalam Survival. Pastikan drop engine normal tetap muncul bersama tepat satu item untuk setiap aksesori yang terpasang. Ulangi setelah save/reload dan setelah engine pernah dipindahkan ke kapal lalu didaratkan. Hapus satu aksesori sebelum break untuk memastikan hanya state NBT aktif yang dikembalikan. Data engine lama tanpa filter tag tidak boleh menghasilkan filter gratis. Ulangi pada radial 9 silinder yang diubah dari 3 silinder dengan urutan Aviate, Diesel, Aviate. Harapkan empat piston Aviate dan dua Diesel atau enam Aviate tanpa Diesel. Tes otomatis memeriksa daftar loot. Pengambilan item di dunia dan LAN masih perlu diuji.

## M89 - Aviate cooling contract

Bandingkan pendinginan udara tanpa manifold, manifold kosong, dan manifold dengan 500 mB cairan. Pada suhu di atas 120 °C periksa penurunan kapasitas hingga batas 25%. Uji selang dan muffler secara terpisah setelah jalur masing-masing tersedia.

## M87 — Aviate additional pistons

On a radial, rotary or large radial engine, fit the next model with one or more Aviate engine pistons. Confirm that only the matching row and block configuration changes, the exact piston count is consumed and a duplicate or incomplete stack leaves the engine unchanged. Assemble, reconnect and land between checks. Remove pistons with the ratchet before removing the starter, manifold or muffler, and compare the returned count with the cylinder change. Repeat with a Diesel Generators piston when that registry is present and with only the Aviate piston when it is absent. Creative must keep its held stack and return no items. Refit with both piston families and confirm each step refunds its own family in reverse order after reload and landing, while old saves without that marker use Diesel and fall back to Aviate when unavailable. Force a failed save on ground and aboard and confirm that both NBT and inventory roll back. The current server fixtures do not cover sound, cooling simulation or a live LAN session.

## M86: Aviate ratchet order

Fit a manifold, starter and muffler to the engine with a player-fitted filter. Check one item is spent per part, a duplicate costs nothing and each ratchet use returns one part in order: starter, muffler, manifold, filter. Reconnect between uses and compare both inventories after landing. On a base radial engine, remove the starter and check that a fresh hand start is required if it has not caught. Additional piston removal, cooling and audio are outside this check.

## M85: Aviate oil filters

On an inline engine, remove the factory filter in Creative and confirm the shaft stops without draining fuel. Fit a filter in Survival, try a duplicate, assemble, then detach it with a ratchet. Confirm exactly one filter is returned, including after a LAN reconnect and landing. Refit and check the starter ramps from rest. Repeat the missing-filter check on a started radial engine: power should continue. A legacy engine without a filter tag should remain powered and yield no free filter in Survival.

## M84: Aviate piston engine recovery

Use a four-cylinder inline engine with octanated lava and an analog lever. Run a propeller mount with three large wooden blades at 45 degrees. At signal 15, check for a stopped shaft, no powered thrust and no further fuel loss once overloaded. Lower the signal to 4 without removing a blade or switching off. Check for 64 RPM and resumed fuel use. Repeat on the ground and aboard, then save while stalled, reconnect a LAN guest, reduce throttle and land. Compare shaft direction, fuel and rotor motion on both clients. The server fixture covers cargo and reload, not client presentation.

## M20–M59 serial validation

The 29 December runs passed 475 Aeronautics library tests, including 13 Portable Engine and 38 Docking Connector server tests. The physics suite passed 168 tests including the parked-vessel benchmark. Keep unit-test results separate from host integration and in-game observations.

| Area | Check after the matching build | Current boundary |
| --- | --- | --- |
| Augers | Feed a stack into a powered shaft and cog run, reverse rotation, reload, land and repeat. On the ground, test all three shaft axes, six faces, both RPM signs, a 16-item intake, partial destinations and a chest beyond the final auger. Compare RPM and stress with ordinary Create shafts/cogs. | Unit tests pass for onboard and ground routing, rollback, signed flow, terminal retention and the Shaft radial port. Direct hopper integration and host capability fallback remain unverified. Ground Cog has no external item port. |
| Analog Transmission | Check signal levels 0, 1, 7, 14 and 15 on a cog mesh in both directions. Drive the gear at 16 then 32 RPM with signal 14, reduce speed again, save and land the vessel. Inspect `Signal`, `Oversaturated`, straight-shaft RPM and the other gear on the same line. | Ground and vessel tests cover the common solver, 256 RPM cutoff, recovery, and stronger side motors in both position orders. Compare real stress readings, animation and timing in game. |
| Last cake bite | Run `/scoreboard objectives add fed minecraft.custom:tachyon_aeronautics.portable_engines_fed` on matching clients and server. Put one player just inside the inflated engine box and one outside. Repeat after moving the vessel, then reconnect. | Only the seventh bite should increment the nearby player's count once. Test spectators and another dimension. The native ID differs from Java. Verify persistence separately from the vanilla-only General Statistics list. |
| Engine fuel maps | Give an ordinary smelting fuel a positive `create:superheated_blaze_burner_fuels` entry. Remove the entry and run `/reload` mid-burn. Repeat aboard. | The current item should finish at 64 RPM, the next at 32. Check that the remaining container appears only after the final item. Check 100 ticks for each envelope in the item tag. An entry on the superheat map alone must not make an item smelt. |
| Portable Engines | Test each dye, accepted fuels, lava bucket remainder, exhaustion, direction, saved superheated flag, slot hopper access, ground reload and vessel landing. | Compare the fuel gauge on land and aboard. Include queued fuel and check strength 0 at zero ticks, 1 at a single tick and 15 at 2,800 ticks. Place cake behind the engine on land and on a banked vessel. Verify a bite every 60 ticks, 100 ticks of fuel per bite and removal after seven bites. Cycle Creative Blaze Cake through 32, 64 and 0 RPM. Listen for one activation cue and check two rear flames when starting on land or on a banked vessel. Compare puff cadence at 32 and 64 RPM in both directions, listen at four and eight blocks, and check ambient sound while stopping or stalling. Join from a second client while the shaft is stalled and the engine is still burning. Check that cadence follows generated RPM and the shaft display stays at zero. Watch both exhaust outlets independently on a stationary and a banked engine, including between puffs. Watch the hatch light immediately and the exhaust warm gradually, switch to superheat, then stop and check that only the exhaust fades. Look for flickering, incorrect facing, missing textures and differences across dyes. Check hatch animation and statistics in game. |
| Levitite moulds | In `[blocks]` of `tachyon_aeronautics-server.toml`, toggle `break_blocks_on_levitite_crystallize` during growth. Repeat with a world override in `serverconfig/` and with two sources sharing a mould. | M39 checks the server rule, formation sound parameters and all four mould materials. In game, compare drops, particles, file changes, malformed input and switching worlds. |
| Levitite Blend catalysts | Aim through flowing Blend, a water source, terrain and a vessel. Ignite an exposed source with a fire charge, a nearly broken flint and steel, normal and soul torches and campfires. Repeat with soul sand or netherrack beside the source. Reload during growth. | M38 covers costs, failed saves and both crystal types in a test host. Compare custom reach, overridden tags and repeated clicks against Java. The port uses fixed reach and does not charge twice during active growth. Verify in Survival, Creative and LAN with a second player. |
| Merging Glue | Use a slime ball on faces of two ships at 4 blocks and just beyond. Repeat on opposing vertical faces with a rotated chest, on the same ship, behind terrain and with a second player. Sneak to cancel, then join again, save during alignment, reopen and land. | M35 tests the delayed join and cargo rollback. M36 tests approach under a Rapier fixed joint. M37 tests both face models in decoded snapshots after rejoining and clearing after landing. Compare motion near terrain and at fractional ticks, both visual endpoints, retained passengers, ropes and springs, item-used statistics and late join in game. Test equal mass and conflicting pilots. |
| Docking clamps | Lock and release a banked vessel against land and a second ship. Join while locked. Reverse power mid-stroke, turn the hull and compare all four feet in six orientations. | M40 tests hinge positions, side piston alignment, interpolation, reversal, login and release messages. Verify the three local partials, lighting, clipping and timing on two clients. M41 also draws idle ground arms near the camera. Check removal, chunk reloads and the transition beyond the ten-block scan area. M44 tests the tick positions sent to both grids and smooth interpolation of the side linkages. Join halfway through travel and compare with a delayed connection. M45 animates the main stem and plate. M46 tests moving vessel collision and late join. Stand on the rising plate and run a slack rope across it, then reverse mid-stroke and check both clients. M47 tests a ground piston pushing a parked hull on a wide floor. Compare against a one-block-wide ledge where the test hull drifted sideways and fell. M48 checks client and server aim on a banked vessel. Try the diagram and staff on the tip at the reach limit and verify the selected cargo index. M49 tests engine placement during retraction. Try placing a sail, auger, spring or glue on the side of the protruding plate and in its path from the adjacent block. M50 checks contact at half stroke and rejects penetration from the neighbouring ship. Repeat with two different bank angles in motion. M57 sends partial foot positions on login. Join during both opening and closing and compare the first frame against the existing client. |
| Main dock pistons | Refresh the pack to v29. Compare all six faces on land and on a tilted hull. Cross a chunk boundary, switch power mid-stroke and remove one partial with a test pack. | Check one lit or unlit base, one half-speed stem and one full-speed plate. Check the static fallback when a part is absent, the item preview and the absence of a second plate on the head. The serial client check and two standalone importer tests passed. Visual and LAN checks remain open. |
| Dock imports | Load a Java dock mid-stroke, reverse power, lift, save, reload and land. Reopen the chunk after full retraction. | M52 uses synthetic NBT on both grids. Check the ten-step rounding, effective power under obstruction, a stale chunk and the absence of duplicate cues. M58 tests imported `Feet` and saves between lift and the first release tick. Check that both ends open together and no animation remains at the old address. Verify Java partner addresses separately. |
| Dock cargo imports | Load a named stack and 735 mB of water as Java receipts, then lock, unload and reload. Repeat with an outgoing stack and lava. | M53 checks synthetic saves, rollback, landing and mixed storage. Confirm extraction from the local side only, no refill after draining and no data loss with component-bearing fluids. Check actual hopper and pipe access. |
| Dock item ports | Use hoppers and funnels with two differently named stacks of the same item. Lock, remove a head, lift the sender with a pending transfer and land the receiver. | M55 tests local extraction while solo and peer insertion while locked. Check both directions on each face, the delayed delivery to ships, recovery after release and the onboard menu with another player. |
| Dock fluid pipes | Pump water and lava in opposite directions. Stop power, land the receiving ship before delivery and connect a different peer. | M54 tests a single 1,000 mB port, direct ground insertion, nested rollback and recovery of a vessel reservation. M56 checks tagged fluids across a failed save and landing. Try two batches of the same fluid with different component patches. Check Create pipes on all faces, local draining after release, partial capacity and transfer latency in game. |
| Ground dock travel | Power two facing connectors three blocks apart. Reverse after six ticks, save two ticks later and restore power after reload. Repeat with a blocked front cell. | M42 tests full extension after ten powered ticks from rest, contact and a comparator reading of 15 on tick eleven, immediate release and one sound per direction change. Verify the sequence on LAN. Compare partial collision shapes during travel. M51 checks that a failed lift at tick six preserves the stroke and a failed lift after contact preserves comparator output. Repeat on a real host and listen for duplicate cues. |
| Vessel dock travel | Lift after four powered ticks, save and reload after three more, and join again on the tenth tick. Repeat with a blocked cell, two free vessels and a rotated landing. | M43 tests delayed magnets and heads, power reversal, travel through assembly and landing, and reload before the tip appears. Check the decision to preserve travel across transfers against Java. Check for sound replay, early transfers and invisible collisions on LAN. |
| Ground docking head | Pick the extended head with and without Ctrl. Break it in Survival and Creative. Rotate or remove the parent and place an unrelated block next to the head. | Pick should give the base connector. Only a creative break should also remove its parent. Check loot, redstone updates and the untouched opposite connector in game. |
| Docking head collision | Aim the connector down at a flat floor. Extend the head, stand against it on a second client, reload and retract. Repeat sideways on a banked hull. | A downward head should support the hull one block above its retracted height. Switching off shore power alone releases the joint but leaves a separately powered vessel head solid. Verify player contact and removal on both clients. |
| Docking Connector | Lock a ground-to-vessel pair and vessel-to-vessel pair. Transfer compatible and incompatible stacks and fluids in both directions. Force a refused world edit and a vessel save failure, then unlock and relock. | Send 10,000 FE both ways on land. Check local extraction after release. Ground-to-ship FE needs spare space at the sender until the next cargo exchange. Disconnect before delivery and recover it at the sender. Lift the sender before delivery and relock to the original ship. Only reserved energy should cross, once, including after a failed save. Initiating a new FE transfer aboard, head animation, live LAN and audio checks remain open. |
| Backtank | Fire with Copper and Netherite Backtanks at full, partial and final-positive air. Repeat without a tank and in Creative. | Launcher air consumption is implemented. Automatic Backtank charging is not. |
| Create Submarines ballast | Fill an 8,000 mB tank with water through the native capability, assemble it, rotate it, land and reload. Compare empty, half-full and full tanks upright and rolled. | An empty tank adds zero ballast force. Half-full and full tanks add force equivalent to the weight of 37.5 and 75 mass units along world down, applied at the tank center. Torque is calculated in the vessel frame. Unit tests cover water-only ports on six faces and imported tank persistence. Test pump and vent automation, ambient-water checks and host capability dispatch in game. |
| Gimbal and glue | Open the Gimbal ValueBox with a wrench aboard and on the ground without sneaking. Edit both signed limits, assemble the vessel, land and reload. Test a blocked ray, no build permission and a dimension change with the panel open. Inspect the diagram aboard and place or remove `merging_glue` around groups. | The ground payload uses dimension, position and face. The vessel payload uses vessel ID and block index. Inspect a glued build on land without assembling it and compare all three views with the vessel diagram. Check Merging Glue separately on two active vessels. |

## Milestone 18–19 verification

On 28 December, the serial library runs passed 408 tests in `mod-aeronautics` and 165 in `aeronautics-physics` with one physics benchmark ignored. The Create runs passed 2,653 tests in `create-kinetics` and 208 in `mod-create`, with one ignored in `mod-create`. The no-default-features `horizon-client` library check passed with warnings. None of these runs exercised a live game, Android or LAN.

The server tests cover Gimbal controls on the ground and aboard vessels, per-face outputs, landing rotation and the Navigation Table's strong top output. Optical tests check first hits on solids and fluid shapes, shallow and stacked fluids, view obstruction, pointer inversion, per-dimension visibility and target faces. Beams stop at the nearest vessel hull, including a rotated receiver on another vessel. A carried pointer can light a ground sensor until that dimension stops reporting it. Confirm those cases against the reference bundle and in a live world.

| Area | Check on the matching build | Evidence to record |
| --- | --- | --- |
| Gimbal | Open the onboard ValueBox with a wrench from each local face. Set both signed limits, pitch/roll the vessel, land and reassemble it. | Six independent outputs, both threshold settings, cargo persistence and the exact face powered after landing. See the M20 checklist for ground configuration. |
| Navigation Table | Test compass, recovery compass, marked map and magnet on ground and in a rotating vessel. Put a conductor above and wire at each side. | Needle angle, per-face strength, strong top output on horizontal placement, inventory preservation and recovery-compass owner data. |
| Optical and laser sensors | Use block and fluid filters with ordinary solids, waterlogged blocks, a shallow flow cell and stacked fluid cells. Repeat on ground and aboard a vessel, add an occluding solid before a fluid cell, then check dye opacity, inverter, range and rotation. | First solid or fluid obstruction, water-versus-lava filter matching, entry face, beam colour and power, side outputs, receiver pulse timing and saved hit position. Fluid checks must only inspect loaded blocks. |
| Redstone Magnet | On two powered vessels, align the magnet faces, then test equal and opposite poles at 3, 7.5 and 8 blocks. Change one input from 15 to 7 and rotate one vessel. | Pull/repel direction, signal-scaled motion, field torque, exact 8-block cutoff, vessel collision and repeatability after save/load. Repeat with a ground magnet and a moving vessel. Check `SignalStrength` and `IsPowered` through assembly, reload and landing. Remove or unload the ground anchor and verify that it stops exerting force. |
| Handles | Use each of the 18 handle variants on an assembled vessel. Hold Use while moving the view, release it, click to toggle, then change dimension or disconnect. | Pull follows the view target, onboard redstone is 15 only while held, and stale grabs clear after release, dimension change or disconnect. |
| Auger kinetics | Connect auger shafts and cogs to a motor and ordinary Create shafts/cogs, on ground and aboard a vessel. Check a Shaft hopper on each radial face and a hopper beside the terminal auger. | Compare RPM, direction, stress and port behavior across the same layouts. Unit coverage now includes ground transport and onboard cargo. Direct hopper behavior and Create stress parity still need live integration checks. |

## Playtest on 26 December 2026

### Automated checks on 26 December 2026

The first playtest patch (`7d9dd8652f`) passed 3,230 library tests across four crates (135 physics, 2,641 kinetics, 256 Aeronautics and 198 Create). The benchmark and block entity dump stayed ignored. The `swivel_world` integration test and 19 importer and shape tests passed, including geometry, the assembler sheet and all effects from the local 1.3.3 bundle with vanilla 26.3 resources. The desktop and ARM64 Android checks passed with warnings. The registry audit matched 328 entries. The public tree check passed. The assembler regression now checks reach and obstructions against a point inside the visible mount on all twelve orientations.

At `7d9dd8652f` the local bundle test imported 141 block declarations. Of those, 96 declare explicit shape tables with 618 selectors. Aeronautics accounts for 8 blocks and 40 selectors, Simulated for 88 and 578. These counts include repeated colours and existing shape tables. A block can legitimately use the default cube, as Wheel Mount does. The counts measure importer coverage only.

Milestone 2 (`da0b7e4fb5`) passed 3,232 library tests across the same four crates (135 physics, 2,641 kinetics, 258 Aeronautics and 198 Create). Two remained ignored. The separate local fixture passed all 20 importer, geometry and shape tests. Desktop and ARM64 Android checks passed with warnings. The public tree and whitespace checks passed. Each revision has its own totals.

The new tests cover dye spread on all three axes, build permission, rollback after a failed vessel save, reload and landing. Importer v19 repairs the white drop tables for all 16 colours. This checks the generated loot data. Actual mining and Pick Block still need the manual checks below. The inductor test now checks the colour progression from 0 through 15 and saturation above 15.

Milestone 3 (`b5a0b7b209` and `2dd90525a0`) passed 3,240 library tests with two ignored. The desktop check passed. No Android result was recorded for that revision. Tests cover accumulator charging, discharge, inversion, saving mid-cycle and landing. Gyroscope tests cover the tilt limit, speed, redstone lock and packets that mix ordinary and gyroscopic rotors.

Milestone 4 (`37aa413cda`) passed 3,247 library tests with two ignored. These four crates cover the bucket transfer rules, engine dyeing and hot-air leaks. The separate local importer fixture passed 22/22. It checks the fluid declaration upgrade, equipment and jukebox metadata, the presence of all 124 recipes, JSON equality for the 26 Create recipes and the serializer ID for the Simulated recipe. The four-crate count excludes `horizon-client` and `horizon-world` tests. Exporting data does not run a machine, play a record or exercise a world save.

Milestone 5 (`68f336cbc6`, `45aaa6a33f`) passed 23/23 local importer and geometry tests and 143 physics tests, with one physics test ignored. Importer v22 checks the local Cloud Skipper stream and rejects missing or invalid Ogg data. Wheel tests cover all ten radii, suspension extension, paired steering inputs, per-wheel braking and fractional time steps. The five server tests for mounting and transferring wheels use a simulated world. [Tachyon check 51899969320](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51899969320) passed on `7c69daab59`. The four library suites passed 3,255 tests (143 physics, 2,642 kinetics, 272 Aeronautics and 198 Create), with two ignored. The CI total includes the same physics cases counted locally. The separate `swivel_world` test, four selected world tests, three selected client library tests, desktop and ARM64 Android checks and the ARM64 native library build all passed.

Milestone 6 (`89a7703c75`) adds six crystal tests, two blade contact tests, two clearance tests and a server placement test. The next patch (`2c73035c81`) adds directional Gearshift tests for axle selection, terminal inputs, transmission and landing. These are test inventories. The M5 workflow ran on an earlier revision.

Milestone 7 (`fae944f0d1`, `224c9af87f`) adds tests for crystal particles, item motion in fluids, converter overrides and the saved Borehead drive. As of `d6cad6a13f`, disabling `native` skips ARM64 packaging while retaining the Android check.

Milestone 8 fixed Gearshift compilation in `21ffca42ec`. The four local library suites passed 149 physics, 2,644 kinetics, 306 Aeronautics and 198 Create tests, with two ignored. On `61a0e47e1e` the two mod suites passed 310 and 201 tests respectively, with one ignored. The local importer and geometry fixture passed 25/25, including all 16 sail colours and the assembler sheet.

[Tachyon check 51940617164](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51940617164) passed on `61a0e47e1e`, including the ARM64 native build. Later revisions have separate results.

Milestone 9 passed 311 Aeronautics and 202 Create library tests locally, with one ignored. A simulated server exercises a failed lift, immediate reassembly without a marker tick, and sneaking to cancel. The tilted camera and passenger ray tests use known seat offsets. The laptop and two-client checks remain separate.

Milestone 10 passed 316 Aeronautics tests and 27/27 local importer and geometry tests. The new cases cover auger end caps and unencased middle sections, offline upgrade from importer v24, plunger contacts, docking, typewriter key transitions and the shared burner loop. All nine event names resolve in the local 1.3.3 bundle. These checks do not measure playback volume or latency.

Milestone 11 passed 3,317 local library tests (149 physics, 2,644 kinetics, 322 Aeronautics and 202 Create), with two ignored. The local importer and geometry fixture passed 28/28. The importer checks both the assembler and receiver sheets. The geometry tests cover the raised knob and the latched shaft separately from collision. Verify touch cancellation on a device when available.

Milestone 13 passed 3,327 local library tests (149 physics, 2,644 kinetics, 331 Aeronautics and 203 Create), with two ignored. The 29 local importer and shape tests include the amethyst fallback, a custom tag override and three recipe references. The audio tests cover one shared burner loop, unloaded chunks and the discovery budget. Listening and actual crafting remain separate checks.

Milestone 14 passed 333 Aeronautics tests and 30 importer and geometry tests. The fixture checks the vertices of both sensor models in all 48 states against their selection boxes. In game, place each sensor while looking up, down and sideways. Repeat while sneaking. Check the projecting optical lens and the shallow recess beside the laser eye. Beam sensing and signal strength need separate implementation and tests.

### Android 13 device check

On 26 December 2026, an Android 13 Z2352N running the ARM64 build from `7c69daab59` imported the Aeronautics 1.3.3 bundle and Create from the local SHA-512 cache. In a separate Creative world, the player obtained a Levitite Blend Bucket with `/give`, used it and saw the fluid flow. The player also dyed a white Symmetric Sail red. The placement preview arrow obscured the block on the phone. Repeat the placement test at several distances with the Cogwheel, Large Cogwheel, Create Sail and Symmetric Sail. Check that the small arrow sits beside the central crosshair and leaves the block visible. This is the requested fix and still needs verification. Audio was off. This session did not cover refilling, machine recipes, crystallisation, the jukebox or LAN. It predates the Milestone 6 and 7 changes.

### Windows laptop

[Tachyon Windows 51945603273](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51945603273) passed on `2cba96dfa0`. The laptop ran its SHA-256-verified artifact offscreen in a separate Creative save with local Create 6.0.10 and Aeronautics 1.3.3. Input came through the game control socket. The client rendered at 1344 × 756 with a 448 × 252 GUI. Audio was disabled.

| Interaction | Observed result on `2cba96dfa0` |
| --- | --- |
| Placement | One direction arrow, still obscuring the centre of the reticle, for Cogwheel, Large Cogwheel, Sail, Sail Frame and Symmetric Sail. The row click kept `axis=z` for a white Symmetric Sail next to red. Both north-facing propeller bearing types accepted a white sail on the front with `axis=z`. |
| Creative Motor | The framed control opened with 16 RPM. Dragging beyond the track reached 256 and reversing reached 1. Confirming 123 and reopening showed 123. Both endpoint labels were visible. |
| Red Seat | Use moved the player to the centre of the seat. Shift dismounted. No second player took part. |
| Honey Glue | Two adjoining 2 × 1 × 1 selections reported one zone after the second selection. |
| Physics Assembler | A centre ray through the visible shaft missed at pitch 19.46°. A lower hit at 23.43° showed the moving HUD. A 42-count pull cancelled, 84 assembled one block and −84 restored it. Yaw and pitch stayed fixed. Repeat the shaft hit after the v26 shape upgrade. |

Milestone 12 passed 329 Aeronautics library tests, including vessel editor invalidation and a seated viewer on a second hull. [Tachyon check 51952033204](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51952033204) passed on the preceding `1e70b49761` for desktop and Android ARM64 with native packaging disabled.

### Windows M12 artifact and laptop retest

[Tachyon Windows 51959422811](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51959422811) passed on `fcb740ed2070fa3df1bcf446e54acea7706fda91`. The downloaded ZIP matched the SHA-256 reported by Actions (`83ce64559f3f042f7340d47e097c920ae96879d0994a36e8870b2e0025c7f242`). The executable was extracted from that ZIP.

On the laptop, the isolated Creative session reached ground auger placement and the receiver screen. Reopening the receiver showed both Min and Max at 256. Windows ran out of paging space before the assembler check finished. This session has no result for the assembler, touch or audio. It predates the reticle and sensor fixes and the Milestone 15 changes.

### Milestone 15 verification

The Aeronautics suite passed 342 tests locally. The added cases cover receiver frequency items and plate state, vessel auger edits and rollback, and ground burner behavior. The focused Create screen suite passed 13 ValueBox tests. See the [implementation summary](aeronautics-port.md#milestone-15--receiver-kapal-auger-dan-burner-darat).

| Area | Next check on the matching Windows build |
| --- | --- |
| Receiver | Put a dyed item and a block into the two slots. Check the items and moving plates on a tilted hull from the host and a late-joining client. Apply a distance change, reopen, land and repeat on the ground. |
| Auger | Extend and shorten a row on a tilted hull. Check both end caps, inventory after a rejected edit and state after landing. Item transport needs separate implementation and tests. |
| Ground burner | Apply no signal and two distinct strengths. Change the variant and inspect the flame and saved block state. Check build permissions. Listen with a ground burner and a nearby vessel burner. |
| ValueBox | Open a legacy value outside the current range, then Shift-drag to the upper endpoint. Check that the marker stays inside the track at the smallest and largest GUI scales. Repeat with touch when a device is available. |

### Milestone 17 verification

Create passed 204 library tests with one ignored. Aeronautics passed 344 library tests. The desktop `horizon-client` check and Android ARM64 checks for `aeronautics-physics` and `mod-aeronautics` passed. The complete `tachyon-android` native-client build could not run locally because the Android NDK C header `assert.h` is unavailable. No touch-device result is recorded yet.

| Area | Check on the matching build | Evidence to record |
| --- | --- | --- |
| Create ValueBox | At 96 × 64 and 128 × 72 GUI pixels, open motor, filter and option boards. Drag through both ends, outside the track, use Shift, scroll, confirm and cancel. Repeat with touch and cancel the OS gesture. | Whole panel, title and tip when shown, cursor, track, all six buttons, final selected value and absence of a jump on cancellation. |
| Vessel ValueBox | On a tilted vessel, edit RPM and torsion at a small GUI size. Cancel by closing the screen and cancelling a touch. | The scale, value and buttons stay inside the view. No late change reaches the server after cancel. |
| Inductor panel | Aim at the block body and then the inset coil on land and on a rolled vessel. | The frame stays visible and dim on valid sides. Only the coil highlights and opens Create's ValueBox. |

### Milestone 16 verification

The four library suites passed 3,342 tests (149 physics, 2,646 kinetics, 344 Aeronautics and 203 Create), with two ignored. The separate `swivel_world` test passed. Desktop and host `tachyon-android` checks passed with warnings. The simulated server retained heat after a failed write and retry, reloaded it before assembly without a fresh signal, and cleared it on shutdown or replacement. Variant tests covered both hands and both game modes, a denied change and a refused block write. The following checks still need a live world.

| Area | Check | Evidence to record |
| --- | --- | --- |
| Ground burner persistence | Set a nonzero analog redstone level, save and reload before another redstone update, then inspect the retained heat and assemble the burner. Repeat with signal zero. | Unit test and save/load behavior. Keep audible playback and live-world behavior as separate observations. |
| Variant item interaction | Use one item from each accepted fuel tag on a burner with a different variant, then repeat on a matching variant and a non-burner block. Check denied build permission. | Target state, interaction result, inventory count, and whether the placement sound ran. |
| Survival and Creative | Use a coal block on a soulful burner and soul sand on a fire burner. Repeat with both hands and stacks larger than one. | Both stacks keep their counts in both modes. The local 1.3.3 `HotAirBurnerBlock.useItemOn` uses the item to select a variant. |
| In-game comparison | On a build containing M16, change both variants, reload before the next redstone update, then listen with a nearby vessel burner. | Record build, platform, variant, signal, resulting flame, persisted state and audio separately from automated tests. |

### Manual checks

Run these checks on a clean world and a copy of an existing save. Use matching builds on the host and a second client. Record platform, input mode, GUI scale, language, pack version and whether a second player joined late. Capture the screen and sound for each failure. These are manual checks. Passing a Rust test does not confirm a phone gesture, an audible effect or a live LAN session.

| Area | Steps | What to check |
| --- | --- | --- |
| ValueBox | Aim at every face of a Swivel Bearing and a Torsion Spring, then rotate the block. Inspect an occupied filter slot at a grazing angle. | The four sides around the shaft expose the control. Axial faces remain clear. The raised frame and slot highlight follow the face you can click. |
| Sliders | Open Create Value Settings and a vessel setting. At minimum and maximum GUI scale, drag from both ends, leave the track, reverse, release, then scroll one step. Repeat by touch. | End caps, ticks, value and cursor remain visible. A press starts at the contact point. The release position counts, the cursor stops on release and the value snaps to valid steps. Reopen after confirming, then try cancelling. |
| Seat transfer | Seat a player on land. Lift the build with another player. Tilt it, board another free seat, and attempt to use the occupied seat. Block the landing site and retry after clearing it. | The original rider remains a passenger through lift and failed landing. Check the local camera and remote model on roll and pitch. After landing check the ground mount and sneak to dismount. Verify two simultaneous clicks do not evict the first player. |
| Assembler input | Aim with an empty hand. Hold right click on Windows or hold for 140 ms on Android. Try an early drag of at least 12 dp after 80 ms. Drag half a stroke, reverse and release. Try a fast swipe beyond 18 dp before 80 ms. | Pulling locks the view. A partial pull cancels. The early fast swipe turns the camera. Repeat with the final motion delivered on finger lift and with a system touch cancellation. |
| Assembler display and audio | With the local bundle imported, drag 84 mouse counts or 32 dp. Keep holding, release, then repeat aboard. Block the landing space and retry. Test a minimal pack without the sheet separately. | The track sits to the right of the reticle. Its handle rises for assembly and falls for landing. Listen for intermediate ticks, an end shift and one server result. A blocked landing must never sound successful. The fallback still shows a moving handle. |
| Machinery and sound | Spin up wooden, andesite and smart propellers on a vessel. Reverse, coast to rest, move out of range, return and disconnect. Try a bearing with a small and a large sail radius. Stretch a rope, snap a spring and fire a loaded cannon. | Loops vary with speed and blade radius, then stop. No accumulating chorus after reconnect. Listen for the rope, snap and shot at their world positions. Dragging a slider at a fixed value stays quiet. |
| Seats | Sit and dismount on the ground, then board as a passenger while another player pilots. Roll, pitch, yaw, land and reassemble. Try an occupied seat and reconnect. | Only one occupant per seat. Check the seated pose and camera from both clients, including during transfers. Check for a stale passenger or pilot after dismount or disconnect. |
| Collision and aiming | Rotate a bearing, assembler, steering wheel and cannon. Probe a corner, the rim and the central opening where applicable, on land and aboard a tilted vessel. | Compare outline, ray target and movement against the model. Test the adjacent cell for overhanging parts. Record the exact state string for any mismatch. |
| Placement and rotor | Preview a Cogwheel, Sail and Symmetric Sail. Rotate the target, then attach and extend a sail on the front of a spinning bearing. Try the back and an occupied cell. Save, land and reassemble. | Only one cogwheel helper appears. The sail preview predicts the installed plane. A valid blade follows the rotor. Invalid attempts leave the inventory and vessel unchanged. Compare thrust before and after adding sails. |
| Symmetric Sail dye | Craft two white Symmetric Sails from two white Create Sails. Make panels on X, Y and Z with a gap and a perpendicular neighbour. Use the same dye repeatedly near one edge, then try it on a turning rotor. Test as a visitor without build permission. | The first click colours the target. Repeat to colour the nearest eligible neighbour and eventually the connected panel. The gap, other plane and protected panel stay unchanged. Check blade speed, angle and sound with both players watching. |
| Sail saves and drops | Rejoin while the rotor turns, save, reopen and land. Check a previously coloured item in a copy of an older save. Mine one sail of each colour in Survival. Try Pick Block on a coloured sail in Creative. | Compare the two clients and the inventory before and after landing. Check for one white sail per ordinary break, a white Pick Block result and no duplicate legacy stacks. Record mismatches independently from the loot table test. |
| Honey Glue | Join two boxes with a third, overlap one and form an L. Leave a fourth touching only at a corner. Resize, reload, assemble, land, then remove one arm. | Check for one group joined through faces, an empty inner corner, no flicker on shared faces and a separate corner-only group. Removing one arm removes the connected group. Confirm the same view on a late joiner. |

### Accumulator, gyro and balloon checks

| Area | Steps | What to check |
| --- | --- | --- |
| Redstone Accumulator | Start with a fresh block on land. Drive the rear, then either side, then both rear and side. Leave all inputs off, invert and repeat. Assemble with a partial count, save, reload and land. | Only the front emits power. The rear increases charge by one level, either side decreases it. Both freeze charge and phase together. Idle leaves the counter at one. Compare the default threshold of 10 and minimum effective threshold of 2 with the reference, checking the tick before and after the threshold. Record the mobile slider and animation separately. |
| Gyroscopic Propeller Bearing | Run ordinary and gyroscopic rotors on the same vessel. Tilt, reverse below 1 RPM, accelerate and apply redstone. Stop, restart and reconnect the second client. | Compare the axis, blade tips, thrust, collision and ray selection. The gyro corrects towards up within 12 degrees and returns towards the shaft when locked or stopped. Compare clearance with an obstacle and repeat on land to identify gaps in standalone rotor handling. |
| Gust | Partially fill two identical heated pockets. Open one below the fill line and one above. Keep the outlet clear, then repeat with a solid obstruction. Try an off-centre opening on a tilted vessel. Test a land build, assembly and failed landing. | Check the direction, gas lost, one initial burst of sound and cloud particles, then six ticks of recoil on the vessel. Look for rotation from the offset jet. Transfers and rollback should produce no burst. Compare both clients and repeat with several openings in a single tick. |

### Item, fluid and recipe checks

| Area | Steps | What to check |
| --- | --- | --- |
| End Stone Powder | Crush End Stone. Drop powder and both Levitite variants with matching initial velocity next to a regular item. Repeat in air, water and lava. | Check the powder yield, gravity, damping, collisions and pickup. Compare the component multipliers of 0.85 for powder and 0.93 for crystals separately from ordinary item drag. |
| Levitite Blend | Run two heated mixes for 500 mB each. Transfer one bucket through the Basin and Spout. Pour onto a slope, collect a source and try a bottle. Touch source and flowing lava separately. Reopen a copy of an older save. | Check bucket counts, fluid balance, animations and both sounds. Expect obsidian at a lava source and calcite at flowing lava. Check for duplicated sources, stale solid blocks, missing legacy inventory entries and unexpected movement in the fluid. |
| Movement in Blend | Walk a player and a mob through flowing Blend and a deep source. Test the jump threshold, sprinting, crouching, jumping against an edge and touching water at the same time. | Compare vertical velocity and exit behaviour. At one block of immersion the gravity term reaches zero unless crouching. Check shallow vertical drag separately from deep damping and repeat on a remote client. |
| Aviator’s Goggles | Craft from leather and Create goggles. Hold them, wear them, then remove them while looking at a working machine. Walk into powder snow. | Inspect the head layer from both clients and compare the machine overlay while worn and held. Check freezing separately from the equipment tag. |
| Cloud Skipper | Drop eligible discs at Y 192 and 196, just outside each boundary and in another dimension. Pick up a converting disc, save, reload and drop it outside the band. Test Cloud Skipper itself as a control. | A qualifying Overworld drop slows once and starts a 60-tick counter. Inventory time pauses it. Check for one transform sound and white smoke on conversion, preserved count and no repeated conversion. |
| Jukebox | Refresh the local bundle with importer v22 or later. Insert the converted disc, check a comparator, listen through the end and eject. Repeat after stopping it early and have a second player join mid-song. | Check the 225-second metadata, comparator level 12, audible playback, stopping and item return. Check event resolution on both clients. The local importer restores only the Cloud Skipper recording from the music directory. A valid header alone does not demonstrate playback. |
| Portable Engine | Run both sequenced assemblies through all machines. Dye a machine with saved data, reversing slot order, then try its current colour, two dyes, an unrelated item and a third-party dye. | Check intermediate items, progress, random results and ingredients consumed. A valid grid returns one engine with its own data intact. Record third-party dye behaviour separately. Only the 16 vanilla dyes are currently mapped. |

### Linked receivers

Milestone 8 reads each active transmitter on a matching Create frequency pair. Milestone 11 adds the ground range editor. Milestone 12 adds the vessel editor. Record the build used for each scenario.

| Area | Steps | What to check |
| --- | --- | --- |
| Frequency slots | Mount both receivers on a wall, floor and ceiling. Configure each slot with a stack of dyed items. Swap the pair, change one dye and use an empty hand to clear a slot. Repeat after landing. | No items leave the hand. Check that the pair is ordered, dye colours matter and a spectator cannot edit either slot. Verify both item icons after a late join. |
| Ground range editor | Click outside the two slots. Scroll either limit, try Shift, drag a number vertically and a marker horizontally. Wait 20 ticks, close, reopen and reload. Walk out of range or switch dimension before confirming an edit. | Both values stay ordered within 1–256. A valid edit keeps both frequency slots and changes the output on the next sample. Out-of-range and cross-dimension packets leave the limits intact. |
| Vessel range editor | Open the screen from a second hull, rotate both hulls and change distance. Mine an earlier block, land the target or leave range before saving. | Distance and power refresh without resetting unsent edits. An invalidated session must never modify a neighbouring or landed receiver. |
| Directional output | Use a strength-15 transmitter ahead, at 45°, to the side and behind. Try 256 and 257 blocks directly ahead. Rotate a vessel across the same line. | Expect 15, 8, 0 and 0 at the four angles and 15 then 0 at the boundary. A transmitter of strength 9 straight ahead should beat one of strength 15 at 45°. |
| Distance and redstone | With default limits, try a strength-15 source at 8, 36, 63 and 64 blocks. Place a second source of strength 2 at 3 blocks. Connect a comparator through the support and apply a separate strength-15 signal to a side. | For the first source alone expect 15, 8, 1 and 0. At 36 blocks adding the closer source leaves the output at 8. Check that the support alone receives direct power. The separate signal must leave receiver output unchanged. Remove the support and check for a single drop. |

### Levitite and Borehead checks

| Area | Steps | What to check |
| --- | --- | --- |
| Crystal particles | Refresh the local bundle with importer v23 or later. Drop stacks of 1, 15, 16 and 64 of each crystal in a dark room. Compare with powder. Record a moving drop and one at rest. | Compare colour and full brightness on each client. Moving stacks of 1–15 roll 5/64 per movement and stacks of 64 roll 54/64. A sparkle remains near its point of emission and lasts 16 ticks. It changes frames at ages 5, 9 and 13. |
| Shared cutter face | Fit two bearings facing the same way. Connect a row of wheels across both front sockets. Add spare, diagonal and reversed wheels. Try without storage, then add a barrel, chest or trapped chest. | Each connected wheel belongs to its nearest socket. Confirm stress, pick selection, collision and block breaking for active and spare wheels. Inspect the shared centre and record any duplicate loot. |
| Cutter rendering | Inspect all six facings and both axle alignments. Reverse a working head and let a second head stall in shadow. Keep one spare wheel nearby. | Check plate orientation, local lighting and each wheel’s direction. The spare stays still. Active wheels ease to a stop after a stall. Compare both viewers after a late join. |
| Drive and recovery | Run both shaft directions. Fill the ship’s storage, let it recover, cut power and reload midway through a turn. Remove a wheel, reassemble and have a second client join. | Check the head angle and signed speed independently of the shaft. The normal target is one quarter of shaft speed and the recovery target is one sixteenth. Check whether the moving face clears terrain. Compare the saved drive with the per-block mining progress that restarts on reload. |

### Crystals, rotors and Gearshift

| Area | Steps | What to check |
| --- | --- | --- |
| First crystal | Place Blend sources by a lit campfire, a soul campfire and an unlit campfire. Add flowing Blend as a control. Remove the heat during the initial countdown, then restart and save mid-cycle. | Check ordinary and pearlescent growth, cancellation, smoke, sound and flame type. Record several trials. Each countdown lasts 10–39 ticks and the first attempt has zero chance. Check that flowing Blend stays fluid. |
| Spread and moulds | Place two touching sources. Put soul soil by the second, then repeat with coal and mixed neighbours. Share a clay wall with a third source. Unload and reload the neighbouring chunk. | Check the second source’s type, the waiting time after spread and the survival of the shared wall. Count drops and listen for a single crystallisation event per formed block on both clients. |
| Blade contact | On a tilted vessel, run both directions at 32 RPM, just above 32 and at 230. Pass the tip of a long blade through an item’s path. Repeat with several large rotors and an obstacle behind the item. | Compare contact between ticks and the direction of motion. Above 32 RPM, the position correction is one fifth of the terrain-clipped value and the change in velocity is one quarter. Check for missed contacts when several rotors compete for the extra samples. |
| Adding canvas | Stop a rotor at 45 degrees. Block a projecting edge with a cube, then use a low slab, a fence and a cube in the empty corner. Repeat beside another vessel. Restart the rotor after placement. | Check the item count, save and second client after each refusal. Confirm clearance at the current pose separately from contact with terrain later in the turn. Repeat on a standalone land rig to identify missing behaviour. |
| Directional Gearshift | Place beside a shaft with and without sneaking. Drive from each end and power each terminal, both and neither. Rotate the assembly, save, reopen and land. | Only the left terminal passes the input speed unchanged. The right alone reverses it. Matching terminal states disconnect the output while the source keeps turning. Check side power, terminal lights, stress and both clients. |

### Wheel Mount and inventory checks

| Area | Steps | What to check |
| --- | --- | --- |
| Access and exchange | In Survival, mount a named tire from the front, exchange it for a Flywheel from below and remove it with an empty hand. Repeat from the back, top and sides, without build permission, in Creative and with a full inventory. | Check the selected stack, returned item and its components, one sound per successful exchange and the ground model. Try two players at once. A hopper should have no access to the slot. |
| Transfer and migration | Load an older save with one grounded mount and one mounted vessel. Leave a second chunk unloaded. Lift, save, reload, try a blocked landing, then land and break the mount. Return to the other chunk. | Count the tire once across player inventory, cargo, mounted slot and drops. Look for lost components, a stale tire after replacing a block, a duplicated drop during transfer and a stale model after a late join. This test covers the mount slot only. Test docking transfers separately. |
| Wheel variants | Run the four Offroad tires, Crushing Wheel, Water Wheel, Flywheel, Large Water Wheel, Rockcutting Wheel and Mechanical Roller over the same slope. Turn the axle through each horizontal direction. | Compare radius, ground contact, suspension, grip, sound and render scale. The physics tests cover all ten radii. M59 covers all ten wheels on both grids, restores the model ID from the physical slot, decodes vessel snapshots and returns each named wheel. Check the model after chunk reload, a failed write and landing with a second client watching. |
| Steering and braking | Apply power to either side of one mount, then both equally with neutral pilot input. Try power 1, 8 and 15 above one wheel, then brake as pilot. | Compare the steering sign and gradual approach to 30 degrees at full side power. Check that top power scales that wheel’s brake. Watch the other axle for unintended movement and compare both clients. |

See the [1.3.3 sound inventory](aeronautics-registry-1.3.3.md#audit-efek-suara) for local import checks. The next section records the previous input thresholds and horizontal bar for historical comparisons.

## Physics Assembler stroke on 23 December 2026

Use an empty hand in a fresh creative world with Create and Aeronautics imported. Put a Physics Assembler on a flat stone pad. Aim at the block from three blocks away.

| Action | Expected result |
| --- | --- |
| Hold right click on Windows or hold a finger still for 300 ms on Android. Drag halfway, reverse and release. | The lever and bar above the crosshair follow the stroke both ways. The camera stays put. The block stays on the pad and the bar disappears. |
| Drag the full distance in small steps. Keep moving while held. Release, then repeat on the assembled vessel. | The bar fills once. The assembler leaves the grid and returns on the second stroke. A full bar measures input travel. Server checks still apply. |
| Left click the landed block in creative mode. On Android try an early swipe before the hold on a replacement block. | The left click breaks the block. The early swipe turns the camera. Neither starts a pull. |

The Windows Aeronautics scene in `.github/tachyon/scene.py` uses the control socket to run `mouse right down`, `mouse-move`, and `mouse right up`. It compares camera angles and world cells and captures the rest, half, assembled and landed views. Check the Aeronautics step and its screenshots separately because that step can fail without failing the Windows workflow. Physical input and phone timing need separate checks.

## Pilot controls and attachment guides on 23 December 2026

The client sends held thrust in ordinary pilot packets. The existing server timeout still applies. A throttle lever keeps its own trim, so releasing the brake can restore the lever setting. The pilot's hold is cleared. The attachment guide uses the visible interpolated vessel poses. The server checks reach, occupancy, support and inventory again when the player clicks. A moving endpoint can cross a limit between frames.

| Windows and Android playtest | Expected result |
| --- | --- |
| At the helm, tap `.` twice or the right `Gas +` button twice in Indonesian. Steer and change the burner. Tap `,` or `Gas -` three times. | Held thrust stays at +50% while steering and heating, passes through neutral, then reaches -25%. English touch labels are `Set +` and `Set -`. |
| Tap the brake between ticks. Try manual forward or reverse, opening a menu, switching seats and losing focus. Repeat with a lever set to 50%. | A quick brake reaches the next drive packet. Each override clears the hold. Confirm the lever's independent behaviour on release. |
| Descend at 6 m/s with an overloaded shaft. Repeat on the ground. Check a small desktop HUD and Android with the minimap enabled, in English and Indonesian. | The airborne descent advisory and network stall fit together. The descent advisory clears on the ground. Compare negative lift with the 100% mark. Check the map, flight pad and crosshair for overlap. |
| Aim a coupling from a selected winch to another winch, an occupied holder and a free connector. Turn or remove the first holder. Repeat with a moving deck near the 40-block limit. | The guide explains invalid connections. The line meets the visible eye and the distance uses the physical pins. Placement requires less than 40 blocks. |
| Route a line over a beam. Reel it in, unload it and inspect with shears. | The guide includes the detour in the path length. Above 125% of paid-out length it warns about reeling in. Shears offer a cut. |
| Fit a spring between the world and a moving hull, reverse the placement order, then stretch it. Aim with a spring and a wrench. | The guide shows span and rest length, valid quarter-block edits, size and snap risk. The warning uses the moving controller eye in both orders. |

Local library tests passed 3,123 cases with two ignored. They cover 121 physics, 186 Aeronautics, 2,627 kinetics and 189 Create cases. The separate Swivel world test and 12 importer and attachment checks with bundle 1.3.3 passed. Offline Cargo checks passed for the Windows desktop client and Android ARM64 with API 29 headers. The HUD tests use a simulated text width. The rendered checks above and a new LAN session are still pending.

## Sail forces and Smart Propellers on 23 December 2026

The local 1.3.3 bundle's Symmetric Sail and propeller pressure tutorials, `SymmetricSailBlock`, `SmartPropellerBlockEntity` and `SmartPropellerRenderer` informed the direction of the loads, the symmetric drag factor of 1.75 and the single-axis hinge with 45 degrees of travel to either side. The ordinary canvas coefficients, 5,200 N at 64 RPM at sea level, reduced propeller torque and pilot assistance remain Tachyon tuning. Large rotor bearings still use the previous model.

For each sail the simulation uses the velocity of the hull centre plus the rotational velocity at the sail. It resamples passive loads within a server tick when a light wing could overshoot, then passes the mean force and moment to Rapier. The shaft network, pilot input and propeller ramp still update once per tick. The lift readout includes the vertical component of propeller and vent thrust, buoyancy and ordinary canvas lift. It excludes passive drag, so a symmetric wing can slow a fall while showing zero lift.

| Windows and Android playtest | Expected result |
| --- | --- |
| Fly straight with a forward propeller and two upward-facing Create sails. Repeat with symmetric sails and bare frames. | Ordinary canvas can sustain a climb. Symmetric canvas slows descent. Bare frames retain their mass and hull drag. |
| Roll briefly, then centre the steering. Rotate the symmetric sails from horizontal to vertical and repeat with a tail fin. | Horizontal surfaces damp roll. A vertical fin behind the centre helps yaw. Sail control weakens as forward speed falls. Check for alternating roll after release. |
| Bank a vessel carrying a floor-mounted Smart Propeller on axis X, then pitch with axis Z. Repeat beyond 45 degrees and with a ceiling mount. | The base stays on the hull. The hinge tilts in one plane, stopping at 45 degrees. Only the blades spin. The ceiling mount points downward on a level hull. |
| Reverse the shaft in flight and then cut power. Compare wash, rotor rotation and the lift readout. | Wash and thrust follow actual blade speed through coasting. A forward propeller on a level craft contributes zero vertical thrust. Downward thrust reduces the reading. |
| Refresh a version 13 resource cache, reload the vessel and compare the normal and reversed Smart Propeller models. | Importer version 14 separates the base, hinge and blades. Check for missing or duplicate parts on both platforms, including while stationary. |

In a six-second Rapier check at the server's 20 Hz, a north-facing wooden propeller at the origin and two upward-facing sails at X = ±3 started at Y = 64 with 12 blocks/s forward speed, full auxiliary throttle and 0.1 rad/s roll. The ordinary pair gained 22.88 blocks. The symmetric pair lost 3.47 blocks. Both stayed below 0.00011 rad/s of roll during the final second. At 25 ms and 100 ms steps the direction of travel remained consistent, though the distances varied. These figures apply only to this test rig.

Local checks passed 3,109 library tests across four crates, one Swivel world integration and 12 importer and attachment checks using the 1.3.3 bundle. Two library tests remained ignored (a benchmark and a file generator). Offline Cargo checks passed for `tachyon-desktop` on Windows and `tachyon-android` on ARM64 with API 29 headers. The visual and input checks above still require a rendered game.

## Winch timing and flight controls on 23 December 2026

The mounted winch now reads the same shaft solution as the propellers for the current tick. Steering forces at each sail use its local forward speed, including rotation around the hull's centre of mass. The pilot HUD shows a horizon beside the instruments when both rows have space. The following checks still need a rendered Windows client and an Android device.

| Playtest | Expected result |
| --- | --- |
| Save a vessel with a mounted winch at -64 RPM and a slack line to a fixed connector. Reload, switch to +128 RPM and stop. | The drum takes in 0.125 blocks on the first tick after reload, pays out 0.25 per tick on reversal, then holds length immediately. Keep the line away from both length limits. |
| Route several lines over solid supports. Stretch a spring, then repeat with the world end placed first. | The rope warning follows the physical pins. A line with too little drawing capacity for its terrain contacts disappears instead of cutting through the support. The spring pulses at the same separation in either placement order. |
| Set cruise trim, brake, then release. Compare an auxiliary propeller with one on a powered shaft. | The auxiliary blades coast down under braking and resume the saved trim on release. The shaft still drives its propeller. |
| Hold forward and left, apply the brake and tap heat. Release the brake and tap cool. Compare with the bracket keys on Windows. | Heat changes once per tap. Steering stays active, braking suppresses throttle and forward thrust resumes on release. |
| Bank with U and O and the equivalent touch buttons. Pitch up, roll past 90 degrees and invert. Try a narrow HUD with a stalled network. | U lowers the left wing and O lowers the right. The horizon drops as the nose rises. The ground appears above the aircraft when inverted. Long instrument text takes priority over the horizon. |

## Borehead Bearing and Mounted Potato Cannon on 20 December 2026

The Borehead correction assigns 8 SU/RPM to each connected cutter. Mining progress remains attached to the same block for up to 20 ticks after the rotating wheel leaves its footprint. The Mounted Potato Cannon now joins an onboard kinetic shaft, keeps signed RPM, consumes the reference 2 SU/RPM, receives onboard redstone state and transforms its facing and shaft axis with vessel pitch and roll. The server now runs the same firing cycle on a vessel and on a world block. Each powered shaft adds `abs(RPM) / (64 * reload_ticks)` per tick. A fully charged cannon can fire after the shaft stops. The trigger samples redstone when it enters `FIRING`.

| Isolated playtest | Expected result |
| --- | --- |
| Drive a Borehead with one cutter and then a wider cutter face. Check the Create stressometer. | One cutter contributes 8 SU/RPM. A multi-cutter head adds that impact per connected cutter. |
| Move the wheel off a breakable block and bring it back within 20 server ticks. Then let it miss for more than 20 ticks. | The first return resumes only that block's saved progress. After expiry, mining starts fresh. Another block never inherits the progress. |
| Drive a Mounted Potato Cannon shaft in both directions and disconnect the axle. | A connected cannon follows the signed shaft RPM and contributes 2 SU/RPM. A disconnected mount is stopped. Redstone state is visible to the onboard network. |
| Load 20 potatoes from the selected slot into an empty cannon. Supply 64 RPM for 15 ticks, stop, then pulse redstone for one tick. | Four remain in hand. The cannon latches on the pulse and fires three ticks later. It returns to charging with 15 potatoes. No repeated shot at zero RPM. |
| Put stone in front of a charged cannon, first on the hull and then in the world. Replace the obstacle with a mangrove trapdoor that crosses the barrel. | Stone prevents triggering. A mangrove trapdoor allows firing with a shortened muzzle. A clear barrel spawns the shot 1.2 blocks from the block centre. |
| Pitch and roll a vessel with a cannon off the centre of mass. Fire a potato and then one sweet berry. | The barrel follows the hull. A potato travels along the barrel at 2.5 blocks/tick and applies 10 raw damage on an entity hit. One berry produces three shots. The vessel moves back and turns. |
| Save after a short trigger pulse, reopen, let the round fire, then land and lift again. Join from a second client. | The saved firing timer resumes once. Verify remaining ammo, barrel state, sound and projectile visibility on both clients. Check that ordinary snowballs still use vanilla impacts. |

The server uses the existing Create snowball adapter and impact listener. The shot carries one ammo item and its components. The mounted damage multiplier is 2. A rejected summon rolls back the spray. On a vessel the next physics step applies an opposite impulse of `0.1 * split` at the cannon centre, then halves the impulse each tick. Saved cargo includes the charge and trigger state. Recoil and in-flight impact IDs are transient. The mangrove muzzle uses distance along the clip ray to avoid an origin-dependent length. Flight uses Horizon snowball physics. Custom Create flight and visual parity remain unverified. See the 24 December checkpoint for vessel barrel animation.

Local verification recorded on 20 December 2026 and aligned on 21 December passed 71 `aeronautics-physics`, 2,627 `create-kinetics`, 144 `mod-aeronautics` and 184 `mod-create` library tests. The shared corpus is **3,026 library passes with two ignored tests**. The focused Cannon filter passed nine tests already included in that corpus. The separate Swivel world integration passed one test and the local 1.3.3 importer passed 11. Four-crate Cargo checks passed with existing warnings. The importer baked all 48 cannon variants. `git diff --check` and `tools/check_public_tree.py` passed. Direct rustfmt passed for 29 of 54 checked files; 25 had pre-existing formatting differences, with no new differences in the available baseline comparison. No fresh desktop client build or check was run at this checkpoint.

No rendered game, live LAN or Android run was done, and no fresh desktop client build was made. The scenarios above remain manual checks.

### Anchor audit for bundle 1.3.3

The three nested JARs contain 43 Aeronautics, 3 Offroad and 95 Simulated blockstates. None declares `anchor` or `void_anchor`. No matching item, recipe, model, translation or entry in `SimBlocks`, `SimItems` or `SimBlockEntityTypes` was found. The only matching class names are `VoidAnchorBlockEntity` and `VoidAnchorRenderer`. The entity has only a constructor. The renderer passes the projected block centre to `EndSeaShadowRenderer.addVoidAnchor` outside the shadow pass. There is no verified vessel constraint or redstone action to port. Keep this as a reference finding and revisit it if a registered block appears. Existing rope and spring endpoints are separate.

### Mounted Potato Cannon vessel animation on 24 December 2026

The vessel renderer now draws the barrel, both bellows, the cog and the loaded item. Test with a cannon on an assembled hull on Windows, then repeat with a LAN guest and on Android. Use the version 16 importer assets and the same build on both ends of LAN. A newer client can decode older vessel packets that lack cannon visuals. Older clients can fail to decode a full vessel snapshot sent by a newer server when the vessel carries a cannon.

| Isolated playtest | Expected result |
| --- | --- |
| With the hull at rest, load a potato and drive the cannon at 64 RPM. Add more potatoes before it finishes charging. | Ammunition moves towards the muzzle. The two bellows close as the cannon charges and the cog spins. Adding potatoes preserves the load's rotation and current charge. |
| Trigger one loaded round with a redstone pulse on an angled hull. Repeat with the opposite shaft rotation. | The cog spins up when firing, the barrel recoils along its own axis, and the bellows open. After the last round leaves, the barrel returns to its rest position with no visible ammo. |
| Insert two different collision shapes at the barrel. Repeat with a guest who joins mid-charge. | Retraction follows obstruction distance and both clients can see the current ammo and charge as soon as they receive the initial vessel snapshot. |

CPU tests cover the reference timer curves, load orientation, obstruction distance, snapshot and pose serialization, and continued recoil after the last shot. Windows `cargo check` passed. The server continues to use the existing projectile adapter. The landed block has the imported static model. The vessel uses the ammo item ID for rendering and does not transfer stack components for that model. Live rendering, actual LAN delivery and Android have yet to be tested for this milestone.

## Plunger Launcher on 19 December 2026

Use a fresh test world with the stamp `12` import. A launcher now occupies one slot and lasts 100 shots in survival. Split older stacks before firing. The server handles main-hand use, with a four-tick cooldown after the first shot and sixteen ticks after the second.

| Isolated playtest | Expected result |
| --- | --- |
| Aim over a bottom slab at a stone wall. Fire once, then change slots. | The cup sticks to the wall. Switching away releases an unpaired shot. |
| Shoot a vessel and the pier. Switch slots, rotate the vessel and let another player join. | Both players see a tether following the moving socket. The offset pull can turn the hull. The paired shots survive a slot change. |
| Save with a pair, reload and land a vessel at a quarter turn. Mine the support. | The cup follows the rotated block. It falls when its support becomes air. Unloaded supports suspend the pair. |
| Give both players a pair. Sneak-use one launcher, then move the other pair more than 64 blocks apart. | Only the first owner's cups clear on use. The other pair separates at the range limit. |

Local verification totals 3,015 passes, zero failures and two ignored. The library counts are 69 physics, 2,625 kinetics, 126 Aeronautics and 183 Create. Swivel integration adds one and the importer adds eleven. Both Cargo checks passed with warnings. The tests use a simulated server and CPU geometry. No live LAN, rendered game or Android run. The line-drawn cups and tether, air drag and damped pull approximate the reference. Backtank power, underwater drag, sounds and spool animation remain open. Logout clears the player's shots. Reload requires the owner to be present on the first simulation tick.

## Docking Connector on 19 December 2026

On the local branch above `5f5e65df44`, the connector faces the player by default. Sneak to reverse it. A powered base extends one block into air. The paired head faces its base and has no inventory item. The importer now uses stamp `11`. A moving head is an extra render block in the vessel snapshot. It contributes no extra cargo or mass.

| Isolated playtest | Expected result |
| --- | --- |
| Place opposing bases three cells apart. Obstruct one front cell and power both. Clear the obstruction. | The obstacle stays intact and the base retries. Two heads meet. A comparator at the base reads 15. |
| Power one connector on a vessel using an onboard redstone block and approach a powered pier. | A magnet within four blocks pulls the vessel into alignment. Comparator values 0 through 14 indicate approach. The fixed joint engages below half a block of tip error and 20 degrees of angular error relative to a quarter turn. |
| Dock two moving vessels. Bring up a third connector and let another player join. | The original pair stays together with independent cargo. The new player sees both extended pistons. |
| Save and reload. Cut power on either side. Lift and land one base. | Loaded powered endpoints recover the joint. Power loss releases it. Only the base travels as cargo. The pier retains its own tip until retracted. |

The local suites passed 67 physics, 2,625 kinetics, 118 Aeronautics, 183 Create, one Swivel world integration and 10 importer tests. Total **3,004 passed, zero failed, two ignored**. This includes six docking physics tests, four server fixture tests, one placement test and model baking for 24 base and six head variants. The fixture covers a failed save during lift and landing and a decoded late join snapshot. Both Cargo checks passed with existing warnings. Of 42 changed Rust files, 19 pass rustfmt directly. The other 23 have pre-existing formatting differences with no new differing lines. The public tree check, translation key comparison (109 per language) and whitespace check passed.

The checklist above still needs a rendered world, live LAN and Android. The motors use tuned damping. Moving heads are visual only and the implementation does not yet bridge storage, fluid or energy capabilities, play custom sounds or animate intermediate piston travel. Unloaded endpoints skip the solve and must qualify again on return. Existing world bases from before registration may need replacement to enter the server index.

## RopeWinch on 19 December 2026

The local worktree above `5f5e65df44` supports two holders in the same dimension. Place both blocks on their supports before assembly. Use a Rope Coupling in the main hand on the first holder and then on the second. A winch can connect to a connector in either order. Two connectors keep a fixed length. Each holder accepts one rope. The server rejects pairs of winches, repeated holders and an initial distance of 40 blocks or more. It measures the physical attachment points, including the connector inset of 3/16 block.

### Manual checks for a future isolated build

| Action | Expected result |
| --- | --- |
| Select a holder, move away, then sneak and use | Only the selecting player sees the line to the hand. Red warns of distance. Cancellation clears the line without spending an item. |
| Connect in Survival with the connector selected first | One coupling is spent and the winch controls the rope. Attempting a second link on either holder spends nothing. |
| Drive the axle at -64 RPM and then +64 RPM | The length decreases and then increases by 0.125 blocks per tick within the limits. A slack line sags, and tension pulls a movable support. |
| Lift a support with its holder, then lift the other support separately | Each holder follows its own support. The far end stays on its own grid. A motor on the vessel should still drive the winch after saving and reopening. |
| Join with a second client, rotate the vessel, land and rejoin | Both players see a single cable between the current endpoints. Check the shaft direction and ensure that switching dimensions hides unrelated ropes. |
| Cut at either holder with vanilla shears | Both blocks remain. Survival returns one coupling. Creative leaves the inventory unchanged. |
| Break both holders with block drops enabled | One coupling drops for the pair. Reloading produces no duplicate. |

The server uses the previous onboard kinetic solution or the solved Create shaft in the world. Motion is limited to 0.49 blocks per tick and a paid-out length of 1 to 40 blocks. More than 25% stretch blocks retraction. Payout stops when the span exceeds 40 blocks. The server suspends the link while either endpoint is unloaded. Transactions publish changes after a successful save. The first selection is private and transient. Failed confirmations keep it for a retry. Server tag `19` carries rope changes independently of the Spring updates on tag `18`.

### Local verification

| Suite | Passed | Ignored |
| --- | ---: | ---: |
| `create-kinetics` | 2,625 | 0 |
| `aeronautics-physics` | 61 | 1 |
| `mod-create` | 183 | 1 |
| `mod-aeronautics` | 113 | 0 |
| `mod-create --test swivel_world` | 1 | 0 |
| Local 1.3.3 importer | 10 | 0 |
| **Total** | **2,993** | **2** |

No tests failed. The ignored tests are the existing 2,048-block benchmark and the block entity file generator. The four libraries include 21 new tests since the Spring checkpoint. They cover signed motion, the shaft through rotation, placement, server transfers, client replication and cable geometry. The support regression first lifted just one block. It now carries the mounted pair from either starting block and leaves adjacent blocks and the distant holder behind. A saved Creative Motor set to -64 RPM drove a vessel toward a fixed connector after reload in a Rapier step. The test host also checked failed saves during connection, shearing, breakage and transfer, and decoded private and late-join messages for two simulated players.

The importer baked 12 winch and 12 connector variants, checked the winch shaft and coil, and verified the coupling declaration and texture. Both translations have 109 matching keys. Local `cargo check` passed with warnings for the four crates and the Windows `tachyon-desktop` binary. All Cargo runs used `RUSTFLAGS=-C debuginfo=0`, `CARGO_INCREMENTAL=0` and `--locked --offline -j 1`. The lockfile is unchanged. Targeted `rustfmt --check` passed on all 15 new Rust files and `server/swivel.rs`. The 22 other modified Rust files retain existing formatting differences with no new differing lines against the recorded baselines. Whitespace and public tree checks passed.

The physics model uses a single tension constraint with torque at the attachment points. The client draws a depth-tested parabolic line with a 1/4-block visual inset at a connector. It can fall back to a straight line when the remaining geometry budget is small. The hand preview estimates range. It does not predict target validation. Obstacle wrapping, segmented collisions, ziplines, threshold switch readings, drum animation and reference sounds remain open. Only connected world winches report to the kinetic network. No new executable was built for this checkpoint. In-game rendering, live LAN and physical Android input still need the manual checks above.

## Retired Windows SpringLab playtest build on 19 December 2026

The previous private Windows x64 package tested Spring and Swivel on the worktree above `5f5e65df44`. The executable and matching desktop build outputs were removed to recover about 778 MB. `Play-Spring.cmd` can no longer launch the game. The local resources, generated mods and cache remain private. The results below predate RopeWinch.

The desktop build passed offline with warnings. Importing the verified local Create 6.0.10 and Aeronautics 1.3.3 archives enabled Create, Simulated, Aeronautics and Offroad. The package check found all 18 Spring variants and the Swivel Bearing declaration. An isolated offscreen run on Intel UHD Graphics with Vulkan completed 120 in-world frames, reported 140 frames overall, 117 chunks and 1,871 meshed sections, wrote `level.dat` and exited with code 0. The smoke report had no fatal error. The log still lists skipped Create recipes with unresolved ingredients or NeoForge conditions, missing Offroad placement tags and an unresolved laser lens ingredient.

The smoke run used an unoptimized development build. Interactive placement, the Spring preview and forces, driven Swivel behaviour, and persistence after reopening still need the manual checks below.

## Spring on 19 December 2026

The client, server and physics implementation is in the working tree above `5f5e65df44`. Use a main-hand Spring on a support, then on a second support. The first click records a selection for that player. Sneak and use to cancel. On confirmation the server checks both supports and both target cells, then charges one item for the pair in survival. The two attachment centres must be distinct and at most 9 blocks apart. This follows the 1.3.3 client limit. The reference server allows an extra block of tolerance. Direct placement on a moving vessel currently requires a full cube.

| Action | Expected result |
| --- | --- |
| Aim at an open face while holding a Spring, then select it | A local marker shows the proposed mount. Only the selecting player sees the gold first marker. Sneak and use to clear it. |
| Aim at another face while a selection is active | A green coil previews an available pair. Red marks known obstructions or invalid spacing. Beyond 9 blocks the preview changes to a warning line up to 64 blocks. Face sturdiness and build permissions still need server confirmation. |
| Move the selected support before confirming | The pending marker follows the support through assembly and landing. A refused save leaves the selection available for retry. |
| Join after assembly, change size, then land and detach | Both players should see one coil per pair in the current dimension. Verify no old coil remains in the air or after reconnect. |
| Place opposing ends four blocks apart | Both start at medium size with a target length of 5 blocks. |
| Use a Spring on either end with no pending selection | Length increases by 0.25 blocks. Sneak and use to shorten it. The server enforces length and stretch limits. |
| Use a wrench on either end | Both cycle through medium, large, small and back to medium. |
| Assemble one support, then the other | Each end travels with its own support. The pair can pull two separate vessels together. A fixed pair or two ends on one vessel apply no impulse. |
| Land after a quarter turn, save and reopen | The displaced end and its facing follow the landing transform. The settings survive. |
| Remove a support or replace one end | The partner is cleared when both ends are loaded. A replacement block stays in place. |
| Keep the pair beyond the snap threshold | At 20 TPS the pair detaches on the sixteenth consecutive tick. Freezing ticks stops simulation. |

Local verification used `RUSTFLAGS=-C debuginfo=0`, `CARGO_INCREMENTAL=0` and `--locked --offline -j 1`. Cargo checks passed for all four mod crates and the Windows `tachyon-desktop` binary with warnings. The desktop check used the same local directory source as Swivel. The lockfile hash stayed unchanged.

| Suite | Passed | Ignored |
| --- | ---: | ---: |
| `create-kinetics` | 2,624 | 0 |
| `aeronautics-physics` | 57 | 1 |
| `mod-create` | 182 | 1 |
| `mod-aeronautics` | 98 | 0 |
| `mod-create --test swivel_world` | 1 | 0 |
| Local 1.3.3 importer | 10 | 0 |
| **Total** | **2,972** | **2** |

The library totals include 12 Spring solver tests, 12 server tests and 7 client tests. These exercise the inventory journal, save refusal and retry, stale or duplicate links, unloaded vessels, rotated grids, cleanup and a real Rapier step through `level_tick`. The two ignored tests are the 2,048-block benchmark and the block entity file generator. The importer baked all 18 Spring endpoints and retained the Swivel checks. Both language files have 101 matching keys. All six new Spring files passed rustfmt. Across the worktree, 18 older files retain formatting differences with no new differing lines relative to the saved baselines. `git diff --check` and the public tree check passed.

The simulated host captured payloads for two player IDs. Tests decoded the actual bytes for a private selection, failed confirmation, late login, size and length changes, lift, landing, rollback and removal. The client tests cover malformed messages, dimension changes, disconnect, the placement limit, occlusion, rotation, interpolation on two moving vessels and shared geometry limits. A regression for rotating the winding with its support failed before the fix and passed after the radial direction moved into the support grid.

A CPU projection exercised all three sizes, a bent pair and both preview colours. Close coils use untextured strips, distant coils use lines, and a depleted geometry budget can reduce a coil to a single line. The current renderer skips spans longer than 64 blocks and coils with both ends beyond 96 blocks from the camera. The winding and stress colours are visual approximations. Check self-overlap and occlusion in a rendered scratch world. Live LAN with a late joiner, physical Android touch, drops after manual breakage, non-cubic supports and sustained load still need playtesting.

## Local checkpoint on 18-19 December 2026

The working tree on `tachyon-aeronautics-kinetics` extends `5f5e65df44`. The swivel base uses the existing Create ValueBox. Aim at the rear band of any face perpendicular to the axle. Tap Use to select and confirm, or hold the right mouse button and release to apply. A wrench still assembles or lands the rotor. The HUD shows the selected mode in the active language. The panel uses text in place of the reference icons.

| Base property `locking` | No redstone | Signal 1–15 |
| --- | --- | --- |
| `always_locked` | Locked | Locked |
| `locked_default` (default) | Locked | Free |
| `unlocked_default` | Free | Locked |
| `always_unlocked` | Free | Free |

The base `powered` flag records the resulting lock. A locked hinge follows the cog or holds at zero RPM. The rear shaft powers onboard machinery independently. The stationary block retains the setting during transfer. Import stamp `10` adds the setting to the block declaration and supplies the default for older palettes.

Local Cargo checks passed for the four mod crates with warnings. Library tests passed for `create-kinetics` (2,624), `aeronautics-physics` (45), `mod-create` (182) and `mod-aeronautics` (79). Two tests were ignored, a benchmark and a file generator. Regression tests cover geometry in six orientations, option edits, invalid messages, wrench targeting, changes on a mounted rotor, landing, reassembly and reloading vessel data in a test world. The standalone importer suite passed all 10 tests with the original 1.3.3 bundle. All 96 combinations bind to the expected 24 visual variants and all six link orientations bake successfully.

With the cog stopped, the server regression gives the mounted rotor an initial speed of 1 rad/s. After a 50 ms Rapier step, the rotor stops when locked and keeps turning when free. Each mode runs through redstone levels 0, 1, 15 and 0. A separate client test opens the panel through mapped Use, selects the next mode using its drawn button position and checks the outgoing messages. X followed by OK in the same tick sends nothing. Two taps on OK send exactly one edit. Both language files have the same 92 keys, including seven for the swivel.

Local `cargo check` passed for `tachyon-desktop` on Windows with warnings. The offline registry lacked archives, so this run used a temporary directory of locally unpacked sources. The 398 packages in the desktop dependency tree include no metadata-only entries. The workspace lockfile is unchanged.

### Driven swivel and manual landing on 19 December

A wrench landing used to undo itself after reload with the motor still running. The first tick treated an unsolved Create network as a stopped cog and cleared the saved latch. The server now waits for a solved zero on the rim before it allows automatic assembly again. Create clears its kinetic table at server start. A swivel replacing a 64 RPM motor also waits for its own first result. The separate `mod-create` integration test `swivel_world` passed. It invokes the registered server start and tick hooks, then starts a second world and verifies that the previous zero RPM reading has expired at the same coordinates.

The server test in `swivel_drive_tests.rs` reproduced the failure before the fix. It reloads serialized vessel data in a test world with a fresh Create network. The landed block stays in place at 16 RPM. After a solved stop and restart at -16 RPM, exactly one rotor assembles. The rear motor keeps running throughout.

A second test feeds the Create network into Rapier in 50 ms steps. One cog mesh drives the locked rotor to -16 RPM. Switching to `always_unlocked` lets it coast in the same direction as the motor reverses. Switching to `always_locked` brings it to +24 RPM. The propeller receives 32 RPM from the rear shaft at every step. The test edits the base state directly. The client panel has separate coverage.

For the rendered playtest, repeat both sequences in a scratch world using the ValueBox. Land while the motor runs, save, reopen and confirm the block stays put until the rim stops and restarts. A second LAN client and physical Android touch are still pending. The earlier builds below predate these changes.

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
- Use the [optional Aeronautics job](aeronautics-port.md#pemeriksaan-aeronautics-opsional-di-github-actions) on the feature branch for checks without game assets. Enable `native` to get the ARM64 library and checksum for use with a matching app. Record local bundle tests, rendered visuals, physical Android and LAN results separately.
