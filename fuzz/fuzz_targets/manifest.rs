#![no_main]

use libfuzzer_sys::fuzz_target;
use patch_engine_core::Manifest;

fuzz_target!(|data: &[u8]| {
    if let Ok(manifest) = serde_json::from_slice::<Manifest>(data) {
        let _ = manifest.validate();
        let _ = manifest.to_bytes();
    }
});
