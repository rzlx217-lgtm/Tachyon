# Port prioritas Tachyon dari 231 JAR

**28 Desember 2026** · Digabung ke branch `tachyon-aeronautics-kinetics` (dari `tachyon-mod-prioritas`) · Titik awal `b5a0b7b209`

Target pertama adalah satu perjalanan survival yang bisa diulang. Pemain menyiapkan ransel, menjelajah reruntuhan, membuat perlengkapan laut, lalu memakai hasil eksplorasi untuk enchantment dan otomasi. Urutan ini mengikuti [cerita Pembunuh Dewa](pembunuh-dewa.md) dan memprioritaskan fitur yang dipakai beberapa mod sekaligus.

[Inventaris](all-of-create-aeronautics-mods.csv) mencakup 231 JAR. Branch ini memprioritaskan **16 JAR**. Status per fitur ada di tabel berikut. Milestone M0–M8 berlaku untuk pekerjaan ini saja. Nomor gelombang W0–W6 dan status port global tetap mengikuti [rencana induk](all-of-create-aeronautics-plan.md). Perubahan untuk fisika Aeronautics dan port dasar Farmer’s Delight tetap berada pada pekerjaan masing-masing.

## Pilihan sihir dan progres cerita

1. **Easy Magic 21.1.4** memberi interaksi sihir awal tanpa menunggu implementasi mesin. Pemain dapat mengacak ulang tawaran dengan mengklik buku di meja enchantment lokal. Biaya bawaan adalah satu lapis lazuli dan lima **poin** XP. Server internal memeriksa kepemilikan jendela, jarak pemain, item, tawaran, katalis dan XP. Rak buku berukir yang menghadap meja memberi satu daya per tiga buku. Obor dan karpet tidak memutus jalur rak pada pengaturan bawaan. Kedua slot meja tersimpan per pemain, dimensi dan posisi. Pengacakan untuk tamu LAN, server eksternal dan slot katalis khusus belum tersedia. Rumus tawaran game masih membatasi daya efektif pada 15.
2. **Create Dragons Plus 1.11.9 dan Enchantment Industry 2.4.2** menyusul untuk produksi XP cair dan otomasi enchantment. Selesaikan konversi bahan serta penampung fluida sebelum mengaktifkan mesin pencetak enchantment.
3. **Arcana** tetap jalur pengembangan tersendiri untuk mana, aether, dan pertarungan dewa. Ars Nouveau tidak ada di inventaris ini. Biarkan resep dan struktur yang mensyaratkannya nonaktif. Jangan membuat kemajuan cerita bergantung pada mod opsional tersebut.

Channeling Eye of Ender bisa menghasilkan `minecraft:heart_of_the_sea`. Usulan ID relik eksklusif Kraken ialah `arcana:kraken_heart`. Quest harus memeriksa ID relik dan kemenangan atas Kraken. Uji negatifnya memakai Heart of the Sea biasa dari kipas dan peti. Kedua item biasa itu harus gagal membuka tahap dewa. Relik ini masih rancangan.

## Milestone dan kriteria lulus

Keterangan status berlaku pada cakupan di kolom kedua. **Data** berarti berkas atau identitas terbaca. **Logika** berarti aturan Rust bisa diuji tanpa dunia. **Integrasi awal** berarti ada jalur di game yang memanggil aturan tersebut. **Lulus bermain** memerlukan bukti dari dunia uji. Belum ada milestone gameplay yang mendapat status terakhir.

| Tahap | Cakupan dan status implementasi | Bukti yang dibutuhkan untuk lulus |
|---|---|---|
| M0 · Inventaris dan CI | **Lulus**. Worktree terpisah, perintah `tachyon`, pengujian Linux dan artifact CLI Windows | 231 nama JAR sesuai CSV, 16 identitas terbaca, nol prioritas hilang, tes dan pemeriksaan target Android hijau. Tidak ada JAR atau aset asli terlacak. |
| M1 · Fondasi | **Integrasi awal**. Menu Curios memakai lima definisi slot aktif dan menyimpan ItemStack lengkap di NBT pemain lokal dan LAN. Startup memuat klip GeckoLib yang didukung dan mencatat berkas yang dilewati. Renderer belum memakai `AnimationPlayer` atau mengikat tulang model. | Lima slot tampil. Pasang dan lepas tiap aksesori yang valid, tolak slot salah, simpan lalu muat ulang. Putar satu klip Create Kart di kedua perangkat dan cocokkan pose awal, tengah, serta akhir. |
| M2 · Eksplorasi | **Integrasi awal** menu Backpacked dengan 9–45 slot, aturan item dan NBT pemain. Pengimpor IDAS memilih struktur berbobot untuk worldgen dan mencatat tata letak yang belum didukung. | Ransel dimulai dengan 9 slot, berhenti di 45, menolak seluruh daftar terlarang. Simpan dan muat isi tanpa hilang atau duplikat. Bangkitkan tiga struktur IDAS di dua seed dan periksa posisi, isi peti serta syarat mod. |
| M3 · Laut | **Integrasi awal** Aquatic Ambitions 2.0.4 dengan kipas Create. Pengimpor mengenali model tangki dan ventilasi ballast Create Deep Seas 3.4.8. Aeronautics menerapkan gaya sesuai volume air di tiap tangki. | Kipas mengolah item jatuh hanya saat conduit aktif. Lepas satu blok dari bingkai minimal dan pastikan kembali mencuci. Uji peluang hasil, belt, depot, Mechanical Conduit Cage, lalu satu siklus selam dan naik dengan ballast. Pastikan relik Kraken tidak bisa digantikan. |
| M4 · Sihir | **Integrasi awal** Easy Magic dengan persistensi meja lokal dan LAN serta pengacakan untuk pemilik dunia. **Logika** Dragons Plus dan Enchantment Industry. | Acak ulang mengurangi biaya sekali, tanpa mengubah item atau XP saat dana kurang. Tutup lalu buka kembali meja tanpa kehilangan isi. Uji grinding, freezing, ending, penyimpanan XP dan satu enchantment otomatis dari awal sampai akhir. |
| M5 · Makanan | **Integrasi pemuatan resep** dan logika Slice & Dice untuk resep dasar, tag bahan/alat, hasil dan keausan alat. Pemuatan resep pemenang berjalan saat startup serta reload data dunia. Pengimpor membaca lima pengganti dari CreateFood 3.0.0. Empat dapat aktif bila data oracle NeoForge mengonfirmasi resep asli. Adaptor `SlicerBlock` menggunakan snapshot resep saat pemotongan. Pemanggilan dari blok dunia belum tersedia. | Pasang pisau dan kapak secara bergantian. Verifikasi hasil, keausan alat dan penolakan saat tujuan penuh. Uji adonan bertag dan resep pengganti CreateFood dengan dan tanpa hasil oracle. Uji mesin berputar, berhenti, simpan dan muat. |
| M6 · Energi | **Logika** New Age, Diesel Generators dan Petrochem. Pengendali tick Rust mengatur distilasi berdasarkan panas dan durasi pembakaran bahan bakar. Belum terhubung ke blok di dunia. | Jalankan satu siklus energising, distilasi bertingkat dan pembakaran. Bandingkan jumlah masukan, energi, semua keluaran dan sisa bahan bakar. Tangki penuh atau panas salah tidak boleh mengurangi bahan. |
| M7 · Dekorasi | **Impor data** resep Quark dan Supplementaries memakai flag yang dikenali. Bentuk bata yang didukung memakai template batu. | Pilih satu kelompok blok per mod. Verifikasi resep, pasang, interaksi, bongkar, loot serta muat ulang. Aktifkan kelompok berikutnya hanya setelah ID dan tag tidak bentrok. |
| M8 · Rilis uji | **Direncanakan** untuk Windows, Android, LAN dan penyimpanan | Dua pemain lintas perangkat menyelesaikan rute M2–M6. Ulangi setelah putus sambungan dan muat ulang. Catat perangkat, seed, SHA, waktu muat, memori, FPS dan waktu tick dibandingkan dengan build dasar. Syarat minimum berupa nol crash, duplikasi atau kehilangan item. |

## Cara memakai dan batas implementasi

**M1 dan M2.** Pada server internal atau LAN, tahan tombol mengendap lalu gunakan buku biasa atau aksesori yang cocok untuk membuka Curios. Menu hopper dipakai hanya saat Curios aktif dan tepat lima definisi slot tersedia. Pilih item dengan klik biasa atau pindahkan cepat. Seret lintas slot belum didukung. Data `tachyon:curios_equipment` menyimpan komponen ItemStack dan divalidasi terhadap aturan slot aktif secara utuh. Klip GeckoLib berasal dari berkas `.animation.json` pada paket yang menang. Visual aksesori dan kecocokan pose model masih perlu diuji.

Gunakan `backpacked:backpack` di tangan untuk membuka peti sesuai kapasitas ransel pemain. Slot tangan yang memegang ransel terkunci. Aturan dan daftar larangan berasal dari `config/backpacked.backpack.toml`. Tanpa berkas itu, kapasitas awal 9 slot dengan batas 45. Pembukaan kapasitas melalui tantangan permainan belum tersedia. Muat ulang harus mempertahankan isi, komponen item dan kapasitas.

Pengimpor IDAS memilih `start_pool` dari dependensi aktif dan memvalidasi berkas templat awal sebelum memproses set. Hanya entri yang lolos yang ikut dalam pemilihan berbobot. Jarak, zona pengecualian dan pemeriksaan radius bioma serta ketinggian diteruskan ke worldgen. `structures_off` mencatat struktur dengan mod wajib yang hilang, batas jigsaw yang terlampaui, rotasi terkunci dan pencarian medan yang belum didukung. Angka **81 kandidat** pada pemindai JAR masih mencakup struktur yang tidak lolos pemeriksaan tata letak. Periksa `processors_dropped` dan `rules_lost` sebelum menguji peti dan dekorasi di dunia baru.

**M3.** Impor tanpa oracle untuk `create_submarine` 3.4.8 memakai model tunggal `ballast_tank` dan model inti `ballast_vent` dari JAR. Kulit sambungan pipa dan tumpukan tangki belum dirender. Saat `create_submarine` aktif, [penyimpanan fluida](../../crates/mod-aeronautics/src/server/ballast.rs) menyediakan 8.000 mB per tangki. [Pembacaan isi tangki](../../crates/mod-aeronautics/src/server/sublevel.rs) mengenali air dalam data impor dan format native. Tangki penuh memberi gaya ke bawah setara berat 75 unit massa. Pembatasan tangki hanya untuk air, otomasi ventilasi dan pompa serta uji dunia dengan arah pompa dibalik masih terbuka.

**M4.** Easy Magic menyimpan item dan lapis di `tachyon:easymagic_tables` pada NBT pemain. Pemain yang membuka posisi yang sama memiliki isi terpisah. Tawaran dihitung ulang dari seed XP, rak dan registry aktif. Pada jalur meja lokal, klik yang mengubah isi meja memperbarui rekaman di memori sebelum perubahan slot, inventaris, kursor, tangan kedua, atau item jatuh diterapkan. Enchant langsung juga menyimpan hasil dan sisa lapis sebelum memotong XP dan mengganti seed. Jika validasi gagal, tindakan itu dibatalkan. Rekaman di memori ikut ditulis saat penyimpanan pemain berlangsung.

Menonaktifkan mod tetap memungkinkan pemain mengambil kembali isi melalui meja di posisi semula. Saat menutup meja pemulihan, game menghapus rekaman sebelum mengembalikan sisa item. Jika penghapusan gagal, slot meja ditahan tanpa pengembalian ke inventaris. Rekaman rusak tetap tersimpan untuk perbaikan. Tidak ada inventaris blok bersama, akses hopper, atau pemindahan isi otomatis ketika meja dihancurkan.

**M4–M6.** Tipe `machines::Recipes` di [daftar resep mesin](../../crates/tachyon-mod-support/src/machines.rs) menyediakan pembacaan resep pemenang, iterator dan pencarian resep mesin/pemotongan beserta aturan prosesnya. Saat startup dan reload, loader mengubah kunci `recipe/<namespace>:<path>` milik `DataStore` menjadi `data/<namespace>/recipe/<path>.json`. Hanya lapisan teratas yang dibaca. Resep rusak tercatat dalam log dan tidak menghidupkan versi lama. Adaptor mesin membaca snapshot tersebut. Pemanggilan dari tick dunia belum tersedia. Resep Slice & Dice memerlukan Farmer’s Delight dan Slice & Dice aktif. Pencarian pemotongan dapat memakai tag item aktif untuk bahan dan alat, termasuk `c:foods/dough` untuk adonan. Logika transaksi pemotongan memeriksa ruang semua hasil potensial sebelum memakai alat dan mengundi peluang, tetapi belum terhubung ke tick blok. Koneksi energi, pipa, tangki dan pencetakan enchantment otomatis juga belum terintegrasi.

**M5 dan CreateFood 3.0.0.** JAR acuan mengganti lima resep pemotongan langsung pada path Farmer’s Delight. Berkas `beef.json` memakai syarat `neoforge:false`. Empat lainnya (`melon`, `pumpkin`, `rice_panicle`, `tag_dough`) memakai `neoforge:mod_loaded` dan `createfood:enabled` beserta syarat Fabric. Pengimpor hanya melepas pasangan syarat itu jika hasil oracle NeoForge memuat ID asli `farmersdelight:cutting/<nama>` dengan tipe, serializer, hasil utama, jumlah dan anggota tag bahan yang cocok. Oracle tidak mengekspor alat atau hasil sampingan. Pengimpor memeriksa keduanya dari JAR. Tanpa bukti tersebut, resep bersyarat tetap menutupi versi dasar tetapi tidak aktif. Perubahan konfigurasi CreateFood memerlukan ekspor oracle dan impor ulang. [Siklus `SlicerBlock`](../../crates/tachyon-mod-support/src/slicer/block.rs) mengikuti `PressingBehaviour` Create 6.0.10 untuk tumpukan yang ditahan. Kepala mencapai bahan pada progres 120, lalu menerapkan resep pada tick berikutnya. Pada -256 RPM, empat tick membawa kepala ke posisi itu. Tick kelima memeriksa ulang bahan, alat dan resep pemenang sebelum mengambil satu bahan. Keluaran penuh menahan kepala tanpa undian ataupun keausan. Nilai progres di atas 120 menandai gerak naik agar pemulihan tidak memotong dua kali. `SlicerDrive` menerima hasil pemeriksaan batas kecepatan, `ignore_rotation` dan `consume_tool_durability` dari host. Konfigurasi acuan memerlukan putaran negatif dan menggunakan satu daya tahan alat. Koneksi ke belt, depot, penyimpanan blok dan tick dunia masih terbuka.

**M6.** [Pengendali `MachineClock`](../../crates/tachyon-mod-support/src/machines/timed.rs) memakai `processing_time` dari resep aktif. Pada JAR acuan, distilasi 100 mB minyak mentah membutuhkan 60 tick pada `heated` dan menghasilkan 50 mB diesel serta 50 mB bensin. Pada `superheated`, proses membutuhkan 40 tick dan menghasilkan 75 mB per jenis bahan bakar. Jika salah satu tangki penuh, proses menunggu pada tick terakhir sampai seluruh hasil dapat ditampung sekaligus. Pembakaran Petrochem mengambil satu takaran saat penyalaan dan memberi 1–15 tick sesuai resep, termasuk tick pertama. Penggantian mode, pergantian bahan distilasi atau pemuatan ulang resep menghapus kemajuan lama. Pemuatan ulang juga menghentikan sisa waktu pembakaran. `tick_block` menerima ID `createdieselgenerators:distillation_tank`, `petrochem:small_engine` (bensin), `petrochem:medium_engine` (diesel) atau `petrochem:turbine`. Tangki tanpa panas kehilangan progres. `save` dan `load` menyimpan jam terpisah dari isi tangki. Pemulihan memeriksa resep aktif dan membatalkan progres jika parameternya berubah. Sambungan ke tick dan penyimpanan blok dunia, jaringan energi dan pengujian bermain masih terbuka.

**M7.** Saat JAR ada di direktori `mods`, pengimpor dapat membaca `config/quark-common.toml` dan `config/supplementaries-common.toml` di instance yang sama. Hanya resep dengan flag yang dikenali dan aktif yang dibuka melalui jalur ini. Data oracle tetap berwenang jika tersedia. Template bata batu menggantikan perkiraan kayu untuk bentuk tangga dan lempeng yang cocok. Pengujian penempatan, penghancuran dan muat ulang dalam game belum dilakukan.

## Bukti pengujian

**M0 lulus pada 26 Desember 2026.** [GitHub Actions untuk `313c87d29e`](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51911761271) meluluskan 97 tes terpilih tanpa kegagalan. Rinciannya adalah 31 tes aturan, 4 tes impor, 52 tes logika kipas, 4 tes kipas di `mod-create`, dan 6 tes klien. Tes klien mencakup pembayaran, penolakan biaya, mode kreatif, arah rak dan pemilihan paket. Pengujian ini belum menyimulasikan satu sesi pemain dari klik hingga konfirmasi server.

- [GitHub Actions untuk `0dbc24a69a`](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51900435175) meluluskan 94 tes terpilih, build CLI Windows, pemeriksaan Android untuk `tachyon-mod-support`, `rustfmt` dan `clippy` pustaka tersebut. Pemeriksaan ulang jalur pemain tunggal kemudian menemukan bahwa jendela permainan memakai server internal. Commit `313c87d29e` memindahkan pembayaran ke server itu.
- CLI Windows dari build `313c87d29e` menghasilkan laporan identik pada instance acuan. Sebanyak **231/231 nama** dan **16/16 versi prioritas** cocok. Dua impor mendapat status `partly`. Pemeriksaan per berkas berhasil untuk 47 resep aktif, 30 resep bersyarat dikecualikan. Ketika diuji pada salinan sementara, pemeriksa mendeteksi perubahan peluang, penggantian hasil dengan relik dan penggantian nama berkas.
- Belum ada pengujian di dunia permainan untuk M1–M8. Build klien Windows, APK, permainan LAN dan pengukuran kinerja di perangkat fisik masih perlu dijalankan.
- Pada 28 Desember 2026, `cargo test -j 1 --locked --offline -p tachyon-mod-support --lib` meluluskan 49 tes, termasuk resolver lapisan resep serta regresi Slice & Dice, Backpacked, Curios dan GeckoLib. Validasi ulang `horizon-port-pack` meluluskan 214 tes dengan 2 diabaikan. Sesudah resolver resep masuk ke snapshot startup dan reload dunia, pemeriksaan `cargo check -j 1 --locked --offline -p horizon-client --lib --no-default-features` kembali lulus dengan satu job, `RUSTFLAGS="-C debuginfo=0"` dan `CARGO_INCREMENTAL=0`. Tes `world_machine_recipes_follow_the_active_pack_stack_and_reload` lulus lewat program uji Rust terpisah dengan pustaka yang sudah dibangun. Tes memakai `DataPack` dan `DataStore` untuk memeriksa prioritas paket dunia, penonaktifan Slice & Dice, dan pemulihan resep dasar. Sebanyak 13 tes tambahan lulus melalui program uji terpisah yang menyertakan fungsi penyimpanan dan tes dari kode klien. Dua tes Curios dan dua tes Backpacked memeriksa NBT pemain, termasuk komponen dan penolakan data rusak. Sembilan tes Easy Magic memeriksa penyimpanan, pemulihan isi dan pembayaran XP. Pengujian ini tidak menjalankan antarmuka atau transaksi jaringan. Kompilasi suite tes klien penuh kehabisan memori. Belum ada playtest M1–M8.

## Cakupan 16 JAR dan pelacakan pekerjaan

| Tahap | Mod dan versi acuan | Implementasi yang dapat diperiksa |
|---|---|---|
| M1 | Curios `9.6.1+1.21.1`, GeckoLib `4.9.6` | [Slot, validasi dan snapshot pemain](../../crates/tachyon-mod-support/src/curios.rs), [interpolasi dan runtime klip](../../crates/tachyon-mod-support/src/gecko.rs) |
| M2 | Backpacked `3.0.5`, IDAS `1.14.0+1.21.1-neoforge` | [Kapasitas dan aturan ransel](../../crates/tachyon-mod-support/src/backpacked.rs), [penyimpanan NBT pemain](../../crates/horizon-client/src/game/player_data/backpack_player.rs), [pemilihan struktur](../../crates/tachyon-mod-support/src/idas.rs), [impor worldgen](../../crates/horizon-port-pack/src/carry/idas.rs) |
| M3 | Aquatic Ambitions `2.0.4`, Create Deep Seas `3.4.8` | [Resep](../../crates/tachyon-mod-support/src/aquatic.rs), [aktivasi conduit](../../crates/mod-create/src/machines/fan/channeling.rs). [Impor tangki dan ventilasi](../../crates/horizon-port-pack/src/carry.rs). |
| M4 | Easy Magic `21.1.4`, Create Dragons Plus `1.11.9`, Enchantment Industry `2.4.2` | [Meja dan pembayaran](../../crates/horizon-client/src/game/blocks/stations/easy_magic.rs), [server internal](../../crates/horizon-client/src/game/network/lan_stations.rs), [rak buku](../../crates/horizon-client/src/game/blocks/bookshelves.rs), [resep mesin](../../crates/tachyon-mod-support/src/industry.rs) |
| M5 | Farmer’s Delight `1.3.4`, Slice & Dice `4.3.4` | [Pemotongan dengan pisau dan kapak](../../crates/tachyon-mod-support/src/slicer.rs), [pemuatan resep pemenang](../../crates/tachyon-mod-support/src/machines.rs), [jembatan impor lima override CreateFood](../../crates/horizon-port-pack/src/carry.rs). Cakupan Farmer’s Delight di sini terbatas pada masukan resep dan lima pengganti langsung yang ditemukan. |
| M6 | New Age `1.2.0+mc1.21.1`, Diesel Generators `1.21.1-1.3.16`, Petrochem `1.3.3` | [Aturan energi, bahan bakar dan distilasi](../../crates/tachyon-mod-support/src/industry.rs) |
| M7 | Quark `4.1-489`, Supplementaries `1.21.1-4.1.4` | [Flag resep dan template bata](../../crates/horizon-port-pack/src/carry/masonry.rs) |

## Acuan pemeriksaan data

Gunakan angka ini untuk instance referensi. Perubahan susunan JAR atau konfigurasi memerlukan pemeriksaan ulang. Hitungan resep di sini hanya mencakup jenis yang dipilih dalam [pemeriksa](../../crates/horizon-port-pack/src/tachyon.rs).

| Sumber | Angka acuan | Batas interpretasi |
|---|---|---|
| Curios | `head`, `body`, `back`, `belt`, `linked_typewriter`, masing-masing satu | Slot yang ditetapkan untuk pemain. |
| GeckoLib | 12 file, 29 klip, 278 kemunculan tulang | Satu tulang dapat muncul di beberapa klip. Belum menguji renderer. |
| Backpacked | 9 dari 45 slot, 53 ID terlarang | Konfigurasi `config/backpacked.backpack.toml`. |
| IDAS | 81 dari 84 struktur, 99 entri awal berbobot | Satu struktur memerlukan Ars Nouveau dan dua memerlukan Ice and Fire. Pemeriksa memastikan berkas NBT ada, tanpa membangkitkan struktur. |
| Aquatic Ambitions | 47 dari 77 resep channeling | 30 memerlukan Upgrade Aquatic. Kipas memeriksa air 3×3×3 dan minimal 16 blok bingkai. |
| Easy Magic | 1 lapis lazuli, 5 poin XP, daya maksimum 15 | Aturan berasal dari tag item dan `config/easymagic-server.toml` atau nilai bawaan. |
| Industri dan enchantment | 34 dari 36 resep terpilih | 2 resep perlu Ars Nouveau. Ini hanya cakupan jenis resep yang didukung. |
| Slice & Dice | 69 dari 72 resep dasar, terdiri dari 46 pisau dan 23 kapak | Pemindai tanpa registri item melewati dua resep sekop dan satu resep adonan bertag. Lima resep dari CreateFood dihitung terpisah karena dapat menimpa resep dasar. |

## Uji lokal tanpa menjalankan Java

Workflow [Tachyon mod priorities](../../.github/workflows/tachyon-mod-prioritas.yml) menjalankan tes Rust dengan data sintetis di GitHub Actions. `aarch64-linux-android` memeriksa kompilasi pustaka aturan saja. Artifact `tachyon-mod-prioritas-windows` berisi **alat pemeriksa**, terpisah dari build permainan. Simpan hasil unduhan dan impor sementara di bawah `target` pada drive E.

Dari folder kerja `E:\Experiment\horizon` (branch `tachyon-aeronautics-kinetics`), ekstrak artifact ke `target\priority-cli` dan jalankan perintah berikut.

```powershell
$env:TEMP = $env:TMP = $env:TMPDIR = (New-Item -ItemType Directory -Force -Path .\target\tmp).FullName
$instance = 'E:\.Sklauncher\instances\all-of-create-aeronautics'
$cli = '.\target\priority-cli\horizon-port-pack.exe'
python -B .\tools\check_tachyon_priorities.py $cli $instance > .\target\priority-report.json
if ($LASTEXITCODE -ne 0) { throw 'Pemeriksaan JAR gagal' }
Get-Content .\target\priority-report.json -Raw | ConvertFrom-Json
```

Skrip [check_tachyon_priorities.py](../../tools/check_tachyon_priorities.py) memakai Python 3.11 atau lebih baru. Skrip mencocokkan 231 nama JAR dan 16 versi prioritas dengan CSV, memeriksa angka acuan, lalu menguji impor Easy Magic dan Aquatic Ambitions di direktori sementara di bawah `target`. Skrip membandingkan nama berkas, bahan dan hasil setiap resep channeling aktif beserta peluangnya dengan JAR. Skrip juga memeriksa tag katalis dan teks bantuan Easy Magic. Perintah `tachyon` hanya membaca arsip dan konfigurasi. Perintah `check` membuat salinan konten di folder keluarannya. Gunakan folder baru untuk tiap pengujian. Jangan gunakan direktori save, instance asli atau folder pekerjaan Aeronautics sebagai tujuan `check`. Untuk uji game, gunakan profil sementara terpisah dan impor Create 6.0.10 sebelum Aquatic Ambitions. Aktifkan paket dan mulai ulang game sebelum mencoba kipas.

## Skenario uji dunia yang masih perlu dijalankan

Gunakan profil uji baru di E dan catat versi game, commit, seed, perangkat, mod aktif serta hasil aktual. Jalankan skenario meja sebagai pemilik dunia pemain tunggal. Simpan tangkapan layar dan log di luar Git. Ulangi setiap skenario setelah menonaktifkan add-on terkait dan memulai ulang game untuk memeriksa perilaku dasar.

### M4 · Meja enchantment lokal

1. Aktifkan Easy Magic 21.1.4 dengan konfigurasi bawaan. Di mode survival, mulai dari level 1 dengan bilah XP kosong, setara dengan 7 poin. Masukkan satu pedang baru dan dua lapis lazuli ke meja. Pastikan setidaknya satu tawaran muncul.
2. Arahkan kursor ke buku. Teks bantuan seharusnya menunjukkan biaya satu lapis lazuli dan lima poin XP. Klik satu kali. Tawaran harus dihitung ulang, pedang tetap ada, satu lapis tersisa dan XP menjadi 2 poin di level 0. Hasil acak dapat sama dengan tawaran awal.
3. Klik lagi dengan sisa 2 poin XP. Tawaran, pedang, lapis dan XP harus tetap sama. Ulangi dengan XP cukup dan tanpa lapis. Tanpa Easy Magic, buku tidak menawarkan pengacakan ulang.
4. Tanpa rak lain, tempatkan satu rak buku berukir dua blok di timur meja, menghadap barat. Buka ulang meja setelah setiap perubahan. Periksa nilai `bookcases` di `lan_enchant_offers` pada server internal dengan debugger. Dengan 2, 3 dan 6 buku, harapkan daya 0, 1 dan 2. Balik arah rak untuk menurunkan daya ke 0. Hadapkan kembali rak dan uji celah dengan karpet lalu batu. Karpet harus meloloskan daya, batu harus menghalanginya.
5. Tutup meja sesudah satu pengacakan berhasil. Inventaris dan tanah harus kosong dari kedua masukan. Buka kembali meja sesudah simpan dan muat. Periksa pedang, komponennya dan satu lapis tersisa. Ulangi dengan klien LAN yang terputus saat menu terbuka. Pastikan pemain lain tidak melihat isi tadi.
6. Kosongkan meja dan buka ulang untuk menguji bahwa isi tidak kembali. Isi lagi, simpan lalu nonaktifkan Easy Magic. Buka meja pada posisi yang sama dan tutup. Kedua masukan harus kembali ke pemain tepat sekali.

### M3 · Kipas dan conduit

1. Aktifkan Create 6.0.10 dan Aquatic Ambitions 2.0.4. Tempatkan conduit di tengah kubus air 3×3×3 dengan bingkai persegi prismarin 5×5 berongga, tepat 16 blok. Arahkan Encased Fan yang berputar melalui air di atas conduit agar tidak terhalang bingkai.
2. Tahan satu Eye of Ender sebagai item jatuh di bagian aliran yang berada dalam kubus air. Amati setidaknya 151 tick pemrosesan. Hasil yang diharapkan adalah satu `minecraft:heart_of_the_sea`. Uji terpisah dengan tiga Eye of Ender harus menghasilkan tiga item. Hindari air biasa setelah kubus karena air itu mengganti jenis pemrosesan menjadi pencucian.
3. Lepas satu blok bingkai sehingga tersisa 15. Tunggu hingga aliran dihitung ulang, paling lama 30 tick. Ulangi dengan Eye of Ender baru. Item harus tetap utuh. Pasang kembali blok dan ulangi dengan satu sudut kubus air kosong. Channeling juga harus berhenti.
4. Uji lagi tanpa add-on. Kipas di air harus tetap mencuci seperti biasa. Setelah quest Kraken tersedia, verifikasi bahwa hasil kipas dan Heart of the Sea dari peti sama-sama gagal membuka quest khusus relik.

## Pemeriksaan struktur proyek

`tools/check_layers.py` melaporkan 12 masalah yang sama di `b5a0b7b209` dan branch ini. Sembilan crate lama belum diberi lapisan, dan `horizon-client` sudah memiliki tiga dependensi lintas lapisan. `tachyon-mod-support` memakai lapisan `engine`. Tidak ada pengecualian baru yang dimasukkan.
