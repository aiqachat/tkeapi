# Руководство по интеграции Codex и Claude Code

В этом руководстве подробно описано, как настроить эндпоинты системного API, прокси-маршрутизацию моделей и запрос квоты и баланса аккаунта в клиентских приложениях AI-агентов (таких как Codex, Claude Code и др.).

---

## 1. Интеграция с Claude Code

### 1. Настройка интерфейса и моделей
* **Модели серии Claude**: поддерживается стандартный эндпоинт `/v1/messages`. См. пример настройки на скриншоте ниже:

  ![Настройка эндпоинта Messages в Claude Code](/assets/docs/codex-claude/image1.png)

* **Продвинутые модели (например, GPT-5.6 / Grok-4.5)**: рекомендуется использовать эндпоинт `/v1/responses`. См. пример настройки на скриншоте ниже:

  ![Настройка эндпоинта Responses в Claude Code](/assets/docs/codex-claude/image2.png)

  > [!TIP]
  > В настройках клиента нажмите «Получить список моделей», чтобы появился выпадающий список доступных моделей.

### 2. Настройка прокси и маршрутизации
* После добавления каналов моделей убедитесь, что вы отметили и **включили прокси**:

  ![Включение настроек прокси](/assets/docs/codex-claude/image3.png)

* Также проверьте, включена ли **умная маршрутизация**:

  ![Проверка включения маршрутизации](/assets/docs/codex-claude/image4.png)

### 3. Настройка запроса баланса и квот
Чтобы отображать текущий баланс аккаунта системного API и расход квоты прямо в клиенте, настройте следующую функцию-экстрактор:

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
        planName: "Баланс аккаунта пользователя",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "CNY"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Ошибка запроса"
    };
  }
})
```

---

## 2. Интеграция с Codex

### 1. Настройка интерфейса и моделей
* **Модели нового поколения (GPT-5.6 / Grok-4.5 и др.)**: рекомендуется использовать эндпоинт `/v1/responses`. См. скриншот ниже (для отображения выпадающего меню нажмите «Получить список моделей»):

  ![Настройка Responses в Codex](/assets/docs/codex-claude/image5.png)

* **Универсальные модели (например, DeepSeek, GLM и др.)**: можно использовать стандартный эндпоинт `/v1/chat/completions` (Chat). См. скриншоты ниже:

  ![Настройка Chat в Codex 1](/assets/docs/codex-claude/image6.png)

  ![Настройка Chat в Codex 2](/assets/docs/codex-claude/image7.png)

> [!WARNING]
> **Важное примечание по подключению моделей серии Claude**:
> Модели Claude на платформе также поддерживают интерфейс Chat; однако клиент Codex может передавать параметры, несовместимые с Claude, поэтому **не используйте интерфейс Chat в Codex для вызова Claude** — используйте специализированный эндпоинт Claude.

### 2. Настройка запроса баланса
Скрипт-экстрактор для запроса баланса аккаунта в клиенте Codex:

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
        planName: "Баланс аккаунта пользователя",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "USD"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Ошибка запроса"
    };
  }
})
```

---

## 3. Частые вопросы и советы (FAQ)

### 1. Почему в клиентских приложениях AI-агентов относительно высок расход кэша промптов?
При отправке запросов клиенты AI-агентов (такие как Codex и Claude Code) по умолчанию включают длинный System Prompt (системный промпт) и описания инструментов. Поэтому даже при небольшом количестве символов ввода/вывода за один ход большой начальный промпт вызывает заметный расход Prompt Token.

![Системный промпт агента и механизм кэширования](/assets/docs/codex-claude/image8.png)

### 2. Условия попадания в кэш
Context Caching (кэширование контекста) обычно срабатывает и даёт скидку только после **нескольких последовательных раундов диалога**; одиночный независимый запрос, как правило, в кэш не попадает.
