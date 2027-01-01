fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    {
        imp::main()
    }
    #[cfg(not(windows))]
    {
        eprintln!(
            "iqleb-menu-probe drives the Windows IExplorerCommand object Explorer loads; \
             there is nothing to probe on this platform."
        );
        std::process::ExitCode::from(2)
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;

    use iqleb_formats::{menu_label_for, transport_stream_layout, InputFormat, OutputFormat};
    use iqleb_shell_ext::command::{CLSID_CONVERT_COMMAND, E_PENDING};
    use iqleb_shell_ext::identity::{OPEN_IN_EXCEL_TITLE, OPEN_IN_EXCEL_VERB, SHELL_EXT_DLL_FILE};
    use iqleb_shell_ext::menu::{every_input_allows, opens_in_excel};
    use windows::core::{Interface, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, IClassFactory, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        IEnumExplorerCommand, IExplorerCommand, IShellItem, IShellItemArray,
        SHCreateItemFromParsingName, SHCreateShellItemArrayFromIDLists,
        SHCreateShellItemArrayFromShellItem, SHGetIDListFromObject,
    };

    const ECS_ENABLED: u32 = 0;
    const ECS_HIDDEN: u32 = 2;

    type DllGetClassObject = unsafe extern "system" fn(
        *const windows::core::GUID,
        *const windows::core::GUID,
        *mut *mut c_void,
    ) -> windows::core::HRESULT;

    const USAGE: &str = "\
usage: iqleb-menu-probe [--in-proc [--dll <path>]] [--together] [--invoke <target>] <file>...

  --in-proc   Load the DLL directly instead of going through the registered
              package. Proves the handler's logic, not its registration.
  --dll       Which DLL --in-proc should load. Default:
              dist/iqleb-win11-dev/iqleb_shell_ext.dll, then
              target/release/iqleb_shell_ext.dll.
  --together  Probe all files as one multi-selection, the way Explorer asks
              when several files are selected, instead of one at a time.
  --invoke    Invoke one enabled target after a successful probe: an output
              format, or open-in-excel. This starts a real conversion; wait
              for and verify its output separately.";

    pub fn main() -> ExitCode {
        match run() {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(message) => {
                eprintln!("error: {message}");
                ExitCode::from(2)
            }
        }
    }

    fn run() -> Result<bool, String> {
        let mut in_proc = false;
        let mut together = false;
        let mut invoke = None;
        let mut dll: Option<PathBuf> = None;
        let mut files: Vec<PathBuf> = Vec::new();

        let mut args = std::env::args_os().skip(1);
        while let Some(arg) = args.next() {
            match arg.to_string_lossy().as_ref() {
                "--in-proc" => in_proc = true,
                "--together" => together = true,
                "--invoke" => {
                    let token = args
                        .next()
                        .ok_or_else(|| format!("--invoke needs a target\n{USAGE}"))?;
                    invoke = Some(match token.to_str() {
                        Some(OPEN_IN_EXCEL_VERB) => None,
                        name => Some(name.and_then(OutputFormat::from_token).ok_or_else(|| {
                            format!("unknown output format: {}", token.to_string_lossy())
                        })?),
                    });
                }
                "--dll" => {
                    dll = Some(PathBuf::from(
                        args.next()
                            .ok_or_else(|| format!("--dll needs a value\n{USAGE}"))?,
                    ))
                }
                "--help" | "-h" => {
                    println!("{USAGE}");
                    return Ok(true);
                }
                other if other.starts_with("--") => {
                    return Err(format!("unknown flag '{other}'\n{USAGE}"))
                }
                _ => files.push(PathBuf::from(arg)),
            }
        }
        if files.is_empty() {
            return Err(format!("no files to probe\n{USAGE}"));
        }

        // SAFETY: standard COM initialization for this thread; every call
        // below runs on it and the process exits afterwards.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map_err(|e| format!("CoInitializeEx failed: {e}"))?;

        let (command, how) = if in_proc {
            let path = dll.map(Ok).unwrap_or_else(default_dll)?;
            (
                create_in_proc(&path)?,
                format!(
                    "in-proc DLL {} (proves the handler, not its registration)",
                    path.display()
                ),
            )
        } else {
            (
                create_registered()?,
                "CoCreateInstance through the system's registration".to_string(),
            )
        };

        println!("Activation: {how}");
        println!(
            "Subcommands expected: {}, \"{OPEN_IN_EXCEL_TITLE}\" and one per OutputFormat\n",
            targets().count()
        );
        println!("| Selection | Menu | Targets offered | Matches the matrix |");
        println!("|---|---|---|---|");

        let selections: Vec<Vec<PathBuf>> = if together {
            vec![files]
        } else {
            files.into_iter().map(|f| vec![f]).collect()
        };

        let mut all_matched = true;
        let mut notes = Vec::new();
        for selection in &selections {
            let (row, matched, note) = probe_selection(&command, selection)?;
            println!("{row}");
            all_matched &= matched;
            if let Some(note) = note {
                notes.push(note);
            }
            if matched {
                if let Some(to) = invoke {
                    invoke_target(&command, selection, to)?;
                }
            }
        }
        if !notes.is_empty() {
            println!();
            for note in notes {
                println!("{note}");
            }
        }
        Ok(all_matched)
    }

    fn probe_selection(
        command: &IExplorerCommand,
        selection: &[PathBuf],
    ) -> Result<(String, bool, Option<String>), String> {
        let items = shell_item_array(selection)?;

        // SAFETY: `items` is a live IShellItemArray built just above, and
        // `false` is the fOkToBeSlow Explorer passes while building a menu.
        let state = unsafe { command.GetState(&items, false) }
            .or_else(|quick| match quick.code() {
                E_PENDING => unsafe { command.GetState(&items, true) },
                _ => Err(quick),
            })
            .map_err(|e| format!("GetState failed: {e}"))?;

        let label = selection
            .iter()
            .map(|p| file_name(p))
            .collect::<Vec<_>>()
            .join(" + ");

        let expected = expected_menu(selection);

        let show = |targets: &[Target]| {
            if targets.is_empty() {
                "*(none)*".to_string()
            } else {
                targets
                    .iter()
                    .map(|t| t.map_or(OPEN_IN_EXCEL_TITLE, |to| to.extension()))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };

        if state != ECS_ENABLED {
            let shown = if state == ECS_HIDDEN {
                "hidden".to_string()
            } else {
                format!("state {state}")
            };
            let (matched, verdict) = match &expected {
                Expected::Hidden(reason) => (true, format!("yes - {reason}")),
                Expected::Shown(targets) => (
                    false,
                    format!(
                        "**NO** - hidden on a selection the matrix serves with [{}]",
                        show(targets)
                    ),
                ),
            };
            return Ok((
                format!("| `{label}` | {shown} | - | {verdict} |"),
                matched,
                None,
            ));
        }

        let inputs: Vec<InputFormat> = selection
            .iter()
            .filter_map(|path| InputFormat::from_path(path).ok())
            .collect();
        let offered = enabled_targets(command, &items, &inputs)?;
        let (matched, note) = match &expected {
            Expected::Shown(targets) => {
                let matched = &offered == targets;
                let note = (!matched).then(|| {
                    format!(
                        "`{label}`: the handler offers [{}] but the matrix says [{}].",
                        show(&offered),
                        show(targets)
                    )
                });
                (matched, note)
            }
            Expected::Hidden(reason) => (
                false,
                Some(format!(
                    "`{label}`: the handler shows the entry with [{}] behind it, but {reason}.",
                    show(&offered)
                )),
            ),
        };
        let verdict = if matched { "yes" } else { "**NO**" };
        Ok((
            format!("| `{label}` | shown | {} | {verdict} |", show(&offered)),
            matched,
            note,
        ))
    }

    type Target = Option<OutputFormat>;

    fn targets() -> impl Iterator<Item = Target> {
        std::iter::once(None).chain(OutputFormat::ALL.into_iter().map(Some))
    }

    fn offered(inputs: &[InputFormat], target: Target) -> bool {
        target.map_or_else(
            || opens_in_excel(inputs),
            |to| every_input_allows(inputs, to),
        )
    }

    enum Expected {
        Shown(Vec<Target>),
        Hidden(&'static str),
    }

    fn invoke_target(
        command: &IExplorerCommand,
        selection: &[PathBuf],
        target: Target,
    ) -> Result<(), String> {
        let name = target.map_or(OPEN_IN_EXCEL_VERB, |to| to.token());
        let items = shell_item_array(selection)?;
        let enumerator = unsafe { command.EnumSubCommands() }
            .map_err(|e| format!("EnumSubCommands failed: {e}"))?;
        for output in targets() {
            let mut fetched = [None];
            let mut count = 0;
            unsafe { enumerator.Next(&mut fetched, Some(&mut count)) }
                .ok()
                .map_err(|e| format!("Next failed: {e}"))?;
            let sub = fetched[0].take().ok_or("missing subcommand")?;
            if output == target {
                if unsafe { sub.GetState(&items, false) }.map_err(|e| e.to_string())? != ECS_ENABLED
                {
                    return Err(format!("{name} is not enabled for this selection"));
                }
                unsafe { sub.Invoke(&items, None) }.map_err(|e| format!("Invoke failed: {e}"))?;
                println!("Invoked {name} for {} original path(s)", selection.len());
                return Ok(());
            }
        }
        Err("target subcommand was not enumerated".to_string())
    }

    fn holds_a_stream(path: &Path) -> bool {
        std::fs::read(path).is_ok_and(|bytes| transport_stream_layout(&bytes).is_some())
    }

    fn expected_menu(selection: &[PathBuf]) -> Expected {
        let mut inputs = Vec::new();
        for path in selection {
            if path.is_dir() {
                return Expected::Hidden("a folder is not a data file");
            }
            let named_ts = path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("ts"));
            if named_ts && !holds_a_stream(path) {
                return Expected::Hidden("a .ts here holds no transport stream");
            }
            let input = InputFormat::from_path(path).ok();
            match input {
                Some(input) => inputs.push(input),
                None => return Expected::Hidden("nothing here is readable"),
            }
        }
        let targets: Vec<Target> = targets()
            .filter(|&target| offered(&inputs, target))
            .collect();
        if targets.is_empty() {
            return Expected::Hidden("no target serves the whole selection");
        }
        Expected::Shown(targets)
    }

    fn enabled_targets(
        command: &IExplorerCommand,
        items: &IShellItemArray,
        inputs: &[InputFormat],
    ) -> Result<Vec<Target>, String> {
        // SAFETY: `command` is live and the enumerator borrows nothing.
        let enumerator: IEnumExplorerCommand = unsafe { command.EnumSubCommands() }
            .map_err(|e| format!("EnumSubCommands failed: {e}"))?;

        let mut enabled = Vec::new();
        let mut index = 0usize;
        loop {
            let mut fetched = [const { None }; 1];
            let mut count = 0u32;
            // SAFETY: a one-element buffer the enumerator fills with an owned
            // interface pointer, released when the element drops.
            let hr = unsafe { enumerator.Next(&mut fetched, Some(&mut count)) };
            if count == 0 {
                hr.ok().map_err(|e| format!("Next failed: {e}"))?;
                break;
            }
            let Some(sub) = fetched[0].take() else { break };
            let expected = targets().nth(index).ok_or_else(|| {
                format!(
                    "the handler enumerated more than {} subcommands",
                    targets().count()
                )
            })?;

            // SAFETY: same contract as the top-level calls above.
            let title = unsafe { sub.GetTitle(items) }
                .map(take_pwstr)
                .map_err(|e| format!("GetTitle failed: {e}"))?;
            let expected_title =
                expected.map_or(OPEN_IN_EXCEL_TITLE.into(), |to| menu_label_for(inputs, to));
            if title != expected_title {
                return Err(format!(
                    "subcommand {index} is titled {title:?}, but target {index} is {expected_title:?}"
                ));
            }
            // SAFETY: same contract as the top-level calls above.
            let state = unsafe { sub.GetState(items, false) }
                .map_err(|e| format!("GetState on {title:?} failed: {e}"))?;
            if state == ECS_ENABLED {
                enabled.push(expected);
            }
            index += 1;
        }
        if index != targets().count() {
            return Err(format!(
                "the handler enumerated {index} subcommands, not {}",
                targets().count()
            ));
        }
        Ok(enabled)
    }

    fn shell_item_array(paths: &[PathBuf]) -> Result<IShellItemArray, String> {
        let mut items: Vec<IShellItem> = Vec::with_capacity(paths.len());
        for path in paths {
            let absolute =
                std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))?;
            if !absolute.exists() {
                return Err(format!("{}: no such file", absolute.display()));
            }
            let wide = HSTRING::from(absolute.as_os_str());
            // SAFETY: `wide` outlives the call and the riid is inferred from
            // the requested interface type.
            let item: IShellItem =
                unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.map_err(
                    |e| {
                        format!(
                            "{}: SHCreateItemFromParsingName failed: {e}",
                            path.display()
                        )
                    },
                )?;
            items.push(item);
        }

        if let [single] = items.as_slice() {
            // SAFETY: `single` is a live IShellItem created above.
            return unsafe { SHCreateShellItemArrayFromShellItem(single) }
                .map_err(|e| format!("building the selection failed: {e}"));
        }

        let mut pidls: Vec<*const ITEMIDLIST> = Vec::with_capacity(items.len());
        for item in &items {
            // SAFETY: `item` is a live IShellItem.
            let pidl = unsafe { SHGetIDListFromObject(item) }
                .map_err(|e| format!("SHGetIDListFromObject failed: {e}"))?;
            pidls.push(pidl as *const _);
        }
        // SAFETY: every pointer in `pidls` is a live, owned PIDL.
        unsafe { SHCreateShellItemArrayFromIDLists(&pidls) }
            .map_err(|e| format!("building the multi-file selection failed: {e}"))
    }

    fn create_registered() -> Result<IExplorerCommand, String> {
        // SAFETY: standard COM activation; the CLSID is this project's own.
        unsafe { CoCreateInstance(&CLSID_CONVERT_COMMAND, None, CLSCTX_ALL) }.map_err(|e| {
            format!(
                "CoCreateInstance({CLSID_CONVERT_COMMAND:?}) failed: {e}\n\
                 The sparse package is probably not registered - run \
                 scripts\\windows\\register.ps1, or pass --in-proc to load the DLL \
                 directly (which proves the handler's logic but nothing about \
                 registration)."
            )
        })
    }

    fn create_in_proc(path: &Path) -> Result<IExplorerCommand, String> {
        let wide = HSTRING::from(path.as_os_str());
        // SAFETY: loading a DLL this repository built. The handle is
        // deliberately never freed: the object returned below lives in it.
        let module: HMODULE = unsafe { LoadLibraryW(PCWSTR(wide.as_ptr())) }
            .map_err(|e| format!("loading {}: {e}", path.display()))?;
        // SAFETY: the export exists (command.rs) with COM's signature,
        // restated as `DllGetClassObject` above.
        let entry = unsafe { GetProcAddress(module, windows::core::s!("DllGetClassObject")) }
            .ok_or_else(|| format!("{} exports no DllGetClassObject", path.display()))?;
        // SAFETY: transmuting an exported function pointer to the signature
        // COM defines for it.
        let entry: DllGetClassObject = unsafe { std::mem::transmute(entry) };

        let mut factory: *mut c_void = std::ptr::null_mut();
        // SAFETY: both GUIDs are valid statics and `factory` is a live
        // out-pointer of the right shape.
        unsafe { entry(&CLSID_CONVERT_COMMAND, &IClassFactory::IID, &mut factory) }
            .ok()
            .map_err(|e| format!("DllGetClassObject failed: {e}"))?;
        // SAFETY: the call above wrote an owned IClassFactory pointer.
        let factory: IClassFactory = unsafe { IClassFactory::from_raw(factory) };
        // SAFETY: standard class-factory activation, no aggregation.
        unsafe { factory.CreateInstance(None) }
            .map_err(|e| format!("IClassFactory::CreateInstance failed: {e}"))
    }

    fn default_dll() -> Result<PathBuf, String> {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .ok_or("could not locate the repository root")?;
        let candidates = [
            repo.join("dist/iqleb-win11-dev").join(SHELL_EXT_DLL_FILE),
            repo.join("target/release").join(SHELL_EXT_DLL_FILE),
        ];
        candidates
            .iter()
            .find(|p| p.is_file())
            .cloned()
            .ok_or_else(|| {
                format!(
                    "no {SHELL_EXT_DLL_FILE} in dist/iqleb-win11-dev or target/release - \
                     build it first, or pass --dll"
                )
            })
    }

    fn take_pwstr(p: PWSTR) -> String {
        if p.is_null() {
            return String::new();
        }
        // SAFETY: the buffer is NUL-terminated and ours to free.
        unsafe {
            let text = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.as_ptr() as *const c_void));
            text
        }
    }

    fn file_name(path: &Path) -> String {
        path.file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned()
    }
}
