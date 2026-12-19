
### 5. Codes d’erreur courants et dépannage

Les codes d’état HTTP, le format du corps d’erreur et le dépannage par scénario sont **centralisés sur une page dédiée**, afin d’éviter toute duplication ou désynchronisation avec chaque exemple d’appel.

👉 **[Codes d’erreur courants de la passerelle et dépannage]({{error_codes_href}})**

**Aide-mémoire** (détails sur la page dédiée) :

| Code | Signification |
| :---: | :--- |
| **400** | Paramètres invalides / modération de contenu ou blocage pour droits d’auteur |
| **402** | Solde du compte insuffisant (**et non** 429) |
| **429** | Limitation RPS/RPM ou plafond de tâches en cours (solde faible) |
| **403** | Permission de jeton / IP / modèle (solde → 402 ; filtrage de contenu → 400) |
| **200 + `status: failed`** | Échec métier d’une tâche longue asynchrone (vidéo, etc.) lors de l’interrogation |

Le code de réponse HTTP correspond au `status_code` des journaux d’appels de la console et peut être retracé via `log_id`.

