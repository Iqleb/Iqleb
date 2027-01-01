use super::*;

fn input(bytes: &[u8]) -> Input<&[u8]> {
    Input::new(bytes, bytes.len() as u64, Arc::default())
}

fn steps(values: usize, bytes_each: usize) -> usize {
    let data = vec![7u8; values * bytes_each];
    let mut input = input(&data);
    BUFFER_STEPS.set(0);
    for _ in 0..values {
        input.begin_record();
        assert!(input.take(bytes_each as u64).is_ok());
    }
    BUFFER_STEPS.get()
}

#[test]
fn the_work_stays_in_proportion_to_the_bytes_of_the_file() {
    for values in [100, 800] {
        for bytes_each in [0, 1, 40, TAKE_CHUNK + 1] {
            let steps = steps(values, bytes_each);
            assert_eq!(steps, values * bytes_each);
        }
    }
}

#[test]
fn a_value_of_any_length_is_read_whole() {
    let data: Vec<u8> = (0..3 * TAKE_CHUNK + 5).map(|at| (at % 251) as u8).collect();
    for count in [
        0,
        1,
        TAKE_CHUNK - 1,
        TAKE_CHUNK,
        TAKE_CHUNK + 1,
        3 * TAKE_CHUNK + 4,
    ] {
        let mut input = input(&data);
        assert!(matches!(input.peek(), Ok(Some(0))));
        assert!(matches!(input.take(count as u64), Ok(value) if value == data[..count]));
        assert!(matches!(input.byte(), Ok(next) if next == data[count]));
        assert_eq!(input.offset(), count as u64 + 1);
    }
}

#[test]
fn a_file_shorter_than_its_length_ends_inside_a_value() {
    let data = vec![7u8; TAKE_CHUNK + 9];
    let mut input = Input::new(data.as_slice(), data.len() as u64 + 1, Arc::default());
    let fault = input.take(data.len() as u64 + 1);
    assert!(matches!(fault, Err(Fault::Bad(message)) if message == "the file ends inside a value"));
}
