pub mod game;
pub mod map;
pub mod physics;
pub mod bot;
pub mod car;
pub mod flags;
pub mod rng;
pub mod rules;
pub mod stats;

use wasm_bindgen::prelude::*;

/// Build identifier, used as a wasm smoke test.
#[wasm_bindgen]
pub fn version() -> String {
    "flag-rush 0.1".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_string() {
        assert_eq!(version(), "flag-rush 0.1");
    }
}
