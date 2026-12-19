# Codex・Claude Code 連携ガイド

AI Agent クライアント（Codex、Claude Code など）向けに、クライアントでのシステムインターフェースのエンドポイントの設定、モデルルーティングプロキシの設定、およびアカウントのクォータ・残高照会の設定方法を詳しく説明します。

---

## 1. Claude Code 連携

### 1. エンドポイントとモデル設定
* **Claude シリーズモデル**：標準の `/v1/messages` エンドポイントの使用に対応しています。設定は下図を参考にしてください：

  ![Claude Code Messages エンドポイント設定](/assets/docs/codex-claude/image1.png)

* **高度なモデル（GPT-5.6 / Grok-4.5 など）**：`/v1/responses` エンドポイントの使用を推奨します。設定は下図を参考にしてください：

  ![Claude Code Responses エンドポイント設定](/assets/docs/codex-claude/image2.png)

  > [!TIP]
  > クライアント設定で「モデル一覧を取得（Fetch Model List）」をクリックすると、呼び出し可能なモデルのドロップダウンメニューが表示されます。

### 2. プロキシとルーティング設定
* モデルチャネルを追加した後、必ずチェックを入れて**プロキシを有効化**してください：

  ![プロキシ有効化設定](/assets/docs/codex-claude/image3.png)

* また、**スマートルーティング**が有効になっているかも確認してください：

  ![ルーティング有効確認](/assets/docs/codex-claude/image4.png)

### 3. 残高・クォータ照会設定
クライアント内でシステムインターフェースのアカウント残高とクォータ消費量をリアルタイムに表示したい場合は、以下のようなエクストラクタ関数を設定できます：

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
        planName: "ユーザーアカウント残高",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "CNY"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "照会に失敗しました"
    };
  }
})
```

---

## 2. Codex 連携

### 1. エンドポイントとモデル設定
* **GPT-5.6 / Grok-4.5 などの次世代大規模モデル**：`/v1/responses` エンドポイントの使用を推奨します。設定は下図を参考にしてください（「モデル一覧を取得」をクリックしてドロップダウンメニューを表示する必要があります）：

  ![Codex Responses エンドポイント設定](/assets/docs/codex-claude/image5.png)

* **汎用モデル（DeepSeek、GLM など）**：標準の `/v1/chat/completions` (Chat) エンドポイントを使用できます。設定は以下のスクリーンショットを参考にしてください：

  ![Codex Chat エンドポイント設定1](/assets/docs/codex-claude/image6.png)

  ![Codex Chat エンドポイント設定2](/assets/docs/codex-claude/image7.png)

> [!WARNING]
> **Claude シリーズモデルの連携に関する注意事項**：
> プラットフォーム上の Claude モデルも Chat エンドポイントに対応していますが、Codex クライアントは Claude と非互換のパラメータを渡す場合があるため、**Codex では Chat エンドポイントで Claude を呼び出さず**、Claude 専用エンドポイントをご利用ください。

### 2. 残高照会設定
Codex クライアントでアカウント残高を照会するエクストラクタスクリプトは以下の通りです：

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
        planName: "ユーザーアカウント残高",
        remaining: response.remain_balance,
        used: response.used_balance,
        total: (response.remain_balance + response.used_balance),
        unit: "USD"
      };
    }
    return {
      isValid: false,
      invalidMessage: response.message || "照会に失敗しました"
    };
  }
})
```

---

## 3. よくある質問とヒント (QA)

### 1. Agent クライアントでプロンプトキャッシュの消費量が高いのはなぜですか？
Codex や Claude Code などの Agent クライアントはリクエスト送信時に、デフォルトで長い System Prompt（システムプロンプト）とツール定義を付与します。そのため、1 回の会話での入出力文字数が少なくても、先頭のプロンプトが大きいために一定の Prompt Token 消費が発生する場合があります。

![Agent システムプロンプトとキャッシュ機構](/assets/docs/codex-claude/image8.png)

### 2. キャッシュヒット条件
Context Caching（コンテキストキャッシュ）は通常、**複数ターンの連続した会話**の後にヒットしてキャッシュ割引が適用されます。単発の独立したリクエストでは通常ヒットしません。
