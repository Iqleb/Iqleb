use super::is_private;

#[test]
fn location_camera_and_vendor_tags_are_private() {
    for name in [
        "com.apple.quicktime.location.ISO6709",
        "com.apple.quicktime.location.name",
        "com.apple.quicktime.make",
        "com.apple.quicktime.model",
        "com.apple.quicktime.software",
        "com.apple.quicktime.creationdate",
        "com.apple.quicktime.content.identifier",
        "COM.APPLE.QUICKTIME.MAKE",
        "com.android.manufacturer",
        "com.android.capture.fps",
        "location",
        "location-eng",
        "RECORDING_LOCATION",
        "GPSLatitude",
        "make",
        "Camera Model",
        "firmware",
        "serial_number",
        "Serial Number",
        "\u{fffd}xyz",
        "\u{fffd}mak",
        "loci",
    ] {
        assert!(is_private(name), "{name}");
    }
}

#[test]
fn descriptive_tags_are_not_private() {
    for name in [
        "title",
        "artist",
        "album_artist",
        "date",
        "comment",
        "encoder",
        "SHOW",
        "season_number",
        "maker of the film",
        "MusicBrainz Album Id",
        "com.apple.quicktime.title",
        "com.apple.quicktime.keywords",
        "com.apple.quicktime.composer",
    ] {
        assert!(!is_private(name), "{name}");
    }
}
