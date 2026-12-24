## Uji Create Aeronautics 1.3.3

Build eksperimental dari `tachyon-aeronautics-kinetics`, termasuk perubahan hingga `00ba15268a`. Catat hasil tiap langkah dan laporkan perbedaan di issue #10 dengan nomor build, posisi blok, arah poros, RPM, dan tangkapan layar. Parity masih parsial. Animasi Cannon saat mendarat dan waktu tunda redstone di kapal masih perlu dikerjakan.

### Persiapan

1. Unduh ZIP dan berkas `.sha256` ke folder yang sama. Bandingkan `Get-FileHash .\Tachyon-Aeronautics-windows.zip -Algorithm SHA256` dengan isi berkas checksum.
2. Salin folder `resources` dari instalasi Tachyon Windows 26.3 milik Anda ke folder uji baru. Ekstrak ZIP di sana dan izinkan penggantian file pendukung dalam salinan itu. Pastikan `Tachyon.exe` bersebelahan dengan `resources\horizon-resources.json` di dalam folder uji. ZIP ini tidak menyertakan resource Minecraft maupun JAR.
3. Jalankan `Tachyon.exe` pada Windows x64 dengan DirectX 12 atau Vulkan. Gunakan instalasi uji terpisah dan dunia kreatif baru. Di peluncur, impor Create 6.0.10 dan Create Aeronautics 1.3.3 milik Anda. Periksa bahwa Simulated, Aeronautics, dan Offroad aktif. Untuk LAN gunakan build yang sama pada kedua perangkat.

### Langkah dan hasil yang diharapkan

- **Physics Assembler** — Dengan tangan kosong, tahan klik kanan pada tuas. Tarik separuh lalu lepaskan untuk membatalkan. Tarik penuh untuk merakit dan ulangi untuk mendaratkan kapal. Bilah mengikuti tarikan tanpa menggerakkan kamera.
- **Torsion Spring** — Atur batas 90° dari sisi dudukan. Putar poros belakang dengan motor, hentikan sambil memberi daya redstone, lalu simpan dan muat ulang. Pegas menahan sudut selama diberi daya dan berputar balik setelah daya dilepas. Periksa poros depan di darat dan di kapal.
- **Komparator** — Di kapal, arahkan input komparator ke sisi pegas yang tergulung. Sudut 18° dari 90° memberi sinyal 3, termasuk lewat satu batu. Ubah mode dengan klik kanan. Bandingkan input 6 dengan samping 6, lalu kurangi 6 dengan samping 4. Harapkan 6 lalu 2. Uji koreksi orientasi sesudah `00ba15268a` dengan repeater berdaya di timur komparator. State `facing=east` memberi daya 15 ke barat. Balik arah repeater dan pastikan komparator kembali membaca pegas. Coba dua komparator pengurangan yang terhubung langsung. Masukan 10 dengan samping 7 − 3 harus memberi 6.
- **Mounted Potato Cannon** — Di kapal, isi kentang dan jalankan pada 64 RPM. Amati gerak amunisi, putaran roda gigi, embusan dan gerak mundur laras saat tembakan terakhir.
- **Schematic** — Seret `.nbt` kecil ke peluncur Windows dua kali. Periksa bahwa salinan kedua mendapat nomor baru. Masukkan Empty Schematic ke Schematic Table, tutup menu, lalu jongkok dan gunakan meja dengan tangan kosong untuk memilih berkas. Tempatkan pratinjau, putar 90° sambil jongkok, lalu uji Play dan Pause pada Schematicannon dengan Creative Crate di sampingnya.
