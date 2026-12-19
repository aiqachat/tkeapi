# Guia do Protocolo Nativo Oficial Vidu

Se a sua aplicação cliente já utiliza o SDK oficial ou payloads nativos do Vidu, você pode apontar a Base URL diretamente para esta plataforma e continuar utilizando os endpoints e campos oficiais do Vidu sem alterações. [Documentação para Desenvolvedores Vidu](https://platform.vidu.cn/docs)

### 1. Endpoints de Modelos de Vídeo (Nativo Oficial)
* **Texto para Vídeo (Text-to-Video)**: `POST /ent/v2/text2video` (Requer modelos com suporte a texto para vídeo, ex.: `viduq2`)
* **Imagem para Vídeo (Image-to-Video)**: `POST /ent/v2/img2video` (Suportado por `viduq4-preview`, `viduq2` etc.)
* **Quadros Inicial e Final para Vídeo (Start-End-to-Video)**: `POST /ent/v2/start-end2video` (Requer modelos com suporte a quadros inicial e final, ex.: `viduq2`)
* **Referência para Vídeo (Reference-to-Video)**: `POST /ent/v2/reference2video` (Suportado por modelos de múltipla referência/áudio como `viduq4-preview`)
* **Consulta de Status e Polling de Resultados**: `GET /ent/v2/tasks/{id}/creations`

### 2. Autenticação e Especificações Gerais
* **Autenticação**: Envie o token Bearer no cabeçalho HTTP:
  ```http
  Authorization: Bearer sk-your_token_here
  ```
* **Resposta de Criação de Tarefa**: Retorna o envelope padrão com `task_id`, `type`, `state: "created"`, `model` e parâmetros enviados;
* **Resposta de Consulta (Polling)**: Retorna o ID da tarefa `id`, `type`, `state` (`"success"` / `"failed"` / `"processing"` / `"queueing"`), `err_code` e a lista `creations` com `id`, `url` e `cover_url` de cada vídeo gerado.

### 3. Exemplos de Chamada Nativa (Curl)

#### A. Enviar Tarefa Imagem para Vídeo (exemplo com viduq4-preview)
```bash
curl -X POST https://{{domain}}/ent/v2/img2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq4-preview",
    "prompt": "A garota na imagem vira a cabeça e sorri suavemente com a brisa soprando em seus cabelos, iluminação cinematográfica realista",
    "images": [
      "https://example.com/girl_portrait.png"
    ],
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### B. Enviar Tarefa Texto para Vídeo (Requer modelo com suporte a texto)
```bash
curl -X POST https://{{domain}}/ent/v2/text2video \
  -H "Authorization: Bearer sk-your_token_here" \
  -H "Content-Type: application/json" \
  -d '{
    "model": "viduq2",
    "prompt": "Um filhote fofo de Shiba Inu correndo alegremente em um gramado verde sob luz solar brilhante, qualidade ultrarrealista",
    "duration": 5,
    "resolution": "1080p",
    "aspect_ratio": "16:9",
    "audio": true
  }'
```

#### C. Consultar Status da Tarefa (Polling)
```bash
curl -X GET https://{{domain}}/ent/v2/tasks/1250000000-vidu999/creations \
  -H "Authorization: Bearer sk-your_token_here"
```

### 4. Notas de Compatibilidade
* Se você utiliza clientes padrão compatíveis com OpenAI ou OpenAI SDK, continue usando `/v1/video/generations`;
* Se você já utiliza o SDK oficial ou scripts no formato Vidu, chame `/ent/v2/*` diretamente;
* Ambas as rotas de protocolo compartilham as mesmas permissões de token, balanceamento de carga entre canais e sistema de faturamento.
