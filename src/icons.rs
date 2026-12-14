// SPDX-License-Identifier: MIT
//
// Vendor marks, embedded in the binary. Looked up by the `brand` slug from
// `ai-usagebar usage --json`; sources and licences are in
// resources/vendors/README.md.

macro_rules! vendor_icons {
    ($($brand:literal),* $(,)?) => {
        /// Every brand with a mark, for the test below.
        #[cfg(test)]
        const BRANDS: &[&str] = &[$($brand),*];

        /// The SVG for a vendor's `brand` slug, if there is one.
        pub fn vendor_icon(brand: &str) -> Option<&'static [u8]> {
            match brand {
                $($brand => Some(include_bytes!(concat!(
                    "../resources/vendors/", $brand, "-symbolic.svg"
                ))),)*
                _ => None,
            }
        }
    };
}

vendor_icons!(
    "anthropic",
    "anthropic_api",
    "antigravity",
    "copilot",
    "cursor",
    "deepseek",
    "grok",
    "grokbot",
    "kilo",
    "kimi",
    "kiro",
    "minimax",
    "moonshot",
    "nous",
    "novita",
    "openai",
    "opencode-go",
    "openrouter",
    "supergrok",
    "zai",
);

#[cfg(test)]
mod tests {
    use super::*;

    /// A file dropped into resources/vendors without a line above would never
    /// be shown; fail the build's tests instead.
    #[test]
    fn every_icon_file_is_listed() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/resources/vendors");
        let mut files: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| {
                let name = e.unwrap().file_name().into_string().unwrap();
                name.strip_suffix("-symbolic.svg").map(str::to_string)
            })
            .collect();
        files.sort();
        let mut listed: Vec<String> = BRANDS.iter().map(ToString::to_string).collect();
        listed.sort();
        assert_eq!(files, listed);
        assert!(vendor_icon("anthropic").is_some());
        assert!(vendor_icon("nope").is_none());
    }
}
