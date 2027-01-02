# Port Create: Connected

`create_connected` 1.3.4 (MC 1.21.1) sebagai tambahan opsional di samping port Create native. Di modpack
All of Create: Aeronautics ada 27 quest yang meminta barangnya.

## Lisensi dan cara kerja

- Mod aslinya AGPL-3.0. Port ini ditulis sendiri dari kontrak yang bisa diamati (block state, kunci NBT,
  resep, tag, nama di lang, tanda tangan dan konstanta dari `javap`). Tidak ada kode, tekstur, model atau
  teks mod di repo.
- Aset, resep, loot dan tag dibaca dari JAR milik pemain saat impor (`horizon-port-pack/src/connected.rs`),
  lalu ditulis ke `horizon-mods/create_connected`. Impor hanya menerima versi `1.3.4-mc1.21.1` (dicek dari
  string versi, bukan SHA).
- Perilaku native terdaftar sebagai entri mod tersendiri (`mod_create::connected_entry`), hanya kalau paket
  di atas ada, aktif dan versinya cocok. Tanpa paket itu tidak ada id baru yang terdaftar dan daftar mod
  Create tetap sama seperti sebelumnya.

## Yang sudah diport

Semua blok tanpa biaya stres kecuali disebut.

| Blok | Perilaku |
|---|---|
| Parallel Gearbox | Empat muka melintang sumbu; tiap muka berputar mengikuti tanda arah sumbunya sendiri, dari mana pun masuknya |
| 6-way Gearbox | Seperti parallel, ditambah dua muka di sumbu pada setengah kecepatan dan arah terbalik (kalau digerakkan dari sana, cincin berputar 2x) |
| Brass Gearbox | Parallel dikali balik arah per muka (`face_1..4_flipped`, awalnya seperti gearbox biasa). Wrench membalik muka yang diklik |
| Tiga item vertikal | Menaruh gearbox rebah; gearbox rebah menjatuhkan item vertikalnya |
| Inverted Clutch / Gearshift | Poros biasa selama diberi redstone, terputus / membalik kalau tidak |
| Overstress Clutch | Saat jaringan overstress menunggu jeda (value box 1..72000 tick, bawaan 1) lalu melepas dan tetap lepas; redstone atau wrench menyambung lagi. Comparator 15/0 |
| Centrifugal Clutch | Ambang -256..256 (bawaan 64): positif menyambung pada \|rpm\| >= ambang, negatif pada \|rpm\| <= \|ambang\|, tidak pernah saat diam. Comparator |
| Freewheel Clutch | Opsi searah jarum jam (bawaan, hanya rpm negatif) atau sebaliknya. Comparator |
| (kedua clutch di atas saat lepas) | Hanya keluaran di ujung `facing` yang diputus. Putaran yang masuk lewat ujung itu tetap diteruskan ke belakang |
| Shear Pin | Poros; patah tanpa drop 0..4 tick setelah jaringannya overstress |
| Brake | Poros; 16384 SU per RPM selama diberi redstone |
| Encased Chain Cogwheel | Chain drive yang juga roda gigi kecil |
| Cross Connector (dan versi andesite/brass) | Dua jalur poros lurus yang tidak saling menyentuh |
| Crank Wheel kecil dan besar | Hand crank (32 rpm, kapasitas 8) dengan roda gigi di sekelilingnya |
| Fan catalyst | Bekerja lewat tag `create:fan_processing_catalysts/*`: splashing, smoking, blasting, haunting. Seething dan sanding hanya berupa blok, karena tipe prosesnya milik mod lain |

Di vessel Aeronautics (Sable sublevel) blok-blok di atas ikut jaringan kinetik vessel, clutch tetap
berpindah keadaan, dan Crank Wheel bisa diengkol.

## Perbedaan dari mod asli

- Hook penempatan tidak bisa membaca tetangga, jadi blok ditaruh mengikuti arah pemain lalu diluruskan
  dengan tetangganya sesaat kemudian.
- Tidak ada asap pada Brake atau Shear Pin, dan Crank Wheel tidak punya bantuan penempatan. Posisi Crank
  Wheel besar tidak divalidasi seperti roda gigi besar.
- Clutch satu arah yang lepas menggambar poros keluarannya diam, walau diputar dari ujung itu.
- Nilai stres memakai bawaan mod; config servernya tidak dibaca.
- Di vessel: Shear Pin tidak bisa patah, dan value box clutch tidak bisa diubah (nilai dari darat dipakai).
- Di kontrapsi Create (bearing, piston, kereta) blok tambahan ini belum bergerak sebagai mesin.

## Belum diport

Kinetic Battery dan Kinetic Bridge, Sequenced Pulse Generator, Linked Transmitter, Inventory Access Port,
Inventory Bridge, Item Silo, Fluid Vessel, blok dekoratif dan copycat.

## Verifikasi

Aturan kinetik diuji di `create-kinetics` (`rules/connected.rs`), jalur vessel di `aeronautics-physics`,
impor di `horizon-port-pack`, dan pemuatan tambahan di `tachyon_native_mods.rs`. Semuanya berjalan di CI
(`tachyon-check.yml`).

Yang **belum** diuji sama sekali: permainan sungguhan. Tampilan poros dan gagang engkol, value box di
layar, pemuatan resep dan tag dari paket hasil impor, serta perilaku di vessel yang bergerak masih perlu
dicoba di game.

Stempel staging Create naik ke `.tachyon-create-horizon-v5` karena tag katalis fan Create sekarang memuat
entri opsional untuk tambahan ini; instalasi lama akan di-staging ulang.
