pub mod settings_view;
pub mod style;
pub mod subtitle_win;

use crate::audio::capture::spawn_capture_threads;
use crate::budget::{BudgetDecision, UsageLedger};
use crate::config::AppConfig;
use crate::models::{sample_utterances, AppEvent, BudgetSnapshot, Utterance};
use crate::providers::{build_http_client, llm, run_pipeline};
use crate::storage::{gdrive, save_session_bundle, SessionRecorder};
use crate::ui::settings_view::build_settings_page;
use crate::ui::style::install_css;
use crate::ui::subtitle_win::{SubtitleScale, SubtitleWindow};
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Box as GtkBox, Button, FlowBox, Label, LevelBar, Orientation, Paned, ScrolledWindow, TextView,
    WrapMode,
};
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

struct RecordingSession {
    stop_flag: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    session_dir: PathBuf,
}

pub fn build_app(app: &adw::Application, demo_mode: bool) {
    install_css();

    let rt = Arc::new(Runtime::new().expect("tokio runtime"));
    let http_client = build_http_client();
    let config = Rc::new(RefCell::new(AppConfig::load()));
    let ledger = Arc::new(Mutex::new(UsageLedger::load()));
    let utterances: Rc<RefCell<Vec<Utterance>>> = Rc::new(RefCell::new(Vec::new()));
    let last_session_dir: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
    let active_recording: Rc<RefCell<Option<RecordingSession>>> = Rc::new(RefCell::new(None));

    let (event_tx, event_rx) = async_channel::unbounded::<AppEvent>();

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("echo-penguin")
        .default_width(980)
        .default_height(700)
        .build();
    window.set_size_request(320, 420);

    let view_stack = adw::ViewStack::new();
    let view_switcher = adw::ViewSwitcher::builder()
        .stack(&view_stack)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .build();

    let rec_btn = Button::with_label("録音開始");
    rec_btn.add_css_class("suggested-action");
    let sub_win_btn = Button::with_label("字幕ウィンドウを開く");

    let header = adw::HeaderBar::new();
    header.pack_start(&rec_btn);
    header.set_title_widget(Some(&view_switcher));
    header.pack_end(&sub_win_btn);

    let toolbar_view = adw::ToolbarView::new();
    toolbar_view.add_top_bar(&header);

    let main_col = GtkBox::new(Orientation::Vertical, 0);

    // --- Status & Usage Strip ---
    let status_strip = FlowBox::new();
    status_strip.set_selection_mode(gtk4::SelectionMode::None);
    status_strip.set_column_spacing(14);
    status_strip.set_row_spacing(6);
    status_strip.add_css_class("ep-status-strip");

    let state_label = Label::new(Some("[待機中]"));
    state_label.add_css_class("ep-meta");
    state_label.set_xalign(0.0);

    let level_bar = LevelBar::for_interval(0.0, 0.25);
    level_bar.set_size_request(90, 8);
    level_bar.set_valign(gtk4::Align::Center);

    let usage_label = Label::new(None);
    usage_label.add_css_class("ep-meta");
    usage_label.set_wrap(true);
    usage_label.set_xalign(0.0);

    let status_msg = Label::new(Some("準備完了"));
    status_msg.add_css_class("ep-meta");
    status_msg.set_wrap(true);
    status_msg.set_xalign(0.0);

    status_strip.insert(&state_label, -1);
    status_strip.insert(&level_bar, -1);
    status_strip.insert(&usage_label, -1);
    status_strip.insert(&status_msg, -1);
    main_col.append(&status_strip);

    // --- Detached Floating Subtitle Window ---
    let initial_scale = SubtitleScale::from_config(&config.borrow().subtitle_font_scale);
    let initial_langs = config.borrow().normalized_target_langs();
    let gtk_app: gtk4::Application = app.clone().upcast();
    let subtitle_win = SubtitleWindow::new(&gtk_app, initial_scale, initial_langs.clone());

    // --- Page 1: Notes & Transcript ---
    let notes_page = GtkBox::new(Orientation::Vertical, 0);

    let action_flow = FlowBox::new();
    action_flow.set_selection_mode(gtk4::SelectionMode::None);
    action_flow.set_column_spacing(8);
    action_flow.set_row_spacing(6);
    action_flow.add_css_class("ep-action-bar");

    let btn_summarize = Button::with_label("要約を生成");
    let btn_save = Button::with_label("ローカルに保存");
    let btn_sync = Button::with_label("Google Driveへ同期");
    let btn_sample = Button::with_label("見本データを読み込む");
    let btn_clear = Button::with_label("クリア");

    action_flow.insert(&btn_summarize, -1);
    action_flow.insert(&btn_save, -1);
    action_flow.insert(&btn_sync, -1);
    action_flow.insert(&btn_sample, -1);
    action_flow.insert(&btn_clear, -1);
    notes_page.append(&action_flow);

    let paned = Paned::new(Orientation::Vertical);
    paned.set_vexpand(true);
    paned.set_position(340);

    // Transcript pane
    let tr_wrap = GtkBox::new(Orientation::Vertical, 6);
    tr_wrap.set_margin_start(14);
    tr_wrap.set_margin_end(14);
    tr_wrap.set_margin_top(10);
    tr_wrap.set_margin_bottom(8);
    let tr_heading = Label::new(Some("文字起こし"));
    tr_heading.add_css_class("ep-section-heading");
    tr_heading.set_xalign(0.0);
    tr_wrap.append(&tr_heading);

    let transcript_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .build();
    let transcript_box = GtkBox::new(Orientation::Vertical, 2);
    transcript_scroll.set_child(Some(&transcript_box));
    tr_wrap.append(&transcript_scroll);
    paned.set_start_child(Some(&tr_wrap));

    // Summary pane
    let sum_wrap = GtkBox::new(Orientation::Vertical, 6);
    sum_wrap.set_margin_start(14);
    sum_wrap.set_margin_end(14);
    sum_wrap.set_margin_top(8);
    sum_wrap.set_margin_bottom(12);
    let sum_heading = Label::new(Some("要約"));
    sum_heading.add_css_class("ep-section-heading");
    sum_heading.set_xalign(0.0);
    sum_wrap.append(&sum_heading);

    let summary_view = TextView::new();
    summary_view.set_wrap_mode(WrapMode::WordChar);
    summary_view.set_pixels_above_lines(4);
    summary_view.set_pixels_below_lines(4);
    summary_view.set_pixels_inside_wrap(3);
    summary_view.add_css_class("ep-summary-view");
    let sum_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .build();
    sum_scroll.set_child(Some(&summary_view));
    sum_wrap.append(&sum_scroll);
    paned.set_end_child(Some(&sum_wrap));

    notes_page.append(&paned);

    // --- Page 2: In-Window Subtitle View ---
    let sub_page = GtkBox::new(Orientation::Vertical, 0);
    sub_page.add_css_class("ep-subtitle-surface");

    let sub_page_bar = GtkBox::new(Orientation::Horizontal, 8);
    sub_page_bar.add_css_class("ep-subtitle-toolbar");
    let sub_page_lbl = Label::new(Some("文字サイズ"));
    sub_page_lbl.add_css_class("ep-sub-meta");
    let sp_md = Button::with_label("標準");
    let sp_lg = Button::with_label("大");
    let sp_xl = Button::with_label("特大");
    sub_page_bar.append(&sub_page_lbl);
    sub_page_bar.append(&sp_md);
    sub_page_bar.append(&sp_lg);
    sub_page_bar.append(&sp_xl);
    sub_page.append(&sub_page_bar);

    let sub_page_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .vscrollbar_policy(gtk4::PolicyType::Automatic)
        .vexpand(true)
        .build();
    let sub_page_box = GtkBox::new(Orientation::Vertical, 16);
    sub_page_box.set_margin_start(22);
    sub_page_box.set_margin_end(22);
    sub_page_box.set_margin_top(20);
    sub_page_box.set_margin_bottom(20);
    sub_page_box.set_valign(gtk4::Align::Center);
    sub_page_scroll.set_child(Some(&sub_page_box));
    sub_page.append(&sub_page_scroll);

    let inline_sub_scale = Rc::new(RefCell::new(initial_scale));

    // --- Render helpers ---
    let render_transcript_and_captions = {
        let utterances = utterances.clone();
        let transcript_box = transcript_box.clone();
        let transcript_scroll = transcript_scroll.clone();
        let sub_page_box = sub_page_box.clone();
        let inline_sub_scale = inline_sub_scale.clone();
        let subtitle_win = subtitle_win.clone();
        let config = config.clone();

        Rc::new(move || {
            let list = utterances.borrow().clone();
            let langs = config.borrow().normalized_target_langs();

            // Refresh transcript list
            while let Some(c) = transcript_box.first_child() {
                transcript_box.remove(&c);
            }
            if list.is_empty() {
                let empty = Label::new(Some(
                    "文字起こしはまだありません。「録音開始」で収録を始めるか、「見本データを読み込む」で表示を確認できます。",
                ));
                empty.add_css_class("ep-meta");
                empty.set_xalign(0.0);
                empty.set_wrap(true);
                empty.set_margin_top(12);
                transcript_box.append(&empty);
            } else {
                for u in &list {
                    let row = GtkBox::new(Orientation::Vertical, 3);
                    row.add_css_class("ep-utterance-row");

                    let meta = Label::new(Some(&format!(
                        "[{}] {}",
                        Utterance::format_mm_ss(u.start_ms),
                        u.display_speaker()
                    )));
                    meta.add_css_class("ep-meta");
                    meta.set_xalign(0.0);
                    row.append(&meta);

                    let orig = Label::new(Some(u.text.trim()));
                    orig.add_css_class("ep-body");
                    orig.set_xalign(0.0);
                    orig.set_wrap(true);
                    orig.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
                    orig.set_selectable(true);
                    row.append(&orig);

                    for lang in &langs {
                        if let Some(tr) = u.translations.get(lang) {
                            if !tr.trim().is_empty() {
                                let tl = Label::new(Some(&format!("[{lang}] {}", tr.trim())));
                                tl.add_css_class("ep-trans-line");
                                tl.set_xalign(0.0);
                                tl.set_wrap(true);
                                tl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
                                tl.set_selectable(true);
                                row.append(&tl);
                            }
                        }
                    }

                    transcript_box.append(&row);
                }

                // Auto-scroll to newest utterance
                let adj = transcript_scroll.vadjustment();
                glib::idle_add_local_once(move || {
                    adj.set_value(adj.upper());
                });
            }

            // Refresh in-window subtitle view (last 2 utterances)
            while let Some(c) = sub_page_box.first_child() {
                sub_page_box.remove(&c);
            }
            let scale_cls = inline_sub_scale.borrow().css_class();
            if list.is_empty() {
                let empty = Label::new(Some("音声を待機中です。"));
                empty.add_css_class("ep-sub-meta");
                empty.set_xalign(0.0);
                sub_page_box.append(&empty);
            } else {
                let start = list.len().saturating_sub(2);
                for (idx, u) in list[start..].iter().enumerate() {
                    let is_latest = start + idx + 1 == list.len();
                    let block = GtkBox::new(Orientation::Vertical, 6);
                    if !is_latest {
                        block.set_opacity(0.62);
                    }
                    let meta = Label::new(Some(&format!(
                        "[{}] {}",
                        Utterance::format_mm_ss(u.start_ms),
                        u.display_speaker()
                    )));
                    meta.add_css_class("ep-sub-meta");
                    meta.set_xalign(0.0);
                    block.append(&meta);

                    let orig = Label::new(Some(u.text.trim()));
                    orig.add_css_class("ep-sub-orig");
                    orig.add_css_class(scale_cls);
                    orig.set_xalign(0.0);
                    orig.set_wrap(true);
                    orig.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
                    orig.set_selectable(true);
                    block.append(&orig);

                    for lang in &langs {
                        if let Some(tr) = u.translations.get(lang) {
                            if !tr.trim().is_empty() {
                                let tl = Label::new(Some(&format!("[{lang}] {}", tr.trim())));
                                tl.add_css_class("ep-sub-trans");
                                tl.add_css_class(scale_cls);
                                tl.set_xalign(0.0);
                                tl.set_wrap(true);
                                tl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
                                tl.set_selectable(true);
                                block.append(&tl);
                            }
                        }
                    }
                    sub_page_box.append(&block);
                }
            }

            // Update floating subtitle window
            subtitle_win.update(list.last().cloned());
        })
    };

    let render_usage = {
        let usage_label = usage_label.clone();
        Rc::new(move |snap: &BudgetSnapshot| {
            let mins = snap.session_audio_secs / 60.0;
            let month_hours = snap.monthly_audio_secs / 3600.0;
            let text = format!(
                "音声 {mins:.1}分 (月間 {month_hours:.1}h) | トークン {} / {} | 概算 ${:.4} | 月間 ${:.3} / ${:.2} | 状態: {}",
                snap.session_tokens,
                snap.session_max_tokens,
                snap.session_cost_usd,
                snap.monthly_cost_usd,
                snap.monthly_max_cost_usd,
                snap.state_label
            );
            let tooltip = format!(
                "月間音声: {month_hours:.2} 時間\n月間トークン: {} / {}\nCloudflare 本日無料枠: {:.1} / 205.0 分\nAzure Speech F0 使用量: {:.1} / 290.0 分\nAzure Translator F0 使用量: {} / 1,950,000 文字",
                snap.monthly_tokens,
                snap.monthly_max_tokens,
                snap.cloudflare_day_secs / 60.0,
                snap.monthly_azure_speech_secs / 60.0,
                snap.monthly_azure_translator_chars
            );
            usage_label.set_text(&text);
            usage_label.set_tooltip_text(Some(&tooltip));
            usage_label.remove_css_class("ep-warn-text");
            usage_label.remove_css_class("ep-error-text");
            if snap.capped {
                usage_label.add_css_class("ep-error-text");
            } else if snap.warn {
                usage_label.add_css_class("ep-warn-text");
            }
        })
    };

    // Initial usage render
    {
        let snap = ledger.lock().unwrap().snapshot(&config.borrow());
        render_usage(&snap);
    }

    // Inline subtitle scale buttons
    for (btn, scale) in [
        (&sp_md, SubtitleScale::Standard),
        (&sp_lg, SubtitleScale::Large),
        (&sp_xl, SubtitleScale::ExtraLarge),
    ] {
        let inline_sub_scale = inline_sub_scale.clone();
        let render = render_transcript_and_captions.clone();
        let config = config.clone();
        btn.connect_clicked(move |_| {
            *inline_sub_scale.borrow_mut() = scale;
            config.borrow_mut().subtitle_font_scale = scale.to_config_str().to_string();
            render();
        });
    }

    // --- Page 3: Settings & Limits ---
    let on_saved = {
        let subtitle_win = subtitle_win.clone();
        let render = render_transcript_and_captions.clone();
        let render_usage = render_usage.clone();
        let ledger = ledger.clone();
        let status_msg = status_msg.clone();
        Rc::new(move |new_cfg: AppConfig, msg: String| {
            subtitle_win.set_target_langs(new_cfg.normalized_target_langs());
            let snap = ledger.lock().unwrap().snapshot(&new_cfg);
            render_usage(&snap);
            render();
            status_msg.set_text(&msg);
        })
    };
    let settings_page = build_settings_page(config.clone(), on_saved);

    view_stack.add_titled_with_icon(
        &notes_page,
        Some("notes"),
        "文字起こし",
        "text-x-generic-symbolic",
    );
    view_stack.add_titled_with_icon(
        &sub_page,
        Some("subtitles"),
        "字幕ビュー",
        "media-view-subtitles-symbolic",
    );
    view_stack.add_titled_with_icon(
        &settings_page,
        Some("settings"),
        "設定・上限",
        "preferences-system-symbolic",
    );

    main_col.append(&view_stack);
    toolbar_view.set_content(Some(&main_col));
    window.set_content(Some(&toolbar_view));

    // --- Save helper ---
    let do_save_local = {
        let config = config.clone();
        let utterances = utterances.clone();
        let summary_view = summary_view.clone();
        let ledger = ledger.clone();
        let last_session_dir = last_session_dir.clone();
        let event_tx = event_tx.clone();
        Rc::new(move || -> Option<PathBuf> {
            let cfg = config.borrow().clone();
            let list = utterances.borrow().clone();
            if list.is_empty() {
                let _ = event_tx.try_send(AppEvent::Status("保存する文字起こしがありません".into()));
                return None;
            }
            let buf = summary_view.buffer();
            let summary = buf
                .text(&buf.start_iter(), &buf.end_iter(), false)
                .to_string();
            let snap = ledger.lock().unwrap().snapshot(&cfg);

            let dir = last_session_dir.borrow().clone().unwrap_or_else(|| {
                let stamp = chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string();
                cfg.local_save_path().join(stamp)
            });

            match save_session_bundle(&dir, &cfg, &list, &summary, &snap) {
                Ok(saved) => {
                    *last_session_dir.borrow_mut() = Some(saved.clone());
                    let _ = event_tx.try_send(AppEvent::SavedLocal {
                        dir: saved.to_string_lossy().into_owned(),
                    });
                    Some(saved)
                }
                Err(e) => {
                    let _ = event_tx.try_send(AppEvent::Error(format!("ローカル保存失敗: {e}")));
                    None
                }
            }
        })
    };

    // --- Summarize helper ---
    let do_summarize = {
        let config = config.clone();
        let utterances = utterances.clone();
        let ledger = ledger.clone();
        let rt = rt.clone();
        let http_client = http_client.clone();
        let event_tx = event_tx.clone();
        Rc::new(move || {
            let cfg = config.borrow().clone();
            let list = utterances.borrow().clone();
            if list.is_empty() {
                let _ = event_tx.try_send(AppEvent::Status("要約する文字起こしがありません".into()));
                return;
            }
            let (allowed, max_in_tokens) = {
                let guard = ledger.lock().unwrap();
                let rem = guard.remaining_summary_tokens(&cfg);
                let dec = guard.can_use_llm(&cfg, 300);
                (dec, rem)
            };
            if let BudgetDecision::Blocked(msg) = allowed {
                let _ = event_tx.try_send(AppEvent::CapTriggered {
                    message: format!("{msg}（要約を停止しました）"),
                    stop_recording: false,
                });
                return;
            }
            let _ = event_tx.try_send(AppEvent::Status("要約を生成中...".into()));
            let client = http_client.clone();
            let ledger = ledger.clone();
            let tx = event_tx.clone();
            rt.spawn(async move {
                match llm::summarize_session(&client, &cfg, &list, max_in_tokens).await {
                    Ok((resp, truncated)) => {
                        let snap = {
                            let mut guard = ledger.lock().unwrap();
                            guard.record_llm(
                                cfg.llm_provider,
                                &cfg.llm_model,
                                resp.input_tokens,
                                resp.output_tokens,
                            );
                            guard.snapshot(&cfg)
                        };
                        let _ = tx.send(AppEvent::BudgetUpdated(snap)).await;
                        let note = if truncated {
                            "要約を生成しました（上限に合わせて長文を圧縮済）"
                        } else {
                            "要約を生成しました"
                        };
                        let _ = tx.send(AppEvent::Status(note.into())).await;
                        let _ = tx.send(AppEvent::SummaryReady { summary: resp.text }).await;
                    }
                    Err(e) => {
                        let _ = tx.send(AppEvent::Error(format!("要約エラー: {e}"))).await;
                    }
                }
            });
        })
    };

    // --- Sync Drive helper ---
    let do_sync_drive = {
        let config = config.clone();
        let do_save_local = do_save_local.clone();
        let rt = rt.clone();
        let event_tx = event_tx.clone();
        Rc::new(move || {
            let Some(local_dir) = do_save_local() else {
                return;
            };
            let cfg = config.borrow().clone();
            let tx = event_tx.clone();
            let _ = tx.try_send(AppEvent::Status("Google Drive (rclone) へ同期中...".into()));
            rt.spawn(async move {
                match gdrive::sync_to_gdrive_rclone(
                    &local_dir,
                    &cfg.rclone_remote,
                    &cfg.rclone_dir,
                    cfg.upload_audio_to_drive,
                )
                .await
                {
                    Ok(remote) => {
                        let _ = tx.send(AppEvent::SyncedDrive { remote_path: remote }).await;
                    }
                    Err(e) => {
                        let _ = tx.send(AppEvent::Error(e.to_string())).await;
                    }
                }
            });
        })
    };

    // --- Stop recording helper ---
    let stop_recording = {
        let active_recording = active_recording.clone();
        let rec_btn = rec_btn.clone();
        let state_label = state_label.clone();
        let level_bar = level_bar.clone();
        let config = config.clone();
        let do_save_local = do_save_local.clone();
        let do_sync_drive = do_sync_drive.clone();
        let do_summarize = do_summarize.clone();
        let status_msg = status_msg.clone();
        Rc::new(move || {
            if let Some(session) = active_recording.borrow_mut().take() {
                session.stop_flag.store(true, Ordering::Relaxed);
                for h in session.threads {
                    let _ = h.join();
                }
                rec_btn.set_label("録音開始");
                rec_btn.remove_css_class("destructive-action");
                rec_btn.add_css_class("suggested-action");
                state_label.set_text("[待機中]");
                level_bar.set_value(0.0);
                status_msg.set_text(&format!(
                    "録音を停止しました（セッション: {}）",
                    session.session_dir.display()
                ));

                let cfg = config.borrow().clone();
                if cfg.auto_summarize_on_stop {
                    do_summarize();
                }
                if cfg.gdrive_auto_sync {
                    do_sync_drive();
                } else {
                    let _ = do_save_local();
                }
            }
        })
    };

    // --- Record button ---
    {
        let active_recording = active_recording.clone();
        let stop_recording = stop_recording.clone();
        let rec_btn_clone = rec_btn.clone();
        let state_label = state_label.clone();
        let status_msg = status_msg.clone();
        let config = config.clone();
        let ledger = ledger.clone();
        let rt = rt.clone();
        let http_client = http_client.clone();
        let event_tx = event_tx.clone();
        let last_session_dir = last_session_dir.clone();
        let utterances = utterances.clone();
        let render = render_transcript_and_captions.clone();
        let render_usage = render_usage.clone();

        rec_btn.connect_clicked(move |_| {
            if active_recording.borrow().is_some() {
                stop_recording();
                return;
            }

            let cfg = config.borrow().clone();
            let recorder = match SessionRecorder::new(&cfg.local_save_path()) {
                Ok(r) => Arc::new(Mutex::new(r)),
                Err(e) => {
                    status_msg.set_text(&format!("セッション作成エラー: {e}"));
                    return;
                }
            };
            let session_dir = recorder.lock().unwrap().session_dir.clone();
            *last_session_dir.borrow_mut() = Some(session_dir.clone());
            utterances.borrow_mut().clear();
            render();

            {
                let mut guard = ledger.lock().unwrap();
                guard.reset_session();
                render_usage(&guard.snapshot(&cfg));
            }

            let stop_flag = Arc::new(AtomicBool::new(false));
            let (chunk_tx, chunk_rx) = mpsc::unbounded_channel();
            let wav_path = if cfg.save_audio_wav {
                Some(session_dir.join("audio.wav"))
            } else {
                None
            };

            let threads = match spawn_capture_threads(
                cfg.capture_mode,
                cfg.mic_device.clone(),
                cfg.monitor_device.clone(),
                cfg.chunk_mode,
                cfg.vad_threshold,
                stop_flag.clone(),
                chunk_tx,
                event_tx.clone(),
                wav_path,
            ) {
                Ok(t) => t,
                Err(e) => {
                    status_msg.set_text(&format!("録音開始エラー: {e}"));
                    return;
                }
            };

            let client = http_client.clone();
            let ledger_c = ledger.clone();
            let tx_c = event_tx.clone();
            let rec_c = recorder.clone();
            rt.spawn(async move {
                run_pipeline(client, cfg, ledger_c, chunk_rx, tx_c, rec_c).await;
            });

            *active_recording.borrow_mut() = Some(RecordingSession {
                stop_flag,
                threads,
                session_dir: session_dir.clone(),
            });
            rec_btn_clone.set_label("録音停止");
            rec_btn_clone.remove_css_class("suggested-action");
            rec_btn_clone.add_css_class("destructive-action");
            state_label.set_text("[録音中]");
            let _ = event_tx.try_send(AppEvent::RecordingStarted {
                session_dir: session_dir.to_string_lossy().into_owned(),
            });
        });
    }

    // Subtitle window toggle button
    {
        let subtitle_win = subtitle_win.clone();
        let sub_win_btn_c = sub_win_btn.clone();
        sub_win_btn.connect_clicked(move |_| {
            subtitle_win.toggle();
            if subtitle_win.is_visible() {
                sub_win_btn_c.set_label("字幕ウィンドウを閉じる");
            } else {
                sub_win_btn_c.set_label("字幕ウィンドウを開く");
            }
        });
    }

    // Action buttons
    {
        let do_summarize = do_summarize.clone();
        btn_summarize.connect_clicked(move |_| do_summarize());
    }
    {
        let do_save_local = do_save_local.clone();
        btn_save.connect_clicked(move |_| {
            let _ = do_save_local();
        });
    }
    {
        let do_sync_drive = do_sync_drive.clone();
        btn_sync.connect_clicked(move |_| do_sync_drive());
    }
    {
        let utterances = utterances.clone();
        let summary_view = summary_view.clone();
        let render = render_transcript_and_captions.clone();
        let status_msg = status_msg.clone();
        let config = config.clone();
        let subtitle_win = subtitle_win.clone();
        btn_sample.connect_clicked(move |_| {
            // Ensure sample translation languages appear clearly even if user only enabled "en".
            let mut cfg = config.borrow_mut();
            for lang in ["en", "zh-Hans"] {
                if !cfg.target_langs.iter().any(|x| x == lang) {
                    cfg.target_langs.push(lang.to_string());
                }
            }
            let langs = cfg.normalized_target_langs();
            drop(cfg);
            subtitle_win.set_target_langs(langs);
            *utterances.borrow_mut() = sample_utterances();
            summary_view.buffer().set_text(
                "## 概要\n[見本データ] 会議文字起こし・翻訳コストの比較メモ。\n\n## 主な論点と決定事項\n- Azure Translator F0 無料枠（月200万文字）によりLLMトークン消費ゼロで多言語同時翻訳。\n- Groq Whisper Turbo の10秒バッチ最適化でSTTを約$0.04/hに抑制。\n\n## アクションアイテム\n- 設定・上限タブでAPIキーまたは無料枠プリセットを登録する。",
            );
            status_msg.set_text("[見本] サンプルデータを読み込みました（API課金なし）");
            render();
        });
    }
    {
        let utterances = utterances.clone();
        let summary_view = summary_view.clone();
        let render = render_transcript_and_captions.clone();
        let last_session_dir = last_session_dir.clone();
        let status_msg = status_msg.clone();
        btn_clear.connect_clicked(move |_| {
            utterances.borrow_mut().clear();
            summary_view.buffer().set_text("");
            *last_session_dir.borrow_mut() = None;
            status_msg.set_text("クリアしました");
            render();
        });
    }

    // --- Event Loop (async-channel -> GTK main thread, 0% idle CPU) ---
    {
        let utterances = utterances.clone();
        let render = render_transcript_and_captions.clone();
        let render_usage = render_usage.clone();
        let level_bar = level_bar.clone();
        let status_msg = status_msg.clone();
        let summary_view = summary_view.clone();
        let stop_recording = stop_recording.clone();

        glib::spawn_future_local(async move {
            while let Ok(event) = event_rx.recv().await {
                match event {
                    AppEvent::Level { rms } => {
                        level_bar.set_value((rms as f64).clamp(0.0, 0.25));
                    }
                    AppEvent::RecordingStarted { session_dir } => {
                        status_msg.remove_css_class("ep-error-text");
                        status_msg.set_text(&format!("録音中 → {session_dir}"));
                    }
                    AppEvent::UtteranceAdded(u) => {
                        utterances.borrow_mut().push(u);
                        render();
                    }
                    AppEvent::UtteranceTranslated { id, translations } => {
                        if let Some(u) = utterances.borrow_mut().iter_mut().find(|x| x.id == id) {
                            for (k, v) in translations {
                                u.translations.insert(k, v);
                            }
                        }
                        render();
                    }
                    AppEvent::SummaryReady { summary } => {
                        summary_view.buffer().set_text(&summary);
                    }
                    AppEvent::BudgetUpdated(snap) => {
                        render_usage(&snap);
                    }
                    AppEvent::Status(msg) => {
                        status_msg.remove_css_class("ep-error-text");
                        status_msg.set_text(&msg);
                    }
                    AppEvent::Error(err) => {
                        status_msg.add_css_class("ep-error-text");
                        status_msg.set_text(&err);
                    }
                    AppEvent::CapTriggered {
                        message,
                        stop_recording: should_stop,
                    } => {
                        status_msg.add_css_class("ep-error-text");
                        status_msg.set_text(&message);
                        if should_stop {
                            stop_recording();
                        }
                    }
                    AppEvent::SavedLocal { dir } => {
                        status_msg.remove_css_class("ep-error-text");
                        status_msg.set_text(&format!("[保存済] {dir}"));
                    }
                    AppEvent::SyncedDrive { remote_path } => {
                        status_msg.remove_css_class("ep-error-text");
                        status_msg.set_text(&format!("[Drive同期済] {remote_path}"));
                    }
                }
            }
        });
    }

    // Load sample data immediately if --demo was requested.
    if demo_mode {
        *utterances.borrow_mut() = sample_utterances();
        summary_view.buffer().set_text(
            "## 概要\n[見本データ] 会議文字起こし・翻訳コストの比較メモ。\n\n## 主な論点と決定事項\n- Azure Translator F0 無料枠（月200万文字）によりLLMトークン消費ゼロで多言語同時翻訳。\n- Groq Whisper Turbo の10秒バッチ最適化でSTTを約$0.04/hに抑制。",
        );
        status_msg.set_text("[見本] デモモードで起動中（API課金なし）");
        let mut cfg = config.borrow_mut();
        for lang in ["en", "zh-Hans"] {
            if !cfg.target_langs.iter().any(|x| x == lang) {
                cfg.target_langs.push(lang.to_string());
            }
        }
        let langs = cfg.normalized_target_langs();
        drop(cfg);
        subtitle_win.set_target_langs(langs);
    }

    render_transcript_and_captions();

    // Ensure capture threads shut down cleanly on window close.
    let active_for_close = active_recording.clone();
    let config_for_close = config.clone();
    let sub_win_for_close = subtitle_win.clone();
    window.connect_close_request(move |_| {
        if let Some(session) = active_for_close.borrow_mut().take() {
            session.stop_flag.store(true, Ordering::Relaxed);
            for h in session.threads {
                let _ = h.join();
            }
        }
        let scale_str = sub_win_for_close.current_scale().to_config_str().to_string();
        config_for_close.borrow_mut().subtitle_font_scale = scale_str;
        glib::Propagation::Proceed
    });

    window.present();
}

// Keep unused import warning clean if needed.
#[allow(dead_code)]
fn _unused_map(_: BTreeMap<String, String>) {}
