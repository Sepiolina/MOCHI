//! A Markdown file as a small, fixed tree for the preview's rendered view
//! (owner request 2026-12-24).
//!
//! The file comes from an archive, so anyone may have written it. What crosses
//! to the window is this tree and never HTML: every kind of node is named here,
//! and every string in it is shown as text. HTML inside the Markdown stays
//! visible as its source ([`MdNode::Html`]). A link keeps its address only to
//! show it, and an image only its description: nothing is opened or fetched.
//!
//! # Limits
//!
//! The parser gets the text the preview already cut to `preview::MAX_TEXT`.
//! A short file can still ask for a huge tree (one long address, referred to
//! thousands of times), so the tree ends at [`MAX_NODES`] nodes or [`MAX_OUT`]
//! bytes of strings, and nesting below [`MAX_DEPTH`] is flattened.

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use serde::Serialize;
use ts_rs::TS;

/// Most nodes in one tree.
pub const MAX_NODES: usize = 20_000;

/// Most bytes of strings in one tree (1 MiB).
pub const MAX_OUT: usize = 1024 * 1024;

/// Deepest nesting shown as nesting.
pub const MAX_DEPTH: usize = 32;

/// Longest link address kept, in characters.
const MAX_URL: usize = 1000;

/// A rendered Markdown file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub struct Markdown {
    pub nodes: Vec<MdNode>,
    /// The tree reached a limit and only the beginning is in it.
    pub cut: bool,
}

/// One piece of a rendered Markdown file. Every string is untrusted text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(tag = "t", rename_all = "snake_case")]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub enum MdNode {
    Text {
        text: String,
    },
    /// Code inside a line.
    Code {
        text: String,
    },
    CodeBlock {
        text: String,
    },
    /// HTML source, shown as it is written.
    Html {
        text: String,
    },
    Break,
    Rule,
    /// The box of a task list item.
    Task {
        checked: bool,
    },
    /// An image, which is not loaded.
    Image {
        alt: String,
    },
    Heading {
        level: u8,
        children: Vec<MdNode>,
    },
    /// Not a working link: `url` is only shown.
    Link {
        url: String,
        children: Vec<MdNode>,
    },
    List {
        /// The first number; `None` for bullets.
        start: Option<u32>,
        children: Vec<MdNode>,
    },
    Cell {
        align: Option<MdAlign>,
        children: Vec<MdNode>,
    },
    /// Anything that is only a container.
    Group {
        tag: MdTag,
        children: Vec<MdNode>,
    },
}

/// The containers of [`MdNode::Group`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub enum MdTag {
    Paragraph,
    Quote,
    Item,
    Emphasis,
    Strong,
    Strike,
    Table,
    HeadRow,
    Row,
}

/// The alignment of a table column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export, export_to = "../../ui/src/ipc/generated/")]
pub enum MdAlign {
    Left,
    Center,
    Right,
}

/// Whether a file's name says it is Markdown. Content cannot tell: any text is
/// valid Markdown.
pub fn is_markdown_name(name: &[u8]) -> bool {
    let Some(dot) = name.iter().rposition(|b| *b == b'.') else {
        return false;
    };
    let ext = &name[dot + 1..];
    ["md", "markdown", "mdown", "mkd"]
        .iter()
        .any(|e| ext.eq_ignore_ascii_case(e.as_bytes()))
}

/// What an open container becomes when it ends.
enum Open {
    Heading(u8),
    Link(String),
    List(Option<u32>),
    Cell(Option<MdAlign>),
    Group(MdTag),
    /// Collects text for one node.
    CodeBlock,
    Html,
    Image,
}

struct Builder {
    /// The open containers; the first is the document.
    stack: Vec<(Option<Open>, Vec<MdNode>)>,
    /// Open containers below `MAX_DEPTH`, or inside one that only takes text.
    flat: usize,
    nodes: usize,
    bytes: usize,
    aligns: Vec<Option<MdAlign>>,
    column: usize,
}

impl Builder {
    fn full(&self) -> bool {
        self.nodes >= MAX_NODES || self.bytes >= MAX_OUT
    }

    fn collects_text(&self) -> bool {
        matches!(
            self.stack.last(),
            Some((Some(Open::CodeBlock | Open::Html | Open::Image), _))
        )
    }

    fn push(&mut self, node: MdNode) {
        self.nodes += 1;
        if let Some((_, children)) = self.stack.last_mut() {
            children.push(node);
        }
    }

    /// `s`, cut to what [`MAX_OUT`] still allows.
    fn take(&mut self, s: &str) -> String {
        let mut end = s.len().min(MAX_OUT.saturating_sub(self.bytes));
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        // A cut string is the last one.
        self.bytes += if end < s.len() { MAX_OUT } else { end };
        s[..end].to_owned()
    }

    fn text(&mut self, s: &str) {
        let s = self.take(s);
        if let Some((_, children)) = self.stack.last_mut() {
            if let Some(MdNode::Text { text }) = children.last_mut() {
                text.push_str(&s);
                return;
            }
        }
        self.push(MdNode::Text { text: s });
    }

    fn open(&mut self, open: Open) {
        if self.flat > 0 || self.collects_text() || self.stack.len() > MAX_DEPTH {
            self.flat += 1;
        } else {
            self.stack.push((Some(open), Vec::new()));
        }
    }

    fn close(&mut self) {
        if self.flat > 0 {
            self.flat -= 1;
            return;
        }
        let Some((Some(open), children)) = self.stack.pop() else {
            return;
        };
        let plain = |children: Vec<MdNode>| {
            children
                .into_iter()
                .map(|n| match n {
                    MdNode::Text { text } => text,
                    _ => String::new(),
                })
                .collect::<String>()
        };
        let node = match open {
            Open::Heading(level) => MdNode::Heading { level, children },
            Open::Link(url) => MdNode::Link { url, children },
            Open::List(start) => MdNode::List { start, children },
            Open::Cell(align) => MdNode::Cell { align, children },
            Open::Group(tag) => MdNode::Group { tag, children },
            Open::CodeBlock => MdNode::CodeBlock {
                text: plain(children),
            },
            Open::Image => MdNode::Image {
                alt: plain(children),
            },
            Open::Html => {
                let text = plain(children);
                if is_comment(&text) {
                    return;
                }
                MdNode::Html { text }
            }
        };
        self.push(node);
    }

    fn start(&mut self, tag: Tag<'_>) {
        let open = match tag {
            Tag::Heading { level, .. } => Open::Heading(level_of(level)),
            Tag::BlockQuote(_) => Open::Group(MdTag::Quote),
            Tag::CodeBlock(CodeBlockKind::Indented | CodeBlockKind::Fenced(_))
            | Tag::MetadataBlock(_) => Open::CodeBlock,
            Tag::HtmlBlock => Open::Html,
            Tag::List(first) => Open::List(first.map(|n| u32::try_from(n).unwrap_or(u32::MAX))),
            Tag::Item => Open::Group(MdTag::Item),
            Tag::Table(aligns) => {
                self.aligns = aligns.into_iter().map(align_of).collect();
                Open::Group(MdTag::Table)
            }
            Tag::TableHead => {
                self.column = 0;
                Open::Group(MdTag::HeadRow)
            }
            Tag::TableRow => {
                self.column = 0;
                Open::Group(MdTag::Row)
            }
            Tag::TableCell => {
                let align = self.aligns.get(self.column).copied().flatten();
                self.column += 1;
                Open::Cell(align)
            }
            Tag::Emphasis => Open::Group(MdTag::Emphasis),
            Tag::Strong => Open::Group(MdTag::Strong),
            Tag::Strikethrough => Open::Group(MdTag::Strike),
            Tag::Link { dest_url, .. } => {
                let url: String = dest_url.chars().take(MAX_URL).collect();
                Open::Link(self.take(&url))
            }
            Tag::Image { .. } => Open::Image,
            // Paragraphs, and the extensions that are not turned on.
            _ => Open::Group(MdTag::Paragraph),
        };
        self.open(open);
    }

    fn leaf(&mut self, node: MdNode, as_text: &str) {
        if self.collects_text() {
            self.text(as_text);
        } else {
            self.push(node);
        }
    }

    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(TagEnd::Table) => {
                self.aligns.clear();
                self.close();
            }
            Event::End(_) => self.close(),
            Event::Code(s) if !self.collects_text() => {
                let text = self.take(&s);
                self.push(MdNode::Code { text });
            }
            Event::InlineHtml(s) if !self.collects_text() => {
                if is_line_break(&s) {
                    self.push(MdNode::Break);
                } else if !is_comment(&s) {
                    let text = self.take(&s);
                    self.push(MdNode::Html { text });
                }
            }
            Event::SoftBreak => self.text(" "),
            Event::HardBreak => self.leaf(MdNode::Break, " "),
            Event::Rule => self.leaf(MdNode::Rule, ""),
            Event::TaskListMarker(checked) => self.leaf(MdNode::Task { checked }, ""),
            Event::Text(s)
            | Event::Code(s)
            | Event::Html(s)
            | Event::InlineHtml(s)
            | Event::InlineMath(s)
            | Event::DisplayMath(s)
            | Event::FootnoteReference(s) => self.text(&s),
        }
    }
}

/// One whole HTML comment, which a rendered file does not show.
fn is_comment(html: &str) -> bool {
    html.trim()
        .strip_prefix("<!--")
        .and_then(|s| s.strip_suffix("-->"))
        .is_some_and(|inside| !inside.contains("-->"))
}

fn is_line_break(html: &str) -> bool {
    ["<br>", "<br/>", "<br />"]
        .iter()
        .any(|b| html.eq_ignore_ascii_case(b))
}

fn level_of(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn align_of(a: Alignment) -> Option<MdAlign> {
    match a {
        Alignment::None => None,
        Alignment::Left => Some(MdAlign::Left),
        Alignment::Center => Some(MdAlign::Center),
        Alignment::Right => Some(MdAlign::Right),
    }
}

/// `text` as a tree: CommonMark with tables, strikethrough, task lists and a
/// YAML block at the top.
pub fn render(text: &str) -> Markdown {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let mut b = Builder {
        stack: vec![(None, Vec::new())],
        flat: 0,
        nodes: 0,
        bytes: 0,
        aligns: Vec::new(),
        column: 0,
    };
    let mut cut = false;
    for event in Parser::new_ext(text, options) {
        if b.full() {
            cut = true;
            break;
        }
        b.event(event);
    }
    // What was open when a limit was reached is shown as far as it got.
    b.flat = 0;
    while b.stack.len() > 1 {
        b.close();
    }
    Markdown {
        nodes: b.stack.pop().map(|(_, nodes)| nodes).unwrap_or_default(),
        cut,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn t(s: &str) -> MdNode {
        MdNode::Text { text: s.to_owned() }
    }

    fn g(tag: MdTag, children: Vec<MdNode>) -> MdNode {
        MdNode::Group { tag, children }
    }

    fn nodes(s: &str) -> Vec<MdNode> {
        let md = render(s);
        assert!(!md.cut);
        md.nodes
    }

    /// Nodes, bytes of strings, and depth.
    fn measure(nodes: &[MdNode]) -> (usize, usize, usize) {
        let mut sum = (nodes.len(), 0, 0);
        for n in nodes {
            let (own, children): (usize, &[MdNode]) = match n {
                MdNode::Text { text }
                | MdNode::Code { text }
                | MdNode::CodeBlock { text }
                | MdNode::Html { text }
                | MdNode::Image { alt: text } => (text.len(), &[]),
                MdNode::Break | MdNode::Rule | MdNode::Task { .. } => (0, &[]),
                MdNode::Link { url, children } => (url.len(), children),
                MdNode::Heading { children, .. }
                | MdNode::List { children, .. }
                | MdNode::Cell { children, .. }
                | MdNode::Group { children, .. } => (0, children),
            };
            let (n, b, d) = measure(children);
            sum = (sum.0 + n, sum.1 + own + b, sum.2.max(d + 1));
        }
        sum
    }

    #[test]
    fn only_the_name_says_markdown() {
        for yes in ["README.md", "a.MD", "x.markdown", ".md", "ก.mkd"] {
            assert!(is_markdown_name(yes.as_bytes()), "{yes}");
        }
        for no in ["md", "a.md.txt", "a.mdx", "", "a."] {
            assert!(!is_markdown_name(no.as_bytes()), "{no}");
        }
    }

    #[test]
    fn the_usual_elements_become_their_nodes() {
        use MdTag::*;
        assert_eq!(
            nodes("# Title\n\nOne *two* **three** ~~four~~ `five`\nsix\\\nseven\n\n---\n"),
            [
                MdNode::Heading {
                    level: 1,
                    children: vec![t("Title")]
                },
                g(
                    Paragraph,
                    vec![
                        t("One "),
                        g(Emphasis, vec![t("two")]),
                        t(" "),
                        g(Strong, vec![t("three")]),
                        t(" "),
                        g(Strike, vec![t("four")]),
                        t(" "),
                        MdNode::Code {
                            text: "five".to_owned()
                        },
                        t(" six"),
                        MdNode::Break,
                        t("seven"),
                    ]
                ),
                MdNode::Rule,
            ]
        );
        assert_eq!(
            nodes("3. a\n4. b\n\n> - [x] done\n\n```js\nlet a;\n```\n"),
            [
                MdNode::List {
                    start: Some(3),
                    children: vec![g(Item, vec![t("a")]), g(Item, vec![t("b")])]
                },
                g(
                    Quote,
                    vec![MdNode::List {
                        start: None,
                        children: vec![g(Item, vec![MdNode::Task { checked: true }, t("done")])]
                    }]
                ),
                MdNode::CodeBlock {
                    text: "let a;\n".to_owned()
                },
            ]
        );
        let cell = |align, s: &str| MdNode::Cell {
            align,
            children: vec![t(s)],
        };
        assert_eq!(
            nodes("| a | b |\n|---|--:|\n| 1 | 2 |\n"),
            [g(
                Table,
                vec![
                    g(
                        HeadRow,
                        vec![cell(None, "a"), cell(Some(MdAlign::Right), "b")]
                    ),
                    g(Row, vec![cell(None, "1"), cell(Some(MdAlign::Right), "2")]),
                ]
            )]
        );
        assert_eq!(
            nodes("---\ntitle: x\n---\n"),
            [MdNode::CodeBlock {
                text: "title: x\n".to_owned()
            }]
        );
    }

    #[test]
    fn html_stays_source_and_links_and_images_keep_only_text() {
        let html = |s: &str| MdNode::Html { text: s.to_owned() };
        assert_eq!(
            nodes("<script>alert(1)</script>\n"),
            [html("<script>alert(1)</script>\n")]
        );
        assert_eq!(
            nodes("a <img src=x onerror=alert(1)><br><!-- note -->b\n\n<!-- hidden\nblock -->\n"),
            [g(
                MdTag::Paragraph,
                vec![
                    t("a "),
                    html("<img src=x onerror=alert(1)>"),
                    MdNode::Break,
                    t("b")
                ]
            )]
        );
        // Text after a comment is never hidden with it.
        assert_eq!(nodes("<!-- a --> x <!-- b -->\n").len(), 1);
        assert_eq!(
            nodes("[go](javascript:alert(1)) ![a *b* `c`](https://example.com/x.png)"),
            [g(
                MdTag::Paragraph,
                vec![
                    MdNode::Link {
                        url: "javascript:alert(1)".to_owned(),
                        children: vec![t("go")]
                    },
                    t(" "),
                    MdNode::Image {
                        alt: "a b c".to_owned()
                    },
                ]
            )]
        );
    }

    #[test]
    fn a_hostile_file_cannot_ask_for_a_huge_or_deep_tree() {
        let max = crate::preview::MAX_TEXT;
        let fill = |s: &str| s.repeat(max / s.len());
        let address = format!(
            "[a]: /{}\n\n{}",
            "x".repeat(max / 2),
            "[a] ".repeat(max / 8)
        );
        let wide = format!(
            "{}\n{}\n{}",
            "|a".repeat(500),
            "|-".repeat(500),
            "|\n".repeat(max / 4)
        );
        for s in [
            fill("*a* "),
            fill("> "),
            fill("- "),
            fill("**a _b "),
            fill("!["),
            fill("["),
            fill("<a"),
            fill("`"),
            fill("<!--"),
            address,
            wide,
        ] {
            let md = render(&s);
            let (nodes, bytes, depth) = measure(&md.nodes);
            // Containers open at the limit are still closed: at most one a level.
            assert!(nodes <= MAX_NODES + MAX_DEPTH, "{nodes} nodes");
            assert!(bytes <= MAX_OUT, "{bytes} bytes");
            assert!(depth <= MAX_DEPTH + 1, "{depth} deep");
        }
        assert!(render(&fill("*a* ")).cut);
        // Flattened text is still there.
        let deep = format!("{}end", "> ".repeat(100));
        assert!(serde_json::to_string(&render(&deep).nodes)
            .unwrap()
            .contains("end"));
    }
}
