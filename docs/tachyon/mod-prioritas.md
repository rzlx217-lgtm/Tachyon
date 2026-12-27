# Port prioritas Tachyon dari 231 JAR

**27 Desember 2026** · Digabung ke branch `tachyon-aeronautics-kinetics` (dari `tachyon-mod-prioritas`) · Titik awal `b5a0b7b209`

Target pertama adalah satu perjalanan survival yang bisa diulang. Pemain menyiapkan ransel, menjelajah reruntuhan, membuat perlengkapan laut, lalu memakai hasil eksplorasi untuk enchantment dan otomasi. Urutan ini mengikuti [cerita Pembunuh Dewa](pembunuh-dewa.md) dan memprioritaskan fitur yang dipakai beberapa mod sekaligus.

[Inventaris](all-of-create-aeronautics-mods.csv) mencakup 231 JAR. Branch ini memprioritaskan **16 JAR**. Dua sudah memiliki integrasi awal, sebelas memiliki sebagian logika atau resep, dan tiga baru teridentifikasi dari metadata. Milestone M0–M8 berlaku untuk pekerjaan ini saja. Nomor gelombang W0–W6 dan status port global tetap mengikuti [rencana induk](all-of-create-aeronautics-plan.md). Perubahan untuk fisika Aeronautics dan port dasar Farmer’s Delight tetap berada pada pekerjaan masing-masing.

## Pilihan sihir dan progres cerita

1. **Easy Magic 21.1.4** memberi interaksi sihir awal tanpa menunggu implementasi mesin. Pemain dapat mengacak ulang tawaran dengan mengklik buku di meja enchantment lokal. Biaya bawaan adalah satu lapis lazuli dan lima **poin** XP. Server internal memeriksa kepemilikan jendela, jarak pemain, item, tawaran, katalis dan XP. Rak buku berukir yang menghadap meja memberi satu daya per tiga buku. Obor dan karpet tidak memutus jalur rak pada pengaturan bawaan. Pengacakan untuk tamu LAN, server eksternal, slot katalis khusus, dan penyimpanan permanen isi meja belum tersedia. Rumus tawaran game masih membatasi daya efektif pada 15.
2. **Create Dragons Plus 1.11.9 dan Enchantment Industry 2.4.2** menyusul untuk produksi XP cair dan otomasi enchantment. Selesaikan konversi bahan serta penampung fluida sebelum mengaktifkan mesin pencetak enchantment.
3. **Arcana** tetap jalur pengembangan tersendiri untuk mana, aether, dan pertarungan dewa. Ars Nouveau tidak ada di inventaris ini. Biarkan resep dan struktur yang mensyaratkannya nonaktif. Jangan membuat kemajuan cerita bergantung pada mod opsional tersebut.

Channeling Eye of Ender bisa menghasilkan `minecraft:heart_of_the_sea`. Usulan ID relik eksklusif Kraken ialah `arcana:kraken_heart`. Quest harus memeriksa ID relik dan kemenangan atas Kraken. Uji negatifnya memakai Heart of the Sea biasa dari kipas dan peti. Kedua item biasa itu harus gagal membuka tahap dewa. Relik ini masih rancangan.

## Milestone dan kriteria lulus

Keterangan status berlaku pada cakupan di kolom kedua. **Data** berarti berkas atau identitas terbaca. **Logika** berarti aturan Rust bisa diuji tanpa dunia. **Integrasi awal** berarti ada jalur di game yang memanggil aturan tersebut. **Lulus bermain** memerlukan bukti dari dunia uji. Belum ada milestone gameplay yang mendapat status terakhir.

| Tahap | Cakupan dan status implementasi | Bukti yang dibutuhkan untuk lulus |
|---|---|---|
| M0 · Inventaris dan CI | **Lulus**. Worktree terpisah, perintah `tachyon`, pengujian Linux dan artifact CLI Windows | 231 nama JAR sesuai CSV, 16 identitas terbaca, nol prioritas hilang, tes dan pemeriksaan target Android hijau. Tidak ada JAR atau aset asli terlacak. |
| M1 · Fondasi | **Logika** Curios dan GeckoLib. Pemasangan aksesori, filter tag dan interpolasi keyframe numerik | Lima slot tampil. Pasang dan lepas tiap aksesori yang valid, tolak slot salah, simpan lalu muat ulang. Putar satu klip Create Kart di kedua perangkat dan cocokkan pose awal, tengah, serta akhir. |
| M2 · Eksplorasi | **Logika** Backpacked dan Integrated Dungeons and Structures (IDAS). Inventaris mandiri dan kandidat awal struktur berbobot | Ransel dimulai dengan 9 slot, berhenti di 45, menolak seluruh daftar terlarang. Simpan dan muat isi tanpa hilang atau duplikat. Bangkitkan tiga struktur IDAS di dua seed dan periksa posisi, isi peti serta syarat mod. |
| M3 · Laut | **Integrasi awal** Aquatic Ambitions 2.0.4 dengan Create. **Data** identitas Create Deep Seas 3.4.8 | Kipas mengolah item jatuh hanya saat conduit aktif. Lepas satu blok dari bingkai minimal dan pastikan kembali mencuci. Uji peluang hasil, belt, depot, Mechanical Conduit Cage, lalu satu siklus selam dan naik dengan ballast. Pastikan relik Kraken tidak bisa digantikan. |
| M4 · Sihir | **Integrasi awal** Easy Magic pada server internal, termasuk pengacakan dan rak buku. **Logika** Dragons Plus dan Enchantment Industry | Acak ulang mengurangi biaya sekali, tanpa mengubah item atau XP saat dana kurang. Tutup lalu buka kembali meja tanpa kehilangan isi. Uji grinding, freezing, ending, penyimpanan XP dan satu enchantment otomatis dari awal sampai akhir. |
| M5 · Makanan | **Logika** Slice & Dice membaca resep dasar Farmer’s Delight. Gunakan hasil port Farmer’s Delight saat tersedia | Pasang pisau dan kapak secara bergantian. Verifikasi hasil, keausan alat dan penolakan saat tujuan penuh. Putuskan prioritas tiap resep pengganti CreateFood. Uji mesin berputar, berhenti, simpan dan muat. |
| M6 · Energi | **Logika** New Age, Diesel Generators, Petrochem | Jalankan satu siklus energising, distilasi bertingkat dan pembakaran. Bandingkan jumlah masukan, energi, semua keluaran dan sisa bahan bakar. Tangki penuh atau panas salah tidak boleh mengurangi bahan. |
| M7 · Dekorasi | **Data** identitas Quark dan Supplementaries | Pilih satu kelompok blok per mod. Verifikasi resep, pasang, interaksi, bongkar, loot serta muat ulang. Aktifkan kelompok berikutnya hanya setelah ID dan tag tidak bentrok. |
| M8 · Rilis uji | **Direncanakan** untuk Windows, Android, LAN dan penyimpanan | Dua pemain lintas perangkat menyelesaikan rute M2–M6. Ulangi setelah putus sambungan dan muat ulang. Catat perangkat, seed, SHA, waktu muat, memori, FPS dan waktu tick dibandingkan dengan build dasar. Syarat minimum berupa nol crash, duplikasi atau kehilangan item. |

Urutan kerja berikutnya dimulai dengan uji meja lokal dan conduit di dunia sementara, dilanjutkan penyimpanan aksesori M1 serta ransel M2. Bagian kapal selam M3 menunggu API sublevel W2. M4 dapat diuji dengan meja lokal selama menunggu. M5 memakai kontrak resep Farmer’s Delight dari jalur port lain.

## Bukti pengujian

**M0 lulus pada 26 Desember 2026.** [GitHub Actions untuk `313c87d29e`](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51911761271) meluluskan 97 tes terpilih tanpa kegagalan. Rinciannya adalah 31 tes aturan, 4 tes impor, 52 tes logika kipas, 4 tes kipas di `mod-create`, dan 6 tes klien. Tes klien mencakup pembayaran, penolakan biaya, mode kreatif, arah rak dan pemilihan paket. Pengujian ini belum menyimulasikan satu sesi pemain dari klik hingga konfirmasi server.

- [GitHub Actions untuk `0dbc24a69a`](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51900435175) meluluskan 94 tes terpilih, build CLI Windows, pemeriksaan Android untuk `tachyon-mod-support`, `rustfmt` dan `clippy` pustaka tersebut. Pemeriksaan ulang jalur pemain tunggal kemudian menemukan bahwa jendela permainan memakai server internal. Commit `313c87d29e` memindahkan pembayaran ke server itu.
- CLI Windows dari build `313c87d29e` menghasilkan laporan identik pada instance acuan. Sebanyak **231/231 nama** dan **16/16 versi prioritas** cocok. Dua impor mendapat status `partly`. Pemeriksaan per berkas berhasil untuk 47 resep aktif, 30 resep bersyarat dikecualikan. Ketika diuji pada salinan sementara, pemeriksa mendeteksi perubahan peluang, penggantian hasil dengan relik dan penggantian nama berkas.
- Belum ada pengujian di dunia permainan untuk M1–M8. Build klien Windows, APK, permainan LAN dan pengukuran kinerja di perangkat fisik masih perlu dijalankan.

## Cakupan 16 JAR dan pelacakan pekerjaan

| Tahap | Mod dan versi acuan | Implementasi yang dapat diperiksa |
|---|---|---|
| M1 | Curios `9.6.1+1.21.1`, GeckoLib `4.9.6` | [Slot dan tag](../../crates/tachyon-mod-support/src/curios.rs), [interpolasi animasi](../../crates/tachyon-mod-support/src/gecko.rs) |
| M2 | Backpacked `3.0.5`, IDAS `1.14.0+1.21.1-neoforge` | [Kapasitas dan isi ransel](../../crates/tachyon-mod-support/src/backpacked.rs), [pemilihan struktur](../../crates/tachyon-mod-support/src/idas.rs) |
| M3 | Aquatic Ambitions `2.0.4`, Create Deep Seas `3.4.8` | [Resep](../../crates/tachyon-mod-support/src/aquatic.rs), [aktivasi conduit](../../crates/mod-create/src/machines/fan/channeling.rs). Deep Seas baru diperiksa melalui ID `create_submarine`. |
| M4 | Easy Magic `21.1.4`, Create Dragons Plus `1.11.9`, Enchantment Industry `2.4.2` | [Meja dan pembayaran](../../crates/horizon-client/src/game/blocks/stations/easy_magic.rs), [server internal](../../crates/horizon-client/src/game/network/lan_stations.rs), [rak buku](../../crates/horizon-client/src/game/blocks/bookshelves.rs), [resep mesin](../../crates/tachyon-mod-support/src/industry.rs) |
| M5 | Farmer’s Delight `1.3.4`, Slice & Dice `4.3.4` | [Pemotongan dengan pisau dan kapak](../../crates/tachyon-mod-support/src/slicer.rs). Cakupan Farmer’s Delight di sini terbatas pada masukan resep. |
| M6 | New Age `1.2.0+mc1.21.1`, Diesel Generators `1.21.1-1.3.16`, Petrochem `1.3.3` | [Aturan energi, bahan bakar dan distilasi](../../crates/tachyon-mod-support/src/industry.rs) |
| M7 | Quark `4.1-489`, Supplementaries `1.21.1-4.1.4` | [Pemeriksaan identitas saja](../../crates/horizon-port-pack/src/tachyon.rs) |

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
| Slice & Dice | 69 dari 72 resep dasar, terdiri dari 46 pisau dan 23 kapak | Dua sekop dan satu tag adonan ditunda. Lima resep dari CreateFood dihitung terpisah karena dapat menimpa resep dasar. |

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
5. Tutup meja dan periksa inventaris serta item di tanah. Pada integrasi saat ini isi meja kembali ke pemain atau jatuh jika inventaris penuh. Uji penyimpanan item di meja baru dapat dilakukan setelah fitur tersebut tersedia.

### M3 · Kipas dan conduit

1. Aktifkan Create 6.0.10 dan Aquatic Ambitions 2.0.4. Tempatkan conduit di tengah kubus air 3×3×3 dengan bingkai persegi prismarin 5×5 berongga, tepat 16 blok. Arahkan Encased Fan yang berputar melalui air di atas conduit agar tidak terhalang bingkai.
2. Tahan satu Eye of Ender sebagai item jatuh di bagian aliran yang berada dalam kubus air. Amati setidaknya 151 tick pemrosesan. Hasil yang diharapkan adalah satu `minecraft:heart_of_the_sea`. Uji terpisah dengan tiga Eye of Ender harus menghasilkan tiga item. Hindari air biasa setelah kubus karena air itu mengganti jenis pemrosesan menjadi pencucian.
3. Lepas satu blok bingkai sehingga tersisa 15. Tunggu hingga aliran dihitung ulang, paling lama 30 tick. Ulangi dengan Eye of Ender baru. Item harus tetap utuh. Pasang kembali blok dan ulangi dengan satu sudut kubus air kosong. Channeling juga harus berhenti.
4. Uji lagi tanpa add-on. Kipas di air harus tetap mencuci seperti biasa. Setelah quest Kraken tersedia, verifikasi bahwa hasil kipas dan Heart of the Sea dari peti sama-sama gagal membuka quest khusus relik.

## Pemeriksaan struktur proyek

`tools/check_layers.py` melaporkan 12 masalah yang sama di `b5a0b7b209` dan branch ini. Sembilan crate lama belum diberi lapisan, dan `horizon-client` sudah memiliki tiga dependensi lintas lapisan. `tachyon-mod-support` memakai lapisan `engine`. Tidak ada pengecualian baru yang dimasukkan.
