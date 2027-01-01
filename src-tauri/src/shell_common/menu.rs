pub(crate) trait MenuForms {
    fn register_package(&self) -> Result<(), String>;
    fn renew_package(&self) -> Result<(), String>;
    fn unregister_package(&self) -> Result<usize, String>;
    fn package_registered(&self) -> bool;
    fn package_complete(&self) -> bool;
    fn register_verbs(&self) -> Result<usize, String>;
    fn renew_verbs(&self);
    fn unregister_verbs(&self) -> Result<usize, String>;
    fn verbs_present(&self) -> bool;
    fn self_packaged(&self) -> bool;
    fn owned_by_another_copy(&self) -> bool;
    fn register_open_with(&self) -> Result<(), String>;
    fn unregister_open_with(&self) -> Result<(), String>;
    fn register_types(&self) -> Result<(), String>;
    fn unregister_types(&self) -> Result<(), String>;
}

pub(crate) fn register_menu(forms: &impl MenuForms, windows_11: bool) -> i32 {
    if forms.self_packaged() {
        println!("The Iqleb context menu is managed by the Windows app package.");
        return 0;
    }
    let code = register_a_form(forms, windows_11);
    if code == 0 {
        if let Err(e) = forms.register_open_with() {
            eprintln!("warning: could not add Iqleb to Open with: {e}");
        }
        if windows_11 && forms.package_registered() {
            if let Err(e) = forms.register_types() {
                eprintln!("warning: some file types may lack the menu entry: {e}");
            }
        }
    }
    code
}

fn register_a_form(forms: &impl MenuForms, windows_11: bool) -> i32 {
    if windows_11 {
        match forms.register_package() {
            Ok(()) => {
                println!("Windows 11: registered the Iqleb context-menu package.");
                match forms.unregister_verbs() {
                    Ok(removed) if removed > 0 => {
                        println!("Removed {removed} leftover registry menu entry(ies).")
                    }
                    Ok(_) => {}
                    Err(e) => eprintln!("warning: could not remove registry menu entries: {e}"),
                }
                return 0;
            }
            Err(e) => eprintln!("could not register the context-menu package: {e}"),
        }
        if !forms.package_complete() {
            if let Err(e) = forms.unregister_package() {
                eprintln!("warning: could not remove context-menu package: {e}");
            }
        }
        if forms.package_registered() {
            eprintln!("the Iqleb context-menu package registered before stays in place; no registry entries were added");
            return 1;
        }
    }
    match forms.register_verbs() {
        Ok(count) if windows_11 => {
            println!("Windows 11: registered registry menu entries for {count} extension(s) instead; they are under \"Show more options\".");
            0
        }
        Ok(count) => {
            println!("Context menu registered for {count} extension(s).");
            0
        }
        Err(e) => {
            eprintln!("failed to register context menu: {e}");
            1
        }
    }
}

pub(crate) fn unregister_menu(forms: &impl MenuForms) -> i32 {
    if forms.self_packaged() {
        println!("The Iqleb context menu is managed by the Windows app package; uninstall the app from Windows to remove it.");
        return 0;
    }
    let mut code = unregister_forms(forms);
    if let Err(e) = forms.unregister_open_with() {
        eprintln!("failed to remove Iqleb from Open with: {e}");
        code = 1;
    }
    if let Err(e) = forms.unregister_types() {
        eprintln!("failed to remove the file type keys of the menu: {e}");
        return 1;
    }
    code
}

fn unregister_forms(forms: &impl MenuForms) -> i32 {
    match forms.unregister_package() {
        Ok(removed) if removed > 0 => println!("Unregistered the Iqleb context-menu package."),
        Ok(_) => {}
        Err(e) => eprintln!("warning: could not remove context-menu package: {e}"),
    }
    match forms.unregister_verbs() {
        Ok(_) if forms.package_registered() => {
            eprintln!("the Iqleb context-menu package is still registered");
            1
        }
        Ok(count) => {
            println!("Context menu unregistered for {count} extension(s).");
            0
        }
        Err(e) => {
            eprintln!("failed to unregister context menu: {e}");
            1
        }
    }
}

pub(crate) fn heal_menu(forms: &impl MenuForms, windows_11: bool) {
    if forms.self_packaged() || forms.owned_by_another_copy() {
        return;
    }
    heal_forms(forms, windows_11);
    let packaged = windows_11 && forms.package_registered();
    if packaged || forms.verbs_present() {
        let _ = forms.register_open_with();
    }
    if packaged {
        let _ = forms.register_types();
    }
}

fn heal_forms(forms: &impl MenuForms, windows_11: bool) {
    if !windows_11 {
        forms.renew_verbs();
        return;
    }
    let registered = forms.package_registered();
    if registered && !forms.verbs_present() {
        return;
    }
    if forms.renew_package().is_ok() {
        let _ = forms.unregister_verbs();
    } else if !registered {
        forms.renew_verbs();
    }
}

#[cfg(test)]
mod tests;
