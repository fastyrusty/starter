//! The read operations REST and MCP share: the same filters, the same visibility rules.

use serde_json::{Value, json};

use crate::ManagedState;
use crate::adapter::{Comment, Entry, EntryFilter, List, PUBLIC, PUBLISHED, Term, page_of};
use crate::tokens::{Token, can};

/// A list request: filters and paging.
#[derive(Default)]
pub(crate) struct Query {
    pub kind: String,
    pub status: String,
    pub locale: String,
    pub visibility: String,
    pub q: String,
    pub taxonomy: String,
    pub entry_id: String,
    pub role: String,
    pub customer_email: String,
    pub page: usize,
    pub per_page: usize,
}

impl ManagedState {
    pub(crate) fn other_locale(&self, l: &str) -> bool {
        !l.is_empty() && l != self.locale
    }

    pub(crate) async fn list_entries(
        &self,
        tok: Option<&Token>,
        q: &Query,
    ) -> laravel::Result<List<Entry>> {
        let f = EntryFilter {
            kind: q.kind.clone(),
            q: q.q.clone(),
            drafts: can(tok, "entries:read"),
            status: q.status.clone(),
            ..EntryFilter::default()
        };
        let hidden = self.other_locale(&q.locale)
            || (!q.visibility.is_empty() && q.visibility != PUBLIC)
            || (!f.drafts && !f.status.is_empty() && f.status != PUBLISHED);
        let all = if hidden {
            Vec::new()
        } else {
            self.entries_of(&f).await?
        };
        Ok(page_of(q.page, q.per_page, &all))
    }

    pub(crate) async fn get_entry(
        &self,
        tok: Option<&Token>,
        id: &str,
    ) -> laravel::Result<Option<Entry>> {
        let f = EntryFilter {
            id: id.to_owned(),
            drafts: can(tok, "entries:read"),
            ..EntryFilter::default()
        };
        Ok(self.entries_of(&f).await?.into_iter().next())
    }

    pub(crate) async fn list_terms(&self, q: &Query) -> laravel::Result<List<Term>> {
        let all = if self.other_locale(&q.locale) {
            Vec::new()
        } else {
            self.terms_of(&q.taxonomy, "").await?
        };
        Ok(page_of(q.page, q.per_page, &all))
    }

    pub(crate) async fn get_term(&self, id: &str) -> laravel::Result<Option<Term>> {
        Ok(self.terms_of("", id).await?.into_iter().next())
    }

    pub(crate) async fn list_comments(
        &self,
        tok: Option<&Token>,
        q: &Query,
    ) -> laravel::Result<List<Comment>> {
        let all = if self.other_locale(&q.locale) {
            Vec::new()
        } else {
            self.comments_of(can(tok, "comments:read"), &q.entry_id, "", &q.status)
                .await?
        };
        Ok(page_of(q.page, q.per_page, &all))
    }

    pub(crate) async fn get_comment(
        &self,
        tok: Option<&Token>,
        id: &str,
    ) -> laravel::Result<Option<Comment>> {
        Ok(self
            .comments_of(can(tok, "comments:read"), "", id, "")
            .await?
            .into_iter()
            .next())
    }

    /// The UI strings of the site's locale (`None` for another locale).
    pub(crate) fn dictionary(&self, locale: &str) -> Option<Value> {
        if self.other_locale(locale) {
            return None;
        }
        Some(json!({"locale": self.locale, "messages": {}}))
    }
}
