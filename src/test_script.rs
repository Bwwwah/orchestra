//! The stand-in programs the tests write, then run.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes the executable `script` at `path`. Another process does the writing: if this one
/// had the file open, a program started by another test at that moment would inherit it, and
/// Linux would refuse to run the script (« Text file busy »).
pub fn write(path: &Path, script: impl AsRef<[u8]>) {
    let mut sh = Command::new("/bin/sh")
        .args(["-c", "/bin/cat > \"$1\" && /bin/chmod 755 \"$1\"", "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    sh.stdin.take().unwrap().write_all(script.as_ref()).unwrap();
    assert!(sh.wait().unwrap().success(), "{}", path.display());
}
