//! A table of small books in the shapes real ones have. The expected places are worked out by hand
//! from the rules of the format (see the module docs), not taken from what the code answers. The
//! pointers have the shape KOReader's, Readest's and BookOrbit's sources describe:
//! `/body/DocFragment[12]/body/p[4]/text()[1].37`, indexes left out by older versions, `.0` ends.

use super::*;

/// A chapter around `body`, as EPUBs write them.
fn doc(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n\
         <html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\">\n\
         <head>\n  <title>t</title>\n</head>\n<body>\n{body}\n</body>\n</html>\n"
    )
}

fn chapter(body: &str) -> Chapter {
    Chapter::parse(&doc(body)).expect("parses")
}

/// The text from the place a pointer names, `n` code points of it.
fn at(c: &Chapter, pointer: &str, n: usize) -> Option<String> {
    let offset = c.locate(&XPointer::parse(pointer)?)?;
    Some(c.around(offset).1.chars().take(n).collect())
}

#[test]
fn places_in_a_table_of_books() {
    let table: &[(&str, &str, &str)] = &[
        // Plain paragraphs, with an index on every step (newer KOReader) and without (older).
        (
            "<p>One.</p>\n<p>Two three.</p>",
            "/body/DocFragment[3]/body/p[2]/text()[1].4",
            "three.",
        ),
        (
            "<p>One.</p>\n<p>Two three.</p>",
            "/body/DocFragment/body/p[2]/text().4",
            "three.",
        ),
        // Nested inline tags: `text()` is a node directly in that element.
        (
            "<p>A <em>very <strong>big</strong> dog</em> ran.</p>",
            "/body/DocFragment[1]/body/p/text()[2].1",
            "ran.",
        ),
        (
            "<p>A <em>very <strong>big</strong> dog</em> ran.</p>",
            "/body/DocFragment[1]/body/p/em/strong/text().1",
            "ig dog",
        ),
        (
            "<p>A <em>very <strong>big</strong> dog</em> ran.</p>",
            "/body/DocFragment[1]/body/p/em/text()[2].1",
            "dog ran.",
        ),
        // A footnote anchor in the middle of a sentence.
        (
            "<p>Water<a epub:type=\"noteref\" href=\"#n1\">1</a> boils.</p>",
            "/body/DocFragment[1]/body/p/a/text().0",
            "1 boils.",
        ),
        // `br` and an image split texts; the second text node starts after the `br`.
        (
            "<p>Roses are red,<br/>violets <img src=\"v.png\" alt=\"v\"/> are blue.</p>",
            "/body/DocFragment[1]/body/p/text()[3].5",
            "blue.",
        ),
        // Between two inline elements the blank is a text node of its own.
        (
            "<p><i>a</i> <i>b</i> tail</p>",
            "/body/DocFragment[1]/body/p/text()[2].1",
            "tail",
        ),
        // A blank before the first child of a block, and between blocks, is no node.
        (
            "<div>\n  <span>first</span> and then</div>",
            "/body/DocFragment[1]/body/div/text()[1].5",
            "then",
        ),
        (
            "<div>\n  <p>x</p>\n  <p>y</p>\n  words</div>",
            "/body/DocFragment[1]/body/div/text()[1].1",
            "words",
        ),
        // Runs of white space are one space, and the count is over that.
        (
            "<p>Alpha   \n\t  beta gamma</p>",
            "/body/DocFragment[1]/body/p/text().11",
            "gamma",
        ),
        // `pre` keeps its white space.
        (
            "<pre>a    b\n  c</pre>",
            "/body/DocFragment[1]/body/pre/text().9",
            "c",
        ),
        // Tables.
        (
            "<table><tr><td>a1</td><td>a2</td></tr><tr><td>b1</td><td>b2</td></tr></table>",
            "/body/DocFragment[1]/body/table/tr[2]/td[2]/text().1",
            "2",
        ),
        // Entities are one character each; `&nbsp;` is not white space.
        (
            "<p>Tom &amp; Jerry&#8217;s &mdash; caf&eacute;&nbsp;&nbsp;now</p>",
            "/body/DocFragment[1]/body/p/text().14",
            "— café\u{a0}\u{a0}now",
        ),
        // Code points, not UTF-16 units: 𝔸 and 🐱 are one each.
        (
            "<p>𝔸🐱 cats</p>",
            "/body/DocFragment[1]/body/p/text().3",
            "cats",
        ),
        // Portuguese.
        (
            "<p>Não há maçãs à venda.</p>",
            "/body/DocFragment[1]/body/p/text().13",
            "à venda.",
        ),
        // Sections and headings: indexes count per name.
        (
            "<h1>T</h1><section><p>uno</p></section><section><h2>s</h2><p>dos</p></section>",
            "/body/DocFragment[1]/body/section[2]/p[1]/text().1",
            "os",
        ),
        // A place at an element, with or without `.0`, is where the element starts.
        (
            "<p>abc</p><p>def</p>",
            "/body/DocFragment[2]/body/p[2]",
            "def",
        ),
        (
            "<p>abc</p><p>def</p>",
            "/body/DocFragment[2]/body/p[2].0",
            "def",
        ),
        // The fragment itself.
        ("<p>abc</p>", "/body/DocFragment[12].0", "abc"),
        // A comment before or after all the text changes nothing.
        (
            "<p><!-- c -->abc def</p>",
            "/body/DocFragment[1]/body/p/text().4",
            "def",
        ),
    ];
    for (body, pointer, expected) in table {
        let c = chapter(body);
        assert_eq!(
            at(&c, pointer, expected.chars().count()).as_deref(),
            Some(*expected),
            "{pointer} in {body}"
        );
    }
}

#[test]
fn both_ways_koreader_writes_indexes_name_the_same_place() {
    let c = chapter("<div>\n<h2>I</h2>\n<p>One two.</p>\n<p>Three four.</p></div>");
    let older = "/body/DocFragment[7]/body/div/p[2]/text().6";
    // A book opened first in KOReader since August 2026: an index on every step, the root's too.
    let newer = "/body[1]/DocFragment[7]/body[1]/div[1]/p[2]/text()[1].6";
    for pointer in [older, newer] {
        assert_eq!(
            XPointer::parse(pointer).unwrap().fragment,
            Some(7),
            "{pointer}"
        );
        assert_eq!(at(&c, pointer, 5).as_deref(), Some("four."), "{pointer}");
    }
    assert!(same_pointer(older, newer));
    assert!(!same_pointer(older, &newer.replace("p[2]", "p[1]")));
    assert!(!same_pointer(older, &newer.replace(".6", ".7")));
    assert!(XPointer::parse("/body[2]/DocFragment[7]/body/div/p[2]/text().6").is_none());
}

#[test]
fn code_keeps_its_white_space_as_pre_does() {
    let c = chapter("<p><code>let  x   = 1;</code> is  set</p><pre>a   b</pre>");
    for (pointer, text) in [
        ("/body/DocFragment[1]/body/p/code/text().5", "x"),
        ("/body/DocFragment[1]/body/p/code/text().9", "= 1;"),
        ("/body/DocFragment[1]/body/p/text().4", "set"),
        ("/body/DocFragment[1]/body/pre/text().4", "b"),
    ] {
        assert_eq!(
            at(&c, pointer, text.len()).as_deref(),
            Some(text),
            "{pointer}"
        );
        let place = c.locate(&XPointer::parse(pointer).unwrap()).unwrap();
        assert!(same_pointer(&c.xpointer(1, place), pointer), "{pointer}");
    }
}

#[test]
fn what_is_not_there_or_not_certain_is_not_guessed() {
    let c = chapter("<p>abc</p><p>one<!-- x -->two</p><p>a<![CDATA[b]]>c</p>");
    for pointer in [
        // No third paragraph with that index, no such tag, no such text node, past its end.
        "/body/DocFragment[1]/body/p[4]/text().0",
        "/body/DocFragment[1]/body/div/text().0",
        "/body/DocFragment[1]/body/p[1]/text()[2].0",
        "/body/DocFragment[1]/body/p[1]/text().4",
        // Engines split around comments and CDATA differently.
        "/body/DocFragment[1]/body/p[2]/text()[2].0",
        "/body/DocFragment[1]/body/p[3]/text().1",
    ] {
        assert_eq!(
            c.locate(&XPointer::parse(pointer).unwrap()),
            None,
            "{pointer}"
        );
    }
    // Other formats and nonsense are not pointers of ours.
    for pointer in [
        "/FictionBook/body/section/p",
        "/html/body/p[2]",
        "12",
        "",
        "/body",
        "/body/DocFragment[0]",
        "/body/DocFragment[x]/body",
        "/body/DocFragment[1]/p",
        "/body/DocFragment[1]/body/autoBoxing/p",
        "/body/DocFragment[1]/body/text()/p",
        "/body/DocFragment[1]/body/p[-1]",
        "/body/DocFragment[99999999999999999999]/body",
    ] {
        assert_eq!(XPointer::parse(pointer), None, "{pointer}");
    }
    assert_eq!(
        XPointer::parse("/body/DocFragment/body/p")
            .unwrap()
            .fragment,
        None
    );
    assert_eq!(
        XPointer::parse("/body/DocFragment[7].0").unwrap().fragment,
        Some(7)
    );
}

#[test]
fn a_long_text_that_crengine_would_cut_is_counted_only_where_certain() {
    let long = "word ".repeat(2000); // 10 000 characters
    let c = chapter(&format!("<p>{long}<b>x</b>after</p>"));
    let ok = XPointer::parse("/body/DocFragment[1]/body/p/text()[1].500").unwrap();
    assert_eq!(c.locate(&ok), Some(500));
    for pointer in [
        "/body/DocFragment[1]/body/p/text()[1].9000",
        "/body/DocFragment[1]/body/p/text()[2].0",
    ] {
        assert_eq!(c.locate(&XPointer::parse(pointer).unwrap()), None);
    }
    // And no such pointer is written: the element alone.
    assert_eq!(c.xpointer(1, 9500), "/body/DocFragment[1]/body/p[1].0");
    assert_eq!(c.xpointer(1, 10_002), "/body/DocFragment[1]/body/p[1].0");
    assert_eq!(
        c.xpointer(1, 500),
        "/body/DocFragment[1]/body/p[1]/text()[1].500"
    );
}

#[test]
fn pointers_are_written_in_koreaders_form_and_read_back() {
    let body = "<h1>Título</h1>\n<div class=\"c\">\n  <p>Um <em>dois</em> três.</p>\n  \
                <p>Quatro 🐱 cinco<br/>seis.</p>\n</div>";
    let c = chapter(body);
    // "Título" is 6 code points; the blanks between blocks are no text.
    assert_eq!(
        c.xpointer(4, 0),
        "/body/DocFragment[4]/body/h1[1]/text()[1].0"
    );
    let three = c.find_text("", "três.Quatro", 0).unwrap();
    assert_eq!(
        c.xpointer(4, three),
        "/body/DocFragment[4]/body/div[1]/p[1]/text()[2].1"
    );
    for offset in 0..=c.len() {
        let pointer = XPointer::parse(&c.xpointer(2, offset)).unwrap();
        assert_eq!(pointer.fragment, Some(2));
        let back = c.locate(&pointer).expect("its own pointer");
        // The end of the chapter is the end of its last text; every other place comes back.
        assert_eq!(back, offset, "{offset}");
    }
    assert_eq!(c.progression(c.len()), 1.0);
    assert_eq!(c.offset_at(c.progression(three)), three);
}

#[test]
fn a_chapter_without_words_points_at_the_fragment() {
    let cover = chapter("<div><img src=\"cover.jpg\" alt=\"\"/></div>");
    assert!(cover.is_empty());
    assert_eq!(cover.progression(0), 0.0);
    assert_eq!(cover.xpointer(1, 0), "/body/DocFragment[1].0");
    let svg = chapter(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\">\
         <image xlink:href=\"c.jpg\"/></svg>",
    );
    assert_eq!(svg.xpointer(1, 0), "/body/DocFragment[1].0");
}

#[test]
fn a_cfi_of_the_web_reader_is_the_same_place() {
    // html > head (/2), body (/4). In body: h1 (/2), p (/4 id="x"). In p: text (/1), em (/2),
    // text (/3), with a comment inside the last one and a non-BMP character (2 UTF-16 units).
    let c = chapter("<h1>Head</h1>\n<p id=\"x\">ab <em>cd</em> 🐱 e<!-- n -->fg</p>");
    let cases = [
        ("epubcfi(/6/4!/4/4/1:1)", "b cd"),
        ("epubcfi(/6/4!/4/4[x]/2/1:1)", "d 🐱"),
        // " 🐱 efg": 1 + 2 + 1 + 1 = 5 units is 'f'; the comment does not split for a CFI.
        ("epubcfi(/6/4!/4/4/3:5)", "fg"),
        // A range: where it starts.
        ("epubcfi(/6/4!/4,/2/1:0,/4/3:2)", "Head"),
        ("epubcfi(/6/4!/4/4)", "ab"),
    ];
    for (cfi, expected) in cases {
        let offset = c.locate_cfi(cfi).unwrap_or_else(|| panic!("{cfi}"));
        let got: String = c
            .around(offset)
            .1
            .chars()
            .take(expected.chars().count())
            .collect();
        assert_eq!(got, expected, "{cfi}");
    }
    assert_eq!(cfi_spine_index("epubcfi(/6/4!/4/4/1:1)"), Some(1));
    assert_eq!(cfi_spine_index("epubcfi(/6/14[c7]!/4)"), Some(6));
    for cfi in [
        "epubcfi(/6/4!/4/10/1:1)",       // no fifth child
        "epubcfi(/6/4!/4/4[other]/1:1)", // not the element with that id
        "epubcfi(/6/4!/4/4/3:99)",       // past the end
        "epubcfi(/6/4!/4/4/1:1!/4)",     // into another document
        "epubcfi(/6/4!/2/1:0)",          // not in the body
        "epubcfi(/6/10)",
        "nonsense",
    ] {
        assert_eq!(c.locate_cfi(cfi), None, "{cfi}");
    }
    assert_eq!(cfi_spine_index("epubcfi(/6/0!/4)"), None);
    // The web reader removes scripts before it counts elements.
    let scripted = chapter("<script>1</script><p>abc</p>");
    assert_eq!(scripted.locate_cfi("epubcfi(/6/4!/4/2/1:1)"), None);
    // Their text is not the book's.
    assert_eq!(scripted.len(), 3);
}

#[test]
fn words_are_found_again_with_other_white_space() {
    let c = chapter("<p>the cat sat on the mat.</p><p>And the cat sat on the hat.</p>");
    let first = c.find_text("", "cat sat on the", 0).unwrap();
    let second = c.find_text("", "cat sat on the", c.len()).unwrap();
    assert!(first < second);
    assert_eq!(
        c.find_text("And the ", "cat   sat\non the", 0),
        Some(second)
    );
    assert_eq!(c.find_text("", "cat", 0), None, "too few words to say");
    assert_eq!(c.find_text("", "dog sat on the", 0), None);
    let (before, after) = c.around(second);
    assert!(before.ends_with("And the "), "{before:?}");
    assert!(after.starts_with("cat sat"), "{after:?}");
    assert_eq!(c.word_start(second + 2), second);
}

#[test]
fn broken_and_hostile_chapters_are_not_sure_and_do_not_panic() {
    for bad in [
        "",
        "just text",
        "<html><body><p>unclosed</body></html>",
        "<html><body><p>never closed",
        "<html><body></div></body></html>",
        "<html><body>&unknown;</body></html>",
        "<html><body>&#xD800;</body></html>",
        "<html><head></head></html>",
    ] {
        assert!(Chapter::parse(bad).is_none(), "{bad:?}");
    }
    // Garbage inside a tag must only not panic.
    let _ = Chapter::parse("<html><body <<>></body></html>");
    // No namespaces at all is fine.
    assert!(Chapter::parse("<html><body><p>x</p></body></html>").is_some());
    // 10,000 deep.
    let deep = format!("{}x{}", "<div>".repeat(10_000), "</div>".repeat(10_000));
    assert!(Chapter::parse(&doc(&deep)).is_none());
    // Too many nodes, and too many bytes.
    assert!(Chapter::parse(&doc(&"<br/>".repeat(600_000))).is_none());
    assert!(Chapter::parse(&doc(&"a".repeat(MAX_CHAPTER_BYTES))).is_none());
}

#[test]
fn a_ten_megabyte_chapter_is_answered_quickly() {
    let paragraph = format!(
        "<p>{}<i>adipiscing</i> elit.</p>\n",
        "Lorem ipsum dolor sit amet, consectetur ".repeat(12)
    );
    let body = paragraph.repeat(22_000);
    let text = doc(&body);
    assert!(text.len() > 10_000_000);
    let started = std::time::Instant::now();
    let c = Chapter::parse(&text).expect("parses");
    let middle = c.offset_at(0.5);
    let pointer = c.xpointer(1, middle);
    assert_eq!(c.locate(&XPointer::parse(&pointer).unwrap()), Some(middle));
    assert!(c.find_text("", "not in the book at all", 0).is_none());
    // Generous: this is a debug build. What matters is that nothing is quadratic.
    assert!(started.elapsed().as_secs() < 30, "{:?}", started.elapsed());
    // Offsets beyond the end.
    let far = XPointer::parse("/body/DocFragment[1]/body/p[1]/text().999999").unwrap();
    assert_eq!(c.locate(&far), None);
    let _ = c.xpointer(1, usize::MAX);
    assert_eq!(c.offset_at(f64::NAN), 0);
    assert_eq!(c.offset_at(9.0), c.len());
}
