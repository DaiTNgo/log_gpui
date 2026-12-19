//! The words of a tab while the file it follows is not there yet.

use log_nsh::program_log::*;

#[test]
fn waiting_words() {
    assert_eq!(waiting_text("~/app/logs/flutter.log"), "Waiting for ~/app/logs/flutter.log");
}
