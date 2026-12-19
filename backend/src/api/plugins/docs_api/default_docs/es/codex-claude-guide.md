# Guía de integración de Codex y Claude Code

Para clientes de agentes de IA (como Codex, Claude Code, etc.), esta guía detalla cómo configurar los endpoints de la API del sistema, el enrutamiento proxy y la consulta de cuotas y saldo de la cuenta en el cliente.

---

## 1. Integración con Claude Code

### 1. Configuración de endpoints y modelos
* **Modelos de la serie Claude**: Admiten el endpoint estándar `/v1/messages`. Consulta la captura siguiente:

  ![Configuración del endpoint Messages en Claude Code](/assets/docs/codex-claude/image1.png)

* **Modelos avanzados (p. ej., GPT-5.6 / Grok-4.5)**: Se recomienda usar el endpoint `/v1/responses`. Consulta la captura siguiente:

  ![Configuración del endpoint Responses en Claude Code](/assets/docs/codex-claude/image2.png)

  > [!TIP]
  > En la configuración del cliente, debes hacer clic en «Obtener lista de modelos» para que aparezca el menú desplegable de modelos disponibles.

### 2. Configuración de proxy y enrutamiento
* Después de añadir los canales de modelos, asegúrate de marcar y **habilitar el proxy**:

  ![Habilitar configuración de proxy](/assets/docs/codex-claude/image3.png)

* Asimismo, comprueba si está habilitado el **enrutamiento inteligente**:

  ![Comprobación de enrutamiento inteligente](/assets/docs/codex-claude/image4.png)

### 3. Configuración de consulta de cuota
Si necesitas mostrar en tiempo real el saldo y el consumo de cuota de tu cuenta de la API del sistema en el cliente, configura la siguiente función extractora:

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
        planName: "Saldo de la cuenta de usuario",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "CNY"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Error en la consulta"
    };
  }
})
```

---

## 2. Integración con Codex

### 1. Configuración de endpoints y modelos
* **Modelos de nueva generación (GPT-5.6 / Grok-4.5, etc.)**: Se recomienda usar el endpoint `/v1/responses`. Consulta la captura siguiente (haz clic en «Obtener lista de modelos» para mostrar el menú desplegable):

  ![Configuración de Responses en Codex](/assets/docs/codex-claude/image5.png)

* **Modelos generales (como DeepSeek, GLM, etc.)**: Pueden usar el endpoint estándar `/v1/chat/completions` (Chat). Consulta las capturas siguientes:

  ![Configuración de Chat en Codex 1](/assets/docs/codex-claude/image6.png)

  ![Configuración de Chat en Codex 2](/assets/docs/codex-claude/image7.png)

> [!WARNING]
> **Aviso importante sobre la integración de modelos de la serie Claude**:
> Los modelos Claude en la plataforma también admiten el endpoint Chat; sin embargo, el cliente Codex puede enviar parámetros incompatibles con Claude, por lo que **no uses el endpoint Chat desde Codex para llamar a Claude**—usa el endpoint dedicado de Claude.

### 2. Configuración de consulta de saldo
El script extractor para consultar el saldo de la cuenta en el cliente Codex es el siguiente:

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
        planName: "Saldo de la cuenta de usuario",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "USD"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Error en la consulta"
    };
  }
})
```

---

## 3. Preguntas frecuentes y consejos (QA)

### 1. ¿Por qué es relativamente alto el consumo de caché de prompts en clientes Agent?
Al iniciar solicitudes, los clientes Agent como Codex y Claude Code adjuntan por defecto un System Prompt extenso y definiciones de herramientas. Por ello, aunque en una sola sesión la entrada y salida de caracteres sea pequeña, el Prompt inicial voluminoso puede generar cierto consumo de tokens de prompt.

![System Prompt de Agent y mecanismo de caché](/assets/docs/codex-claude/image8.png)

### 2. Condiciones de acierto de caché
Context Caching (caché de contexto) suele activarse y aplicar descuentos de caché tras **múltiples turnos consecutivos de conversación**; una solicitud única independiente por lo general no acierta en caché.
