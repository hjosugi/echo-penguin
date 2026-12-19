use gtk4::gdk::Display;
use gtk4::{CssProvider, STYLE_PROVIDER_PRIORITY_APPLICATION};

/// Role-based typography tokens and accessible flat surfaces (no gradients/glow/heavy shadows).
pub const APP_CSS: &str = r#"
.ep-title {
    font-size: 1.75rem;
    font-weight: 700;
    line-height: 1.3;
}

.ep-section-heading {
    font-size: 1.25rem;
    font-weight: 600;
    line-height: 1.4;
}

.ep-body {
    font-size: 1rem;
    font-weight: 400;
    line-height: 1.6;
}

.ep-meta {
    font-size: 0.875rem;
    font-weight: 400;
    line-height: 1.5;
    opacity: 0.82;
}

.ep-status-strip {
    padding: 8px 14px;
    border-bottom: 1px solid alpha(currentColor, 0.14);
}

.ep-action-bar {
    padding: 8px 14px;
    border-bottom: 1px solid alpha(currentColor, 0.12);
}

.ep-utterance-row {
    padding: 10px 4px;
    border-bottom: 1px solid alpha(currentColor, 0.12);
}

.ep-trans-line {
    font-size: 1rem;
    line-height: 1.6;
    opacity: 0.88;
}

.ep-summary-view {
    font-size: 1rem;
    padding: 10px;
}

.ep-warn-text {
    color: #b45309;
    font-weight: 600;
}

.ep-error-text {
    color: #b91c1c;
    font-weight: 600;
}

.ep-ok-text {
    color: #166534;
    font-weight: 600;
}

.ep-subtitle-surface {
    background-color: #111318;
    color: #f5f7fa;
}

.ep-subtitle-toolbar {
    background-color: #1a1d24;
    color: #e5e9f0;
    border-bottom: 1px solid #2c313c;
    padding: 6px 10px;
}

.ep-subtitle-toolbar button {
    background-color: #262b35;
    color: #f5f7fa;
    border: 1px solid #3c4352;
    border-radius: 4px;
    padding: 4px 10px;
    box-shadow: none;
    background-image: none;
}

.ep-subtitle-toolbar button:hover {
    background-color: #323846;
}

.ep-sub-meta {
    color: #b8c2d0;
    font-size: 0.875rem;
    line-height: 1.4;
}

.ep-sub-orig {
    color: #f5f7fa;
    font-weight: 600;
    line-height: 1.5;
}

.ep-sub-trans {
    color: #c8d1dc;
    font-weight: 400;
    line-height: 1.5;
}

.ep-scale-md {
    font-size: 1.25rem;
}

.ep-scale-lg {
    font-size: 1.55rem;
}

.ep-scale-xl {
    font-size: 1.95rem;
}

.ep-sub-trans.ep-scale-md {
    font-size: 1rem;
}

.ep-sub-trans.ep-scale-lg {
    font-size: 1.2rem;
}

.ep-sub-trans.ep-scale-xl {
    font-size: 1.45rem;
}

.ep-settings-section {
    padding: 12px 0;
    border-bottom: 1px solid alpha(currentColor, 0.14);
}
"#;

pub fn install_css() {
    let provider = CssProvider::new();
    provider.load_from_string(APP_CSS);
    if let Some(display) = Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
