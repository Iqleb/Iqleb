#![deny(unsafe_code)]

mod job;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[allow(unsafe_code)]
mod linux;
mod pipes;
mod program;
mod sandbox;
mod session;
mod staging;

pub use job::{Event, Failure, Finished, Job, Limits, Request};
pub use program::Program;
pub use sandbox::{
    why_not, Exceeded, Exit, Launch, NotStarted, Process, Refusing, Sandbox, Started,
};
pub use session::{Message, Note, Session, Stream, Task, Violation, MAX_LINE};
pub use staging::{remove_live_folders, LiveFolder, Staging};

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub use linux::Linux as SystemSandbox;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const SANDBOX_NAME: &str = "landlock and seccomp";
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub use sandbox::Refusing as SystemSandbox;
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub const SANDBOX_NAME: &str = "none";
