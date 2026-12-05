# Preset: blog

Posts in Markdown with categories, tags and moderated comments.

Run: `make dev PRESET=blog` · code: `src/presets/blog.rs` · views: `resources/views/blog/` ·
schema: `database/migrations/2026_12_04_000004_create_blog_tables.rs`.

## Public pages

| URL | Content |
|---|---|
| `/` (`?page=n`) | published posts, newest `published_at` first, 10 per page |
| `/posts/{slug}` | post, tags, category, approved comments, comment form |
| `POST /posts/{slug}/comments` | `CommentInput` → `comments` with status `pending` (5/min per client) |
| `/categories`, `/categories/{slug}` | category list and posts in a category |
| `/tags/{slug}` | posts with a tag |

## Admin

| Resource | Notes |
|---|---|
| Posts | `PostInput`; Markdown body, cover image, category (relation), tags (`relation_many`, stored as a JSON array of tag ids in `tag_ids`), featured, `published_at` |
| Categories, Tags | slug generated from the name |
| Comments | approve / mark as spam (bulk), approve (row action) |

Widgets: posts, pending comments, categories, tags.

## Notes

- Set `published_at` when you publish; posts without it sort last.
- Tag filtering uses `tag_ids LIKE '%"<id>"%'`, fine for a blog-sized table. For many tags
  per post at scale, add a `post_tags` pivot table in a new migration.
- No RSS feed yet; add a handler returning `application/rss+xml` if needed.
