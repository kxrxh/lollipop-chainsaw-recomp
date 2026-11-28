use pulldown_cmark::{Event, Options, Parser, Tag};

pub struct Block {
    pub markdown: String,
    pub plain: String,
    pub size: i32,
    pub code: bool,
}
pub fn blocks(markdown: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    let mut size = 13;
    let mut code = false;
    let mut plain = String::new();
    let mut heading = false;
    let mut table = false;
    for (event, range) in Parser::new_ext(
        markdown,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
    )
    .into_offset_iter()
    {
        match event {
            Event::Start(tag) => {
                if depth == 0 {
                    start = range.start;
                    plain.clear();
                    code = matches!(tag, Tag::CodeBlock(_));
                    table = matches!(tag, Tag::Table(_));
                    heading = matches!(tag, Tag::Heading { .. });
                    size = match tag {
                        Tag::Heading { level, .. } => match level {
                            pulldown_cmark::HeadingLevel::H1 => 25,
                            pulldown_cmark::HeadingLevel::H2 => 20,
                            _ => 16,
                        },
                        _ => 13,
                    };
                }
                depth += 1;
                if matches!(tag, Tag::Item) {
                    plain.push_str("• ");
                }
            }
            Event::End(tag) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let raw = &markdown[start..range.end];
                    let value = if code || table {
                        escape(&plain)
                    } else if heading {
                        raw.trim().trim_start_matches('#').trim().into()
                    } else {
                        raw.to_owned()
                    };
                    blocks.push(Block {
                        markdown: value.replace('<', "&lt;").replace('>', "&gt;"),
                        plain: plain.clone(),
                        size,
                        code: code || table,
                    });
                } else if matches!(
                    tag,
                    pulldown_cmark::TagEnd::Paragraph
                        | pulldown_cmark::TagEnd::Item
                        | pulldown_cmark::TagEnd::TableRow
                ) {
                    plain.push('\n');
                } else if matches!(tag, pulldown_cmark::TagEnd::TableCell) {
                    plain.push_str("  |  ");
                }
            }
            Event::Text(text) | Event::Code(text) | Event::Html(text) | Event::InlineHtml(text) => {
                plain.push_str(&text);
            }
            Event::SoftBreak | Event::HardBreak => plain.push('\n'),
            Event::Rule if depth == 0 => blocks.push(Block {
                markdown: "—".into(),
                plain: "—".into(),
                size: 13,
                code: false,
            }),
            _ => (),
        }
    }
    if blocks.is_empty() && !markdown.trim().is_empty() {
        blocks.push(Block {
            markdown: escape(markdown),
            plain: markdown.into(),
            size: 13,
            code: false,
        });
    }
    blocks
}
fn escape(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            if "\\`*_{}[]()#+-.!|<>".contains(c) {
                vec!['\\', c]
            } else {
                vec![c]
            }
        })
        .collect()
}
pub fn link_target(target: &str) -> Option<String> {
    let uri = if let Ok(uri) = reqwest::Url::parse(target) {
        uri
    } else {
        let kind = if target.ends_with('/') {
            "tree"
        } else {
            "blob"
        };
        reqwest::Url::parse(&format!(
            "https://github.com/kxrxh/lollipop-chainsaw-recomp/{kind}/main/"
        ))
        .ok()?
        .join(target)
        .ok()?
    };
    matches!(uri.scheme(), "http" | "https").then(|| uri.into())
}
