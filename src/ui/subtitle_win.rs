use crate::models::Utterance;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, Box as GtkBox, Button, Orientation, ScrolledWindow, Window, WindowHandle,
};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SubtitleScale {
    Standard,
    Large,
    ExtraLarge,
}

impl SubtitleScale {
    pub fn css_class(self) -> &'static str {
        match self {
            SubtitleScale::Standard => "ep-scale-md",
            SubtitleScale::Large => "ep-scale-lg",
            SubtitleScale::ExtraLarge => "ep-scale-xl",
        }
    }

    pub fn from_config(s: &str) -> Self {
        match s {
            "standard" | "md" => SubtitleScale::Standard,
            "xl" | "xlarge" => SubtitleScale::ExtraLarge,
            _ => SubtitleScale::Large,
        }
    }

    pub fn to_config_str(self) -> &'static str {
        match self {
            SubtitleScale::Standard => "standard",
            SubtitleScale::Large => "large",
            SubtitleScale::ExtraLarge => "xl",
        }
    }
}

#[derive(Clone)]
pub struct SubtitleWindow {
    window: Window,
    content_box: GtkBox,
    scale: Rc<RefCell<SubtitleScale>>,
    last_utterance: Rc<RefCell<Option<Utterance>>>,
    target_langs: Rc<RefCell<Vec<String>>>,
}

impl SubtitleWindow {
    pub fn new(app: &Application, initial_scale: SubtitleScale, target_langs: Vec<String>) -> Self {
        let window = Window::builder()
            .application(app)
            .title("echo-penguin 字幕")
            .default_width(820)
            .default_height(190)
            .decorated(false)
            .build();
        window.set_size_request(300, 110);
        window.add_css_class("ep-subtitle-surface");

        // Keep window alive on close (just hide it so toggling works instantly).
        let win_clone = window.clone();
        window.connect_close_request(move |_| {
            win_clone.set_visible(false);
            glib::Propagation::Stop
        });

        let root = GtkBox::new(Orientation::Vertical, 0);
        root.add_css_class("ep-subtitle-surface");

        // Compact draggable toolbar.
        let handle = WindowHandle::new();
        let toolbar = GtkBox::new(Orientation::Horizontal, 6);
        toolbar.add_css_class("ep-subtitle-toolbar");

        let title = gtk4::Label::new(Some("字幕ウィンドウ"));
        title.add_css_class("ep-sub-meta");
        title.set_hexpand(true);
        title.set_xalign(0.0);
        title.set_ellipsize(gtk4::pango::EllipsizeMode::End);

        let btn_md = Button::with_label("標準");
        let btn_lg = Button::with_label("大");
        let btn_xl = Button::with_label("特大");
        let btn_close = Button::with_label("閉じる");

        toolbar.append(&title);
        toolbar.append(&btn_md);
        toolbar.append(&btn_lg);
        toolbar.append(&btn_xl);
        toolbar.append(&btn_close);
        handle.set_child(Some(&toolbar));
        root.append(&handle);

        let scroll = ScrolledWindow::builder()
            .hscrollbar_policy(gtk4::PolicyType::Never)
            .vscrollbar_policy(gtk4::PolicyType::Automatic)
            .vexpand(true)
            .hexpand(true)
            .build();

        let content_box = GtkBox::new(Orientation::Vertical, 6);
        content_box.set_margin_start(16);
        content_box.set_margin_end(16);
        content_box.set_margin_top(12);
        content_box.set_margin_bottom(12);
        content_box.set_valign(Align::Center);
        scroll.set_child(Some(&content_box));
        root.append(&scroll);

        window.set_child(Some(&root));

        let scale_rc = Rc::new(RefCell::new(initial_scale));
        let last_rc = Rc::new(RefCell::new(None));
        let langs_rc = Rc::new(RefCell::new(target_langs));

        let inst = Self {
            window: window.clone(),
            content_box,
            scale: scale_rc,
            last_utterance: last_rc,
            target_langs: langs_rc,
        };
        inst.render();

        let inst_md = inst.clone();
        btn_md.connect_clicked(move |_| {
            *inst_md.scale.borrow_mut() = SubtitleScale::Standard;
            inst_md.render();
        });
        let inst_lg = inst.clone();
        btn_lg.connect_clicked(move |_| {
            *inst_lg.scale.borrow_mut() = SubtitleScale::Large;
            inst_lg.render();
        });
        let inst_xl = inst.clone();
        btn_xl.connect_clicked(move |_| {
            *inst_xl.scale.borrow_mut() = SubtitleScale::ExtraLarge;
            inst_xl.render();
        });
        let win_hide = window;
        btn_close.connect_clicked(move |_| {
            win_hide.set_visible(false);
        });

        inst
    }

    pub fn toggle(&self) {
        let show = !self.window.is_visible();
        self.window.set_visible(show);
        if show {
            self.window.present();
        }
    }

    pub fn is_visible(&self) -> bool {
        self.window.is_visible()
    }

    pub fn set_target_langs(&self, langs: Vec<String>) {
        *self.target_langs.borrow_mut() = langs;
        self.render();
    }

    pub fn update(&self, utterance: Option<Utterance>) {
        *self.last_utterance.borrow_mut() = utterance;
        self.render();
    }

    pub fn current_scale(&self) -> SubtitleScale {
        *self.scale.borrow()
    }

    fn render(&self) {
        while let Some(child) = self.content_box.first_child() {
            self.content_box.remove(&child);
        }

        let scale_cls = self.scale.borrow().css_class();
        let langs = self.target_langs.borrow().clone();
        let maybe_utt = self.last_utterance.borrow().clone();

        let Some(u) = maybe_utt else {
            let empty = gtk4::Label::new(Some("音声を待機中です。録音開始または見本データ読み込みで字幕を表示します。"));
            empty.set_wrap(true);
            empty.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
            empty.set_xalign(0.0);
            empty.add_css_class("ep-sub-meta");
            self.content_box.append(&empty);
            return;
        };

        let meta = gtk4::Label::new(Some(&format!(
            "[{}] {}",
            Utterance::format_mm_ss(u.start_ms),
            u.display_speaker()
        )));
        meta.set_xalign(0.0);
        meta.add_css_class("ep-sub-meta");
        self.content_box.append(&meta);

        let orig = gtk4::Label::new(Some(u.text.trim()));
        orig.set_wrap(true);
        orig.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
        orig.set_xalign(0.0);
        orig.set_selectable(true);
        orig.add_css_class("ep-sub-orig");
        orig.add_css_class(scale_cls);
        self.content_box.append(&orig);

        for lang in &langs {
            if let Some(tr) = u.translations.get(lang) {
                if !tr.trim().is_empty() {
                    let lbl = gtk4::Label::new(Some(&format!("[{lang}] {}", tr.trim())));
                    lbl.set_wrap(true);
                    lbl.set_wrap_mode(gtk4::pango::WrapMode::WordChar);
                    lbl.set_xalign(0.0);
                    lbl.set_selectable(true);
                    lbl.add_css_class("ep-sub-trans");
                    lbl.add_css_class(scale_cls);
                    self.content_box.append(&lbl);
                }
            }
        }
    }
}
