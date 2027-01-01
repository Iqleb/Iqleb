use std::cell::Cell;

use super::{heal_menu, register_menu, unregister_menu, MenuForms};

#[derive(Default)]
struct Machine {
    package_refused: bool,
    package_stuck: bool,
    package_broken: bool,
    verbs_refused: bool,
    self_packaged: bool,
    another_copy_owns: bool,
    package: Cell<bool>,
    verbs: Cell<bool>,
    verbs_renewed: Cell<bool>,
    package_touched: Cell<bool>,
    verbs_touched: Cell<bool>,
    open_with: Cell<bool>,
    open_with_stuck: bool,
    types: Cell<bool>,
    types_stuck: bool,
}

impl Machine {
    fn unsigned_build() -> Self {
        Self {
            package_refused: true,
            ..Self::default()
        }
    }

    fn holding(self, package: bool, verbs: bool) -> Self {
        self.package.set(package);
        self.verbs.set(verbs);
        self
    }

    fn state(&self) -> (bool, bool) {
        (self.package.get(), self.verbs.get())
    }
}

impl MenuForms for Machine {
    fn register_package(&self) -> Result<(), String> {
        self.package_touched.set(true);
        if self.package_refused {
            return Err("0x800B0100".to_string());
        }
        self.package.set(true);
        Ok(())
    }
    fn renew_package(&self) -> Result<(), String> {
        self.register_package()
    }
    fn unregister_package(&self) -> Result<usize, String> {
        self.package_touched.set(true);
        if self.package_stuck {
            return Err("0x80073CFA".to_string());
        }
        Ok(usize::from(self.package.replace(false)))
    }
    fn package_registered(&self) -> bool {
        self.package_touched.set(true);
        self.package.get()
    }
    fn package_complete(&self) -> bool {
        self.package_touched.set(true);
        self.package.get() && !self.package_broken
    }
    fn register_verbs(&self) -> Result<usize, String> {
        self.verbs_touched.set(true);
        if self.verbs_refused {
            return Err("access denied".to_string());
        }
        self.verbs.set(true);
        Ok(1)
    }
    fn renew_verbs(&self) {
        self.verbs_touched.set(true);
        self.verbs_renewed.set(self.verbs.get());
    }
    fn unregister_verbs(&self) -> Result<usize, String> {
        self.verbs_touched.set(true);
        if self.verbs_refused {
            return Err("access denied".to_string());
        }
        Ok(usize::from(self.verbs.replace(false)))
    }
    fn verbs_present(&self) -> bool {
        self.verbs_touched.set(true);
        self.verbs.get()
    }
    fn self_packaged(&self) -> bool {
        self.self_packaged
    }
    fn owned_by_another_copy(&self) -> bool {
        self.another_copy_owns
    }
    fn register_open_with(&self) -> Result<(), String> {
        self.open_with.set(true);
        Ok(())
    }
    fn unregister_open_with(&self) -> Result<(), String> {
        if self.open_with_stuck {
            return Err("access denied".to_string());
        }
        self.open_with.set(false);
        Ok(())
    }
    fn register_types(&self) -> Result<(), String> {
        self.types.set(true);
        Ok(())
    }
    fn unregister_types(&self) -> Result<(), String> {
        if self.types_stuck {
            return Err("access denied".to_string());
        }
        self.types.set(false);
        Ok(())
    }
}

#[test]
fn windows_11_registers_the_verbs_when_the_package_is_refused() {
    let machine = Machine::unsigned_build();
    assert_eq!(register_menu(&machine, true), 0);
    assert_eq!(machine.state(), (false, true));
}

#[test]
fn a_working_earlier_package_is_kept_and_the_failure_is_reported() {
    let machine = Machine::unsigned_build().holding(true, false);
    assert_eq!(register_menu(&machine, true), 1);
    assert_eq!(machine.state(), (true, false));
}

#[test]
fn an_earlier_package_whose_files_are_gone_gives_way_to_the_fallback_verbs() {
    let machine = Machine {
        package_broken: true,
        ..Machine::unsigned_build()
    }
    .holding(true, false);
    assert_eq!(register_menu(&machine, true), 0);
    assert_eq!(machine.state(), (false, true));
}

#[test]
fn a_package_that_cannot_be_removed_keeps_the_verbs_out() {
    let machine = Machine {
        package_stuck: true,
        package_broken: true,
        ..Machine::unsigned_build()
    }
    .holding(true, false);
    assert_eq!(register_menu(&machine, true), 1);
    assert_eq!(machine.state(), (true, false));
}

#[test]
fn a_fallback_that_fails_too_is_reported() {
    let machine = Machine {
        verbs_refused: true,
        ..Machine::unsigned_build()
    };
    assert_eq!(register_menu(&machine, true), 1);
    assert_eq!(machine.state(), (false, false));
}

#[test]
fn a_later_package_registration_removes_the_fallback_verbs() {
    let machine = Machine::default().holding(false, true);
    assert_eq!(register_menu(&machine, true), 0);
    assert_eq!(machine.state(), (true, false));
}

#[test]
fn windows_10_registers_only_the_verbs() {
    let machine = Machine::default();
    assert_eq!(register_menu(&machine, false), 0);
    assert_eq!(machine.state(), (false, true));
}

#[test]
fn unregistering_removes_whichever_form_is_there() {
    for (package, verbs) in [(true, false), (false, true), (true, true), (false, false)] {
        let machine = Machine::default().holding(package, verbs);
        assert_eq!(unregister_menu(&machine), 0);
        assert_eq!(machine.state(), (false, false));
    }
}

#[test]
fn unregistering_reports_a_package_that_stays() {
    let machine = Machine {
        package_stuck: true,
        ..Machine::default()
    }
    .holding(true, true);
    assert_eq!(unregister_menu(&machine), 1);
    assert_eq!(machine.state(), (true, false));
}

#[test]
fn a_start_replaces_the_fallback_verbs_once_the_package_registers() {
    let machine = Machine::default().holding(false, true);
    heal_menu(&machine, true);
    assert_eq!(machine.state(), (true, false));
}

#[test]
fn a_start_renews_the_fallback_verbs_while_the_package_is_refused() {
    let machine = Machine::unsigned_build().holding(false, true);
    heal_menu(&machine, true);
    assert_eq!(machine.state(), (false, true));
    assert!(machine.verbs_renewed.get());
}

#[test]
fn a_start_adds_no_verbs_that_were_not_registered() {
    let machine = Machine::unsigned_build();
    heal_menu(&machine, true);
    assert_eq!(machine.state(), (false, false));
}

#[test]
fn a_start_on_windows_10_leaves_the_package_alone() {
    let machine = Machine::default().holding(false, true);
    heal_menu(&machine, false);
    assert_eq!(machine.state(), (false, true));
    assert!(machine.verbs_renewed.get());
}

#[test]
fn self_packaged_install_skips_register_unregister_and_heal() {
    for windows_11 in [true, false] {
        let machine = Machine {
            self_packaged: true,
            ..Machine::default()
        }
        .holding(true, true);
        assert_eq!(register_menu(&machine, windows_11), 0);
        assert_eq!(unregister_menu(&machine), 0);
        heal_menu(&machine, windows_11);
        assert_eq!(machine.state(), (true, true));
        assert!(!machine.package_touched.get());
        assert!(!machine.verbs_touched.get());
        assert!(!machine.verbs_renewed.get());
        assert!(!machine.open_with.get());
        assert!(!machine.types.get());
    }
}

#[test]
fn a_start_leaves_another_copys_menu_alone_until_it_is_registered_on_request() {
    for (package, verbs) in [(true, false), (false, true), (true, true), (false, false)] {
        for windows_11 in [true, false] {
            let machine = Machine {
                another_copy_owns: true,
                ..Machine::default()
            }
            .holding(package, verbs);
            heal_menu(&machine, windows_11);
            assert_eq!(machine.state(), (package, verbs));
            assert!(!machine.package_touched.get());
            assert!(!machine.verbs_touched.get());
            assert!(!machine.open_with.get());
            assert!(!machine.types.get());
            assert_eq!(register_menu(&machine, windows_11), 0);
            assert_eq!(machine.state(), (windows_11 || package, !windows_11));
        }
    }
}

#[test]
fn open_with_follows_either_form_of_the_menu() {
    for (machine, windows_11) in [
        (Machine::default(), true),
        (Machine::unsigned_build(), true),
        (Machine::default(), false),
    ] {
        assert_eq!(register_menu(&machine, windows_11), 0);
        assert!(machine.open_with.get());
        assert_eq!(unregister_menu(&machine), 0);
        assert!(!machine.open_with.get());
    }
}

#[test]
fn a_start_adds_open_with_only_beside_a_registered_menu() {
    for (package, verbs, windows_11, added) in [
        (true, false, true, true),
        (false, true, true, true),
        (false, true, false, true),
        (false, false, true, false),
        (false, false, false, false),
    ] {
        let machine = Machine::unsigned_build().holding(package, verbs);
        heal_menu(&machine, windows_11);
        assert_eq!(machine.open_with.get(), added, "{package} {verbs}");
    }
}

#[test]
fn unregistering_reports_an_open_with_entry_that_stays() {
    let machine = Machine {
        open_with_stuck: true,
        ..Machine::default()
    };
    assert_eq!(unregister_menu(&machine), 1);
}

#[test]
fn unknown_types_get_a_key_only_for_the_package_menu() {
    for (machine, windows_11, added) in [
        (Machine::default(), true, true),
        (Machine::unsigned_build(), true, false),
        (Machine::default(), false, false),
    ] {
        assert_eq!(register_menu(&machine, windows_11), 0);
        assert_eq!(machine.types.replace(false), added);
        heal_menu(&machine, windows_11);
        assert_eq!(machine.types.get(), added);
        assert_eq!(unregister_menu(&machine), 0);
        assert!(!machine.types.get());
    }
}

#[test]
fn unregistering_reports_a_file_type_key_that_stays() {
    let machine = Machine {
        types_stuck: true,
        ..Machine::default()
    };
    assert_eq!(unregister_menu(&machine), 1);
}

#[test]
fn open_with_failure_does_not_skip_marker_cleanup() {
    let machine = Machine {
        open_with_stuck: true,
        ..Machine::default()
    };
    machine.types.set(true);
    assert_eq!(unregister_menu(&machine), 1);
    assert!(!machine.types.get());
}
