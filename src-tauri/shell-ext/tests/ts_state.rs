#![cfg(windows)]

use iqleb_shell_ext::command::{DllGetClassObject, CLSID_CONVERT_COMMAND, E_PENDING};
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::System::Com::{CoInitializeEx, IClassFactory, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    IExplorerCommand, IShellItem, IShellItemArray, SHCreateItemFromParsingName,
    SHCreateShellItemArrayFromShellItem, ECS_HIDDEN,
};

#[test]
fn a_ts_is_not_judged_in_the_call_that_must_be_quick() {
    let folder = std::env::temp_dir().join(format!("iqleb-ts-state-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("code.ts");
    std::fs::write(&file, b"let a;").unwrap();
    let name = HSTRING::from(file.as_os_str());
    let (quick, slow) = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
        let mut factory = std::ptr::null_mut();
        DllGetClassObject(&CLSID_CONVERT_COMMAND, &IClassFactory::IID, &mut factory).unwrap();
        let factory = IClassFactory::from_raw(factory);
        let command: IExplorerCommand = factory.CreateInstance(None).unwrap();
        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(name.as_ptr()), None).unwrap();
        let selection: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item).unwrap();
        (
            command.GetState(&selection, false),
            command.GetState(&selection, true),
        )
    };
    std::fs::remove_dir_all(folder).unwrap();
    assert_eq!(quick.unwrap_err().code(), E_PENDING);
    assert_eq!(slow.unwrap(), ECS_HIDDEN.0 as u32);
}
