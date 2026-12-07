//! The site graph (not in Codex): the routes, record types and records of the site and how they
//! connect. Studio draws it; agents read it with `get_graph`. Drafts appear only for a reader with
//! `entries:read`. The Go twin is `internal/managed/graph.go`.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;

use crate::ManagedState;
use crate::adapter::{EntryFilter, SOURCES};

/// One node: a route (`route:/`), a record type (`type:post`), an entry or a term (their ids).
#[derive(Clone, Debug, Serialize)]
pub struct GraphNode {
    pub id: String,
    /// `route`, `type`, `entry` or `term`.
    #[serde(rename = "type")]
    pub node_type: &'static str,
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub excerpt: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cover: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub updated_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub entry_id: String,
}

impl GraphNode {
    fn new(id: &str, node_type: &'static str, label: &str) -> Self {
        Self {
            id: id.to_owned(),
            node_type,
            label: label.to_owned(),
            kind: String::new(),
            url: String::new(),
            status: String::new(),
            title: String::new(),
            excerpt: String::new(),
            cover: String::new(),
            updated_at: String::new(),
            entry_id: String::new(),
        }
    }
}

/// Ties two nodes: `parent` (route tree), `type`, `menu` (primary navigation), `category`, `tag`,
/// `link` (an internal link in an entry's Markdown).
#[derive(Clone, Debug, Serialize, PartialEq, Eq, Hash)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
    pub kind: String,
}

/// `GET /api/v1/graph`.
#[derive(Clone, Debug, Serialize)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub stats: BTreeMap<String, usize>,
}

/// The route an entry kind hangs under (`/` for posts and pages: the blog home lists posts).
fn section_of(kind: &str) -> &'static str {
    match kind {
        "service" => "/services",
        "case" => "/cases",
        _ => "/",
    }
}

fn term_url(taxonomy: &str) -> &'static str {
    match taxonomy {
        "category" => "/categories/",
        "tag" => "/tags/",
        _ => "",
    }
}

/// The internal links of Markdown or HTML: `](/path` and `href="/path"` (query and fragment cut).
pub(crate) fn internal_links(text: &str) -> Vec<String> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let (start, quoted) = if b[i..].starts_with(b"](/") {
            (i + 2, false)
        } else if b[i..].starts_with(b"href=\"/") {
            (i + 6, true)
        } else {
            i += 1;
            continue;
        };
        let mut j = start;
        while j < b.len() {
            let c = b[j];
            let stop = if quoted {
                matches!(c, b'"' | b'#' | b'?')
            } else {
                matches!(c, b')' | b'#' | b'?' | b'"') || c.is_ascii_whitespace()
            };
            if stop {
                break;
            }
            j += 1;
        }
        // href needs its closing quote; a link in Markdown does not need its closing bracket.
        if (!quoted || matches!(b.get(j), Some(b'"' | b'#' | b'?')))
            && let Ok(path) = std::str::from_utf8(&b[start..j])
        {
            out.push(path.to_owned());
        }
        i = j.max(i + 1);
    }
    out
}

struct Builder {
    nodes: Vec<GraphNode>,
    edges: Vec<GraphEdge>,
    seen: HashSet<String>,
    edge_set: HashSet<GraphEdge>,
    by_url: HashMap<String, String>,
}

impl Builder {
    fn add(&mut self, n: GraphNode) {
        if !self.seen.insert(n.id.clone()) {
            return;
        }
        if !n.url.is_empty() {
            self.by_url.insert(n.url.clone(), n.id.clone());
        }
        self.nodes.push(n);
    }

    fn link(&mut self, src: &str, dst: &str, kind: &str) {
        let e = GraphEdge {
            source: src.to_owned(),
            target: dst.to_owned(),
            kind: kind.to_owned(),
        };
        if src != dst
            && self.seen.contains(src)
            && self.seen.contains(dst)
            && self.edge_set.insert(e.clone())
        {
            self.edges.push(e);
        }
    }

    fn route(&mut self, path: &str) -> String {
        let id = format!("route:{path}");
        if !self.seen.contains(&id) {
            let mut n = GraphNode::new(&id, "route", path);
            n.url = path.to_owned();
            self.add(n);
            if path != "/" {
                self.link("route:/", &id, "parent");
            }
        }
        id
    }
}

impl ManagedState {
    pub(crate) async fn graph_of(&self, drafts: bool) -> laravel::Result<Graph> {
        let entries = self
            .entries_of(&EntryFilter {
                drafts,
                ..EntryFilter::default()
            })
            .await?;
        let terms = self.terms_of("", "").await?;
        let menu = self.primary_menu().await?;
        let mut g = Builder {
            nodes: Vec::new(),
            edges: Vec::new(),
            seen: HashSet::new(),
            edge_set: HashSet::new(),
            by_url: HashMap::new(),
        };
        let mut stats: BTreeMap<String, usize> = BTreeMap::new();
        g.route("/");
        for e in &entries {
            let url = SOURCES
                .iter()
                .find(|s| s.kind == e.kind)
                .map(|s| format!("{}{}", s.url, e.slug))
                .unwrap_or_default();
            let mut n = GraphNode::new(&e.id, "entry", &e.title);
            n.title.clone_from(&e.title);
            n.kind.clone_from(&e.kind);
            n.url = url;
            n.status.clone_from(&e.status);
            n.excerpt.clone_from(&e.excerpt);
            n.updated_at.clone_from(&e.updated_at);
            n.entry_id.clone_from(&e.id);
            if let Some(c) = e.metadata.get("cover_image").and_then(|m| m.value.as_str()) {
                n.cover = c.to_owned();
            }
            g.add(n);
            let typ = format!("type:{}", e.kind);
            let mut tn = GraphNode::new(&typ, "type", &e.kind);
            tn.kind.clone_from(&e.kind);
            g.add(tn);
            g.link(&typ, &e.id, "type");
            let section = g.route(section_of(&e.kind));
            g.link(&section, &e.id, "parent");
            *stats.entry(e.kind.clone()).or_default() += 1;
        }
        for t in &terms {
            let prefix = term_url(&t.taxonomy_id);
            let mut n = GraphNode::new(&t.id, "term", &t.name);
            n.title.clone_from(&t.name);
            n.kind.clone_from(&t.taxonomy_id);
            if !prefix.is_empty() {
                n.url = format!("{prefix}{}", t.slug);
            }
            n.updated_at.clone_from(&t.updated_at);
            g.add(n);
            if t.taxonomy_id == "category" {
                let r = g.route("/categories");
                g.link(&r, &t.id, "parent");
            }
            *stats.entry(t.taxonomy_id.clone()).or_default() += 1;
        }
        for e in &entries {
            for r in &e.terms {
                g.link(&e.id, &r.term_id, &r.taxonomy);
            }
        }
        for it in &menu.items {
            if let Some(t) = &it.target {
                g.link("route:/", &t.id, "menu");
            }
        }
        for e in &entries {
            let Some(content) = &e.content else { continue };
            for path in internal_links(content) {
                let path = if path == "/" {
                    path
                } else {
                    path.trim_end_matches('/').to_owned()
                };
                if let Some(id) = g.by_url.get(&path).cloned() {
                    g.link(&e.id, &id, "link");
                }
            }
        }
        g.edges.sort_by(|a, b| a.kind.cmp(&b.kind));
        stats.insert("nodes".into(), g.nodes.len());
        stats.insert("edges".into(), g.edges.len());
        Ok(Graph {
            nodes: g.nodes,
            edges: g.edges,
            stats,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_links_are_found_in_markdown_and_html() {
        let t = "see [a](/posts/a-b) and [home](/), <a href=\"/p/x?y=1\">x</a>, [ext](https://e.com/z), [t](/tags/t#h)";
        assert_eq!(internal_links(t), ["/posts/a-b", "/", "/p/x", "/tags/t"]);
        assert!(internal_links("no links, href=/bare").is_empty());
    }
}
