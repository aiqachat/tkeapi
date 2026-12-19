# Panduan Integrasi Codex & Claude Code

Untuk klien Ejen AI (seperti Codex, Claude Code, dll.), panduan ini menerangkan secara terperinci cara mengkonfigurasikan titik akhir API sistem, menetapkan proksi penghalaan model, serta mengkonfigurasikan pertanyaan kuota dan baki akaun dalam klien.

---

## 1. Integrasi Claude Code

### 1. Konfigurasi Antara Muka & Model
* **Model Siri Claude**: Menyokong penggunaan antara muka piawai `/v1/messages`. Rujuk tangkapan skrin di bawah:

  ![Konfigurasi Antara Muka Claude Code Messages](/assets/docs/codex-claude/image1.png)

* **Model Lanjutan (cth. GPT-5.6 / Grok-4.5)**: Disyorkan menggunakan antara muka `/v1/responses`. Rujuk tangkapan skrin di bawah:

  ![Konfigurasi Antara Muka Claude Code Responses](/assets/docs/codex-claude/image2.png)

  > [!TIP]
  > Dalam tetapan klien, klik "Dapatkan Senarai Model" barulah menu lungsur model yang boleh dipanggil akan muncul.

### 2. Tetapan Proksi & Penghalaan
* Selepas menambah saluran model, pastikan anda menanda dan **mengaktifkan proksi**:

  ![Dayakan Tetapan Proksi](/assets/docs/codex-claude/image3.png)

* Selain itu, sila semak sama ada **penghalaan pintar** telah diaktifkan:

  ![Semak Pengaktifan Penghalaan Pintar](/assets/docs/codex-claude/image4.png)

### 3. Konfigurasi Pertanyaan Kuota
Untuk memaparkan baki akaun API sistem dan penggunaan kuota secara masa nyata dalam klien, konfigurasikan fungsi pengekstrak berikut:

```javascript
({
  request: {
    url: "{{baseUrl}}/v1/balance",
    method: "GET",
    headers: {
      "Authorization": "Bearer {{apiKey}}"
    }
  },
  extractor: function (response) {
    if (response.success) {
      return {
        planName: "Baki Akaun Pengguna",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "CNY"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Pertanyaan gagal"
    };
  }
})
```

---

## 2. Integrasi Codex

### 1. Konfigurasi Antara Muka & Model
* **Model Generasi Baharu (GPT-5.6 / Grok-4.5, dll.)**: Disyorkan menggunakan antara muka `/v1/responses`. Rujuk tangkapan skrin di bawah (perlu klik "Dapatkan Senarai Model" untuk memaparkan menu lungsur):

  ![Konfigurasi Codex Responses](/assets/docs/codex-claude/image5.png)

* **Model Umum (seperti DeepSeek, GLM, dll.)**: Boleh menggunakan antara muka piawai `/v1/chat/completions` (Chat). Rujuk tangkapan skrin berikut:

  ![Konfigurasi Codex Chat 1](/assets/docs/codex-claude/image6.png)

  ![Konfigurasi Codex Chat 2](/assets/docs/codex-claude/image7.png)

> [!WARNING]
> **Nota Penting Mengenai Integrasi Model Siri Claude**:
> Model Claude pada platform juga menyokong antara muka Chat; namun klien Codex mungkin menghantar parameter yang tidak serasi dengan Claude, oleh itu **Codex tidak boleh memanggil Claude melalui antara muka Chat**, sila gunakan antara muka khusus Claude.

### 2. Konfigurasi Pertanyaan Baki
Skrip pengekstrak untuk membuat pertanyaan baki akaun dalam klien Codex adalah seperti berikut:

```javascript
({
  request: {
    url: "{{baseUrl}}/balance",
    method: "GET",
    headers: {
      "Authorization": "Bearer {{apiKey}}"
    }
  },
  extractor: function (response) {
    if (response.success) {
      return {
        planName: "Baki Akaun Pengguna",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "USD"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Pertanyaan gagal"
    };
  }
})
```

---

## 3. Soalan Lazim & Petua (QA)

### 1. Mengapakah penggunaan cache gesaan pada klien Ejen agak tinggi?
Klien Ejen seperti Codex dan Claude Code secara lalai menyertakan Gesaan Sistem (System Prompt) dan takrifan alat yang panjang semasa menghantar permintaan. Oleh itu, walaupun aksara input/output bagi satu sesi agak sedikit, penggunaan Prompt Token tetap berlaku akibat gesaan awalan yang besar.

![Gesaan Sistem Ejen & Mekanisme Cache](/assets/docs/codex-claude/image8.png)

### 2. Syarat Pencetus Context Caching
Context Caching (Cache Konteks) lazimnya hanya terkena padanan dan menikmati diskaun cache selepas **perbualan berbilang pusingan berturut-turut**; satu permintaan tunggal yang terasing kebiasaannya tidak mencetuskan padanan cache.
