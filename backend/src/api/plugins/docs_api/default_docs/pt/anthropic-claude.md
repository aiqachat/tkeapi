# Guia da API Nativa Anthropic Claude

Caminho compatível com Anthropic Messages. Envie diretamente payloads de solicitação do Claude (como `claude-3-5-sonnet-20241022`). [Documentação Oficial da Messages API](https://docs.anthropic.com/en/api/messages)

### 1. Diálogo de Geração de Mensagens (Messages API)
* **Caminho da Solicitação**: `/v1/messages`
* **Método da Solicitação**: `POST`

#### Descrição dos Parâmetros Principais da Solicitação
* **model** (string, Obrigatório)
  Especifica o nome do modelo Claude, como `claude-3-5-sonnet-20241022`.
* **messages** (array, Obrigatório)
  Array de mensagens do histórico da conversa, estruturado como `[{"role": "user", "content": "Olá"}]`.
* **max_tokens** (integer, Obrigatório)
  Limite máximo de tokens gerados. Nota: o protocolo oficial da Anthropic exige o preenchimento deste parâmetro.
* **system** (string, Opcional)
  Prompt de sistema (System Prompt), usado para definir o papel e o comportamento do modelo.
* **stream** (boolean, Opcional)
  `true` streaming token a token (SSE) / `false` resposta completa de uma vez (padrão `false`).
* **temperature** (number, Opcional)
  Temperatura de amostragem, variando entre `0.0` e `1.0`.

#### Exemplo de Chamada (Curl)
```bash
curl -X POST https://{{domain}}/v1/messages \
  -H "x-api-key: sk-your_token" \
  -H "anthropic-version: 2023-06-01" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "claude-3-5-sonnet-20241022",
    "max_tokens": 1024,
    "messages": [
      {"role": "user", "content": "Olá, descreva seus principais recursos em uma frase."}
    ]
  }'
```

### 2. Métodos de Autenticação da API
Ao chamar a API nativa do Claude, o gateway suporta os dois cabeçalhos de autenticação a seguir:
1. **Autenticação Unificada com Bearer Token (Recomendado)**:
   ```http
   Authorization: Bearer sk-your_token
   ```
2. **Chave de API Oficial da Anthropic**:
   ```http
   x-api-key: sk-your_token
   ```