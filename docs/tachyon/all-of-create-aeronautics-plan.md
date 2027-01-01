# Rencana Port Modpack: All of Create: Aeronautics → Horizon / Tachyon

> **Untuk agen AI & pengembang berikutnya:** Dokumen ini adalah peta induk dan rencana eksekusi bertahap untuk mem-port **seluruh modpack `All of Create: Aeronautics`** (231 JAR, Minecraft 1.21.1 NeoForge) ke **Horizon / Tachyon** secara bersih tanpa menyalin kode Java, aset All Rights Reserved, atau kode berlisensi PolyForm Shield ke repositori.

Lihat [milestone 16 mod prioritas](mod-prioritas.md) untuk jalur sihir, eksplorasi, laut, dan otomasi yang sudah digabung ke branch `tachyon-aeronautics-kinetics`.

- **Rencana dibuat** 12 Desember 2026 dan diperbarui 27 Desember 2026.
- **W2 sedang berjalan. M18** menghubungkan Gimbal dan Navigation Table ke redstone per muka di darat dan kapal; [verifikasi M18](aeronautics-playtest-followup.md#milestone-18-verification) mencatat hasil tes dan sisa jalur sensor optik. Lihat [inventaris Aeronautics 1.3.3](aeronautics-registry-1.3.3.md), [catatan implementasi](aeronautics-port.md), [milestone 16 mod prioritas](mod-prioritas.md), dan [uji lintas perangkat](aeronautics-playtest-followup.md#playtest-on-26-december-2026). Jumlah mod per gelombang tetap mengacu pada CSV.
- **Sumber instance lokal:** `E:\.Sklauncher\instances\all-of-create-aeronautics` (**Minecraft 1.21.1 NeoForge**)
- **Inventaris CSV lengkap (231 mod):** [all-of-create-aeronautics-mods.csv](all-of-create-aeronautics-mods.csv)
- **Dokumen terkait:** [rencana-modpack.md](rencana-modpack.md) · [create-port.md](create-port.md) · [aeronautics-port.md](aeronautics-port.md) · [../modpacks.md](../modpacks.md)

---

## 1. Ringkasan Eksekutif & Inventaris Terukur

| Komponen Modpack | Jumlah / Ukuran | Keterangan & Jalur Horizon / Tachyon |
|---|---:|---|
| **Mod JAR (`mods/`)** | **231 JAR** | **39.038** kelas top-level + **3.762** kelas JiJ inti (`create-aeronautics-bundled` 905, `gadgets-and-gizmos-bundled` 2.857) = **42.800 kelas**, **8.679** blockstates, **11.168** item models, **20.794** resep, **2.227** file worldgen/struktur |
| **Datapacks (`datapacks/` + `config/paxi/datapacks/`)** | **6 + 11 ZIP** | Termasuk `aoc_aero.zip`, `aoc_data_1.21.1_v5.zip`, `Create Immersive Aircrafts Datapack 1.21.1 - 3.0.zip`, `CreateRubberworks_Compat_v8.zip`, `ExtraCreateRecipes.zip`, `create waystones 1.21.zip`, `thingsandmisc_crushedmagma_disable.zip`, `WrencheablePlanes2.0.zip`, `charcoal_to_coal_1.21.zip`, `no_dnd_diamond_1.21.zip` → diproses `horizon-port-pack` |
| **Resourcepacks (`resourcepacks/`)** | **32 ZIP** | Termasuk `AOC Resources.zip`, `Create_UI_1.21.zip`, `Create_FTBQuests.zip`, `Create Touch-Ups v1.0.zip`, `Create_Addons_Fix_v1.zip`, `Create_Style_Hopper_24_5_29.zip`, `Stay_True_1.21.zip`, `guiretextures-1.11.zip`, serta paket terjemahan lokal (`zh_hk`, `ar_sa`, `pt_br`, dll.) |
| **Shaderpacks (`shaderpacks/`)** | **8 entri** | Varian `ComplementaryReimagined` & `ComplementaryUnbound` + `EuphoriaPatches` → dukungan jalur shader `horizon-shaders` |
| **FTB Quests (`config/ftbquests/quests/`)** | **39 file SNBT** | **33 chapter SNBT** (`egetting_started`, `eandesite_age`, `ecopper_age`, `ebrass_age`, `elocomotive_age`, `epump_dat_oil`, `etrains`, `aeronautics`, `simulated`, `offroad`, `propulsion`, `deep_seas`, `gadgets_and_gizmos`, `electro_engergetics`, `new_age`, `petrochem`, dll.), `chapter_groups.snbt`, `data.snbt`, 2 file lang (`en_us`, `pt_br`), dan **3 reward tables** (`create.snbt`, `ingots.snbt`, `xp.snbt`) → diimpor ke `horizon-quests` |
| **Konfigurasi (`config/` + `defaultconfigs/` + `configureddefaults/`)** | **518 entri `config/`** | Mencakup `reliable_remover/enchant.json`, `paxi/`, `ftbquests/`, `jade/`, `jei/`, `xaero/`, `fancymenu/`, `configureddefaults/options.txt`, `defaultconfigs/biolith` |

---

## 2. Tabel Klasifikasi 231 Mod (Kelas, Tier, Gelombang & Lisensi)

Klasifikasi ini mengikuti konvensi [../modpacks.md](../modpacks.md) dengan rincian penuh per baris pada [all-of-create-aeronautics-mods.csv](all-of-create-aeronautics-mods.csv).

### 2A. Ringkasan per Kelas (`class`)

| Kelas | Jumlah JAR | Arti & Strategi di Horizon / Tachyon |
|---|---:|---|
| **content** | **106** | Blok, item, mesin, fisika kendaraan, mob, makanan, dunia → port Rust + carry-over data/aset |
| **library** | **43** | API bersama / loader library → sebagian besar digantikan runtime Rust; sebagian dipetakan ke API bersama (`curios`, `geckolib`, `ftb-filter-system`) |
| **client-ui** | **25** | HUD, peta, penampil resep, QoL klien → integrasi ke mod resmi (`Recipes`, `megamap-engine`, `horizon-optifine`) atau port native UI |
| **performance** | **21** | Optimasi JVM/rendering/jaringan (`sodium`, `lithium`, `ferritecore`, `modernfix`, `immediatelyfast`, `entityculling`, dll.) → **tidak perlu port**, digantikan engine Rust Horizon |
| **other** | **20** | Shader loader, menu/crash tools (`fancymenu`, `iris`, `e4mc`, `CrashAssistant`) atau pembungkus aset/config pack (`Aoc_Core`, `snassets`, `Paxi`) |
| **integration** | **10** | Perekat antar-mod (`Create: Central Kitchen`, `JadeAddons`, `sablejade`, `sablexaeromaps`, JEI/Aeronautics compat) → dikerjakan setelah kedua sisi tersedia |
| **server-only** | **6** | Klaim, spawn/despawn, portal fix, XP clump, integrasi loot → API server Horizon |
| **Total** | **231** | |

### 2B. Ringkasan per Tier Teknis (`tier`)

| Tier | Jumlah JAR | Kebutuhan API & Usaha |
|---|---:|---|
| **none** | **84** | Digantikan engine Rust / tooling pipeline / tidak diperlukan |
| **data** | **15** | Carry-over mekanis JSON/aset/struktur via `horizon-port-pack` tanpa agen Rust per-mod |
| **logic** | **33** | Callback blok/item, rule gameplay, & resep besar (`createfood`, `Design-n-Decor`, `createmetalwork`, dll.) |
| **machines** | **51** | Block entity, inventori/fluida/energi, jaringan kinetik, GUI & sinkronisasi klien-server |
| **deep** | **18** | Fisika sublevel 6-DOF, kereta, listrik bertegangan, entity/AI kompleks (`create`, `create-aeronautics`, `sable`, `powergrid`, `loconautics`, `createpropulsion`, `create_submarine`, `Quark`, `supplementaries`, dll.) |
| **client** | **30** | Antarmuka klien (`Jade`, `JEI`, `Xaero`, `AppleSkin`, `Patchouli`, CEM/CTM, shader/HUD QoL) |
| **Total** | **231** | |

### 2C. Ringkasan per Gelombang Eksekusi (`wave`)

| Wave | Mod | Kelas | Blockstates | Item Models | Resep | Worldgen | Cakupan Utama |
|---|---:|---:|---:|---:|---:|---:|---|
| **W0** | 67 | 13.742 | 2 | 6 | 3 | 1 | Digantikan engine Rust / built-in / tooling JVM tidak relevan |
| **W1** | 23 | 1.524 | 10 | 71 | 54 | 1.996 | Carry-over data/worldgen/resep/aset lokal, Paxi, reliable remover, + import **33 chapter FTB Quests** |
| **W2** | 7 | 4.107 | 785 | 940 | 2.025 | 86 | Fondasi inti: `Create 6.0.10`, Tahap 4 `Aeronautics 1.3.3`, API sublevel 6-DOF clean-room, API `Curios` & `GeckoLib` |
| **W3** | 19 | 6.805 | 289 | 588 | 538 | 19 | Addon Create Aeronautics & sublevel 6-DOF (`Propulsion`, `Gadgets&Gizmos`, `Submarine`, `Loconautics`, `Drive-By-Sable`, `Toolgun`, `Springs`, dll.) |
| **W4a** | 48 | 7.985 | 2.082 | 2.516 | 3.518 | 8 | Addon Create mekanik berat, listrik, minyak/kimia, logistik paket, kereta, & utilitas |
| **W4b** | 17 | 1.202 | 3.947 | 5.166 | 10.928 | 30 | Addon Create tinggi-data (dekor, makanan, arsitektur, vault): carry-over cepat memberi >45% blok & >52% resep pack |
| **W5** | 13 | 3.069 | 1.564 | 1.872 | 2.617 | 87 | Mod konten besar non-Create (`Quark`, `Supplementaries`, `Farmer's Delight`, `Backpacked`, `Immersive Aircraft`, dll.) |
| **W6** | 37 | 4.366 | 0 | 9 | 1.111 | 0 | Klien UI, HUD (`Jade`), Peta (`Xaero`), Penampil Resep (`JEI`), Klaim (`Open Parties & Claims`), `Patchouli`, & QoL |
| **Total** | **231** | **42.800** | **8.679** | **11.168** | **20.794** | **2.227** | |

### 2D. Ringkasan Lisensi & Kebijakan Kebersihan Repositori

| Kelompok Lisensi | Jumlah | Catatan Kepatuhan |
|---|---:|---|
| **Permissive** (`MIT`, `Apache-2.0`, `BSD-3-Clause`, `CC0`, `Unlicense`, `Academic Free`) | **86** | Kode boleh dipelajari/diadaptasi dengan atribusi; aset tetap mengikuti aturan masing-masing mod |
| **All Rights Reserved (`ARR`)** | **52** | Aset/konten hanya diproses secara lokal oleh `horizon-port-pack` di mesin pemain; tidak pernah masuk repo/rilis |
| **Copyleft** (`GPL`, `LGPL`, `MPL`, `AGPL`) | **51** | Perhatikan batas distribusi apabila dipaketkan sebagai biner terpisah vs port perilaku clean-room |
| **Custom / Campuran** (`MIT & ARR`, `MIT code / ARR assets`, `Supplementaries`, `Quark/Zeta`, dll.) | **22** | Pisahkan logika perilaku vs aset lokal |
| **Non-Commercial / No-Derivatives / Restrictive** (`CC-BY-NC*`, `DSMSL`, `tr7zw Protective`, dll.) | **15** | Strictly local-only pada perangkat pemain; dilarang redistribusi ulang mod asli |
| **Bundled / Tanpa Metadata TOML Standar** (`connector`, `kotlinforforge`, `mezz_config`) | **3** | Loader JVM murni → W0 |
| **PolyForm Shield 1.0.0 (Non-Compete)** | **2** | **`sable-neoforge-1.21.1-2.0.6.jar`** & **`sodium-neoforge-0.8.13+mc1.21.1.jar`** — **DILARANG MENYALIN KODE**. Diganti clean-room |

**Aturan Keras Kebersihan Repo (`tools/check_public_tree.py` & [../modpacks.md](../modpacks.md)):**
1. **Local-by-default:** `horizon-port-pack` berjalan pada JAR, datapack, dan resourcepack yang sudah dimiliki/diunduh pemain secara lokal (termasuk `Aoc_Core_1.21_v2.jar` dan `snassets-1.0.3.jar`). Repo dan rilis publik Tachyon hanya memuat kode Rust kita + metadata + tool pipeline (`python tools/check_public_tree.py` wajib selalu lulus).
2. **Larangan menyalin kode PolyForm Shield:** API sublevel 6-DOF dan fisika penggerak kapal tetap ditulis **100% clean-room** di `aeronautics-physics` memakai `rapier3d-f64` (**Apache-2.0**) dan spesifikasi antarmuka publik.

---

## 3. Pemetaan ke Infrastruktur Horizon & Tachyon yang Sudah Ada

| Komponen Pack Asli | Crate / Modul Horizon-Tachyon Target | Status Saat Ini |
|---|---|---|
| Carry-over blok/item/resep/tags/datapack/resourcepack & worldgen (`YUNG`, `Lithostitched`, `TerraBlender`) | `crates/horizon-port-pack/` (`yung.rs`, `lithostitched.rs`, `worldgen.rs`, `datapacks.rs`, `resourcepacks.rs`) | Aktif untuk konversi format 1.21.1 → 26.3; perlu ekstensi untuk custom recipe Create/Aeronautics, `integrated_api` processors, & profil Paxi |
| **Create 6.0.10** (`create-1.21.1-6.0.10.jar`) | `crates/mod-create/` + `crates/horizon-client/src/tachyon/create_port.rs` | Berjalan aktif (kinetik, mesin dasar, fluida, ValueBox Wave 1–2); lanjutkan fitur lanjutan (kereta penuh, schematicannon, dll.) |
| **Create Aeronautics 1.3.3** dan **Sable API** | `crates/mod-aeronautics/`, `crates/aeronautics-physics/` dan `crates/horizon-client/src/tachyon/aeronautics_port.rs` | Versi referensi sudah sesuai. Tahap 4 mencakup kontrol, mesin dan interaksi kapal. Uji perilaku per registrasi serta perluasan API sublevel 6-DOF untuk addon W3 masih berjalan |
| **FTB Quests** (33 chapter SNBT + `ftb-teams` + reward tables) | `crates/horizon-quests/` (`hq_model`, `hq_book`, `hq_teams`, `hq_store`, `tachyon_bridge`) | Sudah punya sistem quest book + team; perlu parser importer SNBT FTB Quests + `ftb-filter-system` matcher + pembaca chapter JSON |
| **Iris + EuphoriaPatches + Shaderpacks** | `crates/horizon-shaders/` | Jalur shader sudah ada; uji kompatibilitas `ComplementaryReimagined` & `ComplementaryUnbound` |
| **Continuity / EMF / ETF** | `crates/horizon-optifine/` + `crates/horizon-client-render/` | Fondasi OptiFine/CTM ada; perluas untuk model/tekstur entity mod & CTM blok |
| **Xaero Minimap & WorldMap** | `crates/megamap-engine/` + mod resmi Minimap | Minimap bawaan ada; perlu perluasan layar world map, waypoint, & hook sublevel 6-DOF |
| **JEI + JEP + JER + JEB** | Mod resmi **Recipes** di Tachyon | Penampil resep bawaan ada; perlu tab kategori resep custom Create/addon, drop mob, ore, profesi, & breeding |
| **SimpleRPC & e4mc** | `crates/horizon-discord/` & `crates/horizon-friends/` | Sudah bawaan (W0 built-in) |

---

## 4. Rencana Gelombang Bertahap (Wave W0 – W6)

Urutan eksekusi yang disarankan agar modpack cepat bisa dimainkan sambil mempertahankan stabilitas build PC & Android:
```text
W1 (Carry-over data, worldgen, aset, & 33 chapter Quests)
  → W2 (Create 6.0.10 + Aeronautics 1.3.3/Tahap 4 + API sublevel 6-DOF, Curios, GeckoLib)
  → W4b (Blok dekor/makanan/arsitektur tinggi-data: lonjakan konten instan)
  → W3 (Ekosistem Create Aeronautics & Sublevel 6-DOF: Propulsion, Submarine, Loconautics, Toolgun, dll.)
  → W4a (Addon Create Mekanik, Listrik, Minyak, Logistik, & Kereta)
  → W5 (Mod Konten Non-Create: Quark, Supplementaries, Farmer's Delight, Backpacked, Immersive Aircraft)
  → W6 (Client UI, Jade, Xaero WorldMap, JEI Tabs, Open Parties & Claims, Patchouli, QoL, & Profil Android)
```

### Wave W0 — Selesai / Tidak Perlu Port (67 Mod)
- **Isi:**
  - *Performa & Jaringan JVM (21 mod):* `sodium`, `sodium-extra`, `lithium`, `ferritecore`, `modernfix`, `ImmediatelyFast`, `entityculling`, `alltheleaks`, `gpumemleakfix`, `leaky`, `smoothchunk`, `createbetterfps`, `nowheel`, `clientcrafting`, `connectivity`, `packetfixer`, `neruina`, `lmft`, `chunkactivitytracker`, `recipeessentials`, `structureessentials`.
  - *Shader/Menu/Launcher/Built-in (12 mod):* `iris`, `IrisAdditions`, `IrisSearch`, `EuphoriaPatcher`, `colorwheel`, `colorwheel_patcher`, `fancymenu`, `drippyloadingscreen`, `BHMenu`, `CrashAssistant`, `better-compatability-checker`, `serverbrowser`, `redirected`, plus built-in **`SimpleRPC`** (`horizon-discord`) & **`e4mc`** (`horizon-friends`).
  - *Library Runtime JVM/NeoForge/Fabric (32 mod):* `architectury`, `balm`, `blueprint`, `bookshelf`, `caelus`, `cloth-config`, `collective`, `configurable`, `connector`, `coroutil`, `CraterLib`, `dragonlib`, `EpheroLib`, `forgified-fabric-api`, `framework`, `ftb-library`, `Iceberg`, `konkrete`, `kotlinforforge`, `melody`, `mezz_config`, `moonlight`, `Placebo`, `prickle`, `puzzleslib`, `resourcefullib`, `Searchables`, `txnilib`, `yet_another_config_lib_v3`, `Zeta`, `cupboard`.
- **Kriteria selesai:** 0 mod dari grup ini perlu ditulis ulang (tercatat di CSV sebagai `replaced` / `built-in`).

### Wave W1 — Carry-Over Data, Aset Pack, Worldgen & Import FTB Quests (23 Mod + Datapack/Resourcepack)
- **Target mod JAR (23):**
  - *Pure Data & Struktur Worldgen (11):* `coppersplashing`, `extra_create_recipes`, `create_generators`, `idas`, `integrated_stronghold`, `integrated_villages`, `integrated_api`, `gallery`, `lithostitched` *(built-in `horizon-port-pack`)*, `TerraBlender`, `YungsApi` *(built-in `horizon-port-pack`)*.
  - *Aset, Konfigurasi Pack & Paxi/Resep (8):* `Aoc_Core`, `snassets`, `Paxi`, `ConfiguredDefaults`, `ResourcePackOverrides`, `reliable_recipes`, `reliable_remover`, `lootintegrations`.
  - *Quest Pack (4):* `ftb-quests`, `ftb-teams` *(built-in `hq_teams`)*, `ftb-filter-system`, `ftb-xmod-compat`.
- **Target non-JAR:** seluruh 6 ZIP `datapacks/`, 11 ZIP `config/paxi/datapacks/`, `config/reliable_remover/enchant.json`, 32 ZIP `resourcepacks/` (termasuk `AOC Resources.zip`, `Create_UI_1.21.zip`, `Create_FTBQuests.zip`), serta **39 file SNBT `config/ftbquests/quests/`** (33 chapter + 3 reward tables + `data.snbt` + `chapter_groups.snbt`).
- **Langkah teknis:**
  1. Jalankan pipeline `horizon-port-pack` secara lokal terhadap folder instance pack untuk mengonversi seluruh aset, tag, resep, worldgen (`idas`, `integrated_villages`, `integrated_stronghold`), `Aoc_Core`, `snassets`, dan override Paxi.
  2. Terapkan filter penghapusan dari `config/reliable_remover/enchant.json` & datapack disable (`no_dnd_diamond_1.21.zip`, `thingsandmisc_crushedmagma_disable.zip`).
  3. Tambahkan konverter SNBT → format `horizon-quests` (+ matcher `ftb-filter-system`) agar **33 chapter quest** dan **3 reward tables** langsung muncul di buku quest Tachyon (`J`).
- **Kriteria selesai:** `horizon-port-pack` selesai tanpa fatal error, 33 chapter quest & ikon terbaca di `horizon-quests`, dan worldgen baru memunculkan struktur IDAS/Integrated Villages/Stronghold tanpa crash.

### Wave W2 — Fondasi Inti & Shared Engine APIs (7 Mod)
- **Target mod (7):**
  1. `create` (`6.0.10`) — **diperbarui penuh ke `Create-Horizon` `5dff5d42d7` (`0.1.6`, 243/243 = 100% deklarasi blok/item)**; selanjutnya tuntaskan uji main/integrasi lintas-addon (`fluid`, `trains`, `schematicannon`).
  2. `create-aeronautics-bundled` (`1.3.3`) — `fetch.rs` mematok SHA-512 bundle. [Inventaris tiga namespace](aeronautics-registry-1.3.3.md) memisahkan 328 registrasi dari 124 resep dan 137 tabel loot blok. Server menangani pewarnaan Symmetric Sail dan Redstone Accumulator di darat dan kapal. Rotor giroskop di kapal dan kebocoran balon sudah memiliki uji fisika. Importer v22 menyiapkan Levitite Blend beserta embernya, perlengkapan dan jukebox. Tekstur, efek suara dan satu rekaman Cloud Skipper berasal dari bundle lokal milik pemain.
  3. `sable-neoforge` (`2.0.6`) — **bukan menyalin kode PolyForm Shield Sable**, melainkan mengekspor trait/API sublevel 6-DOF yang stabil dari `aeronautics-physics` + `mod-aeronautics` (transform koordinat lokal↔dunia, raycast sublevel, attachment blok/entity di atas sublevel, jaringan delta pose) untuk dipakai seluruh addon W3.
  4. Shared APIs: **Curios** (API slot aksesori `TCE`/player equipment), **GeckoLib 4** (loader model & animasi keyframe JSON), **`azimuth`**, dan **`struts`** (utilitas Create addons).
- **Verifikasi Aeronautics, Milestone 4.** Empat pustaka mencatat 3.247 lulus dan dua diabaikan. Uji importer dan geometri lokal lulus 22/22. Impor menghasilkan 124 berkas resep. Seluruh 26 resep Create mempertahankan isi JSON dan resep khusus pewarnaan Portable Engine memakai serializer Rust. [Skenario Windows, Android dan LAN](aeronautics-playtest-followup.md#item-fluid-and-recipe-checks) masih mencakup proses mesin, migrasi dunia lama dan pemutaran cakram. Uji jalur bahan hingga hasil akhir sebelum menghubungkannya ke quest dan addon.
- **Milestone 5.** Gerak pemain dan mob dalam Levitite Blend, satu slot Wheel Mount, empat jenis ban, enam roda pengganti, kemudi dan rem per roda sudah memiliki implementasi Rust. Uji lokal importer dan geometri lulus 23/23. Fisika mencatat 143 lulus dan satu diabaikan. [Tachyon check pada cabang fitur](aeronautics-port.md#pemeriksaan-aeronautics-opsional-di-github-actions) lulus pada `7c69daab59` dengan 3.255 uji pustaka dan dua diabaikan, pemeriksaan desktop serta Android dan build native ARM64 tanpa aset. [Playtest roda](aeronautics-playtest-followup.md#wheel-mount-and-inventory-checks) perlu membuktikan migrasi, jumlah item dan tampilan dua klien. Transfer melalui Docking Connector tetap terbuka.
- **Milestone 6 dan Gearshift.** `89a7703c75` menambah kristalisasi sumber Levitite Blend, kontak bilah antara dua tick dan pengecekan ruang saat memasang layar di kapal. `2c73035c81` menghubungkan kedua terminal Directional Gearshift. [Uji pertumbuhan, rotor dan transmisi](aeronautics-playtest-followup.md#crystals-rotors-and-gearshift) perlu memeriksa hasil dalam game. Rotor mandiri di darat, jalur sapuan penuh dan rasio Analog Transmission masih terbuka.
- **Milestone 7 dan uji perangkat.** Importer v23 memulihkan tekstur kilau lokal. Kepala bor menyimpan gerak tiap dudukan dan memakai inventaris kapal. [Uji roda pemotong](aeronautics-playtest-followup.md#levitite-and-borehead-checks) perlu memeriksa hasil tambang dan dua klien. [Uji Android 13](aeronautics-playtest-followup.md#android-13-device-check) pada build sebelumnya `7c69daab59` membuktikan impor lokal, aliran Levitite Blend dari ember Creative dan pewarnaan Symmetric Sail putih menjadi merah. Uji ulang panah pratinjau yang menutupi blok. Rantai produksi lewat mesin, audio dan LAN masih perlu diuji.
- **Milestone 8 dan 9.** [Receiver dan interaksi](aeronautics-port.md#milestone-8--receiver-dan-interaksi) mencakup dua Linked Receiver, animasi kepala bor, panduan pemasangan dekat bidikan, bingkai ValueBox, slider dan Honey Glue. [Kursi kapal](aeronautics-port.md#milestone-9--kursi-dan-bidikan-kapal) mempertahankan reservasi saat perakitan ulang. Uji posisi mata dan hak kemudi dengan penumpang kedua sebelum mengandalkan kursi untuk quest.
- **Milestone 10 dan 11.** [Bentuk auger dan sembilan efek suara](aeronautics-port.md#milestone-10--efek-suara-dan-bentuk-auger) diikuti [tuas Physics Assembler dan panel jarak receiver darat](aeronautics-port.md#milestone-11--tuas-dan-pengaturan-jarak). Sebelum W3, uji keluaran redstone pada batas jarak dan putaran auger setelah dirakit. Clipboard masih terbuka.
- **Milestone 17.** [Slider ValueBox responsif](aeronautics-port.md#milestone-17--slider-valuebox-pada-layar-kecil-dan-pembatalan-sentuh) menyesuaikan panel dengan layar pendek. Pemeriksaan kode mencakup lintasan sentuh yang dibatalkan dan batas panel, tetapi build aplikasi Android penuh memerlukan header NDK yang belum tersedia lokal. [Uji M17](aeronautics-playtest-followup.md#milestone-17-verification) masih memerlukan sentuhan perangkat.
- **Milestone 16.** [Burner darat](aeronautics-port.md#milestone-16--persistensi-panas-dan-interaksi-burner-darat) menyimpan panas analog dan mempertahankan item saat berganti varian dalam Survival dan Creative. [Uji M16](aeronautics-playtest-followup.md#milestone-16-verification) mencakup kegagalan tulis dan muat ulang. Periksa nyala dan suara di dunia aktif.
- **Milestone 15.** [Receiver kapal, auger dan burner darat](aeronautics-port.md#milestone-15--receiver-kapal-auger-dan-burner-darat) sudah mempunyai jalur Rust dan uji lokal. ValueBox menangani nilai lama di luar rel dan interval Shift terakhir. [Uji build yang sesuai](aeronautics-playtest-followup.md#milestone-15-verification) masih diperlukan untuk tampilan, suara dan interaksi. Tunda quest pemindahan item lewat auger sampai aliran item tersedia dan teruji.
- **Milestone 14.** [Orientasi sensor dan bentuk lensa](aeronautics-port.md#milestone-14--orientasi-sensor-dan-bentuk-lensa) mencakup 48 varian Optical Sensor dan Laser Sensor. Pembacaan sinar dan sinyal keluaran masih terbuka.
- **Milestone 13.** [Panah di sekitar bidikan, resep optik dan suara burner](aeronautics-port.md#milestone-13--bidikan-resep-optik-dan-suara-burner) lulus 3.327 tes pustaka dan 29 tes importer serta geometri. Periksa ulang jarak ikon dari tanda bidik pada build baru.
- **Milestone 12.** [Receiver kapal dan sambungan auger](aeronautics-port.md#milestone-12--receiver-kapal-dan-sambungan-auger) lulus 329 tes Aeronautics. [Playtest laptop](aeronautics-playtest-followup.md#windows-laptop) pada `2cba96dfa0` mengonfirmasi panah, kedua bearing, slider, kursi darat dan penyatuan lem. Bidikan tuas perlu diperiksa ulang pada importer v26.
- **Kriteria selesai.** Verifikasi perilaku inti Create dan Aeronautics 1.3.3 dengan bukti per registrasi dan siklus simpan, muat dan multipemain. Dokumentasikan dan uji API sublevel 6-DOF serta sediakan slot Curios dan pemuat animasi yang diperlukan addon W3–W5. Perubahan pada kapal dasar belum membuktikan kompatibilitas satu pun addon W3.

### Wave W3 — Ekosistem Create Aeronautics & Sublevel 6-DOF (19 Mod)
Dibangun di atas API sublevel 6-DOF dari W2 (6.805 kelas, 289 blok, 588 item, 538 resep):
- **W3a — Propulsi, Udara & Laut (5):**
  - `createpropulsion` (330 kelas, 48 blok): thruster, mesin roket, magnet, mekanik dorong & sayap di atas fisika kapal 6-DOF.
  - `gadgets-and-gizmos-bundled` (2.857 kelas: `createthrusters` + `gadgetsngizmos`, 66 blok, 135 item).
  - `create_submarine` (`create_submarine`, `create_abyss`, `create_high_seas` — 481 kelas, 50 blok, 5 worldgen): kapal selam, ballast menyelam/mengapung, dan konten/bioma laut dalam.
  - `aeroworks` (157 kelas, 8 blok, 42 item): suku cadang/propeler/perlengkapan pesawat Aeronautics.
  - `drivebysable` (264 kelas, 11 blok): sistem kendali jarak jauh & kabel kontrol untuk kendaraan sublevel.
- **W3b — Kereta, Coaster, Pegas & Tooling Sublevel (7):**
  - `loconautics` (1.109 kelas, 45 blok): rel & kereta bergerak di atas sublevel fisika.
  - `simulatedcoasters` (337 kelas, 5 blok) + `coastersengineered` (83 kelas, 4 blok): roller coaster fisika + integrasi Create.
  - `createsprings` (221 kelas, 19 blok): pegas torsi/tarik & energi pegas mekanik.
  - `bits_n_tracks` (199 kelas, 22 blok): komponen track & kompatibilitas Aeronautics+Create.
  - `create_aeronautics_toolgun` (344 kelas, 35 item; CC-BY-NC lokal): alat build, debug, & pengatur constraint sublevel.
  - `create_aeronautics_transmission_linkage` (100 kelas, 8 blok; CC-BY-NC lokal): transmisi kinetik & linkage antar-sublevel.
- **W3c — Utilitas, Tali, Klaim & Integrasi Sublevel (7):**
  - `aeroclaims` (server-only, 82 kelas), `climbable_ropes` (33 kelas), `create_aeronautics_throwable_rope_connector` (33 kelas), `aerocopycats` (2 kelas), `createaeronauticscurios` (17 kelas), `rolling-tones` (audio ban/rel dinamis, 28 kelas), `shtreimel` (128 kelas).
- **Kriteria selesai:** kapal selam `create_submarine`, thruster `createpropulsion`/`createthrusters`, toolgun, pegas, dan linkage berjalan di atas `aeronautics-physics` tanpa desync multiplayer.

### Wave W4a — Addon Create Mekanik Berat, Listrik, Minyak, Logistik & Kereta (48 Mod)
Total **7.985 kelas, 2.082 blok, 2.516 item, 3.518 resep**, dibagi ke 6 sub-track yang bisa dikerjakan paralel:
1. **Listrik & Energi FE (4):** `powergrid` (804 kelas, 77 blok), `electroenergetics` (477 kelas, 96 blok), `create-new-age` (148 kelas, 36 blok), `createaddition` (230 kelas, 25 blok). *(Perlu kapabilitas kabel/tegangan & energi FE seragam.)*
2. **Minyak, Petrokimia & Termal (4):** `createdieselgenerators` (200 kelas, 65 blok), `petrochem` (122 kelas, 58 blok), `rubberworks` (48 kelas, 5 blok), `frostworks` (187 kelas, 33 blok).
3. **Kinetik, Casing & Blok Mekanik (8):** `create_connected` (315 kelas, 109 blok), `copycats` (291 kelas, 46 blok), `Create-Encased` (182 kelas, 771 blok), `bits_n_bobs` (311 kelas, 150 blok), `DnDesires` (180 kelas, 85 blok), `GnKinetics` (97 kelas, 33 blok), `createtransmission` (29 kelas, 3 blok), `escalated` (64 kelas, 20 blok).
4. **Logistik Paket, Otomasi & Dagang (8):** `fluidlogistics` (498 kelas, 24 blok), `createfactorycontroller` (209 kelas), `create_mobile_packages` (114 kelas), `cmpackagecouriers` (53 kelas), `create-stockmarket` (64 kelas), `trading_floor` (58 kelas), `tradeworks` (26 kelas, 58 blok), `mechanical_botany` (41 kelas, 415 resep).
5. **Kereta & Transportasi (7):** `createrailwaysnavigator` (547 kelas), `create_bb` (189 kelas, 31 blok), `create_train_parts` (98 kelas, 21 blok), `bellsandwhistles` (12 kelas, 38 blok; *carry-over utama*), `create_hypertube` (121 kelas), `create_kart` (82 kelas), `createornithopterglider` (29 kelas).
6. **Enchantment, Farm, Optik, Musik, Skematik & Lainnya (17):** `CreateDragonsPlus`, `create-enchantment-industry`, `create-integrated-farming`, `create-central-kitchen`, `create_optical`, `pipeorgans`, `create-stuff-additions`, `create_things_and_misc`, `create_fantasizing`, `create_tweaked_controllers`, `createschematicchecker`, `create_pattern_schematics`, `CreateFastSchematicCannon`, `create_mob_spawners`, `create_blaze_burner_fuels`, `create_deep_dark`, `createoxidized`.

### Wave W4b — Addon Create Dekorasi, Makanan & Arsitektur Tinggi-Data (17 Mod)
Total hanya **1.202 kelas**, namun menyumbang **3.947 blockstates (45,5% seluruh pack)**, **5.166 item models (46,3%)**, dan **10.928 resep (52,6%)**:
- **Langkah 1 (Carry-over cepat):** Jalankan `horizon-port-pack` pada seluruh 17 JAR ini untuk memindahkan blok dekor/makanan, item, dan resep (`createfood` 1.888 blok / 6.026 resep, `Design-n-Decor` 846 blok, `createframed` 569 blok, `i_architecture` 164 blok, `createmetalwork` 1.562 resep, `creategarnished`, `create-confectionery`, `createprism`, `createcafe`, `create_factory`).
- **Langkah 2 (Logika tipis & mesin ringan):** Tambahkan perilaku khusus untuk `create_vibrant_vaults` (165 varian vault + penyimpanan vertikal), `create_winery` (fermentasi), `sliceanddice` (slicer/sprinkler), `create_wrapped`, `create_aquatic_ambitions`, `createmechanicalconfection`, dan `create_chocolate_fountain`.

### Wave W5 — Mod Konten Besar Non-Create (13 Mod)
Total **3.069 kelas, 1.564 blok, 1.872 item, 2.617 resep, 87 worldgen**:
1. **Kuliner & Survival:** `FarmersDelight` (246 kelas, 132 blok, 333 resep — prasyarat untuk `create-central-kitchen` & `create-integrated-farming`), `someassemblyrequired` (84 kelas), `smarterfarmers` (17 kelas).
2. **Dekorasi & Bangunan:** `Quark` (712 kelas, 809 blok, 16 worldgen — dibagi per modul agar mudah), `supplementaries` (967 kelas, 291 blok, 47 worldgen), `amendments` (259 kelas, 52 blok), `handcrafted` (71 kelas, 267 blok).
3. **Utilitas Pemain & Transportasi:** `backpacked` (322 kelas), `corpse` (101 kelas), `TradingPost` (31 kelas), `immersive_aircraft` (189 kelas, memakai datapack/resourcepack compat `Create Immersive Aircrafts`), `boatload` (34 kelas), `personality` (36 kelas).

### Wave W6 — Client UI, HUD, Peta, Penampil Resep, Klaim & QoL (37 Mod)
- **Perluasan Modul Bawaan (6):**
  - **`Recipes`** ← `jei` + `JustEnoughProfessions` + `JustEnoughResources` + `justenoughbreeding` (1.111 resep/data breeding + kategori mesin Create/addon).
  - **`megamap-engine` / Minimap** ← `xaerominimap` + `xaeroworldmap` + integrasi `sablexaeromaps` untuk menampilkan kapal 6-DOF di peta.
- **Perluasan Grafis Client `horizon-optifine` (3):** `continuity` (CTM), `entity_model_features` (CEM), `entity_texture_features`.
- **Port Native UI/Server QoL (28):**
  - *Prioritas tinggi:* `Jade` + `JadeAddons` + `sablejade`, `open-parties-and-claims` (763 kelas — terintegrasi `aeroclaims` & `xaeroworldmap`), `Patchouli` (pembaca buku JSON), `polymorph` (pemilih resep bentrok), `appleskin`, `MouseTweaks`, `Controlling`, `Clumps` (server-only), `despawntweaks`, `netherportalfix`.
  - *Prioritas menengah / polish:* `EasyAnvils`, `EasyMagic`, `VisualWorkbench`, `PickUpNotifier`, `chat_heads`, `Highlighter`, `enchdesc`, `CutThrough`, `boatiview`, `skinlayers3d`, `notenoughanimations`, `watut`, `player-animation-lib`, serta opsional `ToastControl` & `bwncr`.

---

## 5. Risiko Utama & Profil PC vs Android

| Risiko | Dampak | Mitigasi |
|---|---|---|
| **Beban memori & atlas GPU (8.679 blok, 11.168 item, 34 MB `snassets`, 32 resourcepack)** | Android RAM 4–8 GB berisiko OOM / freeze saat memuat semua tekstur & model sekaligus | Terapkan 2 profil build/muat: **`Full (PC)`** & **`Lite (Android)`** — nonaktifkan resourcepack kosmetik/translasi non-esensial secara default di Android, streaming atlas/LOD, dan batasi simulasi kapal aktif di dekat pemain |
| **Ketergantungan silang addon Create↔Sable↔Farmer's Delight** | Banyak mod gagal port jika trait dasar belum stabil | Tuntaskan W2 (API Create + sublevel 6-DOF + Curios + GeckoLib) dan `FarmersDelight` lebih dulu sebelum membuka cabang paralel W3/W4a |
| **Mod ARR & CC-BY-NC/ND** | Tidak boleh ada kebocoran aset/kode ke repo Git | Semua proses impor membaca instance lokal pemain di cache terpisah; jalankan `python tools/check_public_tree.py` sebelum setiap commit |
| **Versi Create Aeronautics** | Modpack dan importer kini sama-sama mengacu pada `1.3.3` | Pertahankan pemeriksaan SHA-512 di `fetch.rs`. Ulangi audit tiga JAR dan uji migrasi cache jika bundle berubah |
| **Integrasi shader Complementary** | Shader pack berat untuk GPU mobile & kompatibilitas blok sublevel | Jadikan shader **off by default** di Android; sediakan preset shader ringan di `horizon-shaders` |

---

## 6. Checklist Progres Global (W0 – W6)

**W2, [Issue #7](https://github.com/rzlx217-lgtm/Tachyon/issues/7)** — Integrasi gerak memakai solver Create per kapal, dengan pengujian Millstone, Mixer/Basin, Press/Depot dan sinkronisasi kargo. Lihat [cakupan mesin dan batas pengujian](aeronautics-port.md#1-status-singkat-apa-yang-sudah-jalan-vs-belum). Pengujian ini belum mencakup seluruh modpack.

- [x] **Audit & Inventaris Modpack Lengkap:** 231 JAR + datapacks + resourcepacks + shaderpacks + 39 file FTB Quests terpetakan ([all-of-create-aeronautics-mods.csv](all-of-create-aeronautics-mods.csv)).
- [x] **W0 — Engine Replacement (67/67):** Diambil alih engine Rust Horizon/Tachyon (performa, loader, `horizon-shaders`, `horizon-discord`, `horizon-friends`).
- [ ] **W1 — Carry-Over Pack & 33 Chapter Quests (0/23 + 33 chapter):** Jalankan `horizon-port-pack` + importer SNBT ke `horizon-quests`. Per 2 Januari 2027 data Copper Splashing, Generators dan Gallery terbawa serta filter penghapusan diterapkan; isi tambahan datapack instance belum ([hasil ukur](aoc-carry-over.md)). Belum diuji di game.
- [ ] **W2 — Fondasi inti dan API bersama (7 mod).** CSV menandai Create dan Aeronautics `in-progress`, Curios dan GeckoLib `needed-api`, Azimuth dan Struts `replaced`, serta Sable `replaced-cleanroom`. API yang dibutuhkan addon dan [uji perilaku per registrasi](aeronautics-registry-1.3.3.md#urutan-kerja-yang-disarankan) masih terbuka.
- [ ] **W3 — Ekosistem Aeronautics & Sublevel 6-DOF (0/19):** `createpropulsion`, `gadgets-and-gizmos`, `create_submarine`, `loconautics`, `simulatedcoasters`, `drivebysable`, `aeroworks`, `toolgun`, `createsprings`, dll.
- [ ] **W4a — Addon Create Mekanik, Listrik, Minyak, Logistik & Kereta (0/48).**
- [ ] **W4b — Addon Create Dekorasi, Makanan & Arsitektur Tinggi-Data (0/17).** Per 2 Januari 2027 importer membawa data ke-17 mod (bersama tiga mod W1 dan Bells & Whistles dari W4a: 3.894/3.905 blok, 8.655/11.023 resep); resep `create:*` tersedia bagi port Create asli, resep bertipe mod lain perlu logika sendiri, dan belum ada uji di game ([hasil ukur](aoc-carry-over.md)).
- [ ] **W5 — Mod Konten Non-Create (0/13):** `Quark`, `Supplementaries`, `FarmersDelight`, `Backpacked`, `Immersive Aircraft`, dll.
- [ ] **W6 — Client UI, Jade, Xaero WorldMap, JEI Tabs, Claims & Polish Android (0/37).**
