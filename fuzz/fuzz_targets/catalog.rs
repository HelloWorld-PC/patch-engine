#![no_main]

use libfuzzer_sys::fuzz_target;
use patch_engine_core::App;

fuzz_target!(|data: &[u8]| {
    if let Ok(text) = std::str::from_utf8(data) {
        if let Ok(app) = toml::from_str::<App>(text) {
            let _ = app.validate();
        }
    }
});
