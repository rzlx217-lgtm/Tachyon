# Port Create: catatan dari source Create

> **Pembaruan 12 Desember 2026 (`leanwrldd/Create-Horizon` `origin/develop` `5dff5d42d7`, versi `0.1.6`):**
> Port Create (`crates/mod-create` + `tachyon/content/_create_decl`) telah diperbarui penuh ke rilis **243/243 (100%)** deklarasi blok & item Create `6.0.10`: kereta & stasiun penuh (`trains`, `station_screen`, `schedule_screen`, navigasi kurva), minecart contraptions (`cart_assembler`, `controller_rail`, `minecart_anchor`, kontrapsi gerobak), tekstur GUI asli Create (`import_gui` 19 sheet di `create_horizon_stage.rs` + stempel `.tachyon-create-horizon-v3`), soundscape mesin & kereta (`ui_sounds`, `train_sounds`), Ponder (tersisa 5 skip + data stasiun/board & 11 varian kayu water wheel `wheel_woods`), efek Blaze Burner (`flame_sprites`), `AssemblyOperator` penempatan 2 blok di atas depot/basin/sabuk, oksidasi tembaga (`copper_weathering`), serta `ValueBox` Android touch sticky bar di atas sprite `value_settings.png`. Tes `machines::trains::tests::a_tree_survives_the_tag` yang sebelumnya gagal pre-existing juga sudah diperbaiki di upstream.

Catatan untuk Tahap 2b dan seterusnya. Isinya membandingkan perilaku Create dengan mesin Tachyon,
diambil dari kode Create sendiri. Rencana besarnya ada di [rencana-modpack.md](rencana-modpack.md) dan peta modpack penuh di [all-of-create-aeronautics-plan.md](all-of-create-aeronautics-plan.md).

## Sumber dan lisensi

- Source yang dibaca: tag `mc1.21.1-6.0.10` di `github.com/Creators-of-Create/Create`. Tag ini sama
  dengan jar yang diunduh dari Modrinth (`create-1.21.1-6.0.10.jar`).
- Salinan lokal ada di `E:/Experiment/_work/create-src`, hanya `src/main/java` dan `LICENSE.md`.
  Salinan itu tidak masuk repo.
- Kode Create berlisensi MIT. Saat kode yang diporting dari Create masuk repo, tambahkan
  pemberitahuan MIT Create ke `THIRD_PARTY_NOTICES.md` dan sebut asalnya di kepala file Rust-nya.
- Aset Create (`src/main/resources/assets/`) berlisensi All Rights Reserved. Aset itu hanya diambil
  dari Modrinth di perangkat pemain dan tidak pernah masuk repo atau rilis.

## Visual placement helper, 21 Desember 2026

- API `WorldDrawContext::block_previews` baru mengambil model blockstate dari resource pack aktif, memakai seed posisi vanilla, UV atlas dan warna bayangan/tint model. Skala terpusat pada blok dan alpha mengenai semua muka. Pengiriman beberapa model bersifat atomik dan menerima tekstur translucent.
- Cogwheel, Large Cogwheel dan Shaft mempertahankan bentuk putih khusus PlacementHelper Create berupa pole/gear, dengan sumbu yang sama seperti penempatan server dan outline terang. Bentuk ini memang bukan model blok penuh. Preview Sail menggunakan model blockstate aktif dengan `facing` yang sesuai. Model sail berwarna sudah memuat bingkai dan kanvas, sedangkan `sail_frame` dipakai saat hanya bingkai dipegang. Jalur model tunggal mencegah bingkai tergambar dua kali.
- Ketika model Sail baked tidak tersedia, preview memakai quad manual dengan sprite bingkai dan kanvas dari atlas.

### Indikator arah di crosshair

Sail, Cogwheel, Large Cogwheel dan Shaft memakai satu penghitung animasi. Arah dihitung dari pusat blok target dalam ruang tampilan kamera, termasuk gerak kamera. Saat indikator muncul atau memudar, arahnya mengikuti target. Setelah 10 tick, HUD menampilkan sudut sebelumnya sebelum setiap langkah peredaman sebesar seperempat jarak sudut terpendek. Untuk selisih tepat 180 derajat, putaran dimulai ke kiri sesuai Catnip `AngleHelper`.

Mode bawaan `TEXTURE` mengikuti `PlacementClient` di Ponder 1.0.82 yang dibundel Create 6.0.10. HUD memilih satu dari 16 frame vertikal, dengan sudut dibulatkan ke kelipatan 22,5 derajat. Gambar berukuran 18 x 18 piksel GUI dan berada di tengah crosshair. Alpha adalah kuadrat progres animasi. Jika sprite hilang, proporsinya salah atau HUD menolak draw, segitiga prosedural tetap menjadi fallback.

Importer mengambil `assets/ponder/textures/gui/placement_indicator.png` dari JAR Ponder pemain dan menambahkannya sebagai `create:gui/ponder/placement_indicator`. Pada instalasi berstempel `.tachyon-create-horizon-v4`, hanya berkas indikator yang hilang yang dilengkapi dari JAR Create lokal. Tekstur kustom tetap dipertahankan dan instalasi tanpa JAR tetap dapat dibuka. Aset Create maupun Ponder tidak ditambahkan ke repo.

Tes importer menggunakan JAR Create 6.0.10 memastikan `HudAtlas` membaca tekstur utuh sebesar 16 x 256 piksel. Tes lain memeriksa arah frame, ambang pembulatan, ukuran, alpha, fallback, gerak kamera serta transformasi, alpha dan kapasitas batch preview. Belum ada perbandingan render atau screenshot. Game, LAN dan Android tidak dijalankan.

## Yang sudah sama

- Aturan putaran (`RotationPropagator`):
  - poros ke poros;
  - roda gigi kecil bersebelahan berbalik arah (-1);
  - roda gigi besar ke kecil secara diagonal (-2 dan -0,5);
  - dua roda gigi besar bersudut siku;
  - roda gigi bercasing andesite dan brass memakai aturan persinggungan gigi yang sama;
  - arah sisi gearbox.
- Batas kecepatan 256 RPM.
- Beban per RPM:
  - millstone 4;
  - press 8;
  - mixer 4;
  - kipas 2.
- Engkol tangan: 32 RPM selama 10 tick setelah dipakai, kapasitas 8 per RPM.
- Kecepatan sabuk: RPM / 480 blok per tick.
- Kipas mengolah barang setelah 150 tick.

## Yang berbeda

| Bagian | Create | Tachyon sekarang |
|---|---|---|
| Roda gigi bercasing | Andesite/brass, kecil/besar: casing diam, gigi tetap bertaut. Koneksi poros mengikuti `top_shaft` dan `bottom_shaft`, keduanya `false` secara default. | Keempat blok memakai aturan roda gigi yang sama; casing impor diam, model shaftless berputar. Kedua ujung poros selalu tertutup karena template hanya punya `axis`. |
| Motor kreatif | Kapasitas 16384 per RPM | 16384 rata, tidak tergantung RPM |
| Kincir air | 8 RPM dikali arah aliran di sekitarnya: skor aliran dibatasi -1..1, jadi bisa berbalik. Kapasitas 32 per RPM. Lava juga bisa. | 8 RPM, kapasitas 16 per RPM |
| Kincir air besar | Skor aliran dari 12 titik tepi, dibatasi -1..1; 4 RPM, kapasitas 128 per RPM. Bidang 3×3 diisi `water_wheel_structure`. | Pemungutan suara dan angka sama; model Create berputar sepanjang `axis`. Blok penyangga 3×3 belum dipasang. |
| Kincir angin | Bearing + layar: RPM = jumlah layar / 8, dibatasi 1..16. Kapasitas 512 per RPM. Butuh contraption. | Blok tunggal, kapasitas 32 per RPM |
| Speedometer dan stressometer | Meneruskan putaran lewat kedua ujung poros, tanpa beban. Kacamata membaca RPM mutlak atau persentase beban dan sisa kapasitas. Orientasi memakai `facing` dan `axis_along_first`, dengan bentuk `GaugeShaper`. | Putaran dan pembacaan memakai jaringan yang sama, tanpa beban atau kapasitas sumber. Satu orientasi bawaan per sumbu X/Y/Z, casing Create tetap, tumbukan blok penuh; kepala dan jarum belum digambar. |
| Millstone | Kerja per tick = `clamp(int(abs(RPM)/16), 1, 512)`, bilangan bulat dan minimal 1. Lama per resep (`processing_time`). Berhenti bila satu dari 9 slot hasil penuh. | `RPM/16` pecahan; berhenti bila hasil lebih dari 9 tumpukan |
| Press | Satu siklus 240; tiap tick maju `lerp(clamp(abs(RPM)/512, 0, 1), 1, 60)`; menekan di tengah siklus. Satu barang per tekanan (`bulkPressing` mati). Mengerjakan barang yang tergeletak di blok tepat di bawahnya, sabuk/depot dua blok di bawah, dan baskom dua blok di bawah (*compacting*). | Depot satu atau dua blok di bawah; belum ada barang tergeletak dan compacting |
| Mixer | Kepala turun 20 tick (kurva kosinus). Mengaduk `max(log2(int(512/abs(RPM))) * ceil(t/100*15) + 1, 1)` tick, dengan `t` = `processing_time` resep. Naik 20 tick. Juga mengerjakan resep crafting shapeless vanilla. Ada syarat panas (blaze burner) dan fluida. | Waktu seperti Create; mixing dan compacting item-only menguji panas di bawah baskom. Fluida dan crafting shapeless belum. |
| Blaze burner | Fuel tungku menyalakan blaze; di bawah 125 tick meredup. Blaze cake memberi 3200 tick seething, lalu 5000 tick fuel normal. `heated` juga menerima fading. | Fuel tungku/tag dan hitung mundur seperti Create; `heated` sengaja membutuhkan kindled atau seething. Model sangkar saja; cahaya masih mengikuti template anchor. |
| Kipas | Jangkauan `lerp(min(abs(RPM)/256, 1), 3, 20)`. Waktu olah `150 * ((jumlah-1)/16 + 1) + 1`, jadi tumpukan besar lebih lama. RPM negatif menghisap. | Jangkauan `clamp(RPM*20/256, 3, 20)`; waktu tetap 150 |
| Corong | Mengeluarkan tiap 8 tick. Andesite: sampai satu tumpukan (64). Brass: sejumlah filternya. | 16 barang tiap 8 tick |
| Sabuk | Dipasang dengan item *belt connector* di antara dua poros, panjang maksimal 20 | Satu blok per segmen |
| Chute biasa | Satu tumpukan; gravitasi -0,2 blok per tick tanpa kipas. Mengambil sampai 16 dari inventaris; keluaran buntu menahan barang di tengah. Bisa mengalir turun atau naik melalui cabang chute. | Gerak, transfer ujung, hopper/corong, ejeksi, penyimpanan, dan model statis sudah dipasang. Bentuk tabrakan dan beberapa aturan aliran serta interaksi masih berbeda; lihat catatan chute di bawah. |
| Corong | Cooldown bawaan 8 tick per corong. Ekstraktor andesite: satu barang; brass: jumlah filter (bawaan 64). | Sampai 64 barang pada tick dunia kelipatan 8, hanya bila mulut kosong; belum ada filter brass. |
| Sabuk | Dipasang dengan item *belt connector* di antara dua poros, panjang maksimal 20; menahan barang di ujung tersumbat atau saat pemasukan ditolak. | Satu blok per segmen, membawa barang tergeletak biasa. Tumbukan blok bisa menahan barang; penolakan corong tidak menahan barang. |

## Resep Create

Jumlah resep per jenis di jar 6.0.10:

| Jenis | Jumlah |
|---|---|
| `create:milling` | 246 |
| `create:crushing` | 211 |
| `create:deploying` | 167 |
| `create:splashing` | 52 |
| `create:pressing` | 43 |
| `create:cutting` | 32 |
| `create:haunting` | 22 |
| `create:filling` | 19 |
| `create:mixing` | 14 |
| `create:compacting` | 7 |

Ada juga beberapa resep lain: emptying, item_application, sequenced_assembly, dan mechanical_crafting.

**Format:**
- `ingredients`: `{"item": ...}` atau `{"tag": ...}`, plus fluida `{"type": "neoforge:single", "fluid", "amount"}`.
- `results`: `{"id", "count", "chance"}`, atau fluida `{"id", "amount"}`.
- `processing_time` (opsional).
- `heat_requirement`: `heated` atau `superheated`.
- `neoforge:conditions`: biasanya `not tag_empty`, artinya resep dilewati bila tag-nya kosong.

**Rencana pemakaian:**
- Porter Horizon menyimpan resep berjenis khusus apa adanya di `horizon-mods/create/data/create/recipe/<jenis>/`.
  Resep yang hasilnya bukan item terdaftar dipindah ke `outside/`.
- Mesin `create:*` memakai resep Create. Mesin Kinetica tetap memakai resep Kinetica.
- Tag dibaca dari tag item game.
- Resep yang memakai fluida dilewati sampai fluida ada (Tahap 3b).

## Urutan kerja 2b

**Kemajuan (2 November 2026):**
- **Langkah 1 selesai:** `tachyon_engine/create_recipes.rs` membaca milling, crushing, pressing, splashing,
  haunting, mixing, dan compacting.
  - Mesin `create:*` mendahulukan resep Create, mesin Kinetica mendahulukan resep Kinetica.
  - Press di atas baskom mengerjakan compacting.
- **Langkah 2 sebagian:** angka yang sudah disamakan dengan Create:
  - kapasitas motor kreatif (16384 per RPM);
  - kincir air (pemungutan suara aliran, 8 RPM, 32 per RPM);
  - kincir air besar (12 titik tepi, 4 RPM, 128 per RPM);
  - kerja millstone (bilangan bulat, 1..512);
  - jangkauan kipas;
  - corong (angka timer bawaan 8 tick; jumlah dan cara menunggu belum sama, lihat catatan uji di bawah);
  - waktu mixer.
- **Langkah 3 dimulai:**
  - **Crushing wheel** (`tachyon_engine/crusher.rs`) bekerja seperti controller Create:
    - celah di antara dua roda yang berputar berlawanan menelan satu tumpukan barang;
    - hitung mundur `speed / log2(jumlah)` per tick, selesai di bawah 20;
    - barang tanpa resep hilang setelah 100, sama seperti Create;
    - hasilnya keluar searah putaran pelek dan tidak ditelan lagi oleh celah yang sama;
    - isi celah disimpan di file mesin begitu masuk atau keluar;
    - roda yang berhenti menyimpan isinya, roda yang dihancurkan menjatuhkannya;
    - hopper di bawah celah tidak menyedot barang yang sedang menunggu di celah;
    - jendela host dan tamu LAN menampilkan empat partikel per tick dari barang yang sedang dihancurkan;
      barang blok memakai partikel blok, barang lain memakai partikel item;
    - celah yang berputar melukai satu mob atau pemain dengan damage dasar 4 (`create:crush`,
      pesan kematian `create.crush`), melewati armor dan mengikuti cooldown (serta tingkat kesulitan
      untuk pemain);
      pemain kreatif, spectator, dan semua entitas pada peaceful tidak dilukai;
    - damage hanya dihitung pemilik dunia, termasuk untuk pemain tamu LAN; celah berisi tumpukan
      barang tidak menerima entitas hidup lain.
  - **Model OBJ Create** (`obj_model.rs`, loader `neoforge:obj`) dipakai untuk crushing wheel dan
    kincir air.
  - **Tag konvensi** `c:` yang tidak ada di game ditebak dari namanya (`c:ingots/iron` →
    `minecraft:iron_ingot`), jadi resep press, mixer, dan crushing yang memakai tag ikut terbaca.
- **Waktu kipas** sekarang menurut besar tumpukan, seperti Create: `150 * ((jumlah - 1) / 16 + 1) + 1` tick.
- **Siklus press** seperti Create (`tachyon_engine/press.rs`):
  - satu siklus 240, maju `lerp(|RPM|/512, 1, 60)` per tick;
  - kepala turun di tengah siklus dan menekan satu barang di depot;
  - compacting di baskom sekali per siklus;
  - press tanpa depot atau baskom menekan barang yang tergeletak di blok bawahnya;
  - peluang hasil dikocok per barang (`rollOutput`).
- **Haunting kipas selesai:** soul fire dan soul campfire yang menyala mengolah tumpukan barang
  tergeletak maupun di depot lewat resep `create:haunting`. Barang tanpa resep tetap utuh.
  - Air atau blok waterlogged tetap menang atas haunting, lalu smoking dan blasting, sesuai prioritas Create.
  - Partikelnya memakai soul fire flame dan sesekali asap; nama proses tampil di kacamata dalam bahasa
    Inggris dan Indonesia.
  - Hasil cuci dan haunting dikocok per barang, seperti `RecipeApplier` Create.
- **Creative fluid tank** (`fluids.rs`, 8 November 2026): ember penuh menetapkan fluidanya (ember
  tidak terpakai), pompa dan ember kosong mengambil darinya tanpa habis; tidak menerima fluida.
- **Analog lever, latch, brass diode** (`tachyon_engine/redstone.rs`, 8 November 2026):
  - analog lever: tiap pemakaian +1 (jongkok -1), 0..15, disimpan di state `power`; sinyal lemah ke
    semua sisi dan sinyal kuat ke blok tempatnya menempel; gagang digambar berputar seperempat putaran
    pada 15;
  - powered latch: belakang menyala → keluar 15 dari depan; sisi menyala → padam (yang berubah
    terakhir menang, seperti `PoweredLatchBlock.tick`); toggle latch: tiap belakang menyala dan tiap
    pemakaian membalik keluarannya;
  - sinyal dijawab dari state saja lewat hook sinyal blok; tetangga diberi tahu saat berubah;
  - pulse repeater, pulse extender, pulse timer (BrassDiodeBlock): menghitung tick sampai intervalnya
    (2, timer 20) persis `updateState` Create; pemakaian membalik keluaran (`inverted`), pemakaian
    sambil jongkok mengganti interval 2, 5, 10, 20, 40, 100, 200, 600, 1200 tick (pengganti kotak
    gulir Create), interval disimpan di file mesin;
  - redstone link (`link.rs`): pemancar membaca redstone di sekitarnya, penerima dengan frekuensi
    (dua item; slot kosong ikut dihitung) yang sama dalam 256 blok memberi sinyal terkuat; jongkok
    dengan tangan kosong mengganti mode, pemakaian dengan item mengisi slot frekuensi kosong pertama
    (item ketiga memulai pasangan baru), frekuensi disimpan di file mesin;
  - porter versi 13; belum: nixie tube, threshold switch, content/smart observer,
    display link; jeda satu tick latch belum ada.
- **Fluid valve, smart fluid pipe, hose pulley, item vault** (8 November 2026):
  - fluid valve (`fluids.rs`): pipa di sumbu yang bukan arah hadap dan bukan sumbu shaft-nya
    (`FluidValveBlock.getPipeAxis`); terbuka (`enabled`, model terbuka, jarum berputar seperempat)
    hanya selama shaft-nya berputar, tertutup menghalangi aliran;
  - smart fluid pipe: pipa lurus (tegak bila `face=wall`, selain itu sepanjang hadapnya); filternya belum;
  - hose pulley (`hose.rs`): beban 4 per RPM, selang turun `RPM / 512` blok per tick (naik bila
    berputar terbalik) sampai di atas blok yang tidak bisa dilewati fluida; saat berhenti, pompa
    lewat sisi pipanya (sisi berlawanan dari shaft) mengambil sumber tertinggi lalu terjauh dari
    badan fluida tempat selang berada (jangkauan 128), air tak habis bila badannya 10.000 blok;
    didorong, ia menuang satu sumber per ember di tempat bebas terendah lalu terdekat; selang,
    gulungan dan magnet digambar, panjangnya dikirim ke pemain LAN (payload 11);
  - item vault (`vault.rs`): 20 slot per blok, tanpa jendela; hopper, funnel dan chute mengisi dan
    mengambil; blok vault sejajar yang bersebelahan menjadi satu vault (maks. 81 blok); isi blok
    yang dihancurkan jatuh; kacamata menampilkan isinya;
  - porter versi 10: varian `waterlogged` Create dibuang (valve, smart pipe, steam engine);
  - belum: filter smart pipe, copper valve handle, tekstur tersambung vault, tumpukan maks. per item
    (selalu 64), hose pulley hanya menuang air/lava, aturan lava tak habis.
- **Sabuk (belt)** (`tachyon_engine/create_belt.rs`, 8 November 2026):
  - belt connector dipakai pada shaft, lalu pada shaft kedua yang sejajar sumbunya, setinggi, dan
    segaris melintang (`canConnect`, kurang dari 20 blok, tidak ada yang menghalangi): sabuk `start`,
    `middle`, `end` dipasang dari shaft pertama ke kedua; jongkok atau shaft yang tidak cocok
    membatalkan pilihan pertama;
  - engine menjalankannya sebagai sabuk Kinetica (berputar bersama shaft di pulinya, membawa barang
    yang tergeletak di atasnya) dan menggambar partial sabuk Create dengan puli berputar di ujungnya;
  - satu segmen dihancurkan, seluruh sabuk ikut: ujungnya kembali menjadi shaft, sisanya udara;
  - belum: sabuk miring/vertikal/menyamping, tekstur bergulir, casing, pewarna, tunnel.
- **Steam engine dan boiler** (`tachyon_engine/steam.rs`, 8 November 2026):
  - mesin uap di sisi tank menjadikan kolom tank itu boiler, dan memutar shaft dua blok di depannya
    (menjadi `powered_shaft`, sumber putaran) bila shaft itu melintang dari arah mesin;
  - level boiler = terkecil dari panas (burner di bawah kolom: kindled/fading 1, seething 2), ukuran
    (blok / 4) dan air (mB per tick yang dipompa masuk / 10), masing-masing maksimal 18; panas pasif
    (burner smouldering, campfire, magma, api, lava) memberi 1/8;
  - kecepatan `16 * (1 + min(3, floor(4 * efisiensi)))` RPM (64 pada efisiensi penuh), kapasitas 1024
    per RPM pada efisiensi itu; air yang masuk ke boiler yang menyala terpakai habis;
  - belum: boiler lebih lebar dari satu kolom, whistle, piston mesin yang bergerak.
- **Fluida** (`tachyon_engine/fluids.rs`, 8 November 2026):
  - fluida disimpan sebagai tumpukan `fluid:<id>` dalam mB, jadi basin dan resep Create ikut membawanya
    (mixing/compacting berfluida seperti cokelat dan madu kini terbaca);
  - fluid pipe tersambung seperti `FluidPipeBlock.canConnectTo` (pipa, pompa sepanjang porosnya, tank,
    basin, spout, drain), satu sambungan membuka ujung seberangnya;
  - mechanical pump: roda gigi kecil di sumbu hadapnya, beban 4 per RPM, menarik dari belakang dan
    mendorong keluar depan `max(1, |RPM|/2)` mB per tick, jangkauan 16 pipa;
  - ujung pipa terbuka menyedot sumber (air tak habis, lava diambil) dan menuang sumber per ember;
  - fluid tank 8 ember per blok, fluida turun ke tank di bawahnya; spout (1 ember) mengisi item di depot
    dua blok di bawahnya dalam 20 tick (resep `create:filling`, lalu ember); item drain (1,5 ember)
    mengosongkan item di atasnya (resep `create:emptying`, lalu ember);
  - ember dipakai pada tank, spout dan basin untuk menuang atau mengambil;
  - belum: fluida tidak digambar (kacamata membacanya), tank tidak menyatu melebar, valve, smart pipe,
    hose pulley, potion, pembagian tekanan Create.
- **Deployer** (`tachyon_engine/deployer.rs`, 8 November 2026), mode use:
  - klik kanan menukar item di tangan pemain dengan item deployer;
  - timer Create: `clamp(|RPM| * 2, 8, 512)` dari 1000 per langkah, tunggu 10 langkah bila tak ada kerja;
  - di jangkauan penuh (dua blok di depan): item di depot dikerjakan resep `create:deploying`, lalu
    `item_application` yang bukan `_manual_only`, satu item per gerakan; hopper di bawah depot
    menunggu sampai deployer selesai;
  - selain itu memasang blok yang dipegang bila tempatnya kosong;
  - tiang dan tangan bergerak sesuai langkahnya (payload kinetik versi 10);
  - belum: mode punch, memakai item ke blok/entitas, filter, sabuk, durability alat.
- **Mechanical drill** (`tachyon_engine/drill.rs`, 8 November 2026):
  - menghancurkan blok di depan kepalanya seperti gergaji samping (`BlockBreakingKineticBlockEntity`);
  - beban 4 per RPM, poros dari belakang;
  - dipasang menghadap pemain, atau membelakangi poros di sebelahnya (`DirectionalKineticBlock`);
  - kepala `mechanical_drill/head` berputar; bentuk `CASING_12PX`;
  - belum: melukai entitas di depan, retakan blok, jalan pintas cobblestone generator, contraption.
- **Kincir air besar bisa berputar dan digambar** (`tachyon_engine/water_wheel.rs`):
  - memeriksa 12 titik di tepi, dua blok dari tengah, bukan empat tetangga kincir kecil;
  - suara berlawanan saling membatalkan; hasilnya -4, 0, atau 4 RPM, kapasitas 128 per RPM (512 SU saat berputar);
  - memakai model `create:block/large_water_wheel/block`, atau `block_extension` bila ada kincir besar
    di sisi negatif poros, seperti `LargeWaterWheelBlock` dan `WaterWheelRenderer`;
  - belum memasang `water_wheel_structure` di bidang 3×3: tumbukan dan pemilihan masih hanya di blok tengah.
- **Chute biasa ditambahkan** (`tachyon_engine/chute.rs`), mengikuti `ChuteBlock`, `AbstractChuteBlock`,
  `ChuteBlockEntity`, dan `ChuteItemHandler`:
  - `create:chute` tidak berputar dan hanya menampung satu tumpukan; tumpukan kedua tidak digabungkan.
  - Gerak per tick = `(clamp((push + pull) / 64, -20, 20) + (push + pull <= 0 ? -4 : 0)) / 20`.
    Tanpa kipas barang turun 0,2 blok per tick; aliran positif mengangkatnya.
  - Mengambil sampai 16 barang dari inventaris atas, atau dari bawah saat aliran naik. Chute lain
    mengirim melalui sambungannya; chute miring mengarah ke blok bawah yang berlawanan dengan facing-nya.
  - Memeriksa ruang keluaran setelah melewati tengah, lalu memindahkan barang hanya setelah melewati
    ujung. Inventaris penuh menahannya di tengah; sisa transfer sebagian tetap disimpan.
  - Ujung bawah yang terbuka menjatuhkan tumpukan dengan kecepatan vertikal -0,25; ujung atas
    mengeluarkannya dengan kecepatan dua kali gerak chute. Hopper dan corong dapat mengisi atau mengambil isinya.
  - Kipas vertikal memberi aliran pada chute pertama yang dicapai jalur udaranya. Pull dijumlahkan
    dari cabang atas; push dibagi ke cabang atas. Kipas horizontal tidak mengangkat isi chute.
  - Isi, damage, komponen item, posisi, push/pull, dan jangkauan hisap disimpan dalam file mesin per
    dimensi. Chute yang dihancurkan menjatuhkan isinya; chunk yang tidak dimuat tetap menyimpannya.
    Entri simpanan dibaca satu per satu, sehingga satu entri rusak tidak menghapus isi chute lain.
    Interpolasi dimulai dari tinggi yang disimpan, seperti `ChuteBlockEntity.read`.
  - Template tangga menyimpan lima facing dan empat shape lewat alias `half` dan `shape`, tanpa
    perilaku tangga vanilla. Model statis Create tetap di mesh chunk; asetnya hanya berasal dari impor di perangkat pemain.
  - Renderer item depot dipakai kembali, berskala 0,5 dan berputar mengikuti tinggi yang diinterpolasi,
    sesuai aturan visibilitas `ChuteRenderer`. Tinggi dikirim lewat payload kinetik versi 7, bersama barang di celah crushing wheel.
  - Unit test ditulis untuk gerak, transfer, ejeksi, cabang udara, alias/model, penyimpanan komponen,
    dan pemulihan tinggi serta isi chute lain ketika ada entri simpanan rusak.
    Build, test, dan permainan tidak dijalankan pada pengerjaan ini; verifikasi diserahkan ke CI.
- **Roda gigi bercasing bisa bertaut dan digambar**:
  - `create:andesite_encased_cogwheel`, `create:brass_encased_cogwheel`,
    `create:andesite_encased_large_cogwheel`, dan `create:brass_encased_large_cogwheel`;
  - aturan putaran dan offset gigi sama dengan roda tanpa casing; casing tetap diam;
  - bagian berputar memakai `create:block/cogwheel_shaftless` dan
    `create:block/large_cogwheel_shaftless`;
  - kedua ujung poros tetap tertutup, sesuai default Create. Template `minecraft:quartz_pillar`
    hanya memberi `axis=x/y/z`, belum mendukung `top_shaft` dan `bottom_shaft`.
- **Speedometer dan stressometer: putaran dan pembacaan kacamata selesai** (`kinetic.rs`, `tachyon_engine.rs`,
  `tachyon/create_port.rs`):
  - meneruskan RPM bertanda lewat kedua ujung poros X/Y/Z, tanpa membangkitkan putaran atau menambah beban;
    dampak stress dan kapasitas sumber keduanya nol;
  - kacamata Create (`create:goggles`) maupun Kinetica bekerja di kepala atau di tangan mana pun;
    speedometer membaca RPM mutlak, termasuk 0 RPM saat tidak digerakkan;
  - stressometer membaca persentase beban (dipotong ke bilangan bulat) dan sisa/total kapasitas:
    128 dari 512 menjadi `25%`, `384 / 512 SU`; kelebihan beban 384 dari 256 tetap terbaca
    `150%`, `-128 / 256 SU` saat poros berhenti. Status macet didahulukan;
  - hanya tiga orientasi bawaan dipertahankan, satu per sumbu, dengan model `gauge/base` dan `gauge/base_wall`
    serta rotasinya tetap. Tumbukan memakai blok penuh pilar kuarsa, bukan bentuk `GaugeShaper`;
  - kepala dan jarum, partikel, comparator, serta sambungan display belum dikerjakan.
- **Rotation speed controller bekerja** (`tachyon_engine/speed_controller.rs`):
  - poros horizontal di casing memutar roda gigi besar tepat di atasnya, dengan poros roda pada sumbu
    horizontal yang tegak lurus, seperti `SpeedControllerBlock` dan `RotationPropagator`;
  - target awal 16 RPM, dibatasi -256..256; tanda target menentukan arah, terlepas dari arah putaran
    masukan; target nol menghentikan keluaran, dan tanpa masukan tidak menghasilkan putaran;
  - roda di atas juga bisa menjadi masukan: poros casing lalu berputar pada target, tanpa mengubah
    kecepatan roda yang menggerakkannya;
  - target disimpan per blok di file mesin; bongkar blok menghapus target, lepas muat chunk tetap
    menyimpannya; kacamata menampilkan target dalam bahasa Inggris dan Indonesia;
  - mesin setelah controller memakai beban pada RPM keluarannya; kapasitas tetap dari sumber asli,
    controller sendiri tidak memakai beban, seperti `CStress.setNoImpact()`;
  - casing, poros dan bracket memakai model Create dari perangkat pemain; belum ada antarmuka
    untuk mengubah target atau pembantu pemasangan yang menyelaraskan poros otomatis.
- **Mechanical arm** (`tachyon_engine/arm.rs`) memakai fase, round robin, dan model parsial Create:
  - diputar poros dari bawah atau roda gigi kecil di samping, beban 2 SU per RPM;
  - kemajuan gerak `min(|RPM|, 256) / 1024` per tick; satu tumpukan dibawa, dengan pemeriksaan ruang hasil
    sebelum memilih input dan saat mengambilnya;
  - tanpa alat pemilih titik: dalam jarak kurang dari 5 blok, kontainer, depot, dan sabuk di barat menjadi
    input, juga yang di utara bila X-nya sama; yang lain menjadi output;
    baskom dan corong pemasukan selalu output, corong pengeluaran tidak dipakai;
  - titik, fase, posisi round robin, dan tumpukan lengkap beserta komponennya disimpan;
  - baru pemasangan di lantai; depot dan baskom belum menerima barang berkomponen karena penyimpanannya
    masih berupa nama dan jumlah.
- **Uji unit sabuk dan corong ditambahkan** (`tachyon_engine/belt.rs`), tanpa mengubah perilaku:
  - sabuk sepanjang 1, 3, dan 20 segmen, sumbu X dan Z, pada ±16, ±48, dan ±256 RPM;
  - kecepatan hasil solver, pemilihan segmen di tengah lalu tepi, pemusatan barang, dan sabuk tanpa tenaga;
  - ujung padat menghentikan barang lewat tumbukan `ItemEntity::tick`; ujung terbuka membiarkannya jatuh;
  - corong mengeluarkan ke sabuk dan mengambil dari sabuk lewat adapter mesin di `machines.rs`, termasuk
    sisa pemasukan, penolakan saat penuh, urutan pengambilan tumpukan, dan pengembalian barang berbeda;
  - ekstraksi menunggu tick kelipatan 8 dan mulut kosong, mengambil paling banyak 64, dengan delay pickup 10;
    posisi keluaran dan sisi kontainer diperiksa untuk keenam arah;
  - referensi `BeltBlockEntity`, `BeltInventory`, dan `FunnelBlockEntity` tetap dicatat. Penolakan corong
    belum menahan barang di ujung sabuk; batas 64 dan jam global Tachyon juga belum sama dengan ekstraktor
    andesite Create yang mengambil satu barang dan memakai cooldown per corong;
- **Blaze burner menjadi sumber panas baskom** (`tachyon_engine/burner.rs`), mengikuti
  `BlazeBurnerBlock`, `BlazeBurnerBlockEntity`, `BlazeBurnerBlockItem`, `LitBlazeBurnerBlock`,
  `BasinBlockEntity`, dan `BasinRecipe`:
  - lima tingkat panas disimpan lewat `charges=0..4` pada template respawn anchor: none, smouldering,
    fading, kindled, seething; item burner berisi blaze dipasang dalam keadaan smouldering;
  - klik kanan dengan fuel tungku menyalakannya, fading mulai ketika sisa waktu kurang dari 125 tick;
    blaze cake memberi 3200 tick seething lalu 5000 tick fuel normal;
  - penambahan fuel sejenis mengikuti ambang 500 tick; pemain boleh menambah fuel normal sampai
    kapasitas 10000 di atas ambang itu, tetapi tidak menurunkan fuel special menjadi normal.
    Fuel baru dan tambahan pada sisa waktu sampai 500 tick tidak dibatasi kapasitas;
  - creative blaze cake mengubah panas tanpa hitung mundur dan tidak habis dipakai;
  - fuel dan sisa waktunya disimpan bersama mesin lain per dimensi; hanya burner di chunk termuat
    yang menghitung mundur;
  - mixing dan compacting tanpa fluida membaca `heat_requirement` serta menguji blok tepat di bawah
    baskom, termasuk saat memilih resep prioritas: `heated` membutuhkan kindled atau seething,
    `superheated` hanya seething. Ini lebih ketat dari `HeatCondition` Create yang juga menerima fading;
  - sangkar kosong dapat dinyalakan dengan flint and steel menjadi `lit_blaze_burner`, dipadamkan
    dengan sekop, atau dijadikan api soul dengan blok dasar soul fire. Panasnya hanya smouldering,
    tidak cukup untuk resep heated; hopper dan corong tidak memberi fuel karena Create tidak
    menyediakan item handler untuk burner;
  - kacamata menampilkan tingkat panas burner serta panas di bawah baskom dalam bahasa Inggris dan
    Indonesia; jendela host dan tamu memakai asap, api biasa, atau api soul menurut tingkat panas;
  - porter mempertahankan model sangkar dari file Create milik pemain, memetakan model api regular/soul
    ke `charges`, dan mengubah predikat loot `blaze` menjadi `charges`. Kepala blaze dan batang
    berputarnya belum digambar; tidak ada aset Create yang ditambahkan ke repo;
  - tes unit mencakup hitung mundur, pengisian ulang, penyimpanan per dimensi, syarat panas resep,
    penolakan fluida, serta template/model/loot porter.
- **Belum (sebagian besar kini selesai pada penyempurnaan Tahap 2b/3/3b di bawah):**
  - tarikan mob dan pemain melalui celah crushing wheel, serta posisi keluarnya sebelum mati.
  - data map fuel burner tambahan serta suara/cahaya per tingkat dan bentuk tumbukan khusus Create; api soul pada sangkar kosong masih memakai cahaya 12 seperti api regular.
- **Penyelesaian Tahap 2b, 3, dan 3b (`tachyon_engine`):**
  - **Sequenced Assembly & Mechanical Crafting** (`create_recipes.rs`, `tachyon_engine.rs`, `deployer.rs`, `fluids.rs`): pembacaan `create:sequenced_assembly` (langkah `deploying`, `pressing`, `cutting`, `filling`, multi-loop, dan hasil berbobot) yang dijalankan pada `Depot` melalui Deployer, Press, Saw menghadap bawah, dan Spout, plus penggabungan `create:mechanical_crafting` ke Mixer di atas Basin (termasuk tag konvensi `c:plates`, `c:dusts/obsidian`, `c:rods/wooden`, `c:stones`, `c:ender_pearls`, `c:glass_blocks`, `c:obsidians`).
  - **Smart Chute, Funnel Andesite vs Brass, dan Sabuk** (`chute.rs`, `belt.rs`, `tachyon_engine.rs`): `create:smart_chute` mengambil sampai 64 barang, mendukung filter item, berhenti saat diberi sinyal redstone (`powered`), dan mendukung pengambilan isi/atur filter lewat interaksi kanan; Andesite Funnel membatasi ekstraksi ke 1 item, Brass Funnel mengekstrak sampai 64 dan mendukung filter item; sabuk menahan tumpukan saat funnel tujuan menolak/penuh (`hold_dropped`).
  - **Rotation Speed Controller, Deployer, Blaze Burner, Mechanical Arm** (`speed_controller.rs`, `deployer.rs`, `burner.rs`, `arm.rs`): klik kanan Speed Controller mengubah target kecepatan pangkat dua (8..256) dan snek+tangan kosong membalik arah; Deployer mendukung filter item, mode punch (dengan wrench) terhadap mob di depan, serta konsumsi durability alat; `create:empty_blaze_burner` mendukung tangkap Blaze maupun Blaze Spawner dan Mechanical Arm dapat mengisi bahan bakar burner serta memakai pemilihan titik input/output manual sebelum dipasang (`arm::Selection`).
  - **Smart Fluid Pipe, Botol, Multiblock Boiler, dan Lava Tak Terbatas** (`fluids.rs`, `steam.rs`, `hose.rs`): Smart Fluid Pipe dapat difilter per fluida/ember/botol dan memangkas jalur pipa yang bertentangan sebelum menyedot sumber dunia; Spout/Drain/Tank mendukung botol 250 mB (water potion, honey bottle, Builder's Tea); Boiler menggabungkan kolom tank bersebelahan hingga 3×3 XZ (`sum_heating`); Hose Pulley mendukung kolam lava tak terbatas pada ambang `10_000` blok.
  - **Partial Model Rendering & HUD** (`tachyon_engine.rs`, `steam.rs`): `tachyon_render` menggambar kepala dan jarum dial `speedometer`/`stressometer`, kepala blaze serta batang berputar pada `blaze_burner` (`charges=1..4`), dan piston/linkage/connector `steam_engine` memakai `steam::piston_travel`; kacamata menampilkan info `Smart Chute`, filter, serta mode punch/durability `Deployer`.
- Pemberitahuan MIT Create sudah ada di `THIRD_PARTY_NOTICES.md`.

1. **Pembaca resep Create.** Mesin `create:*` memakai:
   - milling di millstone;
   - pressing di press;
   - mixing dan compacting di mixer dan press (dengan syarat panas, belum dengan fluida);
   - splashing dan haunting di kipas.
2. **Angka disamakan** dengan tabel di atas:
   - kerja millstone;
   - siklus press: satu barang per tekanan, plus barang yang tergeletak;
   - waktu mixer;
   - jangkauan dan waktu kipas;
   - jumlah corong;
   - kincir air: kapasitas 32, kecepatan mengikuti arah aliran;
   - kincir air besar: kapasitas 128, 4 RPM menurut suara aliran di 12 titik tepi;
   - kapasitas motor kreatif.

   Kinetica ikut berubah supaya keduanya terasa sama.
3. **Mesin Create berikutnya:**
   - crushing wheel (211 resep crushing);
   - mechanical saw (cutting);
   - deployer;
   - blaze burner (panas mixing/compacting sudah ada; tangkap blaze dan animasinya belum);
   - belt connector;
   - smart chute (chute biasa sudah ada; interaksinya masih perlu dilengkapi);
   - mechanical arm (pemasangan di lantai dan titik otomatis sudah ada).
4. **Kincir angin dan bearing** menunggu contraption (Tahap 4).

## Chute: batas implementasi

- Semua state memakai delapan kotak dinding berongga yang sama. Bentuk tabrakan dan seleksi belum
  mengikuti geometri miring, intersection, dan casing `ChuteShapes`; format deklarasi shape hanya memilih satu properti.
- Barang jatuh diterima lewat pemeriksaan bounding box dan tinggi tick sebelumnya, bukan callback
  tabrakan `updateEntityAfterFallOn` yang persis sama dengan Create.
- Jalur kipas dan jangkauan hisap bawah berhenti pada blok dengan tabrakan penuh. Pemeriksaan kedalaman
  bentuk parsial `AirCurrent.getFlowLimit` belum ada. Create menempelkan kipas langsung ke chute;
  Tachyon memakai chute pertama dalam jalur udara kipas. Aliran dihitung tiap tick dari kecepatan putaran
  yang terakhir diselesaikan, sehingga perubahan kipas dapat terlambat satu tick.
- Pengambilan inventaris memakai slot pertama yang bisa diambil; belum mengumpulkan barang yang cocok
  dari beberapa slot seperti `ItemHelper.extract`. Chute ditick dari bawah ke atas, sehingga transfer
  naik bisa bergerak lagi di chute penerima pada tick yang sama.
- Penyimpanan mempertahankan komponen item, tetapi payload gambar masih hanya membawa nama dan jumlah.
  Tampilan yang bergantung pada komponen belum tersinkron. Skala khusus package Create juga belum ada.
- Impor Create lama perlu diulang agar mendapat template dan alias baru; tidak ada migrasi state lama.
  Klien dan server harus sama-sama memakai payload versi 7. Model belum diperiksa dengan jar/aset Create nyata.
- Smart chute, mengambil isi dengan tangan kosong, wrench/window/casing, partikel dan advancement,
  serta penarikan barang sabuk/depot melalui `TransportedItemStackHandlerBehaviour` belum diporting.
  Larangan menaruh chute tepat di bawah chute miring diperiksa saat pemasangan; penghapusan chute yang
  menjadi tidak valid akibat perubahan tetangga belum diterapkan.

## Pembaruan (26–28 November 2026) — `mod-create`, GUI Kustom & ValueBox Asli

Port Create telah berkembang dari prototipe awal `tachyon_engine` ke integrasi crate native **`crates/mod-create`** (`create-kinetics` + `mod-create`) dengan staging aset runtime dari JAR Create 6.0.10 milik pemain (tanpa aset ARR di repo):

- **Integrasi native & Android (`88da585519`, `6090468eb1`, `2cd90abf3f`):** `mod-create` terdaftar sebagai native mod bersama `mod-aeronautics` (`crates/horizon-client/src/tachyon_native_mods.rs`), lengkap dengan solver kinetik, contraption solid OBB (`crates/mod-create/src/solid/`), Super Glue visual (`crates/mod-create/src/machines/super_glue.rs`), kursi (`machines/seat.rs`), dan staging runtime di Desktop maupun Android.
- **GUI Kustom Gelombang 1 & 2 (`c7de8bd59e`, `f866ca7f2a`):** layar desktop + sentuh ditambahkan untuk *Sequenced Gearshift* (`sequenced_gearshift_screen.rs`), *List/Attribute Filter* (`filter_screen.rs`), *Clipboard* (`clipboard_screen.rs`), tampilan 3D kecepatan, serta perbaikan GUI gelombang 2.
- **ValueBox Sprite Asli Create & Mode Bearing (`4b58c21930`):**
  - `crates/mod-create/src/machines/value_box_screen.rs` kini merender sprite asli dari `create:gui/value_settings` dan `create:gui/icons` (kursor pil brass 3-slice, kartu ikon 22×20, ikon konfirmasi/batal) dengan fallback datar bila tekstur tidak ada.
  - `Creative Motor` mendukung slider/ValueBox pengaturan kecepatan + tampilan kecepatan di blok; `Mechanical Bearing` mendukung mode rotasi (`ROTATE_PLACE`, `ROTATE_PLACE_RETURNED`, `ROTATE_NEVER_PLACE`) dan `Windmill Bearing` mendukung arah rotasi lewat `Slot::BearingMode` (`crates/mod-create/src/kinetics/src/rules/{value_box.rs,value_box_blocks.rs}`, `crates/mod-create/src/machines/{bearing.rs,value_box.rs,value_box_draw.rs}`).
- **Catatan tes:** `create-kinetics` lulus penuh (`2272/2272`); di `mod-create`, satu tes lama `machines::trains::tests::a_tree_survives_the_tag` gagal secara pre-existing (di luar perubahan GUI/Aeronautics).
- **Port addon Create Aeronautics:** status lengkap, audit terhadap JAR asli 1.3.2, peta file, dan roadmap Tahap 1–4 dicatat terpisah di [aeronautics-port.md](aeronautics-port.md).

## Pembaruan (2 Januari 2027) — pipa terbuka, arah motor, dan skenario Create

Skenario Create di `tachyon-windows.yml` lama dianggap lulus karena langkahnya `continue-on-error`. Hasil
mesinnya ternyata nol. Setelah ditelusuri satu per satu di game:

- **Ujung pipa terbuka hilang saat pindah ke `mod-create`.** Mesin lama (`tachyon_engine/fluids.rs`) punya,
  `mod-create` tidak: pipa yang berhenti di udara atau air dianggap buntu. Kini ada lagi di
  `rules/open_pipe.rs` dan `machines/open_pipe.rs`, dicocokkan dengan kelas Create 6.0.10
  (`OpenEndedPipe`, `FluidPropagator.isOpenEnd`, `VanillaFluidTargets`, `FluidReactions`):
  - sumber air di antara dua sumber lain tidak habis; sumber tunggal dan lava terambil sekali;
  - tiap 1000 mB yang didorong keluar menaruh satu sumber, mengisi blok `waterlogged`, atau menguap di Nether;
  - kuali penuh dan sarang lebah penuh bisa disedot; dua fluida yang bertemu menjadi batu sesuai aturannya;
  - sisa ember tiap ujung tersimpan di block entity pompa (`OpenEnds`).
  - Belum: efek ramuan, susu dan teh pada yang berdiri di ujung pipa (`OpenPipeEffectHandler`).
- **Motor kreatif yang menghadap arah negatif berputar terbalik**, sehingga sepasang roda penghancur
  yang digerakkan dari sisi berlawanan berputar searah dan tidak menghancurkan apa pun. Diperbaiki.
- **Skenarionya sendiri memakai aturan mesin lama.** Di Create (dan di `mod-create`): hopper di bawah basin
  menyedot bahannya, spout hanya terisi lewat pipa, depot dipakai dari sisi atas, dan barang keluar dari
  item drain ke sisi seberangnya. Skenario kini mengikuti itu, dan menunggu pemain sampai sebelum mengklik.
