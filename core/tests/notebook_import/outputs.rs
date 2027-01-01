use super::support::*;
use serde_json::json;

#[test]
fn stream_text_is_labelled_by_stream_name() {
    let document = read_value(&notebook(vec![code_cell(
        "x",
        vec![stream("stdout", "fine"), stream("stderr", "bad")],
    )]));
    assert_eq!(
        paragraph_texts(&document),
        ["x", "Output", "fine", "Errors", "bad"]
    );
}

#[test]
fn text_plain_results_become_labelled_code_blocks() {
    let result = json!({"output_type": "execute_result", "execution_count": 3, "metadata": {}, "data": {"text/plain": "2"}});
    let document = read_value(&notebook(vec![code_cell("1 + 1", vec![result])]));
    assert_eq!(paragraph_texts(&document), ["1 + 1", "Result", "2"]);
}

#[test]
fn error_tracebacks_keep_their_text_without_terminal_escapes() {
    let error = json!({
        "output_type": "error",
        "ename": "ValueError",
        "evalue": "bad",
        "traceback": ["\u{1b}[0;31mValueError\u{1b}[0m: bad", "\u{1b}]8;;http://x\u{7}link\u{1b}]8;;\u{7}", "\u{9b}1mbold"]
    });
    let document = read_value(&notebook(vec![code_cell("f()", vec![error])]));
    let texts = paragraph_texts(&document);
    assert_eq!(texts[1], "Error");
    assert_eq!(texts[2], "ValueError: bad\nlink\nbold");
}

#[test]
fn an_error_without_a_traceback_names_the_exception() {
    let error =
        json!({"output_type": "error", "ename": "KeyError", "evalue": "'k'", "traceback": []});
    let document = read_value(&notebook(vec![code_cell("f()", vec![error])]));
    assert_eq!(paragraph_texts(&document)[2], "KeyError: 'k'");
}

#[test]
fn control_characters_and_carriage_returns_are_cleaned() {
    let document = read_value(&notebook(vec![code_cell(
        "x",
        vec![stream("stdout", "10%\r50%\r100%\u{0}\n")],
    )]));
    assert_eq!(paragraph_texts(&document)[2], "10%\n50%\n100%");
}

#[test]
fn empty_outputs_leave_no_blocks() {
    let document = read_value(&notebook(vec![code_cell("x", vec![stream("stdout", "")])]));
    assert_eq!(paragraph_texts(&document), ["x"]);
}

#[test]
fn markdown_outputs_go_through_the_markdown_reader() {
    let output = display(json!({"text/markdown": "## Shown", "text/plain": "<Markdown object>"}));
    let document = read_value(&notebook(vec![code_cell("show()", vec![output])]));
    assert_eq!(paragraph_texts(&document), ["show()", "Shown"]);
}

#[test]
fn an_output_with_only_unsupported_types_is_dropped_and_counted() {
    let output = display(json!({"application/json": {"a": 1}, "application/pdf": "JVBERi0="}));
    let document = read_value(&notebook(vec![code_cell("x", vec![output])]));
    assert_eq!(paragraph_texts(&document), ["x"]);
    let message = diagnostic_message(&document, "output type").expect("diagnostic");
    assert!(message.starts_with("2 output"), "{message}");
}

#[test]
fn an_unknown_output_type_is_dropped_and_counted() {
    let document = read_value(&notebook(vec![code_cell(
        "x",
        vec![json!({"output_type": "mystery"})],
    )]));
    assert!(diagnostic_message(&document, "output type").is_some());
}

#[test]
fn a_result_keeps_its_text_when_a_rich_form_is_dropped() {
    let output = json!({"output_type": "execute_result", "execution_count": 1, "metadata": {}, "data": {
        "text/plain": "   a\n0  1",
        "text/html": "<table><tr><td>1</td></tr></table>"
    }});
    let document = read_value(&notebook(vec![code_cell("df", vec![output])]));
    assert_eq!(paragraph_texts(&document)[2], "   a\n0  1");
    let message = diagnostic_message(&document, "active output").expect("diagnostic");
    assert!(message.starts_with("1 HTML"), "{message}");
}
