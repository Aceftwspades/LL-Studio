//! Fuzzes the exact decimal parser: it must never panic, and every accepted
//! value must survive a Display → parse round trip.
#![no_main]

use libfuzzer_sys::fuzz_target;
use ll_model::units::Um;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(um) = Um::parse_mm(text) {
            let shown = um.to_string();
            let back = Um::parse_mm(shown.trim_end_matches(" mm")).expect("display output parses");
            assert_eq!(back, um);
        }
    }
});
