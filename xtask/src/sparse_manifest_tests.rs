use super::*;

#[test]
fn the_manifest_lists_ts_beside_the_other_transport_streams() {
    let manifest = manifest_xml("CN=Test", "0.1.0.0", "x64");
    for ext in ["ts", "mts", "m2ts", "mpg", "mpeg", "vob"] {
        assert!(
            manifest.contains(&format!(r#"<desktop5:ItemType Type=".{ext}">"#)),
            ".{ext}"
        );
    }
}

#[test]
fn manifest_declares_unvirtualized_resources_beside_run_full_trust() {
    let manifest = manifest_xml("CN=Test", "0.1.0.0", "x64");
    assert!(manifest.contains(r#"<rescap:Capability Name="runFullTrust" />"#));
    assert!(manifest.contains(r#"<rescap:Capability Name="unvirtualizedResources" />"#));
}
