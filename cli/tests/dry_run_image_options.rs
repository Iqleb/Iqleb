use crate::dry_run_option_refusals::assert_plan_agrees_with_run;
use crate::images_support::{animated_gif, multipage_tiff};

#[test]
fn lossless_output_a_format_cannot_write_is_refused_by_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    animated_gif(dir.path(), "an.gif");
    multipage_tiff(dir.path(), "scan.tif");
    for args in [
        &["an.gif", "--to", "jpg", "--lossless"][..],
        &["an.gif", "scan.tif", "--to", "jpg", "--lossless"],
        &["an.gif", "--page", "all", "--to", "jpg", "--lossless"],
        &["scan.tif", "--to", "gif", "--lossless"],
    ] {
        assert_plan_agrees_with_run(dir.path(), args);
    }
}

#[test]
fn an_svg_size_is_refused_by_the_plan_of_every_frame_run() {
    let dir = tempfile::tempdir().unwrap();
    animated_gif(dir.path(), "an.gif");
    assert_plan_agrees_with_run(
        dir.path(),
        &["an.gif", "--page", "all", "--to", "png", "--svg-size", "2x"],
    );
}
