use super::{caption_text, holds_position};

#[test]
fn the_ways_a_camera_writes_its_position_are_found() {
    for text in [
        "HOME(-122.0090,37.3349) 2017.08.05 14:11:51",
        "GPS(-122.0090,37.3349,15) BAROMETER:0.1",
        "GPS (8.54, 47.37, 0), D 3.2m",
        "[iso : 100] [latitude: 47.376900] [longitude: 8.541700]",
        "[longtitude : 8.541700]",
        "Lat: 47.3769 Lon: 8.5417",
        "N 47.3769, E 8.5417",
        "+37.3349-122.0090/",
        "37\u{b0}20'05.6\"N 122\u{b0}00'32.4\"W",
        "LAT:N47.376900 LON:E008.541700",
        "Lat: N 47.3769 Lon: E 8.5417",
        "GPSLatitude: 47.376900\nGPSLongitude: 8.541700",
        "GPS: W122.009 N37.334",
        "GPS Position: 47.37, 8.54",
        "X:8.541700 Y:47.376900",
        "$GPGLL,4916.45,N,12311.12,W,225444,A",
        "$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M",
    ] {
        assert!(holds_position(text), "{text}");
    }
}

#[test]
fn ordinary_captions_are_not_taken_for_a_position() {
    for text in [
        "",
        "Hello, how are you?",
        "The GPS says 5 more miles.",
        "Pi is 3.14159, roughly.",
        "It rose from 3.5 to 4.25 percent, not 1.5, 2.5.",
        "It is 20\u{b0} outside, 25 tomorrow.",
        "F/2.8, SS 206.14, ISO 100, EV 0, D 24.93m, H 6.00m",
        "Long: 12 hours. How long 3 or 4.5?",
        "How long? 1.25 hours.",
        "I waited too long. 2.50 dollars later...",
        "Lon, 2.50 please.",
        "2017.08.05 14:11:51",
        "Version 1.2.3.4, build 10.0.19045.3693",
    ] {
        assert!(!holds_position(text), "{text}");
    }
}

#[test]
fn a_caption_is_decoded_up_to_its_length() {
    assert_eq!(caption_text(b"\0\x02Hi\0\0\0\x0cstyl"), "Hi");
    assert_eq!(caption_text(b"\0\x06\xfe\xff\0H\0i"), "Hi");
    assert_eq!(caption_text(b"\0\x06\xff\xfeH\0i\0"), "Hi");
    assert_eq!(caption_text(b"\0\xffHi"), "Hi");
    assert_eq!(caption_text(b"\0"), "");
}
