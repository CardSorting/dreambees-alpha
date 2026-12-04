// [LAYER: PLUMBING]
//! Zero-dependency, pure stateless Markdown to HTML converter and frontmatter parser.
//! Safely sanitizes output to neutralize XSS vectors. 0% I/O, zero upward zone dependencies.

use std::collections::HashMap;

use crate::plumbing::markdown_editorial::allocate_heading_id;
pub use crate::plumbing::markdown_editorial::{
    extract_faqs, extract_frontmatter, extract_toc, heading_id_anchor, parse_frontmatter_map,
    strip_inline_markdown, MarkdownFaqItem, MarkdownTocEntry,
};

/// Escapes raw HTML special characters (&, <, >, ", ').
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Counts whitespace-delimited words in Markdown/text.
pub fn count_words(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Computes estimated reading time in minutes (assumes ~200 wpm, minimum 1 min).
pub fn estimate_reading_time(text: &str) -> usize {
    count_words(text).div_ceil(200).max(1)
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.len() < 3 {
        return false;
    }
    let first = compact.chars().next().unwrap_or(' ');
    matches!(first, '-' | '*' | '_') && compact.chars().all(|c| c == first)
}

fn split_table_row(line: &str) -> Vec<String> {
    let mut s = line.trim();
    if let Some(rest) = s.strip_prefix('|') {
        s = rest;
    }
    if let Some(rest) = s.strip_suffix('|') {
        s = rest;
    }
    s.split('|').map(|c| c.trim().to_string()).collect()
}

fn parse_table_alignments(line: &str) -> Option<Vec<&'static str>> {
    if !line.contains('|') {
        return None;
    }
    let cells = split_table_row(line);
    if cells.is_empty() {
        return None;
    }
    let mut aligns = Vec::with_capacity(cells.len());
    for cell in &cells {
        let c = cell.trim();
        if c.is_empty() {
            return None;
        }
        let left = c.starts_with(':');
        let right = c.ends_with(':');
        let core = c.trim_start_matches(':').trim_end_matches(':');
        if core.is_empty() || !core.chars().all(|ch| ch == '-') {
            return None;
        }
        let align = match (left, right) {
            (true, true) => "center",
            (false, true) => "right",
            _ => "left",
        };
        aligns.push(align);
    }
    Some(aligns)
}

/// Converts Markdown (headings with anchors, GFM tables, lists, code blocks, blockquotes, hr, inline formatting) into semantic, sanitized HTML.
pub fn markdown_to_html(md: &str) -> String {
    let mut html = String::new();
    let mut in_code_block = false;
    let mut in_list = false;
    let mut in_ordered_list = false;
    let mut seen_ids: HashMap<String, usize> = HashMap::new();
    let lines: Vec<&str> = md.lines().collect();
    let mut idx = 0;

    while idx < lines.len() {
        let line = lines[idx];
        let trimmed = line.trim();

        // Fenced code blocks
        if trimmed.starts_with("```") {
            if in_code_block {
                html.push_str("</code></pre>\n");
                in_code_block = false;
            } else {
                if in_list {
                    html.push_str("</ul>\n");
                    in_list = false;
                }
                if in_ordered_list {
                    html.push_str("</ol>\n");
                    in_ordered_list = false;
                }
                let lang = trimmed.trim_start_matches('`').trim();
                if lang.is_empty() {
                    html.push_str("<pre><code>");
                } else {
                    html.push_str(&format!(
                        "<pre><code class=\"language-{}\">",
                        escape_html(lang)
                    ));
                }
                in_code_block = true;
            }
            idx += 1;
            continue;
        }

        if in_code_block {
            html.push_str(&escape_html(line));
            html.push('\n');
            idx += 1;
            continue;
        }

        // Empty line resets lists
        if trimmed.is_empty() {
            if in_list {
                html.push_str("</ul>\n");
                in_list = false;
            }
            if in_ordered_list {
                html.push_str("</ol>\n");
                in_ordered_list = false;
            }
            idx += 1;
            continue;
        }

        // GFM Tables: header row + separator row
        if trimmed.contains('|') && idx + 1 < lines.len() {
            if let Some(aligns) = parse_table_alignments(lines[idx + 1].trim()) {
                if in_list {
                    html.push_str("</ul>\n");
                    in_list = false;
                }
                if in_ordered_list {
                    html.push_str("</ol>\n");
                    in_ordered_list = false;
                }
                let headers = split_table_row(trimmed);
                html.push_str("<div class=\"table-wrap\"><table>\n<thead><tr>");
                for (col_i, h) in headers.iter().enumerate() {
                    let align = aligns.get(col_i).copied().unwrap_or("left");
                    html.push_str(&format!(
                        "<th style=\"text-align:{align}\">{}</th>",
                        render_inline_spans(h)
                    ));
                }
                html.push_str("</tr></thead>\n<tbody>\n");
                idx += 2;
                while idx < lines.len() {
                    let row_line = lines[idx].trim();
                    if row_line.is_empty() || !row_line.contains('|') {
                        break;
                    }
                    let cells = split_table_row(row_line);
                    html.push_str("<tr>");
                    for col_i in 0..headers.len() {
                        let cell_text = cells.get(col_i).map(String::as_str).unwrap_or("");
                        let align = aligns.get(col_i).copied().unwrap_or("left");
                        html.push_str(&format!(
                            "<td style=\"text-align:{align}\">{}</td>",
                            render_inline_spans(cell_text)
                        ));
                    }
                    html.push_str("</tr>\n");
                    idx += 1;
                }
                html.push_str("</tbody>\n</table></div>\n");
                continue;
            }
        }

        // Unordered lists
        if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            if !in_list {
                if in_ordered_list {
                    html.push_str("</ol>\n");
                    in_ordered_list = false;
                }
                html.push_str("<ul>\n");
                in_list = true;
            }
            let item_text = &trimmed[2..];
            html.push_str(&format!("  <li>{}</li>\n", render_inline_spans(item_text)));
            idx += 1;
            continue;
        }

        // Ordered lists
        if let Some(dot_idx) = trimmed.find(". ") {
            let prefix = &trimmed[..dot_idx];
            if dot_idx > 0 && prefix.chars().all(|c| c.is_ascii_digit()) {
                if !in_ordered_list {
                    if in_list {
                        html.push_str("</ul>\n");
                        in_list = false;
                    }
                    html.push_str("<ol>\n");
                    in_ordered_list = true;
                }
                let item_text = &trimmed[dot_idx + 2..];
                html.push_str(&format!("  <li>{}</li>\n", render_inline_spans(item_text)));
                idx += 1;
                continue;
            }
        }

        // If not in a list anymore, close list tags
        if in_list {
            html.push_str("</ul>\n");
            in_list = false;
        }
        if in_ordered_list {
            html.push_str("</ol>\n");
            in_ordered_list = false;
        }

        // Horizontal rule
        if is_horizontal_rule(trimmed) {
            html.push_str("<hr />\n");
            idx += 1;
            continue;
        }

        // Headings with deterministic anchor IDs (h2..=h6 for TOC/deep-links; h1 kept clean)
        if trimmed.starts_with('#') {
            let hashes = trimmed.chars().take_while(|c| *c == '#').count();
            if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
                let text = trimmed[hashes + 1..].trim();
                let id = allocate_heading_id(&mut seen_ids, text);
                if hashes == 1 {
                    html.push_str(&format!("<h1>{}</h1>\n", render_inline_spans(text)));
                } else {
                    html.push_str(&format!(
                        "<h{} id=\"{}\">{}</h{}>\n",
                        hashes,
                        escape_html(&id),
                        render_inline_spans(text),
                        hashes
                    ));
                }
                idx += 1;
                continue;
            }
        }

        // Blockquotes
        if let Some(quote_text) = trimmed.strip_prefix("> ") {
            html.push_str(&format!(
                "<blockquote><p>{}</p></blockquote>\n",
                render_inline_spans(quote_text)
            ));
            idx += 1;
            continue;
        }

        // Standard paragraph
        html.push_str(&format!("<p>{}</p>\n", render_inline_spans(trimmed)));
        idx += 1;
    }

    if in_code_block {
        html.push_str("</code></pre>\n");
    }
    if in_list {
        html.push_str("</ul>\n");
    }
    if in_ordered_list {
        html.push_str("</ol>\n");
    }

    html
}

/// Renders inline formatting: bold, italic, inline code, and links.
fn push_escaped_char(out: &mut String, ch: char) {
    match ch {
        '&' => out.push_str("&amp;"),
        '<' => out.push_str("&lt;"),
        '>' => out.push_str("&gt;"),
        '"' => out.push_str("&quot;"),
        '\'' => out.push_str("&#39;"),
        other => out.push(other),
    }
}

fn is_external_untrusted_url(trimmed_url: &str) -> bool {
    let lower = trimmed_url.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_port.split(':').next().unwrap_or("");
    !(host == "galx.ai" || host.ends_with(".galx.ai"))
}

fn sanitize_url_attr(raw: &str) -> String {
    let trimmed_url = raw.trim();
    let is_safe_relative = trimmed_url.starts_with('/') && !trimmed_url.starts_with("//");
    if (trimmed_url.starts_with("http://")
        || trimmed_url.starts_with("https://")
        || is_safe_relative
        || trimmed_url.starts_with('#'))
        && !trimmed_url.chars().any(char::is_whitespace)
        && !trimmed_url.chars().any(char::is_control)
    {
        escape_html(trimmed_url)
    } else {
        "#".to_string()
    }
}

fn render_inline_spans(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut no_backtick = false;
    let mut no_bold = false;
    let mut no_strike = false;
    let mut no_italic = false;
    let mut no_link_close_bracket = false;

    while i < len {
        // Inline code `...`
        if chars[i] == '`' && !no_backtick {
            if let Some(close) = chars[i + 1..].iter().position(|&c| c == '`') {
                let code_content: String = chars[i + 1..i + 1 + close].iter().collect();
                out.push_str("<code>");
                out.push_str(&escape_html(&code_content));
                out.push_str("</code>");
                i += close + 2;
                continue;
            }
            no_backtick = true;
        }

        // Strikethrough ~~...~~
        if i + 1 < len && chars[i] == '~' && chars[i + 1] == '~' && !no_strike {
            let rest = &chars[i + 2..];
            if let Some(close) = rest.windows(2).position(|w| w[0] == '~' && w[1] == '~') {
                let strike_content: String = rest[..close].iter().collect();
                out.push_str("<del>");
                out.push_str(&render_inline_spans(&strike_content));
                out.push_str("</del>");
                i += close + 4;
                continue;
            }
            no_strike = true;
        }

        // Bold **...**
        if i + 1 < len && chars[i] == '*' && chars[i + 1] == '*' && !no_bold {
            let rest = &chars[i + 2..];
            if let Some(close) = rest.windows(2).position(|w| w[0] == '*' && w[1] == '*') {
                let bold_content: String = rest[..close].iter().collect();
                out.push_str("<strong>");
                out.push_str(&render_inline_spans(&bold_content));
                out.push_str("</strong>");
                i += close + 4;
                continue;
            }
            no_bold = true;
        }

        // Italic *...*
        if chars[i] == '*' && !no_italic {
            let rest = &chars[i + 1..];
            if let Some(close) = rest.iter().position(|&c| c == '*') {
                let italic_content: String = rest[..close].iter().collect();
                out.push_str("<em>");
                out.push_str(&render_inline_spans(&italic_content));
                out.push_str("</em>");
                i += close + 2;
                continue;
            }
            no_italic = true;
        }

        // Images ![alt](url)
        if chars[i] == '!' && i + 1 < len && chars[i + 1] == '[' {
            if let Some(close_bracket) = chars[i + 2..].iter().position(|&c| c == ']') {
                let alt_idx = i + 2;
                let after_bracket = alt_idx + close_bracket + 1;
                if after_bracket < len && chars[after_bracket] == '(' {
                    if let Some(close_paren) =
                        chars[after_bracket + 1..].iter().position(|&c| c == ')')
                    {
                        let alt_slice: String =
                            chars[alt_idx..alt_idx + close_bracket].iter().collect();
                        let url_slice: String = chars
                            [after_bracket + 1..after_bracket + 1 + close_paren]
                            .iter()
                            .collect();
                        let safe_url = sanitize_url_attr(&url_slice);
                        let safe_alt = escape_html(alt_slice.trim());
                        out.push_str(&format!(
                            "<img src=\"{safe_url}\" alt=\"{safe_alt}\" loading=\"lazy\" />"
                        ));
                        i = after_bracket + 1 + close_paren + 1;
                        continue;
                    }
                }
            }
        }

        // Links [text](url)
        if chars[i] == '[' && !no_link_close_bracket {
            if let Some(close_bracket) = chars[i + 1..].iter().position(|&c| c == ']') {
                let link_text_idx = i + 1;
                let after_bracket = link_text_idx + close_bracket + 1;
                if after_bracket < len && chars[after_bracket] == '(' {
                    if let Some(close_paren) =
                        chars[after_bracket + 1..].iter().position(|&c| c == ')')
                    {
                        let text_slice: String = chars
                            [link_text_idx..link_text_idx + close_bracket]
                            .iter()
                            .collect();
                        let url_slice: String = chars
                            [after_bracket + 1..after_bracket + 1 + close_paren]
                            .iter()
                            .collect();
                        let safe_url = sanitize_url_attr(&url_slice);
                        let safe_text = render_inline_spans(&text_slice);
                        if safe_url != "#" && is_external_untrusted_url(url_slice.trim()) {
                            out.push_str(&format!(
                                "<a href=\"{safe_url}\" rel=\"ugc nofollow noopener noreferrer\">{safe_text}</a>"
                            ));
                        } else {
                            out.push_str(&format!("<a href=\"{safe_url}\">{safe_text}</a>"));
                        }
                        i = after_bracket + 1 + close_paren + 1;
                        continue;
                    }
                }
            } else {
                no_link_close_bracket = true;
            }
        }

        push_escaped_char(&mut out, chars[i]);
        i += 1;
    }

    out
}

/// Generates an excerpt of plain text from markdown (first ~160 characters).
pub fn generate_excerpt(md: &str, max_len: usize) -> String {
    let mut plain = String::new();
    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.starts_with("```") || trimmed.is_empty() {
            continue;
        }
        for ch in trimmed.chars() {
            if ch != '*' && ch != '`' && ch != '[' && ch != ']' && ch != '(' && ch != ')' {
                plain.push(ch);
            }
        }
        plain.push(' ');
        if plain.chars().count() >= max_len {
            break;
        }
    }
    let trimmed = plain.trim();
    let char_count = trimmed.chars().count();
    if char_count > max_len {
        let truncated: String = trimmed.chars().take(max_len).collect();
        format!("{truncated}...")
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_frontmatter() {
        let doc = "---\ntitle: Hello\nslug: hello-world\n---\n# Post Title\nThis is content.";
        let (fm, body) = extract_frontmatter(doc);
        assert_eq!(fm.unwrap(), "title: Hello\nslug: hello-world");
        assert_eq!(body, "# Post Title\nThis is content.");
    }

    #[test]
    fn test_markdown_to_html_basic() {
        let md = "# Title\n\nThis is **bold** and *italic* and `code`.\n\n- Item 1\n- Item 2";
        let html = markdown_to_html(md);
        assert!(html.contains("<h1>Title</h1>"));
        assert!(html.contains(
            "<p>This is <strong>bold</strong> and <em>italic</em> and <code>code</code>.</p>"
        ));
        assert!(html.contains("<ul>\n  <li>Item 1</li>\n  <li>Item 2</li>\n</ul>"));
    }

    #[test]
    fn test_xss_sanitization() {
        let md = "<script>alert('xss')</script>";
        let html = markdown_to_html(md);
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
    }

    #[test]
    fn test_estimate_reading_time() {
        let text = "hello ".repeat(50);
        assert_eq!(estimate_reading_time(&text), 1);
        let long_text = "word ".repeat(450);
        assert_eq!(estimate_reading_time(&long_text), 3);
    }

    #[test]
    fn test_multibyte_excerpt_panic() {
        let md = "你好世界 ".repeat(30);
        let excerpt = generate_excerpt(&md, 160);
        assert!(!excerpt.is_empty());
    }

    #[test]
    fn test_gfm_table_hr_images_and_strikethrough() {
        let md = "## Overview\n\n| Feature | GALXAI | OpenRouter |\n| :--- | :---: | ---: |\n| Reuse | **Yes** | No |\n\n---\n\nSee ![Logo](https://example.com/logo.png) and ~~old~~ and ![Bad](javascript:alert(1)).";
        let html = markdown_to_html(md);
        assert!(html.contains("<h2 id=\"overview\">Overview</h2>"));
        assert!(html.contains("<table>"));
        assert!(html.contains("<th style=\"text-align:center\">GALXAI</th>"));
        assert!(html.contains("<td style=\"text-align:center\"><strong>Yes</strong></td>"));
        assert!(html.contains("<hr />"));
        assert!(html.contains(
            "<img src=\"https://example.com/logo.png\" alt=\"Logo\" loading=\"lazy\" />"
        ));
        assert!(html.contains("<del>old</del>"));
        assert!(html.contains("<img src=\"#\" alt=\"Bad\" loading=\"lazy\" />"));
    }

    #[test]
    fn test_external_link_hygiene_and_first_party_allowlist() {
        let md = concat!(
            "[Internal](/alternatives/openrouter) ",
            "[FirstParty](https://galx.ai/blog) ",
            "[Subdomain](https://docs.galx.ai/guide) ",
            "[External](https://outsider-spam.example/promo) ",
            "[UserInfoSpoof](https://galx.ai@evil.example/phish) ",
            "[Unsafe](javascript:alert(1))"
        );
        let html = markdown_to_html(md);
        assert!(html.contains("<a href=\"/alternatives/openrouter\">Internal</a>"));
        assert!(html.contains("<a href=\"https://galx.ai/blog\">FirstParty</a>"));
        assert!(html.contains("<a href=\"https://docs.galx.ai/guide\">Subdomain</a>"));
        assert!(html.contains(
            "<a href=\"https://outsider-spam.example/promo\" rel=\"ugc nofollow noopener noreferrer\">External</a>"
        ));
        assert!(html.contains(
            "<a href=\"https://galx.ai@evil.example/phish\" rel=\"ugc nofollow noopener noreferrer\">UserInfoSpoof</a>"
        ));
        assert!(html.contains("<a href=\"#\">Unsafe</a>"));
    }
}
