use crate::common::reason_locales::assert_reasons;

use std::collections::BTreeSet;

use iqleb_core::rich_content::{diagnostic_reason_ids, read_html_bytes};

const CORPUS: [&str; 13] = [
    "<script>a()</script><style>p{}</style><template>t</template><p onclick=a()>x</p>",
    "<iframe></iframe><embed><svg></svg><p>x</p>",
    "<form><input><select><option>o</option></select></form>",
    "<p><img src='http://example.com/a.png' alt='a'><a href='javascript:x'>j</a></p>",
    "<table><tr><td colspan=2 rowspan=2>a<td><table><tr><td>n</table></table>",
    "<blockquote>q</blockquote><dl><dt>t<dd>d</dl><pre>code</pre><p><s>s</s><sub>b</sub></p><hr>",
    "<ul><li><ul><li><ul><li><ul><li><ul><li><ul><li><ul><li><ul><li><ul><li><ul><li>deep</ul></ul></ul></ul></ul></ul></ul></ul></ul></ul>",
    "<p>control\u{1}char</p>",
    "<p>\u{b}vertical tab</p>",
    "<meta charset=utf-8><p>bad\u{fffd}</p>",
    "<p>plain</p>",
    "<p><math><mfrac><mn>1</mn><mn>2</mn></mfrac></math></p>",
    "<p>caf\u{e9}</p>",
];

#[test]
fn every_html_reason_has_matching_locale_text() {
    let mut seen = BTreeSet::new();
    for source in CORPUS {
        let report = read_html_bytes(source.as_bytes(), &|| false).expect("HTML reads");
        assert_reasons(&report.document.diagnostics, &mut seen);
    }
    let latin = read_html_bytes(b"<p>caf\xE9</p>", &|| false).expect("HTML reads");
    assert_reasons(&latin.document.diagnostics, &mut seen);
    let invalid =
        read_html_bytes(b"<meta charset=utf-8><p>a\xFF</p>", &|| false).expect("HTML reads");
    assert_reasons(&invalid.document.diagnostics, &mut seen);
    let attribute = format!("<a title='{}'>x</a>", "t".repeat(70 * 1024));
    let oversized = read_html_bytes(attribute.as_bytes(), &|| false).expect("HTML reads");
    assert_reasons(&oversized.document.diagnostics, &mut seen);
    let missing: Vec<_> = diagnostic_reason_ids()
        .into_iter()
        .filter(|id| id.starts_with("html-") && !id.starts_with("html-write-"))
        .filter(|id| !seen.contains(*id))
        .collect();
    assert!(missing.is_empty(), "uncovered ids: {missing:?}");
}
