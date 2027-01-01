use super::*;

#[test]
fn a_beta_target_carries_the_suffix_in_its_menu_word() {
    assert_eq!(menu_word_for(OutputFormat::Png, true), "PNG (beta)");
    assert_eq!(menu_word_for(OutputFormat::Png, false), "PNG");
}

#[test]
fn svg_to_png_is_beta_and_jpeg_to_png_is_not_in_thunar_and_dolphin() {
    let beta = thunar_patterns(&thunar_action(OutputFormat::Png, true));
    let stable = thunar_patterns(&thunar_action(OutputFormat::Png, false));
    assert!(beta.contains(&"*.svg".to_string()) && !beta.contains(&"*.jpg".to_string()));
    assert!(stable.contains(&"*.jpg".to_string()) && !stable.contains(&"*.svg".to_string()));

    let menus = kde_service_menus(OutputFormat::Png);
    let desktop = |beta: bool| menus.iter().find(|(b, _)| *b == beta).unwrap().1.clone();
    assert!(desktop(true).contains("Name=to PNG (beta)\n"));
    assert!(desktop(true).contains("MimeType=image/svg+xml;\n"));
    assert!(desktop(false).contains("Name=to PNG\n"));
    assert!(desktop(false).contains("image/jpeg") && !desktop(false).contains("image/svg+xml"));
}

#[test]
fn every_thunar_and_dolphin_entry_is_beta_exactly_for_its_beta_inputs() {
    for target in offered_targets() {
        for beta in [false, true] {
            let word = menu_word_for(target, beta);
            let thunar = thunar_actions(target)
                .into_iter()
                .find(|action| action.contains(&format!("▸ to {word}</name>")));
            let expected = extensions_offering_at(target, beta);
            match thunar {
                Some(action) => {
                    let patterns = thunar_patterns(&action);
                    for ext in extensions_offering(target) {
                        assert_eq!(
                            patterns.contains(&format!("*.{ext}")),
                            route_is_beta(ext, target) == beta,
                            "{target:?} .{ext} beta={beta}"
                        );
                    }
                }
                None => assert!(expected.is_empty(), "{target:?} beta={beta}"),
            }
            if let Some((_, desktop)) = kde_service_menus(target).iter().find(|(b, _)| *b == beta) {
                assert!(desktop.contains(&format!("Name=to {word}\n")));
                let mimetypes = service_menu_mimetypes_of(desktop);
                for ext in extensions_offering(target) {
                    if let Some(mime) = mime_type(ext) {
                        assert_eq!(
                            mimetypes.iter().any(|m| m == mime),
                            route_is_beta(ext, target) == beta,
                            "{target:?} .{ext} beta={beta}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_nautilus_script_is_named_beta_only_when_every_input_is_beta() {
    for target in offered_targets() {
        let all_beta = extensions_offering_at(target, false).is_empty();
        let script = nautilus_script(target);
        assert_eq!(
            script.contains("beta=1"),
            !extensions_offering_at(target, true).is_empty(),
            "{target:?}"
        );
        if all_beta {
            assert!(script.contains("label=\"$label (beta)\""), "{target:?}");
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_nautilus_script_marks_the_notification_beta_only_for_a_beta_input() {
    let bin = stub_programs();
    crate::exec_ready::write_executable(&bin.path().join("iqleb"), "#!/bin/sh\nexit 0\n");
    let notification = |files: &str| run_nautilus_script(bin.path(), OutputFormat::Png, files).1;
    assert!(notification("/nowhere/a.jpg").contains("Converted 1 file(s) to PNG"));
    assert!(!notification("/nowhere/a.jpg").contains("(beta)"));
    assert!(notification("/nowhere/a.svg").contains("Converted 1 file(s) to PNG (beta)"));
    assert!(notification("/nowhere/a.SVG").contains("to PNG (beta)"));
    assert!(notification("/nowhere/a.jpg\n/nowhere/a.svg")
        .contains("Converted 2 file(s) to PNG (beta)"));
}

#[test]
fn psd_to_ico_and_icns_are_beta_while_other_pictures_stay_stable() {
    for target in [OutputFormat::Ico, OutputFormat::Icns] {
        assert!(route_is_beta("psd", target), "{target:?}");
        assert!(route_is_beta("psb", target), "{target:?}");
        assert!(!route_is_beta("png", target), "{target:?}");
        assert!(
            extensions_offering_at(target, true).contains(&"psd"),
            "{target:?}"
        );
        assert!(
            !extensions_offering_at(target, false).contains(&"psd"),
            "{target:?}"
        );
    }
}
