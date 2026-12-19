# Início Rápido e Guia de Autenticação

Bem-vindo ao Gateway de API Unificado. Use a Base URL e a Chave de API abaixo para chamar os modelos.

### 1. URL Base de Chamada (Base URL)
O endereço base unificado da API é:
```bash
https://{{domain}}
```

### 2. Métodos de Autenticação Segura
O gateway realiza verificações rigorosas de permissão em todos os endpoints da API. Você pode incluir sua "Chave de API (Token)" nas solicitações usando qualquer um dos métodos a seguir:

1. **Cabeçalho Authorization Padrão (Recomendado)**
   Adicione um Bearer token padrão nos cabeçalhos da solicitação HTTP:
   ```http
   Authorization: Bearer sk-your_token_string_here
   ```

2. **Cabeçalho Compatível com Protocolo Google**
   Se o seu cliente utilizar o protocolo nativo do Google, você poderá usar o cabeçalho oficial de API Key:
   ```http
   X-Goog-Api-Key: sk-your_token_string_here
   ```

3. **Parâmetro de Consulta na URL**
   Em alguns ambientes restritos ou que suportam apenas solicitações GET/POST simples, você também pode anexar a chave diretamente como parâmetro de consulta na URL:
   ```bash
   https://{{domain}}/v1/chat/completions?key=sk-your_token_string_here
   ```

> [!IMPORTANT]
> Sua Chave de API (Token) é a credencial de consumo da sua conta; mantenha-a segura e nunca a insira em texto simples no código de clientes públicos (como HTML/JS de frontend). Recomenda-se encaminhar por meio de um serviço backend ou armazená-la em variáveis de ambiente.