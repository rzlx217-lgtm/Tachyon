# Farmer’s Delight 1.3.4 untuk Tachyon

Port ini ditujukan untuk JAR NeoForge Farmer’s Delight 1.21.1-1.3.4
dengan SHA-256 `139ad7696462c89c03eea463f805abffa552526c5dadaadae221dd9624cb197c`.
Importer hanya membaca data dan aset. Launcher tidak menjalankan kelas Java.
Versi lain tetap memakai jalur impor generik Tachyon.

## Mencoba di Windows

- Paket `FarmersDelight-1.3.4.hmod` memuat 132 blok dan 184 item. Gunakan
  fitur impor paket di launcher atau opsi `--dev-mod` untuk pengujian.
  Di Tachyon Windows #28 paket ini bisa dipakai untuk memeriksa model dan
  konten deklaratif. Impor JAR khusus dan logika dapur baru memerlukan klien
  yang dikompilasi dari cabang ini.
- Di folder hasil uji lokal, `Play.cmd` membuka dunia kreatif Pantry dari
  profil khusus `lab` dengan audio dinonaktifkan. Dapur berada di sekitar
  posisi 0, 106, 0. Skrip memakai build debug cabang ini bila tersedia,
  lalu memakai Windows #28 jika build tersebut belum ada.
- Untuk mengompilasi perubahan gameplay, jalankan perintah berikut di root
  repo dengan toolchain proyek. Impor JAR di launcher baru atau gunakan
  paket hasil konversi. Pakai satu salinan mod dalam satu profil.

```powershell
cargo build --locked -p horizon-client --bin tachyon-desktop
```

## Cara bermain pada klien yang memuat perubahan Rust

| Blok | Interaksi |
| --- | --- |
| Talenan | Klik kanan dengan bahan, lalu pakai pisau atau alat resep. Tangan kosong mengembalikan bahan. |
| Kompor | Nyalakan memakai pemantik dan padamkan dengan sekop. Jika tidak tertutup, kompor dapat memanggang enam bahan dengan resep api unggun. |
| Wajan | Taruh di atas sumber panas. Masukkan satu bahan yang bisa dipanggang. |
| Panci | Masukkan sampai enam bahan satu per satu. Tangan kosong mengambil bahan terakhir. Arahkan kursor untuk melihat isi dan progres lokal. Ambil hasil dengan wadah sesuai resep. |
| Sup bawang | Masukkan dua bawang, roti, dan seember susu. Setelah matang, ember kembali dan satu mangkuk dapat dipakai untuk mengambil satu porsi. |
| Hidangan | Ambil satu porsi dari hidangan besar dengan mangkuk. Sushi dapat diambil dengan tangan kosong. Potong pie menjadi empat bagian. |
| Padi | Tanam pada sumber air di atas tanah yang sesuai. Sisakan satu blok kosong untuk malai. Gunakan tepung tulang untuk mempercepat pertumbuhan. |

Sebagian fitur masih berupa adaptasi. Panci memakai klik kanan dan informasi
di layar. GUI inventaris asli, pemindahan isi lewat item panci, animasi
membalik makanan dengan wajan di tangan, pertumbuhan tomat merambat, tali,
efek makanan, dan distribusi tanaman liar belum mencapai kesetaraan penuh.
Integrasi Immersive Engineering belum tersedia. Perilaku jarak jauh, mesin
Create, isi dapur saat putus sambungan, dan animasi item dinamis masih
memerlukan pengujian langsung pada build baru.

## Menghasilkan paket dan menguji

Skrip berikut memakai Python untuk pengembangan. Importer launcher Rust
menghasilkan isi paket yang sama dengan skrip ini. Kedua jalur menyertakan
lisensi MIT dari vectorwing. Jangan memasukkan JAR, berkas game, atau
hasil konversi ke repo.

```powershell
$env:FD_JAR = (Resolve-Path ../fd.jar).Path
$env:FD_HMOD = Join-Path (Resolve-Path ..).Path 'FarmersDelight-1.3.4.hmod'
$env:FD_RESOURCES = (Resolve-Path ../runtime/Tachyon/resources).Path
python tools/farmersdelight/build.py $env:FD_JAR $env:FD_HMOD
cargo test --locked -p mod-farmers-delight -- --include-ignored --nocapture
```

Gunakan `--update-recipes` saat mengubah generator untuk memperbarui
`src/recipes.json` serta `src/overlay.json` dalam crate. Indeks menyimpan
106 resep talenan, 28 panci, dan 12 resep integrasi Create. Paket juga
memuat 169 resep tipe vanilla dan satu adaptasi adonan. Ada bahan yang
bergantung pada mod pendamping. Sebagian tag menggunakan pilihan bawaan
untuk profil tanpa NeoForge.

### Referensi geometri 1.21.1

`../oracle/tools/ModelOracle.java` memanggil `FaceBakery.bakeQuad`
dari klien Minecraft 1.21.1 dengan nama kelas terpetakan dan pustaka
versi tersebut. Ketiga alat Java disimpan terpisah dari patch Rust dalam folder lokal oracle/tools. Jalankan di direktori oracle memakai JDK 21.
Berkas `cp.txt` adalah argfile lokal yang berisi opsi `-cp` beserta
classpath klien, dependensi, dan direktori saat ini. Variabel
`$env:MC_ASSETS_JAR` menunjuk ke arsip sumber daya vanilla 1.21.1.

```powershell
javac --release 21 -proc:none '@cp.txt' -d . tools/ModelOracle.java tools/ReferenceView.java
java '@cp.txt' ModelOracle $env:FD_JAR $env:MC_ASSETS_JAR quads.json
java '@cp.txt' ReferenceView quads.json $env:FD_JAR
$env:FD_ORACLE = (Resolve-Path ./quads.json).Path
cargo test --manifest-path ../game/Cargo.toml --locked -p mod-farmers-delight --test content -- --ignored --nocapture
```

Hasil referensi mencakup 473 kombinasi model dan rotasi untuk 8.174 bidang
blok statis. Uji memeriksa nama tekstur, urutan sudut, posisi dan UV dengan
toleransi absolut 0,00001. Titik awal bidang boleh berbeda. Papan tanda
Java memakai renderer entitas terpisah, sehingga 68 blok papan diuji
secara terpisah. `signs.py` membangun permukaan papan dan rantai
dengan UV dari atlas asli berukuran 64 × 32. Dua model item wajan
menyesuaikan override yang sebelumnya memerlukan renderer Java.

`ReferenceView` menghasilkan empat gambar pembanding dengan pencahayaan
sederhana tanpa menjalankan NeoForge. Tangkapan game diambil melalui
renderer Vulkan Tachyon dengan kamera, arah, dan FOV yang sesuai.
Untuk memeriksa dua pasang tangkapan 1920 × 1200 dari dunia Pantry,
jalankan perintah ini di root repo.

```powershell
java ../oracle/tools/FrameCheck.java ../front ../stove-pair
```

Uji ini memeriksa bahwa api berubah di setiap pasang gambar dan
membandingkan tujuh area statis. Periksa secara visual juga saat berjalan
mengitari blok, terutama ujung gagang, tepi makanan, rantai, bagian dalam
lemari, sambungan tanaman dan kondisi berair. Kesamaan geometri tidak
menjamin pencahayaan, animasi atau interaksi identik di semua perangkat.
