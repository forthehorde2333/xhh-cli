use xhh_cli::store::resolve_output_dir;
use std::path::Path;

#[test]
fn output_dir_env_override_wins_and_trims() {
    let d = resolve_output_dir(Some("E:/my-xhh-out".into()), Some("C:/custom-home".into()), Path::new("C:/custom-home"), Path::new("D:/"));
    assert_eq!(d, std::path::PathBuf::from("E:/my-xhh-out"));
}

#[test]
fn explicit_xhh_home_keeps_output_inside_home() {
    let d = resolve_output_dir(None, Some("C:/custom-home".into()), Path::new("C:/custom-home"), Path::new("D:/"));
    assert_eq!(d, std::path::PathBuf::from("C:/custom-home"));
}

#[test]
fn default_normal_run_uses_d_drive_if_exists() {
    let d = resolve_output_dir(None, None, Path::new("C:/Users/u/.xhh-cli"), Path::new("D:/"));
    assert_eq!(d, std::path::PathBuf::from("D:/Atlas/output/xhh-cli"));
}