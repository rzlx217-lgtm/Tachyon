# Create: Quantum Voyages

Ubah putaran poros Create menjadi energi kuantum (QE). Gunakan energi itu untuk mengunjungi Bulan, menyeberangi sabuk asteroid, lalu membawa pulang bahan pembuat motor portabel.

## Memasang paket uji terbatas

Gunakan berkas draf hanya untuk pengujian pribadi. Paket ini memuat resource Minecraft 26.3. Jangan memublikasikan draf atau mengunggah ulang isinya. Berkas JAR mod pihak ketiga tidak disertakan. Aktifkan **Create 6.0.10**, **Create Aeronautics 1.3.3**, Simulated dan Offroad lewat menu mod Tachyon. Gunakan dunia baru atau salinan cadangan karena ukuran dimensi ruang angkasa berubah.

- **Windows x64**. Ekstrak ZIP ke folder baru. Jalankan `Tachyon.exe` di folder `Tachyon`. Biarkan folder `resources` di sebelahnya. Buka `Hanggar-3D.html` untuk merancang roket secara lokal.
- **Android ARM64**. Perangkat memerlukan Android 10 atau lebih baru dan Vulkan. Pasang APK, beri waktu untuk ekstraksi pertama dan buka menu mod. File ini memakai ID aplikasi Tachyon biasa. Cadangkan dunia sebelum memperbarui aplikasi, terutama bila sertifikat instalasi lama berbeda. Kontrol sentuh dijelaskan pada bagian penerbangan.
- **Aktivasi**. Setelah impor, mulai ulang Tachyon dan cari tab **Create: Penjelajahan Kuantum**. Jika tab tidak muncul, periksa status impor Create dan versi program. Dunia LAN memerlukan versi program dan paket mod yang sama.

## Memasang artefak Windows dari Actions

Add-on ini terhubung langsung ke runtime Rust Tachyon 26.3. Satu paket berisi program Windows x64, konten bawaan, dan definisi add-on. Pemain menyediakan resource Minecraft dan impor Create 6.0.10 sendiri.

1. Buka proses yang berhasil di [GitHub Actions untuk Quantum Voyages](https://github.com/rzlx217-lgtm/Tachyon/actions/workflows/create-quantum-voyages.yml?query=branch%3Afeature%2Fquantum-crew-flight). Unduh artefak **Tachyon-Quantum-Voyages-Windows-x64**.
2. Buat folder uji baru dan salin folder `resources` dari instalasi Tachyon 26.3 Anda. Ekstrak artefak ke folder uji tersebut dan gabungkan kedua folder `resources`. Pastikan `Tachyon.exe`, `resources/horizon-resources.json` dan `resources/tachyon-mods/_create_addons/create_quantum/horizon-mod.toml` ada pada jalur tersebut. `revision.txt` menyebut commit pembuat program dan `SHA256SUMS` memuat checksum setiap file paket.
3. Jalankan `Tachyon.exe`. Gunakan instalasi uji terpisah. Di peluncur, pasang atau impor **Create 6.0.10** dan **Create Aeronautics 1.3.3**. Aktifkan Create, Simulated, Aeronautics, dan Offroad. Saat paket Create siap, Tachyon mengaktifkan Quantum Voyages bersama Create. Mulai dunia baru. Untuk LAN, gunakan build dan paket yang sama pada semua perangkat.
4. Simpan cadangan dunia sebelum mencoba mod. Pulang ke Dunia Utama dahulu sebelum menonaktifkan add-on atau Create. Untuk menonaktifkan add-on saja, tutup game dan gunakan `mod.create_quantum:false` di `horizon-mods.txt` pada instalasi itu.

## Merancang roket besar

**Mulailah dengan bentuk yang Anda inginkan.** Semua bagian ditempatkan satu per satu di dunia seperti blok Minecraft. Mesin mengenali sambungan enam sisi. Sentuhan di sudut tidak menyambung dua blok. Komputer hanya membaca struktur. Ia tidak membuat badan roket atau memperbaiki bagian yang hilang.

Buka `Hanggar-3D.html` dari paket Windows untuk merancang tanpa koneksi internet. **Desain baru** membuka landasan kosong. Pilih blok dan klik atau usap petak. Klik kanan untuk menghapus. **Cermin X** membantu memasang dua sisi dengan arah berlawanan. **Salin ke atas** menyalin satu lapis pada denah. Klik sebuah blok di model 3D untuk menemukan lapisan dan jenisnya. **Simpan desain** menyimpan JSON yang bisa Anda buka lagi di Hanggar. Rakit sendiri setiap lapisan di dunia. File JSON tidak mengubah dunia.

**Garuda-36** adalah contoh opsional di [Garuda-36.json](Garuda-36.json). Tingginya 36 blok dengan bentang 15 blok dan kedalaman 7 blok. Sebanyak 1.055 blok membentuk satu badan utama dan dua booster. Dek mesin memiliki tujuh pasang mesin dan ruang tekanan. Inti membawa delapan tangki dan dua ruang kargo. Anda juga bisa merancang roket tanpa booster, dengan mesin kembar di luar sumbu, atau kabin yang lebih rendah dari ujung hidung.

## Rangka dua tingkat dan rak muatan

**Cakra-42** di [Cakra-42.json](Cakra-42.json) adalah contoh roket dua tingkat setinggi 42 blok dan selebar 15 blok. Anda bisa mengubahnya atau memulai dari desain kosong. Buka **Pemisahan** di Hanggar untuk melihat roket terurai. Pada **Uji desain**, pilih tingkat atas, tingkat bawah atau salah satu booster untuk memutar bagian tersebut sendiri. Angka di bawah pemilih menunjukkan blok, massa, dorongan dan sisa toleransi keseimbangan bagian itu. Angka di bawah garis pembatas tetap berlaku untuk roket utuh. Klik baris kopling, mesin atas, atau rak untuk melihat potongan pada lapisan itu.

| Lapisan Cakra-42 | Yang dirakit |
| --- | --- |
| Y 1–2 | Lima pasang mesin dan ruang tekanan di tengah, satu pasang pada setiap booster. Komputer berada di X 0, Y 2, Z 3. |
| Y 3–21 | Tiga tangki di sumbu Y 3–5, pintu masuk di X 0, Y 3, Z 3. Pada X ±4, Z 0, pasang klem di Y 5 dan 15. Kedua booster berakhir di Y 20. |
| Y 22 | Sembilan **Cincin Antartahap** membentuk tanda tambah. Dari tengah, rentangkan dua blok ke setiap arah. |
| Y 23–24 | Lima mesin atas dengan ruang tekanan sendiri, rangka dan komputer kedua. Mesin atas baru menyala saat tingkat bawah lepas. |
| Y 25–28 | Empat tangki di tengah, dua modul kargo mengapit pintu kedua, dua rak di X 0, Y 26, Z ±3. Untuk memasang muatan lepas, letakkan kotak shulker di Y 27 dan sisakan Y 28 di atasnya untuk membuka tutup. |
| Y 29–42 | Rangka, panel, pelapis miring, kaca kabin dan satu kokpit di puncak. |

**Merancang sambungan sendiri.** Gunakan satu lapisan pemisah horizontal berisi Cincin Antartahap dan udara. Pasang satu cincin tepat di sumbu landasan dan satu di bawah setiap mesin atas. Semua cincin harus tersambung ke tingkat bawah. Sisakan minimal tiga lapisan di bawah cincin dan jarak tiga blok ke kokpit di atasnya. Jangan meneruskan dinding atau pipa melalui lapisan ini. Setelah terpisah, kedua bagian tetap perlu rangka yang menyatu, tangki, mesin, ruang tekanan dan jalur bahan bakar masing-masing. Klem booster hanya boleh dipasang pada tingkat bawah. Uji daya angkat sekali lagi setelah semua booster lepas. Lima mesin inti Cakra harus mampu mengangkat kedua tingkat sebelum dipisah.

**Mengganti muatan.** Pasang Rak Muatan pada tingkat yang membawa kokpit. Letakkan kotak shulker biasa atau berwarna tepat di atasnya. Kotak tidak perlu dilem. Saat mendarat, buka untuk mengambil barang atau tambang dan ganti seluruh kotak di darat. Komputer menghitung berat kotak serta barang di dalamnya pada posisi rak yang sebenarnya. Tempatkan dua beban berat di sisi berlawanan. Kotak yang hanya menyentuh dinding tidak ikut terbang. Untuk kargo permanen, buka Modul Kargo dengan klik kanan. Modul ini memiliki 27 slot.

**Menguji isi tiap wadah.** Di Hanggar, buka **Uji desain** lalu **Atur per wadah**. Centang rak yang akan membawa kotak shulker dan masukkan jumlah barang per wadah. Pilih **Terapkan ke denah** lalu periksa kembali massa dan keseimbangan. Hanggar menggunakan massa 1 kg per barang dengan batas 27 × 64 barang per wadah. Di dunia, kapasitas sebenarnya mengikuti ukuran tumpukan setiap jenis barang. **Simpan desain** menyimpan posisi kotak dan jumlah barang di JSON, sehingga Anda bisa membandingkan susunan berbeda. Jenis dan isi barang di dunia tetap harus Anda masukkan sendiri.

**Bahan bakar dua tingkat.** Komputer mengisi cadangan tingkat bawah lebih dahulu. Energi di tingkat atas tidak bisa menutup kekurangan tangki bawah. Untuk tingkat bawah beserta booster, siapkan 4.000 QE per 6.000 kg atau bagiannya. Energi ini dipotong saat pemisahan tingkat bawah berhasil disimpan. Tingkat atas memakai 4.000 QE per 6.000 kg ke Bulan atau 8.000 QE ke sabuk asteroid. Energi atas dipotong saat tiba dan mencakup perjalanan pulang. Jika batal setelah pemisahan, bahan bakar yang sudah digunakan tingkat bawah tetap terpakai.

| Kondisi Cakra-42 | Blok | Massa | Bulan | Sabuk asteroid |
| --- | ---: | ---: | ---: | ---: |
| Seluruh roket dengan rak kosong | 1.178 | 23.773 kg | 20.000 QE | 28.000 QE |
| Tingkat bawah beserta kedua booster | 831 | 15.986 kg | 12.000 QE | 12.000 QE |
| Tingkat atas dengan rak kosong | 347 | 7.787 kg | 8.000 QE | 16.000 QE |

Untuk Bulan, isi tiga tangki bawah dan dua tangki atas. Untuk asteroid, isi ketujuh tangki. Dua kotak shulker berisi 27 tumpukan berukuran 64 per kotak dan dua modul berisi masing-masing 12 barang menghasilkan massa total 27.413 kg. Periksa ulang angka komputer bila menambah muatan.

**Pulang.** Jangan membongkar tingkat bawah saat tingkat atas sedang pergi. Sesudah booster terpisah, mereka mendarat otomatis di kedua sisi landasan. Tingkat bawah membawa kembali cincin di atasnya. Tingkat atas akan kembali tepat di atas cincin itu. Jika ada penyangga yang hilang, pulihkan cincin di posisi yang dilaporkan sebelum mencoba merapat lagi. Gunakan akses kedua di pintu tingkat atas selama di Bulan atau sabuk asteroid.

### Cara membangun

1. Pilih bidang datar, misalnya 21 × 21 untuk Garuda. Buat lantai padat di bawah mesin dan tempat booster kembali. Letakkan **Penggerak Kuantum** dengan poros horizontal, lalu **Landasan Peluncuran** tepat di atasnya. Anggap landasan sebagai X 0, Y 0, Z 0. Pada denah, atas berarti utara atau Z negatif.
2. Susun semua **Mesin Roket Kuantum** tingkat pertama pada Y 1. Pusat bidang mesin boleh kosong. Di Y 2, tempatkan **Ruang Tekanan** tepat di atas setiap mesin. Satu mesin biasa dengan ruang tekanan menyediakan 96 kN, cukup untuk sekitar 4.660 kg pada T/W 2,1. Satu mesin ringan tanpa ruang tekanan hanya mengangkat sekitar 815 kg. Sisakan jalur kosong ke langit setidaknya 52 blok di atas bagian tertinggi.
3. Hubungkan ruang tekanan ke **Tangki Bahan Bakar Kuantum** dengan **Rangka Penyalur Bahan Bakar**. Tangki boleh saling menempel. Rangka, manifold, ruang tekanan, tangki, dan klem bisa mengalirkan bahan bakar. Panel dan kaca hanya membentuk badan. Setelah booster dilepas, mesin utama harus tetap terhubung ke tangki.
4. Buat badan berongga menggunakan **Panel Badan Roket**. Pasang **Ubin Pelindung Panas** di bagian bawah dan **Kaca Kabin** di sekitar kabin. Pasang **Pelapis Aerodinamis** di sisi luar untuk meruncingkan bahu atau hidung. Taruh **satu Kokpit Roket** tepat di sumbu landasan minimal di Y 3. Kosongkan dua blok tepat di atas kokpit untuk pilot. Jika hidungnya lebih tinggi, teruskan rangka di samping ruang ini. Buat akses dari permukaan dengan **Pintu Masuk Roket** dan pasang **Komputer Penerbangan** agar mudah dicapai dari tanah.
5. Jika memakai booster, sisakan celah satu blok sepanjang sisinya. Hubungkan hanya dengan **Klem Pemisah Booster**, sejajarkan jalur bahan bakar, dan beri setiap booster mesin sendiri. Maksimum empat booster. Tangki, kokpit, kargo, pintu, dan komputer tetap di badan utama. Hindari sayap di atas jalur pulang booster.
6. Klik komputer dengan tangan kosong untuk membuka layarnya. Gambar di kiri menunjukkan badan roket dari depan: mesin oranye, tangki tembaga, kabin sian. Batang di kanan menunjukkan rasio dorong terhadap berat, sisa keseimbangan dan energi setiap tingkat. Garis tegak pada batang adalah batas minimal. Rasio dorong perlu 210%. Dua garis pada batang energi menandai kebutuhan ke Bulan dan sabuk asteroid. Selama struktur belum lengkap, layar menampilkan daftar bagian yang masih kurang. Baris bawah selalu menyebut satu hal berikutnya yang perlu diperbaiki. Klik dengan kunci pas Create untuk mengisi satu tangki setiap kali. Jika penggerak kehabisan energi, biarkan poros mengisinya lagi. Untuk Garuda, komputer ada di X 0, Y 2, Z 3, pintu tepat di atasnya, dan kargo ada di kedua sisi pintu.

### Perangkat airframe tambahan

Paket ini juga menyediakan lima blok pendukung baru untuk rakitan yang lebih teknis. **Manifold Bahan Bakar** mengalirkan bahan bakar antara tangki dan ruang tekanan, sama seperti Rangka Penyalur tetapi lebih berat (80 kg). **Unit Kendali Reaksi** menjadi rumah vernier dan kendali sikap. Setiap unit memberi 20% tambahan laju bank orbital, hingga empat unit. **Kaki Pendaratan** memperlebar tumpuan saat turun dan menaikkan batas sentuh lunak 0,75 m/dtk per kaki, maksimal empat kaki. Satu manifold membuat satu klik kunci pas di komputer mengisi tangki demi tangki selama penggerak masih punya energi. **Radiator Termal** (40 kg) mendinginkan mesin sehingga dorongan di orbit naik 10% per radiator, hingga empat. Pembakaran selesai lebih cepat dengan cadangan Δv yang sama. **Beacon Navigasi** (30 kg) menyala sebagai lampu penanda dan mempercepat kunci navigasi orbit 3 detik per beacon, hingga dua. Blok-blok ini punya resep Create sendiri dan dapat masuk ke badan yang direkatkan. Unit Kendali Reaksi dan radiator tidak menggantikan mesin atau ruang tekanan. Kelima blok tersedia di palet Hanggar. Di landasan, HUD menampilkan jumlah RCS, kaki, manifold, radiator, dan beacon yang benar-benar terbaca dari airframe.

### Memadukan bahan bangunan lain

Pada roket besar, Anda boleh mengganti bagian dinding dengan blok biasa. Gunakan **Super Glue** Create untuk mengikatnya ke bagian yang ikut terbang. Kaca, kaca film, kaca berwarna, blok besi, tembaga, kuarsa, beton, terakota, papan, dan beberapa casing Create bisa dipakai. Komputer menghitung massa setiap bahan. Misalnya satu panel bermassa 12 kg, kaca 50 kg, dan blok besi 450 kg. Tempel di sisi yang seimbang. Hindari merekatkan lantai, menara peluncuran, peti biasa, atau mesin Create yang tidak termasuk rangka roket.

Sambungan lem ikut bersama bagian yang dilepas dan kembali setelah mendarat. Gunakan **Modul Kargo** atau **Rak Muatan** dengan kotak shulker untuk barang yang dibawa. Denah Hanggar hanya menghitung bahan roket di paletnya. Setelah menambahkan blok lain, bacalah komputer di dunia untuk mendapatkan angka yang tepat.

### Apa yang menentukan kelayakan terbang

| Pemeriksaan | Cara memperbaiki |
| --- | --- |
| Ukuran | Tempatkan maksimal 2.048 blok dalam X dan Z −7 sampai +7, tinggi maksimal 46 blok. Landasan tetap di tanah. |
| Bentuk | Tinggi minimal 1,25 kali bentang terbesar. Jika penampang terbesar lebih dari tiga blok, isi lapisan teratas maksimal setengah penampang tersebut. Di Dunia Utama, hambatan udara dihitung dari permukaan yang terpapar pada setiap kolom dan kuadrat kecepatan. Bahu bertingkat dan pelapis miring mengurangi hambatan. Efeknya tetap ada ketika mesin dimatikan. |
| Keseimbangan | Setiap barang di ruang kargo menambah 1 kg pada letak ruang itu. Geser kargo atau mesin hingga pusat massa berada dalam batas koreksi. Toleransi 12% jarak vertikal antara pusat massa dan mesin, dibatasi 0,30–1,40 m. |
| Tahapan | Periksa dorongan dan keseimbangan seluruh rakitan, inti setelah pemisahan, dan setiap booster. Setiap bagian perlu jalur turun sendiri. |
| Ruang | Singkirkan penyangga, derek, dan bagian lepas dari kolom yang dilalui roket. Sediakan lantai aman di luar jejak roket untuk turun dari kabin. |

Pada roket besar satu tingkat, untuk **setiap 6.000 kg atau bagiannya**, siapkan satu tangki penuh (4.000 QE) untuk Bulan atau dua untuk sabuk asteroid. Biaya mencakup perjalanan pulang. Garuda tanpa muatan memerlukan 16.000 QE ke Bulan dan 32.000 QE ke sabuk asteroid. Biaya dihitung sebelum lepas landas dan dipotong sekali setelah tujuan menerima roket. Di Hanggar, pilih pembagian merata atau satu posisi kargo untuk menguji ketidakseimbangan. Angka komputer di dunia memakai posisi barang yang sebenarnya.

### Naik bersama kru

Di Cakra-42 dan Garuda-36, pilot masuk dulu lewat pintu dengan peta tujuan. Tunggu di landasan sebelum menyalakan mesin atau mengaktifkan bantuan. Dua teman bisa mendekati pintu yang sama dan menggunakan **Masuk** atau mengetik `/aero pilot` satu per satu. Perintah itu juga bisa dipakai untuk turun sebelum hitung mundur. Pilot di tengah memegang kendali. Penumpang ikut di tingkat atas saat booster dan tingkat bawah lepas.

Jika merancang kabin sendiri, gunakan kokpit sebagai acuan. Letakkan tiga rangka dorong berjajar sepanjang X pada Y -9 dan Z 0. Kosongkan tiga blok di atas setiap kursi dan pasang kaca kabin di X 0, Y -7, Z -2 dan 2. Sediakan pintu masuk yang bisa dijangkau dari tanah. Saat peta dipakai pada pintu, roket dirakit lalu pemain berdiri di ambang pintu. Proses masuk berlangsung beberapa tick di sepanjang kabin. Tunggu sampai pesan **Kabin terkunci • Kendali aktif** sebelum menyalakan mesin.

Baris di bawah kartu penerbangan selalu menyebut tombol berikutnya yang perlu ditekan. Minimap kanan atas berubah menjadi peta orbit yang lebih besar saat masuk orbit. Jika pendaratan ditolak, periksa ruang keluar, landasan dan cincin antartahap. Jangan membangun ulang roket di tempat pendaratan selama misi. Setelah jalur aman, tekan **G** untuk mencoba lagi atau **B** untuk kembali ke titik keberangkatan.

### Membangun akselerator dan mesin besar

1. Pasang **Penggerak Kuantum** menghadap ke atas. Hubungkan poros Create dari bawah. Susun delapan **Kumparan Akselerator** mengelilinginya pada ketinggian yang sama. Bentuknya persegi 3 × 3 dengan penggerak di tengah, termasuk empat sudut.
2. Klik pusat dengan tangan kosong. Periksa jumlah kumparan 8/8 dan energi minimal 4.000 QE. Pegang **satu** serpihan kecubung lalu klik pusat untuk menghasilkan **Kristal Terakselerasi**. Cincin yang tidak lengkap tidak menghabiskan bahan atau energi.
3. Gunakan kristal untuk membuat **Pendorong Berat**. Di lantai mesin, pasang satu **Nosel Samping** pada masing-masing sisi utara, selatan, barat dan timur inti. Setiap nosel hanya boleh terhubung ke satu inti. Letakkan **Ruang Tekanan** tepat di atas inti dan hubungkan ke tangki. Lima saluran buang menghasilkan total 288 kN, setara sekitar 13.980 kg pada T/W 2,1. Periksa keseimbangan ulang jika memadukan dua ukuran mesin.

### Memasang kursi dan pintu

Tumpuk dua **Pintu Masuk Roket** pada arah yang sama. Sisakan jalan setinggi dua blok di kedua sisi, sejajar sumbu Z. Anda dapat berjalan melewati rangka. Klik dengan peta untuk masuk ke posisi pilot melalui pintu yang dipilih. Perpindahan terakhir ke kokpit masih dibantu.

Pasang satu atau dua **Kursi Kru** di atas lantai tingkat yang membawa kokpit. Sisakan dua blok udara di atas setiap kursi. Setelah pilot naik, dekati pintu dan gunakan **Masuk** sebelum peluncuran. Jika ada kursi fisik, hanya kursi tersebut yang bisa ditempati penumpang. Desain lama tanpa kursi tetap memakai dua kursi bawaan jika susunan dek cocok.

### Penerbangan manual melalui orbit

Klik pintu atau kokpit dengan **Peta Bulan** atau **Peta Asteroid**. Anda kini duduk di kabin. Gunakan **F5** untuk melihat roket dari luar. **G** menyalakan atau mematikan bantuan kapan saja. Mode awal manual. Perintah `/aero status` menyalin bacaan penerbangan ke obrolan. Di orbit, **Q/E** memutar badan roket ke kiri/kanan mengelilingi pusat massanya, bersama kru di dalamnya. Dorongan radial dan bidang orbit mengikuti kemiringan itu. Sudutnya tampil sebagai **Kemiringan** di HUD dan bertahan saat tombol dilepas. Bantuan (**G**) menegakkannya kembali. Roket selalu tiba di tujuan dalam posisi tegak. **U/O** tetap tersedia sebagai pasangan roll lama. Sejak hitung mundur sampai mendarat, Q tidak menjatuhkan barang dan E tidak membuka inventaris. Atur barang bawaan selagi roket masih di landasan.

| Fase | Kendali dan sasaran |
| --- | --- |
| Landasan | Tekan **Spasi** sekali untuk hitung mundur delapan detik. **B** membatalkan peluncuran. |
| Menanjak | **Spasi** menaikkan gas, **C** menurunkannya, **Z** mematikan dorongan. Setelah pemisahan selesai dan melewati 6 m, **WASD** mengarahkan roket hingga 32 m dari sumbu landasan. Batang di bawah kartu menunjukkan gas. Garis putih tegak padanya adalah gas untuk melayang (**Imbang**). Lingkar kecil di kanan menunjukkan geseran dari sumbu landasan. |
| Booster samping | Jika ada booster, tekan **Y** mulai 12 m. Roket menunggu di sekitar 21 m hingga dipisah. Booster kembali sendiri. Tambah gas bila perlu. |
| Tingkat bawah | Jika ada Cincin Antartahap, tekan **Y** mulai 26 m. Di sekitar 34 m roket menunggu pemisahan. Tingkat atas melayang di sekitar 36 m sampai tingkat bawah kembali. Terus naik sampai 144 m dari Bumi atau 64 m dari Bulan dan sabuk asteroid untuk memasuki orbit parkir. |
| Orbit | **W** menambah laju, **S** melawan laju. **Spasi / C** memberi dorongan radial keluar / masuk. **A / D** mengubah bidang orbit. Badan roket ikut bergerak di sekitar titik parkir hingga 64 m per sumbu mendatar dan 12 m vertikal. Lepas tombol untuk mengerem gerak lokal. Lintasan orbit tetap berjalan. **R** mempercepat gerak orbit 4× saat meluncur bebas. Dorongan mengembalikan laju waktu ke 1×. |
| Transfer | Tekan **Y** saat panel mengizinkan transfer. Navigasi mengunci paling cepat 12 detik setelah masuk orbit, atau 6 detik dengan dua beacon. **B** mengalihkan roket kembali ke tempat keberangkatan. Jalur yang tidak aman atau cadangan Δv yang habis juga memicu pengalihan. |
| Pendekatan | Tunggu roket melayang 28 m di atas landasan tujuan. Tekan **C** sebentar untuk mulai turun. **WASD** menggeser posisi hingga 8 m per sumbu saat melayang. Di dekat tanah roket kembali sejajar dengan landasan. |
| Menyentuh tanah | Ketuk **Spasi** untuk mengerem sebelum menyentuh tanah. Usahakan laju turun maksimal 3 m/dtk, atau hingga 6 m/dtk dengan empat Kaki Pendaratan. **B** mengaktifkan bantuan pendaratan. Saat berhenti, roket kembali menjadi blok dan Anda turun ke lantai di sampingnya. |

Perhatikan nyala di tiap nosel aktif saat menambah gas. Suara mesin mengikuti dorongan. Di ruang hampa pilot masih mendengarnya di kabin, sedangkan pengamat jauh tidak mendengar suara merambat. Roket bertingkat memerlukan peta agar urutan pemisahan dan lokasi pulang dapat ditetapkan.

**Latihan orbit pertama.** Pada ketinggian awal 200 m, tahan W sampai titik tertinggi lintasan (**Ap**) mendekati 600 m untuk Bulan atau 1.100 m untuk asteroid. Lepaskan dan tekan R. Saat mendekati Ap, matikan percepatan waktu dan dorong maju lagi agar titik terendah (**Pe**) naik. Gunakan S bila Ap terlalu tinggi. Pertahankan kemiringan di bawah 8°. Pada peta orbit, lingkar oranye putus-putus menunjukkan sasaran dan garis putih menunjukkan lintasan saat ini. Wajik sian adalah roket Anda. Dua wajik putih menandai Ap dan Pe. Angka Ap dan Pe berubah sian saat sudah masuk batas. Setiap lintasan membawa cadangan manuver Δv 900 m/dtk. Nilai ini terpisah dari QE untuk transfer.

**Di tujuan**, landasan besar berada di X 8, Y 64, Z −24. Ikuti jalan terang menuju relai dan area penjelajahan. Untuk pulang bersama kargo, klik pintu atau kokpit dengan **tangan kosong** atau peta yang sama. Tiket di kokpit mencakup perjalanan pulang meski tangki 0 QE. Gunakan Spasi untuk berangkat atau G untuk bantuan. Pertahankan kokpit, lantai dan ruang kosong di lokasi asal. Inti bisa kembali tanpa booster. Booster yang sudah mendarat tersambung lagi saat inti kembali ke susunan semula.

Pada layar sentuh, **Mulai**, **Bantu**, **Pisah** dan **Loncat** mengikuti fase misi. Seret stik kiri maju atau mundur untuk Pro / Retro dan ke samping untuk mengubah bidang orbit. Geser jari kanan pada pengatur dorongan untuk manuver radial. Lepaskan kedua jari untuk meluncur bebas.

## Roket ringan untuk latihan

![Susunan dua tangki, cara mengisi energi dan kendali roket](Panduan-cepat.png)

Roket dapat diterbangkan dengan tangan kosong untuk menjelajahi satu dimensi. Untuk membawa hasil tambang antardimensi, gunakan peta pada kokpit. Peta tidak habis dipakai.

| Tujuan | Biaya roket pulang pergi | Tangki penuh | Biaya penggerak untuk pemain saja |
| --- | ---: | ---: | ---: |
| Bulan | 4.000 QE | 1 | 2.000 QE |
| Sabuk asteroid | 8.000 QE | 2 | 4.000 QE |

1. Pilih lapangan terbuka. Pasang satu **Landasan Peluncuran** di tengah lantai datar minimal 5 × 5. Sediakan jalan turun dua blok dari pusat dan ruang terbuka sampai 31 blok di atas kokpit.
2. Tumpuk **Mesin Roket Kuantum**, satu atau dua **Tangki Bahan Bakar Kuantum**, lalu **Kokpit Roket** di atas landasan. Mesin harus tepat di tengah. Tidak perlu lem untuk menyambung modul roket yang sisinya bersentuhan.
3. Untuk menambah ruang penyimpanan, pasang **Modul Kargo** di sisi tangki. Buka modul untuk mengisi 27 slot. Pasang **Sirip Pendaratan** pada sisi mesin agar kakinya lebih lebar. Tahan tombol mengendap saat memasang blok pada wadah.
4. Isi sel kosong pada Penggerak Kuantum. Klik setiap tangki kosong dengan satu sel terisi. Sel kosong kembali ke tangan. Klik dengan tangan kosong untuk membaca muatan, atau pakai sel kosong pada tangki penuh untuk mengambil kembali 4.000 QE.
5. Untuk rute terpandu, berdiri di sisi roket dan klik kanan kokpit dengan **Peta Bulan** atau **Peta Asteroid** di tangan utama. Mesin menyala selama 1,5 detik sebelum roket naik. Tekan **B** saat menanjak untuk membatalkan. Mesin fisika Aeronautics mengangkat roket dan pilot sejauh 24 blok sebelum perpindahan dimensi.
6. Setelah berpindah, pilot berdiri di sisi landasan. Roket turun 14 blok dengan kendali otomatis dan kembali menjadi blok yang bisa dibuka. Tunggu sampai pendaratan selesai. Simpan barang di kargo, kemudian klik kokpit dengan tangan kosong atau peta tujuan yang sama untuk pulang. Biaya pulang sudah tercakup. Pertahankan kokpit dan landasan asal sampai roket kembali.
7. Dalam keadaan darurat, gunakan relai atau mengendap sambil memakai peta ke udara untuk pulang sendiri. **Roket dan kargo tetap di tempatnya.** Gunakan penggerak di Dunia Utama untuk kembali mengambilnya.

Contoh susunan untuk dua tujuan, dilihat dari samping. Dua sirip lain dapat dipasang di depan dan belakang mesin.

```text
                  [ Kokpit ]
                  [ Tangki ] [ Kargo ]
                  [ Tangki ]
        [ Sirip ] [ Mesin  ] [ Sirip ]
───────────────── [Landasan] ────────────────
```

### Mengisi langsung dari poros Create

Pasang satu Penggerak Kuantum di sisi landasan pada ketinggian yang sama atau tepat di bawahnya. Hubungkan ujung poros yang berputar ke soket penggerak. Klik kanan **tangki** dengan **Wrench** (kunci pas Create) untuk mengisi sampai penuh. Anda bisa menjangkau tangki meski sirip menutupi penggerak. Ulangi untuk setiap tangki pada kolom tengah di atas mesin.

Penggerak hanya menyuplai kekurangan energi. Jika masih tersisa 3.200 QE setelah latihan terbang, penggerak akan menyalurkan 800 QE. Jika energi kurang, muatan keduanya tetap utuh. Pengisian hanya terjadi saat Anda memakai kunci pas. Untuk mengecek muatan tanpa mengisinya, gunakan tangan kosong.

### Kendali manual Aeronautics

Di Dunia Utama, klik kanan kokpit dengan tangan kosong. Sediakan bahan bakar di tangki. Tekan **F5** untuk melihat roket dari luar. Jarak kamera mengikuti panjang badan roket. Kartu di atas layar menampilkan mode terbang, sisa QE, laju vertikal, ketinggian, dan daya angkat. Batang di bawahnya menunjukkan proporsi bahan bakar semua tangki. Warnanya berubah oranye saat bahan bakar menipis atau roket turun terlalu cepat. Di udara, pengendali mempertahankan ketinggian selama ada energi. Biaya per tick mengikuti gaya dorong. Penggunaan manual mengurangi muatan yang tersedia untuk penerbangan terpandu.

| Tombol bawaan | Fungsi |
| --- | --- |
| Spasi / C | Naik / turun |
| W / S | Maju mengikuti arah roket / mundur |
| A / D | Putar arah |
| I / K dan U / O | Atur kemiringan depan dan samping |
| B | Rem saat terbang manual. Batalkan lepas landas saat terbang dengan peta |
| X | Kembalikan roket menjadi blok saat sudah mendarat. Pilot turun di sisi landasan |
| V atau Shift | Tinggalkan kemudi. Hindari turun saat masih di udara |

Rute langsung roket ringan memakai satu kokpit paling atas dan komponen ringan dalam ruang 3 × 3 × 10 dengan satu pilot. Dengan memasang satu ruang tekanan, Anda beralih ke aturan roket besar dan penerbangan orbit. Pada roket ringan semua mesin sejajar di lapisan terbawah. Mesin ringan tunggal mengangkat hingga 815 kg dengan T/W 3,0. Rakitan beberapa mesin memakai cadangan T/W 2,1. Untuk mempertahankan rute ringan, gunakan hanya komponen ringan. Rangka besar boleh membawa pelapis biasa yang direkatkan.

## Perjalanan dengan Penggerak Kuantum

1. Buat **Penggerak Kuantum** dan **Peta Bulan**. Di mode kreatif, keduanya ada di tab **Create: Penjelajahan Kuantum**. Arahkan kursor ke peta, mesin atau sel di inventaris untuk melihat petunjuk.
2. Klik ujung poros Create yang berputar untuk memasang penggerak. Kedua soket baja mengikuti sumbu muka penempatan. Sambungkan kincir air, engkol, atau motor kreatif. Penggerak memerlukan 16 SU per RPM. Saat jaringan kelebihan beban, pengisian berhenti.
3. Klik penggerak dengan tangan kosong untuk membaca energi. Satu segmen menyala tiap 2.000 QE, hingga 8.000 QE. Komparator mengeluarkan sinyal 0, 4, 8, 12 atau 15. Setiap 8 RPM menghasilkan 1 QE per tick, jadi pada 32 RPM, pengisian 2.000 QE perlu sekitar 25 detik pada 20 TPS.
4. Berdirilah di lantai padat di Dunia Utama. Bawa beliung batu atau lebih baik, makanan, dan blok jembatan. Gunakan Peta Bulan pada penggerak untuk berangkat. Biaya 2.000 QE mencakup perjalanan pulang. Peta bisa dipakai kembali.
5. Di Bulan, gunakan peta ke udara untuk memindai koordinat X dan Z gugus **Prisma Bulan** terdekat. Cari dua pilar batu dan kristal perak. Tambang setidaknya dua prisma untuk peta berikutnya dan satu lagi untuk motor.
6. **Untuk pulang**, mengendap sambil menggunakan peta ke udara. Jika peta hilang, klik **Relai Pulang** bertanda panah dengan tangan kosong di X 8, Y 65, Z 5. Kedua tujuan punya relai. Titik pulang tersimpan pada pemain dan tidak memerlukan penggerak kedua.
7. Buat **Peta Asteroid** dan isi penggerak hingga 4.000 QE. Gunakan peta itu pada penggerak di Dunia Utama. Pindai koordinat bijih, bangun jembatan di antara asteroid dan tambang **Bijih Bintang** dengan urat logam pucat. Hindari jatuh ke kehampaan. Air menguap dan tempat tidur tidak menetapkan titik muncul di kedua tujuan.
8. Lebur empat bijih menjadi **Batangan Bintang** dan buat **Motor Kuantum**. Isi **Sel Kuantum Kosong** pada penggerak dengan 4.000 QE. Gunakan sel terisi pada motor kosong untuk memperoleh 64 RPM dan kapasitas 1.024 SU selama 20 detik pada 20 TPS. Sel kosong kembali ke tangan. Motor tetap menghabiskan energi ketika porosnya macet atau tidak terhubung.

## Menjelajahi kedua tujuan

**Lompatan kuantum** membantu menyeberangi celah. Bawa Sel Kuantum Terisi di tangan utama, bidik sisi atas blok padat sejauh 4–48 blok, lalu mengendap sambil menggunakan sel. Pastikan ada ruang dua blok di atas tujuan. Satu lompatan memakai 4.000 QE dan mengembalikan sel kosong. Jika bidikan meleset atau tujuan terhalang, muatan tetap utuh. Lompatan hanya bekerja di Bulan dan sabuk asteroid. Simpan peta untuk pulang.

Untuk mengisi penggerak dari nol, waktu berikut mengasumsikan jaringan stabil pada 20 TPS.

| Muatan | Kegunaan | 16 RPM | 32 RPM | 64 RPM |
| --- | --- | ---: | ---: | ---: |
| 2.000 QE | Pergi ke Bulan dan kembali | 50 dtk | 25 dtk | 12,5 dtk |
| 4.000 QE | Pergi ke sabuk asteroid atau mengisi satu sel | 100 dtk | 50 dtk | 25 dtk |
| 8.000 QE | Satu perjalanan ke sabuk asteroid dan satu sel | 200 dtk | 100 dtk | 50 dtk |

Di Bulan, gravitasi pilot dan roket menjadi seperenam dari biasanya. Di sabuk asteroid, gravitasi turun menjadi sepersepuluh. Di kedua tempat ini tidak ada hambatan udara pada roket selama misi. Sesuaikan gas untuk melayang dan beri waktu lebih lama saat beralih dari menanjak ke turun. Jarak jatuh aman dan kerusakan akibat jatuh ikut disesuaikan. Cobalah melompat di landasan sebelum menyeberangi celah. Gravitasi rendah tidak melindungi Anda dari kehampaan. Saat meninggalkan dimensi luar angkasa, efek ini hilang.

Lihat ke selatan sedikit di atas cakrawala. Planet biru terlihat dari Bulan, sedangkan planet bercincin terlihat dari sabuk asteroid. Keduanya dapat menjadi penunjuk arah saat Anda jauh dari landasan.

## Resep meja kerja

[Lihat pola resep bergambar](Resep-roket.png). Setiap huruf pada pola mewakili satu bahan. Titik berarti slot kosong. Nama komponen Create mengikuti inventaris berbahasa Inggris. Buat dua Penggerak Kuantum agar satu bisa dipakai untuk merakit mesin roket dan satu lagi untuk memasok energi.

| Hasil | Pola tiga baris | Bahan |
| --- | --- | --- |
| Penggerak Kuantum | `CAC / SDS / CRC` | C Copper Sheet, A Serpihan Batu Kecubung, S Shaft, D Andesite Casing, R Balok Redstone |
| Peta Bulan | `.P. / ACA / .P.` | P kertas, A Serpihan Batu Kecubung, C kompas |
| Peta Asteroid | `.P. / LCL / .P.` | P kertas, L Prisma Bulan, C kompas |
| Sel Kuantum Kosong | `.G. / CAC / .G.` | G kaca, C Copper Sheet, A Serpihan Batu Kecubung |
| Motor Kuantum | `ILI / SDS / IRI` | I Batangan Bintang, L Prisma Bulan, S Shaft, D Andesite Casing, R Balok Redstone |
| Landasan Peluncuran | `III / RAR / SSS` | I Iron Sheet, R Serbuk Redstone, A Andesite Casing, S batu halus |
| Mesin Roket Kuantum | `IPI / MDM / O.O` | I Iron Sheet, P Precision Mechanism, M Balok Magma, D Penggerak Kuantum, O obsidian |
| Tangki Bahan Bakar Kuantum | `.I. / TCT / .I.` | I Iron Sheet, T Fluid Tank, C Sel Kuantum Kosong |
| Kokpit Roket | `GGG / EPE / IAI` | G Kaca Film (Tinted Glass), E Electron Tube, P Precision Mechanism, I Iron Sheet, A Andesite Casing |
| Modul Kargo | `.I. / IBI / .I.` | I Iron Sheet, B tong |
| 4 Sirip Pendaratan | `..I / .IF / III` | I Iron Sheet, F Shaft |
| 32 Panel Badan Roket | `.I. / IAI / .I.` | I Iron Sheet, A Andesite Alloy |
| 16 Rangka Penyalur Bahan Bakar | `ISI / APA / ISI` | I Iron Sheet, S Shaft, A Andesite Alloy, P Fluid Pipe |
| 24 Ubin Pelindung Panas | `CRC / IBI / CRC` | C bola tanah liat, R pasir merah, I Iron Sheet, B basal |
| 8 Kaca Kabin | `IGI / GGG / IGI` | I Iron Sheet, G Kaca Film |
| 6 Pelapis Aerodinamis | `..H / .HH / HHH` | H Panel Badan Roket |
| Ruang Tekanan | `IFI / CTC / IFI` | I Iron Sheet, F Fluid Pipe, C Copper Sheet, T Fluid Tank |
| 2 Klem Pemisah Booster | `.I. / FPF / .R.` | I Iron Sheet, F Rangka Penyalur Bahan Bakar, P piston, R Serbuk Redstone |
| 4 Cincin Antartahap | `IFI / APA / IFI` | I Iron Sheet, F Rangka Penyalur Bahan Bakar, A Klem Pemisah Booster, P Precision Mechanism |
| 2 Rak Muatan | `III / F.F / ASA` | I Iron Sheet, F Rangka Penyalur Bahan Bakar, A Andesite Alloy, S Shaft |
| Kursi Kru | `L.. / LLL / IFI` | L kulit, I Iron Sheet, F rangka |
| Kumparan Akselerator ×2 | `CRC / GFG / CRC` | C Copper Sheet, R redstone, G kaca, F Fluid Pipe |
| Pendorong Berat | `IPI / EXE / CBC` | I Iron Sheet, P Precision Mechanism, E mesin roket, X kristal terakselerasi, C Copper Sheet, B perisai panas |
| Nosel Samping ×4 | `CFC / I.I / B.B` | C Copper Sheet, F Fluid Pipe, I Iron Sheet, B perisai panas |
| Pintu Masuk Roket | `.I. / GDG / .I.` | I Iron Sheet, G Kaca Kabin, D pintu besi |
| Manifold Bahan Bakar | `IFI / TCT / IFI` | I Iron Sheet, F Fluid Pipe, T Fluid Tank, C Copper Sheet |
| Unit Kendali Reaksi | `ICI / RCR / ICI` | I Iron Sheet, C Copper Sheet, R Precision Mechanism |
| Kaki Pendaratan | `I.I / IFI / I.I` | I Iron Sheet, F Shaft |
| Radiator Termal | `CCC / IFI / CCC` | C Copper Sheet, I Iron Sheet, F Fluid Pipe |
| Beacon Navigasi | `GGG / CRC / GGG` | G kaca, C Copper Sheet, R Serbuk Redstone |
| Komputer Penerbangan | `GCG / EPE / IRI` | G Kaca Kabin, C kompas, E Electron Tube, P Precision Mechanism, I Iron Sheet, R repeater |

## Batas dan pemecahan masalah

- Roket besar memakai fisika Aeronautics di dekat landasan dan simulasi orbit tiga dimensi berskala kecil di ruang orbit. Peralihan antarwilayah menggunakan transfer kuantum. Roket mengikuti sumbu landasan selama pemisahan dan penyelarasan akhir. Permukaan Bumi mengikuti ketinggian dan lintasan secara langsung. Bentuk benuanya prosedural dan tidak menyalin peta dunia pemain. Pendaratan keras dicatat, tanpa merusak kapal. Versi ini belum memodelkan tata surya berskala nyata, suhu masuk atmosfer, oksigen, atau pakaian astronaut.
- Satu roket membawa satu pilot dan hingga dua penumpang. Tunggu sampai roket sebelumnya mengosongkan landasan dan ruang orbit. Jika sambungan terputus di orbit, buka kembali dunia dengan pemain yang sama. Gunakan B untuk kembali ke tempat keberangkatan.
- Buka tab **Bahan** di Hanggar untuk melihat jumlah setiap blok dan resep. Angka energi dihitung untuk rancangan saat itu. Periksa kembali setelah menambah kargo atau mengubah mesin.
- Jika roket ditolak, periksa jalur di atas setiap modul dan akses ke landasan. Kosongkan area pusat di X 8, Y 65, Z 8 di tujuan. Roket lain yang sudah mendarat dapat menghalangi jalur. Pendaratan tidak mengganti blok yang menghalangi. Jangan tinggalkan kemudi sewaktu meluncur.
- Koordinat pemindai menunjuk lokasi endapan yang dibentuk generator. Setelah lokasi ditambang, pindah sekurangnya 64 blok untuk mencari gugus lain.
- Untuk perjalanan tanpa roket dan roket ringan, lokasi pendaratan awal di kedua tujuan berada di X 8, Y 65, Z 8. Sisakan ruang dua blok di atas lantai. Server memeriksa ulang lokasi saat tiba, termasuk jika chunk sempat ditutup. Jika landasan terhalang, server mencari lantai aman di sekitarnya. Jika seluruh landasan hilang, server mencoba membawa pemain kembali ke titik asal.
- Bila sebuah mod membatalkan perpindahan setelah biaya dipotong, biaya itu tersimpan pada pemain untuk percobaan berikutnya. Tunggu 1,5 detik lalu gunakan peta lagi. Jika beralih ke tujuan yang lebih mahal, cukup bayar selisihnya. Saat pulang ke pangkalan udara yang sudah dibongkar, sistem mencari permukaan aman di bawahnya atau memeriksa titik muncul dunia.
- Jika mesin tidak menyala, periksa arah soket, kapasitas stres dan putaran poros. Muatan mesin tersimpan di dunia. Habiskan atau pindahkan energi ke sel sebelum menambang mesin.
- Jika tab mod tidak muncul, pastikan Create aktif, `horizon-mods/create/.tachyon-create-horizon-v4` sudah terbentuk melalui impor dan folder konten cocok dengan versi program. Memasang file konten saja pada biner lama tidak mengaktifkan kode Rust.

## Integrasi dan pengujian

Tachyon memakai runtime Rust Horizon dan port native Create 6.0.10. Fitur Cargo `quantum-voyages` pada `mod-create` menghubungkan `crates/mod-quantum-voyages` ke jaringan kinetika Create lewat `mod_create::report_kinetic_node`. Muatan tersimpan dalam block entity mesin. Titik asal dan biaya perjalanan tersimpan pada masing-masing pemain. Server memutuskan perpindahan dan mengatur gravitasi. Klien menggambar bintang dan planet hanya ketika pemain berada di luar angkasa.

`crates/horizon-client/src/tachyon_native_mods.rs` memeriksa paket sebelum memasang hook. Konten berada di `tachyon/content/_create_addons/create_quantum` agar pemindai konten biasa melewatinya ketika Create tidak aktif. Dua tujuan memakai generator deterministik dengan aturan medan terpisah. Kode di `crates/mod-aeronautics/src/server/rocket.rs` menggunakan sistem perakitan, penyimpanan kargo dan pendaratan Aeronautics. `crates/aeronautics-physics/src/rocket.rs` memasok gaya dorong ke Rapier. Model, tekstur dan ikon dibuat dari awal dengan `python tachyon/art/quantum_voyages.py` dan Pillow. Blok ada di `quantum_blocks.py`. Semua sisi memakai kerapatan dua piksel per satuan model dan satu kode warna: putih untuk kulit, grafit untuk struktur, tembaga untuk bahan bakar, sian untuk energi kuantum, oranye untuk kendali dan tanda bahaya. `python tachyon/art/preview.py OUT.png` menggambar model tanpa membuka game. `python tachyon/art/posters.py --browser JALUR_BROWSER` membuat ulang kedua poster panduan dari resep dan model terbaru.

```sh
cargo fmt -p mod-quantum-voyages --check
cargo test --locked -p mod-quantum-voyages
cargo clippy --locked -p mod-quantum-voyages --all-targets --no-deps -- -D warnings
cargo test --locked -p aeronautics-physics -p mod-aeronautics --lib -- --test-threads=1
cargo test --locked -p create-kinetics --lib -- --test-threads=1
cargo test --locked -p mod-create --features quantum-voyages -- --test-threads=1
cargo test --locked -p horizon-mod-package --features runtime-process --test tachyon_create_decl
cargo test --locked -p horizon-client --lib -- tachyon_native_mods::tests
```

Workflow `.github/workflows/create-quantum-voyages.yml` menjalankan tes di Linux, memeriksa kompilasi klien Tachyon beserta add-on untuk Android ARM64, dan membangun artefak Windows pada push di branch fitur atau main. Paket Windows di Actions disimpan 14 hari.

Jika cache resource Tachyon 26.3 tersedia di GitHub, job `expedition` menjalankan program dari artefak di dunia sementara. Tes mengisi mesin dari poros Create, menguji sel dan motor, menyimpan dunia di Bulan, memuatnya kembali, memakai relai pulang, mengunjungi sabuk asteroid, menguji lompatan dengan sel, lalu pulang dengan peta. Tes memeriksa posisi, gravitasi, endapan dan sisa muatan. Di dunia kedua, tes merakit roket dalam mode kreatif, mengisi 12 batang emas lewat layar Modul Kargo dan meluncur dalam Survival. Tes memeriksa slot terakhir di Bulan, membuka ulang dunia, menambah tujuh batang emas melalui layar kargo, lalu membawa roket dan 19 batang emas pulang. Tes berikutnya menerbangkan roket secara manual, mengisi kedua tangki dari poros Create di bawah landasan, lalu menguji perjalanan pulang pergi ke sabuk asteroid dengan kargo. Laporan serta tangkapan layar tersimpan selama 7 hari dalam `Quantum-Voyages-flight-test`. Saat cache tidak tersedia, job menampilkan peringatan dan melewati pengujian di game.

Job `large-rocket` merakit Garuda-36, mencoba peluncuran dengan saluran rusak, mengisi tangki, melepas booster, melakukan manuver manual di orbit dan memeriksa pemulihan kargo. Job `modular-rocket` menggunakan Cakra-42 untuk memeriksa pemisahan kedua, pertukaran kotak di Bulan, pemakaian energi pada kedua tingkat, serta penyatuan kembali di landasan. Hanya pengujian di dunia sementara yang menggunakan perintah untuk mempercepat penyusunan blok.

Untuk mengulang pengujian dari repositori di Windows, jalankan `python -B .github/tachyon/quantum.py dist/Tachyon.exe PATH_RESOURCES hasil-uji --jar PATH_JAR_CREATE --aero-jar PATH_JAR_AERONAUTICS`. Sesuaikan jalur ke artefak, resource, dan kedua JAR milik Anda. Gunakan `--rockets-only` untuk menguji roket ringan atau `--large` untuk Garuda-36. Gunakan `--modular` untuk Cakra-42. Folder sementara tempat dunia uji disimpan ditampilkan saat mulai.

Ketiga job penerbangan memeriksa apakah dua baris koordinat terbaca di samping atau di bawah panel pada tangkapan layar 960 × 540. Untuk Garuda dan Cakra, tes juga memeriksa detail permukaan Bumi saat menanjak dan di orbit.

Job `lan-returns` (`--lan`) menjalankan dua klien dengan folder terpisah. Tamu dan host memakai satu Penggerak Kuantum dari posisi berbeda, bertemu di Bulan dan pulang bergantian melalui relai. Pada perjalanan kedua, tamu berganti titik berangkat, keluar di Bulan lalu masuk lagi setelah host pulang. Tes memeriksa posisi saat masuk ulang, gravitasi dan titik pulang masing-masing pemain, serta empat segmen muatan penggerak. Laporan `Quantum-Voyages-lan-returns` mencakup tangkapan layar `lan-rejoin.png`. Jalankan hanya di jaringan tepercaya karena dunia sementara terbuka untuk LAN dengan perintah tamu aktif.
