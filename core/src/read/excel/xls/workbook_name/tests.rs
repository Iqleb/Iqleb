use super::{root_level, NO_STREAM};

const N: u32 = NO_STREAM;

fn entry([left, right, child]: [u32; 3]) -> Vec<u8> {
    let mut bytes = vec![0; 128];
    for (at, link) in [(68, left), (72, right), (76, child)] {
        bytes[at..at + 4].copy_from_slice(&link.to_le_bytes());
    }
    bytes
}

fn level(links: &[[u32; 3]]) -> Option<Vec<usize>> {
    let entries: Vec<Vec<u8>> = links.iter().copied().map(entry).collect();
    let slices: Vec<&[u8]> = entries.iter().map(Vec::as_slice).collect();
    root_level(&slices).map(|mut level| {
        level.sort_unstable();
        level
    })
}

#[test]
fn the_root_level_is_the_sibling_tree_under_the_root_child_alone() {
    let links = [
        [5, N, 2],
        [N, N, N],
        [1, 3, 4],
        [N, N, N],
        [N, N, N],
        [N, N, N],
    ];
    assert_eq!(level(&links), Some(vec![1, 2, 3]));
}

#[test]
fn an_entry_reached_twice_gives_no_level() {
    assert_eq!(level(&[[1, N, 1], [N, N, N]]), None);
}

#[test]
fn a_link_past_the_directory_gives_no_level() {
    assert_eq!(level(&[[N, N, 1], [N, 7, N]]), None);
}
