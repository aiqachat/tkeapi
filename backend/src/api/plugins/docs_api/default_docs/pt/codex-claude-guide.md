# Guia de Integração do Codex e Claude Code

Para clientes de AI Agent (como Codex, Claude Code, etc.), este guia explica detalhadamente como configurar os endpoints da API do sistema, o roteamento de proxy de modelos e os extratores de consulta de saldo e cota da conta no cliente.

---

## 1. Integração do Claude Code

### 1. Configuração de Interface e Modelo
* **Modelos da Série Claude**: Suportam o endpoint padrão `/v1/messages`. Consulte a captura de tela abaixo:

  ![Configuração da Interface Messages do Claude Code](/assets/docs/codex-claude/image1.png)

* **Modelos Avançados (ex.: GPT-5.6 / Grok-4.5)**: Recomenda-se usar o endpoint `/v1/responses`. Consulte a captura de tela abaixo:

  ![Configuração da Interface Responses do Claude Code](/assets/docs/codex-claude/image2.png)

  > [!TIP]
  > Nas configurações do cliente, clique em "Fetch Model List" (Obter Lista de Modelos) para exibir o menu suspenso de modelos selecionáveis.

### 2. Configurações de Proxy e Roteamento
* Após adicionar os canais de modelo, certifique-se de marcar e **ativar o proxy**:

  ![Ativar Configurações de Proxy](/assets/docs/codex-claude/image3.png)

* Verifique também se o **roteamento inteligente** está ativado:

  ![Verificação de Roteamento Inteligente](/assets/docs/codex-claude/image4.png)

### 3. Configuração de Consulta de Saldo
Para exibir em tempo real o saldo e o consumo de cota da conta da API do sistema no cliente, configure a seguinte função extratora:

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
        planName: "Saldo da Conta do Usuário",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "CNY"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Falha na consulta"
    };
  }
})
```

---

## 2. Integração do Codex

### 1. Configuração de Interface e Modelo
* **Modelos de Nova Geração (como GPT-5.6 / Grok-4.5)**: Recomenda-se usar o endpoint `/v1/responses`. Consulte a captura de tela abaixo (é necessário clicar em "Obter Lista de Modelos" para exibir o menu suspenso):

  ![Configuração Responses do Codex](/assets/docs/codex-claude/image5.png)

* **Modelos Gerais (como DeepSeek, GLM, etc.)**: Podem usar a interface padrão `/v1/chat/completions` (Chat). Consulte as capturas de tela abaixo:

  ![Configuração Chat do Codex 1](/assets/docs/codex-claude/image6.png)

  ![Configuração Chat do Codex 2](/assets/docs/codex-claude/image7.png)

> [!WARNING]
> **Observações Importantes sobre os Modelos da Série Claude**:
> Os modelos Claude na plataforma também oferecem suporte à interface Chat; porém, o cliente Codex pode enviar parâmetros incompatíveis com o Claude. Portanto, **não use a interface Chat no Codex para chamar o Claude** — utilize a interface dedicada do Claude.

### 2. Configuração de Consulta de Saldo
O script extrator para consultar o saldo da conta no cliente Codex é o seguinte:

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
        planName: "Saldo da Conta do Usuário",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "USD"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Falha na consulta"
    };
  }
})
```

---

## 3. Perguntas Frequentes e Dicas (QA)

### 1. Por que o consumo de cache de prompt em clientes Agent é relativamente alto?
Clientes Agent como Codex e Claude Code incluem por padrão um System Prompt longo e definições de ferramentas ao enviar solicitações. Assim, mesmo que a entrada/saída por turno tenha poucos caracteres, o cabeçalho inicial grande do prompt gera um consumo perceptível de Prompt Tokens.

![System Prompt de Agent e Mecanismo de Cache](/assets/docs/codex-claude/image8.png)

### 2. Condições de Acerto de Cache (Cache Hit)
O Context Caching (cache de contexto) normalmente só é acionado após **múltiplos turnos consecutivos de conversa**, permitindo aproveitar descontos de cache; uma única solicitação isolada geralmente não atinge o cache.
