# Inicio rápido y guía de autenticación de la API

Bienvenido al Gateway de API unificado. Utiliza la Base URL y la clave API indicadas a continuación para llamar a los modelos.

### 1. Dirección base de llamada (Base URL)
La dirección base unificada de la API es:
```bash
https://{{domain}}
```

### 2. Métodos de autenticación segura
El gateway realiza comprobaciones estrictas de permisos en todos los endpoints de la API. Puedes incluir tu «Clave API (Token)» en las solicitudes mediante cualquiera de los siguientes métodos:

1. **Encabezado estándar Authorization (Recomendado)**
   Agrega el token Bearer estándar en el encabezado de la solicitud HTTP:
   ```http
   Authorization: Bearer sk-your_token_string_here
   ```

2. **Encabezado compatible con el protocolo de Google**
   Si tu aplicación cliente adopta el protocolo nativo de Google, puedes usar el encabezado oficial de API Key:
   ```http
   X-Goog-Api-Key: sk-your_token_string_here
   ```

3. **Paso de parámetro en URL**
   En algunos entornos restringidos o donde solo se admiten solicitudes GET/POST simples, también puedes adjuntar la clave directamente como parámetro de consulta en la URL:
   ```bash
   https://{{domain}}/v1/chat/completions?key=sk-your_token_string_here
   ```

> [!IMPORTANT]
> La clave API (Token) es la credencial de consumo de tu cuenta; guárdala de forma segura y nunca la incrustes en texto plano en clientes públicos (como HTML/JS del frontend). Se recomienda reenviar las solicitudes mediante un servicio backend o almacenarla en variables de entorno.