//! The tables embedded in the program.

use std::io::Read;

use flate2::read::GzDecoder;

/// Unpacks an embedded table. Tests check that both unpack; were one damaged,
/// it would read as empty instead of stopping the program.
pub(crate) fn unpack(packed: &[u8]) -> String {
    let mut text = String::new();
    match GzDecoder::new(packed).read_to_string(&mut text) {
        Ok(_) => text,
        Err(error) => {
            log::error!("an embedded table cannot be read: {error}");
            String::new()
        }
    }
}
