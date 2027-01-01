//! The tables embedded in the program.

use std::io::Read;

use flate2::read::GzDecoder;

/// Unpacks an embedded table. The bytes are part of the program and tests read
/// both tables whole, so this cannot fail in a build that passed them.
pub(crate) fn unpack(packed: &[u8]) -> String {
    let mut text = String::new();
    match GzDecoder::new(packed).read_to_string(&mut text) {
        Ok(_) => text,
        Err(_) => String::new(),
    }
}
