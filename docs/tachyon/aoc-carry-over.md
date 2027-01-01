# All of Create: hasil ukur carry-over W1 dan W4b

Diukur 2 Januari 2027 dengan `horizon-port-pack` terhadap instance lokal pemain (Minecraft 1.21.1 NeoForge),
**tanpa** fakta oracle NeoForge, tanpa resource 26.3 yang disiapkan, dan dengan `inventory --offline`.
Angka di sini berarti **data terbawa ke folder mod**, bukan bisa dimainkan. Belum ada yang dilihat di dalam game.

## Cara mengulang

```sh
horizon-port-pack import <instance> <work>
horizon-port-pack inventory <work> --offline
horizon-port-pack carry <work> create farmersdelight <21 mod di tabel>
```

`create` dan `farmersdelight` ikut dibawa karena kondisi `neoforge:mod_loaded` dibaca dari daftar mod yang
sedang dibawa. Membawa satu addon sendirian akan mematikan semua resep yang bersyarat `create`.

## Yang diperbaiki

| Masalah (sebelum) | Perbaikan | Dampak terukur pada 21 mod |
|---|---|---|
| Kondisi milik mod sendiri (`createfood:enabled`, `createmetalwork:enabled` dengan `id` atau `ids`) dianggap gagal | Dianggap menyala bila mod pemilik dan namespace setiap id ikut dibawa; kondisi itu dihapus dari resep | createfood dari 6 menjadi 5.470 resep, createmetalwork dari 9 menjadi 384 |
| Blok dengan state yang tidak dimiliki blok vanilla mana pun (`stack_size`, `bites`, `visible`, `large`) ditinggalkan | Dipakai template yang mencakup state terbanyak; blockstate disederhanakan ke tampilan diam (`collapse.rs`). Blok tanpa satu pun state yang cocok tetap ditinggalkan | Blok dari 2.320 menjadi 3.894 dari 3.905 |
| Bahan himpunan NeoForge (`compound`, `intersection`, `difference`) membuat resep vanilla tidak terbaca | Dihitung dari tag item milik JAR itu sendiri (`sets.rs`); tag dari luar dibiarkan | Resep vanilla berbentuk tidak terbaca dari 200 menjadi 4 |
| Resep tambahan di namespace mod lain berakhir di `outside/` | Dipindah ke `data/<mod>/recipe/compat/<ns>/`; berkas yang menimpa resep mod lain dan namespace `minecraft` tetap di luar | 34 resep (33 dari Copper Splashing, 1 dari Aquatic Ambitions) |
| Filter penghapusan pack diabaikan | `import` menulis `removals.json` dari `config/reliable_remover*` serta datapack penonaktif di `datapacks/` dan `config/paxi/datapacks/`; `carry` menerapkannya (`packwide.rs`) | Terbaca 20 resep, 16 item, 2 enchantment |

Filter diperiksa pada instance asli: terbuang 2 resep Create, 1 Enchantment Industry, 2 Generators,
2 Things and Misc, 7 Dreams n' Desires, serta 2 enchantment dan 2 resep Stuff Additions.

## Sebelum dan sesudah

Kolom "vanilla" adalah resep `minecraft:*` yang bentuk bahannya lolos pemeriksaan skrip ukur (bukan dimuat
oleh game). "Lain" adalah resep bertipe mod. "Mati" adalah resep yang kondisinya tidak terpenuhi.

| Mod | Blok di JAR | Blok dulu | Blok kini | Resep di JAR | Resep dulu | Resep kini | vanilla | lain | mati |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `createframed` | 489 | 456 | 489 | 745 | 457 | 457 | 410 | 47 | 288 |
| `i_architecture` | 164 | 156 | 164 | 255 | 255 | 255 | 255 | 0 | 0 |
| `create_factory` | 20 | 20 | 20 | 82 | 78 | 78 | 49 | 29 | 4 |
| `createcafe` | 61 | 61 | 61 | 196 | 182 | 182 | 5 | 177 | 14 |
| `createprism` | 51 | 27 | 45 | 23 | 23 | 23 | 8 | 15 | 0 |
| `bellsandwhistles` | 38 | 36 | 38 | 53 | 53 | 53 | 53 | 0 | 0 |
| `create_generators` (W1) | 0 | 0 | 0 | 9 | 9 | 7 | 0 | 7 | 0 |
| `create_copper_splashing` (W1) | 0 | 0 | 0 | 33 | 0 | 33 | 0 | 33 | 0 |
| `gallery` (W1) | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `createfood` | 1888 | 642 | 1888 | 6026 | 6 | 5470 | 3317 | 2149 | 425 |
| `dndecor` | 846 | 680 | 845 | 1109 | 821 | 821 | 805 | 16 | 288 |
| `createmetalwork` | 53 | 53 | 53 | 1562 | 9 | 384 | 0 | 384 | 1178 |
| `creategarnished` | 70 | 66 | 69 | 176 | 173 | 173 | 74 | 99 | 3 |
| `create_confectionery` | 27 | 27 | 27 | 119 | 119 | 119 | 57 | 62 | 0 |
| `create_vibrant_vaults` | 165 | 67 | 165 | 459 | 459 | 459 | 449 | 10 | 0 |
| `create_winery` | 13 | 13 | 13 | 28 | 28 | 28 | 12 | 16 | 0 |
| `sliceanddice` | 3 | 3 | 3 | 10 | 6 | 6 | 2 | 4 | 1 |
| `create_wrapped` | 1 | 1 | 1 | 20 | 20 | 20 | 13 | 7 | 0 |
| `create_aquatic_ambitions` | 3 | 3 | 3 | 96 | 65 | 66 | 12 | 54 | 30 |
| `createmechanicalconfection` | 12 | 8 | 9 | 21 | 20 | 20 | 3 | 17 | 0 |
| `create_chocolate_fountain` | 1 | 1 | 1 | 1 | 1 | 1 | 1 | 0 | 0 |
| **Jumlah** | **3905** | **2320** | **3894** | **11023** | **2784** | **8655** | **5525** | **3126** | **2231** |

Item: ke-5.174 model item di JAR terdaftar (sebagai blok atau item) sebelum maupun sesudah. Bedanya, item
milik blok yang dulu ditinggalkan dulu hanya berupa item polos yang tidak bisa ditempatkan.

Semua folder hasil 21 mod di atas (dan `farmersdelight`) lolos `Package::read` + `Content::read`.

## Yang masih gagal dan sebabnya

**Menunggu mod lain (bukan bug konverter).** Hampir semua dari 2.231 resep "mati" bersyarat mod yang tidak ada di
pack: createmetalwork 1.178 (TFMG, Create Metallurgy, Big Cannons, dan lain-lain), createfood 416,
createframed 288 dan dndecor 288 (Dye Depot, Alex's Caves), aquatic 30, cafe 14, factory 4. Sisanya di
createfood: 6 `neoforge:false`, dan beberapa yang bersyarat mod pack yang tidak ikut dibawa.

**Batas konverter atau runtime:**

- Resep bertipe mod (3.126) terbawa sebagai berkas. Port Create asli (`mod-create`) mengambil resep mesinnya lewat
  `Host::recipes_of_type`, yang membaca `data/<namespace>/recipe` dari semua mod konten, jadi resep `create:*` milik
  addon (termasuk yang dipindah ke `compat/`) ikut tersedia bagi mesinnya. Ini dari pembacaan kode, belum dilihat di
  game. Mesin Kinetica lama (`tachyon_engine/create_recipes.rs`), yang hanya dipakai tanpa port Create, tetap membaca
  `data/create/recipe` saja. `farmersdelight:*`, `create_winery:maturing`, `create_wrapped:wrapping`, dan sejenisnya
  perlu logika sendiri.
- createfood memuat resep pengganti untuk Farmer's Delight (57) dan Create (27) di namespace mereka. Di NeoForge
  berkas itu menimpa resep asli; folder mod konten tidak boleh menimpa, jadi tetap di `outside/`.
- 4 resep jus createfood memakai bahan ramuan dengan `components`.
- 11 blok tetap ditinggalkan: 6 `[bottom]` (prism), 3 `[bites]` (mechanical confection), 1 `[bites]`
  (garnished), 1 `[size]` (dndecor).
- Dua berkas bernama tidak sah (apostrof di cafe, huruf besar di mechanical confection) ditolak, sama seperti vanilla.
- Resep yang merujuk tag `c:` kosong (anggotanya dari mod yang tidak ada) tetap dibawa: anggota tag konvensi
  loader tidak diketahui importer.
- Folder hasil `create` **tidak lolos** pemuat konten: `carry` menyimpan `data/curios/tags/item/`, sedangkan
  pemuat menolaknya. Ini sudah ada sebelum perubahan ini dan belum diperbaiki.

**Alur `port` otomatis.** Dengan `--offline`, jar berisi kelas diklasifikasikan `unknown`, sehingga `port` (dan
"Import modpack") tidak membawanya; hanya dua mod tingkat `data` yang terbawa. Sebagian besar W4b harus disebut
namanya pada `carry`. Klasifikasi dengan Modrinth (online) tidak diukur.

## Belum dikerjakan

- **Isi tambahan datapack instance** (6 di `datapacks/`, 11 di `config/paxi/datapacks/`): hanya penonaktifan
  resepnya yang diterapkan. Resep baru dan pengganti (mis. `aoc_data`, `ExtraCreateRecipes`, Immersive Aircraft)
  belum dipasang ke dunia.
- `reliable_recipes` (`remove_recipe`, `replace_input`, `remove_from_tag`): pack ini hanya punya contoh
  nonaktif, jadi tidak dibuat.
- Filter hanya dibaca dari instance berupa folder, bukan dari zip CurseForge atau `.mrpack`.
- Item yang disembunyikan Reliable Remover tetap terdaftar; hanya resep yang menghasilkannya yang dibuang.
- `resourcepacks/`, `config/paxi/resourcepacks/`, worldgen IDAS/Villages/Stronghold, dan mod W1 lain tidak
  diukur ulang di sini.

## Belum dilihat di game

Semuanya. Khususnya: apakah game sanggup mendaftarkan sekitar 3.900 blok tambahan (memori, atlas, jumlah state),
bentuk dan model blok dari template tebakan, blockstate yang disederhanakan, pemuatan resep oleh server, serta
perilaku blok makanan yang kini diam (`differences` di `carry-report.json` mencatatnya per blok).
