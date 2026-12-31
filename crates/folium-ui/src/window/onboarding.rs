use gtk4::prelude::*;

use crate::i18n::I18n;

pub(super) fn build_onboarding(stack: &gtk4::Stack, i18n: &I18n) {
    // Onboarding view.
    let onboarding_box = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .valign(gtk4::Align::Center)
        .halign(gtk4::Align::Center)
        .spacing(16)
        .margin_top(32)
        .margin_bottom(48)
        .margin_start(32)
        .margin_end(32)
        .build();

    let ob_title = gtk4::Label::builder()
        .label(i18n.t("onboarding.title"))
        .css_classes(["title-1"])
        .build();
    let ob_desc = gtk4::Label::builder()
        .label(i18n.t("onboarding.desc"))
        .css_classes(["dim-label"])
        .build();
    let ob_default_btn = gtk4::Button::builder()
        .label(i18n.t("onboarding.use_default"))
        .css_classes(["suggested-action", "pill"])
        .build();
    let ob_choose_btn = gtk4::Button::builder()
        .label(i18n.t("onboarding.choose_folder"))
        .css_classes(["pill"])
        .build();

    onboarding_box.append(&ob_title);
    onboarding_box.append(&ob_desc);
    onboarding_box.append(&ob_default_btn);
    onboarding_box.append(&ob_choose_btn);
    stack.add_named(&onboarding_box, Some("onboarding"));
}
