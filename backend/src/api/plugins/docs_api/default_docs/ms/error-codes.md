# Kod Ralat Lazim Gerbang & Penyelesaian Masalah

Semasa memanggil model besar melalui gerbang API, respons kegagalan terdiri daripada **kod status HTTP** + **badan ralat JSON**. Kod HTTP luaran adalah **konsisten** dengan `status_code` dalam "Log Panggilan" konsol, memudahkan penjejakan mengikut `log_id`.

---

## 1. Format Respons Ralat Bersepadu

### Sekatan Setempat Platform (Pengesahan, Baki, Had Kadar, dll.)

```json
{
  "error": {
    "message": "Baki akaun tidak mencukupi (kurang daripada 0.5 CNY)",
    "type": "api_error",
    "code": "402"
  }
}
```

| Medan | Penerangan |
| :--- | :--- |
| `error.message` | Sebab kegagalan (ralat huluan akan menopeng domain URL dan kunci `sk-`) |
| `error.type` | Bernilai `api_error` bagi sekatan platform |
| `error.code` | **Rentetan kod status HTTP** (cth., `"402"`), bukan kod semantik OpenAI |

### Hantaran Terus Huluan

Apabila huluan mengembalikan JSON yang sah, badan ralat mungkin **dihantar terus seadanya** (termasuk `type` / `code` tersuai pengeluar), manakala kod status HTTP tetap sejajar dengan `status_code` dalam log.

---

## 2. Rujukan Pantas Kod Status

| HTTP | Maksud | `message` Lazim |
| :---: | :--- | :--- |
| **400** | Parameter tidak sah, ketidakpadanan jenis model, **sekatan moderasi kandungan/hak cipta** | Ralat parameter; `PolicyViolation` / `OutputVideoSensitiveContentDetected` / sekatan hak cipta |
| **401** | Pengesahan gagal | `Missing Authorization Header` / `Invalid Bearer Token Format` / `Invalid API Key` |
| **402** | **Baki akaun tersedia tidak mencukupi** | `Baki akaun tidak mencukupi...` / `Baki tidak mencukupi` |
| **403** | Keizinan tidak mencukupi (token/IP/senarai putih model, dll.) | `API key disabled` / `Model xxx not allowed for this token` / `Kuota harian telah habis` / `IP x.x.x.x not whitelisted` |
| **404** | Model tidak ditemui, tidak tersedia buat sementara waktu, atau sumber luaran tidak dapat diakses | `Model not found: xxx`; atau mesej yang mengandungi `status 404` (cth. gagal memuat turun imej input) |
| **429** | **Had kadar atau had tugas dalam penerbangan** | `RPS limit exceeded` / `RPM limit exceeded` / `Baki semasa rendah, terlalu banyak tugas aktif, sila tambah nilai` |
| **500** | Ralat dalaman gerbang | `Internal server error` |
| **502** | Huluan tidak tersedia / sambungan gagal | `Upstream request failed` atau teks asal huluan |
| **504** | Masa tamat / gangguan gerbang | Mengandungi `timeout`, `gateway`, dll. |

> **Sering Keliru**: Baki tidak mencukupi → **402**; moderasi kandungan/hak cipta → **400**; tiada keizinan token → **403**; **429** hanya bermaksud RPS/RPM atau sekatan tugas dalam penerbangan semasa baki rendah.

---

## 3. Penyelesaian Masalah Mengikut Senario

### 400 Bad Request (Format Permintaan / Ralat Jenis / Sekatan Kandungan)

* **Punca**: JSON tidak sah, medan wajib tiada, memanggil model imej/video pada titik akhir sembang; atau sekatan dasar keselamatan kandungan/hak cipta/sensitif huluan (seperti `PolicyViolation`).
* **Penyelesaian**: Semak `model` dan laluan; sahkan JSON. Bagi kes sekatan moderasi kandungan, laraskan prompt atau bahan rujukan—ini **bukan** masalah keizinan token (lihat 403 untuk keizinan).

### 401 Unauthorized (Pengesahan Gagal)

* **Punca**: Tiada pengepala `Authorization`, format Bearer salah, atau Kunci tidak wujud.
* **Penyelesaian**: `Authorization: Bearer sk-xxx` (dengan satu ruang kosong). Token yang dinyahaktifkan/tamat tempoh mengembalikan **403**.

### 402 Payment Required (Baki Tidak Mencukupi)

* **Punca**: Baki tersedia tidak mencukupi untuk menampung pra-potongan atau caj minimum.
* **Penyelesaian**: Tambah nilai di konsol. Bagi tugas tak segerak, **pengundian GET / pembatalan DELETE** masih dibenarkan apabila terlebih had, manakala **serahan POST** akan disekat.

### 403 Forbidden (Keizinan / Kuota Token)

* **Punca**:
  - Token dinyahaktifkan (`API key disabled`), tamat tempoh (`API key expired`)
  - Model tiada dalam senarai putih token (`Model xxx not allowed for this token`)
  - IP tiada dalam senarai putih (`IP x.x.x.x not whitelisted`)
  - Kuota harian/mingguan/bulanan/keseluruhan token habis (`Kuota harian telah habis`, dll.)
  - Token khusus pusat penciptaan dipanggil di luar persekitaran Playground
* **Penyelesaian**: Semak suis token, senarai putih model/IP dan kuota. Sekatan moderasi kandungan/hak cipta mengembalikan **400**, bukan 403.

### 404 Not Found (Model atau Sumber Tidak Ditemui)

* **Punca**: ID model tidak wujud atau tidak tersedia buat masa ini; atau URL sumber input (imej/video) tidak dapat dimuat turun (`status 404`).
* **Penyelesaian**: Sahkan ID model sepadan dengan senarai model dan pastikan URL imej/video boleh diakses secara umum.

### 429 Too Many Requests (Had Kadar / Had Dalam Penerbangan)

* **Punca**: `rps_limit` / `rpm_limit` token melebihi had; tugas tak segerak dalam penerbangan jenis yang sama mencapai had semasa baki rendah.
* **Penyelesaian**: Cuba semula dengan penangguhan eksponen; tambah nilai atau kurangkan tugas tak segerak serentak.

### 500 / 502 / 504 (Ralat Gerbang atau Huluan)

* **502**: HTTP huluan bukan 2xx atau sambungan gagal; kod perniagaan tidak piawai akan diseragamkan menjadi 502.
* **504**: Masa tamat sambungan atau penjanaan.
* **500**: Ralat pelayan sementara.
* **Penyelesaian**: Cuba lagi kemudian dan semak `error_message` dalam Log Panggilan.

---

## 4. Nota Khas untuk Tugas Tak Segerak

Untuk video dan tugas berpanjangan lain: HTTP mungkin **200** apabila lapisan pengangkutan **serahan dan pengundian** berjaya; semak `status` dalam badan untuk kejayaan/kegagalan perniagaan:

```json
{
  "id": "video_task_xxx",
  "status": "failed",
  "error": { "message": "Sebab kegagalan huluan" }
}
```

Log merekodkan 4xx/5xx yang disimpulkan dalam `status_code`, manakala titik akhir pengundian itu sendiri mungkin masih mengembalikan 200. Sila rujuk `status` dan log sebagai panduan.

---

## 5. Penjejakan Log & Tingkah Laku HA

1. **Log**: Setiap permintaan merekodkan `log_id`, `status_code`, `error_message`, latensi dan caj; semasa menyiasat kegagalan, tapis mengikut masa dan `log_id`. Kod HTTP akan sepadan dengan `status_code`.
2. **Status Sedang Diproses**: Selepas serahan tak segerak berjaya, log mungkin menunjukkan `status_code=0` (sedang diproses) buat seketika, dan dikemas kini kepada keadaan akhir setelah pengundian selesai.

---

## 6. Nota Tambahan Mengikut Keupayaan (Dikongsi Merentas Halaman Contoh)

Senario berikut juga ditemui dalam dokumen "Contoh Panggilan Lazim", dan **diselenggara secara berpusat di sini**:

| Keupayaan | Gejala Lazim | Kod / Penerangan |
| :--- | :--- | :--- |
| **Sembang** | Konteks terlalu panjang, parameter tidak sah | Huluan mungkin menghantar terus `error` gaya OpenAI; sekatan platform kekal `api_error` + kod HTTP |
| **Imej** | Jenis model tidak sepadan dengan `/v1/images/generations` | **400**; begitu juga untuk ralat parameter berbilang imej / imej rujukan |
| **Imej Qwen** | Format `size` salah, URL imej rujukan tidak sah | **400**; `1024x1024` boleh digunakan, gerbang akan menukarnya kepada `1024*1024` |
| **Video (Tak Segerak)** | Serahan berjaya tetapi pengundian `status: failed` | Pengundian HTTP **200**; `status_code` log ialah 4xx/5xx, lihat Bahagian 4 |
| **Video Wan** | Mencampur bingkai mula/akhir dengan bahan rujukan, atau hanya menghantar audio tanpa imej/video | **400** |
| **Video Wan** | Mencampur `files` / `links` dengan role bingkai mula/akhir | **400** |
| **Video (Sekatan Segerak)** | Baki, had kadar, tiada saluran | **402 / 429 / 404**, konsisten dengan jadual di atas |
| **Laluan Asal** | Salah ejaan laluan DashScope / Volcengine | **404** atau huluan **400**; sahkan laluan dan nama model yang disenaraikan |

