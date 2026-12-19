# Démarrage rapide et guide d’authentification

Bienvenue sur la passerelle API unifiée. Utilisez l’URL de base et la clé API ci-dessous pour appeler les modèles.

### 1. Adresse d’appel de base (Base URL)
L’URL de base unifiée de l’API est :
```bash
https://{{domain}}
```

### 2. Méthodes d’authentification sécurisée
La passerelle applique des contrôles d’autorisation stricts sur tous les points de terminaison API. Vous pouvez joindre votre « Clé API (Jeton) » à vos requêtes par l’une des méthodes suivantes :

1. **En-tête Authorization standard (Recommandé)**
   Ajoutez un jeton Bearer standard dans l’en-tête de la requête HTTP :
   ```http
   Authorization: Bearer sk-your_token_string_here
   ```

2. **En-tête compatible avec le protocole Google**
   Si votre application cliente utilise le protocole natif Google, vous pouvez utiliser l’en-tête officiel de clé API :
   ```http
   X-Goog-Api-Key: sk-your_token_string_here
   ```

3. **Transmission via paramètre d’URL**
   Dans certains environnements restreints ou ne prenant en charge que de simples requêtes GET/POST, vous pouvez également ajouter directement la clé dans les paramètres de requête de l’URL :
   ```bash
   https://{{domain}}/v1/chat/completions?key=sk-your_token_string_here
   ```

> [!IMPORTANT]
> Votre clé API (Jeton) constitue l’identifiant d’accès et de facturation de votre compte. Conservez-la en lieu sûr et ne l’inscrivez jamais en clair dans du code client public (tel que du HTML/JS frontend). Il est recommandé de relayer les requêtes via un service backend ou de la stocker dans des variables d’environnement.