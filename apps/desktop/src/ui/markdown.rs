use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use regex::Regex;

pub(crate) fn has_markup(text: &str) -> bool {
    text.contains(['[', '`', '*', '_', '~', '#', '>', '&']) || text.contains("- ")
}

pub(crate) fn plain_text(text: &str, query: Option<&Regex>) -> String {
    let mut plain = String::new();
    let mut link = None;
    for event in Parser::new_ext(text, Options::ENABLE_STRIKETHROUGH) {
        match event {
            Event::Start(Tag::Link { dest_url, .. })
                if link.is_none() && query.is_some_and(|q| q.is_match(&dest_url)) =>
            {
                link = Some(dest_url);
            }
            Event::Text(s) | Event::Code(s) | Event::Html(s) | Event::InlineHtml(s) => {
                plain.push_str(&s);
            }
            Event::SoftBreak
            | Event::HardBreak
            | Event::Rule
            | Event::End(
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::CodeBlock | TagEnd::Item,
            ) => {
                plain.push('\n');
            }
            _ => {}
        }
    }
    // A URL-only hit should show the destination, without the Markdown delimiters.
    if let (Some(url), Some(pattern)) = (link, query)
        && !pattern.is_match(&plain)
    {
        return url.into_string();
    }
    plain.truncate(plain.trim_end().len());
    plain
}
