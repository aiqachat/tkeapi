# Guide d’intégration Codex et Claude Code

Pour les clients d’agents IA (tels que Codex, Claude Code, etc.), ce guide explique en détail comment configurer les points de terminaison de l’API système, le routage par proxy des modèles ainsi que l’interrogation du solde et des quotas du compte.

---

## 1. Intégration de Claude Code

### 1. Configuration de l’interface et des modèles
* **Modèles de la série Claude** : prennent en charge le point de terminaison standard `/v1/messages`. Référez-vous à la capture d’écran ci-dessous :

  ![Configuration de l’interface Messages pour Claude Code](/assets/docs/codex-claude/image1.png)

* **Modèles avancés (tels que GPT-5.6 / Grok-4.5)** : il est recommandé d’utiliser le point de terminaison `/v1/responses`. Référez-vous à la capture d’écran ci-dessous :

  ![Configuration de l’interface Responses pour Claude Code](/assets/docs/codex-claude/image2.png)

  > [!TIP]
  > Dans les paramètres du client, cliquez sur « Récupérer la liste des modèles » (Fetch Model List) pour afficher le menu déroulant des modèles utilisables.

### 2. Paramètres de proxy et de routage
* Après avoir ajouté les canaux de modèles, veillez à cocher et **activer le proxy** :

  ![Activer les paramètres de proxy](/assets/docs/codex-claude/image3.png)

* Vérifiez également si le **routage intelligent** est activé :

  ![Vérifier le routage intelligent](/assets/docs/codex-claude/image4.png)

### 3. Configuration de la consultation du solde
Pour afficher en temps réel le solde et la consommation du compte de l’API système dans le client, configurez la fonction d’extraction suivante :

```javascript
({
  request: {
    url: "{{baseUrl}}/v1/balance",
    method: "GET",
    headers: {
      "Authorization": "Bearer {{apiKey}}"
    }
  },
  extractor: function (response) {
    if (response.success) {
      return {
        planName: "Solde du compte utilisateur",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "CNY"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Échec de la requête"
    };
  }
})
```

---

## 2. Intégration de Codex

### 1. Configuration de l’interface et des modèles
* **Modèles de nouvelle génération (GPT-5.6 / Grok-4.5, etc.)** : il est recommandé d’utiliser le point de terminaison `/v1/responses`. Référez-vous à la capture d’écran ci-dessous (cliquez sur « Récupérer la liste des modèles » pour afficher le menu déroulant) :

  ![Configuration Responses pour Codex](/assets/docs/codex-claude/image5.png)

* **Modèles généraux (tels que DeepSeek, GLM, etc.)** : vous pouvez utiliser le point de terminaison standard `/v1/chat/completions` (Chat). Référez-vous aux captures d’écran ci-dessous :

  ![Configuration Chat pour Codex 1](/assets/docs/codex-claude/image6.png)

  ![Configuration Chat pour Codex 2](/assets/docs/codex-claude/image7.png)

> [!WARNING]
> **Remarque importante concernant les modèles de la série Claude** :
> Bien que les modèles Claude sur la plateforme prennent en charge la compatibilité avec l’interface Chat, le client Codex transmet des paramètres incompatibles avec Claude lors de ses appels. Par conséquent, **n’utilisez pas l’interface Chat depuis Codex pour appeler Claude** ; utilisez plutôt le point de terminaison dédié à Claude.

### 2. Configuration de la consultation du solde
Voici le script d’extraction pour consulter le solde du compte dans le client Codex :

```javascript
({
  request: {
    url: "{{baseUrl}}/balance",
    method: "GET",
    headers: {
      "Authorization": "Bearer {{apiKey}}"
    }
  },
  extractor: function (response) {
    if (response.success) {
      return {
        planName: "Solde du compte utilisateur",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "USD"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "Échec de la requête"
    };
  }
})
```

---

## 3. Foire aux questions (FAQ)

### 1. Pourquoi la consommation du cache de prompt est-elle relativement élevée sur les clients Agent ?
Lorsqu’ils envoient des requêtes, les clients Agent tels que Codex et Claude Code incluent par défaut de longs System Prompts et des définitions d’outils. Ainsi, même avec peu d’entrées/sorties par tour, ce préfixe initial volumineux peut générer une consommation notable de jetons de prompt.

![Invite système de l’Agent et mécanisme de cache](/assets/docs/codex-claude/image8.png)

### 2. Conditions de déclenchement du cache de contexte
Le Context Caching (mise en cache du contexte) ne s’active généralement qu’après **plusieurs tours de conversation consécutifs** pour vous faire bénéficier des remises de cache ; une requête isolée en un seul tour ne déclenche généralement pas de correspondance de cache.
