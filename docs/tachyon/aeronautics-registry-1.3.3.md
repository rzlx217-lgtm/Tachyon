# Inventaris registrasi Create Aeronautics 1.3.3

Audit awal pada `f5e49decf9`, diperbarui 26 Desember 2026. Inventaris ini memecah [issue #10](https://github.com/rzlx217-lgtm/Tachyon/issues/10) per registrasi Java. Setiap tabel memisahkan konten yang dibentuk importer, perilaku Rust yang ditemukan, bukti yang tersedia, dan pekerjaan yang belum selesai. Entri dengan status parsial masih memerlukan perbandingan perilaku dengan referensi. Kolom bukti menunjukkan cakupan kode uji. Lihat [catatan validasi](aeronautics-port.md) untuk hasil eksekusi.

## Cara mengulang audit

Gunakan Python 3.11 atau lebih baru, `javap` dari JDK, dan salinan lokal `create-aeronautics-bundled-1.21.1-1.3.3.jar`.

```sh
python tools/check_aeronautics_registry.py /path/to/create-aeronautics-bundled-1.21.1-1.3.3.jar
```

Pemeriksa mencocokkan SHA-512 dengan pin di `fetch.rs`, membaca inisialisasi `*Blocks`, `*Items`, `*BlockEntityTypes` dan `*EntityTypes` dari tiga JAR dalam bundle, lalu mencocokkan hasilnya dengan tabel dan nama aset. Keluarga warna berasal dari `DyedBlockList`. `AeroFluidsNeoForge` mendaftarkan Levitite Blend beserta embernya. Pemeriksa tidak menjalankan Java mod atau game. JAR dan hasil `javap` tetap di luar repo.

| Namespace | Blok | Item | Tipe entitas blok | Tipe entitas | Model item internal |
|---|---:|---:|---:|---:|---:|
| `aeronautics` | 43 | 46 | 9 | 2 | 0 |
| `simulated` | 95 | 86 | 30 | 3 | 13 |
| `offroad` | 3 | 7 | 3 | 1 | 12 |
| Total | 141 | 139 | 42 | 6 | 25 |

Item mencakup block item dan item mandiri. Model di subfolder staff, launcher dan ban hanya komponen render. `minecraft:slime_ball` ditambahkan ke tab kreatif oleh `SimItems` tanpa registrasi `simulated:slime_ball`. `anchor` dan `void_anchor` tidak muncul pada keempat registri. Levitite Blend dicatat sebagai keluarga cairan dengan blok dan ember. Daftar ini belum mengaudit registri lain seperti resep, attachment data atau komponen item.

`<color>` mencakup `white`, `orange`, `magenta`, `light_blue`, `yellow`, `lime`, `pink`, `gray`, `light_gray`, `cyan`, `purple`, `blue`, `brown`, `green`, `red`, dan `black`. `<dyed>` mencakup 15 warna yang sama tanpa putih. Awalan namespace mengikuti judul tabel.

### Membaca bukti

- **Deklarasi** berarti [`aeronautics_port.rs`](../../crates/horizon-client/src/tachyon/aeronautics_port.rs) membentuk definisi Rust untuk blok atau item. **Block item** berarti definisi blok memasok item penempatan. **Model** merujuk ke aset yang dibawa atau dibentuk dari bundle. Ketiganya menggambarkan hasil importer yang ditinjau dalam kode. Pemeriksa registri hanya memvalidasi referensi Java dan cakupan tabel.
- **Adaptor** untuk entitas berarti data atau perilaku dimodelkan lewat kapal, kargo, simpanan atau paket Tachyon. Importer tidak membuat registrasi Java untuk entitas dan entitas blok tersebut.
- **Bundle** merujuk ke [`imported_aeronautics_133_geometry`](../../crates/horizon-client/src/tachyon/aeronautics_bundle_tests.rs). Uji ini membutuhkan JAR dan data Minecraft yang sudah disiapkan. Cakupan geometri tidak membuktikan fungsi blok.
- **Fisika** merujuk ke suite [`aeronautics-physics`](../../crates/aeronautics-physics/src/). **Server** dan **Klien** merujuk ke suite [`mod-aeronautics`](../../crates/mod-aeronautics/src/). [Ledger](aeronautics-port.md) dan [skenario playtest](aeronautics-playtest-followup.md) mencatat hasil historis serta batas pengujiannya.
- **Belum ada** pada kolom uji berarti audit ini tidak menemukan uji perilaku yang membuktikan fitur tersebut. Nama file tanpa awalan mengacu pada crate yang disebut di kolom yang sama.

## Audit efek suara

Hitung `sounds.json` di setiap namespace JAR dalam bundle 1.3.3 dan berkas di `sounds/` di luar direktori musik. Angka ini terpisah dari 328 registrasi pada tabel blok, item dan entitas. Satu event dapat memilih beberapa sampel atau merujuk event milik namespace lain.

| Namespace | Event efek dari JAR | Sampel Ogg yang dirujuk | Sampel Ogg tanpa event sendiri | Event tambahan Tachyon |
|---|---:|---:|---:|---:|
| `aeronautics` | 18 | 34 | 0 | 0 |
| `simulated` | 29 | 63 | 5 | 5 |
| `offroad` | 0 | 0 | 0 | 0 |
| Total | 47 | 97 | 5 | 5 |

[`aeronautics_sounds.rs`](../../crates/horizon-client/src/tachyon/aeronautics_sounds.rs) mempertahankan alias ke Create dan Minecraft. Importer memberi nama lokal untuk bunyi pegas, Plunger Launcher, mesin ketik, motor Docking Connector dan diagram. Tujuh entri musik `aeronautics` dikecualikan dari hitungan. Aset tetap di instalasi lokal. Untuk memeriksa 52 event, 102 sampel serta ukuran lembar HUD 32 × 32, arahkan `TACHYON_AERO_BUNDLE` ke JAR **bundle** dan jalankan tes importer `local_bundle_effects_and_assembler_sheet_are_complete` dengan `--ignored`.

Pendaftaran sebuah event belum menjamin permainan memicunya. [Skenario uji suara](aeronautics-playtest-followup.md#playtest-on-26-december-2026) mencakup tarikan dan hasil perakitan, putaran propeler dan bearing di kapal, winch, pegas, meriam, slider dan Honey Glue. Meriam memakai `create:fwoomp` dan slider memakai `create:scroll_value`. Rotor di darat serta mesin lain tetap perlu dibandingkan dengan referensi.

## aeronautics

| Jenis | ID | Konten Tachyon | Perilaku Rust | Bukti yang tersedia | Celah terbuka |
|---|---|---|---|---|---|
| Block | `<color>_envelope` | Deklarasi dan model | `catalog.rs` dan `buoyancy.rs` menghitung kantong | Fisika menguji volume per lapisan dan pendinginan | Bandingkan batas kantong, pewarnaan dan gaya referensi |
| Block | `<color>_envelope_encased_shaft` | Deklarasi dan model | Role envelope pada `catalog.rs`, transmisi pada `onboard/transmission.rs` | Fisika menguji kantong dan jaringan poros secara terpisah | Uji poros berkelongsong dalam satu kantong saat bergerak dan di darat |
| Block | `adjustable_burner` | Deklarasi dan model | `interact.rs`, `fx.rs`, `onboard.rs` mengatur panas, api dan sinyal | Fisika menguji burner melalui kabel dan pendinginan saat mati | Bandingkan mode panas, interaksi darat dan visual |
| Block | `steam_vent` | Deklarasi dan model | `onboard.rs` dan `rapier_world.rs` memasok uap per ventilasi | Fisika menguji sinyal analog independen setelah perakitan | Periksa sumber fluida, varian dan operasi di darat |
| Block | `propeller_bearing` | Deklarasi dan model | `server/sails.rs` mengikat layar ke rotor. `aero.rs` menghitung gaya dan `fx.rs` memilih suara sesuai radius | Fisika menguji putaran. Klien menguji campuran suara | Uji pemasangan saat berputar, penghalang dan pemulihan rotor di LAN |
| Block | `gyroscopic_propeller_bearing` | Deklarasi dan model | `catalog.rs`, `aero.rs` dan `render.rs` memberi role, dorongan dan pelat | Belum ada uji mode giroskop bearing | Konfirmasi stabilisasi dan lifecycle rotor terhadap referensi |
| Block | `wooden_propeller`, `andesite_propeller` | Deklarasi dan model | `aero.rs`, `interact.rs`, `render.rs`, `fx.rs` menangani gaya, pembalikan, animasi dan efek | Fisika menguji tanda RPM. Klien menguji pembalikan dengan kunci pas | Kalibrasi gaya dan cocokkan efek, perilaku darat dan hambatan |
| Block | `smart_propeller` | Deklarasi dan model terpisah | `aero.rs`, `server/smart.rs`, `render.rs` menangani arah, engsel dan bilah | Fisika menguji batas 45 derajat. Bundle menguji model dan orientasi | Cocokkan koefisien dan uji desktop, LAN dan sentuh fisik |
| Block | `mounted_potato_cannon` | Deklarasi dan bagian animasi | `server/cannon.rs` menembak dan `render.rs` menggambar animasi kapal | Server menguji sumbu, penghalang, rentetan, transaksi dan animasi tembakan terakhir | Visual blok darat, stack komponen, adapter proyektil, LAN dan Android |
| Block | `levitite`, `pearlescent_levitite` | Deklarasi dan model | `catalog.rs` dan fisika kapal memberi gaya angkat | Fisika menguji angkat levitite pada `balloon_reaches_altitude_ceiling_and_levitite_lifts` | Bandingkan varian, item jatuh dan kurva angkat referensi |
| Block | `levitite_blend` | Deklarasi blok padat dan model animasi. Tachyon membuat block item tambahan | Belum ada perilaku cairan asli | Bundle memeriksa model dan tekstur animasi | Registrasi cairan, aliran, gerak entitas, reaksi lava dan migrasi blok pengganti |
| Item | `<color>_envelope`, `<color>_envelope_encased_shaft` | Block item dan model | Penempatan model blok, termasuk arah poros dari tag placement | Belum ada uji item per varian | Bandingkan pewarnaan, resep, loot dan penempatan poros |
| Item | `adjustable_burner`, `steam_vent` | Block item dan model | Penempatan blok melalui importer | Belum ada uji item khusus | Cocokkan varian, resep, placement dan loot |
| Item | `propeller_bearing`, `gyroscopic_propeller_bearing`, `wooden_propeller`, `andesite_propeller`, `smart_propeller` | Block item dan model | Penempatan propeler pada `placement.rs` | Klien menguji arah dan pembalikan Smart Propeller | Uji penempatan masing-masing bearing dan cocokkan resep serta loot |
| Item | `mounted_potato_cannon` | Block item dan model | Penempatan blok dengan arah dan sumbu dari importer | Klien menguji sumbu render. Belum ada uji item khusus | Cocokkan placement, resep dan loot |
| Item | `levitite`, `pearlescent_levitite` | Block item dan model | Penempatan blok | Belum ada uji item khusus | Komponen levitasi dan sifat stack |
| Item | `levitite_blend_bucket` | Deklarasi item generik dan model | Belum ada fungsi ember khusus | Belum ada | Isi, tuang, suara dan interaksi cairan |
| Item | `aviators_goggles` | Deklarasi item generik dan model | Belum ada dukungan khusus | Belum ada | Perlengkapan, tampilan saat dipakai dan integrasi dengan sistem kacamata |
| Item | `end_stone_powder` | Deklarasi item generik dan model | Bahan resep, tanpa komponen levitasi asli | Belum ada | Sifat item dan alur resep |
| Item | `music_disc_cloud_skipper` | Deklarasi item generik dan model | Belum ada perilaku jukebox khusus | Belum ada | Sifat cakram dan registrasi lagu dari aset yang dimiliki pemain |
| Block entity | `adjustable_burner`, `steam_vent` | Adaptor state, mengikuti blok | Daya dan pengaruh terhadap gas pada `onboard.rs`, `rapier_world.rs` | Fisika menguji daya analog dan pendinginan | Data mesin darat, sumber fluida, animasi referensi |
| Block entity | `envelope_encased_shaft` | Adaptor poros kapal | `onboard/transmission.rs` memodelkan sumbu | Fisika menguji jaringan poros umum | Bukti jaringan darat dan rotasi saat dirakit |
| Block entity | `propeller_bearing`, `gyroscopic_propeller_bearing` | Adaptor blok kapal dan model pelat | Gaya dan visual pelat | Belum ada uji lifecycle entitas blok bearing | Perakitan rotor tersendiri dan stabilisasi giroskop |
| Block entity | `wooden_propeller`, `andesite_propeller`, `smart_propeller` | Adaptor RPM dan pose | Laju bilah, gaya dan render kapal | Fisika dan Bundle seperti blok propeler | Data dan efek darat. Ukur gaya terhadap referensi |
| Block entity | `mounted_potato_cannon` | Adaptor data kargo dan paket pose | Simpan muatan, charge, timer dan amunisi di `server/cannon.rs` | Server dan codec menguji tembakan terakhir serta rekam rusak | Perilaku dan animasi blok darat, komponen stack dan live LAN |
| Entity | `propeller_bearing_contraption` | Adaptor sebagian melalui kapal dan pelat | Gaya dan gambar rotor terpasang | Belum ada uji entitas rotor | Lifecycle rotor terpisah, lintasan, clearance dan sinkronisasi |
| Entity | `gust` | Tidak ada adaptor yang ditemukan | Partikel propeler di `fx.rs` memakai efek klien yang lebih sederhana | Belum ada | Entitas gust, efek dan sinkronisasi referensi |

## simulated

| Jenis | ID | Konten Tachyon | Perilaku Rust | Bukti yang tersedia | Celah terbuka |
|---|---|---|---|---|---|
| Block | `physics_assembler` | Deklarasi, dudukan, tuas dan rel HUD | `assembler.rs` dan `aeronautics_controls.rs` mengatur tarikan dan bunyi lokal. Server memutuskan hasil | Klien menguji ambang sentuh, arah, posisi rel dan bunyi. Server menguji jangkauan dan rollback | Uji input fisik, audio, HUD Windows, Android dan LAN |
| Block | `swivel_bearing`, `swivel_bearing_link_block` | Deklarasi dan model. Tachyon juga membentuk item untuk blok link | `server/swivel.rs` dan Rapier mengatur pelat, rotor dan empat mode | Server menguji ubah mode, penguncian redstone dan siklus pendaratan | Hapus item link setelah memastikan migrasi. Uji model, redstone dan LAN |
| Block | `merging_glue` | Deklarasi dan model. Tachyon juga membentuk block item | Tidak ditemukan adaptor khusus. Zona Honey Glue terpisah | Bundle memeriksa geometri | Perilaku merging glue dan lifecycle blok internal |
| Block | `rope_winch`, `rope_connector` | Deklarasi, bentuk dan model | `server/rope.rs`, `rope.rs` dan Rapier mengatur panjang, tegangan dan sinkronisasi | Server menguji potong, muat ulang dan late join simulasi. Fisika menguji katrol | Drum, zipline, Threshold Switch, tabrakan segmen dan lilitan pada kapal |
| Block | `spring` | Deklarasi blok dan model dengan satu ID item gabungan | `server/spring.rs` dan `spring.rs` menangani sambungan, ukuran dan solver | Server menguji pemindahan dan bunyi putus setelah penyimpanan berhasil. Fisika menguji redaman. Bundle memeriksa bentuk | Cocokkan gaya, alat, item mandiri, bentuk dan sinkronisasi nyata |
| Block | `torsion_spring` | Deklarasi, bentuk dan model | Poros belakang menyerap 16 SU/RPM. Poros depan memasok 8 SU/RPM secara terpisah di kapal dan darat | Fisika menguji enam arah, kopling, beban dan motor berlawanan. Create menguji rotasi dan empat sisi ValueBox. Server menguji penyimpanan sudut saat mendarat. `onboard/diodes.rs` menguji rantai komparator, repeater belakang, perubahan sinyal dan daya dioda melalui batu | Umpan balik, kabel antardioda, penguncian repeater, jeda redstone, sumber daya kuat lain pada penghantar, efek dan uji UI langsung |
| Block | `docking_connector`, `paired_docking_connector` | Deklarasi, model kepala terpisah. Head tidak memiliki item | `server/dock.rs` dan `docking.rs` mengunci dengan redstone | Fisika menguji persaingan pasangan. Server menguji rollback dan late join simulasi | Transfer item, fluida, energi, animasi, suara dan tumbukan kepala |
| Block | `altitude_sensor`, `velocity_sensor` | Deklarasi, model dan ValueBox | `onboard.rs` menghitung sinyal. `server/sublevel.rs` menyimpan pengaturan | Fisika menguji skala daya. Server dan codec menguji batas konfigurasi | Uji darat, gerak miring, visual dan UI lintas perangkat |
| Block | `gimbal_sensor`, `optical_sensor`, `laser_pointer`, `laser_sensor`, `navigation_table` | Deklarasi dan model | Belum ada perilaku asli yang ditemukan | Belum ada uji fungsi | Pembacaan gimbal, sensing optik, arah laser, keluaran sinyal dan navigasi |
| Block | `analog_transmission`, `directional_gearshift` | Deklarasi dan model | `onboard/transmission.rs` memodelkan poros dan pembalik bertanda | Fisika menguji aturan poros dan gearshift umum | Rasio analog, state dinamis, aturan konfigurasi dan model bergerak |
| Block | `auger_shaft`, `auger_cog` | Deklarasi dan model | Skema blok ditetapkan importer. Belum ditemukan simulasi auger khusus | Importer memeriksa keberadaan tipe | Mekanisme gerak, kinetik, display dan efek |
| Block | `steering_wheel`, `throttle_lever` | Deklarasi dan model | `interact.rs` dan kontrol pilot. Trim onboard dari `onboard.rs` | Fisika menguji trim. Klien menguji kontrol pilot | Bandingkan daya, mode, animasi di darat dan sentuh fisik |
| Block | `linked_typewriter` | Deklarasi dan model | Slot frekuensi dan sinyal selama tombol ditahan pada kapal | Fisika menguji tahan dan lepas. Codec menguji paket | Entitas blok dunia, Curios, slot hantu dan beberapa pemain |
| Block | `directional_linked_receiver`, `modulating_linked_receiver` | Deklarasi dan model | Belum ditemukan adaptor receiver khusus | Belum ada | Keluaran, frekuensi, arah, modulasi dan jaringan |
| Block | `redstone_accumulator` | Deklarasi dan model | `onboard.rs` memperlakukan accumulator sebagai penghantar sederhana | Belum ada uji akumulasi | Isi dan lepas daya, timing, analog dan persistensi |
| Block | `redstone_inductor` | Deklarasi, model dan bentuk empat arah | Kapal dan darat membaca belakang dan mengirim sinyal normal atau terbalik ke depan. Kabel tersambung sepanjang sumbu. Garis panel dan interval di HUD | Uji bidikan kapal miring, alas dan kumparan setelah muat ulang, daya langsung dan lemah, masukan samping, inversi, izin, kunci pas dan bunyi | Teks pada kumparan, animasi dan efek |
| Block | `redstone_magnet` | Deklarasi dan model | Belum ditemukan adaptor magnet khusus | Belum ada | Interaksi listrik dan fisika, state, audio dan visual |
| Block | `copper_handle`, `iron_handle`, `<color>_handle` | Deklarasi dan model | Penempatan dan tampilan. Belum ditemukan perilaku pegangan khusus | Belum ada | Pegangan pemain, gerak relatif, state dan sinkronisasi |
| Block | `<color>_portable_engine` | Deklarasi dan model | `catalog.rs` mengenali engine. Jaringan dan fallback memberi tenaga kapal | Fisika menguji poros, propeler dan putus daya | Bahan bakar, inventaris, stres, animasi, redstone dan lifecycle mesin |
| Block | `<color>_nameplate` | Deklarasi dan model | `server/nameplate.rs` dan UI menyimpan serta menggambar nama kapal | Codec menguji Unicode. Ledger mencatat pemulihan dan proyeksi glif | Darat, beberapa papan, wax, dye dan perangkat fisik |
| Block | `white_symmetric_sail`, `<dyed>_symmetric_sail` | Deklarasi dan model. Tachyon membentuk block item juga untuk warna nonputih | `placement.rs` dan `aero.rs` mengatur placement dan gaya normal bidang | Klien menguji model placement. Fisika menguji gaya dan jatuh | Pewarnaan dan loot referensi, migrasi item, gaya dan windmill Create |
| Item | `physics_assembler`, `swivel_bearing`, `rope_winch`, `rope_connector`, `docking_connector`, `torsion_spring` | Block item dan model | Penempatan melalui deklarasi dan tag placement | Klien menguji arah Docking Connector. Belum ada uji item lengkap | Penempatan, loot dan resep tiap item |
| Item | `spring` | Satu ID item disuplai oleh deklarasi blok, dengan model | Pemasangan dan pengembalian melalui `server/spring.rs` | Server menguji konsumsi dan pengembalian | Cocokkan sifat item mandiri dan placement tanpa duplikasi |
| Item | `altitude_sensor`, `velocity_sensor`, `gimbal_sensor`, `optical_sensor`, `laser_pointer`, `laser_sensor`, `navigation_table`, `linked_typewriter`, `directional_linked_receiver`, `modulating_linked_receiver` | Block item dan model | Penempatan melalui deklarasi | Belum ada uji item khusus | Resep, loot, placement dan penggunaan khusus |
| Item | `analog_transmission`, `directional_gearshift`, `auger_shaft`, `auger_cog`, `steering_wheel`, `throttle_lever`, `redstone_accumulator`, `redstone_magnet` | Block item dan model | Penempatan melalui deklarasi | Belum ada uji item khusus | Resep, loot dan pemasangan sesuai orientasi |
| Item | `redstone_inductor` | Block item dan model | Masukan mengikuti arah horizontal yang berlawanan dengan pandangan pemain | Uji empat arah, enam sisi dan kedua posisi berjongkok | Resep, loot dan uji penempatan dalam game |
| Item | `copper_handle`, `iron_handle`, `<color>_handle`, `<color>_portable_engine`, `<color>_nameplate` | Block item dan model | Penempatan melalui deklarasi | Belum ada uji item khusus | Pewarnaan, resep, loot dan placement |
| Item | `white_symmetric_sail` | Block item dan model. Referensi memberi item hanya untuk putih | `placement.rs` menangani deret layar | Klien menguji pratinjau semua sumbu | Pewarnaan dan loot kembali ke item putih |
| Item | `contraption_diagram` | Deklarasi dan model | Alat inspeksi dan layar tiga proyeksi | Klien menguji bidikan. Codec menguji payload | Entitas diagram yang ditempatkan, perilaku darat dan LAN |
| Item | `creative_physics_staff` | Deklarasi dan model dengan komponen render | `server.rs` mengangkat, melempar dan melepas kapal | Fisika menguji hover dan jatuh. Server menguji buka ulang | Bandingkan mode, hak akses dan kontrol referensi |
| Item | `engine_assembly`, `gyroscopic_mechanism`, `incomplete_engine_assembly`, `incomplete_gyroscopic_mechanism` | Deklarasi dan model | Bahan dan perantara recipe yang dibawa importer | Belum ada uji urutan khusus | Uji siklus sequenced assembly, komponen dan visibilitas tab |
| Item | `honey_glue` | Deklarasi dan model | `glue.rs` menggambar permukaan luar. `server/honey.rs` menyatukan seleksi yang beririsan atau berbagi muka | Server menguji jembatan, sudut kosong, resize dan rollback | Uji sambungan miring, tampilan setelah muat ulang dan LAN |
| Item | `rope_coupling` | Deklarasi dan model | Memilih ujung dan memasang tali dalam `server/rope.rs` | Server menguji pasangan, batas jarak dan transfer | Bandingkan umpan balik, mode dan sentuhan fisik |
| Item | `plunger_launcher` | Deklarasi item tahan 100 penggunaan dan model | `server/plunger.rs` menangani dua tembakan dan lepas kait | Server menguji jarak, pemuatan, pemindahan dan paket | Suplai udara Backtank, gerak, model dan efek referensi |
| Block entity | `physics_assembler`, `swivel_bearing`, `swivel_bearing_link_block` | Adaptor state dan rotor kapal | Transaksi perakitan dan model sendi | Server menguji rollback, orientasi dan ubah mode | Data BE darat, siklus rotor referensi dan LAN |
| Block entity | `rope_winch`, `rope_connector`, `spring` | Adaptor pasangan persisten | Server dan Rapier mengatur sambungan dan pesan klien | Server dan Fisika seperti blok terkait | Tumbukan segmen, drum, efek, Threshold Switch dan LAN |
| Block entity | `docking_connector` | Adaptor pasangan konektor | Simpan pasangan dan tahan dua benda dengan sendi tetap | Server menguji rollback dan pemulihan. Fisika menguji klaim | Capability item, fluida dan energi serta lifecycle transfer |
| Block entity | `altitude_sensor`, `velocity_sensor`, `throttle_lever` | Adaptor state konfigurasi | Kargo kapal menyimpan pengaturan. Fisika menghitung sinyal | Fisika menguji skala, codec menguji batas | Simpanan dan sinkronisasi dibanding referensi, termasuk darat |
| Block entity | `steering_wheel`, `linked_typewriter`, `nameplate` | Adaptor masing-masing blok. Nameplate meliputi 16 warna | UI dan state kapal di `server.rs` dan `ui/` | Fisika menguji tombol. Codec menguji nama dan konfigurasi | Darat, interaksi beberapa klien dan perangkat fisik |
| Block entity | `simple`, `directional_gearshift`, `portable_engine` | Adaptor kinetik parsial. `simple` terkait `analog_transmission` | Arah poros, RPM bertanda dan sumber daya kapal | Fisika menguji jaringan, kopling dan propeler | Redstone analog, bahan bakar, data dan ticking mesin |
| Block entity | `torsion_spring` | Entitas blok asli di darat dan data kargo kapal | `server/torsion.rs` mengatur sudut, penahanan oleh redstone dan putaran balik di kapal dan darat lewat `TorsionSpringOutput`. ValueBox menyimpan `ScrollValue` 1–360° | Server menguji langkah pecahan, perubahan arah, pemulihan, rollback, perakitan ulang dan migrasi. Tabel Create menguji penggantian pegas. Uji komparator darat memeriksa arah, ambang dan perubahan batas. Uji kapal memeriksa arah, isolasi, pembacaan lewat satu batu setelah muat ulang, penolakan kaca dan dua batu, izin pemain dan paket pergantian mode, serta banding dan pengurangan dengan dua kabel atau blok redstone di samping. Uji dioda memeriksa orientasi dari state repeater, rantai pengurangan 10 − (7 − 3) dan ambang 14/15 pada batu. Uji Sequenced Gearshift memeriksa batas 25° saat muat ulang serta 50° setelah rasio gigi 2× | Pergantian instruksi, beberapa sumber sekaligus, umpan balik komparator, animasi dan sinkronisasi |
| Block entity | `handle`, `gimbal_sensor`, `optical_sensor`, `laser_pointer`, `ir_sensor`, `navigation_table` | Aset blok tersedia. `handle` terkait 18 handle dan `ir_sensor` terkait `laser_sensor` | Belum ditemukan adaptor BE khusus | Belum ada uji fungsi | Pegangan, pengukuran, sinar dan navigasi |
| Block entity | `redstone_inductor` | Entitas blok Rust dan kargo | `OutputSignal`, `DelayTicks`, `ScrollValue`, tick di kapal dan di darat, papan Create, sinkronisasi interval dan validasi paket | Uji muat ulang, pendaratan, kegagalan simpan, penghalang, klik singkat, tahan enam tick, konfirmasi, pembatalan dan konversi tiga satuan | Animasi dan uji langsung di Android dan LAN |
| Block entity | `directional_linked_receiver`, `modulating_linked_receiver`, `redstone_accumulator`, `redstone_magnet` | Aset blok tersedia | Accumulator meneruskan sinyal sebagai penghantar sederhana. Belum ditemukan pemrosesan lain | Belum ada uji fungsi | Logika sinyal, jadwal, sinkronisasi dan efek fisika |
| Block entity | `auger_shaft`, `merging_glue` | Aset blok tersedia. `auger_shaft` juga terkait `auger_cog` | Belum ditemukan adaptor BE khusus | Importer menguji keberadaan auger | Kinetik, lifecycle merging glue, data dan render |
| Entity | `honey_glue` | Adaptor zona dan paket, tanpa entitas Java | Penyimpanan per kotak, operasi per grup terhubung | Server menguji pengangkatan grup dan retensi zona lain | Bandingkan siklus hidup dengan entitas referensi setelah pendaratan |
| Entity | `launched_plunger` | Adaptor proyektil dan tali | `server/plunger.rs` dan `plunger.rs` menangani lintasan, pengait dan gambar | Server menguji kait dan late join simulasi. Klien menguji bentuk | Gerak dan redaman referensi, model dan LAN nyata |
| Entity | `contraption_diagram` | UI inspeksi pada item | `ui/diagram.rs` menggambar proyeksi kapal | Klien menguji bidikan dan codec | Entitas diagram yang ditempatkan, persistensi dan render |

## offroad

| Jenis | ID | Konten Tachyon | Perilaku Rust | Bukti yang tersedia | Celah terbuka |
|---|---|---|---|---|---|
| Block | `wheel_mount` | Deklarasi dan model | `wheels.rs`, `interact.rs` dan render kapal menangani pemasangan, steer, kompresi dan traksi | Fisika menguji kontak, kompresi dan kekakuan. Klien menguji orientasi | Cocokkan jenis ban, mesin, suara, perilaku darat dan uji kendaraan |
| Block | `borehead_bearing` | Deklarasi dan model | `server/borehead.rs` membaca jaringan, gerak dan progres pemotongan | Server menguji timeout target. Fisika menguji sumbu dan beban | Perakitan rotor dan pemotongan referensi, efek visual serta LAN |
| Block | `rockcutting_wheel` | Deklarasi dan model | `server/borehead.rs` memakai cutter ketika terhubung ke Borehead | Server menguji arah sapuan roda dan retensi progres | Perilaku mandiri, loot, renderer dan tabrakan |
| Item | `wheel_mount`, `borehead_bearing`, `rockcutting_wheel` | Block item dan model | Penempatan dari deklarasi. Arah mount disesuaikan `placement.rs` | Klien menguji arah mount | Uji placement, loot dan resep per item |
| Item | `small_tire`, `tire`, `large_tire`, `monstrous_tire` | Deklarasi dan model | `interact.rs`, `wheels.rs` dan paket pose memakai jenis ban | Fisika menguji gerak dan kontak roda. Codec membawa tipe roda | Ukur sifat tiap ukuran, placement, efek dan interaksi pemain |
| Block entity | `wheel_mount` | Adaptor ban, setelan dan pose | `server.rs`, `wheels.rs` dan paket kapal | Fisika dan codec seperti blok dan item | Inventaris dan perilaku darat. Uji save dan LAN tiap varian |
| Block entity | `borehead_bearing`, `rockcutting_wheel` | Adaptor kerja dan progres server | `server/borehead.rs` menghitung pemotongan kapal | Server menguji progres dan beban | Lifecycle darat, rotasi renderer dan persistensi referensi |
| Entity | `borehead_contraption_entity` | Adaptor sebagian melalui cutter kapal | Pemrosesan posisi cutter terhadap dunia pada `server/borehead.rs` | Server menguji sapuan cutter pada kapal | Entitas rotor tersendiri, lifecycle Create dan replikasi |

## Urutan kerja yang disarankan

1. Perbaiki selisih registrasi item bersama alur yang menggantikannya. Item layar berwarna sudah bisa dimainkan di Tachyon, jadi implementasikan pewarnaan di dunia dan drop item putih sebelum melepas item tambahan. Blok padat Levitite Blend juga memerlukan migrasi saat cairannya tersedia.
2. Pilih satu kemampuan sublevel atau satu entitas blok dari tabel dan tetapkan uji perilakunya sebelum implementasi. [Issue #7](https://github.com/rzlx217-lgtm/Tachyon/issues/7) mengatur cakupan mesin dan lifecycle sublevel. [Issue #8](https://github.com/rzlx217-lgtm/Tachyon/issues/8) mengatur tali dan attachment.
3. Pertahankan checkpoint Cannon di kapal sambil menyelesaikan animasi darat dan playtest lintas perangkat. Inventaris ini juga memisahkan celah suplai udara Backtank pada Plunger Launcher, mekanisme sensor, cairan dan entitas bergerak.
