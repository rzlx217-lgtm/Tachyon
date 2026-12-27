# Rencana modpack Tachyon: fantasi + era mesin

**Diperbarui 27 Desember 2026.** Tahap 0–2 selesai. [Create 6.0.10](create-port.md) dan [Aeronautics 1.3.3](aeronautics-port.md) sedang dikerjakan dalam gelombang W2. [Milestone 18](aeronautics-playtest-followup.md#milestone-18-verification) menghubungkan pembacaan Gimbal dan Navigation Table ke keluaran redstone per muka. Tes fisika dan library Aeronautics lulus. Sensor optik dan laser, konfigurasi Gimbal serta playtest masih terbuka. Uji sentuh dan burner M16 di dunia tetap terbuka. Lihat [rencana All of Create: Aeronautics](all-of-create-aeronautics-plan.md) dan [inventaris 231 mod](all-of-create-aeronautics-mods.csv).

Lihat [milestone 16 mod prioritas](mod-prioritas.md) untuk jalur sihir, eksplorasi, laut dan otomasi di branch `tachyon-mod-prioritas`.

Nama modpack: **Tachyon: Aether & Gears**.

## 1. Tujuan

Modpack milik Tachyon sendiri, jalan di **PC (Windows) dan Android**, bisa dimainkan bersama
lewat LAN/server, berisi:

| Bagian | Mirip dengan | Nama kerja |
|---|---|---|
| Mesin kinetik: poros, gear, proses, logistik, contraption | Create | **Kinetica** |
| Kapal laut, kapal udara, pesawat, kendaraan | Create Aeronautics asli, diunduh dari Modrinth seperti Create | **Create Aeronautics** |
| Sihir: kristal aether, mana, mantra, altar | mod magic (Ars, Botania) | **Arcana** |
| Mesin + sihir: mesin bertenaga mana, mesin pengolah bahan sihir, tempa senjata dewa | addon Create bertema sihir | **Runeforge** (nama kerja) |
| Quest: buku quest per era, tugas, hadiah | FTB Quests | **Chronicles** |
| Struktur, dungeon, pulau langit, loot | YUNG's, When Dungeons Arise | **Lost Realms** |
| Minimap, penampil resep, zoom | Xaero, JEI | mod resmi Horizon, ikut dibundel |

Nama-nama di atas sementara. Nama modpack ditentukan nanti (usulan di bagian 9).

**Benang merah cerita:** *Aether*, energi kristal dari peradaban langit yang runtuh. Pemain mulai
di dunia fantasi abad pertengahan, menemukan mesin jam kuno, membangun mesin uap-aether, lalu
terbang dengan kapal udara ke pulau-pulau langit tempat dungeon dan bos terakhir.

| Era | Isi utama | Mod |
|---|---|---|
| I. Abad Pertengahan | Desa, reruntuhan, sihir dasar, quest awal | Arcana, Lost Realms, Chronicles |
| II. Jam Mekanik | Hand crank, kincir air, poros, gear, millstone | Kinetica |
| III. Uap & Aether | Mesin aether, press, mixer, belt, otomasi, contraption | Kinetica + Arcana |
| IV. Zaman Langit | Kapal udara, pulau langit, dungeon langit, bos | Create Aeronautics, Lost Realms |

## 2. Batas yang harus dipahami dulu

- **Jalur eksekusi.** Port ini menjalankan kode Rust. `horizon-port-pack` menyiapkan data dan sumber daya. `mod-create` dan `mod-aeronautics` menangani mesin, interaksi, simulasi dan tampilan menggunakan API mod native.
- **Aset lokal.** `LICENSE.md` dalam bundle Aeronautics 1.3.3 memisahkan kode MIT dari aset All Rights Reserved milik ketiga namespace. JAR, tekstur, model dan rekaman suara asli tetap di perangkat pemain. Repositori dan paket rilis tidak menyertakannya.
- **Target perilaku.** Untuk Create 6.0.10 dan Aeronautics 1.3.3, cocokkan interaksi, resep, hasil, gerak dan waktu dengan referensi. Catat adaptasi Tachyon serta selisih yang terukur pada [inventaris Aeronautics](aeronautics-registry-1.3.3.md). Mod fantasi asli mengikuti rancangan tersendiri.

## 3. Arsitektur

```
 ┌──────────────────────────────────────────────────────────────┐
 │ Modpack (resep, quest, keseimbangan, progresi antar era)     │
 ├────────────┬────────────┬──────────┬────────────┬────────────┤
 │ Kinetica   │ Runeforge  │ Arcana   │ Chronicles │ Lost Realms│  ← crate Rust + aset kita
 ├────────────┴────────────┴──────────┴────────────┴────────────┤
 │ Tachyon Content Engine (TCE): registry blok/item, perilaku,  │  ← lapisan baru
 │ block entity, render animasi, menu, tipe resep, entity,      │
 │ sinkronisasi multiplayer, simpan/muat                        │
 ├──────────────────────────────────────────────────────────────┤
 │ Horizon (mesin game, di-merge rutin dari upstream)           │
 └──────────────────────────────────────────────────────────────┘
```

- **TCE** adalah crate baru (`crates/tachyon-engine`) dengan titik kait (hook) sesedikit mungkin
  di kode Horizon: dispatch perilaku blok (use, place, break, neighbour, tick), siklus block entity
  (tick, NBT, sync ke klien), render block entity beranimasi, menu/GUI, tipe resep, dan entity.
  Hook ditaruh di file terpisah supaya merge dari upstream (sekitar 700 commit per hari) tetap
  mudah.
- **Blok baru** memakai jalur "content mod" Horizon yang sudah ada untuk mendapat ID state, model,
  dan tabel. TCE menambahkan perilakunya.
- **Setiap mod adalah crate Rust** plus folder aset/data (JSON, model, tekstur, NBT struktur) yang
  dibundel ke resource game saat build. Semua pemain Tachyon punya isi yang sama, jadi tidak ada
  masalah versi mod saat main bersama.
- **Performa HP:** bagian yang berputar digambar dengan instancing (satu draw untuk banyak poros)
  dan jaringan kinetik dihitung per jaringan, bukan per blok per tick (cara Create dan Sodium).

## 4. Tahapan

Ukuran: **S** = 1–2 sesi, **M** = beberapa sesi, **L** = banyak sesi, **XL** = proyek besar
tersendiri. Setiap tahap punya kriteria "selesai" yang bisa diuji.

### Tahap 0: Persiapan (S)
- Memutuskan nama, gaya seni, dan urutan (bagian 9).
- Ruang disk laptop (bagian 6).
- Alur tes di laptop: Tachyon hasil CI + `horizon-ctl` (mode `--offscreen`, screenshot otomatis).
- CI: job Linux murah untuk `cargo check` + unit test di setiap push. Build Windows/APK hanya
  untuk playtest.
- Membundel mod resmi Horizon: **Minimap**, **Recipes** (penampil resep ala JEI), **Zoom**,
  **FPS**, **Keystrokes**.

**Selesai bila:** build Tachyon punya minimap dan penampil resep, dan saya bisa mengambil
screenshot game dari laptop secara otomatis.

### Tahap 1: Tachyon Content Engine (L–XL)
- Registry blok/item milik kita, callback perilaku, block entity (tick, simpan/muat NBT, sync).
- Render block entity beranimasi (bagian berputar), item dengan perilaku, menu/GUI sederhana.
- Tipe resep khusus yang tampil di penampil resep.
- Mod uji "Test Bench": satu blok berputar dan satu mesin ber-GUI.

**Selesai bila:** Test Bench jalan di singleplayer, tersimpan setelah keluar-masuk, dan terlihat
sama di PC dan HP saat LAN.

### Tahap 2: Kinetica I, sistem kinetik (L)
- Poros, cogwheel kecil/besar, gearbox, clutch, gearshift.
- Sumber tenaga: hand crank, kincir air, kincir angin sederhana, motor kreatif.
- Kecepatan (RPM), arah, *stress units* (kapasitas vs beban), kacamata insinyur untuk melihat angka.
- Material: logam baru (pengganti zinc/brass dengan nama sendiri), ore dan worldgen-nya, casing.

**Selesai bila:** jaringan 50+ poros/gear berputar mulus di HP, dan overstress menghentikan
jaringan.

### Tahap 3: Kinetica II, proses dan logistik (XL)
- Millstone, crushing wheel, press, mixer + basin, saw, kipas (cuci/bakar/asap), deployer.
- Belt, depot, funnel, chute, mechanical arm.
- (3b) Fluida: pipa, pompa, tangki.

**Selesai bila:** satu lini produksi otomatis (ore → hancur → cuci → lebur → pelat) berjalan tanpa
pemain.

### Tahap 4: Kinetica III, contraption (XL)
- Mechanical piston, bearing, gantry: kumpulan blok yang bergerak sebagai satu entity, plus
  tabrakan dan pemain yang menumpang di atasnya.
- Mesin pada contraption: bor, gergaji, harvester.

**Selesai bila:** kincir angin besar dari blok bebas berputar, dan lift piston mengangkut pemain.

### Tahap 4b: laut dengan Create (L)
- Perlengkapan selam Create (helm dan tangki udara), mesin yang bekerja di bawah air.
- Pompa dan *hose pulley* untuk menguras atau mengisi air dalam jumlah besar (dipakai di arena
  Kraken, lihat [pembunuh-dewa.md](pembunuh-dewa.md)).

**Selesai bila:** pemain bisa menyelam lama dengan perlengkapan Create, dan hose pulley menguras
satu kolam.

### Tahap 5: Create Aeronautics, kapal laut dan udara (XL, risiko tertinggi)
- Tahap 5 dalam rencana permainan ini berjalan bersama gelombang W2 dalam [rencana port modpack](all-of-create-aeronautics-plan.md). Tahap 4 di [catatan Aeronautics](aeronautics-port.md) merujuk ke pekerjaan GUI dan mekanika lanjutan di dalam port tersebut.
- `mod-aeronautics` memakai `aeronautics-physics` dan Rapier untuk gerak kapal. Implementasi sublevel 6-DOF dikembangkan tanpa menyalin kode Sable atau `sable_rapier`.
- Rakitan blok menjadi satu badan fisik yang mengapung di air (kapal, kapal selam), terbang
  (balon, baling-baling, levitite), atau melaju di darat.
- Pemain berjalan di dek yang bergerak, tabrakan dengan dunia, berlabuh, simpan/muat, dan
  sinkronisasi multiplayer.
- Urutan: kapal laut dulu (daya apung), lalu kapal udara, lalu kendaraan darat.

**Skenario penerimaan tahap permainan.** Kapal kecil dirakit di pantai lalu berlayar, kapal udara terbang ke pulau langit
dan berlabuh, keduanya tersimpan dan termuat ulang, dan pemain kedua lewat LAN bisa ikut menumpang.

### Tahap 6: Arcana, sihir (L)
- Kristal aether (ore, worldgen), mana pemain, tongkat dan mantra (cooldown, biaya mana).
- Altar infus atau enchant baru.

### Tahap 6b: Runeforge, mesin + sihir (L)
- Mod tersendiri yang menggabungkan Kinetica/Create dengan Arcana.
- Mesin yang mengubah putaran jadi mana, dan motor bertenaga mana yang memutar jaringan kinetik.
- Mesin yang mengolah bahan sihir: press, mixer, dan kipas dengan proses sihir.
- Tempa senjata dewa: relik + otoritas ditempa jadi senjata (lihat
  [pembunuh-dewa.md](pembunuh-dewa.md)), dengan aether di tingkat tertinggi.

### Tahap 7: Lost Realms, dunia (M–L)
- Struktur: desa fantasi, reruntuhan, menara penyihir, bengkel mekanik kuno, dungeon.
- Pulau langit untuk Era IV, tabel loot, dan bioma tambahan bila perlu.
- Sebagian besar berupa data (JSON + NBT struktur) yang didukung Horizon.

### Tahap 8: Chronicles, quest (M–L)
- Buku quest dengan bab per era, tugas (dapatkan, craft, bunuh, kunjungi struktur, bangun mesin),
  hadiah, progres per pemain yang tersimpan, dan sinkron saat multiplayer.

### Tahap 9: Mob dan bos fantasi (XL)
- Sistem entity di TCE: mob baru dengan model, animasi, AI, serta bos untuk dungeon dan
  pulau langit.
- Sebelum tahap ini, dungeon memakai mob vanilla yang diberi perlengkapan dan nama khusus.

### Tahap 10: Integrasi dan rilis (M)
- Keseimbangan resep antar era, buku panduan (ala Ponder), performa di HP, rilis Alpha dan Beta.

### Urutan yang saya sarankan

```
0 → 1 → 2 → (8 + 7 versi kecil) = ALPHA 1: bisa dimainkan, ada quest, dunia, mesin dasar
  → 6 → 3 = ALPHA 2: sihir + otomasi
  → 4 → 5 = ALPHA 3: contraption + kapal udara
  → 9 → 10 = BETA
```

Alasan: TCE (Tahap 1) adalah fondasi semua mod. Kinetica dasar paling cepat terasa "seperti
Create". Quest dan struktur kecil membuat Alpha 1 sudah punya alur main. Kapal udara paling
berisiko, jadi dikerjakan setelah contraption terbukti jalan.

## 5. Aset (tekstur, model, suara)

- Untuk Create dan Aeronautics, impor model, tekstur dan efek dari arsip lokal pemain. Jalankan `python tools/check_public_tree.py` untuk memeriksa pohon publik. Periksa tampilan dan suara di dalam game secara terpisah.
- Untuk konten asli Tachyon, buat model JSON yang dapat dibuka di Blockbench dan tekstur 16×16 dengan palet per bahan. Gunakan suara vanilla atau efek orisinal yang sesuai.

## 6. Pengujian

| Di mana | Apa | Kapan |
|---|---|---|
| CI Linux | `cargo check` + unit test (logika jaringan kinetik, resep, quest) | Setiap push, murah |
| CI Windows | Build + snapshot launcher + game masuk dunia + skenario terskrip | Setiap milestone |
| Laptop Anda | Tachyon hasil CI + `horizon-ctl --offscreen`: saya pasang mesin, jalankan N tick, ambil screenshot, lalu periksa | Setiap fitur |
| HP Anda | APK: rasa main, performa (baris "Last session's performance") | Setiap Alpha |

**Laptop:** i3-1115G4 (2 core/4 thread), Intel UHD, RAM 7,8 GB.
- Cukup untuk *menjalankan* dan menguji Tachyon.
- Di laptop 8 GB, jalankan uji pustaka dan pemeriksaan secara bergiliran dengan `-j 1`. Simpan uji geometri dan aset pada instalasi lokal. Gunakan [mode Aeronautics di Tachyon check](aeronautics-port.md#pemeriksaan-aeronautics-opsional-di-github-actions) untuk pemeriksaan cabang dan build native ARM64 tanpa aset.
- Periksa sisa ruang sebelum menyiapkan sumber daya game, build, dunia uji dan tangkapan layar. Angka ruang kosong pada catatan Oktober berlaku saat pengukuran itu.
- Saat tes berjalan, game memakai CPU dan GPU di latar belakang (tanpa mengambil alih layar).
  Sebaiknya Anda tidak sedang main game berat saat itu.

## 7. Biaya CI

- Repo privat mendapat sekitar 2000 menit GitHub Actions per bulan, dan menit Windows dihitung 2×.
  Satu build Windows sekitar 56 menit kuota, satu APK 12–18 menit.
- Strategi: job Linux untuk iterasi harian, build Windows dan APK hanya per milestone.
- Kalau kurang: GitHub Pro (3000 menit/bulan), atau build sebagian di laptop setelah disk lega.

## 8. Risiko

| Risiko | Dampak | Penanganan |
|---|---|---|
| Upstream Horizon sangat aktif | Konflik merge di titik hook | Hook minimal di file terpisah, merge rutin mingguan |
| Fisika kapal udara dan contraption | Bug tabrakan, desync multiplayer | Dikerjakan paling akhir, dengan prototipe dulu |
| Performa HP | FPS turun dengan banyak mesin | Instancing, simulasi per jaringan, batas jumlah |
| Beban seni | Tampilan sederhana | Skrip pixel-art dulu, seniman menyusul |
| Horizon nanti merilis API mod 0.3–0.5 | Duplikasi kerja | TCE dirancang mirip rencana API Horizon, bisa pindah nanti |
| Kuota CI | Iterasi lambat | Job Linux murah, Windows per milestone |

## 9. Keputusan (29 Oktober 2026)

1. **Nama modpack:** *Tachyon: Aether & Gears*. Nama mod: Kinetica (mesin), Aerodyne (kapal
   udara), Arcana (sihir), Chronicles (quest), Lost Realms (struktur).
2. **Seni:** skrip pixel-art dan model JSON dari saya. Bisa diganti seniman kapan saja.
3. **Urutan:** mesin dulu, sesuai saran di bagian 4.
4. **Ruang disk:** belum bisa dikosongkan. Untuk sementara semua tes lewat CI; tes di laptop
   menyusul setelah E: punya minimal 15 GB kosong.

### Keputusan 31 Oktober 2026

1. **Create asli dari Modrinth**, digerakkan mesin Tachyon; Kinetica tetap jadi cadangan offline.
   Karena Tachyon pribadi (hobi, dimainkan bersama teman), kode Create (MIT) dibaca dari source
   resminya (tag `mc1.21.1-6.0.10`) dan diporting ke Rust dengan pemberitahuan lisensinya. Aset Create
   tetap tidak pernah masuk repo atau rilis.
2. **Create didahulukan, termasuk bagian laut dan udara**, karena paling sulit dan paling
   berpengaruh. Urutan baru:

   ```
   Create 2b (perilaku mesin dari kode Create, resep Create) → fluida (3b) → contraption (4)
     → laut dengan Create (4b) → Create Aeronautics (5) → Arcana (6) → Runeforge (6b)
     → cerita Pembunuh Dewa: entity, boss, kartu skill (9)
   ```

3. **Mod baru untuk mesin + sihir** (nama kerja *Runeforge*, Tahap 6b).
4. **Rancangan cerita "Pembunuh Dewa"** ([pembunuh-dewa.md](pembunuh-dewa.md)) memperluas Aether &
   Gears, bukan menggantinya.
5. **Create Aeronautics asli dipakai untuk laut dan udara, dan Aerodyne dihapus.** Aerodyne belum
   dibuat, jadi tidak ada yang hilang. Eureka tidak dipakai, karena butuh Valkyrien Skies (mesin
   fisika lain), resminya hanya sampai Minecraft 1.20.1, dan fiturnya sudah ada di Aeronautics.

### Keputusan 1 November 2026

1. **Kontrol sentuh Android ala Bedrock dari horizon-android** (Tahap A di bawah). Kontrol
   gaya Zalith Launcher yang sekarang membingungkan. Kontrol horizon-android jauh lebih mirip
   Minecraft Bedrock, dan ini penting untuk bermain di HP. Tahap A dikerjakan begitu Create 2b
   selesai, sebelum fluida (3b):

   ```
   Create 2b → kontrol Android ala Bedrock (A) → fluida (3b) → contraption (4) → ...
   ```

2. **GPT 6.1 Sol ikut bekerja** lewat opencode. Ia mengerjakan tugas yang sudah dipisah
   dari antrean sendiri, di cabang sendiri, dan dicek CI. Ia tetap jalan saat batas pemakaian
   Claude habis. Claude meninjau lalu menggabungkan hasilnya.

3. **Ide untuk nanti: auto updater.** Paket update "ramping" (tanpa aset Minecraft dan Create)
   di repo rilis publik terpisah; rilis lengkap tetap private untuk instal pertama. Launcher
   mengecek versi baru dan menawarkan update. Butuh secret `RELEASES_TOKEN` yang dibuat
   pemilik repo. Belum dijadwalkan.

4. **Layar pemuatan bergaya mod loader** untuk Windows dan Android: nama Tachyon, progres
   keseluruhan dan tahap berjalan, memori proses bila tersedia (dibandingkan dengan RAM fisik),
   3–5 pesan terakhir, serta jumlah paket konten yang diterima dan port native yang aktif, dengan
   nama pada layar lebar. Desain navy–cyan milik Tachyon, tanpa menyalin kode atau aset Forge/NeoForge,
   dan disesuaikan untuk HP landscape.
   Pengujian tampilan dan logika menunggu CI.

### Keputusan 12 Desember 2026 — Port Modpack Penuh: All of Create: Aeronautics

1. **Target port seluruh modpack `E:\.Sklauncher\instances\all-of-create-aeronautics` (231 JAR, Minecraft 1.21.1 NeoForge):** peta eksekusi terperinci dicatat pada [all-of-create-aeronautics-plan.md](all-of-create-aeronautics-plan.md) dan inventaris lengkap 231 mod pada [all-of-create-aeronautics-mods.csv](all-of-create-aeronautics-mods.csv).
2. **Pembagian 7 gelombang (W0–W6):**
   - **W0 (67 mod):** performa/JVM/library/menu/shader loader digantikan langsung oleh engine Rust Horizon/Tachyon (termasuk built-in `horizon-discord` & `horizon-friends`).
   - **W1 (23 mod + 6 datapack + 11 Paxi global datapack + 32 resourcepack + 39 file FTB Quests):** carry-over otomatis data/worldgen/resep lewat `horizon-port-pack` + import **33 chapter quest & 3 reward tables** ke `horizon-quests`.
   - **W2 (7 mod)** mencakup penyelesaian `Create 6.0.10`, Tahap 4 `Create Aeronautics 1.3.3`, stabilisasi API sublevel 6-DOF clean-room di `aeronautics-physics` sebagai pengganti `Sable 2.0.6`, serta API bersama `Curios` dan `GeckoLib 4`.
   - **W3–W6 (134 mod):** port bertahap ekosistem Aeronautics/sublevel (`W3`, 19 mod), addon Create dekor/makanan tinggi-data (`W4b`, 17 mod), addon Create mekanik/listrik/minyak/logistik/kereta (`W4a`, 48 mod), konten non-Create (`W5`, 13 mod: `Quark`, `Supplementaries`, `Farmer's Delight`, `Backpacked`, `Immersive Aircraft`, dll.), serta UI/HUD/Map/Claims/QoL (`W6`, 37 mod).
3. **Kepatuhan lisensi (local-by-default & clean-room):** semua JAR, aset ARR (`52` mod + `34 MB` `snassets` + `Aoc_Core`), dan mod non-commercial hanya diproses lokal di perangkat pemain; kode PolyForm Shield (`sable-neoforge-1.21.1-2.0.6.jar` & `sodium-neoforge-0.8.13+mc1.21.1.jar`) tidak disalin ke repositori.

### Tahap A: kontrol sentuh ala Bedrock di Android (M–L)

**Sumber:**
- Repo [Vasysik/horizon-android](https://github.com/Vasysik/horizon-android), cabang `android`.
- Ini fork Horizon berlisensi MIT. Pemberitahuannya masuk `THIRD_PARTY_NOTICES.md`.
- Fork itu 178 commit di depan Horizon tetapi 1630 commit di belakang. Karena itu kodenya
  **diporting**, bukan di-merge.

**Yang diambil:**
- `crates/horizon-client-render/src/touch.rs` dan `touch/{layout,custom,editor}.rs`;
- `crates/horizon-client/src/touch_ui.rs`;
- tata letak `packaging/android/bedrock-controls.json`.

**Isinya:**
- empat skema: joystick atau D-pad, masing-masing dengan bidik ketuk atau crosshair;
- aturan sentuh Bedrock:
  - ketuk untuk menaruh atau memakai;
  - tahan untuk menghancurkan;
  - barang seperti perahu, telur spawn, dan ember langsung dipakai dengan ketukan;
  - crosshair untuk busur dan barang lempar;
- editor tata letak dan tombol buatan sendiri.

**Tekstur tombol:**
- horizon-android mengunduhnya dari repo contoh resmi Mojang saat pertama dijalankan.
- Tachyon memakai cara yang sama: tekstur itu tidak masuk repo atau rilis, sama seperti aset
  Create.

**Langkah:**
1. Bandingkan kode sentuh horizon-android dengan `crates/horizon-client/src/controls*`
   (gaya Zalith) dan jalur input Tachyon sekarang.
2. Porting modul sentuhnya ke API Horizon terbaru.
3. Jadikan skema Bedrock bawaan. Tata letak Zalith tetap bisa dipilih di pengaturan bagi
   yang sudah terbiasa.
4. Uji di emulator CI (`tachyon-smoke`): joystick menggerakkan pemain, ketuk menaruh
   blok, dan tahan menghancurkan blok. Setelah itu dicoba di HP.

## 10. Kemajuan

### Aeronautics pada 26 Desember 2026

- **Cakupan** [Inventaris 1.3.3](aeronautics-registry-1.3.3.md) mencatat 141 blok, 139 item, 42 tipe entitas blok dan 6 tipe entitas. Audit efek suara mencatat 102 sampel di arsip lokal. Jumlah tersebut mengukur isi referensi. Setiap perilaku masih memerlukan bukti tersendiri.
- **Milestone 2 (`da0b7e4fb5`).** Pewarnaan Symmetric Sail berjalan di darat dan kapal. Importer v19 memulihkan loot putih untuk semua warna. Empat pustaka mencatat 3.232 lulus dan dua diabaikan. Dua puluh uji importer, geometri dan bentuk lulus terpisah. Uji pemain masih mencakup hasil penambangan, Pick Block dan inventaris lama.
- **Milestone 3.** Akumulator menyimpan muatan dan fase saat kapal dimuat ulang lalu mendarat. Bearing giroskop mengoreksi arah di kapal dan dapat dikunci dengan redstone. Empat pustaka mencatat 3.240 lulus dan dua diabaikan.
- **Milestone 4.** Importer v21 memulihkan 124 berkas resep, termasuk 26 resep Create dan pewarnaan Portable Engine. Levitite Blend dan embernya, kacamata, item melayang, konversi cakram serta kebocoran balon sudah memiliki jalur Rust. Empat pustaka mencatat 3.247 lulus dan dua diabaikan. Uji importer dan geometri lokal lulus 22/22. Pada revisi ini, importer baru menyiapkan metadata jukebox.
- **Milestone 5 (`68f336cbc6`, `45aaa6a33f`).** Importer v22 memulihkan Cloud Skipper dari bundle lokal. Levitite Blend memengaruhi gerak pemain dan mob. Wheel Mount menerima empat jenis ban dan enam roda pengganti, menyimpan satu item dan membaca kemudi serta rem per roda. Uji lokal importer dan geometri lulus 23/23, fisika 143 lulus dan satu diabaikan. [Pemeriksaan cabang](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51899969320) pada `7c69daab59` lulus 3.255 uji di empat pustaka dengan dua diabaikan. Uji terpisah, pemeriksaan desktop dan Android serta build native ARM64 lulus.
- **Milestone 6 (`89a7703c75`).** Sumber Levitite Blend dapat menghasilkan dua jenis kristal. Uji pertumbuhan, pembongkaran cetakan dan penyimpanan di batas chunk sebelum memakai hasilnya dalam quest. Kontak bilah kapal memeriksa beberapa sudut per tick. Saat pemain memasang layar, pemeriksaan ruang hanya mencakup sudut pemasangan.
- **Directional Gearshift (`2c73035c81`).** Dua terminal memilih penerusan, pembalikan atau pemutusan putaran. [Uji langsung](aeronautics-playtest-followup.md#crystals-rotors-and-gearshift) mencakup darat, kapal, perubahan arah dan pendaratan. Rasio Analog Transmission masih terbuka.
- **Milestone 7 (`fae944f0d1`, `224c9af87f`).** Importer v23 memulihkan tekstur kilau kedua kristal dari arsip lokal. Kepala bor kapal menyimpan posisi dudukan, kecepatan dan sudut. [Uji gerak dan inventaris](aeronautics-playtest-followup.md#levitite-and-borehead-checks) mencakup dua kepala bor pada satu bidang, roda cadangan dan peti penuh. Untuk quest penambangan, cocokkan jumlah hasil tambang sebelum dan sesudah muat ulang.
- **Uji Android 13.** [Z2352N dengan build `7c69daab59`](aeronautics-playtest-followup.md#android-13-device-check) berhasil mengimpor bundle dan Create dari cache lokal serta menuang Levitite Blend di dunia Creative. Symmetric Sail putih berhasil diwarnai merah. Panah pratinjau menutupi blok. Suara dinonaktifkan. Ulangi dengan hasil mixing, pengisian kembali, audio dan klien LAN.
- **Milestone 8 dan 9.** [Receiver dan interaksi](aeronautics-port.md#milestone-8--receiver-dan-interaksi) mencakup dua Linked Receiver, animasi kepala bor, panduan pemasangan dekat bidikan, bingkai ValueBox, slider dan Honey Glue. [Kursi kapal](aeronautics-port.md#milestone-9--kursi-dan-bidikan-kapal) mempertahankan reservasi saat perakitan ulang. Uji posisi mata dan hak kemudi dengan penumpang kedua sebelum mengandalkan kursi untuk quest.
- **Milestone 10 dan 11.** [Bentuk auger dan sembilan efek suara](aeronautics-port.md#milestone-10--efek-suara-dan-bentuk-auger) diikuti [tuas Physics Assembler dan panel jarak receiver darat](aeronautics-port.md#milestone-11--tuas-dan-pengaturan-jarak). Untuk quest sinyal, uji penyimpanan rentang dan perubahan daya setelah muat ulang. Periksa suara dengan dua pemain.
- **Milestone 15.** [Receiver kapal, auger dan burner darat](aeronautics-port.md#milestone-15--receiver-kapal-auger-dan-burner-darat) sudah mempunyai jalur Rust dan uji lokal. ValueBox menangani nilai lama di luar rel dan interval Shift terakhir. [Uji build yang sesuai](aeronautics-playtest-followup.md#milestone-15-verification) masih diperlukan untuk tampilan, suara dan interaksi. Tunda quest pemindahan item lewat auger sampai aliran item tersedia dan teruji.
- **Milestone 14.** [Orientasi sensor dan bentuk lensa](aeronautics-port.md#milestone-14--orientasi-sensor-dan-bentuk-lensa) mencakup 48 varian Optical Sensor dan Laser Sensor. Pembacaan sinar dan sinyal keluaran masih terbuka.
- **Milestone 13.** [Panah di sekitar bidikan, resep optik dan suara burner](aeronautics-port.md#milestone-13--bidikan-resep-optik-dan-suara-burner) lulus 3.327 tes pustaka dan 29 tes importer serta geometri. Periksa ulang jarak ikon dari tanda bidik pada build baru.
- **Milestone 12.** [Receiver kapal dan sambungan auger](aeronautics-port.md#milestone-12--receiver-kapal-dan-sambungan-auger) lulus 329 tes Aeronautics. [Playtest laptop](aeronautics-playtest-followup.md#windows-laptop) pada `2cba96dfa0` mengonfirmasi panah, kedua bearing, slider, kursi darat dan penyatuan lem. Bidikan tuas perlu diperiksa ulang pada importer v26.
- **Kendaraan di W2.** Uji satu slot Wheel Mount saat dirakit, dimuat ulang, didaratkan dan dihancurkan. Periksa inventaris penuh dan dua pemain bersamaan. Transfer item, cairan dan energi melalui Docking Connector memerlukan rangkaian uji tersendiri.
- **Fokus playtest** Periksa bingkai dan slider Create, panduan pemasangan, kursi di darat dan di kapal, bentuk tabrakan, layar pada rotor, penyatuan Honey Glue, efek suara dan tuas perakitan Android. [Daftar uji](aeronautics-playtest-followup.md#playtest-on-26-december-2026) memisahkan observasi perangkat serta LAN dari hasil uji kode.
- **Kelanjutan W2.** Ikuti [urutan kerja per registrasi](aeronautics-registry-1.3.3.md#urutan-kerja-yang-disarankan) untuk cairan dan perlengkapan, rotor dan gaya, jaringan sinyal, mesin, sambungan serta kendaraan darat. Uji simpanan lama, perakitan serta klien yang baru bergabung. Sebelum memasukkan resep ke quest atau addon W3, buat satu ember dari dua proses mixing berpemanas dan selesaikan kedua resep perakitan bertahap di mesin. Periksa bahan terpakai, hasil acak dan kelanjutan progres setelah muat ulang.

### Riwayat tahap sebelumnya

- **29 Oktober 2026, Tahap 0 selesai.**
  - Mod resmi Horizon sudah tertanam di Tachyon: Minimap, Recipes, Zoom, Coordinates HUD,
    FPS Counter, dan Keystrokes. FPS dan Keystrokes mati secara bawaan.
  - CI Linux menjalankan tes. CI Windows mengendalikan game lewat control socket dan mengambil
    screenshot (`.github/tachyon/scene.py`).
- **29 Oktober 2026, Tahap 1–2 dimulai.**
  - Konten bawaan (`tachyon/content`) selalu aktif dan ikut terpasang di Windows maupun APK.
  - Kinetica 0.1 berisi Shaft, Cogwheel, Large Cogwheel, Gearbox, Ferrostone Casing,
    Creative Motor, dan Ferrostone Alloy, lengkap dengan resep dan nama Inggris/Indonesia.
  - Bagian-bagian itu berputar sesuai aturan Create, dan kecepatannya dikirim server ke pemain
    (juga lewat LAN). Melihat sebuah bagian menampilkan RPM-nya.
  - Kecepatan motor diatur dengan klik kanan dan disimpan di dunia.
  - Cara kerjanya dijelaskan di [tce.md](tce.md).
- **29 Oktober 2026, Kinetica 0.2.**
  - Diverifikasi di CI Windows: blok Kinetica termuat, roda gigi berputar, dan HUD menampilkan RPM.
  - Ditambahkan:
    - engkol tangan;
    - kopling dan pemindah gigi (dikendalikan redstone);
    - kincir air (digerakkan aliran air);
    - kincir angin (butuh langit terbuka, lebih cepat di tempat tinggi);
    - Kacamata Insinyur (RPM hanya tampil saat kacamata dipakai atau dipegang);
    - timah (bijih, mentah, batangan, butiran, balok) yang muncul di dunia di tempat yang sama dengan
      tembaga, dan perunggu dari 3 tembaga + 1 timah.
- **29 Oktober 2026, Alpha 1 dimulai: Lost Realms 0.1.**
  - Struktur pertama, *Bengkel Terbengkalai* (`lost_realms:workshop_ruin`), berupa reruntuhan 7×5×7
    dengan mesin Kinetica, meja kerja, dan peti loot (alloy, poros, roda gigi, timah, kadang Kacamata
    Insinyur).
  - Muncul di hutan, taiga, rimba, bukit, sabana, dan dataran, rata-rata satu tiap 28 chunk.
  - Template NBT-nya ditulis oleh `tachyon/art/lost_realms.py`.
- **29 Oktober 2026, Chronicles 0.1 (buku quest).**
  - Ada 10 quest dalam dua bab, *Era Mesin* dan *Logam*. Buku dibuka dengan tombol J.
  - Progres disimpan oleh server per pemain, dan hadiahnya diberikan oleh server (aman untuk LAN).
- **30 Oktober 2026, Lost Realms 0.2 dan Chronicles 0.2.**
  - Struktur kedua, *Menara Pengawas Runtuh* (`lost_realms:watchtower`): menara batu 5×5 setinggi 12
    blok, sisi timurnya runtuh, tangga sampai atap, peti loot di atas (panah, besi, timah, peta,
    teropong). Muncul di dataran, padang, sabana, hutan, taiga, dan bukit berangin.
  - Quest punya dua jenis tugas baru: mesin yang berputar di dekat pemain (`turning`) dan menemukan
    struktur (`find`).
  - Ada 14 quest dalam tiga bab. Bab baru *Dunia yang Hilang* berisi quest menemukan bengkel dan
    menara; *Era Mesin* mendapat *Bergerak* (16 RPM) dan *Kecepatan Penuh* (128 RPM).
- **30 Oktober 2026, Kinetica 0.3: stress dan batu gilingan.**
  - Tahap 2 lengkap: setiap jaringan punya beban dan kapasitas (stress units), dan jaringan yang
    kelebihan beban berhenti. Kacamata menampilkan "beban / kapasitas SU".
  - Mesin pertama yang memakai tenaga: *Batu Gilingan*. Ia menggiling gandum jadi tepung (dipanggang
    jadi roti), batu bulat jadi kerikil, kerikil jadi pasir, tulang jadi bubuk tulang, tebu jadi gula,
    dan bunga jadi dua kali lipat pewarna. Ada 30 resep.
  - Quest baru *Roti Harian* (pegang 4 tepung), sehingga total ada 15 quest.
- **30 Oktober 2026, perbaikan dari pemain.**
  - Motor kreatif tidak lagi berlubang di dasarnya. Templatenya kini end portal frame (setinggi 13
    piksel), dan modelnya diberi pelat penutup lantai.
  - Ujung poros pada casing (gearbox, kopling, pemindah gigi) dibuat sedikit menonjol dari permukaan
    casing, sehingga tidak lagi berkedip (z-fighting).
  - Android:
    - Bawaan 60 FPS di dalam dunia dan 30 di menu (mode baterai), bukan 120. Main lama di 120 FPS
      membuat HP panas lalu melambat.
    - Batas FPS turun ke 45 saat HP berstatus panas *moderate*, dan ke 30 saat *severe* ke atas.
    - Baris performa kini mencatat memori, suhu, FPS awal, dan lama bermain.
- **30 Oktober 2026, Kinetica 0.4: Kinetica II bagian 1 (press, depot, bijih hancur, hopper).**
  - Blok baru:
    - *Depot*: nampan untuk satu tumpukan.
    - *Mesin Press*: menempa isi depot di bawahnya. Batangan jadi lembaran besi, tembaga, emas,
      perunggu, atau timah, dan tebu jadi kertas.
  - Batu gilingan kini menggiling bijih mentah jadi bijih hancur (kadang lebih satu), yang dilebur
    jadi batangan.
  - Hopper vanilla bisa mengisi dan mengosongkan batu gilingan serta depot, sehingga lini
    "hopper → depot + press → hopper" berjalan tanpa pemain.
  - Quest baru *Bijih Hancur* dan *Logam Tempa*, sehingga total ada 17 quest. Penampil resep
    mendapat tab mesin press.
- **30 Oktober 2026, Kinetica 0.5: mesin pengaduk dan baskom.**
  - *Baskom* menampung bahan.
  - *Mesin Pengaduk* di atasnya (langsung, atau dua blok di atasnya seperti Create) mengaduk bahan
    jadi paduan ferrostone, perunggu, bubuk beton, dan lainnya (25 resep).
  - Press kini juga bekerja dua blok di atas depot.
  - Quest baru *Diaduk Rata*, sehingga total ada 18 quest.
  - Semua blok dan barang mod ada di tab kreatif "Tachyon", jadi tidak perlu lagi memakai perintah
    `/give`.
  - Android: blur latar menu kini mati secara bawaan, karena membuka menu jeda membuat HP lag.
- **30 Oktober 2026, Kinetica 0.6: kipas terselubung.**
  - Angin kipas mendorong barang. Lewat air, angin mencuci barang (4 bijih hancur jadi 40 butiran
    besi); lewat api atau campfire mengasapi; lewat lava melebur. Barang di depot dalam aliran angin
    ikut diolah.
  - Item baru *Baling-Baling* untuk resep kipas.
  - Quest baru *Angin Segar*, sehingga total ada 19 quest.
  - Lini bijih → hancur → cuci → lebur → lembaran kini bisa dibuat. Yang masih kurang tinggal belt
    supaya lini itu sepenuhnya tanpa pemain.
- **30 Oktober 2026, Kinetica 0.7: sabuk mekanis dan corong.**
  - Sabuk membawa barang di atasnya. Segmen yang berjajar berputar bersama dari poros di sampingnya.
  - Corong memasukkan barang ke peti, tungku, atau mesin. Bila diklik, corong berganti mengeluarkan
    isi wadah ke sabuk.
  - Quest baru *Ban Berjalan*, sehingga total ada 20 quest.
- **31 Oktober 2026, Create dari Modrinth (tahap 1 dan 2a, belum dicek CI).**
  - Keputusan pengguna: Create asli diunduh dari Modrinth di perangkat pemain, lalu mesin Kinetica
    menggerakkan blok `create:*`. Kinetica tetap ada sebagai cadangan offline. Hanya untuk Tachyon,
    tidak diusulkan ke Horizon.
  - Lisensi Create: hanya `assets/` (tekstur, model, suara) yang All Rights Reserved; kode dan
    `data/` MIT. Repo dan rilis Tachyon tidak pernah memuat aset Create.
  - Tahap 1 (`tachyon/fetch.rs`): tombol "Get Create" di launcher desktop (halaman Installations)
    dan Android (baris 05). Pemain ditanya dulu ("about 19 MB, Download?").
  - File diambil dari CDN Modrinth berdasarkan SHA-512 yang dikunci, ditolak bila hash berbeda, dan
    disimpan di `cache` untuk dipakai offline.
  - Hanya `assets/create/`, `data/create/`, `data/c/`, `data/minecraft/`, dan metadata yang diambil
    dari jar (kodenya tidak), lalu diporting dengan importer yang sudah ada. CI memakai jalur yang
    sama (`TACHYON_FETCH=create`).
  - Tahap 2a (`tachyon/create_port.rs` dan `create_part` di TCE):
    - template yang sesuai bentuk untuk blok kinetik Create;
    - poros dan roda gigi keluar dari mesh chunk, lalu digambar berputar oleh mesin dengan model
      parsial Create sendiri (shaft_half, cogwheel, millstone/inner, press head, mixer head/pole,
      propeller);
    - kacamata memakai nama blok Create.
  - Berikutnya (2b): resep Create (`create:milling`, `pressing`, `mixing`, `splashing`) untuk
    mesinnya, sabuk Create (belt connector), dan kincir air (model OBJ).
- **26–28 November 2026, integrasi `mod-create`, GUI kustom Create Wave 1–2, dan audit jujur Create Aeronautics (`88da585519`..`586c9dda2a`).**
  - **Create (`mod-create` + `create-kinetics`):** integrasi native penuh menggantikan jalur mesin awal dengan staging aset runtime dari JAR pemain (`88da585519`, `2cd90abf3f`); GUI kustom desktop & sentuh Android ditambahkan untuk Sequenced Gearshift, List/Attribute Filter, Clipboard (`c7de8bd59e`), serta Wave 2 + mode rotasi Mechanical/Windmill Bearing (`f866ca7f2a`, `4b58c21930`); panel ValueBox (termasuk slider kecepatan Creative Motor dan mode Bearing) kini memakai sprite asli `create:gui/value_settings` & `create:gui/icons`. Detail terbaru di [create-port.md](create-port.md).
  - **Create Aeronautics (`aeronautics-physics` + `mod-aeronautics`, progres jujur ~24%):**
    - Staging aset runtime v4 (`aeronautics_port.rs`, `05a264de5f`) memperbaiki bentrok namespace `create` lintas-mod sehingga `Physics Assembler`, `Honey Glue`, `Steering Wheel`, dll. termuat bersama `mod-create` dalam satu tab kreatif `"Create Aeronautics"` (`4b58c21930`); deadlock `/aero land` diperbaiki.
    - Render kendaraan 6-DOF sudah diganti dari kotak warna placeholder ke model blok & ban `offroad:*_tire` bertekstur asli (`game.rs:aeronautics_vessel_geometry`, `586c9dda2a`); kamera pilot tidak lagi terkunci, kursi `create:*_seat`/`simulated:*_seat` didukung (`Shift` turun), dan HUD pilot dirapikan.
    - **Audit penuh vs JAR asli 1.3.2 (905 kelas Java)** mencatat kekurangan besar yang menjadi fokus kerja berikutnya: collision entity masih top-deck only (belum OBB penuh seperti `mod-create/src/solid/`), collision kapal ke dunia masih 1-titik tanpa impuls/torsi, bug transformasi `wheels.rs:56`, `glued_boxes` Honey Glue belum dipakai `assemble_from_world` + 0% visual lem, serta belum ada animasi baling-baling/roda & simulasi Kinetik Create onboard.
    - **Dokumen handoff lengkap & tahapan kerja (Tahap 1–4)** ditulis khusus untuk kesinambungan antar-agen di [aeronautics-port.md](aeronautics-port.md).
