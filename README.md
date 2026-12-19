# echo-penguin

Linux（Wayland / GNOME 等）向けの超軽量ネイティブ **リアルタイム字幕・複数言語同時翻訳・文字起こし・要約** デスクトップアプリ（Rust + GTK4 / Libadwaita）です。  
GPU 非搭載のノート PC でも軽く動作し（WebView 不使用・待機時 CPU ほぼ 0%）、**最安・無料枠優先** で API コストとトークン消費を厳格に制限できます。

## 主な特徴

- **純ネイティブ & 軽量**: Rust + GTK4 / Libadwaita（`reqwest` は `rustls-tls` 採用で OpenSSL バージョン依存なし）
- **マイク + PC 内部音声の同時キャプチャ & 0 トークン話者分離**:
  - PipeWire / PulseAudio の `@DEFAULT_SOURCE@` と `@DEFAULT_MONITOR@` を独立スレッドで取得し、追加 LLM なしで「自分 / 相手」を判定
- **字幕ビュー & 独立フローティング字幕ウィンドウ**:
  - Otter 風の文字起こし＋要約ワークスペースに加え、高コントラストな大型字幕ビューと、画面端へ置けるコンパクト字幕ウィンドウ（標準 / 大 / 特大）を搭載
- **複数言語の同時リアルタイム翻訳**:
  - **Azure AI Translator（旧 Bing 翻訳）F0**: 月 **200 万文字まで無料**。1 回の HTTP リクエストで複数言語に同時翻訳し、**LLM トークン消費 0**
  - **LLM 一括 JSON 翻訳**: 直前 1 行（最大 120 文字）のみを参照する O(1) 省トークン設計
- **主要モデル全対応 & 最安プリセット**:
  - STT: `Groq Whisper`（`whisper-large-v3-turbo` 約 $0.04/h）、`Azure AI Speech`（旧 Bing 音声・F0 月 **5 時間無料**）、`OpenAI`（`gpt-4o-mini-transcribe`）、`Deepgram`（`nova-3` / `nova-2`）、`Gemini Audio`、ローカル `whisper.cpp` 互換 API
  - LLM（要約・翻訳）: `Google Gemini`、`OpenAI`、`Anthropic Claude`、`Groq`、OpenAI 互換（OpenRouter / DeepSeek / Qwen / Ollama 等）
- **Groq 10 秒最低課金への最適化**:
  - VAD（無音除去）により無音時は API 課金 $0。さらに「最安バッチ」モードでは発話チャンクを約 9.5〜12 秒までまとめ、Groq の 10 秒最低課金ペナルティを回避
- **トークン・コスト・無料枠のハード上限**:
  - 1 セッション上限トークン、月間上限トークン、月間概算コスト（USD）、要約入力上限トークン、**Azure F0 保護ガード**（Speech 4 時間 50 分/月・Translator 195 万文字/月で自動停止）
  - 実績は `~/.local/share/echo-penguin/usage.json` に月別（`YYYY-MM`）で永続化
- **ローカル & Google Drive 保存**:
  - 録音中のクラッシュ対策として `segments.jsonl` を逐次追記
  - 保存時に以下を出力: `subtitles.orig.{srt,vtt}`, `subtitles.<lang>.{srt,vtt}`, `subtitles.bilingual.{srt,vtt}`, `transcript.md`, `transcript.json`, `summary.md`（任意で `audio.wav`）
  - `rclone copy` による Google Drive 同期（トークン失効 `invalid_grant` 時は `rclone config reconnect gdrive:` の案内を表示）

## コスト・無料枠のおすすめ構成

| プリセット | 音声認識 (STT) | 複数言語同時翻訳 | 要約用 LLM | 目安コスト |
| :--- | :--- | :--- | :--- | :--- |
| **月100時間・最安** | Groq `whisper-large-v3-turbo`（10秒バッチ） | Azure Translator F0 → 超過時 LLM 自動リレー | Gemini 2.5 Flash-Lite | **約 $2.80〜$4.50 / 月** |
| **無料枠優先** | Azure AI Speech (F0) → 超過時 Groq 等へ自動リレー | Azure AI Translator (F0) → 超過時 LLM 自動リレー | Gemini 2.5 Flash-Lite | **$0**（Speech 月5h・Translator 月200万文字まで） |
| **最安実用** | Groq `whisper-large-v3-turbo`（10秒バッチ） | Azure AI Translator (F0) | Gemini 2.5 Flash-Lite | **約 $0.04 / 時間** |
| **OpenAI 統一** | `gpt-4o-mini-transcribe` | LLM 一括 JSON (`gpt-4.1-nano`) | `gpt-4.1-nano` | **約 $0.18 / 時間** |
| **ローカル完全無料** | `whisper.cpp` server | Ollama (`llama3.2` 等) | Ollama | **$0** |

## 月 100 時間（6,000 分）使う場合のコスパ比較と推奨設定

Otter.ai Business（6,000 分上限・多言語同時翻訳なし）は **$30 / 月** です。`echo-penguin` では VAD 無音除去＋Groq 10 秒バッチ＋Azure F0 無料枠からの自動リレーにより、同じ 100 時間でも大幅に安く運用できます。

| 構成 | STT (100h) | 多言語同時翻訳 + 100回要約 | 月額目安 | 評価 |
| :--- | :--- | :--- | :--- | :--- |
| **1位: 月100時間・最安** (`Groq Turbo` + `Azure翻訳 F0` → `Gemini Flash-Lite` 自動リレー) | 約 $2.80〜$4.00 | 翻訳 $0〜$0.40 + 要約 約 $0.08 | **約 $2.80〜$4.50 / 月** | 精度・速度・価格のバランス最強 |
| **2位: Gemini 2.5 Flash-Lite 一本化** | 約 $2.50〜$3.50（AI Studio 無料枠除く） | 約 $0.10〜$0.70 | **約 $2.60〜$4.20 / 月** | API キー 1 個だけで完結（最シンプル） |
| **3位: OpenAI 統一** (`gpt-4o-mini-transcribe` + `gpt-4.1-nano`) | 約 $12〜$18 | 約 $0.50〜$1.00 | **約 $13〜$19 / 月** | 安定重視向け（Groq より割高） |
| **4位: ローカル完全無料** (`whisper.cpp` + `Ollama`) | $0 | $0 | **$0** | GPU 非搭載 PC では遅延が大きめ |
| 参考: **Otter.ai Business** | 6,000 分上限 | 多言語同時翻訳なし | **$30 / 月** | 約 7〜10 倍のコスト |

> **Azure 無料枠（旧 Bing）の自動リレーについて**  
> 昔の Bing Speech / Bing Translator API は現在 **Azure AI Speech** / **Azure AI Translator** に統合されており、**F0（Free）プラン** で Speech **月 5 時間無料**・Translator **月 200 万文字無料** が使えます。有料 S0/S1 に課金されると割高（Speech `$1.00/h`、Translator `$10/100万文字`）になるため、`v0.2.0` では F0 保護ガード到達時に自動で Groq / LLM 一括翻訳へリレーする仕組みを既定で有効にしています。

## ビルドと起動

### リリースバイナリの導入（Linux x86_64）

[GitHub Releases](https://github.com/hjosugi/echo-penguin/releases) から `echo-penguin-v*-x86_64-unknown-linux-gnu.tar.gz` を展開し、バイナリを `~/.local/bin/`、デスクトップエントリを `~/.local/share/applications/` に配置するとアプリ一覧から起動できます。

```sh
tar -xzf echo-penguin-v0.2.0-x86_64-unknown-linux-gnu.tar.gz
install -Dm755 echo-penguin-v0.2.0-x86_64-unknown-linux-gnu/echo-penguin ~/.local/bin/echo-penguin
install -Dm644 echo-penguin-v0.2.0-x86_64-unknown-linux-gnu/io.github.hjosugi.echo-penguin.desktop ~/.local/share/applications/io.github.hjosugi.echo-penguin.desktop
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
`GROQ_API_KEY`, `GEMINI_API_KEY`, `OPENAI_API_KEY`, `ANTHROPIC_API_KEY`, `DEEPGRAM_API_KEY`, `AZURE_SPEECH_KEY`, `AZURE_SPEECH_REGION`, `AZURE_TRANSLATOR_KEY`, `AZURE_TRANSLATOR_REGION`。

## Google Drive 同期（rclone）

事前に `rclone` でリモート（既定名 `gdrive`）を設定しておきます。トークン失効時（OAuth Testing モードでは 7 日で失効）は以下で再認証できます。

```sh
rclone config reconnect gdrive:
```

## ライセンス

MIT
