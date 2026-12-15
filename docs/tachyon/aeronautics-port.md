# Port Create Aeronautics (`simulated` + `aeronautics` + `offroad`) — Handoff & Progress Ledger

> **Untuk agen AI berikutnya:** Baca dokumen ini lebih dulu sebelum memindai ulang kode. Seluruh status progres, peta file, bug yang sudah terverifikasi, keputusan lisensi fisika, aset/kode Create yang bisa dipakai ulang, dan tahapan kerja terurut dicatat secara jujur di sini.

- **Tanggal pembaruan** 15 Desember 2026
- **Baseline:** `e0a958682e` + upgrade penuh `mod-create` ke `leanwrldd/Create-Horizon` (`5dff5d42d7` / `0.1.6`), bump target Create Aeronautics ke **`1.3.3`** (`fetch.rs` + `aeronautics_port.rs` `VERSION = "9"`), dan **Tahap 4 Slice 1** (`AltitudeSensor` min/max Y & `VelocitySensor` max b/s terkonfigurasi via `ValueBox`) pada cabang `tachyon` ([issue #2](https://github.com/barkfart34-netizen/Tachyon/issues/2)).
- **Target mod referensi:** `create-aeronautics-bundled-1.21.1-1.3.3.jar` (berbasis **Create 6.0.10** + **Sable 2.x** `dev.ryanhcode.sable`, total **905 kelas Java top-level**: `simulated` 634, `aeronautics` 202, `offroad` 69). *(Di-upgrade dari `1.3.2` di `fetch.rs` dengan verifikasi SHA-512 Modrinth agar cocok dengan modpack penuh di [all-of-create-aeronautics-plan.md](all-of-create-aeronautics-plan.md).)*
- Uji LAN pada APK Playtest #36 dan Windows #27 berhasil untuk chat, reconnect, serah terima pilot, serta pendaratan dua blok. Pengujian memakai perintah chat dan dunia terpisah.
- **Status lokal** Cabang `tachyon-aeronautics-kinetics` mencapai Tahap 4 dengan tujuh kelompok perbaikan dan Swivel Bearing awal. Lihat [hasil regresi dan batas pengujian](aeronautics-playtest-followup.md). Diagram kapal, layar sensor ketinggian, Linked Typewriter dan editor nama kapal tetap tersedia.
- **Kebijakan lisensi solver fisika:** `aeronautics-physics` memakai **`rapier3d-f64 0.36.1`** + **`parry3d-f64 0.31.1`** resmi Dimforge (berlisensi **Apache-2.0**). Fork **`ryanhcode/sable`** / `sable_rapier` **ditolak dan tidak boleh disalin** ke repositori karena berlisensi **PolyForm Shield 1.0.0** (non-compete source-available).
- **Dokumen pendamping:** [rencana-modpack.md](rencana-modpack.md) · [create-port.md](create-port.md) · [tce.md](tce.md) · [all-of-create-aeronautics-plan.md](all-of-create-aeronautics-plan.md) · [all-of-create-aeronautics-mods.csv](all-of-create-aeronautics-mods.csv)

---

## 1. Status Singkat: Apa yang Sudah Jalan vs Belum

### Integrasi sublevel bergerak [#7](https://github.com/barkfart34-netizen/Tachyon/issues/7)

- Setiap kapal memakai `create-kinetics` untuk RPM bertanda, rasio roda gigi, kopling, pembalik arah dan batas stres. Propeler dan roda membaca hasil per posisi. Kapal tanpa transmisi Create atau motor yang terhubung langsung masih memakai kendali pilot. Pada kapal berkabel, aktuator terputus berhenti.
- `server/sublevel.rs` merekonstruksi properti dan konfigurasi dari kargo. `mod-create/src/sublevel.rs` memproses Millstone, Mixer dengan Basin, Press dengan Depot atau Basin, burner dan kontrol lokal. Perubahan inventaris ditampung sampai seluruh batch berhasil. Mesin lain seperti jalur belt, funnel, jaringan pipa dan Mechanical Crafter belum memiliki pemrosesan lengkap di kapal.
- Pesan 16 membawa urutan, sudut, RPM, stres dan siklus mesin. Pesan 17 memperbarui inventaris terbuka dengan revisi slot bersama. Decoder masih membaca 14 dan 15. Gunakan build yang sama untuk klien dan server agar menerima animasi dan pembaruan kargo baru.
- Importer v7 memisahkan basis propeler dan bilah, membuat model item Symmetric Sail berwarna, serta menghapus permukaan ganda Physics Staff. Gerakan Staff memakai enam bagian model lokal dan orientasi benda yang dipegang.
- Tes lokal satu thread lulus untuk `create-kinetics` (2.621), `aeronautics-physics` (42), `mod-create` (171) dan `mod-aeronautics` (52). Dua tes diabaikan. Tes mencakup penghentian dan pemuatan ulang mesin, dua pemain dengan revisi berbeda, kegagalan simpan dan paket terlambat. Pengujian LAN langsung, Android fisik dan benchmark 2.048 blok masih diperlukan.

### 14 Desember 2026 · Tahap 4 Slice 5 — `NameplateScreen`

- Klik kanan atau ketuk salah satu dari 16 warna `simulated:<warna>_nameplate` pada kapal yang sudah dirakit. Semua papan di kapal itu menampilkan nama yang sama. Editor menerima satu baris Unicode hingga 32 unit UTF-16, mendukung seleksi dan salin/tempel, serta menampilkan jumlah unit yang terpakai. Enter atau Terapkan menyimpan perubahan, termasuk menghapus nama bila kolom dikosongkan. Esc, Batal atau ketukan di luar panel membuang perubahan.
- Server mengirim nama saat editor dibuka. Saat menerima perubahan, server memeriksa kapal, dimensi, indeks dan jenis blok, jarak ke papan serta isi teks. Nama baru dikirim ke pemain setelah penyimpanan berhasil dan ke pemain yang baru masuk setelah snapshot kapal. `vessels-v1.json` lama tetap bisa dibaca. Saat kapal dibongkar, setiap papan menyimpan nama berdasarkan dimensi dan posisi hingga dirakit kembali atau dilepas. Bila dua kapal bernama digabung, papan bernama pertama yang ditemukan saat perakitan menentukan nama kapal.
- Klien menggambar nama di sisi depan setiap papan dalam jarak 64 blok. Ukuran teks mengikuti lebar papan, warna tinta mengikuti warna papan, dan tulisan mengikuti gerak serta rotasi kapal. Saat kapal dibongkar, namanya tersimpan untuk perakitan berikutnya. Editor dan tulisan hanya aktif pada kapal yang sudah dirakit. Teks yang membentang di beberapa papan, pewarnaan dengan dye dan penguncian dengan honeycomb masih terbuka.
- `cargo check` lulus untuk `aeronautics-physics`, `mod-aeronautics`, `mod-create`, `tachyon-desktop` dan `tachyon-android` (ARM64). Semua 45 tes `mod-aeronautics` lulus, termasuk pemulihan nama saat perakitan gagal dan penghapusan nama saat papan dilepas. Di `aeronautics-physics`, 38 tes lulus dan satu benchmark diabaikan.
- Uji impor paket 1.3.3 memuat 95 blok, termasuk 16 warna dalam tag `simulated:nameplate_blocks`. Seluruh 256 kombinasi warna, arah dan posisi memiliki model. Uji geometri terpisah memeriksa 328 bidang glif untuk teks Latin, Han dan Arab pada empat arah dan dua orientasi kapal. Semua menghadap keluar, muat di papan dan memakai pencahayaan blok. Tampilan dalam gim, sinkronisasi dua klien termasuk pemain yang baru masuk, serta input fisik lewat papan ketik, kontroler dan layar sentuh Android masih perlu diuji.

### 13 Desember 2026 · Tahap 4 Slice 3–4

- Klik kanan atau ketuk kapal yang sudah dirakit sambil memegang `simulated:contraption_diagram`. Server memilih blok pertama yang terkena bidikan dalam jangkauan, termasuk jika blok itu assembler atau kemudi. Jika bidikan mengenai blok dunia, pesan menampilkan posisi dan jumlah zona Honey Glue yang mencakup blok tersebut.
- Layar `crates/mod-aeronautics/src/ui/diagram.rs` menampilkan proyeksi atas, depan dan samping dalam koordinat lokal kapal. Pilih tab, gunakan tombol panah kiri/kanan atau roda mouse. Bingkai emas menandai blok sasaran dan tanda tambah sian menandai pusat massa. Tutup dengan X, Esc, E, atau ketuk di luar panel.
- `ServerMsg::OpenDiagram` (tag 9) membawa ID kapal, indeks blok, massa dan jumlah zona lem. Klien memakai geometri yang sudah ada dan membaca tinggi, kecepatan dan RPM dari pembaruan posisi. Label tersedia dalam `id_id` dan `en_us`.
- Pemeriksaan paket Create 0.1.6 kini memvalidasi 644 blok dan 693 item, termasuk minecart. `block` menentukan penempatan item. `world` pada cairan membuat blok dan ember madu serta cokelat secara otomatis. Penanda staging naik dari v3 ke v4 sehingga instalasi yang punya JAR Create di cache dapat memuat ulang deklarasi saat startup.
- Klik kanan pada `simulated:altitude_sensor` di kapal membuka satu panel untuk batas minimum dan maksimum. Tombol, ketukan, dan klik pada slider mengubah nilainya; Apply mengirim keduanya dan mempertahankan jarak minimal 8 Y. Paket `OpenAltitudeSensor` memvalidasi rentang dan langkah 8; flag konfigurasi baru menjaga nilai Y=0 tetap berbeda dari nilai bawaan pada save/load.
- Klik kanan atau ketuk `simulated:linked_typewriter` di kapal membuka `LinkedTypewriterScreen` (`crates/mod-aeronautics/src/ui/typewriter.rs`): papan ketik 37 tombol (digit, QWERTY, ASDF, ZXCV, spasi). Menahan tombol fisik (dipolling tiap tick klien) atau menahan sel dengan pointer/sentuhan mengirim sinyal selama tombol ditahan; tombol dengan pasangan frekuensi bukan-kosong juga menjadi entri manual 15 pada jaringan Redstone Link Create (`mod-create::manual_entry_add/touch/remove`, ditahan hidup oleh `level_tick` dan dilepas saat tombol lepas, layar ditutup, atau pemain keluar). Tombol yang ditahan juga memberi daya 15 pada blok typewriter di jaringan redstone onboard (`onboard.rs`). Setiap tombol menyimpan dua slot frekuensi item (tersimpan di `BlockCell::typewriter_frequencies`, `""` = kosong); mengklik slot menyalin item di tangan utama saat layar dibuka, dan Clear mengosongkan keduanya. Paket `OpenLinkedTypewriter` (tag 11) memvalidasi jumlah kunci; pesan `TypewriterKey` (tag 4) dan `SetTypewriterFrequency` (tag 5) memvalidasi indeks kunci, slot, dan id item. Batasan jujur slice ini: slot frekuensi belum berupa slot inventaris hantu (Curios/`simulated` item mode juga masih terbuka), warna dye frekuensi tidak dibawa (hanya id item), typewriter hanya berfungsi sebagai blok onboard kapal (belum ada block entity dunia), dan dua pemain menahan tombol yang sama pada typewriter yang sama berbagi status tekan.
- `cargo check --locked --offline -j 1 -p aeronautics-physics -p mod-aeronautics -p mod-create` lulus. Tes crate: `aeronautics-physics` 38 lulus, 1 benchmark diabaikan; `mod-aeronautics` 38 lulus; tes `redstone_link` di `mod-create` 2 lulus. `rustfmt --check` pada berkas baru `typewriter.rs` lulus, kedua JSON bahasa valid, dan `python tools/check_public_tree.py` lulus. Peringatan yang tampil berasal dari kode `mod-create` yang sudah ada. Pengujian perangkat sentuh fisik masih terbuka.

### Perubahan Tahap 1, Migrasi Rapier 0.36.1 & Fondasi Tahap 2

| Area | Implementasi Terpasang |
|---|---|
| Solver rigid-body `rapier3d-f64 0.36.1` (`crates/aeronautics-physics/src/rapier_world.rs`) | Solver TGS Soft + CCD resmi Dimforge (`LINEAR_SLOP = 1e-7`, `min_ccd_dt = dt / 32.0`, `IntegrationParameters`) menggantikan resolver dorong-posisi lama. Blok lambung penuh digabung greedy menjadi child `SharedShape::cuboid` langsung pada `RigidBody` (agar CCD berjalan dan menghindari bug drift `Voxels`-vs-`CompositeShape` di `parry3d-f64`), bentuk blok parsial memakai child cuboid-nya, sedangkan medan statis penuh memakai `SharedShape::voxels` + collider khusus untuk non-kubus (slab/pagar/dll.). Gaya aerodinamika, apung balon, dan suspensi roda dimasukkan lewat `rb.add_force` / `rb.add_torque` bersama interaksi antarkapal dalam satu dunia Rapier (`step_vessels`). |
| Perakitan & Honey Glue (`server.rs`, `glue.rs`, `assembly.rs`) | Dari titik rakit, server hanya mengikuti pasangan blok bertetangga yang dihubungkan **Honey Glue**, **Create Super Glue**, atau sisi lengket **Create Chassis** (`assemble_connected`; `assemble_from_world` tetap dipertahankan). Memegang `simulated:honey_glue` menampilkan outline zona terdekat (cyan/hijau) dan pratinjau sudut kedua (kuning-emas) secara 3D (`glue.rs::draw`), klik kanan merekatkan area (maks 32 blok per sisi) + partikel & bunyi `block.honey_block.place`, klik kiri pada blok di zona melepas lem + partikel & bunyi `block.honey_block.break`. Guard `!s.loaded` mencegah modifikasi lem jika berkas simpan gagal dibaca. |
| Pendaratan, Transfer NBT & `/tick freeze` (`transfer.rs`, `server.rs`, `lib.rs`) | Server memverifikasi seluruh sel tujuan bebas udara sebelum menulis; jika gagal/terhalang atau penulisan blok, NBT container, lem Create, atau `vessels-v1.json` ditolak, batch melakukan rollback penuh, posisi blok/arah/kedua jenis lem memakai rotasi seperempat putaran (`landing_anchor`), dan status pilot dipertahankan saat pendaratan ditolak lalu dibersihkan saat dunia dibuka ulang. `Hooks::server_tick` memantau `ServerTickPhase::ServerTickStart { world_running }` -> atomik `WORLD_RUNNING` sehingga `level_tick` membeku bersih saat `/tick freeze` (direset ke `true` pada `load`/`clear`). |
| Collision Entity ↔ Kapal (`entity_collision.rs`, `solid.rs`) | Bentuk tumbukan dan state blok (seperti `chest[facing=east]` dan varian slab) diambil saat perakitan dan disinkronkan via `VesselSnapshot`. Pemain lokal (`local_player_pass_in`), mob, dan item server (`server_pass`) memakai `ContinuousOBBCollider::collide_many` + `save_client_player_from_clipping` terhadap pose 6-DOF sekitar pusat massa (`to_world`/`to_local`). |
| Animasi 6-DOF, FX & Interaksi Onboard (`render.rs`, `fx.rs`, `interact.rs`, `net.rs`, `game.rs`) | **Tahap 2 berjalan:** `WheelVisualState` (`compression`, `rest_length`, `steer_rad`, `spin_rad`, `grounded`) dan `propeller_angle` / `pilot_seat` dikirim dalam record trailing kompatibel `EXTRA_VESSEL_ANIM` (`net.rs`) lalu diinterpolasi mulus di klien (`solid.rs`). `render.rs` mendaftarkan & merender 6 model parsial standalone animasi (`wooden/andesite/smart_propeller`, `propeller_bearing/bearing_plate`, `gyroscopic_propeller_bearing/metal_bearing_plate`, `adjustable_burner/fire`). `game.rs:2274-2321` menganimasikan kompresi suspensi `drop_y`, `steer`, dan `spin` ban `offroad:*_tire`. `fx.rs` mengirim partikel `flame`/`soul_fire_flame`/`smoke`/`cloud` + suara `campfire.crackle` yang di-throttle di server. `interact.rs` melakukan raycast 6-DOF blok kapal saat klik kanan (duduk/turun kursi atau `steering_wheel`, naik/turun burner, pasang ban `offroad:*_tire` ke `wheel_mount`, atau membongkar via `physics_assembler` / sneak+wrench). |

**Verifikasi 1 Desember 2026:**

- **Unit test pure-Rust & mod — 35/35 lulus (0 warning):**
  - `cargo test --locked --offline --no-fail-fast -j 1 -p aeronautics-physics -p mod-aeronautics --message-format short`:
    - **`aeronautics-physics`: 23/23 lulus** (termasuk `rapier_voxel_hull_slides_smoothly_across_flat_block_seams`, `rapier_ccd_stops_45_bps_hull_at_thin_wall` pada 45 blok/detik, `rapier_two_vessels_stack_and_transfer_momentum`, `parked_compound_chest_hull_stays_on_its_footprint` stabil < 0,02 blok selama 200 tick, rotasi roda 45°/90°/180°, penopang pagar 1,5 blok, dan regresi `snap_disassembly`).
    - **`mod-aeronautics`: 12/12 lulus** (termasuk `world_running_flag_tracks_freeze_and_resets_on_clear`, `glued_cargo_survives_rollback_obstruction_and_world_reopen` dengan peti 17 berlian + rotasi 90° + `vessels-v1.json` rusak, `rotated_slab_collides_at_the_side_and_underside_but_leaves_the_gap_open`, `only_the_sticky_end_of_a_chassis_connects_from_either_seed`, `raycast_hits_rotated_vessel_seat_and_respects_max_distance`, `standing_on_vessel_deck_carries_player_with_vessel`, dan roundtrip paket biner).
- **Build Desktop Windows — lulus:** `cargo build --locked --offline -j 1 -p horizon-client --bin tachyon-desktop --message-format short` keluar 0 setelah perbaikan `/tick freeze`.
- **Playtest game nyata 1 (`smoke.py`) — lulus:** output `{"ok": true, "assembled": 3, "diamonds_after_landing": 17, "facing": "east", "rotation": "90 degree save fixture", "both_glues_restored": true, "pilot_after_refusals": true, "pilot_cleared_on_reopen": true, "unreadable_save_preserved": true}`. Menguji perakitan lewat `creative_physics_staff` dengan Honey Glue + Super Glue, penolakan simpan (17 berlian utuh), `/tick freeze` + penolakan mendarat karena halangan (pilot bertahan, tanah tak berubah), fixture rotasi 90° + buka ulang dunia (pilot terhapus), pendaratan peti menghadap timur dengan 17 berlian dan kedua jenis lem terestorasi, perakitan ulang, serta pelestarian byte `vessels-v1.json` yang korup.
- **Playtest game nyata 2 (`deck.py` + inspeksi visual offscreen Vulkan) — lulus:** output `{"deck": 75, "player": [-6.499999999745591, 75.00009899535976, -38.5], "entities": {"pig": [-6.499999999991518, 75.00009899538914, -38.500000000000185], "item": [-7.500000000275123, 75.00009899512966, -38.5]}}`. Pemain, mob babi (tanpa `NoAI`, `movement_speed: 0.0d`), dan item berlian jatuh menapak stabil di dek rakit 3×1×3 pada `y = 75.0001`. Dua tangkapan layar offscreen Vulkan (`glue-preview.png` & `glue-area.png`) diverifikasi menampilkan kotak pratinjau Honey Glue kuning-emas dan kotak zona lem cyan/hijau di dunia 3D.
- **Playtest LAN dua-klien (`lan.py`) — lulus di dunia hangat:** output `{"joins": 2, "guest_deck": true, "guest_helm_released": true, "landed": true}`. `AeroGuest` bergabung ke LAN, menapak di dek rakit 1 blok (`standing[1]` di `y+1`), mengendalikan kapal, lalu `disconnect` melepaskan helm agar host bisa mengambil alih; setelah rejoin kedua, penolakan berebut helm, pelepasan oleh host, pengambilalihan oleh guest, dan `/aero land` mengembalikan `minecraft:iron_block` utuh ke grid. *(Catatan uji: saat dunia baru dibuka di host RAM 8 GB, klien LAN dapat menerima `chunks: 9` terlebih dahulu sebelum sisa 40 chunk awal selesai mengalir melalui `raw_ingress.rs`, sehingga skrip uji LAN menunggu konfirmasi chat `'Teleported AeroGuest'` sebelum memeriksa posisi dek, dan memakai dunia `AeroLan` hangat agar generasi chunk baru + `megamap-far` tidak membuat pipe klien lokal melebihi timeout baca 30 detik di `io_pool.rs`.)*
- **Verifikasi Android (`tachyon-android`) — lulus:**
  - Host target (`cargo check --locked --offline -j 1 -p tachyon-android --message-format short`): keluar **0** (7m 06s), 0 warning di `aeronautics-physics` & `mod-aeronautics`.
  - Cross-check target Android (`cargo check --locked --offline -j 1 -p tachyon-android --target aarch64-linux-android --message-format short` dengan LLVM `clang`/`clang++`/`llvm-ar` + sysroot NDK API 29 lokal): keluar **0** (6m 53s), 0 warning di `aeronautics-physics` & `mod-aeronautics`.
- **Biaya langkah fisika & pembaruan 2 Desember 2026 (Perbaikan Android `Connection Lost`, Delay Fisika, & `creative_physics_staff`):**
  - **Penyebab & perbaikan freeze + `Connection Lost` + delay parah:**
    1. *Per-tick rebuild & double-step Rapier (`rapier_world.rs`):* sebelumnya setiap tick membuat ulang `RapierScene::default()`, menjalankan `greedy_merge_full_blocks`, memanggil `block_shape` untuk semua blok termasuk udara, dan memanggil `pipeline.step(...)` **dua kali** (`dt=0.05` 16×4 iterasi lalu `dt=0.0`). Kini `cached_colliders` (+ `compute_collider_hash`) di-cache pada `RigidContraption`, `PhysicsPipeline` dipakai ulang via `thread_local!`, langkah ganda `dt=0.0` dihapus, `IntegrationParameters` disetel 12×3 + CCD dinamis (`speed > 4.0 || grabbed`), blok `air`/`cave_air`/`void_air` dilewati sebelum `block_shape`, pemeriksaan chunk dimuat dilakukan per kapal (bukan menggugurkan satu dimensi), dan pembuluh diam di lantai masuk jalur cepat **resting sleep** (`has_floor_support`).
    2. *Guard non-finite (`NaN`/`Inf`) & empty-shape:* `step_vessels_with_drives` menyaring input/output non-finite (mencegah `MovePlayerPos(NaN)` memicu kick `invalid_movement()` -> `Connection Lost` di `lan/hub.rs`), `solid::player_pass` & decoder `net.rs` menolak nilai non-finite, blok tanpa kotak tumbukan (mis. `short_grass`/`torch`) diberi fallback cuboid aman agar tidak jatuh tanpa batas ke void, dan `level_tick` membungkus `step_vessels_with_drives` dengan `std::panic::catch_unwind`.
    3. *Bandwidth jaringan & alokasi render (`net.rs`, `solid.rs`, `server.rs`, `entity_collision.rs`):* `level_tick` tidak lagi mem-broadcast `VesselSnapshot` penuh 20 TPS — diganti `ServerMsg::PoseUpdate` ringkas (`~88 B` + roda) hanya saat pose/animasi/grab berubah atau heartbeat tiap 40 tick; `ActiveVessel` menyimpan cache `Arc<Hull>`, dan `ClientVessel`/`RenderVessel` berbagi `blocks: Arc<Vec<RenderBlock>>` tanpa clone heap `String`/`Vec` tiap frame.
  - **Kontrol bebas `simulated:creative_physics_staff` & dorong fisik (`interact.rs`, `server.rs`, `lib.rs`, `render.rs`, `fx.rs`):**
    - **Tap 1** pada blok dunia -> merakit blok/kontrapsi fisika (tetap kompatibel dengan `smoke.py`/`deck.py`).
    - **Tap 2** pada kapal/blok fisika -> **Grab** langsung (`GrabToggle`, `GrabTarget` PD spring + penstabil tegak `rapier_world.rs` + HUD biru muda + partikel `end_rod`). Menggerakkan kamera/berjalan memindahkan blok secara bebas 3D dengan tumbukan Rapier penuh.
    - **Tap 3** (atau Tap saat memegang) -> melepas blok secara mulus dengan momentum.
    - **Pukul / Left-click (`ACTION_STAFF_THROW`)** -> melempar blok yang sedang dipegang (`18 m/s`) atau menendang blok sasaran (`14 m/s` dengan staff, `1.2–5.5 m/s` dengan tangan kosong).
    - **Jalan menabrak blok lepas (`<= 64` blok)** -> dorongan horizontal ringan otomatis saat tidak berjongkok.
    - **Jongkok + Tap** -> mendaratkan & memasang kembali (`disassemble_vessel`) ke grid dunia.
  - **Hasil Benchmark `--release` & Verifikasi 2 Desember 2026:**
    - **Benchmark `--release` (`aeronautics-physics::bench_parked_2048_and_eight_vessels`):**
      - Rakit 2.048 blok parkir: **median `0,6422 ms` / p95 `1,0151 ms`** (turun ~17× dari baseline sebelumnya `11,06 ms` / `14,44 ms`).
      - **8 blok fisika terpisah simultan + 1 blok aktif di-grab 3D:** **median `0,2148 ms` / p95 `0,3612 ms`**.
    - **Unit test — 52/52 lulus (0 warning di kedua crate):** `cargo test --locked --offline --no-fail-fast -j 1 -p aeronautics-physics -p mod-aeronautics --message-format short` -> `aeronautics-physics` **32/32 lulus** + 1 benchmark `#[ignore]`; `mod-aeronautics` **20/20 lulus**.
  - **Pembaruan 9 Desember 2026 (Perbaikan Flicker/Glitch, Penyelesaian Tahap 2, & Fondasi Tahap 3):**
    - **Perbaikan flicker/glitch render & fisika:**
      1. *Interpolasi klien monoton (`solid.rs::client_tick`, dipanggil dari `lib.rs::client_tick_post`):* memisahkan `target_*` dari `prev_*`/`render_*` agar berhenti merender sawtooth mundur saat server berhenti mengirim `PoseUpdate` saat kapal diam atau saat dua paket datang dalam satu tick; ditambah snap otomatis bila perpindahan `> 12` blok dan lock `SOLID_TEST_LOCK` di unit test (`resting_vessel_never_jumps_backward_when_updates_stop`, `multiple_packets_in_one_tick_never_jump_backward`).
      2. *Kanonik kuaternion & anti-getar (`math.rs::quat_canonical`, `rapier_world.rs`, `server.rs`):* memetakan `-q` ke satu hemisfer konsisten (`from_drot` + `apply_snapshot` + `apply_pose_update`), memakai `ori_delta` berbasis dot-product di `level_tick`, dan meredam kecepatan mikro `< 0.03` pada kapal terparkir netral.
      3. *Cahaya per-blok, Z-fighting, blok entity spesial, & bilah propeller (`game.rs`, `text_displays.rs`, `render.rs`):* `Game::sample_vessel_block_light` mengambil cahaya langit/blok maksimum di pusat & 6 tetangga ketika blok kapal menyentuh tanah/dinding agar tidak berkedip hitam pekat; offset halus per-ID mencegah Z-fighting koplanar pada depth buffer 16/24-bit mobile; `text_displays::has_special_model` + `special_block_model` merender peti/banner/kepala/lonceng di atas kapal; dan overlay bilah propeller/piringan bearing standalone di `render.rs` selalu digambar baik saat kapal diam maupun berputar dengan offset `0.008` blok agar tidak bentrok koplanar dengan model dasar statis.
    - **Penyelesaian Tahap 2:** resize area Honey Glue lewat `Ctrl+Scroll` & tombol `[`/`]` (`ACTION_GLUE_RESIZE`, `on_glue_resize`, `resize_glue_zone`), audio propeller dinamis (`entity.phantom.flap`) & gesekan roda (`block.gravel.step`) di `fx.rs`, audio & visual tuas `PhysicsAssembler` saat rakit/darat (`render.rs`, `server.rs`), serta interaksi blok umum onboard untuk tuas/tombol/pintu 2-blok/trapdoor/fence gate/lampu (`interact.rs::ToggleBlock`, `toggle_onboard_block_state`).
    - **Fondasi Tahap 3 (`aeronautics-physics`):** graf lapisan balon 3D `BalloonLayerGraph` (`layer_volumes`), `LiftingGasType`, & pengisian/pendinginan bertahap `step_balloon_gas` (`buoyancy.rs`); propagasi redstone & Kinetik Create onboard (`onboard.rs::evaluate_onboard` dengan clutch/shaft/cogwheel/sensor ketinggian & kecepatan yang terpasang ke `rapier_world.rs`); serta `soft_landing_alignment_torque` untuk meluruskan kapal ke atas & kelipatan yaw 90° saat direm di darat.
    - **Hasil Uji Lokal Windows, Playtest Offscreen Vulkan & Perbaikan Bug (9 Desember 2026):**
      - *Bug yang ditemukan & diperbaiki:*
        1. **Regresi 4,7× `BENCH_2048_PARKED` (`onboard.rs`, `body.rs`, `rapier_world.rs`):** menambahkan cache `has_onboard_sources` dan peta indeks komponen aktif pada `evaluate_onboard` sehingga lambung polos 2.048 blok melewati scan O(n) (`median 3,0282 ms -> 0,6515 ms`).
        2. **Klik `simulated:steering_wheel` & kursi di grid dunia (`server.rs`):** memisahkan `world_click_action` agar klik `steering_wheel` di dunia selalu merakit kapal baru (tidak dibajak kendaraan lain di dimensi yang sama) dan memastikan lock `MutexGuard` dilepas sebelum memanggil `assemble_at` / `toggle_pilot_nearest` (mencegah deadlock thread server).
        3. **Bilah propeller hilang saat diam (`render.rs`):** menghapus gate `engine_rpm.abs() > 0.5` pada model standalone propeller/bearing karena model statis `block.json` hanya memuat rumah hub.
        4. **Arah `aeronautics:smart_propeller` (`server.rs::parse_state_props`):** properti `ceiling=true/false` dipetakan ke `Facing::Down` / `Facing::Up` (bukan horizontal dari `axis`).
      - *Playtest Vulkan offscreen:*
        - `win18` CI (`d9f8319ca5`, `AeroLocalTest2`/`3`): memverifikasi Honey Glue (`3x2x3` -> resize `3x2x4` via `]`), grab `creative_physics_staff`, `oak_door` terbuka, `redstone_lamp` menyala, `adjustable_burner` level `5/15 (fire)` + api, dan `0` flicker pada kapal 12 blok (peti, burner, tuas, lampu, pintu, kursi).
        - `tachyon-desktop.exe` lokal terkompilasi penuh (`AeroLocalTest6`): bilah `wooden_propeller` tampil utuh saat diam tanpa Z-fighting (`mb_03_rest_1.png`), perakitan & pendaratan kendaraan #1 (12 blok) mengembalikan `minecraft:chest` ke `[4, 66, 4]`, perakitan kendaraan #2 (9 blok) via `simulated:steering_wheel` berjalan mulus dan terbang (`ALT 68.5m | SPD 1.4 m/s | BRN 8/15`), lalu mendarat bersih tanpa panic / `Connection Lost`.
      - *Verifikasi akhir pasca-edit:*
        - **Unit test (53/53 lulus):** `cargo test --locked --offline --no-fail-fast -j 1 -p aeronautics-physics -p mod-aeronautics` -> `aeronautics-physics` **32 passed, 1 ignored** (`bench_parked_2048_and_eight_vessels`), `mod-aeronautics` **21 passed** (0 failures).
        - **Benchmark `--release`:** `BENCH_2048_PARKED median=0.6515ms p95=1.4442ms | BENCH_8_WITH_GRAB median=0.2001ms p95=0.3978ms`.
        - **`cargo check --locked --offline -j 1`:** `horizon-client --bin tachyon-desktop` (lulus), `tachyon-android` host (lulus), `aeronautics-physics -p mod-aeronautics --target aarch64-linux-android` (lulus). *(Catatan lokal: `cargo check -p tachyon-android --target aarch64-linux-android` berhenti di `ring-0.17.14` yang membutuhkan header NDK `assert.h` karena sysroot Android NDK tidak terpasang di host Windows ini.)*
        - **`python tools/check_public_tree.py`:** `Public tree check passed.`
    - **Pembaruan 10 Desember 2026 (Perbaikan `physics_assembler` & Penyelesaian Tahap 3):**
      - *Perbaikan bug penempatan `simulated:physics_assembler` (`crates/mod-aeronautics/src/server.rs`):* menambah `should_world_assemble(block_id, held_id, sneaking)` agar klik kanan sambil memegang item `simulated:physics_assembler` menaruh blok secara normal (tidak langsung merakit/menyalakan kapal), klik pada `simulated:physics_assembler` yang sudah terpasang tetap merakit kecuali `sneaking && !held_id.is_empty()`, dan `simulated:creative_physics_staff` tetap langsung merakit; dilengkapi tes `physics_assembler_item_places_without_assembling`.
      - *Fisika Tahap 3 (`crates/aeronautics-physics/src/{mass,assembly,wheels,aero,onboard,rapier_world}.rs`):* menambah field `#[serde(default)]` `suspension_stiffness`, `steering_limit_deg`, dan `throttle_level` pada `BlockCell`; pengali kekakuan suspensi (`0.25..=3.0`) dan batas belok `simulated:steering_wheel` (`15..=180` -> `0.15..=0.78` rad) di `wheels.rs`; permukaan kendali aerodinamik (`BlockRole::Sail` / `simulated:*_symmetric_sail`) untuk torsi pitch/roll/yaw sebanding kecepatan udara + lengan momen `r` di `aero.rs` (catatan aset: `control_surface` dan `aero_turbine` terpisah tidak ada pada JSON blok Create Aeronautics 1.3.2 yang di-stage; `simulated:*_symmetric_sail` berfungsi sebagai permukaan kendali); serta `analog_throttle_trim` pada `OnboardNetworkState` untuk `simulated:throttle_lever` dan penjagaan status aktif di `has_active_lift_or_thrust`.
      - *Protokol, Kontainer Onboard, `ValueBox` & Kemudi Tahan Klik-Kanan (`crates/mod-aeronautics/src/{transfer,net,interact,server,ui,lib}.rs`):* pembacaan/penulisan NBT kontainer onboard (`is_container_block`, `CargoBlock::read_items` & `write_items` dengan pelestarian tag non-`Items`), pesan `0xA1` (`ClientMsg::{SetBlockSetting, CargoClick, CargoClose}`, `ServerMsg::{OpenValueBox, OpenCargo}`), screen `ValueBox` brass & screen Cargo 9x3 + inventori pemain di `ui.rs`, serta kemudi mouse tahan klik kanan (`key.use`) di `lib.rs::movement_input`.
      - *Verifikasi akhir pasca-edit:*
        - **Unit test (60/60 lulus):** `cargo test --locked --offline --no-fail-fast -j 1 -p aeronautics-physics -p mod-aeronautics --message-format short` -> `aeronautics-physics` **35 passed; 0 failed; 1 ignored** (`bench_parked_2048_and_eight_vessels`), `mod-aeronautics` **25 passed; 0 failed**.
        - **Benchmark `--release`:** `cargo test --locked --offline --release -j 1 -p aeronautics-physics -- --ignored --nocapture` -> `BENCH_2048_PARKED median=0.6451ms p95=1.0885ms | BENCH_8_WITH_GRAB median=0.2033ms p95=0.3693ms` (1 passed).
        - **`cargo check --locked --offline -j 1`:** `horizon-client --bin tachyon-desktop` (lulus), `tachyon-android` host (lulus), `aeronautics-physics -p mod-aeronautics --target aarch64-linux-android` (lulus). *(Catatan lokal: `cargo check -p tachyon-android --target aarch64-linux-android` berhenti di `ring-0.17.14` karena `assert.h` NDK tidak terpasang lokal.)*
        - **`python tools/check_public_tree.py`:** `Public tree check passed.`

### Fondasi sebelumnya (`586c9dda2a`) yang tetap aktif
- **Unduh & staging aset runtime (tanpa aset ARR di repo):** `tachyon/fetch.rs` mengunduh JAR bundel Create Aeronautics 1.3.3 dan `tachyon/aeronautics_port.rs` (`VERSION = "9"`) mengekstrak `aeronautics`, `simulated`, dan `offroad` secara bersih (strip namespace `create` lintas-mod & direktori nested `horizon/`), merestorasi JSON `neoforge:obj`, dan menormalkan cuboid model.
- **Tab Kreatif tunggal:** Semua blok dan item `aeronautics`, `simulated`, dan `offroad` tergabung dalam 1 tab kreatif `"Create Aeronautics"` (`"aeronautics:tachyon_tab"`), tetap dapat dicari per namespace.
- **Kamera bebas & HUD pilot:** Kamera pilot bebas (`Shift` turun, `Ctrl`/`C` turun ketinggian); HUD pilot strip berbingkai brass tampil saat mengemudi (`render.rs::render_gui_post`).

### Gap tersisa terhadap Create Aeronautics asli
- **Tersisa di Tahap 3:** tidak ada untuk item-level mekanik inti (catatan aset: blok `control_surface` & `aero_turbine` terpisah tidak ada pada JSON blok bundle 1.3.2; kendali aerodinamik ditangani oleh `BlockRole::Sail` / `simulated:*_symmetric_sail`).
- **Tersisa di Tahap 4** blok mekanik lanjutan (`SwivelBearing`, `Spring`, `RopeWinch`, `DockingConnector`, `Plunger`, `Borehead`, `MountedPotatoCannon`), benchmark server penuh 2.048 blok, uji main layar baru, serta penyesuaian HUD sentuh Android untuk kemudi dan GUI baru.

---

## 2. Peta File Cepat (Zero-Scan Map)

### A. Crate Fisika Pure-Rust — `crates/aeronautics-physics/src/`
| File | Peran | Catatan penting |
|---|---|---|
| `lib.rs` | Re-export publik (`RigidContraption`, `RapierScene`, `step_vessels`, `WheelVisualState`, dll.) & tes fisika | 23 unit test di crate ini (semua lulus) |
| `rapier_world.rs` *(baru)* | Integrasi **`rapier3d-f64 0.36.1`** (`step_vessels`, greedy cuboid merge untuk hull, `SharedShape::voxels` medan statis, CCD, `LINEAR_SLOP = 1e-7`) | Pakai Apache-2.0 Dimforge resmi; jangan ganti ke `sable_rapier` (PolyForm Shield) |
| `catalog.rs` | Klasifikasi ID blok (`BlockRole`), `TireKind`, `is_unmovable` | Sudah mengenali `create:*_seat` & `simulated:*_seat` |
| `mass.rs` | `BlockCell`, `MassProperties` (massa total, `center_of_mass`, tensor inersia diagonal, `bounds_min`/`bounds_max`) | — |
| `math.rs` | `Vec3`, `Quat`, `Pos`, `Facing`, rotasi/SLERP kuaternion, Euler | — |
| `assembly.rs` | `assemble_connected`: BFS lewat sambungan Honey Glue / Super Glue / Chassis | `assemble_from_world` dipertahankan untuk pemanggil lama |
| `body.rs` | `RigidContraption`, `StepTelemetry`, `surface_indices`, `propeller_angle`, `wheel_visuals`, `landing_anchor`, `snap_disassembly` | Memanggil delegasi ke `rapier_world::step_vessels` |
| `contact.rs` *(baru)* | Helper SAT `BoxFrame`, kontak/ray-box helpers & tes regresi/stabilitas (`#[cfg_attr(not(test), allow(dead_code))]`) | Diverifikasi lewat tes SAT & kontak |
| `aero.rs` | `PilotInput`, gaya dorong baling-baling, lift sayap, drag, kontrol arcade | Masih `PilotInput` langsung, menunggu RPM Kinetik di Tahap 3 |
| `buoyancy.rs` | `BalloonLayerGraph` 3D (`layer_volumes`), `LiftingGasType`, `step_balloon_gas`, daya apung balon & levitite | Mengisi/mendinginkan kantong udara bertahap; terhubung ke `step_vessels_with_drives` |
| `onboard.rs` *(baru)* | Evaluasi redstone BFS & jaringan Kinetik Create (`evaluate_onboard`) untuk kapal aktif | Menghubungkan tuas/sensor ke burner/steam vent/rem serta mesin/shaft/clutch ke propeller/wheel |
| `wheels.rs` | Raycast suspensi berbasis bentuk medan, `WheelVisualState` (`compression`, `steer_rad`, `spin_rad`, `grounded`), grip lateral & Ackerman | Hub berputar terhadap pusat massa + animasi suspensi/belok/putar |
| `sensors.rs` | Pembacaan altimeter/speedometer/kompas & `burner_state_for_heat` | Belum terhubung ke redstone onboard |

### B. Mod Native Horizon — `crates/mod-aeronautics/src/`
| File | Peran | Catatan penting |
|---|---|---|
| `lib.rs` | Hook mod native: lifecycle server/klien, `server_tick` (`/tick freeze` guard), `standalone_models`, `model_baking_completed`, `right_click_empty`, input pilot & GUI HUD | Mengirim `ACTION_INTERACT_VESSEL` saat `right_click_empty` |
| `net.rs` | Protokol biner `tachyon_aeronautics:net`, `VesselSnapshot`, `RenderBlock`, `EXTRA_VESSEL_ANIM`, `ACTION_INTERACT_VESSEL = 6`, `GlueView`, `OpenAltitudeSensor` (10), `OpenLinkedTypewriter` (11), `OpenNameplate` (12), `VesselName` (13) | Pesan klien `TypewriterKey` (4), `SetTypewriterFrequency` (5) dan `SetNameplate` (6). Nama divalidasi terpisah dari paket posisi dan geometri. |
| `server.rs`, `server/nameplate.rs`, `server/transfer_tests.rs` | Perakitan, pendaratan, simpan/muat `vessels-v1.json`, `WORLD_RUNNING`, rollback lem, muatan dan nama, `try_interact_vessel`, `fx::tick_vessel_fx`, Honey Glue, `level_tick`, `/aero` | `ActiveVessel::name` untuk kapal aktif dan `State::landed_names` untuk papan setelah pembongkaran. Hook `simulated:nameplate_blocks` membersihkan nama saat papan dilepas. |
| `transfer.rs` | Capture blok & NBT container (`CargoBlock`, `Cell`), read-back verification, transaksi `apply` + rollback penuh | Menjamin container tidak kehilangan NBT saat dirakit/mendarat |
| `solid.rs`, `entity_collision.rs` | Cache kapal klien (`ClientVessel`, `RenderVessel`), interpolasi pose/sudut/roda (`lerp_angle`, `interpolate_wheels`), `Hull` (`ContinuousOBBCollider` + `save_client_player_from_clipping`), pass pemain lokal & mob/item server | `standing_on_vessel_deck_carries_player_with_vessel` & `rotated_slab_collides_at_the_side_and_underside_but_leaves_the_gap_open` |
| `glue.rs` | Outline 3D Honey Glue (`WorldLine` zona cyan/hijau & preview kuning-emas), partikel madu, sinkronisasi `GlueView` | Kepemilikan zona & validasi mutasi tetap di server |
| `render.rs` | Registrasi & render 6 model parsial animasi via `StandaloneModelsEvent` + HUD pilot brass `render_gui_post` | Memutar baling-baling, piringan bearing, dan menyalakan api `adjustable_burner/fire` |
| `fx.rs` *(baru)* | Partikel server ter-throttle (`flame`, `soul_fire_flame`, `smoke`, `cloud`) & bunyi `campfire.crackle` untuk burner, baling-baling, dan debu ban | Berjalan tiap `(tick + id) % 4 == 0` |
| `interact.rs` | Raycast 6-DOF ray-AABB ke blok kapal aktif (`raycast_vessel_blocks`) dan `classify_hit` (`OpenAltitudeSensor`, `OpenLinkedTypewriter`, `OpenNameplate`, `TogglePilot`, `MountTire`, `OpenContainer`, `OpenValueBox`, `Disassemble`) | Bidikan mengikuti rotasi kapal. Item diagram tetap diprioritaskan saat membidik papan nama. |
| `ui.rs`, `ui/{diagram,altitude,typewriter,nameplate}.rs` | Diagram, panel sensor ketinggian min/max Y, Linked Typewriter, editor nama, `ValueBox`, dan Cargo onboard 9x3 + inventori pemain | Editor nama memakai `Widgets` dan `TextField` untuk seleksi, input teks, Terapkan dan Batal. |

### C. Titik Kait (Hooks) di Workspace Lain (`crates/horizon-client/` & `crates/mod-create/`)
| File & Simbol | Peran |
|---|---|
| `crates/horizon-client/src/tachyon/fetch.rs` | Sumber unduhan JAR `AERONAUTICS` (tanpa menyalin `data/create/` lintas-namespace) |
| `crates/horizon-client/src/tachyon/aeronautics_port.rs` | `VERSION = "9"`, `refresh_all`, `fix`, `restore_recipes`, strip namespace asing & normalisasi model OBJ/cuboid |
| `crates/horizon-client/src/tachyon/import.rs:138-140` | Memanggil `aeronautics_port::fix` & `restore_recipes` saat impor mod |
| `crates/horizon-client/src/creative.rs` | Menggabungkan `aeronautics`, `simulated`, `offroad` ke tab `"Create Aeronautics"` (`"aeronautics:tachyon_tab"`) |
| `crates/horizon-client/src/tachyon_native_mods.rs:14,17,112` | Pendaftaran `mod_aeronautics` bersama `horizon_quests` dan `mod_create` |
| `crates/horizon-client/src/game.rs` | `Game::aeronautics_vessel_geometry` merender blok kapal 6-DOF, tulisan pada papan (`aeronautics_nameplate_text`) dan ban `offroad:*_tire` beranimasi (`drop_y`, `steer`, `spin`) |
| `crates/horizon-client/src/game/tachyon_mods.rs`, `game/interface/{ime,pad_menu}.rs` | Fokus kolom nama, input IME, papan ketik Android dan pengendali, serta aktivasi tombol dengan pengendali |
| `crates/horizon-client/src/game/network/remote/mod.rs:7486-7556` | `modded_local_player_solid()` menjalankan pass Create dan `mod_aeronautics::solid::local_player_pass_in` sebelum kirim posisi |
| `crates/mod-create/src/lib.rs` & `crates/mod-create/src/machines/super_glue.rs` | Mengekspor `read_super_glue` dan `write_super_glue` agar `mod-aeronautics` ikut menangkap & mengembalikan Create Super Glue secara atomik |
| `tachyon/content/tachyon_aeronautics/assets/tachyon_aeronautics/lang/{en_us,id_id}.json` | Terjemahan pesan transfer dan layar kapal, termasuk `tachyon_aeronautics.nameplate.*` (bahasa Inggris dan Indonesia) |

### D. KODE CREATE YANG SUDAH DIPAKAI ULANG & YANG MASIH TERBUKA UNTUK TAHAP 3–4
- **Sudah dipakai ulang:** `collider_obb.rs`, `collider.rs`, `solid.rs` (untuk `entity_collision.rs`), `super_glue.rs` (`GlueBox`, `GlueSet`, `minimised`), `chassis.rs` (`is_chassis`, `is_sticky`), `contraption.rs` (`Transform`, `State`), dan `nixie_tube::look_vector`.
- **Masih terbuka untuk Tahap 3–4:** `crates/mod-create/src/machines/{value_box.rs,value_box_draw.rs,value_box_screen.rs}` (panel `ValueBox` sprite asli Create untuk `WheelMount` suspension & `SteeringWheel` sudut) serta solver jaringan `create-kinetics` onboard.

---

## 3. Tabel Audit Baseline: Create Aeronautics 1.3.2 vs Status Terkini

| # | Subsistem | Referensi Asli (`1.3.2.jar` — Sable 2.x + Create 6.0.10) | Kondisi Port Rust Saat Ini (1 Des 2026) | Estimasi | Tahap |
|---|---|---|---|---:|---|
| 1 | Asset Staging, Model & Tab Kreatif | 3 mod (`simulated`, `aeronautics`, `offroad`), model JSON + `neoforge:obj`, tab kreatif | Staging v4 bebas bentrok namespace `create`, OBJ & cuboid fix, 1 tab `"Create Aeronautics"` | **85%** | Selesai (rawat minor) |
| 2 | Render Blok Kapal 6-DOF | Sable SubLevel world renderer (pencahayaan dinamis, blok entity, animasi) | Render model blok asli + ban `offroad:*_tire` beranimasi (`drop_y`/`steer`/`spin`) + 6 model parsial standalone animasi (`render.rs`); belum ada lightmap dinamis & animasi tuas `PhysicsAssembler` | **65%** | Tahap 2 (lanjutan) |
| 3 | Collision Entity ↔ Kapal (Pemain, Mob, Item) | Sable + Create `ContraptionCollider` OBB penuh 6 sisi + carry + anti-clipping | `ContinuousOBBCollider` 6 sisi + carry + rescue + bentuk blok tertangkap pada klien (`solid.rs`) & mob/item server (`entity_collision.rs`) | **85%** | **Tahap 1 selesai** |
| 4 | Collision Kapal ↔ Dunia & Antar-Kapal | Sable rigid-body voxel hull solver (impuls, torsi, gesekan, resting contact, body-body) | Migrasi penuh ke **`rapier3d-f64 0.36.1`** (Apache-2.0): greedy cuboid compound + terrain `voxels` + CCD + interaksi antarkapal teruji | **80%** | **Tahap 1 selesai** |
| 5 | Honey Glue & Sistem Perakitan | `HoneyGlueEntity` + `HoneyGlueRenderer` (kotak 3D, partikel, Ctrl+Scroll, hapus), `SimAssemblyContraption`, animasi tuas | `assemble_connected` (Honey Glue + Super Glue + Chassis), pratinjau & outline 3D, partikel/suara, klik kiri hapus, capture NBT + rollback + guard `/tick freeze`; belum ada Ctrl+Scroll & alignment lembut disassembly | **80%** | **Tahap 1 selesai** (polish Tahap 2/3) |
| 6 | Offroad Wheels & Suspensi | `WheelMountBlockEntity` (RPM Create, steer/rem via redstone, ValueBox suspensi, animasi roda) | Bug hub rotasi sudah diperbaiki + raycast bentuk medan + animasi kompresi/steer/spin ban terpasang; masih kontrol WASD & belum pakai `ValueBox` suspensi / redstone | **55%** | Tahap 1 selesai; Tahap 2 visual; Tahap 3 RPM/redstone |
| 7 | Baling-baling & Aerodinamika | `BasePropellerBlockEntity` (RPM Create, torsi reaksi, `ControlSurface`, `AeroTurbine`, animasi bilah & partikel angin) | Bilah & bearing berputar animasi + partikel wash `cloud`; gaya dorong/lift masih dari `PilotInput`, belum dari RPM Kinetik Create | **45%** | Tahap 2 visual; Tahap 3 Kinetik |
| 8 | Balon Udara, Burner & Daya Apung | `ServerBalloon` (`BalloonLayerGraph` 3D, `LiftingGasType`, isi bertahap, glow/ember) | Model api `adjustable_burner/fire` + partikel `flame`/`soul_fire_flame`/`smoke` + suara crackle + siklus level panas; masih estimasi volume sederhana tanpa `BalloonLayerGraph` 3D | **40%** | Tahap 2 FX; Tahap 3 graf 3D |
| 9 | Kursi, Steering Wheel & Kontrol | `SteeringWheelBlockEntity` (tahan klik kanan + gerak mouse + ValueBox) + klik blok onboard | Kamera bebas, klik kanan langsung kursi/kemudi/burner/wheel mount/assembler onboard via raycast 6-DOF (`interact.rs`); belum hold-click mouse steering & klik container/tuas umum | **55%** | Tahap 2 klik blok; Tahap 3 mouse steer |
| 10 | Simulasi Kinetik & Redstone Onboard | SubLevel penuh: jaringan kinetik Create, redstone, mesin, dan blok entity tetap hidup di kapal | **0%** — blok di atas kendaraan masih snapshot statis `BlockCell` sampai mendarat | **0%** | Tahap 3 |
| 11 | Sensor & Redstone Link Onboard | `AltitudeSensor`, `SpeedSensor`, `Compass`, `Gyroscope`, `AnalogLever` | Pembacaan telemetri pasif di `sensors.rs`, belum memancarkan sinyal redstone onboard | **10%** | Tahap 3 |
| 12 | GUI Kustom `simulated` | `DiagramScreen`, `LinkedTypewriterScreen`, `AltitudeSensorScreen`, `NameplateScreen`, ValueBox | HUD pilot, sensor ketinggian gabungan, diagram tiga tampak, Linked Typewriter dengan frekuensi per tombol, editor nama bersama dan tulisan di papan kapal | Uji main dan penyempurnaan tersisa | Tahap 4 |
| 13 | Blok Mekanik Lanjutan `simulated` | `SwivelBearing`, `Spring`, `RopeWinch`, `DockingConnector`, `Plunger`, `Borehead`, `MountedPotatoCannon`, `Anchor` | Swivel Bearing memakai sendi Rapier, input roda gigi dan poros terpisah, redstone, kunci pas, serta pelat bergerak | Mode penguncian lanjutan dan mekanik lain masih terbuka | Tahap 4 |
| 14 | Audio & Partikel | Suara propeller, burner, roda/suspensi, lem, partikel api/asap/madu/angin/debu | Partikel burner (`flame`/`soul_fire_flame`/`smoke`), propeller (`cloud`), debu ban, partikel & suara madu, serta `campfire.crackle` burner & suara pasang ban/pemantik api sudah jalan; suara putaran propeller & gesekan suspensi lanjutan belum ada | **55%** | Tahap 2 |
| 15 | Persistensi, Multiplayer & Lifecycle | Simpan/muat vessel di dunia, sinkron LAN/server, rejoin/shutdown bersih | `vessels-v1.json` tervalidasi penuh, rollback atomic, bersihkan pilot saat disconnect/reopen, sinkron animasi `EXTRA_VESSEL_ANIM`, lulus playtest `smoke.py` + `lan.py` | **75%** | **Tahap 1 selesai** (SubLevel state di Tahap 3) |
| 16 | Kontrol Sentuh Android | Overlay kontrol kendaraan di Android | Overlay dasar + lulus `cargo check --target aarch64-linux-android`; belum disinkronkan ke kontrol steering/GUI baru | **45%** | Tahap 4 |

---

## 4. Temuan Audit Baseline vs Resolusi Terkini

1. **BUG #1 (`wheels.rs` transformasi hub roda saat berotasi) — SELESAI & TERVERIFIKASI:** `hub_world` sekarang dihitung dari `body_pos + mass.center_of_mass + quat_rotate(orientation, r_local)` dengan raycast bentuk medan; regresi rotasi 45°/90°/180° dan pagar 1,5 blok lulus.
2. **BUG #2 (Collision pemain hanya dek atas, 0% mob/item) — SELESAI & TERVERIFIKASI:** `entity_collision.rs` + `solid.rs` + `server_pass` menjalankan OBB 6 sisi (`ContinuousOBBCollider`) + clipping rescue + carry untuk pemain, mob, dan item; lulus unit test + playtest `deck.py`.
3. **BUG #3 (Collision badan kapal ke dunia 1 titik tidak realistis) — SELESAI & TERVERIFIKASI:** diganti dengan solver `rapier3d-f64 0.36.1` (`rapier_world.rs`, compound cuboid + terrain voxel + CCD + tumbukan antarkapal); lulus unit test 12 & 45 blok/detik, parkir 200 tick, dan tumpukan 2 kapal.
4. **BUG #4 (`glued_boxes` tidak dipakai & 0% visual Honey Glue) — SELESAI & TERVERIFIKASI:** `assemble_connected` membaca Honey Glue + Create Super Glue + sisi lengket chassis; outline 3D & preview (`glue.rs`), partikel/suara, dan pelepasan klik kiri aktif serta diverifikasi lewat tangkapan layar Vulkan `glue-preview.png` & `glue-area.png` + `smoke.py`.
5. **BUG #5 (Render kapal statis tanpa animasi/partikel) — SELESAI SEBAGIAN BESAR (Tahap 2):** animasi putar baling-baling/bearing/api burner (`render.rs`), animasi suspensi/steer/spin ban `offroad` (`game.rs`), partikel/suara (`fx.rs`) sudah aktif. Tersisa animasi tuas `PhysicsAssembler` & suara propeller dinamis.
6. **GAP #6 (Interaksi blok onboard & simulasi Create) — PARSIAL (Tahap 2 → Tahap 3):** raycast 6-DOF klik kanan kursi, `steering_wheel`, `adjustable_burner`, `wheel_mount`, dan `physics_assembler` sudah jalan (`interact.rs`), sedangkan interaksi blok umum (peti, tuas) dan jaringan Kinetik/Redstone onboard tetap di **Tahap 3**.
7. **GAP #7 (GUI kustom `simulated` & mekanika lanjutan) — TERBUKA (Tahap 3–4).**

---

## 5. Tahapan Pengerjaan (Roadmap Terurut)

> **Catatan eksekusi:** Tahap 1 telah terverifikasi penuh; lanjutkan ke penyelesaian sisa Tahap 2 lalu Tahap 3–4 secara berurutan.

### Tahap 1 — Fondasi Fisika, OBB Collision & Honey Glue Asli *(SELESAI & TERVERIFIKASI)*
- [x] Perbaikan hub roda terotasi & raycast bentuk medan (`wheels.rs`).
- [x] Collision OBB 6 sisi + carry + anti-clipping pemain klien, mob, dan item server (`entity_collision.rs`, `solid.rs`), teruji lewat `deck.py`.
- [x] Migrasi rigid-body hull & antarkapal ke **`rapier3d-f64 0.36.1`** (Apache-2.0) dengan compound cuboid greedy + terrain voxels + CCD (`rapier_world.rs`).
- [x] Honey Glue asli (konektivitas terukur, outline 3D + preview, partikel/suara, hapus klik kiri), capture/rollback NBT container + Super Glue, `/tick freeze` guard, persistensi `vessels-v1.json`, teruji lewat `smoke.py` & `lan.py`, plus `cargo check` Desktop & Android (`aarch64-linux-android`).

### Tahap 2 — Visual Dinamis, Animasi Bagian, Audio & Interaksi Kursi/Blok *(SELESAI)*
- [x] Animasi putar baling-baling & piringan bearing + api burner (`render.rs`, `net.rs`, `solid.rs`) serta tuas `PhysicsAssembler` + suara `piston`/`lever`.
- [x] Animasi ban `offroad:*_tire` (kompresi suspensi `drop_y`, `steer`, `spin`) di `game.rs:2322-2375` + cahaya per-blok `sample_vessel_block_light` + render `special_block_model` (peti, banner, dll.).
- [x] Partikel burner/baling-baling/debu ban & suara `campfire.crackle` / propeller (`entity.phantom.flap`) / roda (`block.gravel.step`) / lem (`fx.rs`, `server.rs`).
- [x] Resize Honey Glue via `Ctrl+Scroll` & `[`/`]` (`ACTION_GLUE_RESIZE`), plus raycast 6-DOF & interaksi klik kanan langsung untuk kursi, kemudi, burner, wheel mount, assembler, dan toggle tuas/tombol/pintu 2-blok/trapdoor/lampu (`interact.rs`, `server.rs`).

### Tahap 3 — Integrasi Kinetik Create Onboard & Mekanika Asli Aeronautics *(SELESAI)*
- [x] **Simulasi Kinetik Create & Redstone Onboard (`onboard.rs`, `rapier_world.rs`):** BFS redstone (tuas, tombol, redstone block, `altitude_sensor`, `velocity_sensor` -> burner, steam vent, rem roda), trim analog `throttle_lever` (`analog_throttle_trim`), & jaringan Kinetik Create (`shaft`/`cogwheel`/`clutch`/engine -> propeller & wheel mount) dengan mode kompatibilitas penuh `PilotInput`.
- [x] **Balon 3D & Pendaratan Lembut (`buoyancy.rs`, `rapier_world.rs`):** `BalloonLayerGraph` per-Y-layer + `LiftingGasType` + `step_balloon_gas`, serta `soft_landing_alignment_torque` saat rem ditekan di darat.
- [x] **Kemudi, Suspensi, Kontainer Onboard & Permukaan Aerodinamik (`wheels.rs`, `aero.rs`, `transfer.rs`, `ui.rs`, `lib.rs`):** `SteeringWheel` (tahan klik kanan + gerak mouse + `ValueBox` batas kemudi), `WheelMount` (`ValueBox` kekakuan suspensi per-roda), layar Cargo kontainer onboard 9x3 dengan pelestarian tag non-`Items`, serta permukaan kendali aerodinamik via `BlockRole::Sail` (`simulated:*_symmetric_sail`; tidak ada blok terpisah `control_surface`/`aero_turbine` pada JSON aset 1.3.2 yang di-stage).

### Tahap 4 — GUI Kustom `simulated`, Blok Lanjutan & Polish Android *(SLICE 5)*
1. **Sensor Terkonfigurasi & GUI Kustom (`simulated`):**
   - [x] `AltitudeSensor` (batas minimum Y `-64..=376`, maksimum Y `-64..=384`, jarak minimum 8) dan layar gabungan; `VelocitySensor` (`velocity_max` `2..=64` b/d) terkonfigurasi melalui `ValueBox`. Nilai Y=0 tetap tersimpan eksplisit.
   - [x] Diagram kapal dengan proyeksi tiga tampak, telemetri dan pemilihan sasaran sesuai bidikan.
   - [x] `LinkedTypewriterScreen`: papan ketik 37 tombol onboard; tombol ditahan mengirim ke Redstone Link dunia (entri manual Create) dan memberi daya onboard; frekuensi per tombol dari item di tangan.
   - [x] `NameplateScreen` untuk 16 warna papan pada kapal rakitan. Satu nama per kapal, disinkronkan oleh server dan dipulihkan saat perakitan ulang.
2. **Blok Mekanik Lanjutan** Lengkapi mode penguncian Swivel Bearing, `Spring`, `RopeWinch`, `DockingConnector`, `Plunger`, `Borehead`, `MountedPotatoCannon`.
3. **Polish Android:** sinkronkan layout sentuh Android agar nyaman dengan skema kemudi & GUI baru.

---

## 6. Panduan Build, Test & Aturan Kerja (Wajib Baca Agen)

### Lingkungan Host (Windows, RAM 8 GB, PowerShell 5.1)
- **Jangan pakai `&&` di PowerShell 5.1** — gunakan `; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }`.
- **Hindari OOM (`0xc0000409`) saat compile/test Rust di host 8 GB:** selalu set variabel lingkungan ini dan batasi paralelisme:
  ```powershell
  $env:RUSTFLAGS = "-C debuginfo=0"
  $env:CARGO_INCREMENTAL = "0"
  ```
  - **Jangan** jalankan `cargo test -p horizon-client --lib` penuh sekaligus (sering OOM). Jalankan per target sempit dengan `--locked --offline -j 1`:
    ```powershell
    Set-Location E:\Experiment\horizon
    $env:RUSTFLAGS = "-C debuginfo=0"; $env:CARGO_INCREMENTAL = "0"
    cargo test --locked --offline --no-fail-fast -j 1 -p aeronautics-physics -p mod-aeronautics --message-format short
    cargo test --locked --offline -j 1 -p horizon-client-lib -- creative
    cargo test --locked --offline -j 1 -p horizon-client --bin tachyon-desktop -- aeronautics_port
    cargo build --locked --offline -j 1 -p horizon-client --bin tachyon-desktop --message-format short
    cargo check --locked --offline -j 1 -p tachyon-android --message-format short
    cargo check --locked --offline -j 1 -p tachyon-android --target aarch64-linux-android --message-format short
    ```
- **Catatan tes `mod-create`:** sejak upgrade `Create-Horizon` `5dff5d42d7` (`0.1.6`) pada 12 Desember 2026, tes `machines::trains::tests::a_tree_survives_the_tag` sudah lulus (`crate` memakai skema kunci terurut `BTreeMap` sesuai `Compound` Horizon).

### Aturan Repo, Lisensi & Push
- **DILARANG keras menyalin kode `ryanhcode/sable` / `sable_rapier`** (PolyForm Shield 1.0.0) atau **menaruh/commit aset Mojang / ARR mod** (Create / Create Aeronautics textures, models, sounds, JAR) ke dalam repo. Verifikasi selalu dengan `python tools/check_public_tree.py` sebelum commit.
- Remote push Tachyon: cabang lokal `tachyon` dipush ke `tachyon/main` (`https://github.com/barkfart34-netizen/Tachyon.git`):
  ```powershell
  $env:GIT_TERMINAL_PROMPT = "0"
  git push tachyon HEAD:main
  ```
- Setiap selesai satu tahap atau memperbaiki bug besar, **selalu perbarui dokumen ini** (baseline, tabel progres, hasil verifikasi nyata, daftar gap tersisa) agar agen berikutnya selalu memulai dengan konteks akurat.
