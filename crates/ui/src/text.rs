//! The English interface dictionary of the kit macros (`ui_text.<key>` in templates).
//!
//! UI8Kit rule 04: interface words come from a dictionary or props, never from literals in the
//! composition. A translation is another table with the same keys.

/// `(key, text)` pairs, exposed to templates as the `ui_text` map.
pub const EN: &[(&str, &str)] = &[
    ("empty_option", "—"),
    ("md_mode", "Editor mode"),
    ("md_formatting", "Formatting"),
    ("md_write", "Write"),
    ("md_preview", "Preview"),
    ("md_bold", "Bold"),
    ("md_bold_glyph", "B"),
    ("md_italic", "Italic"),
    ("md_italic_glyph", "I"),
    ("md_heading", "Heading"),
    ("md_heading_glyph", "H"),
    ("md_link", "Link"),
    ("md_link_glyph", "Link"),
    ("md_list", "Bulleted list"),
    ("md_list_glyph", "List"),
    ("md_code", "Code"),
    ("md_code_glyph", "Code"),
    ("pagination", "Pagination"),
    ("total", "total"),
    ("page", "page"),
    ("of", "of"),
    ("previous", "Previous"),
    ("next", "Next"),
    ("skip_to_content", "Skip to content"),
    ("theme_toggle", "Dark mode"),
];
