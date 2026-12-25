//! The program itself, never with anything it could install.

use std::{env, fs, path::Path, process::Command};

const PROGRAM: &str = env!("CARGO_BIN_EXE_Veluna-Setup");

fn code(program: &Path, flag: &str) -> Option<i32> {
    Command::new(program).arg(flag).status().ok()?.code()
}

#[test]
fn without_a_zip_it_installs_nothing_and_says_so() {
    for flag in ["/S", "/s", "/tekshir"] {
        assert_eq!(code(Path::new(PROGRAM), flag), Some(2), "{flag}");
    }
}

#[test]
fn a_zip_that_is_not_one_fails_the_check() -> std::io::Result<()> {
    let mut program = fs::read(PROGRAM)?;
    program.extend(b"nonsense");
    program.extend(b"VELUNAZ1");
    program.extend(8u64.to_le_bytes());
    let copy = env::temp_dir().join(format!("Veluna-sinov-{}.exe", std::process::id()));
    fs::write(&copy, program)?;
    let code = code(&copy, "/tekshir");
    fs::remove_file(&copy)?;
    assert_eq!(code, Some(1));
    Ok(())
}
