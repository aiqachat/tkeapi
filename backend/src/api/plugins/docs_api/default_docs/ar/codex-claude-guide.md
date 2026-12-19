# دليل ربط Codex وClaude Code

بالنسبة لعملاء وكلاء الذكاء الاصطناعي (مثل Codex وClaude Code وغيرهما)، يشرح هذا الدليل بالتفصيل كيفية تكوين واجهة النظام (System API) في العميل، وضبط وكيل توجيه النماذج، وتكوين الاستعلام عن حصة ورصيد الحساب.

---

## أولاً: ربط Claude Code

### 1. تكوين الواجهة والنماذج
* **نماذج سلسلة Claude**: تدعم استخدام واجهة `/v1/messages` القياسية. راجع التوضيح في الصورة أدناه:

  ![إعداد واجهة Messages في Claude Code](/assets/docs/codex-claude/image1.png)

* **النماذج المتقدمة (مثل GPT-5.6 / Grok-4.5)**: يُنصح باستخدام واجهة `/v1/responses`. راجع التوضيح في الصورة أدناه:

  ![إعداد واجهة Responses في Claude Code](/assets/docs/codex-claude/image2.png)

  > [!TIP]
  > في إعدادات العميل، لن تظهر القائمة المنسدلة للنماذج القابلة للاستدعاء إلا بعد النقر على «جلب قائمة النماذج» (Fetch Model List).

### 2. إعدادات الوكيل والتوجيه
* بعد إضافة قنوات النماذج، تأكد من تحديد خيار **تفعيل الوكيل (Proxy)**:

  ![تفعيل إعدادات الوكيل](/assets/docs/codex-claude/image3.png)

* كما يرجى التحقق من تفعيل **التوجيه الذكي (Smart Routing)**:

  ![فحص تفعيل التوجيه الذكي](/assets/docs/codex-claude/image4.png)

### 3. تكوين الاستعلام عن الرصيد
لإظهار رصيد حساب واجهة النظام واستهلاك الحصة في الوقت الفعلي داخل العميل، يمكنك تكوين دالة الاستخراج التالية:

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
        planName: "رصيد حساب المستخدم",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "CNY"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "فشل الاستعلام"
    };
  }
})
```

---

## ثانياً: ربط Codex

### 1. تكوين الواجهة والنماذج
* **نماذج الجيل الجديد (مثل GPT-5.6 / Grok-4.5)**: يُوصى باستخدام واجهة `/v1/responses`. راجع التوضيح في الصورة أدناه (يجب النقر على «جلب قائمة النماذج» لعرض القائمة المنسدلة):

  ![إعداد واجهة Responses في Codex](/assets/docs/codex-claude/image5.png)

* **النماذج العامة (مثل DeepSeek وGLM وغيرها)**: يمكن استخدام واجهة `/v1/chat/completions` (Chat) القياسية. راجع اللقطات التالية:

  ![إعداد واجهة Chat في Codex 1](/assets/docs/codex-claude/image6.png)

  ![إعداد واجهة Chat في Codex 2](/assets/docs/codex-claude/image7.png)

> [!WARNING]
> **ملاحظة هامة حول ربط نماذج سلسلة Claude**:
> تدعم نماذج Claude على المنصة واجهة Chat أيضاً؛ غير أن عميل Codex قد يمرر معاملات غير متوافقة مع Claude، ولذلك **يُرجى عدم استخدام Codex لواجهة Chat في استدعاء Claude**، واستخدام واجهة Claude المخصصة بدلاً من ذلك.

### 2. تكوين الاستعلام عن الرصيد
سكربت الاستخراج للاستعلام عن رصيد الحساب في عميل Codex هو كما يلي:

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
        planName: "رصيد حساب المستخدم",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "USD"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "فشل الاستعلام"
    };
  }
})
```

---

## ثالثاً: الأسئلة الشائعة والتلميحات (QA)

### 1. لماذا يكون استهلاك ذاكرة التخزين المؤقت للموجهات مرتفعاً نسبياً في عملاء الوكلاء؟
يقوم عملاء الوكلاء مثل Codex وClaude Code افتراضياً بإرفاق System Prompt (موجه نظام) طويل وتعريفات للأدوات عند إرسال الطلبات. لذا حتى مع قلة أحرف الإدخال/الإخراج في الجلسة الواحدة، قد ينتج استهلاك ملحوظ لـ Prompt Tokens بسبب كبر حجم الموجه المسبق.

![موجه النظام وآلية التخزين المؤقت للوكيل](/assets/docs/codex-claude/image8.png)

### 2. شروط إصابة الذاكرة المؤقتة (Cache Hit)
تتطلب ميزة Context Caching (التخزين المؤقت للسياق) عادةً **عدة جولات حوار متتالية** لتحقيق إصابة الذاكرة المؤقتة والاستفادة من خصم الكاش؛ ولا تحقق الطلبات المستقلة ذات الجولة الواحدة إصابةً عادةً.
