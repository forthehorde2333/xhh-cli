use xiaoheihe_search::cli::{parse_args, Command};

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn search_missing_query_is_param_error() {
    let e = parse_args(&args(&["search"])).unwrap_err();
    assert_eq!(e.code, 2);
}

#[test]
fn search_bad_type_is_param_error() {
    let e = parse_args(&args(&["search", "q", "--type", "bad"])).unwrap_err();
    assert_eq!(e.code, 2);
    assert!(e.message.contains("--type"));
}

#[test]
fn search_sort_filter_and_time_range_flags() {
    match parse_args(&args(&["search", "q", "--sort-filter", "hot", "--time-range", "week"])).unwrap() {
        Command::Search { sort_filter, time_range, .. } => {
            assert_eq!(sort_filter, "hot");
            assert_eq!(time_range, "week");
        }
        other => panic!("unexpected {:?}", other),
    }
}

#[test]
fn search_sort_filter_missing_value_is_param_error() {
    let e = parse_args(&args(&["search", "q", "--sort-filter"])).unwrap_err();
    assert_eq!(e.code, 2);
    assert!(e.message.contains("--sort-filter"));
}

#[test]
fn search_bad_limit_is_param_error() {
    let e = parse_args(&args(&["search", "q", "--limit", "abc"])).unwrap_err();
    assert_eq!(e.code, 2);
}

#[test]
fn search_defaults() {
    match parse_args(&args(&["search", "艾尔登法环"])).unwrap() {
        Command::Search { q, search_type, limit, offset, sort_filter, time_range, json } => {
            assert_eq!(q, "艾尔登法环");
            assert_eq!(search_type, "link");
            assert_eq!(limit, 20);
            assert_eq!(offset, 0);
            assert_eq!(sort_filter, "");
            assert_eq!(time_range, "");
            assert!(!json);
        }
        other => panic!("unexpected {:?}", other),
    }
}

#[test]
fn comments_defaults_and_sort_new() {
    match parse_args(&args(&["comments", "198769120", "--sort", "new", "--limit", "5"])).unwrap() {
        Command::Comments { link_id, page, limit, sort, json } => {
            assert_eq!(link_id, "198769120");
            assert_eq!(page, 1);
            assert_eq!(limit, 5);
            assert_eq!(sort, "new");
            assert!(!json);
        }
        other => panic!("unexpected {:?}", other),
    }
}

#[test]
fn selftest_and_check_and_help() {
    assert!(matches!(parse_args(&args(&["--selftest"])).unwrap(), Command::Selftest));
    assert!(matches!(parse_args(&args(&["check"])).unwrap(), Command::Check));
    assert!(matches!(parse_args(&args(&[])).unwrap(), Command::Help));
    assert!(matches!(parse_args(&args(&["--help"])).unwrap(), Command::Help));
}

#[test]
fn unknown_command_is_param_error() {
    let e = parse_args(&args(&["nope"])).unwrap_err();
    assert_eq!(e.code, 2);
}