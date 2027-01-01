//! docs/design/COMPATIBILITY.md lists the functions that are not done. It has to say what the code does.

/// Native-only: it compares a document with a list in the source, and nothing of that depends on the machine.
#[test]
fn dc_wzvrp_the_policy_lists_every_function_that_is_not_done() {
    use calc_catalogue::{Implementation, unheld::UNHELD_ENTRIES};
    let policy = include_str!("../../../docs/design/COMPATIBILITY.md");
    let part = policy.split("### Not done").nth(1).and_then(|rest| rest.split("### Decisions").next()).expect("the list");
    let mut listed: Vec<&str> = part.lines().filter(|line| line.starts_with("| ") && !line.starts_with("| Function"))
        .flat_map(|line| line.split('|').nth(1).unwrap().split(',')).map(str::trim).collect();
    let mut missing: Vec<&str> = UNHELD_ENTRIES.iter()
        .filter(|entry| matches!(entry.implementation, Implementation::Deferred { .. } | Implementation::NotHeld { .. }))
        .map(|entry| entry.spelling).collect();
    // For people only what Excel itself has in a cell.
    let guide = include_str!("../../../docs/user/compatibility.md");
    assert!(missing.iter().all(|name| guide.contains(name)), "{missing:?}");
    listed.sort_unstable();
    missing.sort_unstable();
    assert_eq!(listed, missing);
}
