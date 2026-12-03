//! Shared drag-and-drop board page (kanban boards and the CRM pipeline).

use serde::Serialize;
use serde_json::Value;

/// A column of cards, rendered by `site::app.board`.
#[derive(Serialize)]
pub struct BoardColumn {
    pub id: String,
    pub name: String,
    pub cards: Vec<Card>,
}

#[derive(Serialize)]
pub struct Card {
    pub id: String,
    pub title: String,
    pub meta: String,
    pub badge: String,
    pub tone: String,
    pub url: String,
}

/// Body of the JSON `POST` sent by `ui.js` when a card is dropped.
#[laravel::input]
#[validate(anyone)]

pub struct MoveInput {
    #[validate(required, max_length(32))]
    pub task: String,
    #[validate(required, max_length(64))]
    pub column: String,
    #[validate(min_value(0), max_value(10000))]
    pub position: u32,
}

pub fn text(value: &serde_json::Map<String, Value>, key: &str) -> String {
    crate::data::text(value, key).to_owned()
}
