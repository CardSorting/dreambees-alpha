// [LAYER: UI]
// @sovereign-ignore SPI-203
//! HTML Web Views and Styling Templates.
//! Renders high-craft, accessible, responsive publishing layouts with CSS custom properties.

use serde_json::{json, Value};

use crate::domain::content::ContentItem;
use crate::domain::health::SystemDiagnostics;
use crate::domain::joyride::JoyRideStats;
use crate::domain::queue::{JobRecord, JobState, QueueStats};
use crate::plumbing::markdown::{
    escape_html, estimate_reading_time, extract_faqs, extract_toc, markdown_to_html,
};
use crate::plumbing::time::format_iso8601;

/// Renders the public index page displaying recent articles and search bar.
pub fn render_index_page(posts: &[ContentItem]) -> String {
    let mut body = String::new();
    body.push_str("<section class=\"search-hero\">\n");
    body.push_str("  <form action=\"/search\" method=\"get\" class=\"search-form\">\n");
    body.push_str("    <input type=\"search\" name=\"q\" placeholder=\"Search published articles...\" class=\"search-input\" autocomplete=\"off\" />\n");
    body.push_str("    <button type=\"submit\" class=\"search-button\">Search</button>\n");
    body.push_str("  </form>\n");
    body.push_str("</section>\n");

    body.push_str("<section class=\"articles\">\n");
    if posts.is_empty() {
        body.push_str("<div class=\"empty-state\"><p>No published articles yet. The autonomous engine is ready.</p></div>\n");
    } else {
        for post in posts {
            let read_time = estimate_reading_time(&post.body);
            body.push_str("<article class=\"post-card\">\n");
            body.push_str("  <div class=\"post-meta-top\">\n");
            let monogram: String = post.author.chars().take(1).collect();
            let monogram = if monogram.is_empty() {
                "A".to_string()
            } else {
                escape_html(&monogram)
            };
            body.push_str(&format!(
                "    <span class=\"badge-author\"><span class=\"monogram\">{monogram}</span> {}</span>\n",
                escape_html(&post.author)
            ));
            body.push_str(&format!(
                "    <span class=\"reading-time\">&bull; ⚡ {read_time} min read</span>\n"
            ));
            body.push_str("  </div>\n");
            body.push_str(&format!(
                "  <h2><a href=\"/posts/{}\">{}</a></h2>\n",
                escape_html(&post.slug),
                escape_html(&post.title)
            ));
            body.push_str(&format!(
                "  <p class=\"excerpt\">{}</p>\n",
                escape_html(&post.excerpt)
            ));
            body.push_str("  <div class=\"card-footer\">\n");
            body.push_str(&format!(
                "    <time class=\"post-date\">{}</time>\n",
                format_iso8601(&post.created_at)
            ));
            body.push_str(&format!(
                "    <a href=\"/posts/{}\" class=\"read-more\">Read Article &rarr;</a>\n",
                escape_html(&post.slug)
            ));
            body.push_str("  </div>\n");
            body.push_str("</article>\n");
        }
    }
    body.push_str("</section>\n");

    render_html_page("HEAV3NS-PRESS | Autonomous Publishing", &body)
}

/// Validates and normalizes an explicit canonical `base_url` (e.g. `https://galx.ai`),
/// rejecting untrusted schemes, CRLF, userinfo (`@`), or HTML/query injection.
pub fn normalize_safe_base_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return String::new();
    }
    if trimmed.chars().any(|c| {
        c.is_whitespace()
            || c.is_control()
            || matches!(c, '?' | '#' | '<' | '>' | '"' | '\'' | '\\' | '@')
    }) {
        return String::new();
    }
    let after_scheme = if lower.starts_with("https://") {
        &trimmed[8..]
    } else {
        &trimmed[7..]
    };
    if after_scheme.is_empty() || after_scheme.starts_with('/') {
        return String::new();
    }
    trimmed.to_string()
}

fn normalize_safe_canonical_path(raw: Option<&str>, fallback_slug: &str) -> String {
    let fallback = format!("/posts/{fallback_slug}");
    let Some(candidate) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return fallback;
    };
    if !candidate.starts_with('/')
        || candidate.starts_with("//")
        || candidate.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '?' | '#' | '<' | '>' | '"' | '\'')
        })
    {
        return fallback;
    }
    candidate.to_string()
}

/// Escapes JSON-LD strings to prevent `</script>` or HTML comment breakout.
pub fn escape_json_ld(raw_json: &str) -> String {
    raw_json
        .replace("</", "<\\/")
        .replace("<!--", "<\\!--")
        .replace('\u{2028}', "\\u2028")
        .replace('\u{2029}', "\\u2029")
}

/// Renders a single published article with reading time, TOC, author metadata, JSON-LD, and formatted markdown body.
pub fn render_post_page(post: &ContentItem) -> String {
    render_post_page_with_base_url(post, "")
}

/// Renders a single published article with an explicit canonical `base_url` (e.g. `https://galx.ai`).
pub fn render_post_page_with_base_url(post: &ContentItem, base_url: &str) -> String {
    let rendered_body = markdown_to_html(&post.body);
    let read_time = estimate_reading_time(&post.body);
    let toc = extract_toc(&post.body);
    let faqs = extract_faqs(&post.body);
    let safe_base = normalize_safe_base_url(base_url);
    let canonical_path =
        normalize_safe_canonical_path(post.seo.canonical_path.as_deref(), &post.slug);
    let canonical_url = if safe_base.is_empty() {
        canonical_path.clone()
    } else {
        format!("{safe_base}{canonical_path}")
    };
    let description = post
        .seo
        .meta_description
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&post.excerpt);

    let mut article_html = String::new();
    article_html.push_str("<main class=\"single-article\">\n");
    article_html
        .push_str("<nav class=\"nav-back\"><a href=\"/\">&larr; Back to articles</a></nav>\n");
    article_html.push_str("<header class=\"article-header\">\n");
    article_html.push_str(&format!("  <h1>{}</h1>\n", escape_html(&post.title)));
    if let Some(sub) = post
        .seo
        .subtitle
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        article_html.push_str(&format!(
            "  <p class=\"article-subtitle\">{}</p>\n",
            escape_html(sub)
        ));
    }
    article_html.push_str("  <div class=\"meta-bar\">\n");
    let post_monogram: String = post.author.chars().take(1).collect();
    let post_monogram = if post_monogram.is_empty() {
        "A".to_string()
    } else {
        escape_html(&post_monogram)
    };
    article_html.push_str(&format!(
        "    <span class=\"badge-author\"><span class=\"monogram\">{post_monogram}</span> {}</span>\n",
        escape_html(&post.author)
    ));
    article_html.push_str(&format!(
        "    <time class=\"post-date\" datetime=\"{}\">{}</time>\n",
        format_iso8601(&post.created_at),
        format_iso8601(&post.created_at)
    ));
    article_html.push_str(&format!(
        "    <span class=\"reading-time\">⚡ {read_time} min read</span>\n"
    ));
    article_html.push_str(&format!(
        "    <span class=\"version-badge\">v{}</span>\n",
        post.version
    ));
    article_html.push_str("  </div>\n");
    article_html.push_str("</header>\n");
    if !toc.is_empty() {
        article_html.push_str("<nav class=\"article-toc\" aria-label=\"Table of Contents\">\n  <strong>Contents</strong>\n  <ul>\n");
        for entry in &toc {
            let cls = if entry.level == 3 { "toc-h3" } else { "toc-h2" };
            article_html.push_str(&format!(
                "    <li class=\"{cls}\"><a href=\"#{}\">{}</a></li>\n",
                escape_html(&entry.id),
                escape_html(&entry.text)
            ));
        }
        article_html.push_str("  </ul>\n</nav>\n");
    }
    article_html.push_str("<hr class=\"divider\" />\n");
    article_html.push_str(&format!(
        "<div class=\"content-body\">{rendered_body}</div>\n"
    ));
    article_html.push_str("<hr class=\"divider\" />\n");
    article_html.push_str("<footer class=\"article-footer\">\n");
    article_html.push_str(&format!(
        "  <div class=\"sha-hash\">SHA-256: <code>{}</code></div>\n",
        escape_html(&post.sha256_hash)
    ));
    article_html.push_str(
        "  <nav class=\"nav-bottom\"><a href=\"/\">&larr; Back to all articles</a></nav>\n",
    );
    article_html.push_str("</footer>\n");
    article_html.push_str("</main>\n");

    let mut graph = vec![json!({
        "@type": "BlogPosting",
        "headline": post.title,
        "description": description,
        "author": { "@type": "Person", "name": post.author },
        "publisher": { "@type": "Organization", "name": "HEAV3NS-PRESS" },
        "datePublished": format_iso8601(&post.created_at),
        "dateModified": format_iso8601(&post.updated_at),
        "mainEntityOfPage": canonical_url,
        "url": canonical_url,
    })];
    if !faqs.is_empty() {
        let faq_entities: Vec<Value> = faqs
            .iter()
            .map(|f| {
                json!({
                    "@type": "Question",
                    "name": f.question,
                    "acceptedAnswer": { "@type": "Answer", "text": f.answer }
                })
            })
            .collect();
        graph.push(json!({
            "@type": "FAQPage",
            "mainEntity": faq_entities
        }));
    }
    let json_ld = json!({
        "@context": "https://schema.org",
        "@graph": graph
    });
    let safe_json_ld = escape_json_ld(&json_ld.to_string());
    let extra_head = format!(
        "  <meta name=\"description\" content=\"{}\" />\n\
         <link rel=\"canonical\" href=\"{}\" />\n\
         <meta property=\"og:type\" content=\"article\" />\n\
         <meta property=\"og:title\" content=\"{}\" />\n\
         <meta property=\"og:description\" content=\"{}\" />\n\
         <meta property=\"og:url\" content=\"{}\" />\n\
         <meta property=\"article:published_time\" content=\"{}\" />\n\
         <meta property=\"article:modified_time\" content=\"{}\" />\n\
         <meta name=\"twitter:card\" content=\"summary_large_image\" />\n\
         <meta name=\"twitter:title\" content=\"{}\" />\n\
         <meta name=\"twitter:description\" content=\"{}\" />\n\
         <script type=\"application/ld+json\">{safe_json_ld}</script>\n",
        escape_html(description),
        escape_html(&canonical_url),
        escape_html(&post.title),
        escape_html(description),
        escape_html(&canonical_url),
        format_iso8601(&post.created_at),
        format_iso8601(&post.updated_at),
        escape_html(&post.title),
        escape_html(description),
    );

    render_html_page_with_head(&post.title, &extra_head, &article_html)
}

/// Renders search results matching keyword query.
pub fn render_search_page(query: &str, results: &[ContentItem]) -> String {
    let mut body = String::new();
    body.push_str("<section class=\"search-hero\">\n");
    body.push_str("  <form action=\"/search\" method=\"get\" class=\"search-form\">\n");
    body.push_str(&format!(
        "    <input type=\"search\" name=\"q\" value=\"{}\" placeholder=\"Search published articles...\" class=\"search-input\" />\n",
        escape_html(query)
    ));
    body.push_str("    <button type=\"submit\" class=\"search-button\">Search</button>\n");
    body.push_str("  </form>\n");
    body.push_str("</section>\n");

    body.push_str("<div class=\"search-header\">\n");
    body.push_str(&format!(
        "  <h2>Results for &ldquo;{}&rdquo; ({})</h2>\n",
        escape_html(query),
        results.len()
    ));
    body.push_str("</div>\n");

    body.push_str("<section class=\"articles\">\n");
    if results.is_empty() {
        body.push_str("<div class=\"empty-state\"><p>No matching articles found. Try another search keyword.</p></div>\n");
    } else {
        for item in results {
            body.push_str("<article class=\"post-card\">\n");
            body.push_str(&format!(
                "  <h2><a href=\"/posts/{}\">{}</a></h2>\n",
                escape_html(&item.slug),
                escape_html(&item.title)
            ));
            body.push_str(&format!(
                "  <p class=\"excerpt\">{}</p>\n",
                escape_html(&item.excerpt)
            ));
            body.push_str(&format!(
                "  <div class=\"card-footer\"><span class=\"post-date\">{}</span></div>\n",
                format_iso8601(&item.created_at)
            ));
            body.push_str("</article>\n");
        }
    }
    body.push_str("</section>\n");

    render_html_page_with_head(
        &format!("Search: {query}"),
        "  <meta name=\"robots\" content=\"noindex, follow\" />\n",
        &body,
    )
}

/// Wraps page body in semantic HTML shell with responsive CSS styles.
pub fn render_html_page(title: &str, content: &str) -> String {
    render_html_page_with_head(title, "", content)
}

/// Wraps page body in semantic HTML shell with extra `<head>` SEO/JSON-LD tags.
pub fn render_html_page_with_head(title: &str, extra_head: &str, content: &str) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>{}</title>
{}  <link rel="alternate" type="application/atom+xml" title="Atom Feed" href="/feed.atom" />
  <link rel="alternate" type="application/rss+xml" title="RSS Feed" href="/rss.xml" />
  <style>
    .table-wrap {{ overflow-x: auto; margin: 1.5rem 0; }}
    .table-wrap table {{ width: 100%; border-collapse: collapse; font-size: 0.92rem; }}
    .table-wrap th, .table-wrap td {{ padding: 0.65rem 0.85rem; border: 1px solid var(--border); }}
    .table-wrap th {{ background: var(--card-bg); font-weight: 600; }}
    .article-toc {{ background: var(--card-bg); border: 1px solid var(--border); border-radius: 8px; padding: 1rem 1.25rem; margin: 1.25rem 0; }}
    .article-toc ul {{ list-style: none; padding-left: 0; margin: 0.5rem 0 0 0; }}
    .article-toc li {{ margin: 0.3rem 0; }}
    .article-toc li.toc-h3 {{ padding-left: 1rem; font-size: 0.9rem; }}
    .article-subtitle {{ color: var(--text-muted); font-size: 1.1rem; margin: 0.35rem 0 0.75rem 0; }}
    :root {{
      --bg: #090d13;
      --card-bg: #121820;
      --card-hover: #18202c;
      --text: #e6edf3;
      --text-muted: #8b949e;
      --accent: #58a6ff;
      --accent-glow: rgba(88, 166, 255, 0.15);
      --border: #21262d;
      --tag-bg: #1c2128;
      --font-sans: -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", Roboto, sans-serif;
      --font-mono: ui-monospace, SFMono-Regular, "SF Mono", Menlo, Consolas, monospace;
    }}
    @media (prefers-color-scheme: light) {{
      :root {{
        --bg: #f6f8fa;
        --card-bg: #ffffff;
        --card-hover: #f3f4f6;
        --text: #1f2328;
        --text-muted: #656d76;
        --accent: #0969da;
        --accent-glow: rgba(9, 105, 218, 0.08);
        --border: #d0d7de;
        --tag-bg: #eaeef2;
      }}
    }}
    * {{ box-sizing: border-box; }}
    body {{
      margin: 0;
      padding: 0;
      background-color: var(--bg);
      color: var(--text);
      font-family: var(--font-sans);
      line-height: 1.65;
    }}
    .site-nav {{
      border-bottom: 1px solid var(--border);
      background: var(--card-bg);
      position: sticky;
      top: 0;
      z-index: 100;
      backdrop-filter: blur(8px);
    }}
    .nav-inner {{
      max-width: 860px;
      margin: 0 auto;
      padding: 0.85rem 1.25rem;
      display: flex;
      align-items: center;
      justify-content: space-between;
    }}
    .brand {{
      font-size: 1.35rem;
      font-weight: 800;
      letter-spacing: -0.04em;
      color: var(--accent);
      text-decoration: none;
    }}
    .nav-links {{
      display: flex;
      gap: 1.25rem;
      align-items: center;
      font-size: 0.9rem;
    }}
    .nav-links a {{
      color: var(--text-muted);
      text-decoration: none;
      font-weight: 500;
    }}
    .nav-links a:hover {{ color: var(--accent); }}
    .badge-status {{
      background: var(--tag-bg);
      border: 1px solid var(--border);
      padding: 0.2rem 0.6rem;
      border-radius: 999px;
      font-size: 0.75rem;
      font-family: var(--font-mono);
      color: #3fb950;
    }}
    .container {{
      max-width: 860px;
      margin: 0 auto;
      padding: 2.5rem 1.25rem;
    }}
    .search-hero {{
      margin-bottom: 2rem;
    }}
    .search-form {{
      display: flex;
      gap: 0.5rem;
    }}
    .search-input {{
      flex: 1;
      padding: 0.75rem 1rem;
      border-radius: 8px;
      border: 1px solid var(--border);
      background: var(--card-bg);
      color: var(--text);
      font-size: 0.95rem;
      font-family: var(--font-sans);
    }}
    .search-input:focus {{
      outline: none;
      border-color: var(--accent);
      box-shadow: 0 0 0 3px var(--accent-glow);
    }}
    .search-button {{
      padding: 0.75rem 1.25rem;
      border-radius: 8px;
      background: var(--accent);
      color: #ffffff;
      border: none;
      font-weight: 600;
      cursor: pointer;
    }}
    .post-card {{
      background: var(--card-bg);
      border: 1px solid var(--border);
      border-radius: 12px;
      padding: 1.75rem;
      margin-bottom: 1.5rem;
      transition: transform 0.15s ease, border-color 0.15s ease;
    }}
    .post-card:hover {{
      border-color: var(--accent);
      transform: translateY(-2px);
    }}
    .post-card h2 {{
      margin: 0.5rem 0 0.75rem 0;
      font-size: 1.45rem;
      line-height: 1.3;
    }}
    .post-card h2 a {{
      color: var(--text);
      text-decoration: none;
    }}
    .post-card h2 a:hover {{ color: var(--accent); }}
    .post-meta-top {{
      display: flex;
      align-items: center;
      gap: 0.5rem;
      font-size: 0.85rem;
      color: var(--text-muted);
    }}
    .badge-author {{
      display: inline-flex;
      align-items: center;
      gap: 0.35rem;
      font-weight: 500;
    }}
    .monogram {{
      display: inline-block;
      width: 20px;
      height: 20px;
      line-height: 20px;
      text-align: center;
      border-radius: 50%;
      background: var(--accent);
      color: #ffffff;
      font-size: 0.7rem;
      font-weight: 700;
    }}
    .reading-time {{ color: var(--text-muted); font-size: 0.82rem; }}
    .excerpt {{
      color: var(--text-muted);
      margin: 0.5rem 0 1rem 0;
      font-size: 0.98rem;
    }}
    .card-footer {{
      display: flex;
      justify-content: space-between;
      align-items: center;
      border-top: 1px solid var(--border);
      padding-top: 0.85rem;
      margin-top: 0.85rem;
      font-size: 0.85rem;
      color: var(--text-muted);
    }}
    .read-more {{
      color: var(--accent);
      text-decoration: none;
      font-weight: 600;
    }}
    .single-article h1 {{
      font-size: 2.4rem;
      line-height: 1.2;
      margin: 0.5rem 0 1rem 0;
      letter-spacing: -0.03em;
    }}
    .meta-bar {{
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 1rem;
      color: var(--text-muted);
      font-size: 0.9rem;
      margin-bottom: 1.5rem;
    }}
    .version-badge {{
      background: var(--tag-bg);
      border: 1px solid var(--border);
      padding: 0.1rem 0.5rem;
      border-radius: 4px;
      font-size: 0.75rem;
      font-family: var(--font-mono);
    }}
    .nav-back {{ margin-bottom: 1.5rem; }}
    .nav-back a {{ color: var(--accent); text-decoration: none; font-weight: 500; }}
    .divider {{ border: 0; border-top: 1px solid var(--border); margin: 2rem 0; }}
    .content-body {{ font-size: 1.1rem; line-height: 1.75; }}
    .content-body p {{ margin: 1.25rem 0; }}
    .content-body h2 {{ font-size: 1.6rem; margin-top: 2rem; border-bottom: 1px solid var(--border); padding-bottom: 0.5rem; }}
    .content-body h3 {{ font-size: 1.3rem; margin-top: 1.5rem; }}
    .content-body blockquote {{
      border-left: 4px solid var(--accent);
      margin: 1.5rem 0;
      padding: 0.5rem 1rem;
      background: var(--accent-glow);
      color: var(--text);
    }}
    .content-body pre {{
      background: #000000;
      padding: 1.25rem;
      border-radius: 8px;
      overflow-x: auto;
      border: 1px solid var(--border);
    }}
    .content-body code {{
      font-family: var(--font-mono);
      font-size: 0.9em;
    }}
    .sha-hash {{ font-family: var(--font-mono); font-size: 0.8rem; color: var(--text-muted); word-break: break-all; }}
    .site-footer {{
      margin-top: 4rem;
      border-top: 1px solid var(--border);
      padding: 2rem 0;
      color: var(--text-muted);
      font-size: 0.85rem;
      text-align: center;
    }}
    .footer-links {{ display: flex; justify-content: center; gap: 1.5rem; margin-bottom: 0.75rem; }}
    .footer-links a {{ color: var(--text-muted); text-decoration: none; }}
    .footer-links a:hover {{ color: var(--accent); }}
    .empty-state {{ text-align: center; padding: 3rem 1rem; color: var(--text-muted); }}
    .dash-grid {{
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
      gap: 1rem;
      margin-bottom: 2rem;
    }}
    .dash-card {{
      background: var(--card-bg);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 1.25rem;
    }}
    .dash-card h3 {{
      margin: 0;
      font-size: 0.8rem;
      text-transform: uppercase;
      letter-spacing: 0.05em;
      color: var(--text-muted);
    }}
    .dash-val {{
      font-size: 1.7rem;
      font-weight: 700;
      color: var(--accent);
      margin: 0.35rem 0 0.2rem 0;
      font-family: var(--font-mono);
    }}
    .dash-sub {{
      font-size: 0.8rem;
      color: var(--text-muted);
    }}
    .dash-section {{
      background: var(--card-bg);
      border: 1px solid var(--border);
      border-radius: 12px;
      padding: 1.5rem;
      margin-bottom: 2rem;
    }}
    .dash-header {{
      display: flex;
      justify-content: space-between;
      align-items: center;
      margin-bottom: 1.25rem;
      flex-wrap: wrap;
      gap: 0.75rem;
    }}
    .dash-header h2 {{
      margin: 0;
      font-size: 1.25rem;
    }}
    .dash-table {{
      width: 100%;
      border-collapse: collapse;
      font-size: 0.88rem;
      font-family: var(--font-sans);
    }}
    .dash-table th, .dash-table td {{
      padding: 0.65rem 0.5rem;
      text-align: left;
      border-bottom: 1px solid var(--border);
    }}
    .dash-table th {{
      color: var(--text-muted);
      font-weight: 600;
      font-size: 0.78rem;
      text-transform: uppercase;
    }}
    .badge-pill {{
      display: inline-block;
      padding: 0.15rem 0.5rem;
      border-radius: 999px;
      font-size: 0.75rem;
      font-family: var(--font-mono);
      font-weight: 600;
    }}
    .badge-waiting {{ background: rgba(210, 153, 34, 0.15); color: #d29922; border: 1px solid rgba(210, 153, 34, 0.4); }}
    .badge-active {{ background: rgba(88, 166, 255, 0.15); color: #58a6ff; border: 1px solid rgba(88, 166, 255, 0.4); }}
    .badge-delayed {{ background: rgba(163, 113, 247, 0.15); color: #bc8cff; border: 1px solid rgba(163, 113, 247, 0.4); }}
    .badge-completed {{ background: rgba(63, 185, 80, 0.15); color: #3fb950; border: 1px solid rgba(63, 185, 80, 0.4); }}
    .badge-failed {{ background: rgba(248, 81, 73, 0.15); color: #f85149; border: 1px solid rgba(248, 81, 73, 0.4); }}
    .badge-cancelled {{ background: rgba(139, 148, 158, 0.15); color: #8b949e; border: 1px solid rgba(139, 148, 158, 0.4); }}
    .progress-bar-wrap {{
      display: inline-flex;
      align-items: center;
      gap: 0.4rem;
    }}
    .progress-track {{
      background: var(--tag-bg);
      border-radius: 4px;
      height: 6px;
      width: 60px;
      overflow: hidden;
      border: 1px solid var(--border);
    }}
    .progress-fill {{
      background: var(--accent);
      height: 100%;
    }}
  </style>
</head>
<body>
  <nav class="site-nav">
    <div class="nav-inner">
      <a href="/" class="brand">HEAV3NS-PRESS</a>
      <div class="nav-links">
        <a href="/">Articles</a>
        <a href="/search">Search</a>
        <a href="/dashboard">Dashboard</a>
        <a href="/feed.atom">Atom</a>
        <a href="/llms.txt">LLMs.txt</a>
        <span class="badge-status">&bull; Autonomous</span>
      </div>
    </div>
  </nav>

  <div class="container">
    {}
  </div>

  <footer class="site-footer">
    <div class="footer-links">
      <a href="/feed.atom">Atom Feed</a>
      <a href="/rss.xml">RSS Feed</a>
      <a href="/sitemap.xml">Sitemap</a>
      <a href="/llms.txt">LLMs.txt</a>
      <a href="/.well-known/agent.json">Agent Manifest</a>
      <a href="/diagnostics">Diagnostics</a>
    </div>
    <p>RUST-NATIVE. AUTONOMOUS. DEPLOY-AND-ABANDON.</p>
  </footer>
</body>
</html>"#,
        escape_html(title),
        extra_head,
        content
    )
}

fn abs_post_url(base_url: &str, post: &ContentItem) -> String {
    let safe_base = normalize_safe_base_url(base_url);
    let path = normalize_safe_canonical_path(post.seo.canonical_path.as_deref(), &post.slug);
    if safe_base.is_empty() {
        path
    } else {
        format!("{safe_base}{path}")
    }
}

/// Renders standard Atom XML feed.
pub fn render_atom_feed(posts: &[ContentItem], updated_at_iso: &str) -> String {
    render_atom_feed_with_base_url(posts, updated_at_iso, "")
}

/// Renders standard Atom XML feed with an explicit canonical `base_url`.
pub fn render_atom_feed_with_base_url(
    posts: &[ContentItem],
    updated_at_iso: &str,
    base_url: &str,
) -> String {
    let mut atom = String::new();
    atom.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    atom.push_str("<feed xmlns=\"http://www.w3.org/2005/Atom\">\n");
    atom.push_str("  <title>HEAV3NS-PRESS</title>\n");
    atom.push_str("  <subtitle>Autonomous Deploy-and-Abandon Publishing</subtitle>\n");
    atom.push_str(&format!("  <updated>{updated_at_iso}</updated>\n"));
    atom.push_str("  <id>urn:uuid:heav3ns-press-root</id>\n");

    for post in posts {
        let link = abs_post_url(base_url, post);
        atom.push_str("  <entry>\n");
        atom.push_str(&format!(
            "    <title>{}</title>\n",
            escape_html(&post.title)
        ));
        atom.push_str(&format!(
            "    <id>urn:heav3ns:{}</id>\n",
            escape_html(&post.id)
        ));
        atom.push_str(&format!(
            "    <updated>{}</updated>\n",
            format_iso8601(&post.updated_at)
        ));
        atom.push_str(&format!(
            "    <summary>{}</summary>\n",
            escape_html(&post.excerpt)
        ));
        atom.push_str(&format!("    <link href=\"{}\"/>\n", escape_html(&link)));
        atom.push_str(&format!(
            "    <author><name>{}</name></author>\n",
            escape_html(&post.author)
        ));
        if let Some(cat) = post
            .seo
            .category
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            atom.push_str(&format!(
                "    <category term=\"{}\" />\n",
                escape_html(cat.trim())
            ));
        }
        for tag in &post.tags {
            let trimmed = tag.trim();
            if !trimmed.is_empty() {
                atom.push_str(&format!(
                    "    <category term=\"{}\" />\n",
                    escape_html(trimmed)
                ));
            }
        }
        atom.push_str("  </entry>\n");
    }
    atom.push_str("</feed>\n");
    atom
}

/// Renders standard RSS 2.0 XML feed.
pub fn render_rss_feed(posts: &[ContentItem], build_date_iso: &str) -> String {
    render_rss_feed_with_base_url(posts, build_date_iso, "")
}

/// Renders standard RSS 2.0 XML feed with an explicit canonical `base_url`.
pub fn render_rss_feed_with_base_url(
    posts: &[ContentItem],
    build_date_iso: &str,
    base_url: &str,
) -> String {
    let base = normalize_safe_base_url(base_url);
    let home_link = if base.is_empty() { "/" } else { base.as_str() };
    let self_link = if base.is_empty() {
        "/rss.xml".to_string()
    } else {
        format!("{base}/rss.xml")
    };
    let mut rss = String::new();
    rss.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    rss.push_str("<rss version=\"2.0\" xmlns:atom=\"http://www.w3.org/2005/Atom\">\n");
    rss.push_str("  <channel>\n");
    rss.push_str("    <title>HEAV3NS-PRESS</title>\n");
    rss.push_str(&format!("    <link>{}</link>\n", escape_html(home_link)));
    rss.push_str("    <description>Autonomous Deploy-and-Abandon Publishing</description>\n");
    rss.push_str(&format!(
        "    <lastBuildDate>{build_date_iso}</lastBuildDate>\n"
    ));
    rss.push_str(&format!(
        "    <atom:link href=\"{}\" rel=\"self\" type=\"application/rss+xml\" />\n",
        escape_html(&self_link)
    ));

    for post in posts {
        let link = abs_post_url(base_url, post);
        rss.push_str("    <item>\n");
        rss.push_str(&format!(
            "      <title>{}</title>\n",
            escape_html(&post.title)
        ));
        rss.push_str(&format!("      <link>{}</link>\n", escape_html(&link)));
        rss.push_str(&format!(
            "      <guid isPermaLink=\"false\">urn:heav3ns:{}</guid>\n",
            escape_html(&post.id)
        ));
        rss.push_str(&format!(
            "      <pubDate>{}</pubDate>\n",
            format_iso8601(&post.created_at)
        ));
        rss.push_str(&format!(
            "      <description>{}</description>\n",
            escape_html(&post.excerpt)
        ));
        rss.push_str(&format!(
            "      <author>{}</author>\n",
            escape_html(&post.author)
        ));
        if let Some(cat) = post
            .seo
            .category
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            rss.push_str(&format!(
                "      <category>{}</category>\n",
                escape_html(cat.trim())
            ));
        }
        for tag in &post.tags {
            let trimmed = tag.trim();
            if !trimmed.is_empty() {
                rss.push_str(&format!(
                    "      <category>{}</category>\n",
                    escape_html(trimmed)
                ));
            }
        }
        rss.push_str("    </item>\n");
    }
    rss.push_str("  </channel>\n");
    rss.push_str("</rss>\n");
    rss
}

/// Renders search engine sitemap XML.
pub fn render_sitemap(posts: &[ContentItem]) -> String {
    render_sitemap_with_base_url(posts, "")
}

/// Renders search engine sitemap XML with an explicit canonical `base_url`.
pub fn render_sitemap_with_base_url(posts: &[ContentItem], base_url: &str) -> String {
    let base = normalize_safe_base_url(base_url);
    let root_loc = if base.is_empty() { "/" } else { base.as_str() };
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    xml.push_str(&format!(
        "  <url><loc>{}</loc><changefreq>daily</changefreq></url>\n",
        escape_html(root_loc)
    ));

    for post in posts {
        let loc = abs_post_url(base_url, post);
        xml.push_str(&format!(
            "  <url><loc>{}</loc><lastmod>{}</lastmod></url>\n",
            escape_html(&loc),
            format_iso8601(&post.updated_at)
        ));
    }
    xml.push_str("</urlset>\n");
    xml
}

/// Renders the LLM index document (/llms.txt).
pub fn render_llms_txt(posts: &[ContentItem]) -> String {
    let mut doc = String::new();
    doc.push_str("# HEAV3NS-PRESS\n\n");
    doc.push_str("> RUST-NATIVE. AUTONOMOUS. DEPLOY-AND-ABANDON PUBLISHING INFRASTRUCTURE.\n\n");
    doc.push_str("## Core Guarantees\n");
    doc.push_str("- Autonomous Supervisor: Background supervisor ticks reconcile state, publish scheduled items, and compact storage.\n");
    doc.push_str("- Content-Addressable Storage (CAS): Immutable SHA-256 sharded blob storage with zero-dependency bitrot verification.\n");
    doc.push_str("- Self-Healing: Automatic state reconciliation, revision rollback, and zero-loss quarantine.\n");
    doc.push_str(
        "- Self-Preserving: Atomic Merkle tree backups and portable Markdown import/export.\n\n",
    );
    doc.push_str("## Published Articles\n");
    for post in posts {
        doc.push_str(&format!(
            "- [{}](/posts/{}): {}\n",
            post.title, post.slug, post.excerpt
        ));
    }
    doc.push_str("\n## Machine & Agent Interfaces\n");
    doc.push_str(
        "- REST API: `/api/posts`, `/api/posts/:slug`, `/api/heal`, `/api/backup`, `/api/status`, `/api/cache/stats`, `/api/queue/stats`\n",
    );
    doc.push_str("- Model Context Protocol (MCP): run `heav3ns-press mcp` over stdio for agent tool execution.\n");
    doc.push_str(
        "- Observability Dashboard: `/dashboard` (real-time telemetry and substrates console)\n",
    );
    doc.push_str("- Agent Manifest: `/.well-known/agent.json`\n");
    doc.push_str("- Feeds: `/feed.atom`, `/rss.xml`, `/sitemap.xml`\n");
    doc.push_str("- Diagnostics: `/healthz`, `/readyz`, `/metrics`, `/diagnostics`\n");
    doc
}

/// Renders the real-time operational dashboard for JoyRide Cache and BroccoliQueue.
pub fn render_dashboard_page(
    diag: &SystemDiagnostics,
    cache_stats: &JoyRideStats,
    queue_stats: &QueueStats,
    recent_jobs: &[JobRecord],
) -> String {
    let mut body = String::new();

    // Top Overview Header
    body.push_str("<header class=\"dash-header\" style=\"margin-bottom: 2rem;\">\n");
    body.push_str("  <div>\n");
    body.push_str("    <h1 style=\"font-size: 2rem; margin: 0; letter-spacing: -0.03em;\">Autonomous Operations &amp; Substrates</h1>\n");
    body.push_str("    <p style=\"color: var(--text-muted); margin: 0.35rem 0 0 0; font-size: 0.95rem;\">Real-time JoyRide execution cache &amp; BroccoliQueue task engine telemetry</p>\n");
    body.push_str("  </div>\n");
    body.push_str(&format!(
        "  <div><span class=\"badge-status\" style=\"font-size: 0.85rem;\">&bull; Engine State: {:?} | Uptime: {}s</span></div>\n",
        diag.state, diag.uptime_seconds
    ));
    body.push_str("</header>\n");

    // Telemetry Cards Grid
    body.push_str("<div class=\"dash-grid\">\n");
    // Card 1: Cache Hit Ratio
    body.push_str("  <div class=\"dash-card\">\n");
    body.push_str("    <h3>JoyRide Cache Hit Ratio</h3>\n");
    body.push_str(&format!(
        "    <div class=\"dash-val\">{:.1}%</div>\n",
        cache_stats.hit_ratio * 100.0
    ));
    body.push_str(&format!(
        "    <div class=\"dash-sub\">{} hits / {} misses</div>\n",
        cache_stats.hits, cache_stats.misses
    ));
    body.push_str("  </div>\n");

    // Card 2: Cache Memory Footprint
    let mem_kb = cache_stats.total_bytes as f64 / 1024.0;
    body.push_str("  <div class=\"dash-card\">\n");
    body.push_str("    <h3>Cache Memory Footprint</h3>\n");
    body.push_str(&format!(
        "    <div class=\"dash-val\">{mem_kb:.1} KB</div>\n"
    ));
    body.push_str(&format!(
        "    <div class=\"dash-sub\">{} active entries | Gen {}</div>\n",
        cache_stats.total_entries, cache_stats.current_generation
    ));
    body.push_str("  </div>\n");

    // Card 3: BroccoliQueue Active Tasks
    body.push_str("  <div class=\"dash-card\">\n");
    body.push_str("    <h3>Queue Active Leases</h3>\n");
    body.push_str(&format!(
        "    <div class=\"dash-val\">{}</div>\n",
        queue_stats.active
    ));
    body.push_str(&format!(
        "    <div class=\"dash-sub\">{} waiting | {} delayed</div>\n",
        queue_stats.waiting, queue_stats.delayed
    ));
    body.push_str("  </div>\n");

    // Card 4: Dead-Letter Queue & Reliability
    body.push_str("  <div class=\"dash-card\">\n");
    body.push_str("    <h3>DLQ Terminal Failures</h3>\n");
    body.push_str(&format!(
        "    <div class=\"dash-val\" style=\"color: {};\">{}</div>\n",
        if queue_stats.dlq_count > 0 {
            "#f85149"
        } else {
            "#3fb950"
        },
        queue_stats.dlq_count
    ));
    body.push_str(&format!(
        "    <div class=\"dash-sub\">{} completed | {} total processed</div>\n",
        queue_stats.completed, queue_stats.total_processed
    ));
    body.push_str("  </div>\n");
    body.push_str("</div>\n");

    // JoyRide Cache Section
    body.push_str("<section class=\"dash-section\">\n");
    body.push_str("  <div class=\"dash-header\">\n");
    body.push_str("    <h2>⚡ JoyRide High-Throughput Execution Cache</h2>\n");
    body.push_str("    <div>\n");
    body.push_str(
        "      <span class=\"badge-pill badge-active\">Generational Invalidation</span>\n",
    );
    body.push_str("      <span class=\"badge-pill badge-completed\">TinyLFU Eviction</span>\n");
    body.push_str("    </div>\n");
    body.push_str("  </div>\n");
    body.push_str("  <table class=\"dash-table\">\n");
    body.push_str(
        "    <thead><tr><th>Metric</th><th>Value</th><th>Description</th></tr></thead>\n",
    );
    body.push_str("    <tbody>\n");
    body.push_str(&format!(
        "      <tr><td>Total Entries</td><td><strong>{}</strong></td><td>Active non-expired in-memory entries</td></tr>\n",
        cache_stats.total_entries
    ));
    body.push_str(&format!(
        "      <tr><td>Allocated Bytes</td><td><strong>{} bytes</strong></td><td>Estimated memory including payloads and overhead</td></tr>\n",
        cache_stats.total_bytes
    ));
    body.push_str(&format!(
        "      <tr><td>Evictions</td><td><strong>{}</strong></td><td>Oldest tier-budget drops</td></tr>\n",
        cache_stats.evictions
    ));
    body.push_str(&format!(
        "      <tr><td>Pressure Drops</td><td><strong>{}</strong></td><td>Items purged under system memory ceiling</td></tr>\n",
        cache_stats.pressure_drops
    ));
    body.push_str(&format!(
        "      <tr><td>Invalidations</td><td><strong>{}</strong></td><td>Stale, TTL, or scope invalidations</td></tr>\n",
        cache_stats.invalidations
    ));
    body.push_str("    </tbody>\n");
    body.push_str("  </table>\n");

    if !cache_stats.entries_by_kind.is_empty() {
        body.push_str("  <div style=\"margin-top: 1rem; padding-top: 0.75rem; border-top: 1px solid var(--border); font-size: 0.82rem; color: var(--text-muted); display: flex; flex-wrap: wrap; gap: 0.75rem; align-items: center;\">\n");
        body.push_str("    <strong style=\"color: var(--text);\">Tier Allocation:</strong>\n");
        let mut sorted_kinds: Vec<(&String, &usize)> = cache_stats.entries_by_kind.iter().collect();
        sorted_kinds.sort_by_key(|a| a.0);
        for (kind, count) in sorted_kinds {
            let bytes = cache_stats.bytes_by_kind.get(kind).copied().unwrap_or(0);
            let bytes_fmt = if bytes < 1024 {
                format!("{bytes} B")
            } else {
                format!("{:.1} KB", bytes as f64 / 1024.0)
            };
            body.push_str(&format!(
                "    <span class=\"badge-pill badge-active\">{kind}: {count} ({bytes_fmt})</span>\n"
            ));
        }
        body.push_str("  </div>\n");
    }

    body.push_str("</section>\n");

    // BroccoliQueue Section
    body.push_str("<section class=\"dash-section\">\n");
    body.push_str("  <div class=\"dash-header\">\n");
    body.push_str("    <h2>🥦 BroccoliQueue Embedded Background Processor</h2>\n");
    body.push_str(&format!(
        "    <div><span class=\"badge-pill {}\">{}</span></div>\n",
        if queue_stats.paused {
            "badge-waiting"
        } else {
            "badge-completed"
        },
        if queue_stats.paused {
            "Queue Paused"
        } else {
            "Workers Active"
        }
    ));
    body.push_str("  </div>\n");

    // Quick Actions Bar
    body.push_str(
        "  <div style=\"margin-bottom: 1.25rem; display: flex; gap: 0.5rem; flex-wrap: wrap;\">\n",
    );
    body.push_str("    <form action=\"/api/queue/retry-all\" method=\"post\" style=\"display:inline;\"><button type=\"submit\" class=\"search-button\" style=\"padding: 0.35rem 0.75rem; font-size: 0.8rem; background: #238636;\">&#x21bb; Retry Failed</button></form>\n");
    body.push_str("    <form action=\"/api/queue/promote-delayed\" method=\"post\" style=\"display:inline;\"><button type=\"submit\" class=\"search-button\" style=\"padding: 0.35rem 0.75rem; font-size: 0.8rem; background: #8957e5;\">&#x26a1; Promote Ready</button></form>\n");
    body.push_str("    <form action=\"/api/queue/clear-failed\" method=\"post\" style=\"display:inline;\"><button type=\"submit\" class=\"search-button\" style=\"padding: 0.35rem 0.75rem; font-size: 0.8rem; background: #da3633;\">&#x1f5d1; Purge DLQ</button></form>\n");
    body.push_str("  </div>\n");

    if recent_jobs.is_empty() {
        body.push_str("  <p class=\"empty-state\">No jobs currently in BroccoliQueue. All background pipelines clear.</p>\n");
    } else {
        body.push_str("  <table class=\"dash-table\">\n");
        body.push_str("    <thead>\n");
        body.push_str("      <tr><th>Job ID</th><th>Queue</th><th>State</th><th>Progress</th><th>Attempts</th><th>Created</th></tr>\n");
        body.push_str("    </thead>\n");
        body.push_str("    <tbody>\n");
        for j in recent_jobs {
            let state_class = match j.state {
                JobState::Waiting => "badge-waiting",
                JobState::Active => "badge-active",
                JobState::Delayed => "badge-delayed",
                JobState::Completed => "badge-completed",
                JobState::Failed => "badge-failed",
                JobState::Cancelled => "badge-cancelled",
            };
            let pct = j.progress.unwrap_or(if j.state == JobState::Completed {
                100
            } else {
                0
            });
            let msg_html = if let Some(m) = &j.progress_message {
                format!(
                    "<div style=\"font-size: 0.72rem; color: var(--text-muted); margin-top: 0.2rem;\">{}</div>",
                    escape_html(m)
                )
            } else if let Some(err) = &j.error_message {
                let short_err: String = err.chars().take(30).collect();
                format!(
                    "<div style=\"font-size: 0.72rem; color: #f85149; margin-top: 0.2rem;\" title=\"{}\">&#x26a0; {}</div>",
                    escape_html(err),
                    escape_html(&short_err)
                )
            } else {
                String::new()
            };
            body.push_str("      <tr>\n");
            body.push_str(&format!(
                "        <td><code>{}</code></td>\n",
                escape_html(&j.id)
            ));
            body.push_str(&format!(
                "        <td>{}</td>\n",
                escape_html(&j.queue_name)
            ));
            body.push_str(&format!(
                "        <td><span class=\"badge-pill {state_class}\">{}</span></td>\n",
                j.state.as_str()
            ));
            body.push_str(&format!(
                "        <td><div class=\"progress-bar-wrap\"><div class=\"progress-track\"><div class=\"progress-fill\" style=\"width: {pct}%;\"></div></div><span>{pct}%</span></div>{msg_html}</td>\n"
            ));
            body.push_str(&format!(
                "        <td>{}/{}</td>\n",
                j.attempts, j.max_attempts
            ));
            body.push_str(&format!(
                "        <td>{}</td>\n",
                escape_html(&j.created_at)
            ));
            body.push_str("      </tr>\n");
        }
        body.push_str("    </tbody>\n");
        body.push_str("  </table>\n");
    }
    body.push_str("</section>\n");

    render_html_page("HEAV3NS-PRESS | Operations Dashboard", &body)
}

/// Renders the agent manifest document (/.well-known/agent.json).
pub fn render_agent_manifest() -> Value {
    json!({
        "name": "heav3ns-press",
        "description": "Rust-Native Autonomous Deploy-and-Abandon Publishing Infrastructure",
        "version": "1.0.0",
        "protocol": "mcp-2024-11-05",
        "agent_native_capabilities": {
            "mcp_stdio_server": "heav3ns-press mcp",
            "cli_json_mode": "heav3ns-press --json <command>",
            "rest_api_root": "/api",
            "llms_index": "/llms.txt",
            "observability_dashboard": "/dashboard"
        },
        "endpoints": [
            { "path": "/api/posts", "methods": ["GET", "POST"], "description": "List or create posts" },
            { "path": "/api/posts/:slug", "methods": ["GET", "PUT", "DELETE"], "description": "Manage individual post" },
            { "path": "/api/posts/:slug/revisions", "methods": ["GET"], "description": "Get revision history" },
            { "path": "/api/posts/:slug/rollback", "methods": ["POST"], "description": "Rollback to revision version" },
            { "path": "/api/heal", "methods": ["POST"], "description": "Trigger self-healing reconciliation" },
            { "path": "/api/backup", "methods": ["GET", "POST"], "description": "List or create cryptographic backups" },
            { "path": "/api/quarantine", "methods": ["GET"], "description": "List isolated corrupted records" },
            { "path": "/api/cache/stats", "methods": ["GET"], "description": "JoyRide execution cache statistics" },
            { "path": "/api/cache/clear", "methods": ["POST"], "description": "Purge JoyRide cache" },
            { "path": "/api/cache/explain", "methods": ["GET"], "description": "Explain JoyRide entry provenance and eviction readiness" },
            { "path": "/api/queue/stats", "methods": ["GET"], "description": "BroccoliQueue active and pending job counts" },
            { "path": "/api/queue/jobs", "methods": ["GET"], "description": "List background tasks" },
            { "path": "/api/queue/enqueue", "methods": ["POST"], "description": "Enqueue background job with idempotency key" },
            { "path": "/api/queue/retry", "methods": ["POST"], "description": "Retry failed background job" },
            { "path": "/api/queue/clear-failed", "methods": ["POST"], "description": "Purge failed jobs from DLQ" },
            { "path": "/api/queue/promote-delayed", "methods": ["POST"], "description": "Promote ready delayed jobs to waiting" },
            { "path": "/api/queue/pause", "methods": ["POST"], "description": "Pause worker claims for queue" },
            { "path": "/api/queue/resume", "methods": ["POST"], "description": "Resume worker claims for queue" },
            { "path": "/api/status", "methods": ["GET"], "description": "Operational status summary" },
            { "path": "/dashboard", "methods": ["GET"], "description": "Live HTML observability console" },
            { "path": "/healthz", "methods": ["GET"], "description": "Liveness probe" },
            { "path": "/readyz", "methods": ["GET"], "description": "Readiness probe" },
            { "path": "/metrics", "methods": ["GET"], "description": "Prometheus metrics" },
            { "path": "/diagnostics", "methods": ["GET"], "description": "System diagnostics JSON" }
        ]
    })
}

/// Renders Prometheus text-format metrics.
pub fn render_prometheus_metrics(diag: &crate::domain::health::SystemDiagnostics) -> String {
    let mut out = format!(
        "# HELP heav3ns_uptime_seconds Process uptime in seconds\n\
         # TYPE heav3ns_uptime_seconds counter\n\
         heav3ns_uptime_seconds {}\n\
         # HELP heav3ns_content_items_total Total content items managed\n\
         # TYPE heav3ns_content_items_total gauge\n\
         heav3ns_content_items_total {}\n\
         # HELP heav3ns_published_items Total published content items\n\
         # TYPE heav3ns_published_items gauge\n\
         heav3ns_published_items {}\n\
         # HELP heav3ns_quarantine_items_total Items isolated in quarantine\n\
         # TYPE heav3ns_quarantine_items_total gauge\n\
         heav3ns_quarantine_items_total {}\n\
         # HELP heav3ns_cas_blobs Total content-addressable storage blobs\n\
         # TYPE heav3ns_cas_blobs gauge\n\
         heav3ns_cas_blobs {}\n\
         # HELP heav3ns_storage_bytes Total disk storage consumed in bytes\n\
         # TYPE heav3ns_storage_bytes gauge\n\
         heav3ns_storage_bytes {}\n\
         # HELP heav3ns_autonomous_ticks_total Total supervisor maintenance cycles run\n\
         # TYPE heav3ns_autonomous_ticks_total counter\n\
         heav3ns_autonomous_ticks_total {}\n",
        diag.uptime_seconds,
        diag.total_items,
        diag.published_items,
        diag.quarantined_items,
        diag.cas_blobs,
        diag.total_storage_bytes,
        diag.autonomous_ticks_total
    );

    if let Some(cs) = &diag.cache_stats {
        out.push_str(&format!(
            "# HELP heav3ns_cache_hits_total Total JoyRide cache hits\n\
             # TYPE heav3ns_cache_hits_total counter\n\
             heav3ns_cache_hits_total {}\n\
             # HELP heav3ns_cache_misses_total Total JoyRide cache misses\n\
             # TYPE heav3ns_cache_misses_total counter\n\
             heav3ns_cache_misses_total {}\n\
             # HELP heav3ns_cache_entries Total items currently in JoyRide cache\n\
             # TYPE heav3ns_cache_entries gauge\n\
             heav3ns_cache_entries {}\n\
             # HELP heav3ns_cache_bytes Memory consumed by JoyRide cache in bytes\n\
             # TYPE heav3ns_cache_bytes gauge\n\
             heav3ns_cache_bytes {}\n\
             # HELP heav3ns_cache_hit_ratio JoyRide cache hit ratio\n\
             # TYPE heav3ns_cache_hit_ratio gauge\n\
             heav3ns_cache_hit_ratio {:.4}\n",
            cs.hits, cs.misses, cs.total_entries, cs.total_bytes, cs.hit_ratio
        ));
    }

    if let Some(qs) = &diag.queue_stats {
        out.push_str(&format!(
            "# HELP heav3ns_queue_jobs_waiting Total BroccoliQueue waiting jobs\n\
             # TYPE heav3ns_queue_jobs_waiting gauge\n\
             heav3ns_queue_jobs_waiting {}\n\
             # HELP heav3ns_queue_jobs_active Total BroccoliQueue active leased jobs\n\
             # TYPE heav3ns_queue_jobs_active gauge\n\
             heav3ns_queue_jobs_active {}\n\
             # HELP heav3ns_queue_jobs_delayed Total BroccoliQueue delayed jobs\n\
             # TYPE heav3ns_queue_jobs_delayed gauge\n\
             heav3ns_queue_jobs_delayed {}\n\
             # HELP heav3ns_queue_jobs_completed Total BroccoliQueue completed jobs\n\
             # TYPE heav3ns_queue_jobs_completed gauge\n\
             heav3ns_queue_jobs_completed {}\n\
             # HELP heav3ns_queue_jobs_failed Total BroccoliQueue failed jobs\n\
             # TYPE heav3ns_queue_jobs_failed gauge\n\
             heav3ns_queue_jobs_failed {}\n\
             # HELP heav3ns_queue_jobs_total_processed Total BroccoliQueue jobs processed\n\
             # TYPE heav3ns_queue_jobs_total_processed counter\n\
             heav3ns_queue_jobs_total_processed {}\n",
            qs.waiting, qs.active, qs.delayed, qs.completed, qs.failed, qs.total_processed
        ));
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_base_url_pinning_and_json_ld_breakout_escaping() {
        assert_eq!(
            normalize_safe_base_url("https://galx.ai/"),
            "https://galx.ai"
        );
        assert_eq!(normalize_safe_base_url("javascript:alert(1)"), "");
        assert_eq!(
            normalize_safe_base_url("https://galx.ai\r\nX-Injected: 1"),
            ""
        );
        assert_eq!(normalize_safe_base_url("https://galx.ai@evil.example"), "");
        assert_eq!(normalize_safe_base_url("https://galx.ai/<script>"), "");

        let mut post = ContentItem::new(
            "safe-seo-post",
            "Breakout </script><script>alert(1)</script>",
            "## FAQ\n\n### Is it safe?\nYes, </script> is escaped.",
            "GALXAI",
        )
        .unwrap();
        post.seo.canonical_path = Some("/blog/safe-seo-post".to_string());

        let html = render_post_page_with_base_url(&post, "https://galx.ai/");
        assert!(
            html.contains("<link rel=\"canonical\" href=\"https://galx.ai/blog/safe-seo-post\" />")
        );
        assert!(!html.contains("</script><script>alert(1)</script>"));
        assert!(html.contains("<\\/script>"));
        assert!(html.contains("\"@type\":\"BlogPosting\""));
        assert!(html.contains("\"@type\":\"FAQPage\""));
        assert!(
            html.contains("\"publisher\":{\"@type\":\"Organization\",\"name\":\"HEAV3NS-PRESS\"}")
        );
    }

    #[test]
    fn test_anti_html_and_meta_robots_smuggling() {
        let mut post = ContentItem::new(
            "smuggle-test",
            "Title <meta name=\"robots\" content=\"noindex\">",
            "Body <script>alert(1)</script> and <meta name=\"robots\" content=\"noindex\">",
            "Author",
        )
        .unwrap();
        post.seo.meta_description =
            Some("Desc \"><meta name=\"robots\" content=\"noindex\">".to_string());

        let html = render_post_page_with_base_url(&post, "https://galx.ai");
        assert!(!html.contains("<meta name=\"robots\""));
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;meta name=&quot;robots&quot;"));

        let search_html = render_search_page("test", &[]);
        assert!(search_html.contains("<meta name=\"robots\" content=\"noindex, follow\" />"));
    }
}
