//! The kit macros rendered in a bare MiniJinja environment: user values are escaped (they never
//! reach a primitive's trusted `children` raw), and the output uses the UI8Kit parts.

use laravel::view::minijinja::{AutoEscape, Environment, Value};

fn env() -> Environment<'static> {
    let mut env = Environment::new();
    env.set_auto_escape_callback(|_| AutoEscape::Html);
    ui8kit_minijinja::register(&mut env);
    env.add_global("ui_text", Value::from_iter(crate::text::EN.iter().copied()));
    env.add_function("error", |name: String| {
        if name == "bad" {
            "<b>x</b> is invalid".to_owned()
        } else {
            String::new()
        }
    });
    for (name, source) in [
        ("ui::components", include_str!("../views/components.html")),
        ("ui::icons", include_str!("../views/icons.html")),
    ] {
        if let Err(err) = env.add_template(name, source) {
            panic!("{name}: {err}");
        }
    }
    env
}

fn render(source: &str) -> String {
    let env = env();
    let template = format!(r#"{{% import "ui::components" as ui %}}{source}"#);
    match env.render_str(&template, ()) {
        Ok(html) => html,
        Err(err) => panic!("{source}: {err:#}"),
    }
}

const EVIL: &str = "<script>alert(1)</script>";

#[test]
fn user_values_are_escaped_in_every_macro() {
    for call in [
        "ui.badge(v)",
        "ui.badge(v, 'success')",
        "ui.alert(v, 'danger')",
        "ui.label(v, 'f', true)",
        "ui.button(v, href='/x')",
        "ui.input('n', v)",
        "ui.textarea('n', v)",
        "ui.select('n', [{'value': v, 'label': v}], v)",
        "ui.checkbox('n', v)",
        "ui.field_error('bad')",
        "ui.help(v, 'h')",
        "ui.stat(v, v, v)",
        "ui.empty(v, v, '/x')",
        "ui.image('', v)",
        "ui.avatar(v)",
        "ui.nav_link(v, '/x', true)",
    ] {
        let html = render(&format!("{{% set v = {EVIL:?} %}}{{{{ {call} }}}}"));
        assert!(
            !html.contains("<script>") && !html.contains("<b>x"),
            "{call}: {html}"
        );
    }
}

#[test]
fn macros_render_ui8kit_parts() {
    let html = render(r#"{{ ui.button("Save", type="submit", icon_name="plus") }}"#);
    assert!(html.contains(r#"type="submit""#) && html.contains(r#"data-slot="button""#));
    assert!(html.contains(r#"data-lucide="plus""#), "{html}");
    let html = render(r#"{% from "ui::icons" import icon %}{{ icon("dashboard") }}"#);
    assert!(html.contains(r#"data-lucide="layout-dashboard""#), "{html}");
    let html = render(r#"{{ ui.theme_toggle() }}"#);
    assert!(
        html.contains(r#"data-ui8kit="theme-toggle""#) && html.contains(r#"aria-pressed="false""#)
    );
    let html = render(r#"{{ ui.pagination(2, 3, 30, "/x?") }}"#);
    assert!(
        html.contains("30 total · page 2 of 3") && html.contains(r#"page=1""#),
        "{html}"
    );
    let html = render(
        r#"{{ ui.select("s", [{"value": 1, "label": "One"}, {"value": 2, "label": "Two"}], "2") }}"#,
    );
    let two = html.split(r#"value="2""#).nth(1).unwrap_or_default();
    assert!(two.trim_start().starts_with("selected"), "{html}");
}
