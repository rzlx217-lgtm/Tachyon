# Farmer’s Delight 1.3.4 untuk Tachyon

Port ini ditujukan untuk JAR NeoForge Farmer’s Delight 1.21.1-1.3.4
dengan SHA-256 `139ad7696462c89c03eea463f805abffa552526c5dadaadae221dd9624cb197c`.
Importer hanya membaca data dan aset. Launcher tidak menjalankan kelas Java.
Versi lain tetap memakai jalur impor generik Tachyon.

## Mencoba di Windows

### ZIP pengujian dari GitHub Actions

Unduh artefak `TachyonKitchen-package` dari run GitHub Actions dan buka
arsip luarnya. Cocokkan SHA-256 `TachyonKitchen.zip` dengan `SHA256SUMS.txt`,
lalu ekstrak ZIP tersebut ke folder baru. Paket hanya berisi EXE Windows x64,
skrip uji, dokumentasi dan lisensi. Siapkan Python 3.11+, JAR dengan hash di
atas dan sumber daya Tachyon 26.3 milik sendiri. Ganti kedua lokasi contoh
berikut dengan lokasi lokal. Folder sumber daya memuat `horizon-resources.json`.

```powershell
python smoke.py "C:\Mods\fd.jar" "C:\Tachyon\resources"
python smoke.py "C:\Mods\fd.jar" "C:\Tachyon\resources" --play
```

Perintah pertama memeriksa impor dan pemuatan dunia tanpa membuka jendela.
Perintah kedua membuka dunia kreatif Kitchen. Setiap pemanggilan membuat
profil sementara baru dan mencetak lokasinya. Simpan log dari profil itu bila
melaporkan masalah. Untuk mulai memasak, ambil kompor dan panci dengan
`/give @s farmersdelight:stove` dan `/give @s farmersdelight:cooking_pot`.

### Profil pengembangan Pantry

Gunakan klien yang dibangun dari `port/farmers-delight-1.3.4` dan satu
paket hasil konversi dari revisi yang sama. Untuk menguji dunia kreatif
Pantry, salin `lab/saves/Pantry` ke profil sementara lalu jalankan EXE
dengan `--world Pantry` dan `--dev-mod` yang menunjuk ke
`FarmersDelight-1.3.4-20261228-bars.hmod`. Dapur berada di sekitar `0 106 0`.
Simpan cadangan jika memindahkan dunia ke profil lain. Hindari memuat JAR dan paket yang sama
secara bersamaan.

Paket memuat 132 blok dan 184 item. Gunakan impor di launcher atau
`--dev-mod` untuk pengujian dengan sumber daya Tachyon yang sudah disiapkan.
Dari root repo, perintah berikut mengompilasi klien dengan profil Windows
yang dipakai workflow.

```powershell
cargo build -j 1 --locked -p horizon-client --bin tachyon-desktop --profile fast
```

## Cara bermain

| Blok | Interaksi |
| --- | --- |
| Talenan | Klik kanan untuk menyimpan tumpukan bahan yang sama. Pakai alat resep untuk memotong satu bahan. Tangan kosong mengambil sisa tumpukan. Jongkok dan klik dengan alat ukir untuk menyimpannya di talenan. |
| Kompor | Klik kanan dengan bahan resep api unggun. Nyalakan dengan pemantik atau bola api, padamkan dengan sekop atau ember air. |
| Wajan di atas blok | Jongkok sambil klik kanan untuk meletakkan wajan di atas sumber panas. Masukkan bahan dengan resep api unggun. |
| Wajan di tangan | Pegang wajan dan bahan pada tangan berbeda. Berdiri dekat kompor, arahkan ke ruang kosong, lalu tahan klik kanan. Klik kiri untuk membalik bahan. |
| Panci | Klik kanan untuk membuka inventaris. Isi enam slot bahan di kiri. Masukkan wadah di bawah panah dan ambil sajian di kanan bawah. Slot kanan atas menunjukkan makanan di dalam panci. |
| Sup bawang | Masukkan dua bawang di dua slot terpisah, roti, dan seember susu. Setelah matang, ember kembali dan satu mangkuk dapat dipakai untuk mengambil satu porsi. |
| Hidangan | Ambil satu porsi dari hidangan besar dengan mangkuk. Sushi dapat diambil dengan tangan kosong. Potong pie menjadi empat bagian. |
| Koloni jamur | Gunakan gunting untuk memanen satu jamur atau pisau untuk mengambil semua jamur yang siap dipanen. Sisakan koloninya agar bisa tumbuh kembali di rich soil. |
| Padi | Tanam pada sumber air di atas tanah yang sesuai. Sisakan satu blok kosong untuk malai. Gunakan tepung tulang untuk mempercepat pertumbuhan. |
| Tali | Klik kanan sambil memegang tali untuk memperpanjang ujung bawah. Saat jongkok dengan tali, ruas baru mengikuti sisi yang diklik. Klik kanan dengan tangan kosong untuk membunyikan lonceng di atas tali. Jongkok dengan kedua tangan kosong untuk menggulung satu ruas dari ujung bawah. |
| Tomat | Letakkan tali di atas tanaman. Sulur dapat memanjat hingga tiga blok tali di atas tanaman dasar. Tanaman muda tumbuh dengan tepung tulang. Klik kanan tomat matang untuk menjatuhkan satu atau dua buah, termasuk saat tepung tulang di tangan. |

Dalam mode bertahan hidup, bahan tertentu membuka resep untuk pemain yang
memilikinya. Mode kreatif menampilkan semua 28 resep. Pada layar lebar,
klik kanan tombol buku untuk menyaring resep yang dapat dibuat dengan isi
panci dan inventaris. Klik kanan hidangan untuk melihat bahan dan wadah
di slot kosong. Klik kiri untuk memasukkan satu set
bahan yang lengkap dari inventaris. Bahan yang sudah berada di panci
ikut dihitung. Resep yang belum lengkap atau tidak sesuai hanya memberi
pratinjau. Pada layar sempit, klik kiri atau kanan pada tombol buku untuk
berpindah resep. Klik panah untuk mengisi resep yang sedang ditampilkan.
Shift+klik memindahkan tumpukan bahan ke enam slot kiri dan wadah ke slot
wadah. Dua bawang dalam satu tumpukan tetap perlu dipisah untuk sup bawang.
Slot pratinjau tidak dapat diambil. Slot keluaran hanya untuk mengambil sajian.
Panci memerlukan panas dari bawah. Resep dapat berlanjut setelah layar
ditutup. Gunakan paket terbaru agar menu panci terdaftar. Hopper di atas
memasukkan bahan lewat sisi atas ke enam slot bahan. Dari sisi lain, item masuk ke slot 7. Hanya wadah
yang cocok yang dipakai untuk menyajikan makanan. Ekstraksi dari atas membaca bahan, sedangkan sisi lain
hanya mengeluarkan sajian di slot 8. Slot 6 yang menyimpan hidangan di dalam
panci tidak dapat diakses otomatis. Funnel dan chute Create membaca slot melalui
item capability panci sesuai sisi yang mereka akses. Komparator menghitung kepenuhan sembilan slot termasuk
hidangan di slot 6.

Skrip `pot_test.py` memeriksa transfer dari hopper atas dan samping, satu pulsa
dropper, penolakan pengambilan bahan oleh hopper bawah, hasil masak yang
tertahan saat hopper penuh, transfer setelah satu slot kosong, dan sinyal
komparator yang dibaca klien LAN kedua. Opsi `--create` menambahkan uji chute
masuk dari atas, funnel pengumpul dari atas, dan funnel pengambil keluaran dari
bawah. Dalam mode LAN, host dan tamu membuka menu secara terpisah untuk
memeriksa jumlah beras, sisa bahan dan hasil. Gunakan `--headless` untuk
menjalankan uji ini tanpa tangkapan layar.

Di build `f624bc66`, chute Create native menjatuhkan tiga beras di atas
panci kosong. Jalur Create native menggunakan `ITEMS` sedangkan isi panci
disimpan di data dapur per dimensi. Adapter panci sekarang melayani `ITEMS`
dan `STORAGE`. Kesembilan slot dapat dibaca. Hanya sisi atas memindahkan
bahan, dan akses tanpa arah mengikuti aturan sisi bawah. Perubahan menunggu
transaksi terluar berhasil sebelum disimpan. Funnel menyimulasikan pengambilan
agar sisa bahan di slot awal tidak menutupi hasil di slot 8.

Uji Rust untuk batas slot, komponen, dan sisa hidangan lulus bersama 49 uji
logika lain. Uji konten memeriksa 2.603 keadaan blok serta 8.174 bidang model.
[Build Windows 52183611729](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/52183611729)
untuk `1d5c200b` lulus uji `--headless --create` solo dan LAN dua proses
dengan deklarasi lokal dan paket `4032789a` (awalan SHA-256). Host dan tamu
membuka panci dari sisi berlawanan. Keduanya melihat tiga beras dari chute
dan satu beras dari funnel atas di panci terpisah. Di panci ketiga, funnel
bawah memindahkan satu nasi matang ke hopper dan menyisakan satu beras mentah.

Untuk pengujian dengan paket Create terpasang, folder sumber daya harus
memuat `tachyon-mods/horizon_quests` dan `tachyon-mods/tachyon_aeronautics`.
Skrip menyalin paket Create ke profil sementara milik setiap proses.

Untuk menguji transfer tanpa aset Create, `create_fixture.py` menyalin
deklarasi dari `tachyon/content/_create_decl` ke direktori baru. Salinan
uji menyesuaikan empat entri `place_block` dan deklarasi sprite madu dan
cokelat dengan parser desktop. Mesin tetap dijalankan oleh kode native EXE.
Uji ini tidak memeriksa tampilan, cairan atau impor paket Create lengkap.
Gunakan salinan sumber daya uji yang berisi kedua mod bawaan di atas.

```powershell
$fixture = Join-Path (Resolve-Path ..).Path ("create-test-" + [guid]::NewGuid())
python tools/farmersdelight/create_fixture.py $fixture
python tools/farmersdelight/pot_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --create --create-package $fixture
python tools/farmersdelight/pot_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --create --create-package $fixture --lan
```

Pratinjau offline `../Pratinjau-Panci-FarmersDelight.html` memakai seluruh
28 resep dan waktu masak dalam indeks port. `../Pratinjau-Hidangan-FarmersDelight.html`
memperagakan empat pie, lima hidangan berwadah, medley sushi, komparator,
dan cahaya salad dari paket yang sama. Untuk membuat ulang keduanya setelah
menyiapkan `$env:FD_HMOD`, jalankan dari root repo.

```powershell
python tools/farmersdelight/pot_preview.py $env:FD_HMOD ../Pratinjau-Panci-FarmersDelight.html
python tools/farmersdelight/feast_preview.py $env:FD_HMOD ../Pratinjau-Hidangan-FarmersDelight.html
```

Setiap masakan matang menambah hitungan resep pada panci, termasuk yang
masih menunggu wadah. Mengambil makanan dengan hopper atau memakai wadah
langsung pada panci mempertahankan hitungan itu. Saat pemain mengambil
hasil dari slot 8, pemain tersebut mempelajari resep yang tersimpan dan XP
keluar di posisi pemain. Jika panci dibongkar lebih dulu dengan aturan
jatuhan blok aktif, XP keluar di panci. Peluang pembulatan pecahan XP
dihitung terpisah untuk setiap resep. Simpanan lama mempertahankan saldo
XP tanpa membuka resep baru karena identitas resep tidak tersimpan.

Saat panci dipanen, makanan yang masih berada di slot 6 ikut terbawa
bersama jenis wadah saji. Bahan, wadah yang belum dipakai dan sajian di
slot keluaran jatuh terpisah jika aturan dunia mengizinkan. Gabungkan
panci dengan satu wadah yang sesuai di kisi kerajinan untuk mengambil
satu porsi. Panci berisi menampilkan bilah biru. Tooltip menunjukkan
jumlah porsi, ikon, dan nama hidangan. Pick Block menyalin makanan, wadah saji,
dan nama panci meskipun tanpa Ctrl. Panci di dunia tetap utuh. Nama dari
landasan tempa tampil sebagai judul menu dan tetap terbawa saat panci dipanen,
termasuk panci kosong. Format lama yang menyimpan makanan di `minecraft:container` tetap
dapat dibaca. Panci kosong tidak menghasilkan wadah tambahan.

### Pie dan hidangan besar

Makan pie saat lapar atau potong dengan pisau. Setiap gigitan atau potongan
menurunkan sinyal komparator satu tingkat dari nilai awal 4. Setelah gigitan
keempat, pie hilang. Medley sushi memberi tiga potong gulungan rumput laut,
tiga gulungan salmon, lalu dua gulungan kod tanpa perlu mangkuk.

Lima hidangan besar lainnya memerlukan mangkuk. Setelah porsi terakhir,
labu isi langsung hilang. Klik lagi untuk membongkar wadah kosong hidangan
lainnya. Pie dan nampan terlepas saat kehilangan penyangga. Cahaya salad
berkurang dari 12 ke 9, 6, 3, lalu 0 seiring berkurangnya porsi.

Paket `FarmersDelight-1.3.4-20261227-feast-v2.hmod` dari commit `06b374c2`
memiliki SHA-256 `c59abbbce47a9e6741b85fd62828e84f76f64b1f876ff680dc4d38f8d2e3f5e3`.
Simulasi HTML mencakup 44 porsi dan sepuluh kondisi kosong.

[Build Windows 52004487071](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/52004487071)
untuk `06b374c2` lulus uji solo dan LAN dua proses dengan paket ini.
Uji memeriksa potongan pisau, gigitan kreatif, hilangnya penyangga pie,
pesan saat mangkuk tidak tersedia, konsumsi mangkuk, porsi terakhir labu,
pembersihan nampan dan kelima tingkat cahaya salad. Dalam mode LAN, tamu
mengambil delapan porsi sushi sesuai urutan di atas. Sinyal turun dari 8
ke 0 dan inventaris host tidak menerima salinan hasil.

```powershell
python tools/farmersdelight/feast_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD
python tools/farmersdelight/feast_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --lan
```

### Talenan

Komparator membaca 0 saat talenan kosong. Setengah tumpukan seperti
32 daging sapi atau 8 telur menghasilkan sinyal 8. Setelah satu dari
32 daging dipotong, sinyal turun menjadi 7. Tumpukan penuh atau satu
kapak yang tidak bisa ditumpuk menghasilkan 15.

Arahkan dispenser ke talenan dan masukkan pisau ke dalam dispenser.
Satu pulsa memotong satu bahan dan mengurangi ketahanan alat satu poin.
Jika talenan kosong atau alat tidak cocok, item tetap di dispenser tanpa
keausan. Pemotongan otomatis tidak memberi statistik atau advancement
pemain. Ini mengikuti setelan bawaan `enableCuttingBoardDispenserBehavior`
pada JAR 1.3.4. Jika opsi ini dimatikan, dispenser kembali menjalankan
perilaku normal item. Pisau keluar tanpa memotong bahan di talenan.

`cuttingBoardFortuneBonus` menambah peluang setiap unit hasil per tingkat
Fortune. Nilai bawaan 0,1 berarti tambahan 10 poin persentase per tingkat.
Nilai 0 meniadakan bonus. Uji `--config` menyetel bonus 0,5 sehingga dua
pewarna kuning dengan peluang dasar 50% pasti keluar dari setiap kol liar
yang dipotong dengan Fortune I. Uji juga memeriksa pisau yang dikeluarkan
dispenser dan sinyal komparator dari 32 daging yang tetap utuh. Tambahkan
`--lan` untuk mengamati hasil dari klien kedua.

```powershell
python tools/farmersdelight/board_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --config
```

Hopper di atas talenan memasukkan satu bahan per transfer. Hopper di bawah
mengambil bahan dari slot talenan. Hasil potongan keluar ke samping sebagai
item di dunia. Dropper yang menghadap talenan memasukkan satu bahan per pulsa.

Letakkan talenan di atas permukaan yang menopang pinggiran atau bagian
tengahnya, misalnya batu atau pagar. Pelat bawah tidak cukup tinggi.
Jika penyangga hilang, talenan terlepas dan isinya keluar. Talenan yang
dipasang di sumber air menampung air itu. Aliran air tidak mengisinya
saat dipasang. Buat ulang paket dari JAR untuk mendapatkan properti
`waterlogged`. Paket lama hanya menyediakan arah hadap.

### Jaring pengaman dan bale padi

Jaring menempati lapisan tipis setebal dua piksel dan menerima sumber air
serta ember seperti di JAR. `SafetyNetBlock.bounceEntity` memantulkan
pemain dan mob dengan 60% kecepatan jatuhnya, serta benda dengan 80%.
Jongkok meniadakan pantulan dan membuat pemain menerima luka jatuh biasa.
Paket `FarmersDelight-1.3.4-20261227-net-v4.hmod` memiliki SHA-256
`3535132a80f2d87250d00bcd544a966693c3af776e2dbeaf8bd8eccdca22ec70`.

`RiceBaleBlock` mengikuti sisi yang diklik dan menghadap ke atas bila
`/setblock` tidak menyebut arah. JAR menyalin sifat jerami tetapi hanya
mendaftarkan `facing`. Uji impor menolak sumbu `axis` tambahan. Fuel balok
rumput laut kering yang terbawa template juga dihapus. Seperti jerami,
bale padi memakai pengali luka jatuh 0,2. Nilai penyebaran api adalah 60
dan nilai kemudahan terbakar 20 di semua sisi.

Paket `FarmersDelight-1.3.4-20261227-bale-v2.hmod` memiliki SHA-256
`c83ac0ede11dd36424e553b1d6b0479a88cdeed3c067b03e48c49f4ac4cf2b11`.
Uji impor mencakup enam arah bale padi, penghapusan komponen fuel, bentuk
jaring dan 8.174 bidang model.

[Build Windows 52024144841](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/52024144841)
untuk `7f4458e9` lulus uji jaring solo dan LAN dua proses dengan paket
`net-v4`. Tamu yang jatuh dari Y=115 memantul tanpa luka. Saat jongkok,
ia berhenti di Y=105,5625 dengan sisa 14 HP. Tamu melihat sapi memantul
dengan 10 HP dan pecahan ametis terpantul lebih tinggi.

Seperti `CampfireBaleMixin`, Tachyon membaca tag
`farmersdelight:campfire_signal_smoke` untuk api unggun biasa dan api unggun
jiwa. Kedua bale dalam tag mengaktifkan `signal_fire` saat pemasangan dan
saat blok di bawah api diganti. Balok jerami vanilla tetap berfungsi.
Paket `bale-v2` sudah memuat tag ini. Uji impor membandingkannya dengan JAR.

Pada EXE Windows build 52051143987 untuk commit `2858ac44`, uji bale lulus
solo dan LAN dua proses. Balok jerami vanilla, bale jerami Farmer’s Delight,
dan bale padi masing-masing memberi satu poin luka jatuh. Item bale padi tidak
membawa komponen fuel. Uji sinyal juga lulus solo dan LAN. Api unggun biasa
dan api unggun jiwa terpasang dengan `signal_fire=true`, lalu pergantian
dukungan dari batu ke bale dan kembali memperbarui statusnya.

Gunakan `--bales` untuk membandingkan luka jatuh kedua bale dengan balok
jerami vanilla. Opsi `--signal` memeriksa pemasangan dan pergantian blok
penyangga lewat status `signal_fire`.

```powershell
python tools/farmersdelight/net_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD
python tools/farmersdelight/net_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --lan
python tools/farmersdelight/net_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --bales
python tools/farmersdelight/net_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --lan --bales
python tools/farmersdelight/net_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --signal
python tools/farmersdelight/net_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --lan --signal
```

### Blok tatami

Letakkan `farmersdelight:tatami` pada sisi blok tatami tunggal. Keduanya
menghadap satu sama lain dan membentuk pasangan, termasuk bila ditumpuk
vertikal. Jongkok saat memasang untuk mempertahankan dua blok terpisah.
Blok ketiga tidak mengambil alih pasangan. Saat satu blok diganti dengan
batu atau udara, pasangannya tetap di tempat dan kembali menjadi tunggal.

`TatamiBlock.getStateForPlacement` membaca tetangga dari posisi akhir
pemasangan. `setPlacedBy` memutar tetangga di server dan `updateShape`
melepas sambungan hanya jika tetangga di arah hadap sudah bukan tatami.
`/setblock` tanpa properti memakai `facing=down,paired=false`. Sifat dasar
blok mengikuti wol putih. Kedua jenis tikar penuh dan setengah memakai
bentuk selebar blok dengan tebal dua piksel seperti Java, meskipun template
Minecraft berupa karpet. Paket `FarmersDelight-1.3.4-20261227-tatami.hmod`
memiliki SHA-256 `0d8327314ff1e33a3ca6ac1945bc8246e535ff9ceb1ad7ada39b39b60bdbdc82`.

Uji tatami pada EXE Windows build 52051143987 (`2858ac44`) dengan paket
`tatami` lulus solo dan LAN dua proses. Klien tamu melihat kedua arah
pasangan horizontal dan vertikal, blok ketiga tetap tunggal, dan pasangan
terlepas setelah satu blok diganti. Pemasangan saat jongkok membuat kedua
blok tetap tunggal. Uji vertikal membidik bagian atas blok dari lantai
sehingga pemain tidak menghalangi posisi blok baru.

Tikar penuh dapat mengganti satu lapis salju di kedua ujungnya. Dua lapis
salju di posisi kepala menghalangi pemasangan dan salju di kaki tetap utuh.
Uji `tatami_test.py` memeriksa penolakan ini, menipiskan salju di kepala
menjadi satu lapis, lalu memeriksa arah, posisi kedua bagian dan hilangnya
kaki saat kepala dibongkar.

Kedua ukuran tikar memerlukan blok penyangga dan memiliki kekerasan serta
ketahanan ledakan 0,3. Piston memecahkan tikar setengah. Tikar penuh
memeriksa bagian yang berlawanan di posisi pasangannya. Bagian kaki tetap
ada jika perintah memutar bagian kepala di tempat, lalu terlepas jika
bagian kepala diganti kaki kedua. Karpet kanvas memiliki kekerasan dan
ketahanan ledakan 0,2, memakai suara rumput dan tetap di tempat saat
penyangganya hilang, sesuai `CanvasRugBlock`.

Paket `FarmersDelight-1.3.4-20261227-rugs.hmod` memiliki SHA-256
`736da8ab4c59b5d43e01225fe6bef7bb9e2c63b8f0e5d52cee1240ed40b488fb`.
Sebanyak 49 uji logika dan uji impor lulus. Pemeriksaan mencakup 2.579
keadaan blok dan 8.174 bidang model tanpa selisih. Pratinjau HTML lulus
56 simulasi panci, 44 porsi hidangan dan sepuluh kondisi kosong. Paket yang
dibuat ulang pada commit `3176ae9a` dengan hash di atas lulus uji tatami solo
dan LAN dua proses pada EXE Windows build 52084060061 (`5a767cc0`). Klien
kedua memeriksa pasangan horizontal dan vertikal, blok ketiga, pelepasan
pasangan, pemasangan sambil jongkok, salju di kepala dan kaki, penyangga,
piston, serta arah kepala saat diputar.

Untuk memeriksa kedua sisi pasangan dari dunia solo dan dari klien tamu,
jalankan dua perintah ini secara bergantian.

```powershell
python tools/farmersdelight/tatami_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD
python tools/farmersdelight/tatami_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --lan
```

### Pick Block pada tanaman

Di mode kreatif, klik tengah pada batang atau malai padi untuk mengambil
satu beras. Sulur tomat biasa dan sulur di tali memberi benih tomat.
Koloni jamur merah atau cokelat memberi satu jamur Minecraft yang sesuai.
Tanaman tetap di tempat. Deklarasi `pick_item` mengikuti `getBaseSeedId`
dan `getCloneItemStack` pada JAR tanpa mengubah item untuk menanam.

Paket `FarmersDelight-1.3.4-20261228-crops.hmod` memiliki SHA-256
`316e2809681401e94b5ccf36773388bd70f9462dedefacdc6307e9116d4bff58`.
Dengan paket lama `4032789a`, klik tengah pada malai dan kedua sulur
menghasilkan tangan kosong. Pada EXE Windows `1fbba38f` dengan paket
`316e2809`, keenam kasus lulus solo dan LAN dua proses. Tamu melihat
blok matang tetap utuh dan tidak memperoleh salinan item. Uji konten
membandingkan impor Rust dengan paket baru dan 8.174 bidang model Java.
Sebanyak 52 uji logika juga lulus. Uji enam tanaman dengan paket yang sama
lulus lagi pada [build Windows 52223429566](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/52223429566)
untuk `f8a2ad0f`, dalam mode solo dan LAN dua proses dengan `--headless`.

```powershell
python tools/farmersdelight/crop_pick_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless
python tools/farmersdelight/crop_pick_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --lan
```

### Koloni jamur

Item koloni merah dan cokelat ditanam pada umur 3. Jamur kecil di atas
`rich_soil` berubah menjadi koloni umur 0 saat tanah menerima tick acak.
Pada tanah itu, setiap tick acak koloni yang belum matang memberi peluang
1/4 untuk bertambah satu tingkat. Miselium menopang koloni tetapi tidak
menumbuhkannya. Di atas batu, cahaya harus di bawah 13 saat pemasangan
dan saat tetangga berubah.

Gunting mengurangi umur satu tingkat dan menjatuhkan satu jamur. Pisau
menjatuhkan sejumlah jamur sesuai umur dan mengembalikan umur ke nol.
Setiap panen memakai satu poin ketahanan alat di mode bertahan hidup.
Tepung tulang dari tangan atau dispenser menaikkan umur satu atau dua
tingkat hingga umur 3. Koloni matang tidak menghabiskan tepung tulang.

Paket `FarmersDelight-1.3.4-20261228-colonies.hmod` memiliki SHA-256
`51f8b53ae88b30454e55533051c0ab3bf2d270f53e36ab2b2c49821994e30b9f`.
Uji impor mencocokkan 8.174 bidang model Java tanpa selisih. Pratinjau
HTML membaca delapan tekstur dari paket. Uji di Edge memeriksa 384
kombinasi warna, umur, landasan, dan cahaya pada masing-masing lebar
area tampilan 492 dan 1.150 piksel. Uji EXE di bawah memeriksa keadaan
blok, jumlah jatuhan, ketahanan alat, dan penggunaan tepung tulang.

```powershell
python tools/farmersdelight/colony_preview.py $env:FD_HMOD ../Pratinjau-Koloni-FarmersDelight.html
python tools/farmersdelight/colony_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless
python tools/farmersdelight/colony_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --lan
```

Pada [build Windows 52241379905](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/52241379905)
untuk `a100a416`, paket `soil` (`144e057a`) lulus enam pemeriksaan koloni
secara solo dan LAN dua proses dengan `--headless`. Kedua warna dapat
dipasang matang dan dipanen. Dispenser menyisakan tepung kedua, koloni
di atas batu lepas saat cahaya naik dari 12 ke 13, dan jamur berkembang
menjadi koloni di rich soil. Uji sebelumnya dengan EXE `c1dfcb84` dan
paket `colonies` gagal saat menanam koloni cokelat di miselium.

### Kompos organik

Komparator membaca sinyal 8 pada tahap 0 dan turun satu poin untuk setiap
kenaikan tahap. Pada tahap 7 sinyalnya 1. Setelah kompos berubah menjadi
`rich_soil`, sinyal padam. Pada EXE `f8a2ad0f`, pengukuran di tahap 0, 3,
dan 7 selalu menghasilkan nol. Komposter biasa pada tingkat 5 menghasilkan
sinyal 5 pada rangkaian yang sama.

Setiap tick acak, kompos menghitung blok dalam tag `compost_activators`
di ruang 3 × 3 × 3 yang berpusat pada dirinya sendiri. Setiap pengaktif
menambah dua poin persentase. Cahaya langit tertinggi di atas masing-masing
blok menyumbang sepuluh poin jika melebihi 12 atau lima poin jika lebih
rendah atau sama. Adanya air menambah sepuluh poin, termasuk air di dalam
tanaman terendam. Uji `soil_test.py` membaca sinyal semua tahap melalui
kawat redstone, menunggu perubahan menjadi rich soil, dan memeriksa apakah
lamun mengairi lahan di dekatnya.

Pratinjau memuat delapan tahap dan hasil akhir dari paket. Sebanyak 45
kombinasi tahap, pengaktif, cahaya, dan air lulus di Edge pada masing-masing
lebar tampilan 492 dan 1.150 piksel.

```powershell
python tools/farmersdelight/compost_preview.py $env:FD_HMOD ../Pratinjau-Kompos-FarmersDelight.html
```

### Rich soil dan tepung tulang

Gunakan cangkul pada `rich_soil` dengan ruang kosong di atasnya untuk
membuat `rich_soil_farmland`. Tanah yang sudah dicangkul mengering tanpa
kembali ke tanah biasa. Air dalam jarak empat blok mendatar pada ketinggian
yang sama atau satu blok lebih tinggi, atau hujan di atas lahan, menaikkan
kelembapan menjadi 7. Percepatan pertumbuhan baru bisa terjadi pada tick
acak berikutnya jika lahan masih basah.

Melon dan labu utuh di atas lahan mempertahankan bentuk serta kelembapan
lahan saat dipasang. Labu ukir dan batu mengembalikannya menjadi `rich_soil`
pada tick terjadwal berikutnya. Jatuh di atas lahan tetap melukai pemain
tanpa merusak lahan. Pada EXE `f8a2ad0f` dengan paket `144e057a`, pemasangan
melon atau labu utuh dan jatuh dari Y 112 masing-masing merusak lahan.
Uji `--farmland` membandingkan keempat penutup serta kerusakan jatuh
dengan lahan Minecraft biasa di dunia yang sama.

`rich_soil` yang belum dicangkul bisa mempercepat pertumbuhan tanpa air.
Sesudah memeriksa jamur kecil, tanah mengundi peluang bawaan 20% per tick
acak. Tanaman yang menerima tepung tulang di atas tanah mendapat prioritas.
Jika tidak ada yang memenuhi syarat, tanah memeriksa sulur gua di bawahnya.
Tag `unaffected_by_rich_soil` mengecualikan antara lain rumput pendek dan
koloni jamur. Koloni memiliki peluang tumbuh sendiri.

Paket `FarmersDelight-1.3.4-20261228-soil.hmod` memiliki SHA-256
`144e057a1faaa1e1000cd7133f9965f19e90c768dab24536bfccd0f599aae941`.
Paket menambahkan lahan ke `supports_crops` dan `grows_crops` serta
menghubungkan `mushroom_grow_block` dengan tag pengecualian cahaya 26.3.
Pada EXE `f8a2ad0f` dengan paket `51f8b53a`, gandum dan tomat lepas dari
lahan ini dan jamur merah di atas rich soil lepas saat tetangga berubah.
Dengan paket `144e057a`, keempat kasus penyangga pada EXE yang sama lulus,
termasuk jamur cokelat di atas kompos. Ketujuh sulur di bawah rich soil
pada EXE itu tetap tanpa buah setelah 240 tick dengan `random_tick_speed`
1024. Uji membandingkannya dengan sulur di bawah tanah biasa dan memeriksa
gandum pada cahaya 8 di dua baris lahan basah dan kering.

Pada [build Windows 52245727362](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/52245727362)
untuk `6478a4d7`, uji tanah biasa dan `--farmland` lulus di solo serta LAN
dua proses dengan paket `144e057a`. Kedua pendaratan mengurangi 3 HP.
Pada susunan awal, buah sulur gua menaikkan cahaya ketujuh petak kontrol
dari 8 menjadi 9 sehingga gandum tumbuh alami. Penghalang batu kini menjaga
kedua baris pada cahaya 8. Uji memeriksanya sebelum dan sesudah 240 tick.
Hanya gandum di lahan terhidrasi yang tumbuh. Uji ulang `soil_test.py`
tanpa `--farmland` pada EXE `7e0a8f42` dari build 52263538903 dengan paket
`144e057a` juga lulus kelima skenario di solo dan LAN dua pemain.

```powershell
python tools/farmersdelight/soil_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless
python tools/farmersdelight/soil_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --lan
python tools/farmersdelight/soil_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --farmland
python tools/farmersdelight/soil_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --farmland --lan
```

### Padi dan tomat

`RiceBlock.getStateForPlacement` memerlukan air dengan jumlah 8. Batang
menerima tanah pertanian biasa atau blok dalam tag `minecraft:dirt` versi
1.21.1, termasuk lumut, akar bakau berlumpur, dan `rich_soil` dari JAR.
Syarat tanah juga berlaku saat blok tetangga berubah. Pada EXE `1fbba38f`,
mengganti tanah dengan batu membiarkan batang dan malai tetap utuh. Uji
`check_soil` memeriksa penggantian tanah yang sesuai, pelepasan kedua
bagian saat tanah diganti batu, kembalinya sumber air, dan penanaman ulang
pada lumut.

Jika beras gagal ditanam, `RiceItem.useOn` meneruskan interaksi ke
penggunaan item. Klik pada sisi atas tanah yang sesuai atau lahan pertanian
menampilkan petunjuk tentang air dangkal hanya kepada pemain yang menanam.
Klik pada batu atau sisi samping tanah tidak menampilkan petunjuk. Uji
`check_dry_placement` juga memeriksa jumlah beras dan ruang di atas tanah.
Pada EXE `1fbba38f` petunjuk tidak muncul saat menekan sisi atas tanah kering.

`rice_test.py` memeriksa tepung tulang pada padi yang tertutup penghalang,
pembentukan malai, delegasi pertumbuhan dari dua bagian tanaman, dan
penolakan ketika malai matang. JAR menghabiskan tepung tulang pada batang
ketika pertumbuhan meluap tetapi ruang atas terhalang.
Batang mengundi kenaikan 1 sampai 4. Jika sudah ada malai yang belum
matang dan pertumbuhan melewati umur 3, malai mengundi lagi. Hasilnya
bisa nol dan tetap menghabiskan satu tepung tulang. Klik langsung pada
malai hanya menggunakan undian kedua. Pembentukan malai baru memerlukan
ruang kosong dan tingkat cahaya minimal 8 di atas batang.

Pertumbuhan acak malai mengikuti `CropBlock.getGrowthSpeed` 1.21.1.
Batang memeriksa cahaya di atasnya, sedangkan malai memerlukan cahaya
minimal 9 di posisinya sendiri. Peluang tumbuh dihitung dari lahan 3 × 3
di bawah malai dan susunan malai di sekelilingnya. Tanpa lahan pertanian,
malai tunggal tumbuh dengan peluang 1/26 per random tick. Malai matang
tidak lagi mengambil undian. Uji logika menghitung batas peluang untuk
lahan kering dan basah serta susunan tetangga. Pengukuran frekuensi alami
per bioma belum dilakukan.

Saat blok di sisi mana pun berubah, malai memerlukan batang di bawahnya
dan cahaya minimal 8 di posisi malai. Cahaya langit penuh memenuhi syarat
ini. Uji `--light` mengubah sumber cahaya dari jarak dua blok, lalu
mengubah tetangga samping. Pada cahaya 8 malai bertahan. Pada cahaya 7
malai harus lepas dan batang kembali ke `supporting=false`. Pada EXE
`1fbba38f` malai umur 2 masih menempel setelah pembaruan tersebut.

Uji berikutnya dalam `--light` membandingkan dua baris berisi 12 malai dengan cahaya
9 dan 8. Di ruang tepat di atas masing-masing baris, nilainya dibalik.
Uji memeriksa hasil setelah 200 tick dengan 512 pengambilan acak per bagian
chunk per tick. Pada EXE `1fbba38f` hanya baris bercahaya 8 yang tumbuh.

Pada EXE `1d5c200b`, uji batang terhalang gagal karena jumlah tepung
tulang tetap delapan. Pada [build Windows 52208332260](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/52208332260)
untuk `1fbba38f`, empat skenario tepung tulang dan empat skenario tomat
lulus solo dan LAN dua proses dengan `--headless` dan paket `4032789a`.
Build ini mendahului perubahan random tick malai dan pemeriksaan tanah.
Empat pratinjau HTML dari paket yang sama
lulus 56 simulasi panci, 44 pengambilan porsi, pengujian enam slot kompor
dan 24 kombinasi keranjang.

```powershell
python tools/farmersdelight/rice_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless
python tools/farmersdelight/rice_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --lan
python tools/farmersdelight/rice_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --light
python tools/farmersdelight/rice_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --light --lan
```

Pratinjau offline `../Pratinjau-Padi-FarmersDelight.html` membaca model dan
tekstur dari paket. Pilih satu dari empat umur batang atau empat umur malai,
lalu ubah cahaya, air, tanah, dan ruang di atas batang. Pratinjau menjelaskan
syarat pertumbuhan tanaman tunggal. Tanah digambar dengan CSS agar
contoh tidak menyiratkan bahwa padi hanya tumbuh di rich soil.
Uji lokal di Edge memeriksa 1.024
kombinasi pilihan pada dua lebar layar. Hasil ini terpisah dari uji EXE.

```powershell
python tools/farmersdelight/rice_preview.py $env:FD_HMOD ../Pratinjau-Padi-FarmersDelight.html
```

Uji tomat memakai dunia sementara. Uji ini memeriksa panen buah di tanah
maupun pada tali, termasuk panen matang dengan tepung tulang tanpa memakai
tepung tersebut. Aturan `block_drops` diperiksa saat pemain mematahkan sulur
gantung, termasuk pemulihan tali penyangga.
Uji logika memeriksa luapan pertumbuhan, target tepung tulang di atas sulur
matang, dan batas tiga ruas gantung sesuai metode JAR. Pengamat LAN membaca
perubahan tanaman dan item yang jatuh dari klien kedua.

```powershell
python tools/farmersdelight/tomato_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless
python tools/farmersdelight/tomato_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --lan
```

Pada EXE `a100a416` dari build Windows 52241379905 dengan paket `soil`
(`144e057a`), `rice_test.py`, `rice_test.py --light` dan `tomato_test.py`
lulus solo serta LAN dua proses dengan `--headless`. Padi lepas saat batu
mengganti tanah, petunjuk air dangkal hanya muncul untuk penanam, dan
malai bertahan pada cahaya 8 tetapi baru tumbuh pada cahaya 9. Panen tomat
matang menyisakan tepung tulang. Pengujian ini mendahului perubahan
sambungan tali pada `d2e4e624`.

### Keranjang kayu dan bambu

Paket `FarmersDelight-1.3.4-20261228-collector.hmod` memiliki SHA-256
`4032789aa51c7c6d0cd33c4de5a81e13d43c411950e1ca191bf7e25f8c8b2a1b`.
Setiap keranjang memiliki 24 keadaan dari enam arah bukaan, status aktif
dan air. Bukaan menghadap pemain, termasuk saat pemain melihat lurus ke atas
atau ke bawah. Tanpa arah eksplisit, `/setblock` memberi bukaan di atas.

Klik kanan membuka tiga baris penyimpanan. Keranjang mengambil item lepas di
selnya dan satu blok di depan bukaan. Setelah mengambil satu entitas item
secara penuh, keranjang menunggu delapan tick. Penyisipan pertama melalui
item capability ke keranjang kosong juga memulai jeda itu. Sinyal redstone
menghentikan pengumpulan hingga daya dilepas. Komparator membaca isi 27 slot, dari 0
saat kosong hingga 15 saat penuh. Untuk menguras atau mengisi air, gunakan
ember sambil berjongkok.

Importer Rust cocok dengan paket yang dibuat ulang dari JAR. Uji konten
membandingkan 473 transformasi model dan 8.174 bidang dengan Java tanpa
perbedaan. Pratinjau HTML memakai tekstur paket dan lulus simulasi 24
kombinasi arah, bahan dan daya.

Pada [build Windows 52163814159](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/52163814159)
untuk `f624bc66`, uji solo dengan renderer lulus untuk enam arah kayu,
pengumpulan bambu, menu tiga baris, Shift+klik, keranjang penuh, penghentian
oleh redstone dan sinyal komparator 0, 15, 14, lalu 15. Setiap `setblock`
mengganti isi keranjang. Skrip memeriksa slot pertama setelah tiap penggantian.
Pengurasan air gagal pada kedua bahan meski penempatan menghasilkan
`waterlogged=true`. Templat shulker hanya menyediakan inventaris dan arah.

Perbaikan menambahkan `SimpleWaterloggedBlock` dan data air sumber tenang
sesuai `BasketBlock.getFluidState` pada kedua keranjang. `basket_test.py`
memeriksa isi slot terakhir sesudah pengurasan dan pengisian ulang. Mode
`--headless` memeriksa menu tanpa Shift+klik karena `click-slot` memerlukan
renderer. Job `pot-menu` pada [build Windows 52178885166](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/52178885166)
lulus termasuk uji data air kedua keranjang. Pada EXE Windows `1fbba38f`
dari build 52208332260, uji `--headless` lulus solo dan LAN dua proses.
Pada kedua jenis keranjang, berlian di slot terakhir tetap ada setelah
pengurasan dan pengisian ulang.

### Penyimpanan dan bahan bakar tungku

Paket `FarmersDelight-1.3.4-20261227-storage.hmod` memiliki SHA-256
`736da8ab4c59b5d43e01225fe6bef7bb9e2c63b8f0e5d52cee1240ed40b488fb`. Data
bahan bakar paket cocok dengan seluruh data-map JAR pada 184 item. Dua puluh
empat item dapat dibakar. Seratus enam puluh item lainnya tidak dapat dipakai
sebagai bahan bakar.

Paket dari commit `3176ae9a` dengan hash yang sama lulus uji tungku headless
solo dan LAN dua proses pada EXE Windows build 52084060061 (`5a767cc0`).
Klien kedua melihat enam peti hasil bumi, tas padi, bale padi, serta lemari
crimson dan warped tetap berada di tungku padam. Sembilan lemari kayu lain
dan kedua keranjang masing-masing memasak satu bijih besi menjadi ingot.

```powershell
python tools/farmersdelight/storage_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --lan
```

### Air pada peralatan dan tali

Panci, wajan, talenan, tali, dan jaring menampung air saat dipasang di blok sumber.
Aliran air saja tidak cukup. Jongkok dan klik kanan dengan ember kosong
untuk menguras air atau ember air untuk mengisinya. Panci dan wajan
menyesuaikan dudukan saat api unggun di bawahnya diganti. Panci yang
digantung tetap memakai gagangnya. Buat ulang paket dari JAR agar ember
bisa digunakan pada panci, wajan, dan tali. Gunakan EXE yang sesuai agar
penempatan di aliran tidak menciptakan sumber air.

### Kompor

Kompor yang diletakkan pemain langsung menyala. Perintah `/setblock`
tanpa properti `lit` menghasilkan kompor padam. Dalam mode bertahan hidup,
pemantik dan sekop kehilangan satu poin ketahanan per pemakaian biasa.
Bola api habis satu dan ember air menjadi ember kosong.

Saat menyala, kompor mengeluarkan asap dan api dari sisi depan. Setiap kali
klien memilih blok ini untuk animasi, peluang bunyi kayu berderak adalah
1 dari 10. Tiap slot berisi bahan memiliki peluang 20% per tick untuk
mengeluarkan tiga partikel asap di atas kisi. Pengaturan partikel dan jarak
kamera memengaruhi jumlah yang terlihat.

Pemain atau mob yang menginjak kisi kompor menyala menerima satu poin
luka dasar dari `farmersdelight:stove_burn`. Kisi mencakup bagian tengah
10 × 10 piksel setinggi satu piksel di atas kompor. Jongkok, Frost Walker,
dan Fire Resistance melindungi pemain. Luka ini tidak menyulut api atau
mendorong korban. Mob mengenali kompor menyala sebagai bahaya api saat
mencari jalan. Paket lama tanpa definisi luka tetap bisa dimuat. Buat ulang
paket untuk mengaktifkan luka pada kisi.

Setiap klik memasukkan satu bahan ke slot kosong pertama dari enam slot.
Bahan bisa diletakkan saat api padam. Progres berkurang dua tick per tick
selama kompor padam, hingga nol. Resep 600 tick perlu 30 detik dengan
panas tetap pada 20 tick per detik. Hasil matang keluar dari tengah kisi
ke atas tanpa menggeser bahan lain. Tangan kosong tidak mengambil bahan.

Menutup bagian tengah kisi atau membongkar kompor menjatuhkan bahan yang
belum matang beserta nama dan komponennya. Pelat setengah blok di bagian
atas ruang di atas kompor tidak menyentuh kisi. Pelat di bagian bawah
menutupnya. Simulasi lokal `../Pratinjau-Kompor.html` memperagakan enam
resep dari paket dan efek pendinginan. Untuk membuat ulang simulasi secara
lokal, pasang Pillow lalu jalankan perintah berikut dari root repo setelah
menyiapkan `FD_HMOD`.

```powershell
python tools/farmersdelight/stove_preview.py $env:FD_HMOD ../Pratinjau-Kompor.html
```

### Wajan dan makanan

Wajan di tangan bisa digunakan saat pemain terbakar atau berada dalam jarak
satu blok di setiap sumbu dari blok bertag `farmersdelight:heat_sources`.
Kompor dan api unggun padam juga memenuhi syarat ini. Wajan terpasang dan
panci memerlukan sumber aktif tepat di bawahnya atau di bawah satu penghantar
panas seperti hopper. Bahan yang tidak sesuai atau kepala yang terendam air
memicu petunjuk di atas hotbar saat mencoba memasak dengan wajan di tangan.

Wajan terpasang menerima satu tumpukan dan memasak satu bahan per siklus.
Klik kanan dengan tangan kosong untuk mengeluarkan sisanya. Dalam mode
kreatif, memasukkan bahan mempertahankan tumpukan di tangan dan mengosongkan
wajan membuang sisanya. Air mengeluarkan bahan dari wajan dan mencegah
pengisian. Pick Block menyalin wajan beserta nama, kerusakan dan enchantment.
Saat ditambang, sisa bahan jatuh terpisah dari wajan.

Untuk resep api unggun berdurasi 600 tick, wajan di tangan memerlukan
120 tick (6 detik), 80 tick dengan Fire Aspect I, atau 60 tick dengan
Fire Aspect II. Server memindahkan satu bahan dari tangan lain ke wajan saat memasak
dimulai, termasuk dalam mode kreatif. Melepas tombol sebelum matang
mengembalikan bahan ke inventaris. Bila inventaris penuh, bahan jatuh di
dekat pemain. Jika wajan berpindah slot saat digunakan, bahan yang sudah
tersimpan dapat dimasak lagi tanpa mengambil bahan kedua.

Klik kiri saat memasak untuk membalik bahan selama 12 tick. Klien pemain
dan pengamat memakai waktu mulai dari server. Balikan tidak mempercepat
pemasakan. Bilah jingga menunjukkan progres memasak.

| Makanan atau efek | Perilaku |
| --- | --- |
| Jus melon | Memulihkan dua poin kesehatan, setara satu hati. |
| Cokelat panas | Menghapus satu efek buruk acak yang dapat disembuhkan dengan susu. |
| Susu botol | Menghapus satu efek aktif acak yang dapat disembuhkan dengan susu. |
| Sup jamur dan sup bit Minecraft | Memberi Nourishment selama 3 menit ketika efek mod terdaftar. |
| Semur kelinci Minecraft | Memberi Nourishment selama 5 menit, dengan nilai dasar 14 nutrisi dan 21 saturasi sebelum dibatasi tingkat makanan. |
| Nourishment | Mengizinkan makan saat kenyang dan menahan kelelahan saat saturasi tidak diperlukan untuk regenerasi alami. |
| Comfort | Memulihkan satu poin kesehatan setiap 80 tick saat saturasi habis dan Regeneration tidak aktif. |

### Tanaman liar dan integrasi

Paket mendaftarkan sembilan fitur untuk chunk baru. Kubis dan bit tumbuh
di pasir pantai, wortel dan bawang di wilayah beriklim sedang, kentang di
wilayah sejuk, serta tomat di wilayah panas. Padi memerlukan air dangkal,
ruang kosong di atasnya, dan tanah atau pasir di bawahnya. Kedua jenis
koloni jamur tumbuh di miselium. Daftar bioma berasal dari pemetaan filter
suhu ke bioma bawaan Tachyon saat konversi. Untuk memeriksa penempatan
di dunia uji, buat bidang tanah sesuai jenisnya dan jalankan misalnya
`/place feature farmersdelight:patch_wild_cabbages ~ ~ ~` di atas pasir.

Panci menyimpan isi dan progres di server. Klien membaca ringkasan bahan,
progres atau wadah lewat jalur sinkronisasi mesin Tachyon. Paket menyalin enam
tag integrasi Create dan Create Crafts & Additions dari JAR, mencakup kompor
sebagai sumber panas pasif, jaring pengaman yang transparan bagi kipas, benda
rapuh, penyajian tegak di belt, dan bahan tanaman. Uji impor memeriksa keenam
berkas terhadap JAR. Untuk menguji transfer dengan
`pot_test.py --create`, gunakan paket native Create hasil staging atau
deklarasi lokal dari `create_fixture.py`.
Pemrosesan Immersive Engineering masih membutuhkan mesin pendamping yang sesuai.

### Pengaturan tali, rich soil dan talenan

Tachyon membaca tujuh opsi dari `config/farmersdelight-common.toml` di
folder permainan ketika memuat data blok. Tutup dan buka kembali profil
setelah mengubah berkas. Dalam LAN, pengaturan pemilik dunia menentukan
hasil interaksi dan pertumbuhan. Berikut nilai bawaan JAR 1.3.4.

```toml
[settings]
enableRopeReeling = true

[farming]
enableTomatoVineClimbingTaggedRopes = true
defaultTomatoVineRope = "farmersdelight:rope"
richSoilBoostChance = 0.2

[crafting]
cuttingBoardFortuneBonus = 0.1

[overrides]
enableCuttingBoardDispenserBehavior = true

[debug]
enableTomatoRopePermanence = true
```

Jika penggulungan dimatikan, pemain yang jongkok dengan kedua tangan kosong
masih bisa membunyikan lonceng. Jika pemanjatan tali bertag dimatikan, tomat
hanya memanjat tali Farmer’s Delight. `defaultTomatoVineRope` memilih blok
yang ditinggalkan sulur. Menonaktifkan `enableTomatoRopePermanence` membuat
perintah penggantian blok berlaku sekali jalan. Pemain yang mematahkan sulur
secara langsung tetap meninggalkan blok yang dipilih. Peluang percepatan
pertumbuhan menerima nilai 0 sampai 1. Nilai 0 menonaktifkan percepatan.

Jika berkas tidak ada atau TOML gagal dibaca, permainan memakai nilai bawaan.
ID pengganti yang tidak ditemukan memakai tali Farmer’s Delight. Opsi di luar
tujuh pengaturan ini belum dibaca. Uji tali berikut memakai profil sementara dengan
pengaturan berbeda dari bawaan. Tambahkan `--lan` untuk mengamati dari tamu
yang masih memakai pengaturan bawaan.

```powershell
python tools/farmersdelight/rope_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --config
```

### Tali penyangga tomat

Sulur memeriksa tag `farmersdelight:ropes` untuk pertumbuhan acak dan
tepung tulang. JAR mencantumkan tali Farmer’s Delight serta dua ID opsional,
`quark:rope` dan `supplementaries:rope`. Saat memanjat, tanaman menghitung
blok sejenis yang berturut-turut di bawahnya. Tanaman di tanah dan sulur
gantung berbeda jenis. Karena itu, sulur gantung dapat mencapai tiga blok
di atas tanaman dasar. Pencarian sasaran tepung tulang hanya melihat dua
blok di atas bagian yang diberi tepung tulang.

Dengan pengaturan bawaan JAR, ketika pemain mematahkan sulur gantung,
tali yang muncul selalu `farmersdelight:rope`. Properti `rope_source`
tetap terbaca dari simpanan lama. Tali tersambung lagi ke dinding, jeruji,
panel kaca dan tali di sampingnya. Pemasangan horizontal dengan tangan
juga bisa mengikat tali ke sisi kokoh. Sulur memerlukan tingkat cahaya
minimal 8 dan penyangga yang sesuai. Saat tetangga berubah, sulur yang
tidak memenuhi syarat memeriksa ulang kondisi pada tick berikutnya.

Penggantian sulur dengan perintah juga meninggalkan tali. Ulangi perintah
untuk mengganti talinya. Pemindahan oleh piston dikecualikan. Pada EXE
`c1dfcb84`, perintah pertama langsung menempatkan batu dan pembaruan
samping pada cahaya 2 tidak melepaskan sulur. Uji di bawah memakai tiga
deklarasi blok sementara untuk memeriksa kedua ID opsional serta satu tali
di luar tag. Uji ini tidak memuat kode atau aset Quark dan Supplementaries.

Pada EXE `d2e4e624` dari build Windows 52248439271 dengan paket `144e057a`,
lima pemeriksaan lulus di solo dan LAN dua proses. Tali di luar tag tetap
utuh, tiga cara melepas sulur memulihkan sambungan yang sesuai, dan
pembaruan samping mempertahankan sulur pada cahaya 8 tetapi melepasnya
pada cahaya 7.

Pratinjau HTML membaca empat tahap umur dari paket `144e057a`. Di Edge,
128 kombinasi umur, cahaya, dan penyangga lulus pada masing-masing lebar
492 dan 1.150 piksel. Simulasi juga memeriksa pematahan dan pemulihan sulur.

```powershell
python tools/farmersdelight/tomato_preview.py $env:FD_HMOD ../Pratinjau-Tomat-FarmersDelight.html
python tools/farmersdelight/rope_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless
python tools/farmersdelight/rope_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --lan
```

### Memperpanjang tali

Saat memegang `farmersdelight:rope`, klik kanan pada tali untuk memasang satu
ruas di bawah deretan yang tersambung. Jarak 24 blok hanya berlaku untuk
lonceng. Saat jongkok, arah pemasangan mengikuti sisi yang diklik. Hanya arah
bawah yang bisa melewati ruas lain. Tali baru bisa menggantikan selapis salju
dan menampung sumber air. Lava, dua lapis salju, blok padat atau batas dunia
menggagalkan perpanjangan tanpa memakai item.

Uji Rust memeriksa bahwa pratinjau dan penempatan memeriksa blok tujuan yang
sama. Untuk memeriksa klik dan pemakaian item pada EXE, jalankan perintah
berikut. Tambahkan `--lan` untuk memeriksa sambungan dari klien kedua.

```powershell
python tools/farmersdelight/rope_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --extend
```

### Menggulung tali dan membunyikan lonceng

Tali memeriksa hingga 24 posisi tepat di atas ruas yang diklik. Pencarian
berhenti pada celah, sulur tomat, atau tali dari mod lain. Lonceng dipukul
90 derajat searah jarum jam dari arah hadapnya. Memegang tali melewati
interaksi lonceng. Saat jongkok dengan kedua tangan kosong, pemain mengambil
ruas terbawah yang tersambung. Sumber air di dalamnya tetap ada. Dalam mode
bertahan hidup, satu tali masuk inventaris. Mode kreatif tidak memberikan
item dan mode petualangan tidak bisa menggulung tali.

Uji Rust memeriksa jarak, celah, batas bawah dunia, arah pukulan, dan
kejadian suara. Uji EXE berikut memakai sensor sculk dekat lonceng untuk
mengamati getaran. Tambahkan `--lan` agar tamu memeriksa blok dan sensor.

```powershell
python tools/farmersdelight/rope_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --pull
```

Pada EXE `34c15e14` dari build Windows 52260987113 dengan paket `144e057a`,
lima skenario `--pull` lulus di solo dan LAN dua proses. Mode kreatif tidak
memberi item, mode petualangan dan tangan kedua yang terisi mencegah
penggulungan, dan mode bertahan hidup mengembalikan satu tali tanpa item
jatuh. Air sumber tertinggal. Sensor sculk mendeteksi lonceng pada jarak 24
blok dengan tangan kosong atau tongkat, dan tetap diam pada 25 blok atau jika
jalurnya terputus oleh udara atau blok uji `quark:rope`. Uji menempatkan
lonceng sesudah `/fill` agar ruas teratas menerima pembaruan tetangga.

### Sambungan tali dan jeruji

Paket `FarmersDelight-1.3.4-20261228-bars.hmod` memiliki SHA-256
`1585ade382ad7ab21e56d8c32cccda843325bdef9d6bff224755affc6aa69ed4`.
Tali memakai kelas jeruji besi seperti di JAR. Saat tali dipasang terakhir,
pagar kayu di sebelah timur kini tetap `west=false`. Paket `7d64a089`
sebelumnya membuat lengan pagar di sisi itu. Bentuk bidik khusus tali dan
kemampuan menampung air tetap dipertahankan. Seluruh 54 uji logika dan uji
konten lulus, mencakup 2.603 keadaan blok dan 8.174 bidang Java tanpa selisih.

Pada EXE `819f4dfa` dari build Windows 52267239812, empat skenario
`--extend` lulus di solo dan LAN dengan paket `144e057a` dan `1585ade3`.
Dengan `1585ade3`, lima skenario `--pull` dan lima skenario sulur tomat
juga lulus di kedua mode. Pada EXE ini, `--joins` di solo lulus untuk
pagar kayu, jeruji besi, panel kaca biasa dan merah, serta dinding batu bulat.
Uji berhenti pada jeruji tembaga karena tali tetap `east=false`. Perbaikan
pada klien memeriksa kelas blok tetangga agar mencakup jeruji tembaga.

Gunakan perintah berikut untuk memeriksa kedua urutan pemasangan dan
pelepasan tali. Tambahkan `--lan` untuk membaca kedua sisi dari klien tamu.

```powershell
python tools/farmersdelight/rope_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --joins
```

### Pagar dan gerbang tali

Pagar tali menyambung ke pagar tali lain, ke sisi kokoh yang memenuhi syarat,
dan ke sisi kiri atau kanan gerbang tali. Pagar biasa tidak menyambung ke
pagar atau gerbang tali. Pagar tali juga tidak menyambung ke gerbang kayu.

Saat pemain memasang gerbang tali, satu dinding di samping cukup untuk
mengaktifkan `in_wall`. Setelah perubahan blok di kiri atau kanan, JAR
memeriksa kedua sisi. Dinding yang baru menyambung bisa langsung memicu
pemeriksaan kedua ini. Melepas satu dinding saat gerbang terbuka menghapus
`in_wall` tanpa menutup gerbang.

EXE `5994fb32` dari build Windows `52272826986` dengan paket `1585ade3`
lulus uji pagar solo dan LAN dua pemain. Uji memakai dinding yang lengannya
sudah mengarah ke gerbang agar pemasangan bisa diamati terpisah. Setelah itu,
uji mengubah sisi seberang, memberi daya redstone, melepas satu dinding dan
mematikan daya. Job `kitchen` dan `pot-menu` lulus. GitHub menolak pembuatan
draf rilis (HTTP 403) setelah ZIP pengujian diunggah sebagai artefak.

Pada EXE `34c15e14`, uji pembanding mereproduksi sambungan ke gerbang kayu
di sisi timur. Gunakan perintah berikut untuk memeriksa perbaikan pada EXE
baru, dan tambahkan `--lan` untuk mengamati hasil dari klien kedua.

```powershell
python tools/farmersdelight/rope_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --fences
```

### Penopang tali dan cahaya pada pagar

Tali biasa menopang lentera gantung di bawahnya melalui bidang tengah
berukuran 2 × 2 piksel dengan tinggi 1/16 blok. Obor di atas tali harus
jatuh. Jeruji besi dan pagar tali bisa menopang keduanya. Setelah penopang
dilepas, lentera dan obor juga terlepas. Pada EXE `819f4dfa` dengan paket
`1585ade3`, mengganti batu dengan tali masih menyisakan obor di atasnya.
Perbaikan sisi klien mengubah data penopang di permainan dan di tabel
pembuatan dunia. Gunakan perintah berikut untuk memeriksanya di solo,
lalu tambahkan `--lan` agar tamu mengamati perubahan.

```powershell
python tools/farmersdelight/rope_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --support
```

Cabang pagar tali bisa dibidik dan menahan pemain. Hanya tiang tengah
yang masuk ke bentuk penghalang cahaya. Gerbang memakai bentuk penghalang
dari gerbang kayu sesuai arah dan `in_wall`. Bentuk ini terpisah dari
bentuk bidikan dan tabrakan.

### Bidikan dan tabrakan tali

Tiang tali dan pagar tali lebarnya 2/16 blok. Bidikan mengikuti sambungan
ke utara, timur, selatan, dan barat. Tali biasa dapat dilewati. Pagar tali
menahan pemain sampai ketinggian 24/16 blok meskipun batas bidikannya hanya
16/16 blok. Gerbang selebar satu blok dan setebal 2/16 blok dapat dibidik
sampai 14/16 blok, termasuk ketika terbuka atau diapit dinding. Gerbang
tertutup menahan pemain sampai 24/16 blok. Saat terbuka, pemain bisa lewat.

Kekuatan tali biasa 0,2 dengan suara wol, sedangkan pagar dan gerbang 1,0.
Gerbang memakai `farmersdelight:block.rope_fence_gate.open` saat dibuka dan
`farmersdelight:block.rope_fence_gate.close` saat ditutup. `sounds.json`
dari JAR mengarahkannya ke suara simpul dilepas dan dipasang. Pengujian
berjalan dengan audio dimatikan sehingga pemutaran belum didengar.

Paket `FarmersDelight-1.3.4-20261228-fence.hmod` berisi 2.447 berkas dengan
SHA-256 `7d64a0897fc680fae187093d5470e3778cca2670b1853cd5bfafbb4c02b6792d`.
Dibandingkan paket `144e057a`, hanya deklarasi ketiga blok di atas yang berubah.
Uji berikut memeriksa bidikan dan posisi kaki pemain setelah jatuh. Tambahkan
`--lan` agar pemain yang diuji adalah tamu.

```powershell
python tools/farmersdelight/rope_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --shapes
```

Pada EXE `34c15e14` dari build 52260987113, paket `144e057a` masih
menangkap bidikan pada X 0,42 di luar tiang. Dengan `7d64a089`, uji
`--shapes` lulus di solo dan LAN. Pemain bisa membidik bagian tengah dan
cabang timur sampai cabangnya dilepas. Di atas lantai Y 105, pemain mendarat
di Y 106,5 pada pagar dan gerbang tertutup, serta di Y 105 ketika gerbang
terbuka atau hanya ada tali. Gerbang tetap bisa dibidik saat terbuka.
Uji impor mencakup 16 kombinasi sambungan dan empat arah gerbang. Seluruh
54 uji logika dan uji konten lulus, termasuk perbandingan 8.174 bidang Java.

Uji `--lead` pada pasangan EXE dan paket yang sama lulus di solo dan LAN.
Pemain mengikat sapi ke pagar tali dengan tangan kosong. Pelepasan pagar
menghilangkan simpul dan menjatuhkan tepat satu tali penuntun. Dalam mode
LAN, tamu mengamati hasil pemeriksaan simpul di server dan item jatuh.

```powershell
python tools/farmersdelight/rope_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --lead
```

Pada paket `1585ade3`, uji `--lead` lulus di solo dan LAN pada EXE
`5994fb32`. Uji `--shapes` diulang dengan hasil yang sama di solo dan LAN
pada EXE `dfdc4270` dari build Windows `52277720799`.

### Jalur mob melalui tali

`RopeBlock.isPathfindable` menerima gerak darat, air dan udara. Jalur di
tali kering bertipe `Open` dan di tali berair bertipe `Water`. Tali tidak
menambah tinggi pijakan. Jeruji besi tetap menghalangi jalan. Uji `--paths`
memancing sapi dengan gandum di lorong selebar satu blok. Jeruji diganti dua
ruas tali tanpa memindahkan pemain atau sapi. Pada EXE `dfdc4270` dan paket
`1585ade3`, sapi tertahan di Z 1,72 meskipun jeruji sudah diganti. Tambahkan
`--lan` agar tamu mengamati gerakan sapi.

```powershell
python tools/farmersdelight/rope_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --headless --paths
```

Pratinjau pagar membaca bentuk bidikan dan tabrakan dari `.hmod`. Pilih
sambungan atau arah gerbang untuk membandingkan tampak atas dan samping.
Centang penanda biru untuk melihat penopang lentera pada tali atau tiang
penghalang cahaya pada pagar. Penanda mengikuti aturan kelas dalam JAR.
Di Edge, 40 kombinasi dari paket `1585ade3` lulus pada masing-masing lebar
320, 390, 492 dan 1.150 piksel, termasuk letak penanda untuk seluruh
kombinasi tali dan pagar. Pemeriksaan ini terpisah dari pengujian game.

```powershell
python tools/farmersdelight/fence_preview.py $env:FD_HMOD ../Pratinjau-Pagar-FarmersDelight.html
```

### Pratinjau tali

Pratinjau HTML memakai tekstur blok dan item dari paket `144e057a` serta
ilustrasi lonceng. Pilih jarak 1 sampai 32 blok, buat celah, lalu coba
membunyikan lonceng, menggulung, atau menyambung tali. Hasil menunjukkan
perubahan jumlah tali untuk satu klik. Simulasi penyambungan memakai mode
bertahan hidup. Di Edge, 206 skenario lulus pada setiap lebar 320, 390, 492,
dan 1.150 piksel. Pengujian ini memeriksa simulasi terpisah dari EXE.

```powershell
python tools/farmersdelight/rope_preview.py $env:FD_HMOD ../Pratinjau-Tali-FarmersDelight.html
```

### Cakupan dan batas pengujian

Dengan paket `1585ade3`, 55 uji logika dan satu uji konten lulus setelah
penambahan opsi talenan. Pengujian mencakup batas peluang inklusif, pengali
Fortune per tingkat, bonus nol, 2.603 keadaan blok dan 8.174 bidang Java
tanpa selisih. Uji ini tidak menjalankan EXE Windows.

Uji Rust untuk panci mencakup dua kali memasak nasi dan sekali membuat saus
tomat, pengambilan melalui hopper dan wadah di tangan, muat ulang, dua
pengundian pecahan XP, serta pencegahan klaim ganda. Uji terpisah memeriksa
saldo XP dunia lama. Pratinjau HTML lulus 56 simulasi pada 28 resep. Paket
`FarmersDelight-1.3.4-20261226-pot.hmod` memiliki SHA-256
`8d91f8cc7b3746d6b038ba3e67ab5a34288151c422ad99ca3713fecfec69a944`.
Pemeriksaan geometri membandingkan 8.174 bidang Java tanpa selisih.

Uji logika mencakup semua 28 resep panci, buku resep, pengembalian wadah,
penyimpanan, tanaman, waktu dan balikan wajan, serta validasi data jarak
jauh. Uji menu klien memeriksa Shift+klik dan perlindungan slot hasil.
Uji dalam game menggunakan profil sementara dan salinan Pantry. Uji dua
pemain memakai `HORIZON_TEST_LOOPBACK=1` pada kedua proses untuk membatasi
koneksi ke komputer yang sama. Tamu membuka panci, memindahkan tiga beras
dan tiga mangkuk dengan Shift+klik, lalu keluar. Server melanjutkan pemasakan.
Setelah memuat ulang dunia, periksa jumlah beras dan mangkuk termasuk porsi
di keluaran. Uji `/place feature` memeriksa penempatan beserta syarat tanah
dan air. Frekuensi alami tiap bioma belum diukur.

EXE Windows dari [build 51555236385](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51555236385)
lulus uji menu, wajan di tangan, efek makanan, penempatan sembilan fitur,
dan perolehan advancement. Dalam uji LAN pada build yang sama, tamu
menerima panci berisi dua porsi sari apel dan komponen botol kaca. Tamu
menempatkan panci dalam mode bertahan hidup, menambangnya, dan memungutnya
kembali dengan jumlah porsi dan komponen wadah yang sama.

EXE Windows dari [build 51695287955](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51695287955)
pada commit `307d43db` lulus empat skenario panas dengan paket 25 Desember.
Di dekat batu, klik dapat diteruskan ke tangan yang memegang daging tanpa
memulai memasak. Wajan di tangan bisa memasak di dekat api unggun atau
kompor padam. Panci di atas kompor menunggu sampai api menyala.

Pada build itu, dua klien Windows di dunia uji baru lulus 15 pemeriksaan
LAN. Tamu melihat bahan, waktu balikan, dan sisi yang sudah dibalik pada
kedua tangan. Wajan di tangan utama menghasilkan satu steak. Untuk menguji
wajan di tangan kedua, pemain beralih ke mode bertahan hidup saat kenyang
agar daging di tangan utama tidak dimakan. Pembatalan mengembalikan satu
daging mentah. Kedua klien keluar normal. Pengujian ini mendahului perubahan
kompor enam slot.

Uji logika kompor mencakup pemilihan alat, irisan bentuk blok dengan kisi,
urutan slot setelah bahan matang, pendinginan setelah muat ulang, pembacaan
simpanan lama dan pengembalian bahan saat tertutup. Uji partikel klien
memeriksa urutan pengacakan bunyi dan posisi partikel, empat arah kompor,
slot kosong dan kondisi padam. Tampilan efek dan pemutaran suara pada EXE
masih perlu diverifikasi. Uji impor membandingkan definisi luka dan empat
berkas tag dengan JAR. Uji klien mencakup batas kisi, jenis jalur pada kompor
menyala dan padam, serta efek luka pada mob dengan dan tanpa perlindungan.

Pada EXE Windows [build 51854990641](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51854990641)
untuk `ccea9248`, sapi yang mendarat di atas kompor padam tetap memiliki
10 HP. Setelah kompor menyala, HP sapi berkurang. Pemain bertahan hidup
aman ketika jongkok, terluka saat berdiri, terlindungi saat memakai
Frost Walker dan kembali terluka setelah melepas sepatu. Fire Resistance
juga menghentikan luka. Uji ini mematikan regenerasi alami dan memakai sapi
yang bergerak di ruang selebar satu blok. Sapi yang dipanggil dengan
`NoAI` bisa tetap berstatus `OnGround=0` meski berada tepat di atas kisi.

Build ini juga lulus impor JAR, pemuatan dunia (116 frame), empat skenario
panas dan uji balikan wajan di kedua tangan lewat LAN dua proses. Hasil
tersebut mendahului perubahan talenan.

Uji logika juga mencakup `EffectCures.MILK`, penyimpanan bahan bernama
dalam wajan dan pengembalian satu bahan setelah muat ulang. Talenan mencakup
tumpukan tersisa, peluang hasil per unit dengan Fortune, kompatibilitas simpanan
lama, alat ukir setelah muat ulang, sinyal komparator dan batas tumpukan.
Uji impor memeriksa 2.546 keadaan blok, termasuk empat arah talenan basah
dan kering. Pengujian mesin dan tali mod pendamping masih terbuka.
Uji lokal dua proses belum mencakup latensi
jaringan nyata atau semua kondisi putus sambungan. Pratinjau HTML di folder
uji membedakan simulasi dari tangkapan layar game.

Pada [build Windows 51871119867](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51871119867)
untuk `70eb0f8b`, impor JAR dan pemuatan dunia lulus (183 frame). Tiga
skenario talenan lulus masing-masing pada satu pemain dan LAN dua proses.
Delapan pulsa dropper memasukkan delapan daging (sinyal 2). Hopper bawah
mengosongkan talenan (sinyal 0), lalu hopper atas memasukkan delapan telur
(sinyal 8). Pisau dengan kerusakan 3 tetap pada nilai 3 saat talenan kosong.
Pada talenan berisi 32 daging, satu pulsa dengan pisau baru menghasilkan dua
daging cincang, menurunkan sinyal dari 8 ke 7 dan membuat kerusakan pisau 1.

[Build Windows 51893431382](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51893431382)
untuk `881976cc` lulus impor JAR dan pemuatan dunia Kitchen (162 frame).
Uji panci solo dan LAN dua proses memeriksa arah hopper, satu pulsa dropper,
serta hasil yang tertahan saat hopper penuh. Tamu melihat sinyal komparator
turun dari 1 ke 0 setelah satu slot hopper dikosongkan. Uji LAN diulang
setelah skrip diperbaiki agar menunggu berkas kontrol selesai ditulis di
Windows. Build ini mendahului perubahan XP per resep.

[Build Windows 51904074991](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51904074991)
untuk `943f72b9` lulus uji otomatisasi dan XP panci pada solo dan LAN dua
proses. Hopper mengambil sajian pertama tanpa memberi XP. Pemain yang
mengambil sajian kedua menerima dua poin. Dalam LAN, tamu menerima XP dan
host tetap nol. Membongkar panci setelah pengambilan tidak memberi XP lagi.
Uji otomatisasi juga memeriksa hopper penuh dan penurunan sinyal dari 1 ke 0.

```powershell
python tools/farmersdelight/pot_rewards_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD
python tools/farmersdelight/pot_rewards_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --lan
```

Paket `FarmersDelight-1.3.4-20261226-water-kitchen.hmod` memiliki SHA-256
`3a6366628f05dc38ed9b96fbaf5511ab286aabb161d68534be1019d046ab882e`.
Importer Rust dan generator Python menghasilkan isi yang sama. Uji model
mencakup 2.578 keadaan blok termasuk 32 kombinasi tambahan tali berair.
Semua 8.174 bidang cocok dengan referensi Java. Pratinjau HTML dari paket
ini lulus 56 simulasi untuk 28 resep.

Paket `FarmersDelight-1.3.4-20261227-create.hmod` memiliki SHA-256
`d9081c426820ec6c2b0e2db1802ad761a7763ca5a8ea1fe149654aa4eadab1f4`.
Enam berkas tag dari JAR disimpan di `data/farmersdelight/tags/` agar
Create dan Create Crafts & Additions tetap bisa memakai namespace sendiri.
Saat pemuatan, klien yang mendukung paket ini menambahkan nilai dari keenam
berkas ke tag tujuan. Uji impor membandingkan isi dengan JAR dan memeriksa
konflik namespace dengan kedua mod. Sebanyak 46 uji logika, uji konten
termasuk 8.174 bidang model, dan 56 simulasi HTML lulus. Pengujian mesin
pendamping di dalam game masih terbuka.

[Build Windows 51922514650](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/51922514650)
untuk `b6db8fb1` lulus uji air solo dan LAN dua proses dengan paket uji
sebelum perbaikan namespace. Panci, wajan, dan tali dapat dikuras serta
diisi ulang. Pemasangan di aliran tidak membuat sumber. Panci gantung
mempertahankan gagang. Wajan terendam mengeluarkan tiga daging dan
menolak dua daging berikutnya. Build ini mendahului penggabungan tag Create.

```powershell
python tools/farmersdelight/water_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD
python tools/farmersdelight/water_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --lan
```

Untuk menguji talenan pada EXE Windows, gunakan perintah berikut dengan
paket baru. Jalankan satu per satu. Mode LAN membaca kabel redstone dan
keadaan talenan dari klien tamu. Skrip juga memeriksa pagar, pelat bawah,
penempatan di sumber air dan hilangnya penyangga. Dengan `--dispenser`,
skrip memeriksa pisau saat talenan kosong, telur yang seharusnya tetap di
slot, lalu satu potongan daging dan keausan pisau. Opsi `--automation`
menguji dropper serta hopper bawah dan atas. Tambahkan `--lan` untuk
mengamati hasil dan kabel dari klien kedua.

```powershell
python tools/farmersdelight/board_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD
python tools/farmersdelight/board_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --lan
python tools/farmersdelight/board_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --dispenser
python tools/farmersdelight/board_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --automation
```

Uji panci secara bergantian dengan satu pemain dan dua proses lokal.

```powershell
python tools/farmersdelight/pot_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD
python tools/farmersdelight/pot_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --lan
python tools/farmersdelight/pot_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --create --create-package C:\Tachyon\horizon-mods\create
python tools/farmersdelight/pot_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --create --lan --create-package C:\Tachyon\horizon-mods\create
```

Untuk menguji perbedaan sumber panas pada EXE Windows, jalankan dari root
repo setelah menyiapkan `FD_HMOD` dan `FD_RESOURCES` seperti di bawah.

```powershell
python tools/farmersdelight/stove_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD
python tools/farmersdelight/heat_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD
python tools/farmersdelight/heat_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --lan
```

Dengan `--lan`, skrip membuat dua profil sementara dan menyimpan tangkapan
dari sisi tamu di folder profil pertama. Jalankan kedua perintah bergantian.

## Menghasilkan paket dan menguji

Skrip berikut memakai Python untuk pengembangan. Importer launcher Rust
menghasilkan isi paket yang sama dengan skrip ini. Kedua jalur menyertakan
lisensi MIT dari vectorwing. Jangan memasukkan JAR, berkas game, atau
hasil konversi ke repo.

```powershell
$env:FD_JAR = (Resolve-Path ../fd.jar).Path
$env:FD_HMOD = Join-Path (Resolve-Path ..).Path 'FarmersDelight-1.3.4-20261228-bars.hmod'
$env:FD_RESOURCES = (Resolve-Path ../runtime/Tachyon/resources).Path
python tools/farmersdelight/build.py $env:FD_JAR $env:FD_HMOD
python tools/farmersdelight/basket_preview.py $env:FD_HMOD ../Pratinjau-Keranjang-FarmersDelight.html
python tools/farmersdelight/basket_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD
python tools/farmersdelight/basket_test.py .\Tachyon.exe $env:FD_RESOURCES $env:FD_HMOD --lan
cargo test -j 1 --locked -p mod-farmers-delight -- --include-ignored --test-threads=1 --nocapture
cargo test -j 1 --locked -p horizon-client-lib --lib -- cooking_pot_ skillet_ stove_ milk_cures_survive --test-threads=1
cargo check -j 1 --locked -p horizon-client --no-default-features --bin tachyon-desktop
```

Gunakan `--update-recipes` saat mengubah generator untuk memperbarui
`src/recipes.json` serta `src/overlay.json` dalam crate. Indeks menyimpan
106 resep talenan, 28 panci, dan 12 resep integrasi Create. Sebanyak 16
resep Immersive Engineering disertakan bersama kondisi pemuatan dari JAR. Paket juga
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
cargo test -j 1 --manifest-path ../game/Cargo.toml --locked -p mod-farmers-delight --test content -- --ignored --nocapture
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
