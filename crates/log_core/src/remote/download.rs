//! Downloading Remote Files to a folder over SFTP.

use std::collections::HashSet;

/// The names the downloaded files get, one per `(server name, remote path)`.
/// A file keeps the name it has on the Server; when two share a name, or the
/// folder already has one, the Server's name goes in front: `web1-app.log`.
pub fn download_names(files: &[(String, String)], existing: &HashSet<String>) -> Vec<String> {
    let base = |path: &str| path.rsplit('/').next().unwrap_or(path).to_string();
    let bases: Vec<String> = files.iter().map(|(_, p)| base(p)).collect();
    let mut used: HashSet<String> = existing.clone();
    files
        .iter()
        .zip(&bases)
        .map(|((server, _), name)| {
            let clashes = bases.iter().filter(|b| *b == name).count() > 1 || existing.contains(name);
            let mut candidate = if clashes { format!("{server}-{name}") } else { name.clone() };
            let mut n = 2;
            while used.contains(&candidate) {
                candidate = format!("{server}-{name}-{n}");
                n += 1;
            }
            used.insert(candidate.clone());
            candidate
        })
        .collect()
}
