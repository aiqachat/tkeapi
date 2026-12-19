# Guia da API Nativa Google Gemini

Se você utiliza o SDK do Google ou o formato de solicitação do Gemini, chame os caminhos abaixo usando sua chave de API desta plataforma. [Documentação Oficial da Gemini API](https://ai.google.dev/gemini-api/docs/generate-content/image-generation?hl=zh-cn)

### 1. Geração de Texto (Non-stream)
* **Caminho Nativo Oficial**: `/v1/models/{model}:generateContent` (compatível com `/v1beta/models/{model}:generateContent`)
* **Método da Solicitação**: `POST`

### 2. Geração em Streaming (Streaming)
* **Caminho Nativo Oficial**: `/v1/models/{model}:streamGenerateContent` (compatível com `/v1beta/models/{model}:streamGenerateContent`)
* **Método da Solicitação**: `POST`

#### Exemplo de Payload Principal da Solicitação
```json
{
  "contents": [
    {
      "role": "user",
      "parts": [
        {
          "text": "Atue como meu assistente pessoal de viagens e planeje um roteiro de 3 dias para ver as cerejeiras em Quioto."
        }
      ]
    }
  ],
  "systemInstruction": {
    "parts": [
      {
        "text": "Você é um planejador de viagens profissional, com um tom amigável e bem-humorado."
      }
    ]
  },
  "generationConfig": {
    "temperature": 0.4,
    "maxOutputTokens": 2000,
    "responseMimeType": "text/plain"
  }
}
```

### 3. Interface de Interação Unificada Interactions (v1 / v1beta)
* **Caminho Nativo Oficial**: `/v1/interactions` (compatível com `/v1beta/interactions`)
* **Método da Solicitação**: `POST`

Nova interface de interação unificada do Google Gemini, permitindo especificar diretamente `model` (ou `agent`) e `input` (texto, multimodal ou itens de múltiplos turnos), com suporte a parâmetros nativos como `system_instruction`, `tools`, `response_format`, entre outros.

#### Exemplo de Payload Principal da Solicitação
```json
{
  "model": "gemini-2.5-flash",
  "input": "Por favor, ajude-me a planejar um roteiro de 3 dias para ver as cerejeiras em Quioto.",
  "system_instruction": "Você é um planejador de viagens profissional, com um tom amigável e bem-humorado.",
  "stream": false
}
```

#### Métodos de Autenticação (Escolha Um de Três)
* Cabeçalho Padrão: `Authorization: Bearer sk-your_token`
* Cabeçalho Google: `X-Goog-Api-Key: sk-your_token`
* Parâmetro de URL: `?key=sk-your_token`