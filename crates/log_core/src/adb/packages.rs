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
}
