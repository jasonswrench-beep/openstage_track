//! Writes a report as one web page that needs no other file and runs no script.

use std::borrow::Cow;

use crate::document::{Block, Document, Item, Mark, Tone};

const STYLE: &str = include_str!("report.css");
const LOGO: &str = include_str!("../../../src/logo.svg");

pub fn render(document: &Document) -> String {
    let title = escape(&document.title);
    let mut blocks = String::new();
    for block in &document.blocks {
        write_block(block, &mut blocks);
    }
    // The logo has a title of its own, which would repeat the name beside it.
    let logo = LOGO.replacen("role=\"img\"", "aria-hidden=\"true\"", 1);
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>{title}</title>
<style>
{STYLE}</style>
</head>
<body>
<header>{logo}<span>OpenStage Track</span></header>
<main>
<h1>{title}</h1>
<p class="outcome {tone}">{mark} {summary}</p>
{blocks}</main>
<footer>{footer}</footer>
</body>
</html>
"#,
        logo = logo.trim(),
        tone = tone(document.outcome),
        mark = badge(document.outcome),
        summary = escape(&document.summary),
        footer = escape(&document.footer),
    )
}

fn write_block(block: &Block, out: &mut String) {
    match block {
        Block::Heading { level, text, mark } => {
            let mark = mark.map_or_else(String::new, |mark| format!(" {}", badge(mark)));
            *out += &format!("<h{level}>{}{mark}</h{level}>\n", escape(text));
        }
        Block::Paragraph { text } => *out += &format!("<p>{}</p>\n", escape(text)),
        Block::Facts { rows } => {
            *out += "<dl>\n";
            for (name, value) in rows {
                let (name, value) = (escape(name), escape(value));
                *out += &format!("<div><dt>{name}</dt><dd>{value}</dd></div>\n");
            }
            *out += "</dl>\n";
        }
        Block::Checklist { items } => write_items(items, out),
        Block::Table {
            caption,
            columns,
            rows,
        } => {
            // Focusable, so that a keyboard can scroll a table wider than the page.
            let caption = escape(caption);
            *out += &format!(
                "<div class=\"wide\" role=\"region\" aria-label=\"{caption}\" tabindex=\"0\">\
                 <table>\n<caption>{caption}</caption>\n<thead><tr>"
            );
            for column in columns {
                *out += &format!("<th scope=\"col\">{}</th>", escape(column));
            }
            *out += "</tr></thead>\n<tbody>\n";
            for (name, cells) in rows {
                *out += &format!("<tr><th scope=\"row\">{}</th>", escape(name));
                for cell in cells {
                    let cell = cell.map_or_else(|| "Not run".into(), badge);
                    *out += &format!("<td>{cell}</td>");
                }
                *out += "</tr>\n";
            }
            *out += "</tbody>\n</table></div>\n";
        }
    }
}

fn write_items(items: &[Item], out: &mut String) {
    // Safari's screen reader forgets that a list without bullets is a list, unless told.
    *out += "<ul role=\"list\">\n";
    for item in items {
        *out += &format!("<li>{} {}", badge(item.mark), escape(&item.text));
        if let Some(detail) = &item.detail {
            *out += &format!(" <span class=\"detail\">{}</span>", escape(detail));
        }
        if !item.items.is_empty() {
            out.push('\n');
            write_items(&item.items, out);
        }
        *out += "</li>\n";
    }
    *out += "</ul>\n";
}

fn tone(mark: Mark) -> &'static str {
    match mark.tone {
        Tone::Good => "good",
        Tone::Caution => "caution",
        Tone::Bad => "bad",
        Tone::Neutral => "neutral",
    }
}

fn badge(mark: Mark) -> String {
    let symbol = match mark.tone {
        Tone::Good => "✓",
        Tone::Caution => "⚠\u{fe0e}",
        Tone::Bad => "✖\u{fe0e}",
        Tone::Neutral => "○",
    };
    format!(
        "<strong class=\"badge {}\"><span aria-hidden=\"true\">{symbol}</span> {}</strong>",
        tone(mark),
        mark.word
    )
}

/// Makes text from a package safe to put in a page, in an element or in a
/// quoted attribute.
fn escape(text: &str) -> Cow<'_, str> {
    let special = |c: char| matches!(c, '&' | '<' | '>' | '"' | '\'') || hidden(c);
    if !text.contains(special) {
        return text.into();
    }
    let mut safe = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        match c {
            '&' => safe += "&amp;",
            '<' => safe += "&lt;",
            '>' => safe += "&gt;",
            '"' => safe += "&quot;",
            '\'' => safe += "&#39;",
            c if hidden(c) => safe.push('\u{fffd}'),
            c => safe.push(c),
        }
    }
    safe.into()
}

/// Characters that a page or PDF can't hold, or that can make text read as
/// something else by reversing its direction.
pub fn hidden(c: char) -> bool {
    (c.is_control() && !matches!(c, '\n' | '\t'))
        || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
