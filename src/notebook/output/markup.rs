//! Locate scripts in notebook HTML without building a DOM for a large export.

/// Split markup into pieces of static content and script bodies, in order.
/// Script tags belong to neither.
pub(super) enum Piece<'a> {
    Static(&'a str),
    Script(&'a str),
}

pub(super) fn pieces(html: &str) -> impl Iterator<Item = Piece<'_>> {
    let mut rest = html;
    let mut in_script = false;
    std::iter::from_fn(move || {
        if in_script {
            in_script = false;
            let end = find_tag(rest, "</script").unwrap_or(rest.len());
            let (body, after) = rest.split_at(end);
            rest = &after[tag_len(after)..];
            return Some(Piece::Script(body));
        }
        if rest.is_empty() {
            return None;
        }
        let start = script_start(rest);
        let (content, after) = rest.split_at(start.unwrap_or(rest.len()));
        rest = &after[tag_len(after)..];
        in_script = start.is_some();
        Some(Piece::Static(content))
    })
}

fn script_start(html: &str) -> Option<usize> {
    let mut from = 0;
    loop {
        let at = from + html[from..].find('<')?;
        if html[at..].starts_with("<!--") {
            from = at + 4 + html[at + 4..].find("-->")?;
        } else if is_tag(&html[at..], "<script") {
            return Some(at);
        } else {
            from = at + 1;
        }
    }
}

fn find_tag(html: &str, name: &str) -> Option<usize> {
    html.match_indices('<')
        .map(|(at, _)| at)
        .find(|at| is_tag(&html[*at..], name))
}

fn is_tag(html: &str, name: &str) -> bool {
    let bytes = html.as_bytes();
    bytes
        .get(..name.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(name.as_bytes()))
        && bytes
            .get(name.len())
            .is_none_or(|c| c.is_ascii_whitespace() || matches!(c, b'>' | b'/'))
}

// Quoted attribute values may contain the closing character.
fn tag_len(tag: &str) -> usize {
    let mut quote = None;
    for (i, c) in tag.bytes().enumerate() {
        match (quote, c) {
            (None, b'>') => return i + 1,
            (None, b'"' | b'\'') => quote = Some(c),
            (Some(q), _) if q == c => quote = None,
            _ => {}
        }
    }
    tag.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_scripts_from_static_content() {
        let read = |html| {
            pieces(html)
                .map(|piece| match piece {
                    Piece::Static(s) => format!("+{s}"),
                    Piece::Script(s) => format!("-{s}"),
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            read("<p>é</p><SCRIPT src='a>b'>x < \"</p>\"</Script ><b>y</b>"),
            ["+<p>é</p>", "-x < \"</p>\"", "+<b>y</b>"]
        );
        assert_eq!(
            read("<!-- <script>no</script> --><scripted>"),
            ["+<!-- <script>no</script> --><scripted>"]
        );
        assert_eq!(read("<script>open"), ["+", "-open"]);
        assert_eq!(read("<script"), ["+", "-"]);
        assert!(read("").is_empty());
    }
}
