# echo-penguin

Linux（Wayland / GNOME 等）向けの超軽量ネイティブ **リアルタイム字幕・複数言語同時翻訳・文字起こし・要約** デスクトップアプリ（Rust + GTK4 / Libadwaita）です。  
GPU 非搭載のノート PC でも軽く動作し（バイナリ約 4.9 MB・WebView 不使用・待機時ポーリングなし）、**無料枠ウォーターフォール自動リレー** と **商用最安 API** の両方で月 100 時間規模の運用を最小コストに抑えられます。

## 主な特徴

- **純ネイティブ & 軽量**: Rust + GTK4 / Libadwaita（`reqwest` は `rustls-tls` 採用で OpenSSL バージョン依存なし）
- **マイク + PC 内部音声の同時キャプチャ & 0 トークン話者分離**:
  - PipeWire / PulseAudio の `@DEFAULT_SOURCE@` と `@DEFAULT_MONITOR@` を独立スレッドで取得し、追加 LLM なしで「自分 / 相手」を判定
- **字幕ビュー & 独立フローティング字幕ウィンドウ**:
  - 文字起こし＋要約ワークスペースに加え、高コントラストな大型字幕ビューと、画面端へ置けるコンパクト字幕ウィンドウ（標準 / 大 / 特大）を搭載
- **HTTP 429 / 無料枠上限 ウォーターフォール自動リレー（v0.3.0）**:
  - 複数の API キーを登録しておくと、上限到達や `429 Too Many Requests` / `402` 発生時に自動で「**無料枠 → 商用最安**」の順に切り替えて字幕・翻訳を止めません
- **複数言語の同時リアルタイム翻訳**:
  - **Azure AI Translator（旧 Bing 翻訳）F0**: 月 **200 万文字まで継続無料**。1 リクエストで複数言語に同時翻訳（LLM トークン消費 0）
  - **LLM 一括 JSON 翻訳**: 直前 1 行（最大 120 文字）のみを参照する O(1) 省トークン設計
- **主要プロバイダ全対応**:
  - STT: `Cloudflare Workers AI`、`DeepInfra`、`NVIDIA NIM`、`SiliconFlow`、`Groq`、`Fireworks AI`、`Azure AI Speech (F0)`、`Google Gemini Audio`、`Mistral Voxtral`、`OpenAI Audio`、`Deepgram`、ローカル `whisper.cpp`
  - LLM（翻訳・要約）: `NVIDIA NIM`、`Google Gemini`、`DeepInfra`、`SiliconFlow`、`SambaNova`、`Cerebras`、`OpenRouter`、`Cloudflare Workers AI`、`Groq`、`Mistral`、`OpenAI`、`Anthropic Claude`、OpenAI 互換（Ollama 等）
- **トークン・コスト・無料枠のハード上限**:
  - 1 セッション上限トークン、月間上限トークン、月間概算 USD、要約入力上限、無料枠保護ガード（Cloudflare `205分/日`・Azure Speech `4時間50分/月`・Translator `195万文字/月`）
- **ローカル & Google Drive (`rclone`) 保存**:
  - `subtitles.orig.{srt,vtt}`, `subtitles.<lang>.{srt,vtt}`, `subtitles.bilingual.{srt,vtt}`, `transcript.md`, `transcript.json`, `summary.md`（任意で `audio.wav`）
  - `rclone copy` 同期（`invalid_grant` 失効時は `rclone config reconnect gdrive:` を案内）

## 月 100 時間（6,000 分）徹底リサーチ比較（2026年12月時点）

Otter.ai Business（6,000 分上限・多言語同時翻訳なし）は **$30 / 月** です。VAD で無音（約 30%）を除いた実発話 **70 時間/月**（連続発話 100 時間）を基準とした比較は以下の通りです。

| 順位・構成 | 音声認識 (STT) | 多言語翻訳 + 100回要約 | 月額目安 | 用途・注意点 |
| :--- | :--- | :--- | :--- | :--- |
| **完全 $0 リレー（個人・開発向け）** | Cloudflare Workers AI `whisper-large-v3-turbo`（**毎日 10,000 Neurons ≈ 約 3.5h 無料**）→ 429時 NVIDIA NIM (`parakeet-tdt_ctc-0.6b-ja`) / SiliconFlow (`SenseVoiceSmall` 常時無料) | Azure Translator F0（月200万文字無料）→ 上限時 NVIDIA NIM `llama-3.3-70b-instruct`（~40 RPM 無料） / OpenRouter `:free` / SiliconFlow | **$0.00 / 月** | 規約上プロトタイピング・個人開発向け（学習利用可否に注意） |
| **商用最安（業務利用OK）** | **DeepInfra** `openai/whisper-large-v3-turbo`（**$0.00020/分 = $0.012/h**・10秒丸めなし） | Azure Translator F0 → 超過時 Gemini 2.5 Flash-Lite / DeepInfra Qwen2.5 | **約 $0.90〜$1.70 / 月** | 商用利用・リアルタイム低遅延・価格すべて最強（Otter の約 1/20） |
| **NVIDIA NIM 無料枠特化** | NVIDIA NIM `parakeet-tdt_ctc-0.6b-ja`（高速 FastConformer 日本語） | NVIDIA NIM `meta/llama-3.3-70b-instruct`（~40 RPM 無料） | **$0.00 / 月** | キー 1 個で高速 ASR + LLM（開発者無料枠） |
| **Groq 実用構成** | Groq `whisper-large-v3-turbo`（$0.04/h・10秒最低課金 → 最安バッチ必須） | Azure Translator F0 → Gemini 2.5 Flash-Lite | **約 $2.80〜$4.50 / 月** | 爆速だが DeepInfra の約 3.3 倍 |
| **Gemini 一本化** | Gemini 2.5 Flash-Lite Audio | Gemini 2.5 Flash-Lite | **約 $2.60〜$4.20 / 月** | キー 1 個で完結（AI Studio 無料枠はデータ学習に注意） |
| **OpenAI 統一** | `gpt-4o-mini-transcribe`（約 $0.003/分） | `gpt-4.1-nano` | **約 $13〜$19 / 月** | 安定重視だが割高 |
| **ローカル完全無料** | `whisper.cpp` server | Ollama | **$0.00 / 月** | GPU 非搭載 PC では遅延が大きめ |
| 参考: **Otter.ai Business** | 6,000 分上限 | 多言語同時翻訳なし | **$30 / 月** | — |

### 落とし穴メモ（リサーチ結果）
- **DeepL API Free は現在「月 50 万文字リセット」ではなく「1 回きり合計 100 万文字」** に移行しているため、継続的に毎月 **200 万文字無料** でリセットされる **Azure AI Translator (旧 Bing 翻訳) F0** の方が月 100 時間運用では圧倒的に有利です。
- **Groq Whisper** は 1 リクエスト最低 10 秒課金があるため、`最安バッチ` モードで発話を連結しないと割高になります。**DeepInfra / Cloudflare / Fireworks** は実秒数ベースのため `リアルタイム優先` の低遅延送信でも無駄な課金が発生しません。

## ビルドと起動

### リリースバイナリの導入（Linux x86_64）

[GitHub Releases](https://github.com/hjosugi/echo-penguin/releases) から `echo-penguin-v*-x86_64-unknown-linux-gnu.tar.gz` を展開し、バイナリを `~/.local/bin/`、デスクトップエントリを `~/.local/share/applications/` に配置するとアプリ一覧から起動できます。

```sh
tar -xzf echo-penguin-v0.3.0-x86_64-unknown-linux-gnu.tar.gz
install -Dm755 echo-penguin-v0.3.0-x86_64-unknown-linux-gnu/echo-penguin ~/.local/bin/echo-penguin
install -Dm644 echo-penguin-v0.3.0-x86_64-unknown-linux-gnu/io.github.hjosugi.echo-penguin.desktop ~/.local/share/applications/io.github.hjosugi.echo-penguin.desktop
```

### ソースからビルド

必要なシステムライブラリ（Arch / CachyOS の例）: `gtk4`, `libadwaita`, `libpulse`, `pipewire-pulse`, `rclone`（Google Drive 同期時）。

```sh
cargo build --release --offline
./target/release/echo-penguin --self-test   # 環境・デバイス・rclone 診断
./target/release/echo-penguin --demo        # [見本] データで字幕・UI を確認（API課金なし）
./target/release/echo-penguin               # 通常起動
```

設定ファイルは `~/.config/echo-penguin/config.toml`（権限 `0600`）に保存されます。空欄の API キーは環境変数からも読み込みます:
`CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID`, `NVIDIA_API_KEY`, `DEEPINFRA_API_KEY`, `SILICONFLOW_API_KEY`, `GROQ_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY`, `SAMBANOVA_API_KEY`, `CEREBRAS_API_KEY`, `FIREWORKS_API_KEY`, `MISTRAL_API_KEY`, `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `DEEPGRAM_API_KEY`, `AZURE_SPEECH_KEY`, `AZURE_SPEECH_REGION`, `AZURE_TRANSLATOR_KEY`, `AZURE_TRANSLATOR_REGION`。

## Google Drive 同期（rclone）

事前に `rclone` でリモート（既定名 `gdrive`）を設定しておきます。トークン失効時は以下で再認証できます。

```sh
rclone config reconnect gdrive:
```

## ライセンス

MIT
