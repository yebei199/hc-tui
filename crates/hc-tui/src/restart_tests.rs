use super::*;
use std::cell::RefCell;
use std::path::PathBuf;

#[test]
fn exec_gets_the_installed_path_and_the_original_arguments() {
    let seen = RefCell::new(None);
    let error = restart_with(
        Path::new("/home/user/bin/hc-tui"),
        ["--session", "host-a"].map(OsString::from),
        |program, argv| {
            *seen.borrow_mut() = Some((program.to_path_buf(), argv));
            io::Error::other("exec refused")
        },
    );
    assert_eq!(error.to_string(), "exec refused");
    assert_eq!(
        seen.into_inner(),
        Some((
            PathBuf::from("/home/user/bin/hc-tui"),
            vec![OsString::from("--session"), OsString::from("host-a")],
        ))
    );
}

#[test]
fn a_restart_is_known_to_the_process_it_becomes_and_to_no_other() {
    let command = restart_command(Path::new("/opt/hc-tui"), Vec::new());
    let env: Env = command
        .get_envs()
        .filter_map(|(key, value)| Some((key.to_owned(), value?.to_owned())))
        .collect();
    let own = std::process::id();
    assert!(is_restart(&env, own));
    // A child of this process inherits the variable.
    assert!(!is_restart(&env, own.wrapping_add(1)));
    assert!(!is_restart(&Env::default(), own));
}
