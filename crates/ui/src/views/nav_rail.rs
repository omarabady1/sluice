//! 56px unlabelled Signal Scope icon rail with 2px left-edge accent line,
//! accessible labels, and right-aligned hover tooltips.

use rune::{Cursor, El, Icon, col, el, icon, row};
use rune_kit::{Placement, Tooltip};

use crate::state::{AppState, Tab};
use crate::theme::{NetTheme, icons};

/// Renders the fixed 56px precision icon rail on the left edge of the window.
pub fn nav_rail(s: &AppState, t: &NetTheme, layer: &mut Vec<El>) -> El {
    let brand_mark = el()
        .key("nav-brand")
        .w_full()
        .h(46.0)
        .center()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(icon(&icons::BRAND_SCOPE, 22.0).color(t.accent_down));

    let has_alert_dot =
        !s.recent_fired.is_empty() || s.enabled_alerts_count() > 0;
    let rules_tip = if s.rules.is_empty() {
        "Rules".to_string()
    } else {
        format!("Rules ({})", s.rules.len())
    };
    let alerts_count = s.enabled_alerts_count();
    let alerts_tip = if alerts_count == 0 {
        "Alerts".to_string()
    } else {
        format!("Alerts ({alerts_count})")
    };

    let primary_group = col()
        .w_full()
        .pt(8.0)
        .gap(4.0)
        .child(rail_btn(
            s,
            Tab::Live,
            "Live",
            "Live traffic",
            &icons::ACTIVITY,
            false,
            t,
            layer,
        ))
        .child(rail_btn(
            s,
            Tab::Rules,
            "Rules",
            &rules_tip,
            &icons::SLIDERS,
            false,
            t,
            layer,
        ))
        .child(rail_btn(
            s,
            Tab::Usage,
            "Usage",
            "Usage history",
            &icons::CHART_BAR,
            false,
            t,
            layer,
        ))
        .child(rail_btn(
            s,
            Tab::Alerts,
            "Alerts",
            &alerts_tip,
            &icons::BELL,
            has_alert_dot,
            t,
            layer,
        ));

    let bottom_group = col()
        .w_full()
        .pb(10.0)
        .gap(8.0)
        .items_center()
        .child(el().w(24.0).h(1.0).fill(t.border))
        .child(rail_btn(
            s,
            Tab::Settings,
            "Settings",
            "Settings",
            &icons::SETTINGS,
            false,
            t,
            layer,
        ));

    col()
        .key("nav-rail")
        .w(56.0)
        .h_full()
        .fill(t.bg_rail)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.border)
        .justify_between()
        .child(col().w_full().child(brand_mark).child(primary_group))
        .child(bottom_group)
}

#[allow(clippy::too_many_arguments)]
fn rail_btn(
    s: &AppState,
    tab: Tab,
    key_name: &str,
    tip_text: &str,
    glyph: &'static Icon,
    show_dot: bool,
    t: &NetTheme,
    layer: &mut Vec<El>,
) -> El {
    let active = s.active_tab == tab;
    let hovered = s.hovered_nav_tab == Some(tab);
    let icon_color = if active { t.text_primary } else { t.text_muted };

    let edge_bar = el().w(2.0).h(22.0).fill(if active {
        t.accent_down
    } else {
        rune::Color::TRANSPARENT
    });

    let mut glyph_box = el()
        .grow(1.0)
        .h_full()
        .center()
        .child(icon(glyph, 16.0).color(icon_color));

    if show_dot {
        let dot_color = if !s.recent_fired.is_empty() {
            t.accent_warn
        } else {
            t.accent_down
        };
        glyph_box = glyph_box.child(
            el().size(5.0, 5.0)
                .radius(2.5)
                .fill(dot_color)
                .absolute(34.0, 9.0),
        );
    }

    let trigger = row()
        .key(format!("nav-{}", key_name.to_lowercase()))
        .role("tab")
        .label(key_name.to_string())
        .checked(active)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .w_full()
        .h(40.0)
        .center_y()
        .hover_fill(t.bg_card_hover)
        .on_hover_change(move |state: &mut AppState, inside, _| {
            if inside {
                state.hovered_nav_tab = Some(tab);
            } else if state.hovered_nav_tab == Some(tab) {
                state.hovered_nav_tab = None;
            }
        })
        .on_press(move |state: &mut AppState| state.select_tab(tab))
        .child(edge_bar)
        .child(glyph_box);

    Tooltip::new(format!("tip-nav-{}", key_name.to_lowercase()))
        .trigger(trigger)
        .text(&t.kit, tip_text.to_string())
        .open(hovered)
        .placement(Placement::Right)
        .gutter(8.0)
        .build(&t.kit, layer)
}
