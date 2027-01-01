use super::*;

#[test]
fn the_immutable_uri_encodes_everything_but_unreserved_characters_and_slashes() {
    for (path, expected) in [
        ("/data/app.db", "file:///data/app.db?mode=ro&immutable=1"),
        (
            "/data/x.db?mode=rwc",
            "file:///data/x.db%3Fmode%3Drwc?mode=ro&immutable=1",
        ),
        ("/data/a#b.db", "file:///data/a%23b.db?mode=ro&immutable=1"),
        (
            "/data/100%.db",
            "file:///data/100%25.db?mode=ro&immutable=1",
        ),
        (
            "/my data/app.db",
            "file:///my%20data/app.db?mode=ro&immutable=1",
        ),
        (
            "/données/é.db",
            "file:///donn%C3%A9es/%C3%A9.db?mode=ro&immutable=1",
        ),
        (
            "/a&b=c+d.db",
            "file:///a%26b%3Dc%2Bd.db?mode=ro&immutable=1",
        ),
        ("/a\\b.db", "file:///a%5Cb.db?mode=ro&immutable=1"),
    ] {
        assert_eq!(immutable_uri(path), expected, "{path}");
    }
}

#[test]
fn windows_canonical_paths_become_uri_paths() {
    for (path, expected) in [
        (
            r"\\?\C:\Users\me\app.db",
            "file:///%5C%5C%3F%5CC%3A%5CUsers%5Cme%5Capp.db?mode=ro&immutable=1",
        ),
        (
            r"\\?\UNC\server\share\dir\app.db",
            "file:////server/share/dir/app.db?mode=ro&immutable=1",
        ),
        (
            r"D:\my data\a#b.db",
            "file:///D%3A/my%20data/a%23b.db?mode=ro&immutable=1",
        ),
        (
            r"\\?\C:\données\é.db",
            "file:///%5C%5C%3F%5CC%3A%5Cdonn%C3%A9es%5C%C3%A9.db?mode=ro&immutable=1",
        ),
    ] {
        assert_eq!(immutable_uri(&windows_uri_path(path)), expected, "{path}");
    }
}
