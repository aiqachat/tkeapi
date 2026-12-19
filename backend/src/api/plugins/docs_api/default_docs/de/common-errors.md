
### 5. Häufige Fehlercodes & Fehlerbehebung

HTTP-Statuscodes, Fehlerbody-Formate und szenariobasierte Fehlerbehebung werden **zentral auf einer eigenen Seite gepflegt**, damit sie nicht redundant oder veraltet neben den Aufrufbeispielen stehen.

👉 **[Häufige Gateway-Fehlercodes & Fehlerbehebung]({{error_codes_href}})**

**Kurzreferenz** (Details auf der Sonderseite):

| Code | Bedeutung |
| :---: | :--- |
| **400** | Ungültige Parameter / Inhaltsmoderation oder Urheberrechtssperre |
| **402** | Unzureichendes Kontoguthaben (**nicht** 429) |
| **429** | Token-RPS/RPM-Ratenlimit oder zu viele laufende Aufgaben bei niedrigem Guthaben |
| **403** | Token-/IP-/Modellberechtigung (Guthaben siehe 402; Inhaltsfilter siehe 400) |
| **200 + `status: failed`** | Fachlicher Fehler bei asynchronen Langläufer-Aufgaben wie Video (häufig beim Polling) |

Der HTTP-Statuscode stimmt mit `status_code` in den Konsolen-Aufrufprotokollen überein und lässt sich anhand von `log_id` nachverfolgen.

