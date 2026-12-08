//! Version information for Clipper2
//!
//! Direct port from clipper.version.h

/// The version of the upstream C++ Clipper2 library this crate ports.
///
/// This is not the crate version: crate versions follow semver for the Rust API
/// (crate 2.0 ports C++ 3.0.0). Use `env!("CARGO_PKG_VERSION")` for the crate version.
pub const CLIPPER2_VERSION: &str = "3.0.0";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_string() {
        assert_eq!(CLIPPER2_VERSION, "3.0.0");
        // Version string is non-empty by definition - no need to test
    }

    #[test]
    fn test_version_format() {
        // Verify it follows semantic versioning pattern
        let parts: Vec<&str> = CLIPPER2_VERSION.split('.').collect();
        assert_eq!(parts.len(), 3);

        // Each part should be numeric
        for part in parts {
            assert!(
                part.parse::<u32>().is_ok(),
                "Version part {} should be numeric",
                part
            );
        }
    }
}
