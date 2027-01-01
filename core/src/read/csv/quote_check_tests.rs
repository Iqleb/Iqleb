use std::io::Read;

use crate::format::CsvOptions;

use super::quotes::{QuoteCheck, QuoteTrip, Unbalanced};

#[test]
fn the_quote_check_follows_the_tokenizer_across_read_boundaries() {
    let default = CsvOptions::default();
    let custom = CsvOptions {
        quote: Some(b'\''),
        escape: Some(b'\\'),
        comment: Some(b'#'),
        ..Default::default()
    };
    let cases: [(&[u8], &CsvOptions, Option<Unbalanced>); 7] = [
        (b"a,b\n1,\"x\"\"y\"\n2,\"p,q\"\n", &default, None),
        (b"a,b\r\n1,\"x\r\ny\"\r\n2,5\" pipe\r\n", &default, None),
        (b"a,b\n1,\"Smith\n2,Jones\n", &default, Some((2, None))),
        (b"a,b\n1,\"x\" y\n", &default, Some((2, Some(2)))),
        (
            b"a,b\n1,\"first\nsecond\" tail\n",
            &default,
            Some((2, Some(3))),
        ),
        (b"# it's\na,b\n1,'it\\'s'\n2,x#'y\n", &custom, None),
        (b"a,b\n1,'open\\", &custom, Some((2, None))),
    ];
    for (input, csv, expected) in cases {
        for step in [1, 2, 3, 7, 64] {
            let trip = QuoteTrip::default();
            let mut check = QuoteCheck::new(input, csv, b',', &trip);
            let mut buf = vec![0; step];
            while matches!(check.read(&mut buf), Ok(read) if read > 0) {}
            assert_eq!(
                trip.0.get().copied(),
                expected,
                "{} in {step}-byte reads",
                String::from_utf8_lossy(input)
            );
        }
    }
}
