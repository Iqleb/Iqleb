use std::ffi::{c_void, OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};

use iqleb_formats::{menu_label_for, InputFormat, OutputFormat};
use windows::core::{
    implement, IUnknown, Interface, Ref, Result, BOOL, GUID, HRESULT, PCWSTR, PWSTR,
};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_NOTIMPL, E_POINTER, HMODULE, S_FALSE, S_OK,
};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IClassFactory, IClassFactory_Impl};
use windows::Win32::System::LibraryLoader::{
    GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_PIN, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};
use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::{
    IEnumExplorerCommand, IEnumExplorerCommand_Impl, IExplorerCommand, IExplorerCommand_Impl,
    IShellItem, IShellItemArray, SHStrDupW, ECF_DEFAULT, ECF_HASSUBCOMMANDS, ECS_ENABLED,
    ECS_HIDDEN, SIGDN, SIGDN_FILESYSPATH, SIGDN_PARENTRELATIVEPARSING,
};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

use crate::identity;
use crate::menu::{
    convert_args, every_input_allows, has_common_target, opens_in_excel, spawn_groups,
};
use crate::stream_check;

pub const CLSID_CONVERT_COMMAND: GUID = GUID::from_u128(0x61948942_cb55_43bc_9d7e_f6e7853147ac);

static LIVE_OBJECTS: AtomicIsize = AtomicIsize::new(0);
static SERVER_LOCKS: AtomicIsize = AtomicIsize::new(0);

struct LiveGuard;

impl LiveGuard {
    fn new() -> Self {
        LIVE_OBJECTS.fetch_add(1, Ordering::AcqRel);
        LiveGuard
    }
}

impl Drop for LiveGuard {
    fn drop(&mut self) {
        LIVE_OBJECTS.fetch_sub(1, Ordering::AcqRel);
    }
}

fn co_pwstr(s: &OsStr) -> Result<PWSTR> {
    let wide: Vec<u16> = s.encode_wide().chain(std::iter::once(0)).collect();
    unsafe { SHStrDupW(PCWSTR(wide.as_ptr())) }
}

fn module_dir() -> Result<PathBuf> {
    static ANCHOR: u8 = 0;
    unsafe {
        let mut module = HMODULE::default();
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(&ANCHOR as *const u8 as *const u16),
            &mut module,
        )?;
        let mut buf = vec![0u16; 32768];
        let len = GetModuleFileNameW(Some(module), &mut buf) as usize;
        if len == 0 || len >= buf.len() {
            return Err(windows::core::Error::from_thread());
        }
        let path = PathBuf::from(OsString::from_wide(&buf[..len]));
        path.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| E_POINTER.into())
    }
}

fn display_name(item: &IShellItem, sigdn: SIGDN) -> Option<OsString> {
    unsafe {
        let pw = item.GetDisplayName(sigdn).ok()?;
        if pw.is_null() {
            return None;
        }
        let name = OsString::from_wide(pw.as_wide());
        CoTaskMemFree(Some(pw.0 as *const c_void));
        Some(name)
    }
}

fn is_folder(item: &IShellItem) -> bool {
    unsafe { item.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM) }
        .is_ok_and(|attributes| (attributes & (SFGAO_FOLDER | SFGAO_STREAM)) == SFGAO_FOLDER)
}

fn selection_inputs(array: Option<&IShellItemArray>) -> Option<Vec<InputFormat>> {
    let array = array?;
    let count = unsafe { array.GetCount().ok()? };
    if count == 0 {
        return None;
    }
    let mut inputs = Vec::with_capacity(count as usize);
    for i in 0..count {
        let item = unsafe { array.GetItemAt(i).ok()? };
        if is_folder(&item) {
            return None;
        }
        let name = display_name(&item, SIGDN_PARENTRELATIVEPARSING)?;
        let input = InputFormat::from_path(Path::new(&name)).ok()?;
        inputs.push(input);
    }
    Some(inputs)
}

fn selection_paths(array: &IShellItemArray) -> Vec<PathBuf> {
    let count = unsafe { array.GetCount() }.unwrap_or(0);
    let mut paths = Vec::with_capacity(count as usize);
    for i in 0..count {
        let Ok(item) = (unsafe { array.GetItemAt(i) }) else {
            continue;
        };
        let Some(path) = display_name(&item, SIGDN_FILESYSPATH) else {
            continue;
        };
        paths.push(PathBuf::from(path));
    }
    paths
}

fn ambiguous_files(array: Option<&IShellItemArray>, inputs: &[InputFormat]) -> Vec<PathBuf> {
    if !inputs.contains(&InputFormat::Mpegts) {
        return Vec::new();
    }
    let mut paths = array.map(selection_paths).unwrap_or_default();
    if paths.len() < inputs.len() {
        return vec![PathBuf::new()];
    }
    paths.retain(|path| stream_check::is_ambiguous(path));
    paths
}

fn keep_loaded() -> Result<()> {
    let mut module = HMODULE::default();
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
            PCWSTR(keep_loaded as *const u16),
            &mut module,
        )
    }
}

pub const E_PENDING: HRESULT = HRESULT(0x8000_000A_u32 as i32);

const MAX_COMMAND_LINE_UNITS: usize = 30_000;

fn arg_units(token: &OsStr) -> usize {
    let quoted = token
        .encode_wide()
        .any(|unit| unit == u16::from(b' ') || unit == u16::from(b'\t'));
    token.encode_wide().count() + 1 + if quoted { 2 } else { 0 }
}

fn program_units(program: &Path) -> usize {
    program.as_os_str().encode_wide().count() + 3
}

fn chunk_argv_groups(program: &Path, paths: &[PathBuf], to: OutputFormat) -> Vec<Vec<OsString>> {
    let fixed_units: usize = program_units(program)
        + [
            OsStr::new(identity::CONVERT_SILENT_VERB),
            OsStr::new(identity::CONVERT_TO_FLAG),
            OsStr::new(to.token()),
        ]
        .into_iter()
        .map(arg_units)
        .sum::<usize>();

    let mut groups: Vec<Vec<OsString>> = Vec::new();
    let mut group: Vec<PathBuf> = Vec::new();
    let mut group_units = 0usize;
    for path in paths {
        let units = arg_units(path.as_os_str());
        if !group.is_empty() && fixed_units + group_units + units > MAX_COMMAND_LINE_UNITS {
            groups.push(convert_args(&group, to));
            group.clear();
            group_units = 0;
        }
        group.push(path.clone());
        group_units += units;
    }
    if !group.is_empty() {
        groups.push(convert_args(&group, to));
    }
    groups
}

fn show_spawn_failure(err: &std::io::Error) {
    let text = format!(
        "Iqleb could not start the conversion batch: {err}\n\
         Some of the selected files were not converted."
    );
    let title = "Iqleb conversion failed";
    let text_wide: Vec<u16> = OsStr::new(&text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let title_wide: Vec<u16> = OsStr::new(title)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let _ = unsafe {
        MessageBoxW(
            None,
            PCWSTR(text_wide.as_ptr()),
            PCWSTR(title_wide.as_ptr()),
            MB_OK | MB_ICONERROR,
        )
    };
}

#[implement(IExplorerCommand)]
struct ConvertCommand {
    _live: LiveGuard,
}

impl ConvertCommand {
    fn new() -> Self {
        ConvertCommand {
            _live: LiveGuard::new(),
        }
    }
}

impl IExplorerCommand_Impl for ConvertCommand_Impl {
    fn GetTitle(&self, _items: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        co_pwstr(OsStr::new(identity::MENU_TITLE))
    }

    fn GetIcon(&self, _items: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        let mut icon = module_dir()?.join(identity::APP_EXE_FILE).into_os_string();
        icon.push(",0");
        co_pwstr(&icon)
    }

    fn GetToolTip(&self, _items: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(CLSID_CONVERT_COMMAND)
    }

    fn GetState(&self, items: Ref<'_, IShellItemArray>, may_be_slow: BOOL) -> Result<u32> {
        let inputs = selection_inputs(items.as_ref()).unwrap_or_default();
        let mut shown = !inputs.is_empty() && has_common_target(&inputs);
        if shown {
            let ambiguous = ambiguous_files(items.as_ref(), &inputs);
            if !ambiguous.is_empty() {
                if !may_be_slow.as_bool() {
                    return Err(E_PENDING.into());
                }
                shown = keep_loaded().is_ok() && stream_check::check(ambiguous);
            }
        }
        Ok(if shown {
            ECS_ENABLED.0 as u32
        } else {
            ECS_HIDDEN.0 as u32
        })
    }

    fn Invoke(&self, _items: Ref<'_, IShellItemArray>, _pbc: Ref<'_, IBindCtx>) -> Result<()> {
        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_HASSUBCOMMANDS.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Ok(SubCommandEnum::new(0).into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    OpenInExcel,
    Convert(OutputFormat),
}

const ACTION_COUNT: usize = OutputFormat::ALL.len() + 1;

impl Action {
    fn at(index: usize) -> Option<Self> {
        match index.checked_sub(1) {
            None => Some(Action::OpenInExcel),
            Some(at) => OutputFormat::ALL.get(at).copied().map(Action::Convert),
        }
    }

    fn offered(self, inputs: &[InputFormat]) -> bool {
        match self {
            Action::OpenInExcel => opens_in_excel(inputs),
            Action::Convert(to) => every_input_allows(inputs, to),
        }
    }

    fn argv_groups(self, program: &Path, paths: &[PathBuf]) -> Vec<Vec<OsString>> {
        match self {
            Action::OpenInExcel => paths
                .iter()
                .map(|path| vec![identity::OPEN_IN_EXCEL_VERB.into(), path.into()])
                .collect(),
            Action::Convert(to) => chunk_argv_groups(program, paths, to),
        }
    }
}

#[implement(IExplorerCommand)]
struct SubCommand {
    action: Action,
    _live: LiveGuard,
}

impl SubCommand {
    fn new(action: Action) -> Self {
        SubCommand {
            action,
            _live: LiveGuard::new(),
        }
    }
}

impl IExplorerCommand_Impl for SubCommand_Impl {
    fn GetTitle(&self, items: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        let to = match self.action {
            Action::OpenInExcel => return co_pwstr(OsStr::new(identity::OPEN_IN_EXCEL_TITLE)),
            Action::Convert(to) => to,
        };
        let inputs = selection_inputs(items.as_ref()).unwrap_or_default();
        co_pwstr(OsStr::new(menu_label_for(&inputs, to).as_ref()))
    }

    fn GetIcon(&self, _items: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetToolTip(&self, _items: Ref<'_, IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(GUID::zeroed())
    }

    fn GetState(&self, items: Ref<'_, IShellItemArray>, _ok_to_be_slow: BOOL) -> Result<u32> {
        let inputs = selection_inputs(items.as_ref()).unwrap_or_default();
        let ambiguous = ambiguous_files(items.as_ref(), &inputs);
        let enabled = !inputs.is_empty()
            && self.action.offered(&inputs)
            && (ambiguous.is_empty() || stream_check::passed(&ambiguous));
        Ok(if enabled {
            ECS_ENABLED.0 as u32
        } else {
            ECS_HIDDEN.0 as u32
        })
    }

    fn Invoke(&self, items: Ref<'_, IShellItemArray>, _pbc: Ref<'_, IBindCtx>) -> Result<()> {
        let Some(array) = items.as_ref() else {
            return Ok(());
        };
        let Ok(dir) = module_dir() else {
            return Ok(());
        };
        let paths = selection_paths(array);
        if paths.is_empty() {
            return Ok(());
        }
        let exe = dir.join(identity::APP_EXE_FILE);
        let groups = self.action.argv_groups(&exe, &paths);
        if let Some(err) = spawn_groups(&groups, |group| {
            std::process::Command::new(&exe)
                .args(group)
                .creation_flags(CREATE_NO_WINDOW.0)
                .spawn()
                .map(drop)
        }) {
            show_spawn_failure(&err);
        }
        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IEnumExplorerCommand)]
struct SubCommandEnum {
    index: AtomicUsize,
    _live: LiveGuard,
}

impl SubCommandEnum {
    fn new(index: usize) -> Self {
        SubCommandEnum {
            index: AtomicUsize::new(index),
            _live: LiveGuard::new(),
        }
    }
}

impl IEnumExplorerCommand_Impl for SubCommandEnum_Impl {
    fn Next(
        &self,
        celt: u32,
        puicommand: *mut Option<IExplorerCommand>,
        pceltfetched: *mut u32,
    ) -> HRESULT {
        if puicommand.is_null() {
            return E_POINTER;
        }
        let mut fetched: u32 = 0;
        while fetched < celt {
            let i = self.index.fetch_add(1, Ordering::AcqRel);
            let Some(action) = Action::at(i) else {
                self.index.store(ACTION_COUNT, Ordering::Release);
                break;
            };
            let command: IExplorerCommand = SubCommand::new(action).into();
            unsafe { puicommand.add(fetched as usize).write(Some(command)) };
            fetched += 1;
        }
        if !pceltfetched.is_null() {
            unsafe { pceltfetched.write(fetched) };
        }
        if fetched == celt {
            S_OK
        } else {
            S_FALSE
        }
    }

    fn Skip(&self, celt: u32) -> Result<()> {
        let i = self.index.load(Ordering::Acquire);
        self.index.store(
            i.saturating_add(celt as usize).min(ACTION_COUNT),
            Ordering::Release,
        );
        Ok(())
    }

    fn Reset(&self) -> Result<()> {
        self.index.store(0, Ordering::Release);
        Ok(())
    }

    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        Ok(SubCommandEnum::new(self.index.load(Ordering::Acquire)).into())
    }
}

#[implement(IClassFactory)]
struct ClassFactory {
    _live: LiveGuard,
}

impl ClassFactory {
    fn new() -> Self {
        ClassFactory {
            _live: LiveGuard::new(),
        }
    }
}

impl IClassFactory_Impl for ClassFactory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<'_, IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> Result<()> {
        if ppvobject.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { ppvobject.write(std::ptr::null_mut()) };
        if punkouter.as_ref().is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let command: IExplorerCommand = ConvertCommand::new().into();
        unsafe { command.query(riid, ppvobject).ok() }
    }

    fn LockServer(&self, flock: BOOL) -> Result<()> {
        if flock.as_bool() {
            SERVER_LOCKS.fetch_add(1, Ordering::AcqRel);
        } else {
            SERVER_LOCKS.fetch_sub(1, Ordering::AcqRel);
        }
        Ok(())
    }
}

/// # Safety
/// Called with valid COM pointers.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if rclsid.is_null() || riid.is_null() || ppv.is_null() {
        return E_POINTER;
    }
    ppv.write(std::ptr::null_mut());
    if *rclsid != CLSID_CONVERT_COMMAND {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = ClassFactory::new().into();
    factory.query(riid, ppv)
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if LIVE_OBJECTS.load(Ordering::Acquire) == 0 && SERVER_LOCKS.load(Ordering::Acquire) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[cfg(test)]
mod tests;
