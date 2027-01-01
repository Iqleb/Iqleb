use super::*;

#[test]
fn thunar_patterns_have_an_upper_case_twin_except_on_the_targets_own_format() {
    for target in offered_targets() {
        let patterns: Vec<String> = thunar_actions(target)
            .iter()
            .flat_map(|action| thunar_patterns(action))
            .collect();
        for ext in extensions_offering(target) {
            let upper = ext.to_ascii_uppercase();
            assert!(
                patterns.contains(&format!("*.{upper}")),
                "Thunar {target:?} action is missing *.{upper}"
            );
        }
        for ext in extensions_in_the_target_format(target) {
            let upper = ext.to_ascii_uppercase();
            assert!(
                !patterns.contains(&format!("*.{upper}")),
                "Thunar offers {target:?} on .{upper}"
            );
        }
    }
}

#[test]
fn thunar_actions_leave_the_choice_of_files_to_their_patterns() {
    for target in offered_targets() {
        for action in thunar_actions(target) {
            for kind in ["audio", "image", "text", "video", "other"] {
                assert!(
                    action.contains(&format!("<{kind}-files/>")),
                    "{target:?}: {action}"
                );
            }
            assert!(!action.contains("<directories/>"), "{target:?}: {action}");
        }
    }
}

#[test]
fn no_thunar_or_dolphin_action_is_offered_on_its_own_format() {
    for target in offered_targets() {
        let patterns: Vec<String> = thunar_actions(target)
            .iter()
            .flat_map(|action| thunar_patterns(action))
            .collect();
        let mimetypes = service_menu_mimetypes(target);
        for ext in extensions_in_the_target_format(target) {
            assert!(
                !patterns.contains(&format!("*.{ext}")),
                "Thunar offers {target:?} on .{ext}"
            );
            if let Some(mime) = mime_type(ext) {
                assert!(
                    !mimetypes.iter().any(|m| m == mime),
                    "Dolphin offers {target:?} on .{ext} through {mime}"
                );
            }
        }
    }
}
