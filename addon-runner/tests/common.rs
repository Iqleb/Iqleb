use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use iqleb_addon_runner::{
    Event, Exit, Failure, Finished, Job, Launch, Limits, NotStarted, Process, Program, Request,
    Sandbox, Started, Task,
};
use iqleb_addons::{current_platform, Enabled, Manifest};
use serde_json::{json, Map};
use tempfile::TempDir;

static COPYING_OR_STARTING: Mutex<()> = Mutex::new(());

struct Alone<'a>(&'a dyn Sandbox);

impl Sandbox for Alone<'_> {
    fn start(&self, launch: &Launch) -> Result<Started, NotStarted> {
        let _alone = COPYING_OR_STARTING.lock();
        self.0.start(launch)
    }
}

#[derive(Default)]
pub struct Unprotected {
    pub started: AtomicU32,
}

struct Plain(Child);

const HELD: u64 = 1 << 20;

impl Process for Plain {
    fn poll(&mut self) -> std::io::Result<Option<Exit>> {
        let status = self.0.try_wait()?;
        Ok(status.map(|status| Exit {
            status: status.code(),
            exceeded: None,
        }))
    }

    fn kill(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }

    fn hold_memory(&mut self) -> std::io::Result<u64> {
        Ok(HELD)
    }

    fn release_memory(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Sandbox for Unprotected {
    fn start(&self, launch: &Launch) -> Result<Started, NotStarted> {
        let mut child = Command::new(launch.executable)
            .args(launch.arguments)
            .env_clear()
            .current_dir(launch.staging)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        self.started.store(child.id(), Ordering::Relaxed);
        Ok(Started {
            input: Box::new(child.stdin.take().unwrap()),
            output: Box::new(child.stdout.take().unwrap()),
            errors: Box::new(child.stderr.take().unwrap()),
            process: Box::new(Plain(child)),
            input_handle: 3,
        })
    }
}

pub const HELLO: &str =
    r#"say 1 {"type":"hello","protocol":1,"id":"example-photo","version":"1.0.0"}"#;

pub fn greeted(steps: &str) -> String {
    format!("hear hello\n{HELLO}\nhear convert\n{steps}\n")
}

pub struct Fake {
    pub home: TempDir,
    pub enabled: Enabled,
    pub limits: Limits,
    pub task: Task,
    pub program: Option<Program>,
}

impl Fake {
    pub fn new(script: &str) -> Self {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("example-photo");
        std::fs::create_dir(&folder).unwrap();
        std::fs::create_dir(home.path().join("work")).unwrap();
        std::fs::write(home.path().join("in.heic"), "input").unwrap();
        std::fs::write(folder.join("script"), script).unwrap();
        let executable = folder.join("fake");
        let built = env!("CARGO_BIN_EXE_iqleb-fake-addon");
        if std::fs::hard_link(built, &executable).is_err() {
            let _alone = COPYING_OR_STARTING.lock();
            std::fs::copy(built, &executable).unwrap();
        }
        let hash = "0".repeat(64);
        let manifest = json!({
            "manifest": 1, "id": "example-photo", "name": "Example", "publisher": "Nobody",
            "version": "1.0.0", "protocol": [1], "executable": { current_platform(): "fake" },
            "files": { "fake": hash, "script": hash }, "routes": [{ "input": "heic", "output": "png" }],
            "licence": "MIT", "licenceFile": "fake", "patentNote": "None known.",
            "permissions": { "network": false }, "deterministic": true
        });
        Fake {
            enabled: Enabled {
                manifest: Manifest::read(manifest.to_string().as_bytes(), "example-photo").unwrap(),
                folder,
                executable,
                fingerprint: hash,
                program: None,
            },
            limits: Limits::new(Duration::from_secs(20), 1 << 30, 1 << 20),
            task: Task::Convert,
            program: None,
            home,
        }
    }

    pub fn with_program(script: &str) -> Self {
        let mut fake = Fake::new(script);
        let folder = fake.home.path().join("installed");
        std::fs::create_dir(&folder).unwrap();
        let program = folder.join("tool");
        let _alone = COPYING_OR_STARTING.lock();
        std::fs::copy(env!("CARGO_BIN_EXE_iqleb-fake-addon"), &program).unwrap();
        fake.enabled.program = Some(program);
        fake.enabled.manifest.program = Some(iqleb_addons::Program {
            name: "Tool".to_string(),
            purpose: "Does the work".to_string(),
            version_args: vec!["print tool version 2.5.1 (built with cc 9.1)".to_string()],
            min_version: [2, 0, 0],
            below_version: Some([3, 0, 0]),
        });
        fake.program = Some(Program {
            version: "2.5.1".to_string(),
            fingerprint: String::new(),
        });
        fake
    }

    pub fn confirm(&self, sandbox: &dyn Sandbox) -> Result<Option<Program>, Failure> {
        let memory = self.limits.memory;
        Program::confirm(
            &self.enabled,
            memory,
            &self.work(),
            &Alone(sandbox),
            &|| false,
        )
    }

    pub fn work(&self) -> PathBuf {
        self.home.path().join("work")
    }

    pub fn run_in(
        &self,
        sandbox: &dyn Sandbox,
        cancelled: &dyn Fn() -> bool,
    ) -> (Result<Finished, Failure>, Vec<Event>) {
        let mut events = Vec::new();
        let input = self.home.path().join("in.heic");
        let job = Job {
            addon: &self.enabled,
            program: self.program.as_ref(),
            task: self.task,
            request: Request {
                input: &input,
                input_format: "heic",
                output_format: "png",
                output_name: "out.png",
                options: Map::new(),
            },
            limits: self.limits.clone(),
            staging_parent: &self.work(),
        };
        let result = job.run(&Alone(sandbox), cancelled, &mut |event| events.push(event));
        (result, events)
    }

    pub fn run(&self) -> Result<Finished, Failure> {
        self.run_in(&Unprotected::default(), &|| false).0
    }

    pub fn code(&self) -> &'static str {
        match self.run() {
            Ok(Finished::Converted(_)) => "done",
            Ok(Finished::Inspected { .. }) => "inspected",
            Err(failure) => failure.code(),
        }
    }

    pub fn left_behind(&self) -> usize {
        std::fs::read_dir(self.work()).unwrap().count()
    }
}

pub fn after(polls: u32) -> impl Fn() -> bool {
    let seen = std::cell::Cell::new(0);
    move || seen.replace(seen.get() + 1) >= polls
}

pub fn is_running(id: u32) -> bool {
    Path::new("/proc").join(id.to_string()).exists()
}
