# Impor FTB Quests ke Horizon Quests

Bagian quest dari [gelombang W1](all-of-create-aeronautics-plan.md). Perintah `quests` membaca `config/ftbquests/quests/` (SNBT) dari instance pemain dan menulis paket Horizon Quests untuk dipakai lokal. Hasil konversi memuat teks milik modpack, jadi jangan di-commit atau dirilis.

```sh
cargo run -p horizon-port-pack-cli -- quests <instance> <folder baru> [--lang pt_br]
```

Isi folder keluaran mengikuti susunan folder game:

| Path | Isi |
|---|---|
| `config/horizon_quests/quests/` | Pengaturan, chapter dan reward table. Game membacanya sebagai quest modpack, menggantikan quest dari data pack (termasuk Chronicles) di dunia yang tidak punya quest sendiri. |
| `horizon-mods/ftb_quest_filters/` | Tag item pengganti filter "salah satu dari ini" milik FTB Filter System. Aktifkan seperti content mod lain. |
| `ftb-quests-report.json` | Jumlah, mod yang dibutuhkan tiap chapter, dan semua hal yang berubah saat konversi. |

ID memakai ID FTB dalam huruf kecil. Konversi ulang dari modpack yang sama tidak menghapus progres pemain.

## Hasil pada All of Create: Aeronautics

Diukur 1 Januari 2027. Pemeriksa bawaan Horizon Quests memuat seluruh hasil tanpa error atau peringatan.

| Chapter | Quest | Task | Reward | Reward table | Filter jadi tag |
|---:|---:|---:|---:|---:|---:|
| 32 | 662 | 853 | 476 | 3 | 10 |

Modpack ini berisi 32 file chapter, bukan 33 seperti tertulis di rencana induk.

Lima chapter hanya meminta item dari Minecraft, Create dan Create Aeronautics: `welcome`, `egetting_started`, `ecopper_age`, `simulated` dan `offroad`. Chapter lain tetap tampil, tetapi baru bisa diselesaikan setelah mod yang tercantum di `needs` tersedia.

### Mod yang menahan quest

Dihitung 2 Januari 2027 dari item dan blok yang diminta tiap task. **287 dari 662 quest** hanya meminta Minecraft, Create dan Create Aeronautics, atau tidak meminta item sama sekali. Hampir semua quest lain menunggu satu mod saja, jadi setiap mod yang selesai langsung membuka sejumlah quest di kolom kedua.

| Mod | Quest yang terbuka | Gelombang |
|---|---:|---|
| `electroenergetics` | 39 | W4a |
| `create_new_age` | 32 | W4a |
| `create_connected` | 27 | W4a |
| `create_confectionery` | 23 | W4b |
| `create_submarine` | 20 | W3 |
| `immersive_aircraft` | 20 | W5 |
| `create_optical` | 19 | W4a |
| `bits_n_tracks` | 18 | W3 |
| `createthrusters` | 16 | W3 |
| `petrochem`, `createdieselgenerators` | 14 dan 14 | W4a |
| `createpropulsion` | 13 | W3 |

Angka ini menghitung item yang diminta, bukan apakah quest sebelumnya dalam rantai bisa diselesaikan.

## Yang berubah saat konversi

- Warna dan format teks (`&6`, `&l`) dihapus. Penanda halaman dan gambar di deskripsi dilewati.
- Quest tanpa judul memakai nama dari ID item task pertama, dalam bahasa Inggris.
- Bentuk `gear`, `octagon` dan `pentagon` menjadi heksagon. Bentuk lain yang tidak dikenal menjadi lingkaran.
- Reward `loot` menjadi undian biasa. `all_table` diurai menjadi satu reward per isi tabel.
- Task yang tidak bisa diperiksa, misalnya `observation`, menjadi centang manual.
- Task opsional, gambar kanvas dan tautan quest dilewati.
- Komponen item (isi ramuan, isi sandwich) diabaikan pada task dan reward.

Semua kecuali empat butir pertama tercatat per quest di laporan.

## Pengujian

```sh
cargo test -p horizon-port-pack --lib ftb_quests
FTB_QUESTS=<instance> cargo test -p horizon-port-pack --lib -- --ignored the_players_pack
```

Belum diuji di dalam game: tampilan buku, tag filter yang aktif di dunia, dan klaim reward.

## Tampilan buku quest

Buku quest memakai bahasa visual Create: meja gambar seorang insinyur. Semua tekstur digambar dari nol oleh `tachyon/art/quest_book.py`. Tidak ada aset Create yang disalin.

| Keadaan quest | Node | Garis ke quest itu |
|---|---|---|
| Terkunci | Gambar garis di kertas cetak biru | Tinta tipis |
| Bisa dikerjakan | Andesit, diam | Sabuk andesit |
| Sedang dikerjakan | Tembaga, roda gigi berputar pelan, bar di bawahnya | Sabuk andesit |
| Selesai | Kuningan, roda gigi berputar | Sabuk kuningan yang bergerak |
| Hadiah menunggu | Kuningan, berdenyut dengan tanda "!" | Sabuk kuningan yang bergerak |

Quest bulat memakai roda gigi kecil dan quest segi enam memakai roda gigi besar. Quest persegi dan wajik memakai pelat berpaku tanpa roda. Roda besar di latar berputar makin cepat seiring chapter selesai. Jarum di papan nama chapter dan tangki kaca di kanan menunjukkan progres yang sama. Chapter yang dibuka ada di label paket, dan deskripsi quest ada di selembar kertas.

Kode tampilan ada di `hq_look.rs` dan `hq_book.rs`. Jika tekstur tidak terpasang, warna polos menggantikannya.

Pratinjau tanpa menjalankan game (ikon diambil dari JAR pemain, jadi jangan commit hasilnya):

```sh
cargo run -p horizon-quests --example book_preview -- <folder quests> <id chapter> target/ui/book.json 640x360 30
python tachyon/art/quest_book_preview.py target/ui/book.json target/ui/book --jar <26.3.jar> --jar <create.jar>
```
