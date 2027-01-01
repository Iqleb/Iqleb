use super::*;

fn selection(json: &str) -> VideoSelection {
    serde_json::from_str::<VideoArgs>(json)
        .unwrap()
        .into_selection()
}

#[test]
fn video_args_deserialize_from_what_the_webview_sends() {
    assert_eq!(
        selection(r#"{"videoStream":0,"audioStream":2}"#),
        VideoSelection {
            video_stream: Some(0),
            audio_stream: Some(2)
        }
    );
}

#[test]
fn absent_or_null_video_args_keep_the_default_streams() {
    assert_eq!(selection("{}"), VideoSelection::default());
    assert_eq!(
        selection(r#"{"videoStream":null,"audioStream":null}"#),
        VideoSelection::default()
    );
}

#[test]
fn a_negative_stream_index_is_not_a_selection() {
    assert!(serde_json::from_str::<VideoArgs>(r#"{"audioStream":-1}"#).is_err());
}
