# Códigos de error del gateway y solución de problemas

Al invocar modelos de lenguaje a través del gateway de API, una respuesta fallida consta de un **código de estado HTTP** + un **cuerpo de error JSON**. El código HTTP externo **coincide** con `status_code` en los «Registros de llamadas» de la consola, lo que facilita el rastreo por `log_id`.

---

## 1. Formato unificado de respuesta de error

### Intercepción local de la plataforma (autenticación, saldo, límite de frecuencia, etc.)

```json
{
  "error": {
    "message": "Saldo de cuenta insuficiente (inferior a 0.5 CNY)",
    "type": "api_error",
    "code": "402"
  }
}
```

| Campo | Descripción |
| :--- | :--- |
| `error.message` | Motivo del fallo (los errores del upstream enmascaran dominios URL y claves `sk-`) |
| `error.type` | `api_error` en intercepciones de la plataforma |
| `error.code` | **Cadena del código de estado HTTP** (p. ej., `"402"`), no un código semántico de OpenAI |

### Transferencia directa desde el upstream (Pass-Through)

Cuando el upstream devuelve un JSON válido, el cuerpo del error puede **reenviarse tal cual** (incluidos `type` / `code` específicos del proveedor), mientras el código de estado HTTP sigue alineado con `status_code` en los registros.

---

## 2. Referencia rápida de códigos de estado

| HTTP | Significado | `message` típico |
| :---: | :--- | :--- |
| **400** | Parámetros inválidos, incompatibilidad de tipo de modelo, **moderación de contenido / bloqueo por derechos de autor** | Error de parámetro; `PolicyViolation` / `OutputVideoSensitiveContentDetected` / restricción de derechos de autor |
| **401** | Fallo de autenticación | `Missing Authorization Header` / `Invalid Bearer Token Format` / `Invalid API Key` |
| **402** | **Saldo disponible en cuenta insuficiente** | `Saldo de cuenta insuficiente…` / `Saldo insuficiente` |
| **403** | Permisos insuficientes (token / IP / lista blanca de modelos, etc.) | `API key disabled` / `Model xxx not allowed for this token` / `Cuota diaria agotada` / `IP x.x.x.x not whitelisted` |
| **404** | Modelo no encontrado, temporalmente no disponible o recurso externo inaccesible | `Model not found: xxx`; o mensaje con `status 404` (p. ej., fallo al descargar la imagen de entrada) |
| **429** | **Límite de frecuencia o tope de tareas en curso** | `RPS limit exceeded` / `RPM limit exceeded` / `Saldo demasiado bajo, demasiadas tareas activas, recargue su cuenta` |
| **500** | Error interno del gateway | `Internal server error` |
| **502** | Upstream no disponible / fallo de conexión | `Upstream request failed` o mensaje original del upstream |
| **504** | Tiempo de espera agotado / interrupción del gateway | Contiene `timeout`, `gateway`, etc. |

> **Confusiones frecuentes**: Saldo insuficiente → **402**; moderación de contenido/derechos de autor → **400**; sin permiso de token → **403**; **429** solo indica RPS/RPM o restricción de tareas en curso por saldo bajo.

---

## 3. Solución de problemas por escenario

### 400 Bad Request (formato de solicitud / error de tipo / bloqueo de contenido)

* **Causas**: JSON inválido, falta de campos obligatorios, llamada a un modelo de imagen/video en el endpoint de chat; o bloqueo por políticas de seguridad de contenido/derechos de autor/sensibilidad del upstream (p. ej., `PolicyViolation`).
* **Resolución**: Verifica `model` y la ruta del endpoint; valida el JSON. Para bloqueos de moderación de contenido, ajusta el prompt o los materiales de referencia—**no** es un problema de permisos del token (para permisos, consulta 403).

### 401 Unauthorized (fallo de autenticación)

* **Causas**: Falta el encabezado `Authorization`, formato Bearer incorrecto o clave inexistente.
* **Resolución**: `Authorization: Bearer sk-xxx` (con un solo espacio). Los tokens deshabilitados o expirados devuelven **403**.

### 402 Payment Required (saldo insuficiente)

* **Causas**: El saldo disponible no alcanza para cubrir la retención previa o el consumo mínimo.
* **Resolución**: Recarga saldo en la consola. El **sondeo GET / cancelación DELETE** de tareas asíncronas sigue permitiéndose cuando hay exceso, mientras que los **envíos POST** quedan bloqueados.

### 403 Forbidden (permisos / cuota de token)

* **Causas**:
  - Token deshabilitado (`API key disabled`), expirado (`API key expired`)
  - El modelo no está en la lista blanca del token (`Model xxx not allowed for this token`)
  - La IP no está en la lista blanca (`IP x.x.x.x not whitelisted`)
  - Cuota diaria/semanal/mensual/total del token agotada (p. ej., `Cuota diaria agotada`)
  - Token exclusivo del Centro de Creación invocado fuera del entorno Playground
* **Resolución**: Revisa el interruptor del token, las listas blancas de modelos/IP y las cuotas. Los bloqueos por moderación de contenido o derechos de autor devuelven **400**, no 403.

### 404 Not Found (Modelo o recurso no encontrado)

* **Causas**: El ID del modelo no existe o no está disponible actualmente; o una URL de recurso de entrada (imagen/video) no se puede descargar (`status 404`).
* **Solución**: Verifica que el ID del modelo coincida con la lista de modelos y comprueba que las URLs de imagen/video sean accesibles públicamente.

### 429 Too Many Requests (límite de frecuencia / límite en curso)

* **Causas**: Se superó `rps_limit` / `rpm_limit` del token; se alcanzó el límite máximo de tareas asíncronas concurrentes del mismo tipo cuando el saldo es bajo.
* **Resolución**: Reintenta con retroceso exponencial; recarga saldo o reduce las tareas asíncronas concurrentes.

### 500 / 502 / 504 (errores del gateway o del upstream)

* **502**: HTTP del upstream distinto de 2xx o fallo de conexión; los códigos de estado de negocio no estándar se normalizan a 502.
* **504**: Tiempo de espera agotado en la conexión o en la generación.
* **500**: Error temporal del servidor.
* **Solución**: Reintenta más tarde y revisa `error_message` en los registros de llamadas.

---

## 4. Notas especiales sobre tareas asíncronas

Para video y otras tareas largas: cuando **el envío y el sondeo** tienen éxito a nivel de transporte, el HTTP puede ser **200**; consulta `status` en el cuerpo para conocer el éxito o fallo de negocio:

```json
{
  "id": "video_task_xxx",
  "status": "failed",
  "error": { "message": "Motivo del fallo del upstream" }
}
```

Los registros anotan el código 4xx/5xx inferido en `status_code`, mientras que el propio endpoint de sondeo puede seguir devolviendo 200. Toma siempre como referencia `status` y los registros.

---

## 5. Rastreo de registros y comportamiento HA

1. **Registros**: Cada solicitud registra `log_id`, `status_code`, `error_message`, latencia y facturación; al investigar fallos, filtra por fecha/hora y `log_id`. El código HTTP coincide con `status_code`.
2. **Estado en procesamiento**: Tras un envío asíncrono exitoso, el registro puede mostrar brevemente `status_code=0` (en procesamiento) y actualizarse al estado terminal una vez completado el sondeo.

---

## 6. Notas adicionales por capacidad (compartidas entre páginas de ejemplo)

Los siguientes escenarios también aparecen en los documentos de «Ejemplos de uso comunes» y se **mantienen de forma centralizada aquí**:

| Capacidad | Síntoma común | Código / Explicación |
| :--- | :--- | :--- |
| **Chat** | Contexto demasiado largo, parámetros inválidos | El upstream puede reenviar directamente un `error` estilo OpenAI; las intercepciones de la plataforma siguen devolviendo `api_error` + código HTTP |
| **Imagen** | El tipo de modelo no coincide con `/v1/images/generations` | **400**; lo mismo aplica a parámetros inválidos de múltiples imágenes / imágenes de referencia |
| **Imagen Qwen** | Formato de `size` incorrecto, URL de imagen de referencia inválida | **400**; se acepta `1024x1024` y el gateway lo convierte automáticamente a `1024*1024` |
| **Video (asíncrono)** | El envío tiene éxito pero el sondeo devuelve `status: failed` | HTTP de sondeo **200**; `status_code` del registro es 4xx/5xx, consulta la Sección 4 |
| **Video Wan** | Mezcla de fotogramas inicial/final con materiales de referencia, o solo audio sin imagen/video | **400** |
| **Video Wan** | Mezcla de `files` / `links` con roles de fotograma inicial/final | **400** |
| **Video (bloqueo síncrono)** | Saldo, límite de frecuencia, sin canal | **402 / 429 / 404** coherentes con la tabla anterior |
| **Rutas nativas** | Ruta de DashScope / Volcengine mal escrita | **404** o **400** del upstream; verifica la ruta y el nombre publicado del modelo |

