use super::*;

#[test]
fn a_stable_route_announces_nothing() {
    let mut lines = Vec::new();
    announce(
        InputFormat::Csv,
        OutputFormat::Tsv,
        Maturity::Stable,
        |line| lines.push(line.to_owned()),
    );
    assert!(lines.is_empty());
}

#[test]
fn a_beta_route_announces_once_per_run_with_its_anchor() {
    let mut lines = Vec::new();
    for _ in 0..3 {
        announce(
            InputFormat::Png,
            OutputFormat::Webp,
            Maturity::Beta,
            |line| lines.push(line.to_owned()),
        );
    }
    assert_eq!(lines.len(), 1);
    assert_eq!(
        lines[0],
        "beta route: png to webp runs normally but is still maturing; its limits are in \
         docs/reference/beta-routes.md#png-to-webp"
    );
}

#[test]
fn two_beta_routes_announce_separately() {
    let mut lines = Vec::new();
    for output in [OutputFormat::Bmp, OutputFormat::Tiff] {
        announce(InputFormat::Gif, output, Maturity::Beta, |line| {
            lines.push(line.to_owned())
        });
    }
    assert_eq!(lines.len(), 2);
}

#[test]
fn every_registered_route_reports_a_maturity() {
    for ext in iqleb_core::INPUT_EXTENSIONS {
        let input = InputFormat::from_extension(ext).unwrap();
        for output in iqleb_core::allowed_outputs(input) {
            assert!(route_maturity(input, *output).is_some());
        }
    }
}

fn github_slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

#[test]
fn every_beta_notice_anchor_names_a_heading_in_the_beta_routes_doc() {
    let doc = include_str!("../../../docs/reference/beta-routes.md");
    let slugs: Vec<String> = doc
        .lines()
        .filter_map(|line| line.strip_prefix('#'))
        .map(|line| github_slug(line.trim_start_matches('#')))
        .collect();
    let mut missing = Vec::new();
    for ext in iqleb_core::INPUT_EXTENSIONS {
        let input = InputFormat::from_extension(ext).unwrap();
        for output in iqleb_core::allowed_outputs(input) {
            if !maturity_of(input, *output).is_beta() {
                continue;
            }
            let notice = beta_notice(input, *output);
            let (_, anchor) = notice.rsplit_once('#').unwrap();
            if !slugs.iter().any(|slug| slug == anchor) && !missing.contains(&anchor.to_owned()) {
                missing.push(anchor.to_owned());
            }
        }
    }
    assert!(missing.is_empty(), "{missing:?}");
}
