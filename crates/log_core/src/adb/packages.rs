//! The apps installed on a device and their uids, for the App field and for
//! reading one app's Logcat by uid.

use super::shell::run;
use super::wire::{AdbError, AdbServer};

/// `package:<name> uid:<uid>` lines (`cmd package list packages -U`); the uid
/// is `None` when the list was asked without `-U`.
pub fn parse_packages(text: &str) -> Vec<(String, Option<u32>)> {
    text.lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix("package:")?;
            let mut parts = rest.split_whitespace();
            let name = parts.next()?.to_string();
            let uid = parts.find_map(|p| p.strip_prefix("uid:")).and_then(|u| u.split(',').next()?.parse().ok());
            Some((name, uid))
        })
        .collect()
}

/// `package:<name> uid:<uid>[,<uid>…]` lines, every uid of each name; a name
/// that comes again (`--user all` lists a package once per user) gets the
/// uids of each line. Names in order of first appearance, uids sorted.
pub fn parse_package_uids(text: &str) -> Vec<(String, Vec<u32>)> {
    let mut out: Vec<(String, Vec<u32>)> = Vec::new();
    for l in text.lines() {
        let Some(rest) = l.trim().strip_prefix("package:") else { continue };
        let mut parts = rest.split_whitespace();
        let Some(name) = parts.next() else { continue };
        let uids: Vec<u32> =
            parts.find_map(|p| p.strip_prefix("uid:")).map(|u| u.split(',').filter_map(|n| n.trim().parse().ok()).collect()).unwrap_or_default();
        match out.iter_mut().find(|(n, _)| n == name) {
            Some((_, have)) => have.extend(uids),
            None => out.push((name.to_string(), uids)),
        }
    }
    for (_, uids) in &mut out {
        uids.sort_unstable();
        uids.dedup();
    }
    out
}

/// The uid of exactly `package` (the list also matches longer names that
/// start with it).
pub fn uid_of(text: &str, package: &str) -> Option<u32> {
    parse_packages(text).into_iter().find(|(n, _)| n == package).and_then(|(_, u)| u)
}

/// Package names for the App field: third-party apps first (sorted), then
/// the others (sorted).
pub async fn installed(server: &AdbServer, serial: &str, v2: bool) -> Result<Vec<String>, AdbError> {
    let third = run(server, serial, "cmd package list packages -3 || pm list packages -3", v2).await?;
    let all = run(server, serial, "cmd package list packages || pm list packages", v2).await?;
    let mut first: Vec<String> = parse_packages(&third.stdout_text()).into_iter().map(|p| p.0).collect();
    first.sort();
    let mut rest: Vec<String> =
        parse_packages(&all.stdout_text()).into_iter().map(|p| p.0).filter(|n| !first.contains(n)).collect();
    rest.sort();
    first.extend(rest);
    Ok(first)
}

/// The uid of `package` on the device; `Ok(None)` when it is not installed.
pub async fn uid(server: &AdbServer, serial: &str, package: &str, v2: bool) -> Result<Option<u32>, AdbError> {
    let quoted = crate::remote::shell_quote(package);
    let out = run(server, serial, &format!("cmd package list packages -U {quoted} || pm list packages -U {quoted}"), v2).await?;
    Ok(uid_of(&out.stdout_text(), package))
}

/// Every uid of each of `packages` on the device, for all its users, in the
/// order of `packages` (an empty list: not installed anywhere). Asks `cmd
/// package list packages -U --user all` (then `pm`, then without `--user
/// all` for the Androids that lack it) until each package has a uid.
pub async fn uids_all_users(
    server: &AdbServer,
    serial: &str,
    v2: bool,
    packages: &[String],
) -> Result<Vec<(String, Vec<u32>)>, AdbError> {
    let mut found: Vec<(String, Vec<u32>)> = packages.iter().map(|p| (p.clone(), Vec::new())).collect();
    for command in [
        "cmd package list packages -U --user all || pm list packages -U --user all",
        "cmd package list packages -U || pm list packages -U",
    ] {
        let out = run(server, serial, command, v2).await?;
        merge_uids(&mut found, &parse_package_uids(&out.stdout_text()));
        if found.iter().all(|(_, uids)| !uids.is_empty()) {
            break;
        }
    }
    Ok(found)
}

/// Add to `found` the uids that `listed` has for the same exact names.
fn merge_uids(found: &mut [(String, Vec<u32>)], listed: &[(String, Vec<u32>)]) {
    for (name, uids) in found.iter_mut() {
        for (listed_name, listed_uids) in listed {
            if listed_name == name {
                uids.extend(listed_uids.iter().copied());
            }
        }
        uids.sort_unstable();
        uids.dedup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_name_wins() {
        let text = "package:com.android.settings uid:1000\npackage:com.android.settings.auto_generated_rro_product__ uid:10048\n";
        assert_eq!(uid_of(text, "com.android.settings"), Some(1000));
        assert_eq!(uid_of(text, "com.android"), None);
        assert_eq!(parse_packages("package:a.b\n"), vec![("a.b".to_string(), None)]);
    }

    #[test]
    fn shared_uid_lists_take_the_first() {
        assert_eq!(uid_of("package:x.y uid:10123,10124\n", "x.y"), Some(10123));
    }

    #[test]
    fn every_users_uid_of_a_package_is_collected() {
        let text = "package:a.b uid:10145\npackage:a.b.c uid:10200\npackage:a.b uid:1010145\npackage:x.y uid:10123,10124\npackage:no.uid\n";
        let all = parse_package_uids(text);
        assert_eq!(
            all,
            vec![
                ("a.b".to_string(), vec![10145, 1010145]),
                ("a.b.c".to_string(), vec![10200]),
                ("x.y".to_string(), vec![10123, 10124]),
                ("no.uid".to_string(), vec![]),
            ]
        );
        let mut found = vec![("a.b".to_string(), vec![]), ("gone".to_string(), vec![])];
        merge_uids(&mut found, &all);
        assert_eq!(found, vec![("a.b".to_string(), vec![10145, 1010145]), ("gone".to_string(), vec![])]);
    }
}
