<p align="center">
  <img src="android/app/src/main/res/mipmap-xxxhdpi/ic_launcher.png" width="96" height="96" alt="Logo Tachyon">
</p>

<h1 align="center">Tachyon</h1>

<p align="center">
  <strong>Minecraft Java Edition 26.3 di Windows dan Android</strong><br>
  <a href="#mulai-bermain">Mulai bermain</a> ·
  <a href="#progres-port">Progres port</a> ·
  <a href="#roadmap-modpack">Roadmap modpack</a> ·
  <a href="https://github.com/barkfart34-netizen/Tachyon/releases">Semua rilis</a>
</p>

Tachyon adalah fork [Horizon](https://github.com/horizon-rust/horizon) berbasis Rust dan wgpu. Di modpack [Aether & Gears](docs/tachyon/rencana-modpack.md), kamu bisa menggerakkan mesin dengan kincir air, merakit kapal udara dengan Honey Glue, lalu mengatur baling-balingnya lewat jaringan kinetik Create.

> **1 Januari 2027 · Milestone 95** di branch `tachyon-aeronautics-kinetics`. Mesin piston Aviate kini bisa memakai radiator jarak jauh melalui selang dan pengait. Suhu, tekanan oli, dan isi tangki ikut berpindah saat kapal dirakit atau didaratkan. Fitur di branch ini masih dalam pengujian.

Gunakan [Horizon Quests](crates/horizon-quests) untuk melihat tugas dan mengambil hadiah. Tandai lokasi pabrik atau tempat pendaratan di [Megamap](tachyon/content/megamap) agar mudah ditemukan lagi.

## Progres port

**13 Desember 2026** · Rilis Windows #21 dan Android #26 memakai [versi kode yang sama](https://github.com/barkfart34-netizen/Tachyon/commit/eca3786654bc131be91ada469ecc8b46bf64b014).

| Komponen | Capaian | Apa yang dihitung |
| --- | ---: | --- |
| [Create 6.0.10](docs/tachyon/create-port.md) | **100%** | 243 dari 243 kelompok blok dan item sudah dideklarasikan di Create-Horizon 0.1.6. |
| [Create Aeronautics 1.3.3](docs/tachyon/aeronautics-port.md) | **100% parity inti** | Perakitan, fisika kapal, jaringan kinetik, mesin Aviate, kontrol, sensor, docking dan mekanik lanjutan sudah memiliki implementasi parity. Playtest visual, Android fisik dan LAN tetap menjadi verifikasi lanjutan. |
| [Inventaris All of Create: Aeronautics](docs/tachyon/all-of-create-aeronautics-mods.csv) | **100%** | Seluruh 231 JAR sudah dipetakan ke gelombang kerja W0 sampai W6. |
| [Mod prioritas](docs/tachyon/mod-prioritas.md) | **M4 berjalan** | Easy Magic dan logika Enchantment Industry sudah tersedia; impor resep Ars Nouveau opsional dan regresi Mechanical Grindstone sudah lulus. |

[Create-Horizon](https://github.com/leanwrldd/Create-Horizon/blob/5dff5d42d73bf85d67cd2abdcceed6fa488038d0/README.md#progress) menghitung 16 warna kursi sebagai satu kelompok. Perilaku tiap blok tetap perlu diuji di dalam game. Untuk Aeronautics, setiap tahap berbobot sama meski beban kerjanya berbeda. Belum ada angka yang mengukur seberapa banyak fitur seluruh modpack yang sudah berfungsi.

**Snapshot branch saat ini:** Create Aeronautics berada pada **100% parity inti**. Perakitan, fisika kapal, jaringan kinetik, mesin Aviate, kontrol, sensor, docking dan mekanik lanjutan sudah memiliki implementasi; playtest visual, Android fisik dan LAN tetap menjadi verifikasi lanjutan.

### Yang sudah masuk rilis

- **Create** mendukung jalur produksi, stasiun dan jadwal kereta. Aliran cairan, kereta dan Schematicannon masih perlu diuji bersama add-on lain.
- **Aeronautics tahap 1 dan 2** mencakup perakitan kendaraan, tabrakan dengan medan dan kendaraan lain, animasi roda serta interaksi dengan blok di atas kapal.
- **Tahap 3** menghubungkan poros dan roda gigi dengan baling-baling. Redstone bisa mengendalikan rem roda dan pemanas balon. Pemain juga bisa menyetel suspensi dan membuka kargo saat berada di kendaraan.

### Proses yang sedang berjalan

**1 Januari 2027 · Create Aviate M98 dan Mod Prioritas M4.** [CI desktop dan Android ARM64](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/53105470372) lulus pada `370d3c2af5`. Dari pengujian yang dijalankan, 3.668 tes lulus dan dua diabaikan. [CI M4](https://github.com/rzlx217-lgtm/Tachyon/actions/runs/53103161424) juga lulus. Verifikasi berikutnya mencakup tampilan di perangkat Android dan sesi LAN dengan dua pemain.

- **M90** membuka tiga tangki mesin Aviate untuk pompa Create. Pasang manifold untuk mengisi air, antifreeze atau profreeze.
- **M91** menghitung panas mesin dari beban, aliran udara dan radiator.
- **Mod prioritas M4** menghubungkan Mechanical Grindstone ke poros, tangki 1.000 mB dan pompa. Saat Ars Nouveau aktif, kedua jenis gem menghasilkan 3 atau 12 mB XP. Mesin menyimpan sisa bahan dan kemajuan agar XP tidak dibayarkan dua kali setelah muat ulang. [Langkah uji di dunia](docs/tachyon/mod-prioritas.md#skenario-uji-dunia-yang-masih-perlu-dijalankan).
- **M92–M94** menambahkan semburan knalpot, muffler dan sambungan radiator. Pemain bisa mengambil selang kembali saat membongkar ujung yang terhubung.
- **M95** menampilkan selang di darat dan di kapal. Lengkung selang mengikuti jarak dan kemiringan kapal. Tampilan di LAN perlu diuji langsung.
- **M96** mengalirkan oli atau cairan pendingin dari radiator ke manifold mesin hingga 81 mB per ruas per tick. Tangki radiator menampung 500 mB dan setiap pengait menampung 100 mB.
- **M97** menunjukkan arah aliran dengan kilatan yang bergerak sepanjang selang. Saat tangki tujuan penuh, kilatan berhenti setelah tiga tick tanpa pengiriman.
- **M98** menampilkan garis kuning putus-putus saat membidik ujung kedua selang. Bidik pengait untuk melihat jalur yang akan dilalui selang sebelum memasangnya.

### Sneak peek

- **Otomasi XP.** Gunakan Mechanical Grindstone pada Item Drain kosong lalu pasang roda di atasnya. Sejajarkan sumbu roda dengan poros drain dan putar keduanya berlawanan arah. Sambungkan pompa ke tangki XP. Saat tangki tujuan penuh, sisa XP tetap di drain.
- **Radiator jarak jauh.** Pegang fuel hose, klik mesin dengan manifold lalu klik radiator. Pompa air ke radiator dan amati tangki mesin terisi. Gunakan pengait untuk menyusun beberapa ruas. Klik sambil merunduk dengan ratchet untuk melepas satu ruas.

- **Uji terbang di udara dingin.** Air dalam manifold bisa membeku. Coba antifreeze atau pertahankan sinyal starter selama 600 tick untuk mencairkannya.
- **Uji beban baling-baling.** Mesin yang terlalu panas kehilangan kapasitas secara bertahap. RPM yang diminta tetap sama, tetapi poros bisa berhenti jika bebannya terlalu besar.

- **Engine Aviate yang dapat dipulihkan:** aksesori refit tetap ikut keluar saat engine dihancurkan, sementara piston bertahap dapat dibongkar kembali tanpa kehilangan jenis item.
- **Kapal yang makin mekanis:** poros Create, baling-baling, roda, rem, sensor redstone, Steam Vent, rope winch, spring dan docking connector sudah menjadi fondasi kendaraan yang dapat dirakit ulang.
- **Jalur sihir dan otomasi:** Easy Magic, Experience Lantern, Printer, Blaze Enchanter dan Mechanical Grindstone sedang disatukan sebagai jalur XP; resep Ars Nouveau tetap tidak wajib.
- **Survival route:** ransel, struktur eksplorasi, laut/ballast, makanan Slice & Dice dan mesin energi akan menyusun perjalanan dari era eksplorasi menuju kapal udara.

Detail teknis dan gap yang belum diverifikasi tercatat di [ledger Aeronautics](docs/tachyon/aeronautics-port.md), [follow-up playtest](docs/tachyon/aeronautics-playtest-followup.md) dan [roadmap mod prioritas](docs/tachyon/mod-prioritas.md).


## Roadmap modpack

Target jangka panjangnya adalah membawa *All of Create: Aeronautics* dari Minecraft 1.21.1 NeoForge ke Tachyon. Dari 231 JAR, **67 (29,0%)** masuk W0 karena fungsinya sudah tersedia atau khusus untuk Java. **164 JAR lainnya (71,0%)** tersebar di gelombang berikutnya.

| Gelombang | JAR | Status dan target |
| --- | ---: | --- |
| W0 | 67 | **Selesai.** Identifikasi komponen bawaan Horizon dan pustaka Java yang tidak diperlukan. |
| W1 | 23 | Impor struktur dunia, resep, 33 bab FTB Quests dan 3 tabel hadiah. |
| W2 | 7 | **2 port aktif** untuk Create dan Aeronautics. Berikutnya API untuk kendaraan, slot aksesori Curios dan animasi GeckoLib. |
| W4b | 17 | Impor blok dekorasi, bahan makanan dan komponen bangunan. |
| W3 | 19 | Tambahkan dukungan add-on kendaraan seperti Propulsion, Submarine dan Loconautics. |
| W4a | 48 | Hubungkan sistem listrik, pengolahan minyak, logistik dan jaringan kereta. |
| W5 | 13 | Port konten di luar Create, termasuk Quark, Supplementaries dan Farmer's Delight. |
| W6 | 37 | **JEI sedang diuji.** Target lain mencakup Jade, peta Xaero, klaim wilayah dan kontrol Android. |

Urutan ini mengikuti [rencana port lengkap](docs/tachyon/all-of-create-aeronautics-plan.md). W4b didahulukan karena banyak blok dan resepnya bisa diimpor langsung dari data.

### Langkah berikutnya untuk Aeronautics

- [ ] Uji diagram kapal dan kemudi di perangkat Android fisik.
- [ ] Lengkapi layar **Linked Typewriter**, **Nameplate** dan sensor ketinggian.
- [ ] Implementasikan sambungan putar, pegas, penggulung tali dan konektor untuk merapatkan kapal.
- [ ] Ukur kinerja server saat menyimulasikan kapal berukuran 2.048 blok.

## Mulai bermain

Gunakan salinan Minecraft Java Edition milikmu. Kedua paket rilis ini untuk penggunaan pribadi.

| Platform | Persyaratan | Instalasi |
| --- | --- | --- |
| [Windows #21](https://github.com/barkfart34-netizen/Tachyon/releases/tag/tachyon-windows-21) | x64, DirectX 12 atau Vulkan | Ekstrak `Tachyon-windows.zip`. Biarkan folder `resources` di sebelah `Tachyon.exe`, lalu jalankan aplikasi dan buat profil pemain. |
| [Android #26](https://github.com/barkfart34-netizen/Tachyon/releases/tag/tachyon-26) | Android 10+, ARM64, Vulkan | Pasang `Tachyon.apk`. Buka aplikasi, tunggu sampai statusnya **Ready**, lalu isi nama pemain. |

Untuk mencoba kapal udara, buka **Installations → Modrinth Content** di Windows atau gulir tab **Play** di Android. Pada **Create Aeronautics**, pilih **Get → Download**. Launcher juga mengunduh Create jika belum terpasang. Setelah unduhan selesai, tekan **Play** dan buat dunia Creative untuk mencoba perakitan.

Tachyon [mengambil aset dan data dari Modrinth](crates/horizon-client/src/tachyon/fetch.rs) dan menyimpannya di perangkat. Kode mesin dan fisika berjalan di Rust. Untuk mod lain, impor `.jar` hanya memuat data yang didukung. Logika Java di dalamnya tidak dijalankan.

## Kode dan lisensi

[Mesin Create](crates/mod-create) · [Integrasi Aeronautics](crates/mod-aeronautics) · [Fisika kendaraan](crates/aeronautics-physics) · [Konten Tachyon](tachyon/content) · [Panduan build Horizon](docs/native-client.md#run-from-a-checkout)

Ludovic Marie mendirikan [Horizon](https://github.com/horizon-rust/horizon), yang dikembangkan oleh [tim dan kontributornya](https://github.com/horizon-rust/horizon/graphs/contributors). Kode asli Horizon menggunakan [GNU LGPL versi 3 atau lebih baru](LICENSE). Kode sebelum peralihan lisensi tetap tersedia dengan [lisensi MIT](LICENSES/MIT.txt). Lihat juga [kredit dan lisensi pihak ketiga](THIRD_PARTY_NOTICES.md).

<sub>NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT. Minecraft is a trademark of Mojang Synergies AB. [Minecraft EULA](https://www.minecraft.net/en-us/eula).</sub>
