# Endpoints de Chat e Respostas

Interface de chat compatível com OpenAI. Siga os exemplos abaixo para integração.

### 1. Interface de Diálogo de Chat (Chat Completions)
* **Caminho**: `/v1/chat/completions`
* **Método da Solicitação**: `POST`

#### Descrição dos Parâmetros Principais da Solicitação
| Parâmetro | Tipo | Obrigatório | Descrição |
| :--- | :--- | :--- | :--- |
| `model` | `string` | Sim | Nome do modelo de destino, por exemplo `gpt-4o`, `claude-3-5-sonnet-20241022`, `gemini-1.5-pro` |
| `messages` | `array` | Sim | Array de mensagens do histórico da conversa, ex.: `[{"role": "user", "content": "Olá"}]` |
| `stream` | `boolean` | Não | `true` streaming token a token (SSE) / `false` resposta completa de uma vez (padrão `false`) |
| `temperature` | `number` | Não | Temperatura de amostragem (0~2); valores maiores aumentam a aleatoriedade. Recomendado: `0.7` ~ `1.0` |
| `max_tokens` | `integer` | Não | Limite máximo de Tokens gerados pelo modelo |
| `tools` | `array` | Não | Lista de ferramentas (Function Calling) que o modelo pode invocar |

#### Exemplo de Chamada via Terminal (Curl)
```bash
curl -X POST https://{{domain}}/v1/chat/completions \
  -H "Authorization: Bearer sk-your_token" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "gpt-4o",
    "messages": [
      {"role": "system", "content": "You are a helpful assistant."},
      {"role": "user", "content": "Por favor, explique o que é o emaranhamento quântico."}
    ],
    "stream": false
  }'
```

### 2. Interface Responses
* **Caminho**: `/v1/responses`
* **Método da Solicitação**: `POST`

> [!NOTE]
> Use `/v1/responses` quando o cliente já utilizar o formato de payload Responses. Cobrança, cotas e logs de uso continuam sendo aplicados.

#### Exemplo de Solicitação
```json
{
  "model": "gpt-4o",
  "input": [
    {"role": "user", "content": "Conteúdo da solicitação pass-through"}
  ],
  "stream": false
} 
```