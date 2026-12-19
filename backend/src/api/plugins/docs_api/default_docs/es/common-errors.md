
### 5. Códigos de error comunes y solución de problemas

Los códigos de estado HTTP, el formato del cuerpo de error y la resolución de problemas por escenario se **mantienen de forma centralizada** en una página dedicada para evitar desincronización entre ejemplos.

👉 **[Códigos de error del gateway y solución de problemas]({{error_codes_href}})**

**Referencia rápida** (detalles en la página dedicada):

| Código | Significado |
| :---: | :--- |
| **400** | Parámetros inválidos / moderación de contenido o bloqueo por derechos de autor |
| **402** | Saldo de cuenta insuficiente (**no** 429) |
| **429** | Límite RPS/RPM del token, o demasiadas tareas en curso con saldo bajo |
| **403** | Permisos de token/IP/modelo (saldo → 402; bloqueo de contenido → 400) |
| **200 + `status: failed`** | Fallo de negocio en tareas largas como video asíncrono (habitual durante el sondeo) |

El código de respuesta HTTP coincide con `status_code` en los registros de llamadas de la consola y puede rastrearse mediante `log_id`.

