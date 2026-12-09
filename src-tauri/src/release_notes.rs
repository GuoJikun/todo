//! GitHub Release 正文（Markdown）→ 更新弹窗里的只读 HTML 片段。
//!
//! 为什么不用 `pulldown_cmark::html::push_html`：那个实现会把链接渲染成
//! `<a href>`，也会把正文里的原始 HTML 原样透传。前者会让 WebView 自己在弹窗里
//! 导航走——弹窗开着，一导航整个应用就没了，连后退键都救不回来；后者等于把远端
//! 的 Release 正文当成可执行内容注入页面。所以这里走事件流自己拼 HTML：
//!
//! - 所有文本都转义（`& < > " '`），属性同样转义；
//! - 链接只保留文字，不输出 `<a>`。更新说明是给我们自己的 CHANGELOG 用的，
//!   里面没有必须点开的链接，为它再多一条「打开外链」的通道不划算；
//! - 图片整段丢弃：远端图片既占空间，也是唯一会让弹窗偷偷联网的元素；
//! - 正文里的原始 HTML 整段丢弃，只保留 Markdown 结构。
//!
//! 输出只包含本文件自己写的标签，前端可以放心 `v-html`。

use std::fmt::Write as _;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// 把 Release 正文渲染成可直接 `v-html` 的 HTML 片段。
pub fn render(markdown: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut out = String::with_capacity(markdown.len() * 3 / 2 + 64);

    // 表格对齐与当前列号，只在 `<table>` 生命周期内有效
    let mut alignment: Vec<Alignment> = Vec::new();
    let mut column = 0usize;
    let mut in_head = false;
    // 图片内部的文本是 alt，整段图片都要丢掉，先记个深度把内部事件吃掉
    let mut image_depth = 0usize;

    for event in Parser::new_ext(markdown, options) {
        if image_depth > 0 {
            match event {
                Event::Start(Tag::Image { .. }) => image_depth += 1,
                Event::End(TagEnd::Image) => image_depth -= 1,
                _ => {}
            }
            continue;
        }

        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph => out.push_str("<p>"),
                Tag::Heading { level, .. } => {
                    let _ = write!(out, "<{}>", heading_tag(level));
                }
                Tag::BlockQuote(_) => out.push_str("<blockquote>"),
                Tag::CodeBlock(kind) => push_code_open(&mut out, kind),
                Tag::List(start) => match start {
                    Some(first) if first != 1 => {
                        let _ = write!(out, "<ol start=\"{first}\">");
                    }
                    Some(_) => out.push_str("<ol>"),
                    None => out.push_str("<ul>"),
                },
                Tag::Item => out.push_str("<li>"),
                Tag::Table(aligns) => {
                    alignment = aligns;
                    column = 0;
                    out.push_str("<table>");
                }
                Tag::TableHead => {
                    in_head = true;
                    // 表头没有 `TableRow` 事件，`<tr>` 只能自己补
                    out.push_str("<thead><tr>");
                }
                Tag::TableRow => {
                    column = 0;
                    out.push_str("<tr>");
                }
                Tag::TableCell => {
                    let tag = if in_head { "th" } else { "td" };
                    match alignment.get(column).copied().unwrap_or(Alignment::None) {
                        Alignment::Left => {
                            let _ = write!(out, "<{tag} class=\"al\">");
                        }
                        Alignment::Center => {
                            let _ = write!(out, "<{tag} class=\"ac\">");
                        }
                        Alignment::Right => {
                            let _ = write!(out, "<{tag} class=\"ar\">");
                        }
                        Alignment::None => {
                            let _ = write!(out, "<{tag}>");
                        }
                    }
                }
                Tag::Emphasis => out.push_str("<em>"),
                Tag::Strong => out.push_str("<strong>"),
                Tag::Strikethrough => out.push_str("<del>"),
                // 链接只留文字，见文件顶部说明
                Tag::Link { .. } => {}
                Tag::Image { .. } => image_depth += 1,
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph => out.push_str("</p>"),
                TagEnd::Heading(level) => {
                    let _ = write!(out, "</{}>", heading_tag(level));
                }
                TagEnd::BlockQuote(_) => out.push_str("</blockquote>"),
                TagEnd::CodeBlock => out.push_str("</code></pre>"),
                TagEnd::List(ordered) => out.push_str(if ordered { "</ol>" } else { "</ul>" }),
                TagEnd::Item => out.push_str("</li>"),
                TagEnd::Table => out.push_str("</tbody></table>"),
                TagEnd::TableHead => {
                    in_head = false;
                    column = 0;
                    out.push_str("</tr></thead><tbody>");
                }
                TagEnd::TableRow => out.push_str("</tr>"),
                TagEnd::TableCell => {
                    let tag = if in_head { "th" } else { "td" };
                    let _ = write!(out, "</{tag}>");
                    column += 1;
                }
                TagEnd::Emphasis => out.push_str("</em>"),
                TagEnd::Strong => out.push_str("</strong>"),
                TagEnd::Strikethrough => out.push_str("</del>"),
                TagEnd::Link | TagEnd::Image => {}
                _ => {}
            },
            Event::Text(text) => out.push_str(&escape(&text)),
            Event::Code(code) => {
                let _ = write!(out, "<code>{}</code>", escape(&code));
            }
            Event::SoftBreak => out.push('\n'),
            Event::HardBreak => out.push_str("<br>"),
            Event::Rule => out.push_str("<hr>"),
            Event::TaskListMarker(checked) => {
                let mark = if checked { "\u{2611}" } else { "\u{2610}" };
                let _ = write!(out, "<span class=\"task\">{mark}</span>");
            }
            // 原始 HTML 一律丢弃：远端正文不该往页面里塞标签
            Event::Html(_) | Event::InlineHtml(_) => {}
            _ => {}
        }
    }

    out
}

fn push_code_open(out: &mut String, kind: CodeBlockKind<'_>) {
    match kind {
        CodeBlockKind::Fenced(info) => {
            let lang = info.split_whitespace().next().unwrap_or("");
            if lang.is_empty() {
                out.push_str("<pre><code>");
            } else {
                let _ = write!(out, "<pre><code class=\"language-{}\">", escape(lang));
            }
        }
        CodeBlockKind::Indented => out.push_str("<pre><code>"),
    }
}

fn heading_tag(level: HeadingLevel) -> &'static str {
    match level {
        HeadingLevel::H1 => "h1",
        HeadingLevel::H2 => "h2",
        HeadingLevel::H3 => "h3",
        HeadingLevel::H4 => "h4",
        HeadingLevel::H5 => "h5",
        HeadingLevel::H6 => "h6",
    }
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_lists_and_inline_code() {
        let html = render("## 修复\n\n- 修复：`a < b` 的判断\n- 第二项\n");
        assert!(html.contains("<h2>修复</h2>"), "{html}");
        assert!(html.contains("<ul>"), "{html}");
        assert!(
            html.contains("<li>修复：<code>a &lt; b</code> 的判断</li>"),
            "{html}"
        );
        assert!(html.contains("<li>第二项</li>"), "{html}");
    }

    #[test]
    fn text_is_escaped() {
        let html = render("a & b，1 < 2，\"引号\"与'撇号'");
        assert!(html.contains("a &amp; b"), "{html}");
        assert!(html.contains("1 &lt; 2"), "{html}");
        assert!(html.contains("&quot;引号&quot;"), "{html}");
        assert!(html.contains("&#39;撇号&#39;"), "{html}");
    }

    /// 链接只留文字：不产出可导航的锚点，也不保留 javascript: 这类协议
    #[test]
    fn link_keeps_text_only() {
        let html = render("[发布页](https://example.com/x) [坏链接](javascript:alert(1))");
        assert!(!html.contains("<a"), "{html}");
        assert!(!html.contains("javascript"), "{html}");
        assert!(!html.contains("https://example.com"), "{html}");
        assert!(html.contains("发布页"), "{html}");
        assert!(html.contains("坏链接"), "{html}");
    }

    /// 图片整段丢弃，alt 不能漏成正文
    #[test]
    fn image_is_dropped_entirely() {
        let html = render("前![截图](https://example.com/a.png)后");
        assert!(!html.contains("<img"), "{html}");
        assert!(!html.contains("截图"), "{html}");
        assert!(html.contains("前后"), "{html}");
    }

    #[test]
    fn code_fence_language_is_stamped() {
        let html = render("```rust\nfn main() {}\n```\n");
        assert!(
            html.contains("<pre><code class=\"language-rust\">"),
            "{html}"
        );
        assert!(html.contains("fn main() {}"), "{html}");
    }

    #[test]
    fn raw_html_block_is_dropped() {
        let html = render("<details>\n<summary>展开</summary>\n\n正文\n\n</details>\n");
        assert!(!html.contains("<details>"), "{html}");
        assert!(html.contains("<p>正文</p>"), "{html}");
    }

    #[test]
    fn nested_list_and_blockquote() {
        let html = render("> 引用\n\n1. 一\n2. 二\n\n   - 子项\n");
        assert!(html.contains("<blockquote>"), "{html}");
        assert!(html.contains("<ol>"), "{html}");
        assert!(html.contains("<ul>"), "{html}");
    }

    #[test]
    fn empty_input_stays_empty() {
        assert!(render("").is_empty());
    }

    #[test]
    fn table_gets_head_body_and_alignment() {
        let html = render("| 甲 | 乙 |\n| :- | -: |\n| 1 | 2 |\n");
        assert_eq!(
            html,
            "<table><thead><tr><th class=\"al\">甲</th>\
             <th class=\"ar\">乙</th></tr></thead><tbody><tr><td class=\"al\">1</td>\
             <td class=\"ar\">2</td></tr></tbody></table>",
        );
    }
}
