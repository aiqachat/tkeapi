# Mula Pantas & Panduan Pengesahan API

Selamat datang ke Gerbang API Bersepadu. Gunakan Base URL dan kunci API di bawah untuk memanggil model.

### 1. Alamat Panggilan Asas (Base URL)
Alamat permintaan asas API bersepadu ialah:
```bash
https://{{domain}}
```

### 2. Kaedah Pengesahan Keselamatan
Gerbang menyediakan pemeriksaan keizinan yang ketat dalam semua titik akhir API. Anda boleh menyertakan "Kunci API (Token)" anda dalam permintaan menggunakan mana-mana cara berikut:

1. **Pengepala Authorization Piawai (Disyorkan)**
   Tambahkan token Bearer piawai dalam pengepala permintaan HTTP:
   ```http
   Authorization: Bearer sk-your_token_string_here
   ```

2. **Pengepala Serasi Protokol Google**
   Jika aplikasi klien anda menggunakan protokol asal Google, anda boleh menggunakan pengepala API Key rasmi:
   ```http
   X-Goog-Api-Key: sk-your_token_string_here
   ```

3. **Parameter Pertanyaan URL**
   Dalam sesetengah persekitaran terhad atau yang hanya menyokong permintaan GET/POST ringkas, anda juga boleh melampirkan kunci terus dalam parameter pertanyaan URL:
   ```bash
   https://{{domain}}/v1/chat/completions?key=sk-your_token_string_here
   ```

> [!IMPORTANT]
> Kunci API (Token) merupakan kelayakan perbelanjaan akaun anda; sila simpan dengan selamat dan jangan sekali-kali mengekod keras kunci dalam teks biasa pada klien awam (seperti HTML/JS bahagian hadapan). Anda disyorkan menghantar permintaan melalui perkhidmatan bahagian belakang atau menyimpannya menggunakan pemboleh ubah persekitaran.