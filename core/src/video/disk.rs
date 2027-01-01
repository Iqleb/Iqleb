use std::path::Path;

use super::DiskSpace;

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemDiskSpace;

impl DiskSpace for SystemDiskSpace {
    fn available(&self, directory: &Path) -> Option<u64> {
        crate::archive::available_space(directory)
    }
}
