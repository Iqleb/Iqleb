use super::{open_with, registry, unknown_types};
use crate::packaged_menu;
use crate::shell_common::MenuForms;

pub(crate) struct SystemMenu;

impl MenuForms for SystemMenu {
    fn register_package(&self) -> Result<(), String> {
        packaged_menu::register_or_replace().map_err(|e| e.to_string())
    }
    fn renew_package(&self) -> Result<(), String> {
        packaged_menu::register_packaged().map_err(|e| e.to_string())
    }
    fn unregister_package(&self) -> Result<usize, String> {
        packaged_menu::unregister_packaged().map_err(|e| e.to_string())
    }
    fn package_registered(&self) -> bool {
        packaged_menu::is_package_registered()
    }
    fn package_complete(&self) -> bool {
        packaged_menu::is_registered_package_complete()
    }
    fn register_verbs(&self) -> Result<usize, String> {
        registry::register().map_err(|e| e.to_string())
    }
    fn renew_verbs(&self) {
        registry::self_heal_if_needed();
    }
    fn unregister_verbs(&self) -> Result<usize, String> {
        registry::unregister().map_err(|e| e.to_string())
    }
    fn verbs_present(&self) -> bool {
        registry::hkcu_verbs_present()
    }
    fn self_packaged(&self) -> bool {
        packaged_menu::is_self_packaged_layout()
    }
    fn owned_by_another_copy(&self) -> bool {
        registry::verbs_name_only_other_copies() || packaged_menu::is_registered_from_another_copy()
    }
    fn register_open_with(&self) -> Result<(), String> {
        open_with::register().map_err(|e| e.to_string())
    }
    fn unregister_open_with(&self) -> Result<(), String> {
        open_with::unregister().map_err(|e| e.to_string())
    }
    fn register_types(&self) -> Result<(), String> {
        unknown_types::register().map_err(|e| e.to_string())
    }
    fn unregister_types(&self) -> Result<(), String> {
        unknown_types::unregister().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests;
