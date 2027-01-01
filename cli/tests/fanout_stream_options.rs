use crate::common;

use common::{iqleb, stderr_of};

#[test]
fn a_stream_option_is_refused_for_every_frame_of_an_image() {
    let dir = tempfile::tempdir().unwrap();
    crate::images_support::animated_gif(dir.path(), "an.gif");
    for option in ["--video-stream", "--audio-stream"] {
        let output = iqleb()
            .current_dir(dir.path())
            .args(["convert", "an.gif", "--page", "all", "--to", "png"])
            .args([option, "1"])
            .output()
            .unwrap();
        let stderr = stderr_of(&output);
        assert_eq!(output.status.code(), Some(1), "{option}: {stderr}");
        assert!(
            stderr.contains(&format!(
                "{option} only applies to video input, not GIF input."
            )),
            "{stderr}"
        );
        assert!(!dir.path().join("an-1.png").exists());
    }
}
