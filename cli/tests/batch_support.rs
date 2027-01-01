pub(super) const CSV: &str = "a,b\n1,2\n3,4\n";

#[cfg(windows)]
pub(super) const WINDOWS_RESERVED_OUTPUT_NAMES: [&str; 31] = [
    "PRN", "AUX", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "COM¹",
    "COM²", "COM³", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9", "LPT¹",
    "LPT²", "LPT³", "prn", "aUx", "CONIN$", "CONOUT$", "conout$",
];
