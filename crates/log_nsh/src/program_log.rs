//! The words of a tab while the file it follows is not there yet.

/// What a tab says while its file is not there yet: "Waiting for ~/app/logs/flutter.log".
pub fn waiting_text(path: &str) -> String {
    format!("Waiting for {path}")
}
