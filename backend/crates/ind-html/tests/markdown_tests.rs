use ind_html::html_to_markdown;

const PAGE: Option<&str> = Some("https://example.com/posts/one");

const ORDINARY_ARTICLE_HTML: &str = r#"<h1>Ownership</h1>
<p>Each value has <em>one</em> owner, as <a href="https://doc.rust-lang.org/book/ch04-01-what-is-ownership.html">the book</a> and
<a href="https://en.wikipedia.org/wiki/Rust_(programming_language)">Wikipedia</a> explain.</p>
<p><img src="https://example.com/diagram.png" alt="Diagram"></p>
<h2>Rules</h2>
<ul><li>One owner</li><li>Dropped at <strong>scope end</strong></li></ul>
<pre><code>fn main() {
    let s = String::from("hi");
}</code></pre>
<p>Call <code>drop(s)</code> to free it early.</p>
<hr>
<table><tr><th>Type</th><th>Moves</th></tr><tr><td>String</td><td>yes</td></tr></table>
<blockquote><p>Memory is managed through ownership.</p></blockquote>"#;

const ORDINARY_ARTICLE_MARKDOWN: &str = r#"# Ownership

Each value has *one* owner, as [the book](https://doc.rust-lang.org/book/ch04-01-what-is-ownership.html) and [Wikipedia](https://en.wikipedia.org/wiki/Rust_\(programming_language\)) explain.

![Diagram](https://example.com/diagram.png)

## Rules

* One owner
* Dropped at **scope end**

```
fn main() {
    let s = String::from("hi");
}
```

Call `drop(s)` to free it early.

* * *

| Type | Moves |
| --- | --- |
| String | yes |

> Memory is managed through ownership."#;

#[test]
fn an_ordinary_article_keeps_its_structure() {
    assert_eq!(
        html_to_markdown(ORDINARY_ARTICLE_HTML, PAGE),
        ORDINARY_ARTICLE_MARKDOWN
    );
}

#[test]
fn article_text_never_turns_into_markdown_or_html_of_its_own() {
    let cases = [
        (
            "<p>```dataviewjs<br>dv.paragraph(1)<br>```</p>",
            "\\`\\`\\`dataviewjs  \ndv.paragraph(1)  \n\\`\\`\\`",
        ),
        (
            "<pre><code>before\n```dataviewjs\ndv.x()\n```\nafter</code></pre>",
            "````\nbefore\n```dataviewjs\ndv.x()\n```\nafter\n````",
        ),
        ("<p>a `tick` b</p>", "a \\`tick\\` b"),
        (
            "<p><code>a`b</code> and <code>`x</code></p>",
            "a\\`b and \\`x",
        ),
        (
            "<p>&lt;iframe src=\"https://evil\"&gt;</p>",
            "\\<iframe src=\"https://evil\">",
        ),
        (
            "<p>&amp;lt; and &amp;#60; and Tom &amp; Jerry</p>",
            "\\&lt; and \\&#60; and Tom \\& Jerry",
        ),
        (
            "<p><a href=\"https://e.com/a) <iframe src=x>\">t</a></p>",
            "[t](<https://e.com/a\\) \\<iframe src=x\\>>)",
        ),
        (
            "<p><img src=\"https://e.com/a)<iframe/src=x>\" alt=\"a]<b>\" title='x\" <i>'></p>",
            "![a\\]\\<b>](https://e.com/a\\)<iframe/src=x> \"x\\\" <i>\")",
        ),
        (
            "<details title=\"&quot;&gt;&lt;iframe&gt;\"><summary>s</summary>&lt;b&gt;</details>",
            "s\n\n\\<b>",
        ),
        ("<div>text<hr>more</div>", "text\n\n* * *\n\nmore"),
        (
            "<h2><pre>&lt;b&gt;</pre></h2><span>a<pre>&lt;b&gt;<code>c</code></pre></span>",
            "## \\<b>\n\na\n\n```\n<b>c\n```",
        ),
        (
            "<p><code>a</code><code>b`&lt;i&gt;</code></p>",
            "`a`b\\`\\<i>",
        ),
        (
            "<p><span> ~~~js</span></p><p>10<sup><br>&lt;b&gt;</sup></p>",
            " \\~\\~\\~js\n\n10<sup>   \\<b></sup>",
        ),
    ];

    for (html, expected) in cases {
        assert_eq!(html_to_markdown(html, PAGE), expected, "{html}");
    }
}

#[test]
fn relative_addresses_resolve_against_the_page() {
    let html = r##"<p><img src="/rel.png" alt="r"> <a href="../about">about</a>
        <a href="//cdn.example.org/x">cdn</a> <a href="#notes">notes</a>
        <a href="mailto:a@example.com">mail</a></p>"##;
    let expected = "![r](https://example.com/rel.png) [about](https://example.com/about) \
        [cdn](https://cdn.example.org/x) [notes](#notes) [mail](mailto:a@example.com)";

    assert_eq!(html_to_markdown(html, PAGE), expected);
    assert!(html_to_markdown(html, None).starts_with("![r](/rel.png) [about](../about)"));
}

#[test]
fn tables_keep_every_cell_and_layout_tables_stay_text() {
    for (html, expected) in [
        (
            "<table><tr><td>Plan</td><td>Price</td></tr><tr><td>Free<br>tier</td>\
             <td><code>a|&lt;b&gt;</code></td></tr></table>",
            "| Plan | Price |\n| --- | --- |\n| Free tier | `a\\|<b>` |",
        ),
        (
            "<table><tr><th>Born</th><td>1912</td></tr><tr><th>Died</th><td>1954</td></tr></table>",
            "| Born | 1912 |\n| --- | --- |\n| Died | 1954 |",
        ),
        (
            "<table><tr><td><p>a</p><p>b</p></td><td>c</td></tr><tr><td>d</td><td>e</td></tr></table>",
            "a\n\nb\n\nc\n\nd\n\ne",
        ),
        (
            "<table><tr><td>a</td><td><table><tr><th>b</th></tr><tr><td>c</td></tr></table></td></tr></table>",
            "a\n\nb\n\nc",
        ),
    ] {
        assert_eq!(html_to_markdown(html, PAGE), expected, "{html}");
    }
}
