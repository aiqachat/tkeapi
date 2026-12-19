
### 5. Códigos de Erro Comuns e Solução de Problemas

Códigos de status HTTP, formato do corpo de erro e solução de problemas por cenário são **mantidos centralmente** em uma página dedicada, evitando duplicação ou dessincronização entre exemplos.

👉 **[Códigos de Erro do Gateway e Solução de Problemas]({{error_codes_href}})**

**Referência rápida** (detalhes na página dedicada):

| Código | Significado |
| :---: | :--- |
| **400** | Parâmetros inválidos / moderação de conteúdo ou bloqueio de direitos autorais |
| **402** | Saldo da conta insuficiente (**não** 429) |
| **429** | Limites RPS/RPM do token, ou excesso de tarefas em andamento com saldo baixo |
| **403** | Permissão de token / IP / modelo (para saldo veja 402; para filtro de conteúdo veja 400) |
| **200 + `status: failed`** | Falha de negócio em tarefas longas/vídeo assíncronas (comum durante o polling) |

O código de status HTTP corresponde ao `status_code` nos logs de chamada do console e pode ser rastreado por `log_id`.

