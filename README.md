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

> **Status pengembangan - 1 Januari 2027:** branch `tachyon-aeronautics-kinetics` berada pada **Milestone 87**. Fokus aktifnya adalah parity Aeronautics/Aviate, pengujian server kapal, dan integrasi bertahap mod prioritas. Sneak peek di bawah masih dapat berubah sebelum masuk rilis.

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

- **M87 Aviate piston refit:** jenis piston disimpan per tahap sehingga ratchet mengembalikan piston Aviate atau Diesel dalam urutan terbalik, termasuk setelah reload dan landing.
- **Verifikasi parity:** setiap perubahan server diuji di jalur darat dan onboard, lalu dijalankan melalui suite `mod-aeronautics` serial dan CI desktop/Android ARM64.
- **Mod prioritas M4:** resep gem pengalaman Ars Nouveau tetap opsional; saat Ars aktif, Mechanical Grindstone menghasilkan XP yang benar tanpa menggandakan pembayaran setelah reload.
- **Tahap berikutnya:** memperluas playtest mesin Create/Aeronautics, validasi multiplayer LAN, dan menghubungkan fitur M5 Slice & Dice ke alur dunia secara lebih lengkap.

### Sneak peek

- **Mesin piston Aviate yang bisa direfit:** pasang piston bertahap untuk menaikkan kapasitas silinder, lalu gunakan ratchet untuk membongkar kembali setiap tahap tanpa kehilangan jenis item.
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
