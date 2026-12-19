# Códigos de Erro do Gateway e Solução de Problemas

Ao chamar LLMs pelo gateway de API, uma resposta de falha consiste em um **código de status HTTP** + um **corpo de erro JSON**. O código HTTP externo é **consistente** com o `status_code` nos "Logs de Chamada" do console, facilitando o rastreamento por `log_id`.

---

## 1. Formato Unificado de Resposta de Erro

### Interceptação Local da Plataforma (Autenticação, Saldo, Limite de Taxa, etc.)

```json
{
  "error": {
    "message": "Saldo da conta insuficiente (abaixo de 0.5 CNY)",
    "type": "api_error",
    "code": "402"
  }
}
```

| Campo | Descrição |
| :--- | :--- |
| `error.message` | Motivo da falha (domínios de URL e chaves `sk-` são ocultados em erros de upstream) |
| `error.type` | `api_error` para interceptações da plataforma |
| `error.code` | **String do código de status HTTP** (ex.: `"402"`), não um código semântico da OpenAI |

### Repasse do Upstream (Pass-Through)

Quando o upstream retorna um JSON válido, o corpo do erro pode ser **repassado integralmente** (incluindo `type` / `code` específicos do provedor), enquanto o código de status HTTP continua alinhado com o `status_code` nos logs.

---

## 2. Referência Rápida de Códigos de Status

| HTTP | Significado | `message` Típica |
| :---: | :--- | :--- |
| **400** | Parâmetros inválidos, incompatibilidade de tipo de modelo, **moderação de conteúdo / bloqueio de direitos autorais** | Erro de parâmetro; `PolicyViolation` / `OutputVideoSensitiveContentDetected` / restrição de direitos autorais |
| **401** | Falha na autenticação | `Missing Authorization Header` / `Invalid Bearer Token Format` / `Invalid API Key` |
| **402** | **Saldo disponível da conta insuficiente** | `Saldo da conta insuficiente...` / `Saldo insuficiente` |
| **403** | Permissões insuficientes (lista de permissões de token / IP / modelo, etc.) | `API key disabled` / `Model xxx not allowed for this token` / `Cota diária esgotada` / `IP x.x.x.x not whitelisted` |
| **404** | Modelo não encontrado, temporariamente indisponível ou recurso externo inacessível | `Model not found: xxx`; ou mensagem com `status 404` (ex.: falha ao baixar imagem de entrada) |
| **429** | **Limite de taxa ou teto de tarefas em andamento** | `RPS limit exceeded` / `RPM limit exceeded` / `Saldo muito baixo, muitas tarefas ativas, recarregue` |
| **500** | Erro interno do gateway | `Internal server error` |
| **502** | Upstream indisponível / falha de conexão | `Upstream request failed` ou mensagem original do upstream |
| **504** | Tempo limite excedido / interrupção do gateway | Contém `timeout`, `gateway`, etc. |

> **Confusões comuns**: Saldo insuficiente → **402**; moderação de conteúdo/direitos autorais → **400**; sem permissão de token → **403**; **429** indica apenas RPS/RPM ou bloqueio de tarefas em andamento por saldo baixo.

---

## 3. Solução de Problemas por Cenário

### 400 Bad Request (Formato de Solicitação / Erro de Tipo / Bloqueio de Conteúdo)

* **Causas**: JSON inválido, falta de campos obrigatórios, chamada de modelo de imagem/vídeo no endpoint de chat; ou bloqueio por política de segurança de conteúdo/direitos autorais/sensibilidade no upstream (ex.: `PolicyViolation`).
* **Resolução**: Verifique `model` e o caminho; valide o JSON. Para bloqueios de moderação, ajuste o prompt ou os materiais de referência — **não** é um problema de permissão do token (veja 403 para permissões).

### 401 Unauthorized (Falha na Autenticação)

* **Causas**: Falta de `Authorization`, formato Bearer incorreto ou Chave inexistente.
* **Resolução**: `Authorization: Bearer sk-xxx` (com um único espaço). Tokens desativados/expirados retornam **403**.

### 402 Payment Required (Saldo Insuficiente)

* **Causas**: O saldo disponível é insuficiente para cobrir a pré-dedução ou a cobrança mínima.
* **Resolução**: Faça recarga no Console. Em tarefas assíncronas, **polling GET / cancelamento DELETE** ainda são permitidos quando excedido, enquanto **envios POST** são bloqueados.

### 403 Forbidden (Permissões / Cota do Token)

* **Causas**:
  - Token desativado (`API key disabled`), expirado (`API key expired`)
  - Modelo fora da lista de permissões do token (`Model xxx not allowed for this token`)
  - IP fora da lista de permissões (`IP x.x.x.x not whitelisted`)
  - Cota diária/semanal/mensal/total do token esgotada (ex.: `Cota diária esgotada`)
  - Token dedicado do Centro de Criação invocado fora do ambiente Playground
* **Resolução**: Verifique o interruptor do token, as listas de permissões de modelo/IP e as cotas. Moderação de conteúdo/bloqueio de direitos autorais retorna **400**, não 403.

### 404 Not Found (Modelo ou recurso não encontrado)

* **Causas**: O ID do modelo não existe ou está indisponível no momento; ou uma URL de recurso de entrada (imagem/vídeo) não pode ser baixada (`status 404`).
* **Solução**: Verifique se o ID do modelo corresponde à lista de modelos e se as URLs de imagem/vídeo são acessíveis publicamente.

### 429 Too Many Requests (Limite de Taxa / Limite em Andamento)

* **Causas**: `rps_limit` / `rpm_limit` do token excedido; número máximo de tarefas assíncronas em andamento do mesmo tipo atingido quando o saldo está baixo.
* **Resolução**: Tente novamente com backoff exponencial; recarregue ou reduza tarefas assíncronas simultâneas.

### 500 / 502 / 504 (Erros do Gateway ou do Upstream)

* **502**: HTTP não-2xx do upstream ou falha de conexão; códigos de negócio não padrão são normalizados para 502.
* **504**: Tempo limite de conexão ou geração excedido.
* **500**: Erro temporário do servidor.
* **Solução**: Tente novamente mais tarde e verifique `error_message` nos registros de chamadas.

---

## 4. Observações Especiais para Tarefas Assíncronas

Para vídeo e outras tarefas longas: o HTTP pode ser **200** quando o **envio e o polling** têm sucesso na camada de transporte; verifique `status` no corpo para o sucesso ou falha de negócio:

```json
{
  "id": "video_task_xxx",
  "status": "failed",
  "error": { "message": "Motivo da falha no upstream" }
}
```

Os logs registram o 4xx/5xx inferido em `status_code`, enquanto o próprio endpoint de polling ainda pode retornar 200. Sempre confie em `status` e nos logs.

---

## 5. Rastreamento de Logs e Comportamento de HA

1. **Logs**: Cada solicitação registra `log_id`, `status_code`, `error_message`, latência e cobrança; filtre por data/hora e `log_id` durante a depuração. O código HTTP corresponde a `status_code`.
2. **Status em Processamento**: Após um envio assíncrono bem-sucedido, o log pode mostrar brevemente `status_code=0` (em processamento) e atualizar para o estado terminal assim que o polling concluir.

---

## 6. Notas Específicas por Capacidade (Compartilhadas Entre Páginas de Exemplo)

Os cenários a seguir também ocorrem nos artigos de "Exemplos de Uso Comuns" e são **mantidos centralmente aqui**:

| Capacidade | Sintoma Comum | Código / Explicação |
| :--- | :--- | :--- |
| **Chat** | Contexto muito longo, parâmetros inválidos | O upstream pode repassar um `error` estilo OpenAI; interceptações da plataforma ainda retornam `api_error` + código HTTP |
| **Imagem** | Tipo de modelo incompatível com `/v1/images/generations` | **400**; o mesmo vale para parâmetros inválidos de múltiplas imagens / imagem de referência |
| **Imagem Qwen** | Formato de `size` incorreto, URL de imagem de referência inválida | **400**; `1024x1024` é aceito e convertido automaticamente pelo gateway para `1024*1024` |
| **Vídeo (Assíncrono)** | Envio bem-sucedido, mas polling retorna `status: failed` | Polling HTTP **200**; `status_code` do log é 4xx/5xx, veja a Seção 4 |
| **Vídeo Wan** | Mistura de quadros inicial/final com materiais de referência, ou envio apenas de áudio sem imagem/vídeo | **400** |
| **Vídeo Wan** | Mistura de `files` / `links` com roles de quadro inicial/final | **400** |
| **Vídeo (Bloqueio Síncrono)** | Saldo, limite de taxa, sem canal | **402 / 429 / 404** consistente com a tabela acima |
| **Rotas Nativas** | Erro de digitação no caminho DashScope / Volcengine | **404** ou **400** do upstream; verifique o caminho e o nome do modelo publicado |

