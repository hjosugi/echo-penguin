use crate::audio::discover_devices;
use crate::config::AppConfig;
use crate::models::{
    CapAction, CaptureSourceMode, ChunkMode, CostPreset, LlmKind, SttKind, TranslateKind,
    COMMON_LANGS,
};
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Button, CheckButton, DropDown, Entry, FlowBox, Grid, Label, Orientation,
    PasswordEntry, ScrolledWindow, SpinButton, StringList,
};
use std::cell::RefCell;
use std::rc::Rc;

pub fn build_settings_page(
    config: Rc<RefCell<AppConfig>>,
    on_saved: Rc<dyn Fn(AppConfig, String)>,
) -> ScrolledWindow {
    let scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .hexpand(true)
        .build();

    let outer = GtkBox::new(Orientation::Vertical, 16);
    outer.set_margin_start(18);
    outer.set_margin_end(18);
    outer.set_margin_top(16);
    outer.set_margin_bottom(24);

    let cfg0 = config.borrow().clone();
    let devices = discover_devices();

    // --- Section 1: One-click Cost Presets ---
    let preset_sec = section_box("コスト・無料枠プリセット");
    let preset_desc = body_note("用途に合わせて最安構成を一括適用できます。適用後に API キーを入力して「設定を保存」を押してください。");
    preset_sec.append(&preset_desc);

    let preset_flow = FlowBox::new();
    preset_flow.set_selection_mode(gtk4::SelectionMode::None);
    preset_flow.set_column_spacing(8);
    preset_flow.set_row_spacing(8);

    let btn_free_100h = Button::with_label("月100時間・完全無料リレー ($0)");
    let btn_di_100h = Button::with_label("月100時間・商用最安 DeepInfra (約$0.9/月)");
    let btn_nvidia = Button::with_label("NVIDIA NIM 無料枠 ($0)");
    let btn_groq_100h = Button::with_label("月100時間・Groq (約$3〜$4.5/月)");
    let btn_openai = Button::with_label("OpenAI 統一（mini-transcribe + nano）");
    let btn_local = Button::with_label("ローカル完全無料（whisper.cpp + Ollama）");
    preset_flow.insert(&btn_free_100h, -1);
    preset_flow.insert(&btn_di_100h, -1);
    preset_flow.insert(&btn_nvidia, -1);
    preset_flow.insert(&btn_groq_100h, -1);
    preset_flow.insert(&btn_openai, -1);
    preset_flow.insert(&btn_local, -1);
    preset_sec.append(&preset_flow);
    outer.append(&preset_sec);

    // --- Section 2: Audio Capture ---
    let audio_sec = section_box("音声入力と分割");
    let audio_grid = form_grid();

    let mode_labels: Vec<&str> = CaptureSourceMode::ALL.iter().map(|m| m.label()).collect();
    let mode_dd = DropDown::new(Some(StringList::new(&mode_labels)), None::<gtk4::Expression>);
    mode_dd.set_selected(
        CaptureSourceMode::ALL
            .iter()
            .position(|&m| m == cfg0.capture_mode)
            .unwrap_or(0) as u32,
    );
    add_row(&audio_grid, 0, "録音ソース", &mode_dd);

    let mic_refs: Vec<&str> = devices.mics.iter().map(String::as_str).collect();
    let mic_dd = DropDown::new(Some(StringList::new(&mic_refs)), None::<gtk4::Expression>);
    mic_dd.set_selected(
        devices
            .mics
            .iter()
            .position(|d| d == &cfg0.mic_device)
            .unwrap_or(0) as u32,
    );
    add_row(&audio_grid, 1, "マイクデバイス", &mic_dd);

    let mon_refs: Vec<&str> = devices.monitors.iter().map(String::as_str).collect();
    let mon_dd = DropDown::new(Some(StringList::new(&mon_refs)), None::<gtk4::Expression>);
    mon_dd.set_selected(
        devices
            .monitors
            .iter()
            .position(|d| d == &cfg0.monitor_device)
            .unwrap_or(0) as u32,
    );
    add_row(&audio_grid, 2, "PC内部音声（モニタ）", &mon_dd);

    let source_lang_entry = Entry::new();
    source_lang_entry.set_text(&cfg0.source_lang);
    source_lang_entry.set_placeholder_text(Some("ja / en / auto"));
    add_row(&audio_grid, 3, "発話言語コード", &source_lang_entry);

    let chunk_labels: Vec<&str> = ChunkMode::ALL.iter().map(|c| c.label()).collect();
    let chunk_dd = DropDown::new(Some(StringList::new(&chunk_labels)), None::<gtk4::Expression>);
    chunk_dd.set_selected(
        ChunkMode::ALL
            .iter()
            .position(|&c| c == cfg0.chunk_mode)
            .unwrap_or(0) as u32,
    );
    add_row(&audio_grid, 4, "送信チャンク方針", &chunk_dd);

    let vad_spin = SpinButton::with_range(0.002, 0.080, 0.002);
    vad_spin.set_value(cfg0.vad_threshold as f64);
    vad_spin.set_digits(3);
    add_row(&audio_grid, 5, "無音判定しきい値 (RMS)", &vad_spin);

    audio_sec.append(&audio_grid);
    outer.append(&audio_sec);

    // --- Section 3: STT ---
    let stt_sec = section_box("音声認識 (STT)");
    let stt_grid = form_grid();

    let stt_labels: Vec<&str> = SttKind::ALL.iter().map(|s| s.label()).collect();
    let stt_dd = DropDown::new(Some(StringList::new(&stt_labels)), None::<gtk4::Expression>);
    stt_dd.set_selected(
        SttKind::ALL
            .iter()
            .position(|&s| s == cfg0.stt_provider)
            .unwrap_or(0) as u32,
    );
    add_row(&stt_grid, 0, "STT プロバイダ", &stt_dd);

    let stt_model_entry = Entry::new();
    stt_model_entry.set_text(&cfg0.stt_model);
    add_row(&stt_grid, 1, "STT モデル名", &stt_model_entry);

    let stt_url_entry = Entry::new();
    stt_url_entry.set_text(&cfg0.stt_custom_url);
    add_row(&stt_grid, 2, "ローカル互換 URL", &stt_url_entry);

    let azure_speech_region = Entry::new();
    azure_speech_region.set_text(&cfg0.azure_speech_region);
    azure_speech_region.set_placeholder_text(Some("japaneast"));
    add_row(&stt_grid, 3, "Azure Speech リージョン", &azure_speech_region);

    let nvidia_asr_url = Entry::new();
    nvidia_asr_url.set_text(&cfg0.nvidia_asr_url);
    nvidia_asr_url.set_placeholder_text(Some("https://integrate.api.nvidia.com/v1/audio/transcriptions"));
    add_row(&stt_grid, 4, "NVIDIA NIM ASR URL", &nvidia_asr_url);

    let cf_account_id = Entry::new();
    cf_account_id.set_text(&cfg0.cloudflare_account_id);
    cf_account_id.set_placeholder_text(Some("Cloudflare Account ID（Workers AI用）"));
    add_row(&stt_grid, 5, "Cloudflare Account ID", &cf_account_id);

    stt_sec.append(&stt_grid);
    outer.append(&stt_sec);

    // --- Section 4: Simultaneous Multi-language Translation ---
    let tr_sec = section_box("リアルタイム複数言語翻訳");
    let tr_grid = form_grid();

    let tr_labels: Vec<&str> = TranslateKind::ALL.iter().map(|t| t.label()).collect();
    let tr_dd = DropDown::new(Some(StringList::new(&tr_labels)), None::<gtk4::Expression>);
    tr_dd.set_selected(
        TranslateKind::ALL
            .iter()
            .position(|&t| t == cfg0.translate_provider)
            .unwrap_or(0) as u32,
    );
    add_row(&tr_grid, 0, "翻訳エンジン", &tr_dd);

    let azure_tr_region = Entry::new();
    azure_tr_region.set_text(&cfg0.azure_translator_region);
    azure_tr_region.set_placeholder_text(Some("japaneast（グローバルリソースは global）"));
    add_row(&tr_grid, 1, "Azure Translator リージョン", &azure_tr_region);

    let ctx_check = CheckButton::with_label("LLM翻訳時に直前1行（最大120文字）だけ文脈参照する");
    ctx_check.set_active(cfg0.translate_context_line);
    tr_grid.attach(&ctx_check, 0, 2, 2, 1);

    tr_sec.append(&tr_grid);

    let lang_heading = Label::new(Some("同時翻訳する言語（複数選択可）"));
    lang_heading.add_css_class("ep-meta");
    lang_heading.set_xalign(0.0);
    tr_sec.append(&lang_heading);

    let lang_flow = FlowBox::new();
    lang_flow.set_selection_mode(gtk4::SelectionMode::None);
    lang_flow.set_column_spacing(10);
    lang_flow.set_row_spacing(6);

    let mut lang_checks: Vec<(String, CheckButton)> = Vec::new();
    let mut custom_langs: Vec<String> = cfg0.normalized_target_langs();
    for &(code, label) in COMMON_LANGS {
        let cb = CheckButton::with_label(label);
        let active = custom_langs.iter().any(|l| l == code);
        cb.set_active(active);
        custom_langs.retain(|l| l != code);
        lang_flow.insert(&cb, -1);
        lang_checks.push((code.to_string(), cb));
    }
    tr_sec.append(&lang_flow);

    let extra_lang_entry = Entry::new();
    extra_lang_entry.set_placeholder_text(Some("追加の言語コード（カンマ区切り例: vi,th,zh-Hant）"));
    extra_lang_entry.set_text(&custom_langs.join(","));
    tr_sec.append(&extra_lang_entry);

    outer.append(&tr_sec);

    // --- Section 5: LLM ---
    let llm_sec = section_box("要約・翻訳用 LLM（主要モデル対応）");
    let llm_grid = form_grid();

    let llm_labels: Vec<&str> = LlmKind::ALL.iter().map(|l| l.label()).collect();
    let llm_dd = DropDown::new(Some(StringList::new(&llm_labels)), None::<gtk4::Expression>);
    llm_dd.set_selected(
        LlmKind::ALL
            .iter()
            .position(|&l| l == cfg0.llm_provider)
            .unwrap_or(0) as u32,
    );
    add_row(&llm_grid, 0, "LLM プロバイダ", &llm_dd);

    let llm_model_entry = Entry::new();
    llm_model_entry.set_text(&cfg0.llm_model);
    add_row(&llm_grid, 1, "LLM モデル名", &llm_model_entry);

    let llm_url_entry = Entry::new();
    llm_url_entry.set_text(&cfg0.llm_custom_base_url);
    add_row(&llm_grid, 2, "互換API Base URL", &llm_url_entry);

    let auto_sum_check = CheckButton::with_label("録音停止時に要約を自動生成する");
    auto_sum_check.set_active(cfg0.auto_summarize_on_stop);
    llm_grid.attach(&auto_sum_check, 0, 3, 2, 1);

    llm_sec.append(&llm_grid);
    outer.append(&llm_sec);

    // --- Section 6: API Keys ---
    let key_sec = section_box("API キー（空欄の場合は環境変数を参照）");
    key_sec.append(&body_note(
        "保存先は ~/.config/echo-penguin/config.toml（権限 0600）です。複数設定しておくと、無料枠上限や HTTP 429 発生時に自動で「無料枠 → 商用最安」の順にリレーします。",
    ));
    let key_grid = form_grid();

    let cf_token = pw_entry(&cfg0.cloudflare_api_token);
    let nvidia_key = pw_entry(&cfg0.nvidia_api_key);
    let deepinfra_key = pw_entry(&cfg0.deepinfra_api_key);
    let siliconflow_key = pw_entry(&cfg0.siliconflow_api_key);
    let gemini_key = pw_entry(&cfg0.gemini_api_key);
    let groq_key = pw_entry(&cfg0.groq_api_key);
    let openrouter_key = pw_entry(&cfg0.openrouter_api_key);
    let sambanova_key = pw_entry(&cfg0.sambanova_api_key);
    let cerebras_key = pw_entry(&cfg0.cerebras_api_key);
    let fireworks_key = pw_entry(&cfg0.fireworks_api_key);
    let mistral_key = pw_entry(&cfg0.mistral_api_key);
    let openai_key = pw_entry(&cfg0.openai_api_key);
    let anthropic_key = pw_entry(&cfg0.anthropic_api_key);
    let deepgram_key = pw_entry(&cfg0.deepgram_api_key);
    let azure_speech_key = pw_entry(&cfg0.azure_speech_key);
    let azure_tr_key = pw_entry(&cfg0.azure_translator_key);
    let custom_key = pw_entry(&cfg0.custom_api_key);

    add_row(&key_grid, 0, "Cloudflare API Token（毎日3.5h無料）", &cf_token);
    add_row(&key_grid, 1, "NVIDIA NIM API Key（無料枠40RPM）", &nvidia_key);
    add_row(&key_grid, 2, "DeepInfra API Key（商用最安 $0.012/h）", &deepinfra_key);
    add_row(&key_grid, 3, "SiliconFlow API Key（常時無料）", &siliconflow_key);
    add_row(&key_grid, 4, "Gemini API Key（無料枠あり）", &gemini_key);
    add_row(&key_grid, 5, "Groq API Key（$0.04/h）", &groq_key);
    add_row(&key_grid, 6, "OpenRouter API Key（:free対応）", &openrouter_key);
    add_row(&key_grid, 7, "SambaNova API Key（無料枠）", &sambanova_key);
    add_row(&key_grid, 8, "Cerebras API Key（無料枠）", &cerebras_key);
    add_row(&key_grid, 9, "Fireworks AI API Key（$0.054/h）", &fireworks_key);
    add_row(&key_grid, 10, "Mistral AI API Key（Voxtral等）", &mistral_key);
    add_row(&key_grid, 11, "OpenAI API Key", &openai_key);
    add_row(&key_grid, 12, "Anthropic API Key", &anthropic_key);
    add_row(&key_grid, 13, "Deepgram API Key", &deepgram_key);
    add_row(&key_grid, 14, "Azure Speech Key (旧Bing・月5h無料)", &azure_speech_key);
    add_row(&key_grid, 15, "Azure Translator Key (旧Bing・月200万文字無料)", &azure_tr_key);
    add_row(&key_grid, 16, "互換API Key（任意）", &custom_key);

    key_sec.append(&key_grid);
    outer.append(&key_sec);

    // --- Section 7: Token, Cost & Free-tier Limits ---
    let cap_sec = section_box("トークン・コスト・無料枠の上限");
    let cap_grid = form_grid();

    let sess_tok_spin = SpinButton::with_range(0.0, 5_000_000.0, 5_000.0);
    sess_tok_spin.set_value(cfg0.session_max_tokens as f64);
    sess_tok_spin.set_digits(0);
    add_row(&cap_grid, 0, "1セッション上限トークン (0=無制限)", &sess_tok_spin);

    let month_tok_spin = SpinButton::with_range(0.0, 50_000_000.0, 25_000.0);
    month_tok_spin.set_value(cfg0.monthly_max_tokens as f64);
    month_tok_spin.set_digits(0);
    add_row(&cap_grid, 1, "月間上限トークン (0=無制限)", &month_tok_spin);

    let month_cost_spin = SpinButton::with_range(0.0, 500.0, 0.5);
    month_cost_spin.set_value(cfg0.monthly_max_cost_usd);
    month_cost_spin.set_digits(2);
    add_row(&cap_grid, 2, "月間概算コスト上限 USD (0=無制限)", &month_cost_spin);

    let sum_tok_spin = SpinButton::with_range(1_000.0, 120_000.0, 1_000.0);
    sum_tok_spin.set_value(cfg0.summary_max_input_tokens as f64);
    sum_tok_spin.set_digits(0);
    add_row(&cap_grid, 3, "要約入力上限トークン", &sum_tok_spin);

    let cap_action_labels: Vec<&str> = CapAction::ALL.iter().map(|a| a.label()).collect();
    let cap_action_dd = DropDown::new(
        Some(StringList::new(&cap_action_labels)),
        None::<gtk4::Expression>,
    );
    cap_action_dd.set_selected(
        CapAction::ALL
            .iter()
            .position(|&a| a == cfg0.cap_action)
            .unwrap_or(0) as u32,
    );
    add_row(&cap_grid, 4, "上限到達時の動作", &cap_action_dd);

    let azure_guard_check = CheckButton::with_label(
        "無料枠保護ガードを有効にする（Cloudflare 205分/日・Azure Speech 4h50m/月・Translator 195万文字/月）",
    );
    azure_guard_check.set_active(cfg0.azure_free_tier_guard);
    cap_grid.attach(&azure_guard_check, 0, 5, 2, 1);

    let auto_fallback_check = CheckButton::with_label(
        "無料枠上限や HTTP 429 発生時に、設定済みの別エンジン（無料枠→商用最安）へ自動リレーする",
    );
    auto_fallback_check.set_active(cfg0.auto_fallback_on_free_limit);
    cap_grid.attach(&auto_fallback_check, 0, 6, 2, 1);

    cap_sec.append(&cap_grid);
    outer.append(&cap_sec);

    // --- Section 8: Storage & Google Drive (rclone) ---
    let st_sec = section_box("保存先（ローカル / Google Drive via rclone）");
    let st_grid = form_grid();

    let local_dir_entry = Entry::new();
    local_dir_entry.set_text(&cfg0.local_save_dir);
    add_row(&st_grid, 0, "ローカル保存先フォルダ", &local_dir_entry);

    let rclone_remote_entry = Entry::new();
    rclone_remote_entry.set_text(&cfg0.rclone_remote);
    add_row(&st_grid, 1, "rclone リモート名", &rclone_remote_entry);

    let rclone_dir_entry = Entry::new();
    rclone_dir_entry.set_text(&cfg0.rclone_dir);
    add_row(&st_grid, 2, "Google Drive 保存フォルダ", &rclone_dir_entry);

    let save_wav_check = CheckButton::with_label("音声ファイル (audio.wav) もローカルに保存する");
    save_wav_check.set_active(cfg0.save_audio_wav);
    st_grid.attach(&save_wav_check, 0, 3, 2, 1);

    let auto_gdrive_check = CheckButton::with_label("録音停止後に Google Drive へ自動同期する");
    auto_gdrive_check.set_active(cfg0.gdrive_auto_sync);
    st_grid.attach(&auto_gdrive_check, 0, 4, 2, 1);

    let upload_wav_check = CheckButton::with_label("Google Drive 同期に audio.wav も含める");
    upload_wav_check.set_active(cfg0.upload_audio_to_drive);
    st_grid.attach(&upload_wav_check, 0, 5, 2, 1);

    st_sec.append(&st_grid);
    outer.append(&st_sec);

    // Save bar
    let save_row = GtkBox::new(Orientation::Horizontal, 12);
    let save_btn = Button::with_label("設定を保存");
    save_btn.add_css_class("suggested-action");
    let save_msg = Label::new(None);
    save_msg.add_css_class("ep-meta");
    save_msg.set_wrap(true);
    save_row.append(&save_btn);
    save_row.append(&save_msg);
    outer.append(&save_row);

    // Keep provider dropdowns synced with sensible default model names on change.
    {
        let model_entry = stt_model_entry.clone();
        stt_dd.connect_selected_notify(move |dd| {
            let idx = dd.selected() as usize;
            if let Some(kind) = SttKind::ALL.get(idx) {
                model_entry.set_text(kind.default_model());
            }
        });
    }
    {
        let model_entry = llm_model_entry.clone();
        llm_dd.connect_selected_notify(move |dd| {
            let idx = dd.selected() as usize;
            if let Some(kind) = LlmKind::ALL.get(idx) {
                model_entry.set_text(kind.default_model());
            }
        });
    }

    // Helper to apply preset directly onto widgets.
    let apply_preset_to_ui = {
        let stt_dd = stt_dd.clone();
        let stt_model_entry = stt_model_entry.clone();
        let stt_url_entry = stt_url_entry.clone();
        let chunk_dd = chunk_dd.clone();
        let tr_dd = tr_dd.clone();
        let llm_dd = llm_dd.clone();
        let llm_model_entry = llm_model_entry.clone();
        let llm_url_entry = llm_url_entry.clone();
        let azure_guard_check = azure_guard_check.clone();
        let auto_fallback_check = auto_fallback_check.clone();
        let sess_tok_spin = sess_tok_spin.clone();
        let month_tok_spin = month_tok_spin.clone();
        let month_cost_spin = month_cost_spin.clone();
        let save_msg = save_msg.clone();

        Rc::new(move |preset: CostPreset, label: &str| {
            let mut tmp = AppConfig::default();
            tmp.apply_preset(preset);
            if let Some(i) = SttKind::ALL.iter().position(|&k| k == tmp.stt_provider) {
                stt_dd.set_selected(i as u32);
            }
            stt_model_entry.set_text(&tmp.stt_model);
            stt_url_entry.set_text(&tmp.stt_custom_url);
            if let Some(i) = ChunkMode::ALL.iter().position(|&k| k == tmp.chunk_mode) {
                chunk_dd.set_selected(i as u32);
            }
            if let Some(i) = TranslateKind::ALL
                .iter()
                .position(|&k| k == tmp.translate_provider)
            {
                tr_dd.set_selected(i as u32);
            }
            if let Some(i) = LlmKind::ALL.iter().position(|&k| k == tmp.llm_provider) {
                llm_dd.set_selected(i as u32);
            }
            llm_model_entry.set_text(&tmp.llm_model);
            llm_url_entry.set_text(&tmp.llm_custom_base_url);
            azure_guard_check.set_active(tmp.azure_free_tier_guard);
            auto_fallback_check.set_active(tmp.auto_fallback_on_free_limit);
            sess_tok_spin.set_value(tmp.session_max_tokens as f64);
            month_tok_spin.set_value(tmp.monthly_max_tokens as f64);
            month_cost_spin.set_value(tmp.monthly_max_cost_usd);
            save_msg.set_text(&format!("プリセット「{label}」を反映しました（「設定を保存」で確定）"));
        })
    };

    for (btn, preset, label) in [
        (&btn_free_100h, CostPreset::ZeroCostHundredHoursRelay, "月100時間・完全無料リレー"),
        (&btn_di_100h, CostPreset::CommercialCheapestHundredHours, "月100時間・商用最安 DeepInfra"),
        (&btn_nvidia, CostPreset::NvidiaFreeTier, "NVIDIA NIM 無料枠"),
        (&btn_groq_100h, CostPreset::HundredHoursMonthly, "月100時間・Groq"),
        (&btn_openai, CostPreset::OpenAiUnified, "OpenAI統一"),
        (&btn_local, CostPreset::LocalZeroCost, "ローカル完全無料"),
    ] {
        let apply = apply_preset_to_ui.clone();
        let name = label.to_string();
        btn.connect_clicked(move |_| apply(preset, &name));
    }

    // Save button handler
    {
        let config_rc = config.clone();
        let save_msg = save_msg.clone();
        let mics = devices.mics;
        let monitors = devices.monitors;
        save_btn.connect_clicked(move |_| {
            let mut cfg = config_rc.borrow().clone();
            if let Some(&m) = CaptureSourceMode::ALL.get(mode_dd.selected() as usize) {
                cfg.capture_mode = m;
            }
            if let Some(d) = mics.get(mic_dd.selected() as usize) {
                cfg.mic_device = d.clone();
            }
            if let Some(d) = monitors.get(mon_dd.selected() as usize) {
                cfg.monitor_device = d.clone();
            }
            cfg.source_lang = source_lang_entry.text().trim().to_string();
            if let Some(&c) = ChunkMode::ALL.get(chunk_dd.selected() as usize) {
                cfg.chunk_mode = c;
            }
            cfg.vad_threshold = vad_spin.value() as f32;

            if let Some(&s) = SttKind::ALL.get(stt_dd.selected() as usize) {
                cfg.stt_provider = s;
            }
            cfg.stt_model = stt_model_entry.text().trim().to_string();
            cfg.stt_custom_url = stt_url_entry.text().trim().to_string();
            cfg.azure_speech_region = azure_speech_region.text().trim().to_string();
            cfg.nvidia_asr_url = nvidia_asr_url.text().trim().to_string();
            cfg.cloudflare_account_id = cf_account_id.text().trim().to_string();

            if let Some(&t) = TranslateKind::ALL.get(tr_dd.selected() as usize) {
                cfg.translate_provider = t;
            }
            cfg.azure_translator_region = azure_tr_region.text().trim().to_string();
            cfg.translate_context_line = ctx_check.is_active();

            let mut langs = Vec::new();
            for (code, cb) in &lang_checks {
                if cb.is_active() {
                    langs.push(code.clone());
                }
            }
            for extra in extra_lang_entry.text().split(',') {
                let t = extra.trim();
                if !t.is_empty() && !langs.iter().any(|x| x == t) {
                    langs.push(t.to_string());
                }
            }
            cfg.target_langs = langs;

            if let Some(&l) = LlmKind::ALL.get(llm_dd.selected() as usize) {
                cfg.llm_provider = l;
            }
            cfg.llm_model = llm_model_entry.text().trim().to_string();
            cfg.llm_custom_base_url = llm_url_entry.text().trim().to_string();
            cfg.auto_summarize_on_stop = auto_sum_check.is_active();

            cfg.cloudflare_api_token = cf_token.text().trim().to_string();
            cfg.nvidia_api_key = nvidia_key.text().trim().to_string();
            cfg.deepinfra_api_key = deepinfra_key.text().trim().to_string();
            cfg.siliconflow_api_key = siliconflow_key.text().trim().to_string();
            cfg.gemini_api_key = gemini_key.text().trim().to_string();
            cfg.groq_api_key = groq_key.text().trim().to_string();
            cfg.openrouter_api_key = openrouter_key.text().trim().to_string();
            cfg.sambanova_api_key = sambanova_key.text().trim().to_string();
            cfg.cerebras_api_key = cerebras_key.text().trim().to_string();
            cfg.fireworks_api_key = fireworks_key.text().trim().to_string();
            cfg.mistral_api_key = mistral_key.text().trim().to_string();
            cfg.openai_api_key = openai_key.text().trim().to_string();
            cfg.anthropic_api_key = anthropic_key.text().trim().to_string();
            cfg.deepgram_api_key = deepgram_key.text().trim().to_string();
            cfg.azure_speech_key = azure_speech_key.text().trim().to_string();
            cfg.azure_translator_key = azure_tr_key.text().trim().to_string();
            cfg.custom_api_key = custom_key.text().trim().to_string();

            cfg.session_max_tokens = sess_tok_spin.value() as u64;
            cfg.monthly_max_tokens = month_tok_spin.value() as u64;
            cfg.monthly_max_cost_usd = month_cost_spin.value();
            cfg.summary_max_input_tokens = sum_tok_spin.value() as usize;
            if let Some(&a) = CapAction::ALL.get(cap_action_dd.selected() as usize) {
                cfg.cap_action = a;
            }
            cfg.azure_free_tier_guard = azure_guard_check.is_active();
            cfg.auto_fallback_on_free_limit = auto_fallback_check.is_active();

            cfg.local_save_dir = local_dir_entry.text().trim().to_string();
            cfg.rclone_remote = rclone_remote_entry.text().trim().to_string();
            cfg.rclone_dir = rclone_dir_entry.text().trim().to_string();
            cfg.save_audio_wav = save_wav_check.is_active();
            cfg.gdrive_auto_sync = auto_gdrive_check.is_active();
            cfg.upload_audio_to_drive = upload_wav_check.is_active();

            match cfg.save() {
                Ok(()) => {
                    *config_rc.borrow_mut() = cfg.clone();
                    let msg = format!("設定を保存しました: {}", AppConfig::config_path().display());
                    save_msg.set_text(&msg);
                    on_saved(cfg, msg);
                }
                Err(e) => {
                    save_msg.set_text(&format!("保存エラー: {e}"));
                }
            }
        });
    }

    scroll.set_child(Some(&outer));
    scroll
}

fn section_box(title: &str) -> GtkBox {
    let b = GtkBox::new(Orientation::Vertical, 10);
    b.add_css_class("ep-settings-section");
    let lbl = Label::new(Some(title));
    lbl.add_css_class("ep-section-heading");
    lbl.set_xalign(0.0);
    lbl.set_wrap(true);
    b.append(&lbl);
    b
}

fn body_note(text: &str) -> Label {
    let lbl = Label::new(Some(text));
    lbl.add_css_class("ep-meta");
    lbl.set_xalign(0.0);
    lbl.set_wrap(true);
    lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
    lbl
}

fn form_grid() -> Grid {
    let grid = Grid::new();
    grid.set_row_spacing(8);
    grid.set_column_spacing(14);
    grid.set_hexpand(true);
    grid
}

fn add_row(grid: &Grid, row: i32, label_text: &str, widget: &impl IsA<gtk4::Widget>) {
    let lbl = Label::new(Some(label_text));
    lbl.add_css_class("ep-body");
    lbl.set_xalign(0.0);
    lbl.set_wrap(true);
    widget.set_hexpand(true);
    grid.attach(&lbl, 0, row, 1, 1);
    grid.attach(widget, 1, row, 1, 1);
}

fn pw_entry(value: &str) -> PasswordEntry {
    let e = PasswordEntry::new();
    e.set_show_peek_icon(true);
    e.set_text(value);
    e
}
