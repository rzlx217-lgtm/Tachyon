# Port Create Aeronautics (`simulated` + `aeronautics` + `offroad`) — Handoff & Progress Ledger

**1 Januari 2027 · `tachyon-aeronautics-kinetics` · W2 masih berjalan.** Gunakan [inventaris 1.3.3](aeronautics-registry-1.3.3.md) untuk memeriksa setiap perilaku dan [urutan kerja](aeronautics-registry-1.3.3.md#urutan-kerja-yang-disarankan) untuk memilih langkah berikutnya. Persentase dari audit 1.3.2 di bawah hanya berlaku untuk versi lama.

## Milestone 101 - warna aliran per cairan

Kilatan pada selang memakai warna cairan yang sedang dikirim: air, antifreeze, profreeze, minyak jarak dan octanated lava. Cairan lain dari tag tetap biru muda seperti sebelumnya. Warnanya nilai tetap yang mengikuti rata-rata tekstur dan tint beta, tidak dibaca dari resource pack.

Klien hanya menerima kode warna, bukan jumlah cairan. Di darat kodenya ada di update tag selama indikator aktif. Di kapal paket 38 membawa satu byte tambahan per ruas, sehingga klien dan server harus dari build yang sama.

## Milestone 100 - mulut knalpot per silinder

Semburan api mesin piston keluar dari mulut knalpot sesuai tata letaknya, bukan satu titik di depan belakang mesin. Inline dan Boxer punya satu mulut di tiap sisi. A-Bank, V-Bank, Radial, Rotary dan Large Radial punya satu mulut per silinder. Batuk saat starter selesai menyalakan sekitar sepertujuh mulut per tick secara bergiliran, sedangkan letupan dan semburan throttle penuh memilih mulut acak. Arah dan posisi mengikuti hadap mesin, termasuk kemiringan kapal.

Posisi mulut adalah aturan per keluarga dari nilai yang dibulatkan berdasarkan mesin beta, bukan salinan tabel per model, sehingga bisa meleset beberapa persepuluh blok dari model. Asap knalpot saat mesin berjalan belum ada. Partikel tetap api bawaan.

## Milestone 99 - pengembalian selang dari ujung yang belum dimuat

Saat blok ujung selang dihancurkan pemain sementara ujung lainnya berada di chunk yang belum dimuat, server mencatat antrean pengembalian di `vessels-v1.json`. Setelah chunk itu dimuat, antrean baru diselesaikan bila ujung tersebut masih menunjuk balik ke blok yang dihancurkan. Survival menjatuhkan satu selang di ujung yang baru dimuat, Creative hanya melepas tautannya. Catatan yang sudah basi dibuang tanpa item.

Penghapusan tautan, drop dan penghapusan antrean berada dalam satu transaksi. Penyimpanan yang ditolak membiarkan semuanya utuh dan dicoba lagi pada tick berikutnya. Klik selang atau ratchet menyelesaikan antrean lebih dulu. Pembongkaran oleh ledakan, piston atau perintah tetap tidak mengembalikan selang. Bila game berhenti mendadak setelah antrean tersimpan tetapi sebelum chunk tersimpan, selang bisa hilang, bukan terduplikasi.

## Milestone 98 - pratinjau jalur selang

Klien membaca pilihan pertama dari fuel hose di tangan utama. Saat pemain membidik port pasangan dalam jarak 32 blok di grid yang sama, garis kuning mengikuti lengkung dan orientasi kapal. Pratinjau mengabaikan port yang sudah terlihat terhubung. Server memeriksa ulang kondisi aktual, termasuk keberadaan manifold yang belum tentu diketahui klien.

## Milestone 97 - indikator aliran selang

Kilatan bergerak dari keluaran menuju masukan mengikuti lengkung selang. Klien memakai model `segment_flow` dari JAR pemain jika tersedia dan garis terang sebagai cadangan. Setelah tiga tick tanpa pengiriman, indikator padam. Di darat, tag visual hanya menambahkan penanda aktivitas. Di kapal, paket 38 memuat pasangan indeks yang baru mengirim cairan dan hanya berlaku untuk sambungan yang sudah diterima lewat paket 37. Jenis dan jumlah cairan tetap di server. Warna per cairan dan verifikasi tampilan LAN masih terbuka.

## Milestone 96 - pasokan cairan melalui selang

Pompa Create dapat mengisi dan menguras tangki radiator (500 mB) dan pengait (100 mB) di darat. Port keluaran 1 mengirim hingga 81 mB per tick ke masukan pengait 0 atau manifold 7. Manifold menerima oli dan pendingin yang sesuai. Bahan bakar tetap masuk lewat tangki bahan bakar mesin. Selang yang putus, tangki rusak atau penuh, dan jenis cairan yang berbeda menghentikan pengiriman.

Di darat, sumber baru berkurang setelah blok tujuan menerima perubahan. Di kapal, semua ruas memakai isi awal tick sehingga cairan baru tiba di pengait bisa diteruskan pada tick berikutnya. Simpanan lama tanpa `TachyonHoseTank` dimulai dengan tangki konektor kosong.

## Milestone 95 - tampilan selang

Klien menggambar satu lengkung per sambungan timbal balik. Di darat, data visual hanya berisi posisi relatif dan status manifold. Di kapal, paket 37 mengirim pasangan indeks blok. Paket 36 tetap memuat data putaran dan baling-baling. Saat kapal miring, titik sambungan dan lengkungan mengikuti orientasi kapal.

Model segmen bergantian memakai dua bahan dari JAR pemain. Saat model tidak tersedia, klien menggambar garis. Uji lokal 588/588 mencakup orientasi, jarak pandang, batas jumlah segmen, pergantian chunk, penghapusan sambungan terakhir dan pembedaan paket lama. Verifikasi langsung di layar dan LAN masih terbuka.

## Milestone 94 - pelepasan selang

Saat pemain menghancurkan mesin, pengait atau radiator, server memeriksa tautan balik pada setiap ujung yang dimuat. Di Survival setiap sambungan yang terverifikasi menjatuhkan satu selang. Di Creative sambungan terlepas tanpa drop. Pelepasan manifold dengan ratchet mengembalikan manifold dan selang dalam satu transaksi.

Ratchet sambil merunduk mempertahankan tautan bila chunk tujuan belum dimuat. Jika blok tujuan sudah hilang atau tautan balik tidak cocok, ratchet hanya menghapus catatan lokal tanpa memberikan item. Pembongkaran saat ujung lain tidak dimuat belum memiliki antrean pengembalian. Tes lokal lulus 577/577.

## Milestone 93 - selang radiator

Satu ruas memakai satu fuel hose di Survival. Pemilihan ujung pertama tersimpan pada item. Klik ulang ujung itu atau gunakan sambil merunduk untuk membatalkan. Sambungan menghubungkan port 7 manifold dengan port 1 radiator, langsung atau lewat pengait. Pencarian memeriksa kedua arah hingga 16 ruas dan memasukkan radiator tujuan ke antrean pendinginan sebelum tetangga mesin.

Tachyon menyimpan posisi relatif di kedua blok agar sambungan bisa dipindah dan diputar. Kedua ujung harus berada di dunia yang sama atau di kapal yang sama. Pengukuran jarak memakai pusat blok, maksimal 32 blok per ruas dan 7 blok dari mata pemain ke ujung yang diklik. Ratchet sambil merunduk melepas satu sambungan. Gambar selang, transfer cairan, pemotongan di tengah ruas, dan sambungan lintas kapal belum tersedia. Untuk menjamin pengembalian item, lepaskan selang selagi kedua ujung dimuat.

Uji lokal 574/574 mencakup pembatalan, kegagalan penulisan, kapal dengan pengait, muat ulang, pendaratan, dan radiator lama tanpa entitas blok.

## Milestone 92 - efek knalpot Aviate

Mesin tanpa muffler mengeluarkan semburan api selama 14 tick setelah starter selesai. Penurunan throttle yang cepat saat knalpot panas bisa memicu letupan selama 30–49 tick. Peluang semburan tambahan saat throttle tinggi dibatasi 12% per tick. Memasang muffler atau mematikan mesin menghentikan efek tertunda. Perhitungan RPM, konsumsi dan suhu tidak dipengaruhi muffler.

Jalur darat dan kapal memakai partikel api bawaan. Pada kapal, titik keluarnya mengikuti orientasi badan setelah semua data mesin berhasil diproses. Titik keluar ini masih perkiraan satu titik per mesin. Model api per silinder, suara khusus dan verifikasi visual LAN belum selesai.

## Milestone 91 - panas dan pelumasan mesin piston

Mesin di darat dan di kapal memakai perhitungan yang sama untuk panas mesin, panas knalpot, tekanan oli, penguapan dan pembekuan. Ambang panas 120 °C mengurangi kapasitas beban dalam langkah 25% hingga tersisa 25%. Target RPM tetap mengikuti sinyal. Mesin yang terlalu lama dipaksa di atas 150 °C akan macet sampai suhu turun di bawah 40 °C.

Mesin baru perlu oli. Demi kompatibilitas, mesin lama tanpa tag `EngineOil` tetap mendapat pelumasan tanpa batas sampai pengisian pertama. Tangki kosong eksplisit menghentikan pembakaran. Saat kapal dirakit, cadangan cairan, suhu, sisa pecahan konsumsi dan penghitung panas ikut tersimpan di kargo.

Server mengambil suhu dasar biome dari level dan mengurangi 0,1 °C per blok di atas Y=64. Kecepatan mesin di kapal memperhitungkan gerak putar. Pemeriksaan lingkungan tiap 40 tick mencakup 24 posisi unik pada sambungan radiator langsung dan radiator sayap dalam jangkauan 12 blok mendatar serta 4 blok vertikal. Grid kapal terpisah dari dunia. Sambungan selang virtual dan pemasangan sisipan sayap lewat interaksi pemain masih terbuka.

## Milestone 90 - pengisian mesin piston Aviate di darat

Mesin mengekspos tiga tangki melalui kapabilitas `FLUIDS`. Bahan bakar menampung 1.000 mB octanated lava. Tangki oli menampung 250 mB castor oil atau 1.000 mB untuk rotary. Manifold membuka akses ke 500 mB air, antifreeze atau profreeze. Melepas manifold menyimpan isi tangki. Port hanya menerima pengisian dan menolak pencampuran.

Uji lokal lulus 541/541, termasuk pembatalan transaksi, penyimpanan yang ditolak, transfer ke kapal, muat ulang dan pendaratan. Penemuan tangki kosong oleh pompa Create dan pendinginan saat mesin beroperasi diuji terpisah.

## Milestone 88 - drop refit engine Aviate

BlockDropsEvent sekarang membaca block entity engine Aviate sebelum handle menjadi stale dan mengembalikan setiap aksesori yang benar-benar terpasang bersama drop engine normal. Redstone starter, muffler, cooling manifold dan filter oli tidak lagi hilang saat engine dihancurkan. Nilai NBT selain `1` diabaikan, sehingga data rusak tidak mencetak item tambahan. Posisi, gerak, pickup delay dan metadata drop mengikuti drop engine yang sudah dibuat vanilla.

Perbaikan M88 mengikuti aturan ratchet Survival. Filter bawaan dan filter pada keluarga tanpa dudukan tidak menghasilkan item. Piston tambahan kembali per tahap sesuai riwayat pemasangan. Bila Diesel tidak terpasang, jumlahnya digabung ke piston Aviate. Loot yang sudah berisi sebagian komponen hanya ditambah sejumlah selisih. Uji regresi lokal lulus 537/537, termasuk pemrosesan ulang daftar loot yang sama. Ledakan tanpa data entitas blok tidak tercakup.

Verifikasi awal mencakup urutan empat aksesori dan pengabaian nilai malformed. Seluruh 535 tes pustaka `mod-aeronautics` lulus serial secara offline pada 1 Januari 2027. Suara muffler, simulasi pendinginan manifold dan playtest LAN masih terbuka.

## Milestone 89 — pemetaan cooling manifold

Pembacaan `create_aviate-0.1.0-beta.jar` menetapkan kontrak berikut sebelum simulasi ditambahkan. `EngineManifold` mengaktifkan `EngineCooling.setLiquid(true)`. State cooling menyimpan `EngineCoolant`, `EngineHeat`, `EnginePipes`, `EngineSeized`, `EngineFrozen`, `EngineOilPressure` dan `EngineRadiators`. Tangki coolant berkapasitas 500 mB. Jalur manifold mencari hose sampai radiator, sedangkan `powerLeft()` tetap penuh sampai 120 °C lalu turun bertahap dengan batas 25%.

Importer membaca blok radiator dan cairan dari JAR Aviate milik pemain. M90 menambahkan port pengisian dan M91 menjalankan simulasi pendinginan. Selang virtual serta efek knalpot memerlukan penanganan terpisah.

## Milestone 87 — piston tambahan Aviate

Mesin berjari-jari dan rotary menerima `create_aviate:engine_piston` serta piston dari Diesel Generators. Setiap pemasangan mencari varian berikut pada baris dan jumlah blok yang sama, lalu memakai jumlah item yang tepat. Ratchet melepas piston sebelum aksesori dan mengembalikan jumlah yang sama. NBT menyimpan jenis piston per tahap agar ratchet mengembalikan setiap pemasangan dalam urutan terbalik. Save dengan satu penanda memakai jenis terakhir untuk tahap yang tidak diketahui; save lama tanpa penanda tetap memakai Diesel dan otomatis fallback ke piston Aviate bila registry itu tidak ada. Mesin inline, A-Bank, V-Bank dan Boxer tetap menolak piston.

Transaksi darat dan kapal memeriksa stok sebelum mengubah NBT. Penolakan simpan mengembalikan NBT dan inventaris secara utuh. Creative tidak mengurangi tumpukan dan tidak mencetak pengembalian. Uji fokus mencakup semua baris model spoked, muat ulang, batas jumlah item dan fallback registry. Pada 31 Desember 2026, seluruh 533 tes pustaka `mod-aeronautics` lulus serial secara offline. Suara muffler, simulasi pendinginan manifold, playtest LAN masih terbuka.

## Milestone 86: aksesori mesin dan urutan ratchet Aviate

Ketujuh keluarga mesin menerima redstone starter, engine muffler dan cooling manifold. Di Survival, setiap pemasangan memakai satu item. Ratchet melepas satu aksesori per klik: starter, muffler, manifold, lalu filter oli jika sesuai. Klik duplikat tidak mengubah revisi kargo atau mengirim snapshot baru. Saat starter dicopot pada mesin manual yang belum menyala lewat tangan, RPM dan fase starter lama dihapus.

Verifikasi 31 Desember 2026: 18 tes fokus Aviate dan seluruh 529 tes pustaka `mod-aeronautics` lulus serial secara offline. Tes merakit mesin dengan empat aksesori, memuat ulang kapal sebelum setiap pelepasan, memeriksa urutan item dan memeriksa NBT setelah mendarat. Ratchet belum membongkar piston tambahan pada mesin berjari-jari: jika `EnginePistons` positif, aksesori tetap terpasang. Suara muffler, simulasi pendinginan manifold dan playtest LAN masih terbuka.

## Milestone 85: filter oli mesin Aviate

Inline, A-Bank, V-Bank dan Boxer dengan `EngineOilFilter=0` tidak memasok RPM atau membakar bahan bakar di darat maupun di kapal. Radial, Rotary dan Large Radial tetap bisa berjalan tanpa filter. Pemasangan filter menghapus RPM dan fase starter lama tanpa menghapus sisa pembakaran. Ratchet mengembalikan satu filter yang dipasang pemain di Survival. Creative tidak memakai atau mengembalikan item.

Sesuai pembacaan NBT Aviate 0.1.0-beta, mesin tanpa tag filter dianggap sudah dilengkapi filter bawaan. Ini juga berlaku untuk mesin baru dengan NBT kosong di Tachyon. Sebagai batas kompatibilitas, ratchet di Survival tidak mencopot filter bawaan: belum ada resep filter langsung dalam paket dan memasang ulang blok tidak boleh mencetak item gratis. Pelepasan aksesori lain dan drop saat blok pecah belum tercakup di M85.

Verifikasi 31 Desember 2026: 16 tes fokus Aviate dan seluruh 527 tes pustaka `mod-aeronautics` lulus serial secara offline. Tes server mencakup pemasangan ganda, transaksi gagal saat melepas filter di kapal, pengulangan setelah muat ulang, pendaratan dan Creative. Belum diuji dalam sesi bermain.

## Milestone 84: turunkan gas untuk memulihkan rotor Aviate

Mesin piston di darat dan di kapal menghitung ulang permintaan RPM dari sinyal redstone terbaru meski poros berhenti karena beban berlebih. Fase starter dan sisa pembakaran tetap dibekukan. Seperti `getGeneratedSpeed` pada Create Aviate 0.1.0-beta, permintaan mengikuti gas dan kurva starter. Solver Create menentukan apakah poros benar-benar bisa berputar pada langkah berikutnya.

Pada 31 Desember 2026, 524 tes pustaka `mod-aeronautics` lulus serial secara offline. Uji server memasang tiga bilah kayu besar, menurunkan tuas analog dari 15 ke 4 saat macet, lalu menyimpan dan memuat ulang kapal. Rotor yang sama kembali berputar pada 64 RPM. Setelah dua tick aktif dan pendaratan, tangki berisi 999 mB dengan sisa pembakaran 12/20 mB. Uji terpisah mengubah gas saat starter belum selesai. Playtest di darat, LAN dan Android masih terbuka.

## Milestone 83 — beban engine Aviate bertahan selama overload

State engine tetap menyimpan RPM yang diminta saat overload. Solver Create tetap menghentikan poros dan thrust, tetapi sumber generator serta kapasitas stresnya tetap ada pada solve berikutnya. Ini menutup celah Milestone 82: menulis RPM nol menghapus sumber dari graf, sehingga overload sempat hilang dan engine dapat membakar fuel bergantian dengan tick macet.

Tes onboard menjalankan tiga solve berurutan: tiga bilah besar membuat jaringan overload, jaringan tetap overload pada solve berikutnya tanpa mengurangi fuel, lalu satu bilah menghapus overload dan engine melanjutkan pembakaran. Tes fokus Aeronautics lulus serial pada 31 Desember 2026.

JAR lokal `create_aviate-0.1.0-beta.jar` cocok dengan SHA-512 yang dipin importer. Ini memvalidasi identitas sumber untuk port Create Aviate, bukan parity penuh seluruh paket. **W2 masih berjalan**; dokumen ini tidak menyatakan parity Aeronautics 100% karena registri 1.3.3 masih memiliki perilaku dan playtest yang belum diverifikasi.

## Milestone 82 — engine Aviate berhenti saat kinetic overload

Engine Aviate di dunia dan di kapal kini benar-benar berhenti menghasilkan RPM saat jaringan Create yang ditempatinya overstress. Fase starter dan sisa pembakaran dibekukan, bahan bakar tidak berkurang selama overload, dan tick pertama setelah overload hilang melanjutkan fase sebelumnya. Ini memenuhi jalur `tick_vessel` issue #7 yang sebelumnya hanya menahan konsumsi fuel tetapi masih dapat membiarkan RPM berputar.

Pada 31 Desember 2026, test unit terfokus dan seluruh 521 test `mod-aeronautics --lib` lulus secara serial dengan Cargo offline. Formatter check juga lulus. Warning compiler yang muncul berasal dari kode lama di `mod-create` dan tidak terkait perubahan ini.

## Milestone 81 — pengaturan volume Steam Vent

Panel sisi dan bawah membuka pengatur 50–5.000 m³ dengan langkah 50 m³. Tangan kosong dan kunci pas Create dapat membuka panel. Server memeriksa ulang izin, arah pandang, jarak, penghalang dan posisi kapal sebelum menyimpan `ScrollValue`. Uji pustaka serial Aeronautics meluluskan 508 tes, termasuk kegagalan simpan, pengiriman nilai berulang, muat ulang dan pendaratan. Tampilan panel native dan kontrol sentuh masih perlu diuji di perangkat.

## Milestone 80 — pembagian keluaran boiler Create

Steam Vent di atap tangki ikut menentukan bagian setiap mesin uap dan ventilasi. Semua katup di atas satu tangki dihitung, termasuk katup tertutup dan yang terpisah dari kelompok redstone. Nilai `Engines` tetap menghitung mesin, sedangkan `SteamVents` menyimpan jumlah ventilasi. Laju pengisian balon dan dorongan ventilasi bergantung pada volume yang benar-benar tersedia. Boiler kering tidak memberi dorongan meski lampu katup menyala.

Pada 30 Desember 2026, uji pustaka serial offline meluluskan 505 tes Aeronautics, 182 tes fisika dan 209 tes Create. Satu tes fisika dan satu tes Create diabaikan. Saat itu kapal masih memakai data panas dan suplai air boiler yang tersimpan saat perakitan.

## Milestone 79 — sinyal kelompok Steam Vent di kapal

Ventilasi yang bersambung di atas pengendali tangki Create yang sama memakai masukan terkuat sebelum langkah fisika. Lampu dan `RawSignalStrength` tetap mengikuti masukan lokal. Server menyimpan `SignalStrength` gabungan dan memainkan bunyi buka atau tutup di posisi dunia katup hanya saat melewati nol. Katup tanpa tangki tetap tertutup walau lampu menyala. Kemudi vertikal tidak lagi memasok uap ke balon, dan lampu menyala saat perakitan tidak langsung mengisi balon.

Pada 29 Desember 2026, `cargo check` Aeronautics lulus. Uji pustaka serial offline meluluskan 504 tes Aeronautics dan 177 tes fisika dengan satu tes fisika diabaikan. Uji baru mencakup masukan 6, 11 dan 0, tangki 2×2, suara dua ventilasi setelah kapal bergeser, muat ulang, pendaratan, kapal tanpa sumber dan pengaruh daya pada dorongan dan gas. Audit JAR memverifikasi 328 entri, 124 resep dan 137 tabel loot. Efisiensi boiler, volume uap berdasarkan setelan dan verifikasi audio LAN masih terbuka.

## Milestone 78 — pengendali tangki Create saat kapal berpindah

`server/tanks.rs` menyimpan `Controller` dalam koordinat kapal. Saat kapal bergabung atau mendarat, alamat mengikuti transformasi tujuan. Untuk tangki utuh yang tetap tegak, blok di sudut minimum mengambil alih `TankContent` dan `Boiler` setelah rotasi. Tag khusus tiap blok tetap pada bagiannya. Anggota yang terangkat tanpa pengendali menjadi tangki tunggal yang meminta pemeriksaan koneksi. Untuk kapal lama, server hanya memulihkan tautan dari susunan lengkap jika seluruh anggota merujuk ke alamat yang sama.

Pada 29 Desember 2026, `cargo check` lulus untuk Create dan Aeronautics. Uji pustaka serial offline mencatat 502 tes Aeronautics dan 208 tes Create lulus, satu tes Create diabaikan. Uji baru mencakup penolakan simpan pada kedua arah, rotasi 90 derajat, isi tangki 21.000 mB, data boiler, pemuatan kapal lama dan pemisahan anggota. Audit JAR 1.3.3 memverifikasi 328 entri, 124 resep dan 137 tabel loot. Tangki tidak lengkap yang membawa pengendali dan putaran yang mengubah dimensi tangki masih bergantung pada pemeriksaan ulang Create di darat. Pengujian tangki saat dua kapal bergabung masih terbuka.

## Milestone 77 — pelat dan bahan api di kapal

Klik tangan utama dengan pelat emas atau besi mengganti lapisan Steam Vent. Item bertag `aeronautics:burner_fire` dan `minecraft:soul_fire_base_blocks` mengganti varian Adjustable Burner. Pemilih di kapal dan darat membaca tag yang sama, termasuk lembaran Create jika tag pelat tidak tersedia. Klik ulang dengan bahan yang sama mempertahankan panas kapal. Interaksi tanpa bahan pemilih tetap mengikuti kontrol sebelumnya.

Server memeriksa hak membangun, penghalang, dimensi dan sel sasaran sebelum menyimpan perubahan. Setelah berhasil, server mengirim tampilan baru dan memainkan bunyi di tengah blok pada koordinat dunia kapal. Pada 29 Desember 2026, `cargo check` dan 500 tes pustaka Aeronautics lulus secara serial dan offline. Uji memeriksa empat pergantian varian, penolakan simpan, isi entitas blok, jumlah item, daya, panas, suara, paket, muat ulang dan pendaratan. Interaksi tangan kedua di kapal serta verifikasi visual dan audio di LAN masih terbuka.

## Milestone 76 — warna frekuensi Linked Typewriter

Pemancar di kapal dan di darat memakai pasangan `Frequency` Create yang menyertakan ID dan warna setiap item. Penerima dan mesin ketik membaca `minecraft:dyed_color` sebagai bilangan atau senyawa `rgb`. Server menyalin satu item dari tangan saat layar dibuka. Penggantian dengan warna lain pada ID yang sama memindahkan sinyal setelah penyimpanan berhasil. Nama dan komponen lengkap tetap di sisi server. Layar masih menampilkan ID tanpa warna.

Pada 29 Desember 2026, `cargo check` lulus untuk kedua crate. Uji pustaka serial offline mencatat 499 tes Aeronautics dan 208 tes Create lulus, satu tes Create diabaikan. Uji memeriksa kedua slot, pergantian item setelah layar terbuka, kegagalan simpan, pemancar aktif saat berganti warna, jumlah item, komponen privat dan siklus darat ke kapal lalu kembali ke darat.

## Milestone 75 — Linked Typewriter di darat

Klik dengan tangan utama kosong membuka layar yang sama seperti di kapal. Tangan kedua memasok item untuk slot frekuensi. Interaksi dengan `create:linked_controller` tetap diteruskan. Server memakai ID kapal nol dan nomor sesi pada `block_index` untuk memeriksa identitas pemain, sesi, jangkauan dan generasi entitas blok. Penulisan `Keys` yang ditolak mempertahankan pemancar sebelumnya. Indikator `powered` dan komparator bernilai 15 selama sesi, termasuk saat semua tombol dilepas. Bila dunia menolak pemadaman, server mencoba lagi saat dimensi itu mendapat tick. Kegagalan perakitan memulihkan kendali pada entitas yang dikembalikan. Setelah perakitan berhasil, sesi berakhir dan mesin mendarat tanpa daya.

Pada 29 Desember 2026, `cargo check` dan 498 tes `mod-aeronautics --lib` lulus secara serial dan offline. Tiga tes baru mencakup dua pemain, paket sesi lama, penggantian blok, kegagalan penulisan dan pengiriman layar, komparator serta perakitan yang dibatalkan dan diulang. Acuan memisahkan editor Shift dan kontrol langsung. Tachyon masih memakai layar bersama sampai slot hantu tersedia. Penyalinan dari controller, warna frekuensi, Curios, indikator di kapal dan verifikasi LAN masih terbuka.

## Milestone 74 — frekuensi Linked Typewriter saat pendaratan

Entitas blok menyimpan `Keys` dalam format Simulated 1.3.3. Setiap entri memuat `GLFWKey`, `FirstItem` dan `SecondItem`. Server membaca pasangan item ketika merakit kapal dan memulihkan data kapal lama yang hanya menyimpan pasangan di `BlockCell`. Pengeditan mengganti satu slot. Entri tombol lain, komponen item di slot sebelah dan `typedEntry` tetap utuh. `CurrentUser` tidak ikut dipindahkan. Jika penyimpanan kapal gagal, pasangan dan kargo kembali ke nilai lama sebelum pemancar diperbarui.

Pada 29 Desember 2026, `cargo check` dan 495 tes `mod-aeronautics --lib` lulus secara serial dan offline. Uji memeriksa tombol angka, Q dan spasi, pendaratan yang ditolak, pengeditan ketika penyimpanan gagal, komponen warna, kontrol setelah rakit ulang dan migrasi kapal lama. Warna masih belum dipakai untuk mencocokkan pemancar. Pengoperasian di darat dan pemindahan data melalui item hasil bongkar masih terbuka.

## Milestone 73 — kendali Linked Typewriter di kapal

Server memasangkan satu pemain dengan satu mesin. Hanya pengendali yang dapat mengirim ketukan dan mengubah frekuensi dengan item yang dipegang saat membuka layar. Perpindahan mesin, logout, perubahan dimensi, keluar jangkauan, pendaratan berhasil dan muat ulang melepaskan kendali. Jika pendaratan gagal, pemain tetap memegang kendali. Pemancar Create mengikuti posisi kapal. Tombol dengan pasangan frekuensi sama mempertahankan sinyal hingga tombol terakhir dilepas. Pergantian frekuensi saat menahan tombol memindahkan sinyal ke pasangan baru.

Saat sesi dimulai, pemain menerima pesan terjemahan dan terdengar `create:controller_put`. Ketika sesi berakhir, `simulated:block.linked_typewriter.ding` dipicu sekali. Jangkauan selama sesi memakai atribut pemain. Bidikan awal masih memakai batas umum 4,5 atau 5 blok. Entitas blok di darat, pemindahan frekuensi saat pendaratan dan perakitan, warna, slot hantu, Curios, indikator `powered`, nama khusus dan verifikasi LAN masih terbuka.

Pada 29 Desember 2026, `cargo check` dan 493 tes `mod-aeronautics --lib` lulus secara serial dan offline. Empat uji sesi memeriksa dua pemain, paket dari pemain lain, penutupan berulang, pergerakan, jangkauan khusus, penggantian mesin, pendaratan dan muat ulang. Audit bundle 1.3.3 memverifikasi 328 registrasi, 124 resep dan 137 tabel loot blok.

## Milestone 72 — pelat Steam Vent

Di darat, pemain yang boleh membangun dapat mengganti lapisan ventilasi dengan item dari `c:plates/gold` atau `c:plates/iron`. Lembaran `create:golden_sheet` dan `create:iron_sheet` juga dikenali jika tag belum tersedia di paket. Pelat tidak berkurang. Server mempertahankan arah, air, daya dan isi entitas blok, lalu memainkan `minecraft:block.copper.place` bila perubahan berhasil. Acuan memakai efek lokal, sedangkan Tachyon mengirimnya dari server seperti pada Adjustable Burner.

Pada 29 Desember 2026, `cargo check` dan 489 tes `mod-aeronautics --lib` lulus secara serial dan offline. Uji mencakup kedua tangan, tag dari mod lain, pilihan yang sama, pembatasan izin dan penolakan perubahan oleh dunia. Pergantian lapisan di kapal serta pemeriksaan tampilan dan pendengaran di LAN masih terbuka.

## Milestone 71 — Steam Vent di atas tangki Create

`SteamVentBlockEntity` memisahkan `RawSignalStrength` dari `SignalStrength`. Di darat, daya lokal menyalakan indikator blok. Katup mengikuti daya terbesar di antara ventilasi yang terhubung secara horizontal pada satu tangki. Server membaca `Controller`, `Size` dan `Height` dari tangki hingga 3 × 3, mempertahankan pembacaan terakhir saat chunk tidak tersedia, dan menutup katup bila tangki dilepas. Suara buka dan tutup mengikuti perubahan katup. Semburan saat selubung bocor memakai sinyal gabungan. Data ventilasi tetap tersimpan saat kapal dirakit dan didaratkan.

Pada 29 Desember 2026, `cargo check` dan 488 tes `mod-aeronautics --lib` lulus secara serial dan offline. Uji mencakup kegagalan penulisan, tangki terpisah, sambungan diagonal, perubahan analog, parameter suara, muat ulang dan pendaratan. Penutupan ketika tangki dilepas merupakan pilihan Tachyon untuk mencegah sinyal tersangkut. Efisiensi boiler, panel volume uap, pengelompokan ventilasi di kapal dan uji dengar masih terbuka.

## Milestone 70 — Wheel Mount di darat

Dudukan di darat melaporkan satu sambungan di belakang ke jaringan Create dan memakai beban poros yang sama dengan dudukan kapal. Selisih daya samping mengarahkan kemudi sampai 30 derajat. Daya atas mengerem roda. Server mengirim pose awal, waktu dan sasaran ketika masukan berubah. Klien menghitung sudut antara tick dari pelunakan 40% untuk kemudi dan 20% untuk kecepatan. Pusat putar berada 12/16 blok dari tengah dudukan. Pelek bergerak 10/16 blok lagi sepanjang poros yang dikemudikan. Informasi animasi dihapus saat ban diganti atau dudukan dirakit ke kapal. Komponen pribadi item tetap di server.

Pada 29 Desember, pemeriksaan `mod-aeronautics`, 176 tes fisika dan 485 tes Aeronautics lulus dengan satu benchmark diabaikan. Host uji menghubungkan motor 60 RPM ke solver Create dan membandingkan sisi depan dan belakang, dua masukan kemudi, pose setengah tick, simulasi klien terlambat, pengereman serta siklus rakit dan darat. Render nyata, jeda paket LAN, pemuatan ulang chunk dan pengaturan stres dari paket data masih perlu diuji.

## Milestone 69 — tenaga poros, hambatan dan rem analog

Pada putaran positif, poros X mendorong ke +Z dan poros Z ke -X sebelum kemudi. Gaya poros mengikuti 1,75 kali RPM bertanda dalam satuan Offroad, memakai konversi massa M68. Hambatan gelinding dan gaya lateral memakai beban efektif tiap roda. Daya atas 0 sampai 15 menurunkan dorongan hingga nol sekaligus menaikkan koefisien hambatan dari 0,075 ke 0,375. Cengkeraman sepanjang arah gelinding dibatasi pada 1. Kendaraan tanpa penggerak poros tetap dapat memakai throttle Tachyon. Pengali torsi dan bantuan kemudi pilot masih perlu dikalibrasi.

Pada 29 Desember, pemeriksaan `mod-aeronautics`, 176 tes fisika dan 484 tes Aeronautics lulus. Satu benchmark diabaikan. Uji mencakup empat arah, rem 0, 5 dan 15, putaran balik dan gerak menyamping. Uji engkol barat sebelumnya mengharapkan gaya +Z untuk -32 RPM. Sesuai `WheelMountBlockEntity.sable$physicsTick`, uji sekarang mengharapkan -4480 N, lalu +4480 N setelah engkol dibalik. Beban berlebih tetap menghentikan penggerak.

## Milestone 68 — beban efektif per roda

Pegas dan peredam memakai massa efektif di pusat roda satu blok di depan dudukan. Seperti `MassData.getInverseNormalMass` Sable 2.0.6, perhitungan memakai jarak dari pusat massa dan tensor inersia kapal untuk impuls ke atas dalam koordinat lokal. Batas panel mengurangi beban efektif saat roda menopang kapal berat. Menaikkan nilai melewati beban roda tidak lagi menambah gaya. Radius masih mengubah jarak kontak. Ban dengan kompresi dan beban sama kini memberi dukungan yang sama.

Konversi kekuatan memakai satu blok padat standar, yaitu satu unit massa Sable dan 80 kg di katalog Tachyon. Ini asumsi lokal untuk roda. Massa bahan khusus, pusat massa dan batas inersia kapal Tachyon masih dapat berbeda dari Sable. Pada 29 Desember, pemeriksaan `mod-aeronautics`, 175 tes fisika dan 484 tes Aeronautics lulus. Satu benchmark diabaikan. Uji mencakup tiga jarak pusat roda, dua radius dan dua setelan pada sasis besi yang cukup berat untuk mencapai kedua batas. Pengukuran pada kendaraan yang sama di dua game masih terbuka.

## Milestone 67 — batas langkah pegas dan redaman balik

`WheelMountBlockEntity.sable$physicsTick` memberi jarak bebas seperenam dari langkah 0,65 blok. Setelah itu gaya pegas naik sampai langkah penuh dan tetap sama ketika roda terbenam lebih dalam. Redaman mengikuti arah kecepatan vertikal pusat roda, termasuk saat memantul dan selama masih dalam margin kontak 0,25 blok. Kompresi untuk gambar tetap memakai jarak permukaan yang terukur.

Pada 29 Desember, pemeriksaan `mod-aeronautics` serta 174 tes fisika dan 484 tes Aeronautics lulus secara serial dan offline. Satu benchmark fisika diabaikan. Uji Water Wheel memeriksa jarak bebas, kompresi parsial, batas maksimum, kedua arah redaman dan hilangnya kontak. Pengaruh distribusi massa masih perlu diterapkan.

## Milestone 66 — putaran roda saat menggelinding dan selip

Putaran ban di kapal mengikuti `WheelMountBlockEntity` Offroad 1.3.3. Saat terangkat, setiap tick 20 TPS mendekatkan kecepatan putar 20% ke sasaran poros yang sudah dikurangi rem. Arah poros X dan Z berlawanan. Saat menapak, kecepatan pusat roda sepanjang arah gelinding dan radius menentukan putaran. Pada es, gerak gelinding menyumbang 10% dan poros yang dihaluskan menyumbang 90%. Margin fisika 0,25 blok di bawah jangkauan visual tetap menerima gaya tanpa menghasilkan debu. Laju putar sementara tidak disimpan atau dikirim ke klien.

Pada 29 Desember, `cargo check`, 484 tes `mod-aeronautics --lib` dan 173 tes `aeronautics-physics --lib` lulus. Satu benchmark diabaikan. Uji putaran mencakup keempat arah horizontal, pengereman setelah terangkat, batu, es dan permukaan bercengkeraman tinggi. Animasi dudukan di darat, kalibrasi gaya serta pemeriksaan tampilan di LAN masih terbuka.

## Milestone 65 — titik suara dan debu ban

Setiap ban menyimpan titik dunia dari sinar suspensi terdekat selama satu langkah fisika. Jika jaraknya sama, sinar tengah diutamakan. Debu dan bunyi kerikil kini mengikuti titik itu, termasuk saat hanya satu sinar samping menyentuh tepian. Pelepasan ban menghapus kontak lama. Tidak ada perubahan format simpanan atau paket. Efek kerikil dan debu ini tambahan Tachyon. Kesesuaian audio dengan Offroad masih perlu diperiksa dalam permainan.

Pada 29 Desember, `cargo check`, 484 tes `mod-aeronautics --lib` dan 172 tes `aeronautics-physics --lib` lulus. Satu benchmark diabaikan. Uji server memakai kapal miring 90 derajat dan satu blok di depan sinar samping, lalu memastikan efek berhenti setelah kontak hilang.

## Milestone 64 — tiga sinar kontak suspensi

Sesuai `WheelMountBlockEntity.computeMaxExtensionToTerrain`, satu sinar berawal di pusat roda dan dua lainnya satu blok ke depan dan belakang mengikuti kemudi serta rotasi kapal. Jangkauan tiap sinar lima blok. Kontak lebih dekat dari 0,05 blok atau dengan proyeksi normal ke atas kapal di bawah 0,5 diabaikan. Jarak terpendek menentukan kompresi. Acuan mengambil bahan dan normal dari sinar valid terakhir dalam urutan negatif, tengah, positif. Gaya pegas mengikuti normal itu. Batas fisika mencakup 0,25 blok setelah ujung suspensi. Roda yang jauh dari permukaan tidak memberi gaya.

Pada 29 Desember, `cargo check` dan 483 tes `mod-aeronautics --lib` lulus. Di `aeronautics-physics --lib`, 172 tes lulus dan satu diabaikan. Uji baru mencakup kemudi setelah kapal berputar 90 derajat, dua bahan pada ketinggian berbeda, dinding, jarak minimum dan batas kontak. Bentuk blok dunia menyediakan normal muka. Jalur sederhana `step_wheels` yang hanya menerima predikat padat mengasumsikan normal ke atas kapal. Kontak dengan kapal lain dan kalibrasi gaya masih terbuka.

## Milestone 63 — gesekan roda menurut permukaan

Pada langkah fisika kapal, server mengambil bahan dari blok pemilik bentuk tumbukan yang terkena sinar suspensi. Ini mencakup puncak pagar di atas sel pemilik. `WheelMountBlockEntity` Offroad 1.3.3 memberi koefisien efektif 0,1 pada es, 0,145 pada gerinda, 0,325 pada lumpur dan 1 pada batu. Blok dalam `sable:frictive` seperti pasir jiwa memberi cengkeraman lateral 1,65. Traksi dan pengereman sepanjang arah gelinding dibatasi pada 1. Tag aktif dapat menambah blok. Bila tag tidak tersedia, pemetaan memakai daftar bawaan Sable 2.0.6. Penggantian penuh tag dan properti fisika kustom dari paket data belum ditangani.

Pada 29 Desember, `cargo check` dan 483 tes `mod-aeronautics --lib` lulus. Di `aeronautics-physics --lib`, 169 tes lulus dan satu diabaikan. Uji baru membandingkan rasio gaya penggerak, rem dan gesekan samping sekaligus memastikan daya dukung vertikal tidak berubah karena permukaan. Koefisien dasar gaya dan redaman masih memakai penyetelan Tachyon. Pengujian di dunia dan di atas kapal lain masih terbuka.

## Milestone 62 — impor ban Wheel Mount dari `CurrentStack`

Offroad 1.3.3 menyimpan ban dengan `ItemStack.saveOptional` pada `CurrentStack`. Tachyon memindahkannya ke slot nol `Items` saat pemuatan chunk, pemulihan kargo, migrasi peta lama atau pertukaran langsung. Jika kedua rekaman berisi ban, seluruh komponen harus cocok. Jumlah selain satu, slot lain, jenis ban tidak dikenal dan komponen yang salah bentuk menghentikan migrasi tanpa menimpa data. Pengaturan suspensi dan komponen privat tetap tersimpan.

Pada 29 Desember, `cargo check` dan 482 tes `mod-aeronautics --lib` lulus secara serial dan offline. Tiga tes baru meliputi pemulihan sebelum chunk diperbaiki, penulisan yang ditolak, dua rekaman identik atau bertentangan, pendaratan dan pengembalian tepat satu kali. Pengujian memakai host Rust dan data NBT sintetis. Dunia hasil impor serta pengembalian saat inventaris penuh masih perlu diuji.

## Milestone 61 — kekuatan suspensi Wheel Mount

Panel di atas dudukan memakai skala Offroad 1.3.3 dari 5 sampai 180 dengan nilai awal 10. Di darat, arahkan kunci pas ke panel. Di kapal, klik panel dudukan. Kedua jalur memakai `ScrollValue` seperti `ScrollValueBehaviour` Create 6.0.10. Nilai dalam kargo diutamakan saat perakitan dan muat ulang. Kapal lama tanpa nilai itu memakai pengali tersimpan yang dikonversi ke skala baru. Server menahan perubahan kargo, bunyi dan snapshot bila penyimpanan kapal gagal.

Pada 29 Desember, `cargo check` dan 479 tes `mod-aeronautics --lib` lulus. Di `aeronautics-physics --lib`, 167 tes lulus dan satu diabaikan. Semua perintah memakai `--offline -j 1`. Tes mod memakai `--config profile.test.package.mod-aeronautics.codegen-units=512` setelah LLVM kehabisan memori pada 256. Dua tes baru memeriksa pembukaan panel dan sasaran di darat serta siklus ubah, gagal simpan, muat ulang, mendarat dan rakit ulang dengan ban berkomponen. Tampilan dalam game, kecocokan fisika dan interaksi dua pemain belum diverifikasi.

## Milestone 60 — varian cairan pada Docking Connector

Port dock menerima bentuk sumber dan aliran dari keluarga cairan yang sama jika seluruh komponen cocok. `CFluidType.equals` memeriksa `Fluid.isSame` dan patch komponen. Pengisian yang memindahkan cairan menyimpan ID kiriman terakhir. Penolakan saat tangki penuh atau komponen berbeda mempertahankan isi semula. Migrasi menghapus salinan Java hanya jika jenis, komponen dan jumlah sesuai dengan tangki penerima yang sudah terisi.

Pada 29 Desember, kedua tes awal gagal saat dock menolak 325 mB untuk tangki darat dan 150 mB untuk cadangan kapal. Setelah perbaikan, `cargo check` dan 477 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Kompilasi ulang tes memakai `--config profile.test.package.mod-aeronautics.codegen-units=256` setelah LLVM kehabisan memori. Uji mencakup air, lava, Levitite Blend serta air berkomponen saat pengiriman, muat ulang dan pendaratan. Host uji menyediakan pemetaan keluarga. Pipa di dunia nyata, codec komponen lengkap dan inisiasi transfer dari kapal masih perlu diuji.

## Milestone 59 — model Wheel Mount setelah pemuatan dan pendaratan

Saat chunk dimuat, kargo dipulihkan atau peta ban lama dimigrasikan, server menyelaraskan ID model `MountedTire` dengan item pada slot roda. Slot kosong menghapus model lama. Perbaikan mempertahankan komponen privat item dan pengaturan mount. Jika slot rusak, data dibiarkan utuh. Penulisan yang ditolak dapat dicoba lagi saat dimuat ulang.

Pada 29 Desember, `cargo check` dan 475 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji awal gagal karena Small Tire mendarat dengan ID model lama. Uji ulang mencakup empat ukuran ban, Crushing Wheel, Water Wheel, Flywheel, Large Water Wheel, Rockcutting Wheel dan Mechanical Roller. Setiap varian melewati pemasangan di darat, perakitan, pemuatan ulang, pendaratan, lepas-pasang di kapal, dekode snapshot dan pengembalian item bernama tanpa duplikasi. Uji kedua mencakup penolakan penulisan dan penghapusan model usang. Tampilan aktual, kemudi, gesekan dan suspensi masih perlu dibandingkan di game.

## Milestone 58 — pemulihan `Feet` dan perpindahan pangkal

Saat `Extension` dan `Target` valid, dock membaca `Feet` linear 0–1 dari NBT Simulated. Posisi native tersimpan didahulukan. Perubahan nilai kaki juga memperbarui kolom Java yang semula valid. Perakitan dan pendaratan memindahkan posisi gerak ke alamat baru di dalam transaksi penyimpanan. Klien menerima koreksi untuk alamat lama dan baru setelah perubahan berhasil. Alamat pasangan Java belum dipakai untuk mengunci sambungan.

Pada 29 Desember, `cargo check` dan 473 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji simpan tepat setelah kapal terangkat awalnya gagal karena kaki sisi darat kehilangan posisi tertutup penuh. Setelah perbaikan, kedua ujung membuka dari 1,0 ke 0,85 pada tick pertama. Uji lain memeriksa NBT lama, kaki di luar rentang, penggantian blok, gagal simpan dan pemulihan setelah pendaratan. Masih perlu membandingkan animasi dua klien dengan dunia Java.

## Milestone 57 — kaki pengunci saat pemain masuk

Server mencatat posisi linear keempat kaki dock selama bergerak. Nilai berubah 0,15 per tick dan berbalik dari posisi terakhir saat sambungan lepas. Pemain yang masuk menerima status kunci lalu posisi dan arah kaki yang masih bergerak melalui `DockFeet`. Klien menggunakan nilai linear untuk membuka dan menguadratkan nilai untuk menutup, sesuai `getFeetRotation`. Paket tambahan hanya diperlukan untuk posisi antara saat pemain masuk. Gerak piston utama tetap terpisah.

Pada 29 Desember, `cargo check` dan 470 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji mencakup penyimpanan di tengah gerakan, dua arah, klien baru pada pasangan darat dan kapal, interpolasi, penolakan paket rusak serta batas 512 alamat. Impor `Feet`, perpindahan alamat saat perakitan dan perbandingan visual dua klien masih terbuka.

## Milestone 56 — komponen cairan Docking Connector

`CFluidType` dan `SingleTank` membandingkan komponen saat mengisi dan menguras tangki. Dock kini menyimpan `Tank.Variant.data` dari Java sebagai `components` di tangki asal dan tujuan Tachyon. Komponen yang dihapus tetap ditandai. Tangki generik tidak membuka sisi transfer karena penulisnya hanya menyimpan ID dan jumlah. Port `FLUIDS` khusus tetap tersedia dan melaporkan izin pengisian hanya ketika ada pasangan.

Pada 29 Desember, `cargo check` dan 467 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Dua uji memakai air dengan dua nilai `minecraft:custom_data` dan penghapusan `minecraft:custom_name`. Uji memeriksa konflik impor, deduplikasi, pengisian, pengurasan sebagian, kegagalan simpan, pemuatan ulang dan pendaratan. Validasi struktur NBT belum mencakup seluruh codec Java. Perbandingan alias cairan sumber dan aliran serta pengujian pipa di game masih terbuka.

## Milestone 55 — port item Docking Connector

Kapabilitas `ITEMS` pada pangkal darat mengikuti `DockingConnectorSoloInventory` dan `DockingConnectorDuoInventory`. Saat terlepas, slot 0 hanya mengeluarkan barang lokal. Saat terkunci, slot 0 menunjukkan isi penerima di seberang dan menerima kiriman, sedangkan slot 1 mengeluarkan barang lokal. Transaksi antarport darat langsung memperbarui kedua tampilan dan membedakan komponen pada item sejenis.

Untuk kapal, pengirim mencadangkan barang sesuai ruang tersisa di tujuan. Jika pengirim ikut terangkat, menu kapal melindungi slot keluar sampai terkirim. Pengirim di darat dapat mengambil kembali cadangan setelah pasangan lepas. Antrean lama tanpa alamat tetap berfungsi.

Pada 29 Desember, `cargo check` dan 465 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Tiga uji baru mencakup pergantian slot saat terkunci, pembatalan transaksi bertingkat, pembatasan kapasitas, kepala yang dilepas, penggantian pangkal, gagal simpan, pendaratan dan pengiriman antarkapal setelah pengirim terangkat. Hopper nyata, rotasi sisi, waktu pengiriman dan inisiasi otomatis dari kapal masih perlu diuji.

## Milestone 54 — port cairan Docking Connector

Kapabilitas `FLUIDS` pada dock darat menampilkan satu tangki lokal 1.000 mB. Mengikuti `DockingConnectorTank`, pengisian membutuhkan pasangan terkunci dan pengurasan mengambil cairan lokal sekalipun sambungan lepas. Di antara dua pangkal darat, transaksi host langsung memperbarui sisi penerima. Antrean lama masih dapat dikirim.

Karena penyimpanan kapal berada di luar transaksi host, cairan menuju kapal dicadangkan untuk ID dan posisi konektor tujuan sampai pertukaran berikutnya. Jika sambungan putus, pengirim dapat mengambil sisa cadangan sesudah menguras tangki penerimanya. Konektor pengganti tidak mendapat cadangan itu.

Pada 29 Desember, `cargo check` dan 462 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Dua uji mencakup air dan lava, kapasitas, waktu kontak, transaksi bertingkat, penggantian blok, gagal simpan, pengiriman ulang dan pelepasan saat mendarat. Uji pipa nyata, cairan berkomponen, inisiasi di kapal dan waktu transfer lintas kisi masih terbuka.

## Milestone 53 — migrasi isi Docking Connector

Saat pangkal dimuat di darat atau kargo kapal dipulihkan, `Inventory.item` pada indeks 0 dan `Tank.Amount` bersama `Tank.Variant.Fluid` masuk ke slot dan tangki penerima Tachyon (indeks 1). `DockingConnectorDuoInventory` dan `DockingConnectorTank` membaca hasil kiriman dari sisi lokal. Migrasi satu arah ini mengosongkan nilai asal setelah dipindahkan, mempertahankan antrean keluar, komponen item dan metadata lain. Salinan identik tidak dijumlahkan. Konflik, jumlah di luar kapasitas 1.000 mB dan komponen cairan yang belum didukung membatalkan migrasi isi.

Pada 29 Desember, `cargo check` dan 460 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Tiga uji memakai data sintetis untuk memastikan isi tidak dikirim balik, tidak muncul lagi setelah diambil, tetap utuh saat perakitan gagal dan terpisah dari kiriman keluar setelah pendaratan. Periksa impor dunia nyata dan port otomatisasi. Penulisan kembali isi ke format Java belum tersedia.

## Milestone 52 — posisi piston dari NBT Simulated

Pemuatan pangkal di darat, perakitan dan pemulihan kapal lama membaca pasangan float `Extension` dan `Target` dari `DockingConnectorBlockEntity`. Nilai linear 0–1 dibulatkan ke langkah terdekat dari sepuluh langkah. Tujuan harus 0 atau 1. Data gerak asli Tachyon yang sudah tersimpan didahulukan. Selama bergerak di darat dan saat mendarat, NBT impor yang valid diperbarui bersama `IsPowered` sesuai tujuan efektif. Posisi `Feet` dan alamat pasangan Java belum dipakai untuk membangun kunci.

Pada 29 Desember, `cargo check` dan 457 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Tiga uji memakai NBT buatan berdasarkan pembacaan bytecode Simulated lokal. Cakupannya meliputi pembalikan, muat ulang dengan data chunk yang lebih lama, penolakan pendaratan, pengawetan baterai dan data lain, serta nilai di luar batas dan tak hingga. Belum ada uji impor dunia Java lengkap.

## Milestone 51 — pemulihan dock saat perakitan gagal

Callback perubahan blok selama perakitan dan pendaratan kini membiarkan indeks dock aktif tetap utuh sampai penyimpanan berhasil. Sebelumnya penghapusan sementara pangkal menghilangkan posisi piston dan bacaan komparator meskipun blok dikembalikan.

Pada 29 Desember, uji baru gagal sebelum perbaikan karena setelah langkah keenam dan empat tick tambahan piston masih belum mencapai ujung. Setelah perbaikan, 454 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji juga memeriksa waktu kontak, jumlah suara, nilai 15 segera setelah kegagalan kedua dan ketiadaan pemberitahuan komparator berulang. Ulangi dengan host nyata dan pengamat LAN.

## Milestone 50 — ruang bebas di antara dua kapal

Pemeriksaan ruang untuk layar, Auger dan Portable Engine menggunakan panjang piston kapal tetangga saat ini. Bentuk piston ikut berputar terhadap pusat massa. Dua permukaan boleh bersentuhan tanpa menembus satu sama lain.

Pada 29 Desember, 453 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji dua kapal miring menerima batas tepat pada langkah 5, menolak penetrasi pada langkah 6 dan saat kepala terpasang, lalu menerima lokasi yang sama setelah piston ditarik. Periksa gerak relatif, perbedaan sudut, piston darat dan waktu penerimaan paket di game.

## Milestone 49 — pemasangan di dekat piston kapal

Pemasangan Auger, Portable Engine, layar, pegas dan Merging Glue memeriksa sel yang sudah dimasuki piston pada kapal yang sama. Klik di luar kubus pangkal tidak lagi memasang benda di sisi pangkal. Pratinjau layar juga memeriksa ujung piston. Perlakuan ujung bergerak sebagai bagian yang tidak bisa menjadi penyangga tetap merupakan pilihan port yang perlu dibandingkan dengan Java.

Pada 29 Desember, 452 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji pemasangan Portable Engine memeriksa sisi dan muka piston pada langkah kelima, jumlah item dan kargo yang tidak berubah setelah penolakan serta pemasangan berhasil setelah ditarik. Periksa ruang bebas terhadap kapal lain dan ulangi dengan layar serta kedua jenis sambungan di LAN.

## Milestone 48 — bidikan piston pada kapal miring

Server menguji bidikan pada seluruh panjang piston kapal. Klien memetakan kepala yang terpisah ke posisi dan indeks kargo pangkal yang menghadapnya, sambil mempertahankan muka dan titik tumbukan di ujung piston. Ini juga memengaruhi pemeriksaan jarak dan halangan yang memakai bidikan kapal.

Pada 29 Desember, 451 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji membandingkan hasil server dan klien di kapal miring saat setengah langkah, saat langkah penuh sebelum dan sesudah kepala terpasang, serta saat sudah ditarik. Kedua sisi menolak jangkauan yang kurang 0,01 blok. Pengalihan kepala ke slot pangkal adalah pilihan port. Periksa pemasangan benda di sisi yang bergerak, Pick Block dan pembongkaran kepala di game.

## Milestone 47 — piston darat mendorong kapal

Rapier menerima bagian piston darat yang memasuki sel udara selama pemanjangan atau penarikan. Perubahan langkah membangunkan lambung di dekat muka piston, termasuk pada langkah terakhir penarikan. Data tumbukan sementara tidak mengganti blok dunia. Kepala dan magnet tetap menunggu tick ke-11.

Pada 29 Desember, 450 tes `mod-aeronautics --lib` dan 168 tes `aeronautics-physics` termasuk benchmark lulus dengan `--offline -j 1`. Uji server memeriksa posisi awal di landasan datar, dorongan pada langkah 5 dan 8, tidak adanya kepala dan pelepasan tanpa menarik kapal kembali. Pada landasan selebar satu blok, lambung uji bergeser menyamping hingga jatuh. Selidiki tepi landasan dan akurasi dorongan di game. Bentuk dinamis darat untuk pemain dan tali masih terbuka.

## Milestone 46 — tumbukan piston kapal selama gerak

Piston di kapal mengikuti kurva `smoothStep` yang dipakai gambar. Rapier menambah volume di luar pangkal tanpa mengubah massa dan membangunkan kapal yang bertumpu saat langkah berubah. Sampai kepala muncul pada tick ke-11, pangkal yang memanjang menahan pemain dan tali. Saat daya putus, kepala serta magnet langsung lepas dan volume pangkal menyusut bertahap. Klien memakai paket M44 untuk memperbarui bentuk lokal tanpa meminta snapshot penuh di tiap langkah.

Pada 29 Desember, 168 tes `aeronautics-physics` termasuk benchmark dan 449 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji mencakup arah berlawanan, kapal yang mulai terangkat sebelum terkunci, login saat piston bergerak, pelepasan, dua piston pada klien dan penyaringan dimensi. Tumbukan piston darat selama gerak serta verifikasi dalam game dan LAN masih terbuka.

## Milestone 45 — animasi piston utama di darat dan kapal

Importer v29 memisahkan pangkal biasa dan pangkal berdaya dari kedua piston. Model statis tetap lengkap untuk pratinjau dan cadangan. Jika keempat bagian tersedia dan memiliki permukaan, pangkal menggambar satu rakitan bergerak. Mesh statis pangkal dan kepala tidak ikut digambar. Pangkal memakai rotasi varian asli dan mengikuti orientasi kapal. Batang bawah bergerak setengah langkah dan pelat bergerak penuh mengikuti kurva M44. Kepala tetap tersedia untuk interaksi dan tumbukan.

Pada 29 Desember, `cargo check --offline -j 1 -p horizon-client --lib --bin tachyon-desktop` dan 448 tes `mod-aeronautics --lib` lulus. Dua uji importer dijalankan dalam biner Rust terpisah dengan fungsi konversi yang sama. Keduanya lulus, termasuk dua kali pemrosesan model dari JAR Simulated lokal, 24 varian pangkal dan enam varian kepala. Audit bundle lengkap belum diulang. Periksa hasil gambar, pencahayaan, pack yang kehilangan satu bagian, batas chunk, pergantian daya dan LAN di game.

## Milestone 44 — sinkronisasi langkah dan lengan samping dock

Server mengirim posisi awal dan akhir per tick hanya untuk piston yang bergerak. Setiap paket membawa paling banyak 512 alamat terurut per dimensi. Saat login, piston yang belum mencapai ujung mengirim posisi saat ini. Klien menginterpolasi langkah sebelum menerapkan `smoothStep` dari `SimMathUtils`. Engsel bawah bergerak setengah jarak pelat dan engsel atas mengikutinya penuh. Saat data gerak kedaluwarsa, lengan kembali mengikuti `extended` tanpa mengubah kunci.

Pada 29 Desember, 448 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji memeriksa batas paket, urutan posisi, login saat perakitan, langkah berikutnya di dua kisi, interpolasi mundur dan kedaluwarsa. Piston utama masih statis. Periksa jeda jaringan, sinkronisasi di batas chunk dan tampilan di game.

## Milestone 43 — gerak piston di kapal dan perpindahan antarkisi

Kapal dan darat memakai penghitung langkah yang sama. Piston kapal memerlukan daya lokal serta sel depan yang bebas. Kepala fisik, magnet dan kepala pada snapshot baru aktif satu tick setelah `extended`. Saat daya hilang, kepala dan kontak lepas pada tick itu juga. Perakitan dan pendaratan membawa posisi serta tujuan piston agar suara tidak diputar ulang. Simpanan kapal lama memakai nilai `extended` jika tidak menyimpan langkah.

Pada 29 Desember, 446 tes `mod-aeronautics --lib` (16 tes server dock) dan 168 tes `aeronautics-physics --lib` termasuk benchmark lulus secara serial dengan `--offline -j 1`. Uji mencakup dua kapal, halangan, pelepasan, perakitan dan pendaratan di tengah gerak serta muat ulang pada tick ke-10 sebelum kepala muncul. Periksa perpindahan saat kapal berputar di game, bentuk tumbukan parsial, animasi dan LAN. Penerusan langkah saat berpindah kisi merupakan pilihan port yang masih perlu dibandingkan dengan Java.

## Milestone 42 — waktu pemanjangan Docking Connector di darat

Piston darat menempuh 0,1 blok per tick selama muka bebas dan pangkal menerima daya. Sesuai urutan `DockingConnectorBlockEntity.tick`, `extended` aktif pada tick ke-10. Kepala, pencarian pasangan dan kontak tersedia mulai tick ke-11. Pemutusan daya langsung melepas kontak. Suara dipicu saat tujuan gerak berubah. Kemajuan di tengah langkah tersimpan per dimensi, posisi dan arah.

Pada 29 Desember, 444 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`, termasuk 14 tes server dock. Uji baru membalik gerak sesudah enam tick, menyimpan setelah dua tick mundur, lalu memeriksa waktu kontak dan suara sesudah muat ulang. Piston kapal saat ini masih langsung memanjang. Animasi utama, tumbukan selama gerak dan pemeriksaan LAN masih terbuka.

## Milestone 41 — lengan dock terbuka di darat

Klien memasukkan pangkal Docking Connector ke indeks blok sekitar kamera yang juga dipakai burner dan Portable Engine. Lengan tetap terlihat saat tidak bertenaga atau belum berpasangan. Sudut kunci dari server tetap didahulukan. Pemindaian berbagi batas 512 posisi per tick, dengan jangkauan dasar sepuluh blok di setiap sumbu. Dock yang terkunci tetap memakai data M40 sampai jarak render 256 blok bila chunk tersedia.

Pada 29 Desember, 443 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji baru memeriksa penggantian blok, perpindahan kamera, pelepasan chunk dan perpindahan dimensi. Periksa lengan di luar area pemindaian, waktu muncul saat chunk dimuat dan hasil render pada perangkat nyata.

## Milestone 40 — kaki pengunci Docking Connector

Server mengirim perubahan penguncian kedua ujung per dimensi dan posisi lokal. Pemain yang bergabung saat terkunci menerima posisi akhir sesudah muat ulang. Klien menggerakkan empat kaki memakai langkah 0,15 per tick, interpolasi antartick dan sudut tutup kuadratik hingga 90°. Dua piston samping per kaki mengikuti engsel masing-masing. Ketiga model parsial berasal dari aset Simulated lokal. Posisi mengikuti orientasi kapal dan cahaya dunia. Di darat, tahap ini hanya menampilkan lengan selama terkunci atau membuka.

Pada 29 Desember, 442 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji mencakup gerak balik, enam arah pada kapal miring, kedua ujung setelah login, pelepasan dan ketiadaan paket berulang. Belum ada pengukuran di layar atau LAN. Piston utama masih memakai dua posisi statis. Waktu gerak, kontak dan tumbukan selama pemanjangan belum sesuai referensi.

## Milestone 39 — aturan server untuk cetakan Levitite

Tachyon membaca `break_blocks_on_levitite_crystallize` di bagian `[blocks]` pada `config/tachyon_aeronautics-server.toml`. Salinan di `serverconfig/` dunia mendapat prioritas dari Horizon. Nilai bawaan `true` mengikuti `AeroBlockConfigs`. Nilai `false` mempertahankan cetakan tanpa menghentikan pembentukan kristal. Server memakai nilai saat kristal terbentuk. Muat ulang yang tidak valid mempertahankan aturan terakhir dan penutupan dunia mengembalikan nilai bawaan.

Pada 29 Desember, 440 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji baru mengganti konfigurasi selama pertumbuhan, memeriksa clay, mud, packed mud dan coarse dirt, melindungi cetakan yang masih bersentuhan dengan sumber lain serta memeriksa posisi, volume dan nada suara kristal. Pemantauan berkas oleh host nyata, isi loot dan tampilan partikel perlu diuji dalam game.

## Milestone 38 — katalis Levitite Blend di tangan utama

Server menelusuri sumber cairan pertama yang terlihat, memeriksa penghalang darat dan kapal, izin membangun serta chunk aktif. Fire charge berkurang satu, flint and steel memakai satu daya tahan setelah penyimpanan berhasil, sedangkan obor, api unggun dan item Creative tetap utuh. Katalis biasa atau Soul memulai pertumbuhan aktif. Blok tetangga ikut menentukan apakah hasilnya Levitite atau Pearlescent Levitite. Panas pasif tetap memakai jeda yang lebih lambat.

Pada 29 Desember, 439 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Tiga uji baru memeriksa penghalang, air, aliran, izin, gagal simpan, pengulangan klik, alat patah, pertumbuhan sesudah muat ulang dan kedua hasil kristal. Jangkauan saat ini 4,5 blok di Survival dan 5 di Creative. Dua laporan klik pada sumber aktif tidak menghabiskan item kedua, sedangkan paket Java memproses biaya sebelum memeriksa pertumbuhan aktif. Uji atribut jangkauan, penggantian tag lewat datapack, host nyata dan LAN masih terbuka.

## Milestone 37 — replikasi dua muka Merging Glue

Setelah pasangan tersimpan, kedua snapshot kapal menyertakan model `simulated:merging_glue` dengan arah dan posisi lokal masing-masing. Bentuk tumbukan kosong. Data visual berasal dari pasangan saat muat ulang, sehingga pemain yang bergabung di tengah proses juga menerima kedua muka. Penggabungan, pembatalan atau pendaratan satu kapal menghapus tampilan yang tersisa. Nama yang dipindahkan ke kapal penerima kini ikut dikirim ke klien.

Pada 29 Desember, 436 tes `mod-aeronautics --lib` lulus secara serial dengan `--offline -j 1`. Uji keenam Merging Glue mendekode paket kedua kapal, memeriksa muat ulang, massa dan kargo awal, serta pendaratan yang ditolak lalu berhasil. Belum ada verifikasi gambar di layar, sorotan pilihan pertama, audio atau sesi LAN nyata.

## Milestone 36 — sambungan fisika Merging Glue

Rapier sekarang menahan kedua kapal dengan sambungan tetap selama pendekatan M35. Setiap tick, posisi titik kontak bergerak menurut `min(usia / 10, 1)^5`. Rotasi relatif memakai interpolasi sferis dengan bobot dua kali lipat hingga 1. Kerangka sambungan mengikuti pusat massa masing-masing kapal. Jika satu kapal tidak aktif, sambungan tidak menambatkan kapal lain ke dunia. Hilangnya penyangga atau terisinya sel lem membatalkan pasangan. Kunci dan pembacaan sinyal Docking Connector tetap terpisah.

Pada 29 Desember, 435 tes pustaka Aeronautics dan 166 tes fisika lulus secara serial dengan `--offline -j 1`. Satu benchmark fisika diabaikan. Uji server menjalankan 14 tick dengan dua kapal berbeda massa. Keduanya bergerak, celah kedua muka turun di bawah 0,4 blok sebelum penggabungan, dan peti akhirnya menghadap barat. Acuan memakai pecahan tick fisika. Port memperbarui sasaran sekali per tick server. Perbandingan lintasan, tabrakan di dekat medan dan bentuk visual tetap terbuka.

## Milestone 35 — Merging Glue antarkapal

Server menyimpan pilihan pertama per pemain. Klik utama dengan bola lendir atau item bertag `simulated:merging_glue` atau `c:slime_balls` memilih muka lokal kapal. Klik sambil jongkok membatalkan pilihan. Jarak maksimum bawaan 4 blok dihitung dari pusat penyangga di ruang dunia. Server menolak penghalang, sel terisi, arah campuran horizontal dan vertikal, dua muka atas atau dua muka bawah, serta dua titik di kapal yang sama. Pasangan yang berhasil disimpan menambah statistik pemakaian satu kali tanpa mengurangi tumpukan.

Setelah usia pasangan melewati 12 tick, kapal yang lebih ringan masuk ke kisi kapal yang lebih berat. Saat massa sama, kapal kedua bertahan. Transformasi memutar blok dan kargo, memindahkan zona lem, pegas, tali, plunger serta kursi, lalu membangun ulang lambung. Server mengirim penghapusan kapal lama dan snapshot baru setelah simpan berhasil. Pasangan dapat dilanjutkan setelah muat ulang. Mendaratkan salah satu kapal membatalkan pasangan.

Pada 29 Desember, 4 tes Merging Glue dan 434 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Cakupan meliputi halangan, pembatalan, pergeseran jarak, rotasi horizontal dan vertikal, urutan massa, perubahan isi kisi, dua titik gagal simpan, pemulihan dan pendaratan peti berisi 17 berlian. Tes pertama suite lengkap menemukan regresi pemeriksaan tag pada Gimbal dan Creative Blaze Cake. Keduanya lulus setelah pemeriksaan memakai keanggotaan item.

Pasangan native disimpan sebagai satu catatan tanpa menambah kargo. M35 masih memindahkan blok pada akhir waktu tunggu. Kendala fisika selama pendekatan, tampilan lem, pilihan tangan kedua dan perbandingan LAN masih terbuka. Satu kapal hanya boleh berada dalam satu pasangan. Untuk mencegah kehilangan data, penggabungan ditolak bila nama atau pilot berbenturan, atau bila kapal yang dipindah terikat bearing, membawa konektor docking, sedang dipegang, memiliki penampil kargo atau tombol mesin ketik yang ditekan. Fallback bola lendir tetap berlaku bila host tidak memuat tag mod. Uji override datapack secara terpisah.

## Milestone 34 — interaksi kepala konektor di darat

Pick Block pada `paired_docking_connector` memilih satu `docking_connector`. Kepala membutuhkan pangkal dengan arah berlawanan dan daya aktif untuk `canSurvive`. Pembaruan bentuk dari sisi pangkal menghapus kepala saat pangkal hilang atau berbalik. Memutus daya saja mengikuti proses penarikan biasa. Setelah pemain Creative berhasil menghancurkan kepala, server menghapus pangkal yang menghadap ke kepala itu. Survival mempertahankan pangkal.

Pada 29 Desember, 13 tes docking dan 430 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Tes memanggil hook host simulasi, termasuk Pick Block dengan permintaan data. Acuan menjalankan pembongkaran Creative sebelum kepala dihapus. Port menunggu keberhasilan penghapusan dan memeriksa arah pangkal agar tidak menghapus pengganti yang berbeda arah. Periksa urutan pembaruan tetangga, loot dan akses kepala kapal di game.

## Milestone 33 — tumbukan kepala Docking Connector di kapal

Kepala yang memanjang mengisi satu sel di depan pangkal. Bentuk acuan menutupi dua sel termasuk pangkal, yang sudah ada di lambung. Rapier menambahkan tumbukan dan memperluas batas pencarian medan tanpa menambah kargo, massa atau inersia. Server membangun ulang bentuk lambung dari snapshot saat status konektor berubah. Mematikan daya dermaga melepas sambungan, tetapi kepala kapal tetap keluar selama kapal masih memasok daya.

Pada 29 Desember, 7 tes fisika docking, 11 tes server docking, seluruh 428 tes `mod-aeronautics --lib` dan 166 tes `aeronautics-physics --lib` lulus secara serial. Satu benchmark fisika diabaikan. Tes memeriksa penyangga vertikal yang ditarik, tumbukan tali di server dan snapshot yang diterima pemain terlambat. Tumbukan pemain di LAN, pembongkaran kepala, animasi dan perbandingan kontak kapal miring tetap terbuka.

## Milestone 32 — pengiriman FE saat pengirim ikut terangkat

Jika konektor darat ikut menjadi kapal setelah menerima FE tetapi sebelum pertukaran, kedua kapal sekarang dapat menyelesaikan pengiriman saat terkunci kembali. Hanya cadangan dengan ID kapal dan posisi lokal tujuan yang cocok yang dikirim. Energi yang sebelumnya sudah tersimpan tetap di masing-masing konektor. Ini memperbaiki antrean M23. Mesin yang sudah berada di kapal masih belum bisa memulai pengiriman baru melalui port FE.

Pada 29 Desember, 11 tes Docking Connector dan 428 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Tes merakit kedua kapal, menolak penyimpanan, mencoba ulang dan memuat ulang. Pengirim tetap memiliki 120 FE dan penerima berubah dari 700 ke 8.700 FE tepat sekali. Transfer langsung dan uji LAN masih terbuka.

## Milestone 31 — statistik gigitan terakhir

Ketika Portable Engine menghabiskan kue, setiap pemain yang tubuhnya memotong kotak 17 × 17 × 17 berpusat di mesin mendapat satu poin. Kapal memakai pusat mesin setelah transformasi ke koordinat dunia. Gigitan sebelumnya dan penolakan penghapusan blok di darat tidak memberi poin. Pada 29 Desember, 21 tes terfokus dan 427 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Host uji memeriksa dua penerima sekaligus, batas kotak, dimensi lain, entitas nonpemain, kegagalan menulis dan kapal yang berpindah setelah dimuat ulang.

Paket konten `simulated` memiliki namespace Java. Registrar native hanya menerima namespace milik runtime, sehingga ID port adalah `tachyon_aeronautics:portable_engines_fed`. ID ini berbeda dari `simulated:portable_engines_fed` dan belum ada migrasi. Server dan klien harus memuat daftar statistik yang sama. Perlu uji scoreboard LAN, penyimpanan pemain dan format Meals. Layar statistik umum host masih memakai daftar bawaan.

## Milestone 30 — bahan bakar dan superheat otomatis

Mesin darat dan kapal membaca waktu peleburan dari `neoforge:furnace_fuels` atau bahan bakar host. Saat mulai memakai satu item, mesin memeriksa nilai positif dalam `create:superheated_blaze_burner_fuels` untuk menggandakan RPM. Durasi tetap mengikuti waktu peleburan. Blaze Cake biasa yang hanya terdaftar pada peta superheat tidak dapat menyalakan mesin sendiri. Creative Blaze Cake tetap memakai interaksi M22. Wadah kembali ke slot saat item terakhir habis.

Mod menyediakan entri dasar untuk Blaze Cake pada peta superheat serta tag `#aeronautics:envelope` pada peta peleburan (100 tick). Paket dunia dapat menggantinya. Pada 29 Desember, 21 tes terfokus dan 427 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Host uji mengubah isi peta di tengah pembakaran. Mesin mempertahankan 64 RPM sampai bahan bakar berikutnya, lalu turun ke 32 dan berhenti. Pemuatan tag dan `/reload` di server nyata, pengisian hopper serta pengembalian ember lava di game masih perlu diperiksa.

## Milestone 29 — lapisan panas Portable Engine

Renderer memakai tujuh model `heated` atau `superheated` dari paket lokal di atas mesin statis. Saat mesin menyala, mulut dan kedua bagian palka langsung terang. Kekuatan empat bagian knalpot mendekati target sebesar 2% selisih per tick ketika memanas dan 10% ketika mendingin. Klien menginterpolasi kekuatan dan pose kapal setiap frame. Lapisan diperbesar 0,2% untuk memisahkan kedalaman dari permukaan dasar. Importer tetap v28.

Pada 29 Desember, 20 tes terfokus dan 426 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Pemeriksaan `simulated-reference.jar` lokal menemukan 14 model dengan tekstur tersedia dan koordinat serta rotasi elemen yang cocok dengan bagian dingin. Tes mengukur alpha, pemilihan model, pencahayaan, transformasi kapal dan pendinginan. Tampilan piksel, arah bagian statis terhadap poros, sebaran cahaya, jangkauan dan gerakan palka serta pipa belum diverifikasi di game.

## Milestone 28 — RPM sumber untuk efek mesin

Kecepatan yang dihasilkan mesin memperhitungkan arah poros, `ScrollValue` dan superheat. Klien kapal menerima `EngineSpeeds` sesudah snapshot, termasuk saat masuk terlambat. Data ini terpisah dari pengukuran poros supaya mesin yang masih membakar bahan bakar tetap mengeluarkan asap dan bunyi ketika poros macet. Koneksi ke server lama tetap memakai pengukuran poros bila paket tambahan tidak tersedia. Paket baru tidak mengubah format lambung atau instrumen.

Pada 29 Desember, 18 tes terfokus dan 424 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Tes mencakup siklus Creative Blaze Cake, muat ulang dan login, poros macet, indeks salah, duplikat serta RPM di luar mode mesin. Pengiriman paket diuji lewat host simulasi. Uji dua klien LAN dan perbandingan waktu dengan acuan masih terbuka.

## Milestone 27 — asap knalpot Portable Engine

Klien menguji dua lubang knalpot secara terpisah setiap tick mesin berjalan. Peluang asap tiap lubang 25%. Pusat emisi berada 3/16 blok di atas pusat mesin, setengah blok ke arah poros dan setengah blok ke samping. Pose kapal memutar ketiga arah tersebut. Acuan memakai sumber acak terpisah untuk sebaran. Port memakai satu generator lokal khusus asap dan membatasi emisi ke mesin yang terlacak dalam jarak 16 blok.

Pada 29 Desember, 17 tes terfokus dan seluruh 423 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Cakupan meliputi ambang peluang, koordinat dua lubang, sebaran posisi dan kecepatan serta orientasi kapal. Asap pada mesin macet, nyala saat palka terbuka dan pemeriksaan tampilan di game masih terbuka.

## Milestone 26 — suara putaran Portable Engine

Klien menghitung sudut per mesin dengan kecepatan yang mendekati target sebesar 1/8 selisih per tick. Setelah sudut melintasi 45 derajat dalam tiap seperempat putaran, `puff` melemah secara linear sampai delapan blok. `ambient` memiliki peluang 5% per pulsa dan volume 0,8. Mesin darat memakai pemindaian bertahap yang sama dengan burner dan tag sinkronisasi mesin. Mesin kapal mengikuti titik lokal dan RPM poros dari paket penggerak.

Pada 29 Desember, 422 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Uji memeriksa dua arah pada 32 dan 64 RPM, ambang jarak, probabilitas, posisi kapal miring, penyaringan dimensi dan penghapusan kapal. Posisi awal pemindaian darat, kecepatan poros ketika macet, pengacakan lokal dan fase setelah mesin berhenti masih perlu dibandingkan dengan acuan. Belum ada uji dengar langsung.

## Milestone 25 — penyalaan Portable Engine

Perubahan `lit=false` ke `lit=true` memicu satu `simulated:block.portable_engine.activate` di pusat mesin dan dua partikel api dari belakang, 0,53 blok dari pusat dan 0,1 blok ke bawah sebelum sebaran acak. Arah dan posisi ikut berputar bersama kapal. Volume berada di kisaran 0,125–0,25 dan pitch 0,5–0,75. Sebaran api memakai RNG lokal yang diturunkan dari dua hasil acak suara. Acuan membuat sumber acak tersendiri untuk partikel.

Pada 29 Desember, 12 tes mesin dan seluruh 420 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Host uji menangkap parameter suara dan partikel pada mesin darat serta kapal miring, termasuk penolakan perubahan blok. Uji dengar dan tampilan langsung, bunyi mesin berjalan, asap dan animasi masih terbuka.

## Milestone 24 — integrasi ballast Create Submarines

Saat `create_submarine` tersedia, port `FLUIDS` tangki ballast menerima air biasa di keenam muka. Satu tangki menampung 8.000 mB. Penulisan menyamakan `Tank.Fluid` pada tangki impor dengan `fluids[0]` native dan mengikuti transaksi host. Dua volume positif yang bertentangan menutup port sampai data diperbaiki. Setelah tangki dikuras, pengangkatan ulang tidak mengembalikan air lama.

Pada 29 Desember, 419 tes `mod-aeronautics --lib` dan satu tes ballast `aeronautics-physics` lulus secara serial. Tes memeriksa lava, batas kapasitas, pembatalan bertingkat, pengangkatan, muat ulang, pendaratan, referensi blok lama dan gaya pada kapal miring. Pengujian port memakai host simulasi. Sambungan pompa, ventilasi, pemeriksaan air sekitar dan uji langsung masih terbuka.

## Milestone 23 — energi Docking Connector

Konektor darat menerima energi hanya jika pasangannya terkunci. `Battery.Energy` menampung hingga 10.000 FE dan dapat dikuras setelah sambungan lepas. Dua konektor darat menulis ke baterai lawan dalam transaksi pemanggil. Energi yang sudah diterima tidak dikirim balik saat keduanya diam.

Untuk tujuan kapal, konektor darat mencadangkan energi dalam ruang kosongnya sendiri dengan ID kapal dan posisi lokal tujuan. Pertukaran kargo berikutnya menyelesaikan pengiriman. Penolakan simpan mengembalikan cadangan untuk percobaan berikutnya. Jika kapal lepas sebelum pengiriman, pengirim bisa menguras cadangan tersebut secara lokal. Penundaan ini dan batas ruang pengirim berbeda dari transfer langsung di acuan. Port FE untuk mesin di kapal, transfer antarkapal dan uji LAN masih terbuka.

Pada 29 Desember, 10 tes Docking Connector dan seluruh 417 tes `mod-aeronautics --lib` lulus dengan `--offline -j 1`. Cakupan meliputi pembatalan transaksi, batas kapasitas, penggantian blok, pelepasan, kegagalan simpan, muat ulang dan pendaratan.

## Milestone 22 — Portable Engine di darat dan kapal

Pada 29 Desember 2026, penempatan 16 warna memakai poros horizontal tetangga atau arah pandang pemain. Saat menyelinap, mesin menghadap sebaliknya. Di kapal, arah dihitung di koordinat lambung dan penempatan menggunakan pemeriksaan ruang serta transaksi inventaris yang sama dengan Auger.

Mesin memakan `minecraft:cake` tepat di belakangnya setiap 60 tick dunia. Setiap gigitan memberi 100 tick bakar setelah pemilihan kecepatan, menandai `EatingCake` selama satu tick dan memicu suara makan. Gigitan ketujuh menghilangkan kue. Di kapal, perubahan bentuk dan penghapusan masuk dalam pembaruan kargo bersama mesin. Creative Blaze Cake dapat dipakai berulang untuk menyalakan mesin tanpa batas, mengaktifkan superheat, lalu mematikannya. Besar putaran dari keadaan mati mengikuti 32 → 64 → 0 RPM. Slot bahan bakar tetap utuh.

Semua 414 tes `mod-aeronautics --lib` lulus secara serial, termasuk 11 tes terfokus Portable Engine. Uji memasang mesin di kapal miring, menolak penyimpanan dan penghalang, memuat ulang kue yang tersisa satu gigitan serta mendarat tanpa kue. `cargo check --tests` terhenti saat `horizon-mod-vocab` kehabisan memori. Uji pustaka memakai cache kompilasi terpisah. Peta bahan bakar superheat otomatis Create, statistik gigitan terakhir, animasi, kesesuaian stres serta uji langsung tetap terbuka.

## Milestone 21 — Analog Transmission di darat dan kapal

`server/analog.rs` membaca daya tetangga di darat dan jaringan onboard di kapal. Perubahan kekuatan antara dua nilai positif ikut memperbarui `Signal` meski `powered` tetap aktif. `Oversaturated` mencatat pelepasan roda gigi samping akibat putaran berlebih. Kedua nilai ikut tersimpan dalam data blok saat perakitan, muat ulang dan pendaratan.

Kedua jalur memakai `create_kinetics::solve_with_analog_transmissions`. Sinyal 0 memberi rasio gigi 1, sinyal 1–14 memakai `(15 − sinyal) / 16`, dan 15 melepas gigi samping. Poros lurus tetap terhubung. Bila penggerak samping akan memaksa poros melampaui 256 RPM, solver melepaskan gigi itu dan menghitung ulang jaringan. Beban memakai RPM pada poros masing-masing. Konflik dua motor berlawanan tetap menghasilkan kemacetan.

Pengujian serial pada 28 Desember 2026 dan verifikasi ulang pada 29 Desember dengan `--offline -j 1` meluluskan 2.653 tes `create-kinetics`, 208 tes `mod-create`, 165 tes `aeronautics-physics` dan 408 tes `mod-aeronautics`. Dua tes diabaikan. Kasus baru mencakup dua urutan posisi motor, transmisi berantai, sinyal yang berubah, arah pemasangan dan muat ulang kapal. Perbandingan stres dengan acuan, tampilan dan uji langsung masih terbuka.

## Milestone 20 — validasi crate Aeronautics

Catatan ini merangkum perubahan kerja terbaru pada 28 Desember. `cargo test -p mod-aeronautics --lib` lulus dengan 405 tes, termasuk 10 tes transport auger. `aeronautics-physics` lulus 165 tes dengan satu benchmark diabaikan. Integrasi hopper langsung dan perilaku fallback capability host masih menunggu validasi.

- **Auger.** Shaft dan Cog memakai node kinetik yang sesuai. Satu slot NBT mengikuti blok saat kapal diangkat atau mendarat. Di kapal, item diambil dari inventori hulu dan berpindah antar-auger menurut tanda RPM. Di darat, Shaft mengekspos slot 0 pada empat muka yang tegak lurus sumbunya. Auger kosong menarik sampai 16 item dari capability `ITEMS` hulu dengan arah muka yang cocok. Item berpindah antar-auger dan tetap di auger terminal ketika jalur berakhir di peti. Cog darat tidak memiliki port eksternal. Tes unit melewati orientasi sumbu, kedua tanda RPM, batas batch, port tertutup untuk Cog/sisi tak sah, transfer parsial, rollback dan pemulihan kapal. Tes tersebut memakai host uji. Integrasi langsung hopper serta perilaku fallback capability host belum diverifikasi.
- **Analog Transmission.** M20 memperkenalkan rasio roda gigi di kapal. M21 menambahkan blok darat dan menyatukan perhitungan keduanya.
- **Portable Engine.** Enam belas warna memiliki slot bahan bakar dan pembaruan `BurnTime` di dunia serta kapal. Bahan bakar memakai waktu bakar item host, ember lava menyisakan ember, dan flag panas tersimpan mengubah target RPM. Komparator di darat dan di kapal membaca sisa waktu bakar beserta bahan bakar dalam antrean. Sinyalnya 0 saat kosong, 1 untuk 1–199 tick dan bertambah satu setiap 200 tick sampai 15 pada 2.800 tick. Superheat otomatis, umpan cake, efek dan siklus lengkap mesin masih terbuka.
- **Docking Connector.** Dua kanal item dan dua tank fluida menjadi mailbox masuk/keluar untuk pasangan yang terkunci. Transfer dua arah dipulihkan bila salah satu sisi gagal disimpan. M23 menambahkan energi dari konektor darat. Animasi, audio dan playtest LAN masih terbuka.
- **Plunger Launcher.** Backtank Copper dan Netherite yang dipakai di slot punggung memasok udara untuk tembakan. Tembakan memakai 9 unit udara, termasuk sisa positif terakhir. Tidak ada pengisian otomatis Backtank dari mesin pada worktree ini.
- **Ballast Create Submarines.** Saat mod tersedia, tank terdaftar dengan kapasitas 8.000 mB. Data air yang dikenali dari format impor atau capability fluida native diproyeksikan ke kapal. Gaya ballast bertambah sesuai volume air. Tank penuh menarik ke bawah dengan gaya setara berat 75 unit massa, tank setengah penuh setara 37,5, dan tank kosong tidak menambah gaya ballast. Gaya mengarah ke bawah di dunia dan diterapkan di pusat tank. Torsi dihitung dalam koordinat lokal kapal. Otomasi pompa dan ventilasi, pemeriksaan air sekitar dan uji langsung masih terbuka. M24 membatasi isi tangki ke air.
- **Gimbal, diagram dan merging glue.** Klik kanan tanpa jongkok memakai kunci pas untuk mengatur batas Gimbal dari −90° hingga 90° pada muka yang dituju, baik di kapal maupun di darat. Paket darat menyebut dimensi, posisi dan muka. Server memeriksa izin, alat, jangkauan dan penghalang sebelum menyimpan nilai ke entitas blok. Paket kapal tetap memakai ID kapal dan indeks blok. Diagram menampilkan tiga proyeksi untuk kapal maupun kelompok blok berlem di darat. Inspeksi darat tidak mengubah dunia atau data simpan. M35 menangani penggabungan dua kapal native. Periksa batas dan bukti uji di catatan milestone.

Suite `mod-aeronautics` dan `aeronautics-physics` terbaru lulus. Pemeriksaan hopper/capability pada jalur host dan playtest langsung tetap dicatat di [rencana playtest](aeronautics-playtest-followup.md#m20-serial-validation).

## Milestone 19 — Handle pemain, auger onboard dan redstone magnet

- **Handle pemain.** Seluruh 18 varian handle dapat dipakai untuk menarik kapal dengan menggerakkan pandangan. Handle aktif memancarkan sinyal onboard penuh selama tombol Use ditahan, lalu berhenti saat dilepas atau diklik ulang. Bentuk, klasifikasi interaksi dan sumber redstone memakai satu daftar varian.
- **Auger.** Shaft auger ikut jaringan poros onboard dan Cog memakai rasio cog kecil. Tes mencakup rangkaian dengan poros dan cog biasa, pembalikan arah, penyimpanan ulang, pendaratan serta pemindahan item di dunia dan kapal. Port Cog darat tetap tertutup. Integrasi hopper langsung dan perbandingan stres Create masih perlu diperiksa.
- **Redstone Magnet.** Jaringan onboard memberi setiap magnet sinyal analog 0–15. Solver menerapkan persamaan gaya dipol dan torsi pada pasangan magnet bertenaga di kapal yang berbeda dan berjarak kurang dari 8 blok. Arah muka menentukan kutub. Gaya pasangan berlawanan dan percepatan total dibatasi hingga 500 blok/detik² serta 50 radian/detik². Skala medan memakai nilai bawaan 1000.
- **Magnet darat.** Server membaca sinyal tetangga, memeriksa chunk dan identitas entitas blok sebelum memberi gaya pada kapal, lalu membuang pembacaan kedaluwarsa. `SignalStrength` dan `IsPowered` mengikuti jaringan kapal sesudah perakitan dan ikut tersimpan saat dimuat ulang dan didaratkan. Tes mencakup polaritas, batas jangkauan, gerak dua kapal, perubahan sinyal darat dan penghapusan jangkar. Kontrol medan, audio, visual dan playtest masih terbuka. Rumus dirujuk dari [MagnetPair.java di Simulated-Project](https://github.com/Creators-of-Aeronautics/Simulated-Project/blob/1080f2a98658bd4444586c5b8fd2d7776eadb4ab/simulated/common/src/main/java/dev/simulated_team/simulated/content/blocks/redstone_magnet/MagnetPair.java).

## Milestone 18 — Gimbal dan Navigation Table mengeluarkan redstone per sisi

- **Gimbal.** Data enam muka tersimpan di kargo dan diproyeksikan ke jaringan redstone kapal. Nilai tiap muka dibatasi 0–15, orientasi sensor mengikuti quaternion kapal, dan pembacaan terakhir ikut berputar ketika kapal mendarat.
- **Navigation Table.** Compass, recovery compass, peta bertanda dan magnet menentukan sasaran. Meja memperbarui sudut serta keluaran keenam muka di darat maupun kapal. Slot native dibawa sebagai kargo. Meja mengeluarkan daya kuat ke blok di atas hanya saat dipasang mendatar.
- **Verifikasi.** [Hasil M18–M19](aeronautics-playtest-followup.md#milestone-1819-verification) mencatat suite pada saat itu, termasuk raycast optik first-hit, penerimaan Laser Sensor menurut target dan muka benturan, batas dimensi pointer, oklusi lambung, konfigurasi lensa dan batas Gimbal di kapal. ValueBox Gimbal menyimpan batas ±90° per sumbu melalui kargo. Dukungan ValueBox darat ditambahkan pada M20 lewat paket tersendiri. Ray optik dengan filter ember cairan kini memeriksa perpotongan pertama dengan bentuk fluida, termasuk sel cairan tanpa collider blok, di darat maupun pada kapal. Setelah langkah fisika, server mengambil sampel semua sinar dalam satu dimensi sebelum memperbarui penerima. Tes memeriksa lambung terdekat, muka lokal penerima yang berputar di kapal lain dan penghentian sinyal ke darat ketika pointer kapal tidak lagi dilaporkan. Pemeriksaan bundle nyata dan playtest masih terbuka.

## Milestone 17 — Slider ValueBox pada layar kecil dan pembatalan sentuh

- **Create.** Rel menghitung ulang lebar berdasarkan layar pendek dan menyediakan ruang bagi sentuhan. Panel melepas judul atau petunjuk saat ruang vertikal sempit, sambil menjaga slider serta tombol dalam layar. Posisi seret tetap tersampel saat melewati rel. Pembatalan Android berhenti di posisi terakhir yang valid.
- **Aeronautics.** Slider kapal, layar ketinggian dan receiver mengecil sesuai layar pendek. Pemeriksaan batas ukuran memastikan tombol tetap berada di bawah rel. Panel kumparan inductor sekarang bisa disorot tanpa kumparan menjadi target interaksi. Garis ValueBox tetap redup di seluruh layar dan menonjol ketika kursor tepat mengenai kumparan.
- **Verifikasi.** 204 tes `mod-create` lulus dengan satu tes diabaikan dan 344 tes `mod-aeronautics` lulus. Pemeriksaan `horizon-client` Windows serta `aeronautics-physics` dan `mod-aeronautics` ARM64 juga lulus. Kompilasi aplikasi Android ARM64 penuh masih memerlukan header Android NDK di luar lingkungan lokal. Uji sentuhan fisik tetap perlu.

## Milestone 16 — Persistensi panas dan interaksi burner darat

- **Panas analog.** Server menulis perubahan satu kali per dimensi pada setiap tick yang memerlukannya. Jika penyimpanan gagal, nilai terakhir tetap tersedia dan server mencoba lagi tanpa mengulang suara penyalaan. Muat ulang dan perakitan tanpa sinyal baru memakai nilai tersimpan. Sinyal nol atau penggantian blok menghapus nilai tersebut.
- **Varian.** `HotAirBurnerBlock.useItemOn` pada bundle lokal 1.3.3 mempertahankan jumlah item di kedua tangan, termasuk dalam Survival. `#aeronautics:burner_fire` berisi `minecraft:coal_block`. `#minecraft:soul_fire_base_blocks` memilih api jiwa. Tachyon memeriksa izin bangun untuk perubahan yang nyata dan memutar suara hanya setelah penulisan blok berhasil.
- **Verifikasi.** [Hasil M16](aeronautics-playtest-followup.md#milestone-16-verification) mencakup uji server simulasi dan pemeriksaan kompilasi. Muat ulang dunia langsung, tampilan api dan suara masih perlu diuji di perangkat.

## Milestone 15 — Receiver kapal, auger dan burner darat

- **Receiver kapal.** Server mengirim isi kedua slot dan data pelat lewat pesan terpisah dari snapshot kapal. Klien menggambar pelat serta item frekuensi mengikuti pose blok, termasuk warna item. Periksa keenam muka, kapal miring dan klien yang bergabung belakangan.
- **Auger kapal.** Pemasangan dan pelepasan menyegarkan ujung rangkaian pada sumbu lokal. Edit yang gagal disimpan memulihkan data kapal dan inventori. Putaran, port Cog dan perpindahan item masih perlu diuji terpisah.
- **Adjustable Burner di darat.** State api mengikuti masukan redstone. Perubahan varian bahan bakar memerlukan izin membangun. Periksa transisi di dunia aktif dan setelah muat ulang, lalu dengarkan campuran suara dengan burner kapal.
- **ValueBox Create.** Penanda nilai lama tetap di dalam rel tanpa mengubah pengaturan saat panel dibuka. Shift-drag bisa mencapai batas atas ketika interval terakhir lebih pendek. Uji dengan mouse dan sentuhan pada ukuran GUI berbeda.
- **Bukti.** Sebanyak 342 tes Aeronautics dan 13 tes ValueBox di `mod-create` lulus secara lokal. [Catatan playtest](aeronautics-playtest-followup.md#milestone-15-verification) memisahkan uji kode dari hasil laptop M12 yang memakai commit sebelumnya.

## Milestone 14 — Orientasi sensor dan bentuk lensa

Optical Sensor dan Laser Sensor menghadap pemain saat dipasang. Shift membalik arah pengamatan. Saat melihat ke atas atau ke bawah, kedua blok mempertahankan putaran horizontal masing-masing. Importer v28 memakai bentuk seleksi yang sama di darat dan kapal. Lensa optik menonjol 2/16 blok. Laser Sensor memiliki lekukan 1/16 di samping lensa. Tabrakan badan tetap satu kubus. Pembacaan sinar serta sinyal keluaran masih terbuka.

Tes Aeronautics lulus 333/333. Seluruh 30 tes importer dan geometri lokal lulus, termasuk pemeriksaan titik model pada 24 varian per sensor dari bundle 1.3.3.

## Milestone 13 — Bidikan, resep optik dan suara burner

- **Panah pemasangan.** Pada [playtest Windows](aeronautics-playtest-followup.md#windows-laptop) ikon 18 × 18 masih menutupi tanda bidik. Ikon bersama Cogwheel, Large Cogwheel, Sail, Sail Frame dan Symmetric Sail kini berukuran 12 × 12 dengan pusat 15 piksel GUI dari bidikan. Tes memeriksa jarak bebas di 16 arah. Tampilan baru perlu diuji pada build Windows berikutnya.
- **Resep.** Importer v27 mengisi `#c:gems/amethyst` bila berkasnya belum ada, termasuk saat memperbarui instalasi tanpa JAR. Optical Sensor memakainya langsung. Laser Pointer dan Laser Sensor memakainya melalui `#simulated:laser_point_lens`. Kelima kelompok orientasi tersedia di setiap namespace, termasuk kelompok kosong.
- **Adjustable Burner.** Klien menggabungkan burner darat yang menyala dan burner kapal dalam radius sepuluh blok ke satu suara. Pencarian dibatasi hingga 512 posisi per tick dan berhenti saat area selesai diindeks. Status daya darat hanya membedakan hidup dan mati. Volume analog dan uji dengar masih terbuka.
- **Validasi.** Empat pustaka mencatat 3.327 tes lulus dan dua diabaikan. Seluruh 29 tes importer dan geometri lokal lulus.

## Milestone 12 — Receiver kapal dan sambungan auger

- **Receiver kapal.** Panel mengikuti pemancar terdekat dan daya receiver. Setiap lima tick server mengirim perubahan ke pemain yang membuka panel. Sebelum menyimpan, server memeriksa kembali identitas kapal, indeks, posisi lokal, arah, dimensi, izin dan jarak dari pemain, termasuk saat duduk di kapal kedua. Kegagalan simpan memulihkan data lama.
- **Auger di darat.** Segmen sejenis pada satu sumbu memperbarui bagian awal, tengah dan akhir saat dipasang atau dilepas. Auger Shaft mengenali Funnel yang menghadap keluar dan Chute biasa di atas atau bawah. Port Cog, transportasi item serta pembaruan sambungan di kapal belum tercakup.
- **Hasil.** 329 tes Aeronautics lulus. [Pemeriksaan M11](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51952033204) lulus untuk desktop dan Android ARM64 tanpa pengemasan native. [Playtest Windows](aeronautics-playtest-followup.md#windows-laptop) memisahkan hasil versi awal dari pengujian lanjutan.

## Milestone 11 — Tuas dan pengaturan jarak

- **Physics Assembler.** Importer v26 menyelaraskan poros tuas pada tinggi 7/16 blok dengan putaran 45°. Tangkai dan kepala tuas bisa dibidik terpisah dari rel, termasuk dalam posisi terkunci di kapal. Tabrakan badan tetap sama. Rel HUD menyesuaikan ukuran layar. Jarak satu tarikan penuh di Android kini 32 dp. Pembatalan sentuhan mengabaikan posisi akhir dari sistem.
- **Modulating Linked Receiver di darat.** Klik di luar slot frekuensi untuk membuka panel 182 × 99 dari bundle lokal. Gulir angka, tahan Shift untuk langkah puluhan, seret angka vertikal atau penanda horizontal. Batas 1–256 blok dikirim bersama setelah 20 tick tanpa perubahan atau saat ditutup. Server memeriksa izin, dimensi, blok dan jarak kuadrat maksimum 20. Panel menampilkan jarak pemancar aktif terdekat.
- **Validasi.** Empat pustaka mencatat 3.317 tes lulus dan dua diabaikan. Seluruh 28 tes importer dan geometri lokal lulus. Periksa [skenario jarak dan jaringan](aeronautics-playtest-followup.md#linked-receivers) saat bermain. M12 melanjutkan editor ke kapal. Clipboard dan uji dua klien masih terbuka.

## Milestone 10 — Efek suara dan bentuk auger

Importer v25 menambahkan bagian tengah tanpa tutup pada Auger Shaft dan Auger Cog. Bentuk di darat dan kapal memakai 24 kombinasi per blok. Sembilan pemicu [efek suara](aeronautics-registry-1.3.3.md) mencakup Plunger Launcher, Docking Connector, Linked Typewriter dan burner kapal. Uji lokal mencatat 316 tes Aeronautics dan 27 tes importer serta geometri lulus. Periksa penyambungan auger dan dengarkan perpindahan suara di dua klien.

## Milestone 9 — Kursi dan bidikan kapal

Create Seat mempertahankan reservasi pemain ketika kapal diangkat sebelum tick kursi berikutnya. Jika penyimpanan gagal, reservasi tetap berlaku. Duduk, mendarat lalu langsung merakit ulang tidak memberikan kendali kemudi kepada penumpang. Kamera, gambar penumpang dan asal sinar interaksi memakai tinggi duduk yang sama dalam koordinat kapal. Tabrakan tetap memakai titik di atas bantalan.

Uji pustaka lokal mencatat 311 lulus di Aeronautics dan 202 lulus di Create, dengan satu diabaikan. Periksa kursi di darat, perpindahan, posisi mata saat miring dan penumpang kedua melalui [skenario perangkat](aeronautics-playtest-followup.md#playtest-on-26-december-2026).

## Milestone 8 — Receiver dan interaksi

`21ffca42ec` memperbaiki kompilasi Gearshift dan melengkapi dua receiver serta renderer Borehead. Pada `61a0e47e1e`, pengujian lokal mencatat 310 uji Aeronautics dan 201 uji Create lulus, satu diabaikan. Seluruh 25 uji importer dan geometri memakai bundle 1.3.3 lokal dan lulus. [GitHub Actions](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51940617164) lulus pada `61a0e47e1e`, termasuk build native ARM64.

- **Linked Receiver.** Dua blok menyimpan salinan satu item per slot frekuensi dan membaca warna item. Versi arah memakai sudut terhadap bidang muka. Versi modulasi memakai batas awal 8–64 blok dan mencatat pemancar aktif terdekat. Keduanya memilih nilai tertinggi setelah pembulatan ke atas dan hanya menyalurkan daya langsung ke penyangga. `mod_create::link_transmitters` menyediakan nilai masing-masing pemancar untuk [uji receiver](aeronautics-playtest-followup.md#linked-receivers). M11 menambahkan editor jarak di darat. Clipboard dan tampilan slot di kapal masih terbuka.
- **Borehead.** Renderer menampilkan pelat dan putaran roda pemotong di kapal. Uji mencakup 12 orientasi, arah putaran, cahaya dan pemulihan sesudah macet. Bandingkan dengan [playtest dua klien](aeronautics-playtest-followup.md#levitite-and-borehead-checks).
- **Panduan pemasangan.** Pada [uji Android](aeronautics-playtest-followup.md#android-13-device-check) panah menutupi blok. `61a0e47e1e` menghapus garis pada blok dan memakai satu panah kecil di sekitar bidikan untuk Cogwheel, Large Cogwheel, Sail Create dan Symmetric Sail. Importer v24 memperbaiki tag pemasangan 16 warna Symmetric Sail.
- **Antarmuka dan lem.** Perubahan mencakup bingkai ValueBox, area seret penggeser dan penyatuan seleksi Honey Glue yang bersentuhan. Uji langsung di layar kecil, termasuk membatalkan tarikan dan memuat ulang dunia dengan dua bidang lem bersinggungan.

## Milestone 7 — Item melayang dan kepala bor kapal

- **Levitite (`fae944f0d1`).** Importer v23 menyiapkan animasi kilau jika delapan tekstur tersedia di bundle lokal. Hanya klien yang mengundi efek ini saat item bergerak. Untuk tumpukan 1–15 item peluangnya 5/64 per gerakan, untuk 64 item 54/64. Kilau tetap di sekitar posisi asal, bercahaya selama 16 tick dan berganti gambar pada usia 5, 9 dan 13 tick.
- **Konversi item.** Komponen pada tumpukan dapat mengganti atau menghapus pengaturan bawaan. Tujuan kosong atau tidak dikenal menghentikan hitung mundur. Hasilnya memakai jumlah asal dan komponen tujuan, lalu menonaktifkan konverter tujuan agar tidak berulang setelah muat ulang.
- **Borehead (`224c9af87f`).** Roda pemotong harus searah dan tersambung melalui sisi pada bidang di depan bearing. Jika dua kepala bor berbagi bidang, dudukan terdekat mendapat roda tersebut. Kapal memerlukan peti, peti jebakan atau tong. Sudut, laju bertanda dan waktu pemulihan mengikuti posisi dudukan saat indeks blok berubah. Progres pemotongan per target tidak ikut disimpan. Laju sasaran kepala bor seperempat kecepatan poros saat normal dan seperenam belas saat pemulihan. Bidikan dan tabrakan mengikuti bagian yang berputar.

[Uji item dan kepala bor](aeronautics-playtest-followup.md#levitite-and-borehead-checks) masih perlu membandingkan gambar bergerak, benturan, hasil tambang dan dua klien. Penggerak mandiri di darat, rakitan dengan lem dan inventaris lain masih terbuka. [Pemeriksaan cabang](#pemeriksaan-aeronautics-opsional-di-github-actions) sejak `d6cad6a13f` mencakup uji tambahan gerak item.

## Milestone 6 — Kristalisasi dan kontak rotor (`89a7703c75`)

- **Kristalisasi.** Server memeriksa sumber Levitite Blend setelah pembaruan cairan. Katalis biasa memulai Levitite, sedangkan api jiwa memulai Pearlescent Levitite. Hitung mundur awal dan jeda antarpercobaan masing-masing 10–39 tick. Peluang berawal dari nol dan naik 10 poin persentase per kegagalan pada sumber awal atau 20 pada sumber yang tertular. Hilangnya jenis panas yang sesuai selama hitung mundur awal membatalkan proses.
- **Penyebaran.** Setelah kristal terbentuk, sumber yang berbagi muka dapat ikut tumbuh mulai tick berikutnya. Jenisnya mengikuti bobot blok di sekitar sumber tujuan. Tanpa bobot, jenis asal tetap dipakai. Cetakan rapuh yang masih berbagi muka dengan sumber lain tetap utuh. Server menyimpan pertumbuhan per dimensi dan menunda pembacaan di batas chunk yang belum dimuat.
- **Kontak rotor di kapal.** Pemeriksaan antara dua tick memakai arah putaran dan sumbu giroskop. Satu poros memberi paling banyak satu koreksi per pemeriksaan. Di atas 32 RPM dalam kedua arah, koreksi posisi setelah dibatasi medan turun menjadi 20% dan perubahan kecepatan menjadi 25%. Batasnya 16 pose per rotor dan 8.192 kotak tambahan per pemeriksaan. Pose akhir tetap diperiksa.
- **Pemasangan layar.** Server memeriksa bentuk layar baru terhadap medan dan kapal lain pada sudut pemasangan. Bila tepi terhalang, item, simpanan dan paket tetap utuh. Uji mencakup sudut kosong, pagar dan bentuk rendah. Hambatan sepanjang satu putaran dan rotor mandiri di darat masih perlu dibandingkan dengan referensi.

## Directional Gearshift (`2c73035c81`)

Masukan kiri saja meneruskan putaran, kanan saja membaliknya. Kedua masukan aktif atau keduanya mati memutus keluaran. Sisi sumber tetap terhubung. Saat dipasang, Gearshift mencari poros tetangga. Berjongkok mengabaikan pilihan itu dan membalik letak terminal. Uji mencakup kedua ujung setiap sumbu, dioda terbalik, pergantian terminal di darat, data kapal dan pendaratan setelah muat ulang. Perilaku Analog Transmission berikutnya dicatat pada M21.

Cakupan di atas berasal dari kode dan skenario uji pada kedua commit. [Skenario perangkat dan LAN](aeronautics-playtest-followup.md#crystals-rotors-and-gearshift) masih terbuka. Hasil CI Milestone 5 hanya berlaku untuk revisi sebelumnya.

## Milestone 5 — Gerak dalam cairan, jukebox lokal dan roda

Uji lokal importer dan geometri lulus **23/23**. `aeronautics-physics` mencatat **143 lulus dan 1 diabaikan**. [Tachyon check 51899969320](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51899969320) lulus pada `7c69daab59`. Empat pustaka di CI mencatat **3.255 lulus dan 2 diabaikan** (143 fisika, 2.642 kinetik, 272 Aeronautics dan 198 Create). Secara terpisah, `swivel_world` lulus 1/1, uji terpilih `horizon-world` 4/4 dan `horizon-client` 3/3. Pemeriksaan desktop dan Android ARM64 serta build pustaka native ARM64 lulus. Angka fisika lokal dan CI mencakup uji yang sama.

- **Perangkat Android 13.** Pada [Z2352N](aeronautics-playtest-followup.md#android-13-device-check), build ARM64 `7c69daab59` berhasil mengimpor bundle 1.3.3 dan Create dari cache lokal. Di dunia Creative terpisah, pemain memperoleh ember Levitite Blend melalui `/give`, menuangnya dan melihat aliran. Pemain juga berhasil mewarnai Symmetric Sail putih menjadi merah. Panah pratinjau menutupi blok saat penempatan. Audio dimatikan. Pengisian kembali, mesin, kristalisasi dan LAN belum diuji dalam sesi itu.
- **Levitite Blend (`68f336cbc6`).** Pemain dan mob memakai kedalaman terbesar dari sumber dan aliran yang bersentuhan. Gravitasi berkurang sesuai kedalaman hingga nol pada satu blok. Berjongkok mempertahankan gravitasi. Redaman menyisakan setengah kecepatan tiap sumbu di cairan dalam. Pada atau di bawah ambang lompatan, sumbu vertikal memakai faktor 0,7 dan penyesuaian saat jatuh. Periksa gerak di tepi cairan, saat berlari, terbang dan menyentuh air atau lava sekaligus.
- **Cloud Skipper (`68f336cbc6`).** Importer v22 memulihkan rekaman jukebox ini dari bundle lokal pemain. Uji memeriksa event streaming, ukuran berkas, header Ogg, berkas hilang dan pengecualian lagu lain. Rekaman ini dihitung terpisah dari 102 sampel efek. Pemutaran, penghentian, komparator dan pengeluaran cakram perlu diuji di dalam game. Tidak ada rekaman dalam repo atau artefak CI.
- **Wheel Mount (`45aaa6a33f`).** Pemain memasang atau menukar satu item dari muka depan atau bawah, lalu melepasnya dengan tangan kosong. Slot tidak dibuka untuk hopper. Uji server memakai dunia simulasi, ban biasa serta Flywheel. Pengujian mencakup izin, komponen item, perakitan, muat ulang, pendaratan, mode Creative dan pembatalan saat penulisan gagal. Pemindahan slot ini belum membuktikan transfer umum lewat Docking Connector, pengembalian saat inventaris penuh, pecah blok atau dua pemain yang memakai dudukan bersamaan.
- **Simpanan dan gerak roda.** Slot tersimpan di `Items`. Klien darat menerima ID model `MountedTire`. Migrasi mempertahankan isi slot yang sudah ada dan melewati chunk yang belum dimuat. Empat ban dan [enam roda pengganti](aeronautics-registry-1.3.3.md#ban-dan-roda-pengganti) memakai radius berbeda. Daya samping mengarahkan tiap roda hingga 30°, dengan koreksi 40% per tick pada 20 Hz. Daya atas mengatur rem tiap roda. Bandingkan model, suspensi, daya cengkeram dan suara kendaraan di dua klien.

## Milestone 4 — Item, resep, cairan dan kebocoran balon (`37aa413cda`)

Empat pustaka mencatat **3.247 lulus dan 2 diabaikan**. Uji terpisah importer dan geometri lulus **22/22** dengan JAR lokal 1.3.3. Hitungan empat pustaka tidak mencakup suite `horizon-client` dan `horizon-world`. Hasil uji perangkat, pemutaran audio, mesin dalam game dan LAN perlu dicatat terpisah di [daftar playtest](aeronautics-playtest-followup.md#playtest-on-26-december-2026).

- **Resep dan pewarnaan mesin.** Importer v21 memulihkan [124 berkas resep](aeronautics-registry-1.3.3.md#resep-dan-hasil-penambangan). Uji membandingkan JSON 26 resep Create dengan referensi, termasuk jumlah dan tag fluida di tiap tahap. Untuk resep khusus Simulated, importer memilih serializer Rust `tachyon_aeronautics:portable_engine_dyeing`. Satu slot mesin dan satu slot pewarna Minecraft menghasilkan satu mesin dengan warna tujuan. Komponen mesin, termasuk nilai kerusakan dan penghapusan komponen, tetap tersimpan. Uji mencakup semua 16 warna. Pewarna dari mod lain dan progres kedua resep bertahap pada mesin masih perlu diperiksa.
- **Levitite Blend.** Importer menghapus deklarasi lama untuk pengganti padat dan ember generik. Satu deklarasi cairan membentuk sumber, aliran dan ember. Jeda aliran 25 tick, penurunan 2 dan jarak pencarian lereng 3. Sumber baru tidak terbentuk otomatis. Kontak mengubah sumber lava menjadi obsidian dan aliran lava menjadi kalsit. Create mengenali ember 1.000 mB. Periksa aliran, entitas di dalam cairan, suara saat menggunakan ember serta penyimpanan lama yang memuat blok atau item pengganti.
- **Aviator’s Goggles dan levitasi.** Kacamata di slot kepala membuka informasi mesin Create. Tekstur kepala dan cairan berasal dari instalasi lokal. Item End Stone Powder yang jatuh melewati gravitasi biasa dan menyisakan 85% kecepatan pada langkah redaman komponen. Kedua varian Levitite dan cakram Cloud Skipper memakai 93%. Air dan lava memiliki jalur gerak sendiri. Uji gerak ini terpisah dari pengukuran gaya angkat blok kapal.
- **Cloud Skipper.** Cakram yang cocok di Overworld pada Y 192–196 mulai melayang dengan kecepatan separuh. Komponen pada item menyimpan penghitung 60 tick. Saat penghitung mencapai nol, pemeriksaan berikutnya mengganti cakram dengan jumlah tetap dan memicu suara transformasi serta asap putih. Registrasi jukebox menyatakan durasi 225 detik dan keluaran komparator 12. Pada v21, jalur ini hanya memulihkan metadata lagu. Pemulihan rekaman dari bundle lokal dimulai pada v22.
- **Gust.** Hilangnya bagian kedap di atas batas isian udara panas dapat menghasilkan semburan dari muka terbuka. Di kapal, setiap semburan mengurangi isi gas dan memberi impuls berlawanan selama enam tick. Lokasi kebocoran menentukan torsi. Di darat, server memeriksa ulang lubang pada tick berikutnya dan mengirim efek suara serta awan. Perakitan dan rollback dikecualikan. Uji mencakup ketinggian lubang, arah, durasi dan chunk yang belum dimuat. Bandingkan beberapa lubang sekaligus, efek dan replikasi pada dua klien.

## Milestone 3 — Akumulator dan giroskop

- **Redstone Accumulator (`b5a0b7b209`).** Di darat dan kapal, daya belakang menaikkan muatan dan salah satu sisi menurunkannya, satu tingkat pada satu waktu. Kedua masukan bersama menahan muatan dan fase. Tanpa masukan, penghitung kembali ke 1. Batas bawaan 10 tick, minimum efektif 2. Langkah membandingkan penghitung sebelum menaikkannya. Keluaran depan memakai nilai 0–15 atau kebalikannya. Uji memuat ulang kapal di tengah hitungan, melanjutkan pengisian lalu memeriksa keluaran setelah mendarat. Penggeser interval pada layar sentuh serta animasi masih terbuka.
- **Gyroscopic Propeller Bearing (`2dd90525a0`).** Di kapal, sumbu bergerak ke arah atas dalam kerucut 12°. Perubahan vektor arah dibatasi 0,05 per tick pada 20 Hz. Di bawah 1 RPM, koreksi mengecil. Redstone atau 0 RPM mengembalikan sumbu ke posisi poros. Gaya, tabrakan, bidikan dan render mengikuti kemiringan yang sama. Paket kapal tanpa giroskop mempertahankan format lama. Uji mencakup pemasangan terbalik, putaran pecahan, penguncian dan paket campuran. Perakitan rotor tersendiri di darat dan clearance saat terhalang masih perlu diuji.
- **Verifikasi gabungan.** Empat pustaka mencatat 3.240 lulus dan 2 diabaikan. Pemeriksaan desktop lulus. Belum ada hasil Android khusus revisi ini. Pemeriksa registri pada `15c5923158` mencocokkan 328 entri, 124 resep dan 137 tabel loot blok terhadap bundle lokal.

## Milestone 2 — Symmetric Sail (`da0b7e4fb5`)

- **Pewarnaan.** Pakai pewarna pada layar di darat atau di kapal. Klik berulang pada warna yang sama memilih tetangga terdekat, kemudian mengisi bidang terhubung dalam batas pencarian Create. Sumbu setiap layar tetap sama. Server memeriksa izin, menyimpan perubahan kapal sebelum menyiarkan snapshot dan mempertahankan kecepatan serta fase rotor.
- **Hasil penambangan.** Importer v19 memulihkan tabel loot putih untuk 16 warna. Item berwarna lama tetap tersedia. Periksa penambangan Survival, Pick Block, inventaris lama dan tampilan rotor di dua klien sebelum menghapus item tambahan.
- **Verifikasi.** Empat pustaka mencatat 3.232 lulus, 0 gagal dan 2 diabaikan. Rinciannya 135 `aeronautics-physics`, 2.641 `create-kinetics`, 258 `mod-aeronautics` dan 198 `mod-create`. Uji terpisah importer, bentuk dan geometri lokal lulus 20/20. Pemeriksaan `tachyon-desktop` dan `tachyon-android` untuk `aarch64-linux-android` lulus dengan peringatan. `git diff --check` dan `python tools/check_public_tree.py` lulus. Lihat [skenario uji langsung](aeronautics-playtest-followup.md#playtest-on-26-december-2026) untuk batas bukti ini.

## Catatan implementasi sebelumnya

- **Tindak lanjut playtest** [Daftar uji Windows, Android dan LAN](aeronautics-playtest-followup.md#playtest-on-26-december-2026) mencakup bingkai dan sisi aktif ValueBox, seret slider, satu panah Cogwheel, arah kedua jenis Sail, kursi, bentuk tabrakan, rotor, Honey Glue dan tuas perakitan. Uji visual, suara di perangkat, latensi sentuh serta dua pemain langsung masih perlu dicatat terpisah.
- **Efek suara 1.3.3** Importer versi `18` memulihkan [102 sampel efek lokal](aeronautics-registry-1.3.3.md#audit-efek-suara) dan tekstur tuas. Pada kapal, `fx.rs` memeriksa RPM bilah setiap empat tick, memilih hingga delapan lapisan suara terdekat dalam radius 48 blok dan membaurkan dua suara bearing pada radius rotor 11–17 blok. Volume tiap lapisan dibatasi 0,85. Perubahan posisi atau nada yang besar memulai ulang lapisan. Perlu uji transisi dengan audio aktif dan verifikasi terpisah untuk rotor yang tetap di darat.
- **Kursi dan rotor** Penumpang yang duduk sebelum perakitan tetap menjadi penumpang. Pada kapal tanpa pilot, pemain pertama yang menaiki kursi bebas mendapat kendali. Paket `Riders` mengirim kursi lokal penumpang, termasuk kepada pemain yang baru bergabung. Model penumpang mengikuti rotasi kapal. Kamera menggeser titik mata menurut arah atas kursi dan pemain tetap bebas melihat. Kursi darat dipulihkan lewat antrean setelah pendaratan berhasil. Tabrakan bilah mengikuti posisi tiap tick. Kalibrasi dorongan dan kontak kontinu masih perlu dibandingkan dengan referensi.
- **Seleksi dan perakitan** Honey Glue menyatukan kotak bertumpuk atau berbagi muka, mempertahankan sudut kosong dan menyimpan bagian kotak dalam format lama. `server/sails.rs` menghitung pemasangan pada kisi lokal rotor. `shapes.rs` memisahkan bentuk seleksi dan tabrakan untuk blok yang dipetakan. Bandingkan orientasi dan perilaku blok lain per registrasi sebelum menyatakan kesetaraan penuh.
- **Inventaris registrasi 1.3.3** [Audit tiga namespace](aeronautics-registry-1.3.3.md) mencocokkan 141 blok, 139 item, 42 tipe entitas blok dan 6 tipe entitas dengan bundle ber-SHA-512 terverifikasi. Setiap entri memisahkan hasil impor, perilaku Rust, bukti pengujian dan celah tersisa. Pemeriksaan registri ini tidak menguji perilaku di dalam game.
- **Torsion Spring di kapal, 24 Desember 2026** Poros belakang menerima putaran sesuai `TorsionSpringBlock.hasShaftTowards`. Beban masuk 16 SU/RPM mengikuti `SimBlocks`. Poros depan terpisah dari jaringan masuk. Uji enam arah memeriksa motor di kedua sisi. Engkol 32 RPM berhenti karena kapasitas 256 SU tidak cukup untuk beban 512 SU dan kembali bergerak jika sisi masukan diputar menjauh. Poros depan memasok 8 SU/RPM saat menggulung atau berputar balik. Sudut awal yang dituju 90°, atau 1–360° dari `ScrollValue`. Saat masukan berhenti, redstone menahan posisi. Setelah sinyal hilang, pegas kembali ke nol dengan besar RPM terakhir. `TorsionSpringOutput` menyimpan posisi dan perintah putaran selama muat ulang, pendaratan dan perakitan kembali.
- **Torsion Spring di darat** Tabel jaringan Create memisahkan masukan belakang dari generator depan. Setelah pegas dimuat atau diputar, pegas menunggu hasil perhitungan jaringan pertama sebelum mengubah sudut. Ketika motor berbalik, pegas menyelesaikan langkah aktif lalu berhenti satu tick. Pegas yang diganti poros biasa tidak lagi memasok kapasitas.
- **Pengaturan sudut pegas** Bidik salah satu dari empat sisi dudukan di luar sumbu poros lalu tekan Gunakan. ValueBox di darat dan di kapal menampilkan batas 1–360° dengan tanda setiap 45°. Setelan awal 90°. Server menyimpan `ScrollValue` di entitas blok atau kargo. Uji di kapal memeriksa penyimpanan saat mendarat dan penolakan nilai di luar rentang, target keliru dan pemain terlalu jauh.
- **Komparator pegas di darat** Untuk poros timur–barat, sudut positif dibaca di sisi selatan dan sudut negatif di sisi utara. Untuk poros utara–selatan, sudut positif dibaca di sisi barat dan sudut negatif di sisi timur. Sinyal nol di bawah 0,99° dan pada poros vertikal. Di atas ambang, kekuatan dibulatkan ke atas menurut rasio sudut terhadap batas, maksimum 15. Uji memeriksa perubahan batas dan penghapusan blok.
- **Komparator pegas di kapal** Komparator yang menghadap langsung ke pegas membaca sudut dari tick mesin terakhir dan menyalurkan kekuatan penuh hanya ke depan. Uji 18° dari batas 90° menghasilkan daya 3 pada kopling depan. Sisi sebaliknya dan kopling di samping tidak menerima daya. Pegas tidak mengunci dirinya sendiri. Komparator membaca daya terbesar dari dua kabel samping atau blok redstone sebelum mengirim hasil ke depan. Dalam mode banding, masukan belakang 6 dengan samping 6 tetap memberi 6. Dalam mode pengurangan, masukan 6 dengan samping 4 dan 2 memberi 2. Mode diambil dari status blok saat perakitan dan muat ulang. Masukan samping dari repeater berdaya dibaca 15 hanya saat repeater menghadap komparator. Uji kapal memeriksa arah repeater dan status daya.
- **Redstone Inductor di kapal dan di darat, 25 Desember 2026** Mengikuti `getBackSignal`, `getSignal` dan `RedstoneInductorBlockEntity.tick` pada bundle 1.3.3. Hanya sisi `facing` menerima masukan. Sisi sebaliknya memancarkan daya langsung dan lemah sebesar `OutputSignal` atau 15 dikurangi nilai itu. Kabel terhubung di kedua ujung sumbu. Nilai mentah bergerak satu tingkat per interval `ScrollValue` (bawaan 10 tick). Interval nol menyalin masukan saat `DelayTicks` melewati 2. Nilai mentah dan penghitung bertahan saat kapal dimuat ulang dan mendarat.
- **Uji induktor** Setelah pendaratan, rangkaian langsung membaca 5 dan mencapai 6 pada interval berikutnya. Gagal menyimpan saat perakitan memulihkan 8. Di darat, masukan belakang 6 dan samping 15 menghasilkan 9 dalam mode terbalik. Perubahan penghitung saja tidak memberi tahu tetangga atau mengirim pembaruan klien. Seluruh 220 uji pustaka `mod-aeronautics` lulus pada tahap ini.
- **Pemasangan dan inversi induktor** Saat dipasang, sisi masukan menghadap pemain untuk keempat arah horizontal, termasuk saat berjongkok atau membidik dinding. Klik di darat dan di kapal memerlukan izin membangun. Berjongkok atau menggunakan kunci pas tidak membalik sinyal. Uji klik di darat memeriksa perubahan 4 menjadi 11 lalu 4 tanpa mengubah penghitung 7. Bunyi tuas memakai volume 0,3 dan nada 0,6 saat inversi diaktifkan atau 0,5 saat dimatikan. Seluruh 222 uji pustaka mod lulus. Pengaturan interval, efek visual dan uji langsung masih terbuka.
- **Bentuk induktor** Importer versi 17 mengikuti `SimBlockShapes.REDSTONE_INDUCTOR` untuk empat arah. Alas setinggi 2/16 blok dan kumparan mencapai 6/16. Kapal lama memulihkan bentuk saat dimuat. Seluruh 223 uji pustaka mod dan 11 uji importer dalam proyek uji terpisah lulus. Uji geometri yang membutuhkan data vanilla siap pakai dilewati.
- **Aturan ValueBox induktor** Pusat panel pada (8, 5.5, 8) dalam satuan 1/16 blok. Bidikan harus lebih dekat dari 4/16 blok. Tiga baris mewakili tick, detik dan menit. Nol pada baris tick mengikuti mode salin atau balik, sedangkan nol pada dua baris lain menjadi satu satuan. Tepat 1.200 tick, kursor menunjukkan 60 detik dan blok menunjukkan satu menit. Seluruh 2.638 uji `create-kinetics` lulus. Penyambungan ke klien dan server masih terbuka pada tahap ini.
- **Paket panel induktor** Server memeriksa izin membangun, jangkauan, bidikan panel dan penghalang di antara pemain dan induktor. Klik singkat membalik sinyal. Pilihan interval hanya mengubah `ScrollValue`. Uji memeriksa 4 detik di darat, 60 menit dan nol di kapal, pemulihan saat penyimpanan gagal serta nilai pada snapshot, muat ulang dan pendaratan. Seluruh 225 uji pustaka `mod-aeronautics` lulus.
- **Kontrol interval induktor** Bidik panel lalu lepas Gunakan sebelum enam tick untuk membalik keluaran. Tahan hingga tick keenam untuk membuka papan Create dengan nilai terakhir dari entitas blok atau snapshot kapal. Lepaskan tombol kanan untuk menyimpan, atau gunakan tombol konfirmasi untuk input sentuh dan tombol yang dipetakan ulang. Berpindah sasaran saat menahan, menutup tanpa konfirmasi atau berganti dimensi membatalkan pengiriman. Uji pustaka mencatat 227 lulus di Aeronautics serta 193 lulus dan satu diabaikan di Create. `cargo check` untuk `tachyon-desktop` lulus. Tampilan panel di dunia dan uji langsung masih terbuka.
- **Snapshot sinyal indikator induktor di kapal** Server mengambil `OutputSignal` dari NBT muatan dan mengirimkannya sebagai record tambahan yang kompatibel untuk klien lama. Decoder menolak record duplikat, blok bukan induktor, dan daya di atas 15. Uji snapshot memeriksa round-trip serta penolakan daya 16. Seluruh 228 uji pustaka `mod-aeronautics` lulus. Model indikator kapal kini dirender pada posisi 6-DOF dengan orientasi `facing` dan tint level sinyal. Tes render memeriksa empat arah serta warna 0 dan 15; suite pustaka `mod-aeronautics` lulus 229 tes.
- **Bidikan panel induktor** Garis kotak mengikuti permukaan kumparan di darat dan orientasi kapal saat dirender. HUD menampilkan interval beserta petunjuk klik dan tahan. Uji kapal miring 90 derajat memeriksa jarak bidik, alas, mode terbalik, interval 1.200 tick dan posisi keempat garis. Empat pustaka mencatat 3191 uji lulus dan 2 diabaikan. Teks pada permukaan kumparan, animasi, partikel dan uji langsung masih terbuka.
- **Dioda di kapal, 25 Desember 2026** `facing` menunjukkan arah masukan. Repeater di timur komparator harus membaca ke timur untuk mengirim daya ke barat. Ini memperbaiki orientasi terbalik pada `00ba15268a`. `onboard/diodes.rs` mengevaluasi sambungan langsung sesuai urutan ketergantungan. Komparator pengurangan menerima keluaran komparator samping sesudah perhitungan. Rangkaian 10 − (7 − 3) menghasilkan 6 meski urutan blok dibalik. Repeater belakang menguatkan masukan 1 menjadi 15 dan kembali ke nol saat sumber dimatikan. Jika masukan belakang tidak tercakup di jaringan kapal, repeater memakai status daya saat dirakit. Dioda yang memberi daya 14 ke batu tetap memungkinkan pembacaan pegas 3 di baliknya. Daya 15 mengalahkan pembacaan itu.
- **Batas uji dioda** Acuan lokal ialah `diode_input_signal`, `diode_alternate_signal` dan `comparator_calculate_output` di `horizon-world/src/level/redstone.rs` serta uji orientasi di `level/tests/redstone.rs`. Empat suite pustaka lulus 3.172 uji, 2 diabaikan. Pengujian ini memakai simulasi Rust. Siklus langsung belum dimodelkan dan keluarannya nol. Jeda tick, penguncian repeater, kabel di antara dioda, sumber daya kuat selain dioda pada penghantar, animasi dan uji langsung masih terbuka.
- **Pembacaan lewat penghantar, 24 Desember 2026** Saat perakitan, server menanyakan sifat penghantar blok di belakang komparator kepada level. Setelah kapal disimpan dan dimuat ulang, pegas 18° dari 90° menghasilkan daya 3 lewat satu batu, tetapi nol lewat kaca atau dua batu. Kapal lama yang belum menyimpan sifat penghantar perlu dirakit ulang untuk pembacaan ini. Empat suite mencatat 3.166 lulus dan 2 diabaikan.
- **Batas putaran pegas, 24 Desember 2026** `TorsionSpringBlockEntity.onSpeedChanged` menghitung batas masukan `TURN_ANGLE` menurut RPM teoretis. `Output.beginTurnTo` memberi poros depan batas tersendiri untuk satu gerakan, termasuk saat pegas kembali ke nol. Sisa sudut berkurang menurut RPM aktual. Poros depan bisa tetap aktif sampai durasi habis meski sudut sudah mencapai batas. Pengujian jaringan tanpa beban memeriksa putaran −25° dan rasio gigi yang memberi pegas kedua batas 50°. Uji kapal menyimpan posisi −18°, memuat ulang, lalu memeriksa posisi −25° dan penghentian propeler. Uji tabel darat memeriksa perubahan batas pada RPM tetap. Empat suite pustaka mencatat 3.162 lulus dan 2 diabaikan. Perbandingan memakai bytecode Simulated 1.3.3 dan Create 6.0.10. Skenario dalam game, persaingan beberapa sumber dan waktu pergantian instruksi masih perlu diuji.
- **Mode komparator di kapal, 24 Desember 2026** Gunakan komparator pada kapal untuk beralih antara banding dan pengurangan. Server memeriksa izin membangun, mempertahankan arah serta status daya, memperbarui mode pada kargo dan jaringan setempat, lalu mengirim snapshot kapal. Uji raycast server memeriksa bahwa penolakan izin tidak mengubah kargo, memutar suara atau mengirim paket. Setelah izin diberikan, klien menerima satu snapshot dengan mode baru dan server memutar bunyi klik dengan volume 0,3 dan nada 0,55. Empat suite pustaka mencatat 3.168 lulus dan 2 diabaikan. Uji interaksi langsung pada klien masih terbuka.
- **Verifikasi komparator dan putaran, 24 Desember 2026** Empat suite pustaka mencatat 3.164 lulus, nol gagal dan 2 diabaikan. Uji pegas macet memeriksa bahwa sudut tetap nol ketika RPM aktual nol. Perubahan batas masukan saat RPM tetap tidak memotong putaran aktif. Uji komparator memakai kabel dari dua tuas analog dan satu blok redstone. Pengujian langsung di Windows, Android dan LAN masih terbuka.
- **Verifikasi keluaran pegas** Uji pustaka lulus untuk `aeronautics-physics` (127), `create-kinetics` (2.634), `mod-aeronautics` (205) dan `mod-create` (192). Dua uji diabaikan oleh suite. `cargo check` untuk `tachyon-desktop` lulus. Kasus uji meliputi putaran −64 RPM hingga −45°, kopling terputus, poros macet, kegagalan simpan saat mendarat dan migrasi kapal lama. Belum ada uji langsung dalam game untuk pegas ini.
- **Physics Assembler** Bidik tuas dengan tangan kosong. Di Windows, tahan klik kanan lalu tarik sejauh 84 unit gerak mouse. Di Android, tahan 140 ms atau geser sedikitnya 12 dp setelah 80 ms. Jarak satu tarikan penuh 32 dp. Geseran lebih dari 18 dp sebelum 80 ms menggerakkan kamera. Lepas di tengah untuk membatalkan. Tarikan penuh hanya mengirim satu permintaan.
- **Indikator tarikan** Rel vertikal dari `simulated:gui/assembler` berada di kanan bidikan. Pegangan naik saat merakit dan turun saat mendaratkan kapal. Klien membunyikan `tick` dan `shift` sesuai posisi. Server menentukan hasil `assemble`, `disassemble` atau `fail` setelah memeriksa permintaan. Tanpa tekstur lokal, klien menggambar rel sederhana. [Uji tarikan dan pembatalan](aeronautics-playtest-followup.md#playtest-on-26-december-2026).
- **Kemudi dan kamera** Duduk di kursi pilot. Tahan tombol Gunakan sambil menggerakkan mouse untuk mengemudi. Roda kemudi mempertahankan posisi duduk. Kamera mengikuti posisi dan putaran kursi pada bingkai yang sama dengan kapal.
- **Impor Schematic** Seret berkas `.nbt` ke peluncur Windows. Di Android, pilih **Mod dan paket → Impor** atau **Impor berkas** pada layar lebar. Peluncur menyimpan salinan di `schematics/` dan menambahkan nomor bila namanya sudah ada. Berkas NBT mentah dan gzip dapat dibaca hingga 512 MiB sebelum dan sesudah dekompresi, dengan volume maksimal 4.000.000 blok sesuai batas Quill. Server khusus membaca folder `schematics/` miliknya sendiri. Tamu menerima pratinjau dari server dan berkas lokal tamu tidak diunggah otomatis.
- **Menulis dan mencetak** Buka Schematic Table, masukkan Empty Schematic ke slot pertama, lalu tutup menu. Jongkok dan gunakan meja dengan tangan kosong. Pilih berkas memakai `<` atau `>`, konfirmasikan, lalu ambil hasil dari slot kedua. Gunakan Schematic pada blok untuk menentukan posisi. Jongkok dan gunakan lagi untuk memutar 90°. Masukkan hasil ke slot pertama Schematicannon, bubuk mesiu ke slot kelima, dan bahan ke penyimpanan di sebelahnya. Creative Crate di sebelah mesin dapat memasok keduanya. Jongkok dan gunakan mesin dengan tangan kosong untuk memilih Play atau Pause.
- **Gas tetap** Saat mengemudi, ketuk `,` untuk mengurangi gas atau `.` untuk menambahnya. Di Android gunakan `Gas -` dan `Gas +`. Tiap ketukan mengubah gas 25 poin persentase dalam rentang -100% sampai +100%. Rem, maju atau mundur manual, pergantian kursi, keluar dari kemudi, perintah mendarat, membuka menu dan kehilangan fokus membatalkan setelan ini. Tuas gas di kapal menyimpan setelannya sendiri dan bisa kembali aktif setelah rem dilepas.
- **Instrumen pilot** Panel menampilkan kecepatan vertikal dan memberi peringatan saat kapal di udara turun setidaknya 6 m/s. Peringatan ini memakai kecepatan dunia tanpa mengukur jarak ke tanah. Bilah gaya angkat punya tanda 100% dan berwarna merah dari kanan saat gaya mengarah ke bawah. Pada layar sempit, panel memprioritaskan peringatan, gas dan tombol utama serta menyisakan ruang untuk peta mini dan kendali sentuh saat mengemudi di Android.
- **Panduan pemasangan** Pegang Rope Coupling dan bidik pengait untuk melihat jarak antarpin, batas di bawah 40 blok dan alasan sambungan ditolak. Pada tali terpasang, panel membandingkan panjang tali dengan lintasan melalui penopang. Gunting menampilkan petunjuk potong. Pegas menampilkan jarak antarpusat, panjang bebas, batas 9 blok saat memasang, pilihan setelan dan risiko putus. Kunci pas menampilkan petunjuk ubah ukuran. [Skenario uji langsung](aeronautics-playtest-followup.md#pilot-controls-and-attachment-guides-on-23-december-2026) mencakup dua bahasa dan kedua platform.
- **Fisika layar** Aliran udara pada setiap layar mengikuti gerak dan putaran kapal. Layar Create memberi gaya angkat sesuai arah permukaan. Layar simetris menahan aliran yang menembus bidangnya. Bingkai kosong tetap menambah massa dan hambatan lambung. Simulasi menghitung ulang gaya layar beberapa kali per tick saat diperlukan untuk meredam osilasi sayap ringan.
- **Smart Propeller** Tekanan mengikuti ketinggian tiap propeler. Engsel sumbu X mengompensasi gerak berguling dan sumbu Z mengompensasi gerak menukik atau mendongak hingga 45 derajat. Sejak versi 14, importer memisahkan dudukan, engsel dan bilah. Untuk pemasangan samping, daya masuk dari poros belakang. Arah dorongan mengikuti pembalikan putaran, rotasi dan pencerminan Schematic serta orientasi saat kapal didaratkan. Partikel mengikuti arah dorongan saat bilah melambat atau berbalik. Indikator gaya angkat memperhitungkan komponen vertikal dorongan. Koefisien gaya masih memakai kalibrasi Tachyon. [Skenario uji langsung](aeronautics-playtest-followup.md#sail-forces-and-smart-propellers-on-23-december-2026) mencakup Windows dan Android.
- **Tumbukan dudukan** Bentuk pegas tiga ukuran, pegas torsi, konektor dan winch mengikuti `SimBlockShapes` dari bundle 1.3.3. Sejak versi 13, importer dan kapal memakai bentuk yang sama dalam 48 kombinasi. Bidikan diuji di bagian kosong di samping pegas, setelah ukuran berubah, dan setelah pemuatan ulang.
- **Simpul pada dek** Simpul kendur kini menyapu bentuk lokal dek antarpose, termasuk slab miring yang naik. Gesekan mengikuti gerak dek dan gerakan diperiksa ulang di sudut. Bentuk kapal besar diindeks dalam kelompok empat blok saat diperlukan. Perubahan jumlah simpul saat gulung dan ulur mengikuti panjang pecahan antara tick. Respons ini visual di klien. Beban tali di server tetap bekerja pada pengait dan penopang dunia.
- **Winch dan tali** Rapier kini menyelesaikan batas panjang bersama gravitasi, kontak dan sendi lain. Titik acuan winch dunia bergerak sesuai panjang yang digulung selama satu tick. Dua kapal menerima tarikan berlawanan di posisi pengait. Uji beban vertikal pada -64 RPM memeriksa kenaikan 2,5 blok/detik, momentum saat motor berhenti dan penurunan ketika tali diulur. Dua tali juga diuji bersama pada beban jatuh 8 blok/detik.
- **Tali kendur** Klien menggambar simpul model tiap satu blok dan bagian pecahan di sisi winch. Dalam jarak 48 blok, maksimal 512 segmen terdekat bergerak dengan inersia dan gravitasi. Simpul menyapu permukaan blok dunia per sumbu. Selebihnya memakai kurva katenaria. Tumbukan simpul kendur masih visual di klien. Server memeriksa jalur antara pengait melalui maksimal delapan titik kontak pada bentuk tumbukan blok dunia. Tali tetap tersampir saat kedua beban turun melewati balok dan terlepas saat penopang hilang. Jalur yang terlalu rumit kembali ke bentang lurus. Tumbukan antarsegmen dan lilitan pada badan kapal masih terbuka.
- **Beban dan penyeimbang** Panjang yang terpakai di atas penopang mengurangi panjang bebas. Pada dua kapal, kedua ujung berbagi satu tegangan searah bentang masing-masing. Uji katrol memeriksa beban seimbang serta rasio massa 2 banding 1 di bawah gravitasi. Pada regangan lebih dari 25%, winch berhenti menggulung dan berderit dengan jeda acak 100 sampai 300 tick. Penguluran masih bisa dilakukan hingga batas jangkauan.
- **Inersia** Kapal asimetris memakai tensor inersia penuh untuk respons rotasi Rapier, pengait tali, pegas, kontak dan pengendali. Uji dua rangka L yang saling bercermin memeriksa putaran melintang berlawanan dari gaya pegas yang sama. Distribusi massa dibangun ulang dari blok saat memuat simpanan lama.
- **Pegas dan katrol bergerak** Rapier mengevaluasi ulang gaya dan torsi empat kali per tick saat pegas aktif atau dua kapal menggantung pada satu tali yang bertumpu. Input mesin serta timer putus tetap 20 TPS. Batas koreksi kecepatan katrol 18 blok/detik berlaku untuk seluruh tick. Dua winch dan satu pegas diuji bersamaan selama 480 tick. Uji dua kapal jatuh memeriksa pantulan dan pusat massa. Pegas putus mengembalikan satu item lewat transaksi. Penggantian blok tidak memberi item kedua. Perubahan ukuran dengan kunci pas membunyikan `create:wrench_rotate` setelah penyimpanan berhasil.
- **Pegas** Gaya linear dan torsi kini diterapkan sepanjang langkah fisika yang sama dengan gravitasi. Uji pegas besar dengan beban 80 kg memeriksa pantulan dan redaman selama 480 tick hingga mendekati perpanjangan setimbang 1,35 blok. Klien menggunakan tekstur pegas dari paket aktif, mengikuti orientasi dua dudukan dan memberi warna saat mendekati ambang putus. Heliks prosedural tetap tersedia bila tekstur tidak termuat.
- **Gas dan propeler** Gas panas dan uap mengikuti isi kantong, pemanasan dan tekanan. Ventilasi uap membaca sinyal masing-masing. Kecepatan bilah propeler kayu, andesit dan smart mengejar putaran poros saat mulai, berhenti atau berbalik. Gaya dorong, gambar, suara dan partikel memakai kecepatan bilah.
- **Cakupan verifikasi** Tiga suite pustaka offline mencatat 458 lulus dan 2 diabaikan. Uji terpisah pada importer dan geometri bundle 1.3.3 lulus. Windows #37 pada `8be52ac5c1` memperlihatkan pemasangan dasar tali dan pegas sebelum pembaruan simpul dan tekstur. Emulator #9 pada `5e717c5632` mencapai dunia dan kontrol sentuh. Windows #38 memperlihatkan pratinjau Sail, bingkai, roda gigi, Shaft dan gerakan winch. Bidikan pegas meleset karena kamera diputar sebelum teleport selesai. Skrip berikutnya menunggu posisi, barang di tangan, sasaran dan ukuran kedua ujung. Perbandingan dengan render Java, uji LAN langsung dan ponsel fisik masih terbuka.
- **Borehead dan Mounted Potato Cannon, 20 Desember 2026** Borehead Bearing kini masuk ke jaringan poros onboard dengan beban 8 SU/RPM per cutter. Progres penambangan target yang sama bertahan hingga 20 tick setelah roda meninggalkan area. Mounted Potato Cannon meneruskan RPM bertanda pada sumbu dudukan dengan beban referensi 2 SU/RPM. Rotasi pitch dan roll mempertahankan arah poros. Di dunia dan di kapal, Cannon menyimpan hingga 16 amunisi. Setelah terisi, pulsa redstone mengunci pemicu jika laras bebas. Pada tick ketiga setelah pemicu, satu amunisi menghasilkan satu tembakan atau satu rentetan sesuai jenisnya. Recoil di titik meriam mengubah kecepatan dan putaran kapal.
- **Audit Anchor 1.3.3** Dari 141 berkas blockstate di tiga JAR, tidak ada `anchor` atau `void_anchor`. Kelas `VoidAnchorBlockEntity` hanya memiliki konstruktor. `VoidAnchorRenderer` meneruskan pusat blok ke `EndSeaShadowRenderer` untuk efek visual. Tidak ditemukan registrasi blok, item atau tipe entitas blok di Simulated. Entri ini dikeluarkan dari antrean mekanik kapal. Buka kembali bila versi referensi menyediakan registrasi atau perilaku yang bisa diuji.
- **Animasi Mounted Potato Cannon di kapal, 24 Desember 2026** Snapshot awal dan pembaruan pose membawa muatan dan timer meriam, termasuk saat kapal diam. Laras memendek sesuai jarak penghalang, kedua pengembus bergerak berlawanan, roda gigi merespons RPM dan tembakan, serta amunisi muncul dan bergeser ke depan. Timer laras tetap berjalan setelah amunisi terakhir habis. Importer versi 16 menyediakan empat model dasar dan model bagian bergerak. Referensi animasi memakai `MountedPotatoCannonBlockEntity`, `MountedPotatoCannonRenderer` dan `MountedPotatoCannonVisual` dari JAR 1.3.3 yang cocok dengan SHA-512 di `fetch.rs`.
- **Verifikasi lokal meriam** `mod-aeronautics` 196 lulus dan `aeronautics-physics` 123 lulus dengan satu tes diabaikan. `cargo check` untuk `tachyon-desktop` Windows lulus dengan peringatan lama. Pemeriksaan CPU mengikuti tembakan terakhir dari snapshot hingga recoil mereda, memeriksa 12 kombinasi arah dudukan dan menolak pembaruan pose meriam yang rusak. Animasi pada blok yang sudah mendarat, playtest visual, LAN langsung, Android dan komponen model item khusus masih terbuka. Untuk sesi LAN baru dengan meriam, perbarui server dan semua klien agar format paket cocok. [Skenario uji meriam](aeronautics-playtest-followup.md#mounted-potato-cannon-vessel-animation-on-24-december-2026).
- **Verifikasi lokal pada 20 Desember 2026, dicatat ulang 21 Desember** Empat suite pustaka mencatat **3.026 lulus dan 2 diabaikan**: 71 `aeronautics-physics`, 2.627 `create-kinetics`, 144 `mod-aeronautics`, dan 184 `mod-create`. Sembilan tes terarah Cannon sudah termasuk dalam angka itu. Satu tes integrasi Swivel dan 11 tes importer bundle 1.3.3 dicatat terpisah. `cargo check` empat crate lulus dengan peringatan. Pemeriksaan `rustfmt --check` langsung lulus pada 29 dari 54 berkas; 25 lainnya menunjukkan perbedaan format lama, dan pembandingan baseline yang tersedia tidak menemukan perbedaan format baru. `git diff --check` dan `tools/check_public_tree.py` lulus. Tidak ada build klien desktop baru, playtest visual, LAN langsung, atau pengujian Android pada checkpoint ini.
- **Baseline historis** `e0a958682e` + upgrade penuh `mod-create` ke `leanwrldd/Create-Horizon` (`5dff5d42d7` / `0.1.6`), bump target Create Aeronautics ke **`1.3.3`** (`fetch.rs` + `aeronautics_port.rs` `VERSION = "9"`), dan **Tahap 4 Slice 1** (`AltitudeSensor` min/max Y & `VelocitySensor` max b/s terkonfigurasi via `ValueBox`) pada cabang `tachyon` ([issue #2](https://github.com/barkfart34-netizen/Tachyon/issues/2)).
- **Target mod referensi:** `create-aeronautics-bundled-1.21.1-1.3.3.jar` (berbasis **Create 6.0.10** + **Sable 2.x** `dev.ryanhcode.sable`, total **905 kelas Java top-level**: `simulated` 634, `aeronautics` 202, `offroad` 69). *(Di-upgrade dari `1.3.2` di `fetch.rs` dengan verifikasi SHA-512 Modrinth agar cocok dengan modpack penuh di [all-of-create-aeronautics-plan.md](all-of-create-aeronautics-plan.md).)*
- Uji LAN pada APK Playtest #36 dan Windows #27 berhasil untuk chat, reconnect, serah terima pilot, serta pendaratan dua blok. Pengujian memakai perintah chat dan dunia terpisah.
- **Plunger Launcher, 19 Desember 2026** Dua tembakan `simulated:plunger_launcher` memasang tali penarik pada blok dunia atau kapal. Jeda tembakan 4 lalu 16 tick. Gunakan sambil menunduk untuk melepas seluruh kait milik sendiri. Batas jarak 64 blok. Importer versi `12` mengganti item generik menjadi alat dengan 100 pemakaian. Server memeriksa lintasan, menahan simulasi ketika penopang belum dimuat, dan memberi impuls pada titik kait. Tag `20` menyinkronkan posisi lokal dan arah kait. Pasangan dapat mengikuti perakitan dan pendaratan kapal.
- **Verifikasi Plunger** Sebanyak **3.015 tes lulus, 0 gagal, 2 diabaikan**. Pemeriksaan empat crate dan `tachyon-desktop` Windows lulus dengan peringatan. Termasuk dua tes fisika, dua tes klien, enam tes server dan satu tes migrasi item baru. Model item bawaan terdeteksi dalam bundle 1.3.3. Gerak kait dan redaman masih berupa pendekatan, tanpa suplai udara Backtank. Lihat [skenario uji Plunger](aeronautics-playtest-followup.md#plunger-launcher-on-19-december-2026).
- **Docking Connector, 19 Desember 2026** Pasang dua `simulated:docking_connector` saling berhadapan dengan dua sel kosong di antaranya. Beri daya redstone pada keduanya. Magnet mempertemukan ujung dan sendi tetap Rapier mengunci kapal ke dermaga atau kapal lain. Masing-masing kapal mempertahankan muatan dan identitasnya. Putuskan daya di salah satu sisi untuk melepas. Komparator di darat membaca 15 saat terkunci. Importer versi `11` memisahkan model kepala piston dalam enam arah.
- **Verifikasi Docking Connector** Sebanyak **3.004 tes lulus, 0 gagal, 2 diabaikan**. Pemeriksaan empat crate dan `tachyon-desktop` Windows lulus dengan peringatan. Uji meliputi kegagalan simpan, pemuatan ulang, persaingan tiga konektor, paket pemain baru, dan 30 varian model. Transfer item, fluida dan energi, animasi kontinu, suara, tabrakan kepala bergerak, LAN langsung dan pengujian visual masih terbuka. Lihat [prosedur uji](aeronautics-playtest-followup.md#docking-connector-on-19-december-2026).
- **RopeWinch, 19 Desember 2026** Gunakan `simulated:rope_coupling` pada dua pengait berjarak kurang dari 40 blok. Satu `simulated:rope_winch` dan satu `simulated:rope_connector` dapat menggulung atau mengulur tali dengan daya Create. Dua konektor membuat tali dengan panjang tetap. Mengendap sambil memakai item membatalkan pilihan. Gunting memutus tali tanpa merusak pengait. Di Survival, pemasangan menghabiskan satu item dan pemotongan mengembalikannya.
- **Fisika dan sinkronisasi tali** RPM negatif menggulung dan RPM positif mengulur. Panjang dibatasi 1 sampai 40 blok. Kedua pengait ikut bersama penopang masing-masing saat dirakit. Server menyimpan pasangan di `ropes` dalam `vessels-v1.json`, menunda simulasi saat ujung belum dimuat, dan mengirim perubahan lewat tag `19`. Klien menggambar tali kendur, tanda regangan serta pratinjau dari pengait pertama ke tangan. Jalur bertumpu pada blok dunia dikirim saat titik kontak berubah. Animasi drum, zipline dan pembacaan Threshold Switch masih terbuka.
- **Regresi lokal RopeWinch** Pada `tachyon-aeronautics-kinetics` di atas `5f5e65df44`, **2.993 tes lulus, 0 gagal dan 2 diabaikan**. Empat pustaka menyumbang 2.982 tes, integrasi Swivel satu tes dan importer 10 tes, termasuk pemeriksaan 12 varian winch dan 12 varian konektor dari bundle 1.3.3. `cargo check` untuk empat crate dan `tachyon-desktop` Windows lulus dengan peringatan. Uji visual, LAN langsung dan sentuhan Android masih terbuka. Executable SpringLab lama sudah dihapus untuk menghemat penyimpanan. Lihat [prosedur dan hasil pengujian](aeronautics-playtest-followup.md#ropewinch-on-19-december-2026).
- **Spring, 19 Desember 2026** Tahap 4 kini mencakup pemasangan dua ujung `simulated:spring`, pengaturan panjang dan ukuran, simpan dan muat ulang, perakitan, pendaratan, serta impuls linear dan sudut pada 20 TPS. `crates/aeronautics-physics/src/spring.rs` menghitung gaya, redaman, dan ambang putus. `crates/mod-aeronautics/src/server/spring.rs` menangani interaksi, pemindahan ujung dan transaksi. Server memakai batas pemasangan 9 blok mengikuti klien 1.3.3. Pemasangan langsung pada kapal terbatas pada penopang kubus penuh. Klien kini menggambar kumparan dinamis dan pratinjau pemasangan di dunia serta kapal.
- **Spring di klien** `crates/mod-aeronautics/src/spring.rs` menyimpan sambungan per dimensi dan pilihan pribadi pemain. `net.rs` memakai tag `18` untuk mengirim kondisi awal saat masuk dan perubahan per pasangan setelah transaksi berhasil. `spring/geometry.rs` mengikuti posisi dan rotasi kedua ujung dari interpolasi kapal di `render.rs`. Penanda kuning menunjukkan pilihan pertama. Hijau dan merah menunjukkan hasil pemeriksaan lokal. Server tetap memeriksa kekuatan permukaan penopang dan izin membangun saat pemain mengonfirmasi.
- **Regresi lokal Spring** Pada `tachyon-aeronautics-kinetics` di atas `5f5e65df44`, 2.961 tes pustaka, satu tes integrasi Swivel dan 10 tes importer lulus, total **2.972 lulus, 0 gagal dan 2 diabaikan**. Jumlah ini mencakup 12 tes fisika, 12 tes server dan 7 tes klien Spring. Pengujian dua pemain memakai host simulasi. Proyeksi CPU memeriksa geometri secara terpisah. Uji visual dalam game, LAN langsung dan sentuhan Android masih diperlukan. Seluruh 18 varian ujung pegas dari bundle 1.3.3 berhasil diproses. `cargo check` untuk empat crate dan `tachyon-desktop` Windows lulus dengan peringatan. Lihat [langkah uji dan batas verifikasi](aeronautics-playtest-followup.md#spring-on-19-december-2026).
- **Checkpoint Swivel sebelumnya** Cabang `tachyon-aeronautics-kinetics` pada `5f5e65df44` kini memiliki perubahan lokal Tahap 4 untuk empat mode penguncian Swivel Bearing. Importer versi `10` menyimpan `locking` pada blok dasar. ValueBox Create menampilkan pilihan pada empat sisi di sekitar sumbu. Tes Create dan Rapier memeriksa pengereman serta pembalikan putaran rotor dari -16 ke +24 RPM dengan propeler tetap 32 RPM. Setelah muat ulang, rotor yang didaratkan dengan kunci pas tetap di tempat sampai jaringan Create mengukur 0 RPM pada roda gigi dan motor dijalankan kembali. Pengujian memakai data kapal terserialisasi di dunia uji. Panel hanya memproses ketukan pertama pada OK atau X dalam satu tick. Pemeriksaan lokal `cargo check` untuk empat crate dan `tachyon-desktop` Windows lulus. Sebanyak 2.930 tes pustaka, satu tes integrasi pergantian dunia dan 10 tes importer lulus. Dua tes pustaka diabaikan. Lihat [hasil regresi dan batas pengujian](aeronautics-playtest-followup.md). Diagram kapal, layar sensor ketinggian, Linked Typewriter dan editor nama kapal tetap tersedia.
- **Kebijakan lisensi solver fisika:** `aeronautics-physics` memakai **`rapier3d-f64 0.36.1`** + **`parry3d-f64 0.31.1`** resmi Dimforge (berlisensi **Apache-2.0**). Fork **`ryanhcode/sable`** / `sable_rapier` **ditolak dan tidak boleh disalin** ke repositori karena berlisensi **PolyForm Shield 1.0.0** (non-compete source-available).
- **Dokumen pendamping:** [rencana-modpack.md](rencana-modpack.md) · [create-port.md](create-port.md) · [tce.md](tce.md) · [all-of-create-aeronautics-plan.md](all-of-create-aeronautics-plan.md) · [all-of-create-aeronautics-mods.csv](all-of-create-aeronautics-mods.csv)

---

## 1. Status Singkat: Apa yang Sudah Jalan vs Belum

### Integrasi sublevel bergerak [#7](https://github.com/rzlx217-lgtm/Tachyon/issues/7)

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
- Klik kanan atau ketuk `simulated:linked_typewriter` di kapal membuka `LinkedTypewriterScreen` (`crates/mod-aeronautics/src/ui/typewriter.rs`): papan ketik 37 tombol (digit, QWERTY, ASDF, ZXCV, spasi). Menahan tombol fisik (dipolling tiap tick klien) atau menahan sel dengan pointer/sentuhan mengirim sinyal selama tombol ditahan; tombol dengan pasangan frekuensi bukan-kosong juga menjadi entri manual 15 pada jaringan Redstone Link Create (`mod-create::manual_entry_add/touch/remove`, ditahan hidup oleh `level_tick` dan dilepas saat tombol lepas, layar ditutup, atau pemain keluar). Tombol yang ditahan juga memberi daya 15 pada blok typewriter di jaringan redstone onboard (`onboard.rs`). Setiap tombol menyimpan dua slot frekuensi item (tersimpan di `BlockCell::typewriter_frequencies`, `""` = kosong); mengklik slot menyalin item di tangan utama saat layar dibuka, dan Clear mengosongkan keduanya. Paket `OpenLinkedTypewriter` (tag 11) memvalidasi jumlah kunci; pesan `TypewriterKey` (tag 4) dan `SetTypewriterFrequency` (tag 5) memvalidasi indeks kunci, slot, dan id item. Batasan jujur slice ini: slot frekuensi belum berupa slot inventaris hantu (Curios/`simulated` item mode juga masih terbuka), warna dye frekuensi tidak dibawa (hanya id item), M74 menambahkan penyimpanan entitas blok darat, dan sejak M73 hanya satu pemain dapat mengendalikan satu mesin pada satu waktu.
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
    - **Penyelesaian Tahap 2:** resize area Honey Glue lewat `Ctrl+Scroll` & tombol `[`/`]` (`ACTION_GLUE_RESIZE`, `on_glue_resize`, `resize_glue_zone`), audio propeler dari RPM bilah & gesekan roda (`block.gravel.step`) di `fx.rs`, audio & visual tuas `PhysicsAssembler` saat rakit/darat (`render.rs`, `server.rs`), serta interaksi blok umum onboard untuk tuas/tombol/pintu 2-blok/trapdoor/fence gate/lampu (`interact.rs::ToggleBlock`, `toggle_onboard_block_state`).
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
      - *Perbaikan bug penempatan `simulated:physics_assembler` (`crates/mod-aeronautics/src/server.rs`):* menambah `should_world_assemble(block_id, held_id, sneaking)` agar klik kanan sambil memegang item `simulated:physics_assembler` menaruh blok secara normal (tidak langsung merakit/menyalakan kapal), pada versi 10 Desember klik pada blok terpasang masih langsung merakit (diganti dengan tahan dan tarik pada 23 Desember), dan `simulated:creative_physics_staff` tetap langsung merakit; dilengkapi tes `physics_assembler_item_places_without_assembling`.
      - *Fisika Tahap 3 (`crates/aeronautics-physics/src/{mass,assembly,wheels,aero,onboard,rapier_world}.rs`):* menambah field `#[serde(default)]` `suspension_stiffness`, `steering_limit_deg`, dan `throttle_level` pada `BlockCell`; pengali kekakuan suspensi (`0.25..=3.0`) dan batas belok `simulated:steering_wheel` (`15..=180` -> `0.15..=0.78` rad) di `wheels.rs`; permukaan kendali aerodinamik (`BlockRole::Sail` / `simulated:*_symmetric_sail`) untuk torsi pitch/roll/yaw sebanding kecepatan udara + lengan momen `r` di `aero.rs` (catatan aset: `control_surface` dan `aero_turbine` terpisah tidak ada pada JSON blok Create Aeronautics 1.3.2 yang di-stage; `simulated:*_symmetric_sail` berfungsi sebagai permukaan kendali); serta `analog_throttle_trim` pada `OnboardNetworkState` untuk `simulated:throttle_lever` dan penjagaan status aktif di `has_active_lift_or_thrust`.
      - *Protokol, Kontainer Onboard, `ValueBox` & Kemudi Tahan Klik-Kanan (`crates/mod-aeronautics/src/{transfer,net,interact,server,ui,lib}.rs`):* pembacaan/penulisan NBT kontainer onboard (`is_container_block`, `CargoBlock::read_items` & `write_items` dengan pelestarian tag non-`Items`), pesan `0xA1` (`ClientMsg::{SetBlockSetting, CargoClick, CargoClose}`, `ServerMsg::{OpenValueBox, OpenCargo}`), screen `ValueBox` brass & screen Cargo 9x3 + inventori pemain di `ui.rs`, serta kemudi mouse tahan klik kanan (`key.use`) di `lib.rs::movement_input`.
      - *Verifikasi akhir pasca-edit:*
        - **Unit test (60/60 lulus):** `cargo test --locked --offline --no-fail-fast -j 1 -p aeronautics-physics -p mod-aeronautics --message-format short` -> `aeronautics-physics` **35 passed; 0 failed; 1 ignored** (`bench_parked_2048_and_eight_vessels`), `mod-aeronautics` **25 passed; 0 failed**.
        - **Benchmark `--release`:** `cargo test --locked --offline --release -j 1 -p aeronautics-physics -- --ignored --nocapture` -> `BENCH_2048_PARKED median=0.6451ms p95=1.0885ms | BENCH_8_WITH_GRAB median=0.2033ms p95=0.3693ms` (1 passed).
        - **`cargo check --locked --offline -j 1`:** `horizon-client --bin tachyon-desktop` (lulus), `tachyon-android` host (lulus), `aeronautics-physics -p mod-aeronautics --target aarch64-linux-android` (lulus). *(Catatan lokal: `cargo check -p tachyon-android --target aarch64-linux-android` berhenti di `ring-0.17.14` karena `assert.h` NDK tidak terpasang lokal.)*
        - **`python tools/check_public_tree.py`:** `Public tree check passed.`

### Fondasi sebelumnya (`586c9dda2a`) yang tetap aktif
- **Unduh & staging aset runtime (tanpa aset ARR di repo):** `tachyon/fetch.rs` mengunduh JAR bundel Create Aeronautics 1.3.3 dan `tachyon/aeronautics_port.rs` mengekstrak `aeronautics`, `simulated`, dan `offroad` secara bersih (strip namespace `create` lintas-mod & direktori nested `horizon/`), merestorasi JSON `neoforge:obj`, dan menormalkan cuboid model.
- **Tab Kreatif tunggal:** Semua blok dan item `aeronautics`, `simulated`, dan `offroad` tergabung dalam 1 tab kreatif `"Create Aeronautics"` (`"aeronautics:tachyon_tab"`), tetap dapat dicari per namespace.
- **Kamera bebas & HUD pilot:** Kamera pilot bebas (`Shift` turun, `Ctrl`/`C` turun ketinggian); HUD pilot strip berbingkai brass tampil saat mengemudi (`render.rs::render_gui_post`).

### Gap tersisa terhadap Create Aeronautics asli
- **Mesin dan item.** Uji perilaku darat dan kapal secara terpisah untuk sensor, receiver, urutan redstone, poros, mesin portabel dan rotor. Jalankan [resep dan hasil penambangan](aeronautics-registry-1.3.3.md#resep-dan-hasil-penambangan) di dalam game, terutama proses bertahap Create, pewarnaan mesin dan migrasi item. Daftar per registrasi mencakup juga Levitite Blend, kacamata, bubuk, jukebox serta perbedaan gerak dan efek entitas.
- **Tersisa di Tahap 4** uji Swivel Bearing berpenggerak di dalam game, uji visual Spring dan RopeWinch di dalam game, transfer melalui Docking Connector, uji Plunger dan sambungan Backtank, playtest Borehead dan Mounted Potato Cannon, benchmark server penuh 2.048 blok, uji main layar baru, serta penyesuaian HUD sentuh Android untuk kemudi dan GUI baru.

---

## 2. Peta File Cepat (Zero-Scan Map)

### A. Crate Fisika Pure-Rust — `crates/aeronautics-physics/src/`
| File | Peran | Catatan penting |
|---|---|---|
| `lib.rs` | Re-export publik (`RigidContraption`, `RapierScene`, `step_vessels`, `WheelVisualState`, dll.) & tes fisika | Benchmark parkir dijalankan terpisah dari uji pustaka |
| `rapier_world.rs` *(baru)* | Integrasi **`rapier3d-f64 0.36.1`** (`step_vessels`, greedy cuboid merge untuk hull, `SharedShape::voxels` medan statis, CCD, `LINEAR_SLOP = 1e-7`) | Pakai Apache-2.0 Dimforge resmi; jangan ganti ke `sable_rapier` (PolyForm Shield) |
| `catalog.rs` | Klasifikasi ID blok (`BlockRole`), `TireKind`, `is_unmovable` | Sudah mengenali `create:*_seat` & `simulated:*_seat` |
| `mass.rs` | `BlockCell`, `MassProperties` (massa total, `center_of_mass`, tensor inersia, `bounds_min`/`bounds_max`) | — |
| `math.rs` | `Vec3`, `Quat`, `Pos`, `Facing`, rotasi/SLERP kuaternion, Euler | — |
| `assembly.rs` | `assemble_connected` menelusuri Honey Glue, Super Glue, Chassis serta penopang pegas dan pengait tali | `assemble_from_world` dipertahankan untuk pemanggil lama |
| `body.rs` | `RigidContraption`, `StepTelemetry`, `surface_indices`, `propeller_angle`, `wheel_visuals`, `landing_anchor`, `snap_disassembly` | Memanggil delegasi ke `rapier_world::step_vessels` |
| `contact.rs` *(baru)* | Helper SAT `BoxFrame`, kontak/ray-box helpers & tes regresi/stabilitas (`#[cfg_attr(not(test), allow(dead_code))]`) | Diverifikasi lewat tes SAT & kontak |
| `aero.rs` | `PilotInput`, gaya dorong baling-baling, lift sayap, drag, kontrol arcade | Menggunakan putaran penggerak di kapal. `PilotInput` tetap tersedia untuk konfigurasi tanpa transmisi |
| `gyro.rs` | Batas kemiringan dan laju koreksi sumbu rotor | `aero.rs`, tabrakan, bidikan, render dan paket menggunakan sumbu yang dikoreksi |
| `gust.rs` | Pemeriksaan lubang, konsumsi gas, impuls dan torsi | Satuan waktu fisika diubah menjadi tick, termasuk untuk langkah pecahan |
| `buoyancy.rs` | `BalloonLayerGraph` 3D (`layer_volumes`), `LiftingGasType`, `step_balloon_gas`, daya apung balon & levitite | Mengisi/mendinginkan kantong udara bertahap; terhubung ke `step_vessels_with_drives` |
| `rope.rs` | `wind`, `Point`, `tension` menghitung perubahan panjang, posisi dan kecepatan ujung serta impuls pada kapal | `onboard/transmission.rs` memetakan kedua sisi poros winch ke jaringan Create |
| `onboard.rs` *(baru)* | Evaluasi redstone BFS & jaringan Kinetik Create (`evaluate_onboard`) untuk kapal aktif | Menghubungkan tuas/sensor ke burner/steam vent/rem serta mesin/shaft/clutch ke propeller/wheel |
| `wheels.rs` | Raycast suspensi, gaya lateral, kemudi dan rem per roda | `WheelVisualState` memuat kompresi, belokan, putaran dan kontak ban dengan tanah |
| `sensors.rs` | `altitude_sensor_signal`, `velocity_sensor_signal` dan `burner_state_for_heat` | `onboard.rs` memetakan ketinggian dan kecepatan ke daya 0–15 |

### B. Mod Native Horizon — `crates/mod-aeronautics/src/`
| File | Peran | Catatan penting |
|---|---|---|
| `lib.rs` | Hook mod native: lifecycle server/klien, `server_tick` (`/tick freeze` guard), `standalone_models`, `model_baking_completed`, `right_click_empty`, input pilot & GUI HUD | Mengirim `ACTION_INTERACT_VESSEL` saat `right_click_empty` |
| `net.rs` | Protokol biner `tachyon_aeronautics:net`, `VesselSnapshot`, `RenderBlock`, `EXTRA_VESSEL_ANIM`, `ACTION_INTERACT_VESSEL = 6`, `GlueView`, `OpenAltitudeSensor` (10), `OpenLinkedTypewriter` (11), `OpenNameplate` (12), `VesselName` (13), `Spring` (18), `Rope` (19), `CloseTypewriter` (35) | Pesan klien `TypewriterKey` (4), `SetTypewriterFrequency` (5), `SetNameplate` (6) dan `CloseTypewriter` (16). Nama divalidasi terpisah dari paket posisi dan geometri. |
| `server.rs`, `server/nameplate.rs`, `server/transfer_tests.rs` | Perakitan, pendaratan, simpan/muat `vessels-v1.json`, `WORLD_RUNNING`, rollback lem, muatan dan nama, `try_interact_vessel`, `fx::tick_vessel_fx`, Honey Glue, `level_tick`, `/aero` | `ActiveVessel::name` untuk kapal aktif dan `State::landed_names` untuk papan setelah pembongkaran. Hook `simulated:nameplate_blocks` membersihkan nama saat papan dilepas. |
| `engine_dye.rs` | Pewarnaan Portable Engine | Pertahankan komponen mesin dan keluarkan satu item |
| `server/inductor.rs`, `server/inductor_tests.rs` | Inductor dan Accumulator di darat serta pada kapal | Keduanya memakai bidang simpan yang sama dengan aturan perubahan daya masing-masing |
| `server/tires.rs`, `server/tires_tests.rs` | Slot tunggal Wheel Mount, pertukaran dengan pemain dan migrasi data lama | Di kapal, simpan kargo sebelum menyiarkan pose terbaru |
| `aero/borehead.rs`, `server/borehead.rs` | Keanggotaan roda pemotong, gerak, sasaran tambang dan inventaris | Klien menerima laju dan sudut tiap dudukan. Hanya roda terhubung yang memotong |
| `server/items/crystals.rs` | Antrean pembaruan cairan, pemilihan katalis, peluang pertumbuhan dan efek | `State::blend_crystals` menyimpan proses aktif dan pemeriksaan tertunda per dimensi |
| `entity_collision/rotor.rs`, `server/sails/clearance.rs` | Kontak bilah dan pemeriksaan ruang untuk layar baru | Kontak memakai beberapa sudut, pemasangan hanya sudut saat itu |
| `server/gearshift.rs`, `server/gearshift_tests.rs` | Dua terminal Gearshift di darat dan kapal | `rules/gearshift.rs` menentukan penerusan, pembalikan atau pemutusan putaran |
| `server/gust.rs` | Pemeriksaan lubang di darat dan pengecualian transfer | Mengamati perubahan pada blok bertag `aeronautics:airtight` |
| `placement.rs`, `server/sails.rs`, `server/dye.rs` | Menempatkan dan mewarnai layar pada kisi lokal | `create-kinetics` memasok aturan warna dan pemilihan tetangga. `server/transfer_tests.rs` mencakup kegagalan simpan dan pendaratan |
| `server/rope.rs`, `server/rope_tests.rs` | Pilihan pemain, transaksi item dan simpan, pemindahan ujung, putaran dan tegangan tali | Winch dunia memakai `mod_create::rope_winch_rpm`. Winch kapal membaca putaran dari hasil simulasi jaringan sebelumnya. |
| `server/cannon.rs`, `server/cannon/barrel.rs`, `server/sublevel.rs` | Pemuatan, status `CHARGING` → `CHARGED` → `FIRING`, pemeriksaan laras di dunia dan kapal, arah tembak 3D dan recoil | `mod-create/src/machines/potato_cannon.rs` memakai snowball dengan NBT amunisi dan penanganan dampak Create. Kerusakan tembakan dari dudukan dikali dua. `server/cannon_tests.rs` menguji alur server dan gerak Rapier. |
| `rope.rs`, `rope/tests.rs` | Sambungan per dimensi, pratinjau, garis tali mengikuti interpolasi kapal | Memakai `spring::Anchor` untuk menyimpan posisi dan arah pengait. |
| `transfer.rs` | Capture blok & NBT container (`CargoBlock`, `Cell`), read-back verification, transaksi `apply` + rollback penuh | Menjamin container tidak kehilangan NBT saat dirakit/mendarat |
| `solid.rs`, `entity_collision.rs` | Cache kapal klien (`ClientVessel`, `RenderVessel`), interpolasi pose/sudut/roda (`lerp_angle`, `interpolate_wheels`), `Hull` (`ContinuousOBBCollider` + `save_client_player_from_clipping`), pass pemain lokal & mob/item server | `standing_on_vessel_deck_carries_player_with_vessel` & `rotated_slab_collides_at_the_side_and_underside_but_leaves_the_gap_open` |
| `glue.rs` | Outline 3D Honey Glue (`WorldLine` zona cyan/hijau & preview kuning-emas), partikel madu, sinkronisasi `GlueView` | Kepemilikan zona & validasi mutasi tetap di server |
| `render.rs` | Registrasi & render 6 model parsial animasi via `StandaloneModelsEvent` + HUD pilot brass `render_gui_post` | Memutar baling-baling, piringan bearing, dan menyalakan api `adjustable_burner/fire` |
| `fx.rs` *(baru)* | Partikel server ter-throttle (`flame`, `soul_fire_flame`, `smoke`, `cloud`) & bunyi `campfire.crackle` untuk burner, baling-baling, dan debu ban | Efek gust berjalan pada tick pertama semburan. Efek berkala memakai `(tick + id) % 4 == 0` |
| `interact.rs` | Raycast 6-DOF ray-AABB ke blok kapal aktif (`raycast_vessel_blocks`) dan `classify_hit` (`OpenAltitudeSensor`, `OpenLinkedTypewriter`, `OpenNameplate`, `TogglePilot`, `OpenContainer`, `OpenValueBox`, `Disassemble`) | Bidikan mengikuti rotasi kapal. Item diagram tetap diprioritaskan saat membidik papan nama. |
| `ui.rs`, `ui/{diagram,altitude,typewriter,nameplate}.rs` | Diagram, panel sensor ketinggian min/max Y, Linked Typewriter, editor nama, `ValueBox`, dan Cargo onboard 9x3 + inventori pemain | Editor nama memakai `Widgets` dan `TextField` untuk seleksi, input teks, Terapkan dan Batal. |

### C. Titik kait di klien, dunia dan Create
| File & Simbol | Peran |
|---|---|
| `crates/horizon-client/src/tachyon/fetch.rs` | Sumber unduhan JAR `AERONAUTICS` (tanpa menyalin `data/create/` lintas-namespace) |
| `crates/horizon-client/src/tachyon/aeronautics_port.rs` | `refresh_all`, `fix` dan `restore_recipes` menyiapkan konten lokal, termasuk model, loot layar, perbaikan resep Minecraft dan pemulihan resep Create serta Simulated |
| `crates/horizon-client/src/tachyon/aeronautics_items.rs` | Deklarasi cairan dan perlengkapan, pemulihan tekstur lokal serta metadata jukebox |
| `crates/horizon-client/src/entities/item_move.rs`, `entities/item_converter.rs` | Gerak item yang melayang dan konversi cakram yang jatuh |
| `crates/horizon-world/src/living_fluid.rs` | Aturan gerak pemain dan mob dalam Levitite Blend, dipanggil dari `motion.rs` dan `mobs/living.rs` |
| `crates/horizon-world/src/level/fluids.rs`, `level/buckets.rs` | Reaksi lava serta event pengisian dan penuangan ember |
| `crates/horizon-client/src/tachyon/import.rs` | Memanggil `aeronautics_port::fix` & `restore_recipes` saat impor mod |
| `crates/horizon-client/src/creative.rs` | Menggabungkan `aeronautics`, `simulated`, `offroad` ke tab `"Create Aeronautics"` (`"aeronautics:tachyon_tab"`) |
| `crates/horizon-client/src/tachyon_native_mods.rs:14,17,112` | Pendaftaran `mod_aeronautics` bersama `horizon_quests` dan `mod_create` |
| `crates/horizon-client/src/game.rs` | `Game::aeronautics_vessel_geometry` merender blok kapal 6-DOF, tulisan pada papan (`aeronautics_nameplate_text`) dan ban `offroad:*_tire` beranimasi (`drop_y`, `steer`, `spin`) |
| `crates/horizon-client/src/game/tachyon_mods.rs`, `game/interface/{ime,pad_menu}.rs` | Fokus kolom nama, input IME, papan ketik Android dan pengendali, serta aktivasi tombol dengan pengendali |
| `crates/horizon-client/src/game/network/remote/mod.rs:7486-7556` | `modded_local_player_solid()` menjalankan pass Create dan `mod_aeronautics::solid::local_player_pass_in` sebelum kirim posisi |
| `crates/mod-create/src/lib.rs` & `crates/mod-create/src/machines/super_glue.rs` | Mengekspor `read_super_glue` dan `write_super_glue` agar `mod-aeronautics` ikut menangkap & mengembalikan Create Super Glue secara atomik |
| `tachyon/content/tachyon_aeronautics/assets/tachyon_aeronautics/lang/{en_us,id_id}.json` | Terjemahan pesan transfer dan layar kapal, termasuk `tachyon_aeronautics.nameplate.*` (bahasa Inggris dan Indonesia) |

### D. KODE CREATE YANG SUDAH DIPAKAI ULANG & YANG MASIH TERBUKA UNTUK TAHAP 3–4
- **Sudah dipakai ulang:** `collider_obb.rs`, `collider.rs`, `solid.rs` (untuk `entity_collision.rs`), `super_glue.rs` (`GlueBox`, `GlueSet`, `minimised`), `chassis.rs` (`is_chassis`, `is_sticky`), `contraption.rs` (`Transform`, `State`), dan `nixie_tube::look_vector`.
- **Integrasi lanjutan.** `onboard/transmission.rs` memakai solver `create-kinetics` per kapal. Perbandingan terhadap jaringan di darat, kesetaraan mesin per blok dan pengujian ValueBox pada Windows serta perangkat Android masih berjalan.

---

## 3. Audit historis Create Aeronautics 1.3.2

Persentase dalam tabel ini merupakan perkiraan lama. Gunakan [inventaris 1.3.3](aeronautics-registry-1.3.3.md) untuk menilai pekerjaan saat ini per registrasi dan per uji perilaku.

| # | Subsistem | Referensi Asli (`1.3.2.jar` — Sable 2.x + Create 6.0.10) | Kondisi Port Rust Saat Ini (1 Des 2026) | Estimasi | Tahap |
|---|---|---|---|---:|---|
| 1 | Asset Staging, Model & Tab Kreatif | 3 mod (`simulated`, `aeronautics`, `offroad`), model JSON + `neoforge:obj`, tab kreatif | Staging v4 bebas bentrok namespace `create`, OBJ & cuboid fix, 1 tab `"Create Aeronautics"` | **85%** | Selesai (rawat minor) |
| 2 | Render Blok Kapal 6-DOF | Sable SubLevel world renderer (pencahayaan dinamis, blok entity, animasi) | Render model blok asli + ban `offroad:*_tire` beranimasi (`drop_y`/`steer`/`spin`) dan tuas `PhysicsAssembler` yang mengikuti tarikan di dunia dan di kapal (`render.rs`, `aeronautics_controls.rs`) | **65%** | Tahap 2 (lanjutan) |
| 3 | Collision Entity ↔ Kapal (Pemain, Mob, Item) | Sable + Create `ContraptionCollider` OBB penuh 6 sisi + carry + anti-clipping | `ContinuousOBBCollider` 6 sisi + carry + rescue + bentuk blok tertangkap pada klien (`solid.rs`) & mob/item server (`entity_collision.rs`) | **85%** | **Tahap 1 selesai** |
| 4 | Collision Kapal ↔ Dunia & Antar-Kapal | Sable rigid-body voxel hull solver (impuls, torsi, gesekan, resting contact, body-body) | Migrasi penuh ke **`rapier3d-f64 0.36.1`** (Apache-2.0): greedy cuboid compound + terrain `voxels` + CCD + interaksi antarkapal teruji | **80%** | **Tahap 1 selesai** |
| 5 | Honey Glue & Sistem Perakitan | `HoneyGlueEntity` + `HoneyGlueRenderer` (kotak 3D, partikel, Ctrl+Scroll, hapus), `SimAssemblyContraption`, animasi tuas | `assemble_connected` (Honey Glue + Super Glue + Chassis), pratinjau & outline 3D, partikel/suara, klik kiri hapus, capture NBT + rollback + guard `/tick freeze`; belum ada Ctrl+Scroll & alignment lembut disassembly | **80%** | **Tahap 1 selesai** (polish Tahap 2/3) |
| 6 | Offroad Wheels & Suspensi | `WheelMountBlockEntity` (RPM Create, steer/rem via redstone, ValueBox suspensi, animasi roda) | Bug hub rotasi sudah diperbaiki + raycast bentuk medan + animasi kompresi/steer/spin ban terpasang; masih kontrol WASD & belum pakai `ValueBox` suspensi / redstone | **55%** | Tahap 1 selesai; Tahap 2 visual; Tahap 3 RPM/redstone |
| 7 | Baling-baling & Aerodinamika | `BasePropellerBlockEntity` (RPM Create, torsi reaksi, `ControlSurface`, `AeroTurbine`, animasi bilah & partikel angin) | Bilah & bearing berputar animasi + partikel wash `cloud`; gaya dorong/lift masih dari `PilotInput`, belum dari RPM Kinetik Create | **45%** | Tahap 2 visual; Tahap 3 Kinetik |
| 8 | Balon Udara, Burner & Daya Apung | `ServerBalloon` (`BalloonLayerGraph` 3D, `LiftingGasType`, isi bertahap, glow/ember) | Model api `adjustable_burner/fire` + partikel `flame`/`soul_fire_flame`/`smoke` + suara crackle + siklus level panas; masih estimasi volume sederhana tanpa `BalloonLayerGraph` 3D | **40%** | Tahap 2 FX; Tahap 3 graf 3D |
| 9 | Kursi, Steering Wheel & Kontrol | `SteeringWheelBlockEntity` (tahan klik kanan + gerak mouse + ValueBox) + klik blok onboard | Kamera mengikuti kursi, tahan Gunakan dan gerakkan mouse untuk mengemudi, tarik tuas untuk merakit atau mendaratkan kapal (`interact.rs`, `solid.rs`) | **55%** | Tahap 2 klik blok; Tahap 3 mouse steer |
| 10 | Simulasi Kinetik & Redstone Onboard | SubLevel penuh: jaringan kinetik Create, redstone, mesin, dan blok entity tetap hidup di kapal | **0%** — blok di atas kendaraan masih snapshot statis `BlockCell` sampai mendarat | **0%** | Tahap 3 |
| 11 | Sensor & Redstone Link Onboard | `AltitudeSensor`, `SpeedSensor`, `Compass`, `Gyroscope`, `AnalogLever` | Pembacaan telemetri pasif di `sensors.rs`, belum memancarkan sinyal redstone onboard | **10%** | Tahap 3 |
| 12 | GUI Kustom `simulated` | `DiagramScreen`, `LinkedTypewriterScreen`, `AltitudeSensorScreen`, `NameplateScreen`, ValueBox | HUD pilot, sensor ketinggian gabungan, diagram tiga tampak, Linked Typewriter dengan frekuensi per tombol, editor nama bersama dan tulisan di papan kapal | Uji main dan penyempurnaan tersisa | Tahap 4 |
| 13 | Blok Mekanik Lanjutan `simulated` | `SwivelBearing`, `Spring`, `RopeWinch`, `DockingConnector`, `Plunger`, `Borehead`, `MountedPotatoCannon` | Swivel Bearing memakai sendi Rapier, input roda gigi dan poros terpisah, empat mode penguncian, kunci pas, serta pelat bergerak. Spring memiliki pasangan ujung persisten, solver Rapier, sinkronisasi, kumparan dinamis dan pratinjau. RopeWinch menerima RPM Create dari dunia atau kapal, menarik kapal dan menyinkronkan panjang tali. Docking Connector mengunci dua kapal atau satu kapal ke dermaga dengan daya redstone. Plunger Launcher menarik dua titik pada permukaan dunia atau kapal. Borehead Bearing memakai beban 8 SU/RPM per cutter dan mempertahankan progres target yang sama selama paling banyak 20 tick di luar area. Mounted Potato Cannon meneruskan RPM bertanda pada poros dengan beban 2 SU/RPM dan mempertahankan sumbu dudukan saat kapal pitch atau roll. Laras memeriksa penghalang dan mengizinkan mangrove trapdoor. Jika pemanggilan salah satu proyektil ditolak, seluruh rentetan dibatalkan dan amunisi dipertahankan. Impuls linear serta torsi diterapkan pada langkah fisika berikutnya | Playtest langsung Borehead, Cannon, RopeWinch, Spring dan Swivel, LAN dua pemain serta sentuhan Android masih terbuka | Tahap 4 |
| 14 | Audio & Partikel | Suara propeller, burner, roda/suspensi, lem, partikel api/asap/madu/angin/debu | Partikel burner (`flame`/`soul_fire_flame`/`smoke`), propeller (`cloud`), debu ban, partikel & suara madu, serta `campfire.crackle` burner & suara pasang ban/pemantik api sudah jalan; suara putaran propeller & gesekan suspensi lanjutan belum ada | **55%** | Tahap 2 |
| 15 | Persistensi, Multiplayer & Lifecycle | Simpan/muat vessel di dunia, sinkron LAN/server, rejoin/shutdown bersih | `vessels-v1.json` tervalidasi penuh, rollback atomic, bersihkan pilot saat disconnect/reopen, sinkron animasi `EXTRA_VESSEL_ANIM`, lulus playtest `smoke.py` + `lan.py` | **75%** | **Tahap 1 selesai** (SubLevel state di Tahap 3) |
| 16 | Kontrol Sentuh Android | Overlay kontrol kendaraan di Android | Overlay dasar + lulus `cargo check --target aarch64-linux-android`; belum disinkronkan ke kontrol steering/GUI baru | **45%** | Tahap 4 |

---

## 4. Temuan Audit Baseline vs Resolusi Terkini

1. **BUG #1 (`wheels.rs` transformasi hub roda saat berotasi) — SELESAI & TERVERIFIKASI:** `hub_world` sekarang dihitung dari `body_pos + mass.center_of_mass + quat_rotate(orientation, r_local)` dengan raycast bentuk medan; regresi rotasi 45°/90°/180° dan pagar 1,5 blok lulus.
2. **BUG #2 (Collision pemain hanya dek atas, 0% mob/item) — SELESAI & TERVERIFIKASI:** `entity_collision.rs` + `solid.rs` + `server_pass` menjalankan OBB 6 sisi (`ContinuousOBBCollider`) + clipping rescue + carry untuk pemain, mob, dan item; lulus unit test + playtest `deck.py`.
3. **BUG #3 (Collision badan kapal ke dunia 1 titik tidak realistis) — SELESAI & TERVERIFIKASI:** diganti dengan solver `rapier3d-f64 0.36.1` (`rapier_world.rs`, compound cuboid + terrain voxel + CCD + tumbukan antarkapal); lulus unit test 12 & 45 blok/detik, parkir 200 tick, dan tumpukan 2 kapal.
4. **BUG #4 (`glued_boxes` tidak dipakai & 0% visual Honey Glue) — SELESAI & TERVERIFIKASI:** `assemble_connected` membaca Honey Glue + Create Super Glue + sisi lengket chassis; outline 3D & preview (`glue.rs`), partikel/suara, dan pelepasan klik kiri aktif serta diverifikasi lewat tangkapan layar Vulkan `glue-preview.png` & `glue-area.png` + `smoke.py`.
5. **BUG #5 (Render kapal statis tanpa animasi/partikel) — SELESAI SEBAGIAN BESAR (Tahap 2):** animasi putar baling-baling/bearing/api burner (`render.rs`), animasi suspensi/steer/spin ban `offroad` (`game.rs`), partikel/suara (`fx.rs`) sudah aktif. Tuas `PhysicsAssembler` mengikuti tarikan dan suara propeler mengikuti kecepatan bilah.
6. **Interaksi dan mesin di kapal.** Raycast 6-DOF, kontrol, kargo dan jaringan kapal berjalan untuk blok yang tercantum di [cakupan sublevel](#1-status-singkat-apa-yang-sudah-jalan-vs-belum). Belt, funnel, pipa dan Mechanical Crafter masih memerlukan pemrosesan lanjutan.
7. **GUI dan mekanika lanjutan.** Tahap 4 mencakup diagram, panel sensor, Linked Typewriter dan papan nama. Lihat [celah per blok](aeronautics-registry-1.3.3.md#simulated) untuk interaksi, data dan efek yang tersisa.

---

## 5. Tahapan Pengerjaan (Roadmap Terurut)

> Tanda centang mencatat lingkup awal tiap tahap. Pekerjaan aktif meliputi Tahap 4 dan pengujian ulang tahap sebelumnya berdasarkan bundle 1.3.3.

### Tahap 1 — Fondasi Fisika, OBB Collision & Honey Glue Asli *(fondasi teruji)*
- [x] Perbaikan hub roda terotasi & raycast bentuk medan (`wheels.rs`).
- [x] Collision OBB 6 sisi + carry + anti-clipping pemain klien, mob, dan item server (`entity_collision.rs`, `solid.rs`), teruji lewat `deck.py`.
- [x] Migrasi rigid-body hull & antarkapal ke **`rapier3d-f64 0.36.1`** (Apache-2.0) dengan compound cuboid greedy + terrain voxels + CCD (`rapier_world.rs`).
- [x] Honey Glue asli (konektivitas terukur, outline 3D + preview, partikel/suara, hapus klik kiri), capture/rollback NBT container + Super Glue, `/tick freeze` guard, persistensi `vessels-v1.json`, teruji lewat `smoke.py` & `lan.py`, plus `cargo check` Desktop & Android (`aarch64-linux-android`).

### Tahap 2 — Visual Dinamis, Animasi Bagian, Audio & Interaksi Kursi/Blok *(cakupan awal selesai)*
- [x] Animasi putar baling-baling & piringan bearing + api burner (`render.rs`, `net.rs`, `solid.rs`) serta tuas `PhysicsAssembler` dengan efek tarikan dan hasil dari `simulated`.
- [x] Animasi ban `offroad:*_tire` (kompresi suspensi `drop_y`, `steer`, `spin`) di `game.rs:2322-2375` + cahaya per-blok `sample_vessel_block_light` + render `special_block_model` (peti, banner, dll.).
- [x] Partikel burner/baling-baling/debu ban & suara `campfire.crackle` / propeler (`aeronautics:block.propeller_bearing.small_loop` dan `large_loop`) / roda (`block.gravel.step`) / lem (`fx.rs`, `server.rs`).
- [x] Resize Honey Glue via `Ctrl+Scroll` & `[`/`]` (`ACTION_GLUE_RESIZE`), plus raycast 6-DOF & interaksi klik kanan untuk kursi, kemudi, burner, wheel mount, tarik tuas assembler, dan toggle tuas/tombol/pintu 2-blok/trapdoor/lampu (`interact.rs`, `server.rs`).

### Tahap 3 — Integrasi Kinetik Create Onboard & Mekanika Asli Aeronautics *(cakupan awal selesai)*
- [x] **Simulasi Kinetik Create & Redstone Onboard (`onboard.rs`, `rapier_world.rs`):** BFS redstone (tuas, tombol, redstone block, `altitude_sensor`, `velocity_sensor` -> burner, steam vent, rem roda), trim analog `throttle_lever` (`analog_throttle_trim`), & jaringan Kinetik Create (`shaft`/`cogwheel`/`clutch`/engine -> propeller & wheel mount) dengan mode kompatibilitas penuh `PilotInput`.
- [x] **Balon 3D & Pendaratan Lembut (`buoyancy.rs`, `rapier_world.rs`):** `BalloonLayerGraph` per-Y-layer + `LiftingGasType` + `step_balloon_gas`, serta `soft_landing_alignment_torque` saat rem ditekan di darat.
- [x] **Kemudi, Suspensi, Kontainer Onboard & Permukaan Aerodinamik (`wheels.rs`, `aero.rs`, `transfer.rs`, `ui.rs`, `lib.rs`):** `SteeringWheel` (tahan klik kanan + gerak mouse + `ValueBox` batas kemudi), `WheelMount` (`ValueBox` kekakuan suspensi per-roda), layar Cargo kontainer onboard 9x3 dengan pelestarian tag non-`Items`, serta permukaan kendali aerodinamik via `BlockRole::Sail` (`simulated:*_symmetric_sail` tanpa blok `control_surface` atau `aero_turbine` terpisah).

### Tahap 4 — GUI `simulated`, blok lanjutan dan kontrol Android *(berjalan)*
1. **Sensor Terkonfigurasi & GUI Kustom (`simulated`):**
   - [x] `AltitudeSensor` (batas minimum Y `-64..=376`, maksimum Y `-64..=384`, jarak minimum 8) dan layar gabungan; `VelocitySensor` (`velocity_max` `2..=64` b/d) terkonfigurasi melalui `ValueBox`. Nilai Y=0 tetap tersimpan eksplisit.
   - [x] Diagram kapal dengan proyeksi tiga tampak, telemetri dan pemilihan sasaran sesuai bidikan.
   - [x] `LinkedTypewriterScreen`: papan ketik 37 tombol onboard; tombol ditahan mengirim ke Redstone Link dunia (entri manual Create) dan memberi daya onboard; frekuensi per tombol dari item di tangan.
   - [x] `NameplateScreen` untuk 16 warna papan pada kapal rakitan. Satu nama per kapal, disinkronkan oleh server dan dipulihkan saat perakitan ulang.
2. **Blok Mekanik Lanjutan** Uji keempat mode penguncian pada rotor aktif dengan dua pemain. Uji `Spring` di dunia sementara dengan dua kapal dan klien LAN yang bergabung setelah pemasangan. Periksa putaran, pendaratan dan pemutusan. Pada `RopeWinch`, uji arah motor, tarikan pada dua kapal, pemotongan dan sinkronisasi setelah masuk kembali. Uji Docking Connector dengan kapal ketiga saat pasangan pertama terkunci dan putuskan daya di salah satu sisi. Uji Plunger saat kapal berputar dan pemain lain bergabung. Uji retensi target Borehead dan tembakkan kentang serta sweet berries dari Cannon di luar pusat massa kapal. Periksa arah laras saat kapal miring, impuls, dampak dan sisa amunisi setelah mendarat. Lihat [skenario uji](aeronautics-playtest-followup.md) untuk batas adaptasi proyektil dan hasil audit Anchor.
3. **Kontrol Android** Jalankan [uji perangkat](aeronautics-playtest-followup.md#playtest-on-26-december-2026) pada kedua mode sentuh, terutama perpindahan dari putar kamera ke tarikan tuas, perubahan nilai pada sentuhan terakhir dan pembatalan saat fokus hilang.

---

## 6. Panduan Build, Test & Aturan Kerja (Wajib Baca Agen)

### Lingkungan Host (Windows, RAM 8 GB, PowerShell 5.1)
- **Jangan pakai `&&` di PowerShell 5.1** — gunakan `; if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }`.
- **Hindari OOM (`0xc0000409`) saat compile/test Rust di host 8 GB:** selalu set variabel lingkungan ini dan batasi paralelisme:
  ```powershell
  $env:RUSTFLAGS = "-C debuginfo=0"
  $env:CARGO_INCREMENTAL = "0"
  ```
- Jalankan pemeriksaan satu per satu dari akar repo. Pada host 8 GB, satu agen utama menjalankan Cargo. Periksa proses aktif sebelum **setiap** kompilasi, termasuk uji importer terpisah. Tunggu proses sebelumnya selesai. Hindari uji penuh `horizon-client --lib` di host ini.

  ```powershell
  function Wait-TachyonCompiler {
      while ($active = Get-Process -Name cargo,rustc -ErrorAction SilentlyContinue) {
          $active | Wait-Process -ErrorAction SilentlyContinue
      }
  }
  Wait-TachyonCompiler
  cargo test --locked --offline --lib --no-fail-fast -j 1 -p aeronautics-physics -p create-kinetics -p mod-aeronautics -p mod-create
  Wait-TachyonCompiler
  cargo test --locked --offline -j 1 -p mod-create --test swivel_world
  Wait-TachyonCompiler
  cargo check --locked --offline -j 1 -p horizon-client --bin tachyon-desktop
  Wait-TachyonCompiler
  cargo check --locked --offline -j 1 -p tachyon-android --target aarch64-linux-android
  git diff --check
  python tools/check_public_tree.py
  ```

  Pemeriksaan Android memerlukan target Rust dan sysroot Android untuk dependensi C. Untuk uji geometri opsional, arahkan `TACHYON_AERO_BUNDLE` ke bundle lengkap 1.3.3 dan `TACHYON_TEST_RESOURCES` ke direktori sumber daya vanilla 26.3 yang sudah disiapkan. Jalankan [audit registrasi](aeronautics-registry-1.3.3.md#cara-mengulang-audit) setelah mengubah tabel.
- **Catatan tes `mod-create`:** sejak upgrade `Create-Horizon` `5dff5d42d7` (`0.1.6`) pada 12 Desember 2026, tes `machines::trains::tests::a_tree_survives_the_tag` sudah lulus (`crate` memakai skema kunci terurut `BTreeMap` sesuai `Compound` Horizon).

### Pemeriksaan Aeronautics opsional di GitHub Actions

Di Actions, pilih [Tachyon check](../../.github/workflows/tachyon-check.yml), jalankan manual pada cabang `tachyon-aeronautics-kinetics` dan aktifkan opsi `aeronautics`. Sejak `7c69daab59`, opsi ini memilih job khusus Linux. Nilai bawaan tetap `false`. Push ke cabang fitur tidak memicunya otomatis.

Job memakai satu proses build dan satu utas uji. Setelah pemeriksaan pohon publik dan pengambilan dependensi terkunci, job menjalankan empat pustaka dan `swivel_world`. Sejak `d6cad6a13f` filter uji tambahan mencakup `levitite_blend` di dunia serta `dropped_powder_damps_motion`, `item_converter::` dan `levitite_sparkle_` di klien. Pemeriksaan desktop dan Android ARM64 tetap berjalan jika opsi `native` dimatikan.

Opsi `native` aktif secara bawaan. Jika seluruh pemeriksaan dan build berhasil, artefak `aeronautics-arm64-<sha>` berisi `libtachyon.so` dan `libtachyon.so.sha256` selama dua hari. Untuk memainkan game masih diperlukan APK dan sumber daya lokal. Uji geometri dan audio dengan JAR lokal, playtest perangkat dan LAN tetap terpisah.

### Aturan Repo, Lisensi & Push
- **DILARANG keras menyalin kode `ryanhcode/sable` / `sable_rapier`** (PolyForm Shield 1.0.0) atau **menaruh/commit aset Mojang / ARR mod** (Create / Create Aeronautics textures, models, sounds, JAR) ke dalam repo. Verifikasi selalu dengan `python tools/check_public_tree.py` sebelum commit.
- Untuk pekerjaan ini, periksa `git status -sb` dan pastikan cabang aktif `tachyon-aeronautics-kinetics`. Setelah verifikasi dan commit, dorong ke cabang yang sama pada remote `tachyon`.
  ```powershell
  git push tachyon HEAD:refs/heads/tachyon-aeronautics-kinetics
  ```
- Setiap selesai satu tahap atau memperbaiki bug besar, **selalu perbarui dokumen ini** (baseline, tabel progres, hasil verifikasi nyata, daftar gap tersisa) agar agen berikutnya selalu memulai dengan konteks akurat.
