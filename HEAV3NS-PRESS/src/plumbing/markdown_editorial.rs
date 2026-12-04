// [LAYER: PLUMBING]
//! Pure, stateless editorial Markdown extractors (frontmatter map, TOC, FAQ, heading anchors).
//! 0% I/O, zero upward zone dependencies.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

/// Splits document content into an optional YAML-style frontmatter block and the markdown body.
pub fn extract_frontmatter(raw: &str) -> (Option<String>, String) {
    let mut lines = raw.lines();
    if let Some(first_line) = lines.next() {
        if first_line.trim() == "---" {
            let mut fm_lines = Vec::new();
            let mut found_closing = false;
            let mut body_lines = Vec::new();

            for line in lines {
                if !found_closing {
                    if line.trim() == "---" {
                        found_closing = true;
                    } else {
                        fm_lines.push(line);
                    }
                } else {
                    body_lines.push(line);
                }
            }

            if found_closing {
                let frontmatter = fm_lines.join("\n").trim().to_string();
                let body = body_lines
                    .join("\n")
                    .trim_start_matches(['\r', '\n'])
                    .to_string();
                return (Some(frontmatter), body);
            }
        }
    }
    (None, raw.to_string())
}

/// Table of contents heading entry extracted from Markdown (`h2`/`h3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkdownTocEntry {
    pub id: String,
    pub text: String,
    pub level: u8,
}

/// FAQ question/answer pair extracted from a `## FAQ` Markdown section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkdownFaqItem {
    pub question: String,
    pub answer: String,
}

/// Parses YAML-style `key: value` frontmatter into a deterministic map and returns `(map, body)`.
pub fn parse_frontmatter_map(raw: &str) -> (BTreeMap<String, String>, String) {
    let (fm_opt, body) = extract_frontmatter(raw);
    let mut map = BTreeMap::new();
    if let Some(fm) = fm_opt {
        for line in fm.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once(':') {
                let key = k.trim().to_string();
                let mut val = v.trim().to_string();
                if ((val.starts_with('"') && val.ends_with('"'))
                    || (val.starts_with('\'') && val.ends_with('\'')))
                    && val.len() >= 2
                {
                    val = val[1..val.len() - 1].to_string();
                }
                if !key.is_empty() {
                    map.insert(key, val);
                }
            }
        }
    }
    (map, body)
}

/// Generates a deterministic, URL-safe anchor ID from heading text.
pub fn heading_id_anchor(text: &str) -> String {
    let plain = strip_inline_markdown(text);
    let mut out = String::with_capacity(plain.len());
    let mut last_dash = true;
    for ch in plain.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if (ch == '-' || ch == '_' || ch.is_whitespace()) && !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    if out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "section".to_string()
    } else {
        out
    }
}

pub(crate) fn allocate_heading_id(seen: &mut HashMap<String, usize>, text: &str) -> String {
    let base = heading_id_anchor(text);
    let count = seen.entry(base.clone()).or_insert(0);
    *count += 1;
    if *count == 1 {
        base
    } else {
        format!("{base}-{}", *count)
    }
}

/// Strips basic inline Markdown markers (`**`, `*`, `` ` ``, `~~`, `[text](url)`) to plain text.
pub fn strip_inline_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        if chars[i] == '!' && i + 1 < len && chars[i + 1] == '[' {
            if let Some(close_b) = chars[i + 2..].iter().position(|&c| c == ']') {
                let after_b = i + 2 + close_b + 1;
                if after_b < len && chars[after_b] == '(' {
                    if let Some(close_p) = chars[after_b + 1..].iter().position(|&c| c == ')') {
                        let alt: String = chars[i + 2..i + 2 + close_b].iter().collect();
                        out.push_str(&alt);
                        i = after_b + 1 + close_p + 1;
                        continue;
                    }
                }
            }
        }
        if chars[i] == '[' {
            if let Some(close_b) = chars[i + 1..].iter().position(|&c| c == ']') {
                let after_b = i + 1 + close_b + 1;
                if after_b < len && chars[after_b] == '(' {
                    if let Some(close_p) = chars[after_b + 1..].iter().position(|&c| c == ')') {
                        let label: String = chars[i + 1..i + 1 + close_b].iter().collect();
                        out.push_str(&strip_inline_markdown(&label));
                        i = after_b + 1 + close_p + 1;
                        continue;
                    }
                }
            }
        }
        if matches!(chars[i], '*' | '`' | '~') {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out.trim().to_string()
}

/// Extracts a Table of Contents (`h2` and `h3` headings) from Markdown, skipping fenced code blocks.
pub fn extract_toc(md: &str) -> Vec<MarkdownTocEntry> {
    let mut toc = Vec::new();
    let mut in_code_block = false;
    let mut seen_ids: HashMap<String, usize> = HashMap::new();

    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code_block = !in_code_block;
            continue;
        }
        if in_code_block {
            continue;
        }
        if trimmed.starts_with('#') {
            let hashes = trimmed.chars().take_while(|c| *c == '#').count();
            if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
                let raw_text = trimmed[hashes + 1..].trim();
                let id = allocate_heading_id(&mut seen_ids, raw_text);
                if hashes == 2 || hashes == 3 {
                    toc.push(MarkdownTocEntry {
                        id,
                        text: strip_inline_markdown(raw_text),
                        level: hashes as u8,
                    });
                }
            }
        }
    }
    toc
}

fn flush_faq_item(q_opt: &mut Option<String>, a: &mut Vec<String>, out: &mut Vec<MarkdownFaqItem>) {
    if let Some(q) = q_opt.take() {
        let ans = a.join(" ").trim().to_string();
        if !q.is_empty() && !ans.is_empty() {
            out.push(MarkdownFaqItem {
                question: q,
                answer: ans,
            });
        }
    }
    a.clear();
}

/// Extracts FAQ items from a `## FAQ` or `## Frequently Asked Questions` section (`### Question`).
pub fn extract_faqs(md: &str) -> Vec<MarkdownFaqItem> {
    let mut faqs = Vec::new();
    let mut in_code_block = false;
    let mut in_faq_section = false;
    let mut current_q: Option<String> = None;
    let mut current_a: Vec<String> = Vec::new();

    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code_block = !in_code_block;
            continue;
        }
        if in_code_block {
            continue;
        }
        if let Some(h2) = trimmed.strip_prefix("## ") {
            let title_lower = strip_inline_markdown(h2).to_ascii_lowercase();
            if in_faq_section {
                flush_faq_item(&mut current_q, &mut current_a, &mut faqs);
                break;
            }
            if title_lower == "faq"
                || title_lower == "faqs"
                || title_lower.starts_with("frequently asked questions")
            {
                in_faq_section = true;
            }
            continue;
        }
        if !in_faq_section {
            continue;
        }
        if let Some(h3) = trimmed.strip_prefix("### ") {
            flush_faq_item(&mut current_q, &mut current_a, &mut faqs);
            current_q = Some(strip_inline_markdown(h3));
            continue;
        }
        if current_q.is_some() && !trimmed.is_empty() {
            let clean = trimmed
                .strip_prefix("- ")
                .or_else(|| trimmed.strip_prefix("* "))
                .unwrap_or(trimmed);
            current_a.push(strip_inline_markdown(clean));
        }
    }
    flush_faq_item(&mut current_q, &mut current_a, &mut faqs);
    faqs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_frontmatter_map_and_toc_and_faqs() {
        let doc = "---\nslug: openrouter-alternative\ntitle: \"GALXAI vs OpenRouter\"\ntags: inference, joyride\n---\n## Overview\n\n### Cost Comparison\n\n## FAQ\n\n### Why switch?\nBecause JoyRide reuses deterministic results.\n";
        let (fm, body) = parse_frontmatter_map(doc);
        assert_eq!(fm.get("slug").unwrap(), "openrouter-alternative");
        assert_eq!(fm.get("title").unwrap(), "GALXAI vs OpenRouter");
        assert_eq!(fm.get("tags").unwrap(), "inference, joyride");

        let toc = extract_toc(&body);
        assert_eq!(toc.len(), 4);
        assert_eq!(toc[0].id, "overview");
        assert_eq!(toc[0].level, 2);
        assert_eq!(toc[1].id, "cost-comparison");
        assert_eq!(toc[1].level, 3);
        assert_eq!(toc[2].id, "faq");
        assert_eq!(toc[3].id, "why-switch");

        let faqs = extract_faqs(&body);
        assert_eq!(faqs.len(), 1);
        assert_eq!(faqs[0].question, "Why switch?");
        assert_eq!(
            faqs[0].answer,
            "Because JoyRide reuses deterministic results."
        );
    }
}
