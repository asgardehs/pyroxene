//! The licences of everything Pyroxene is built from: its crates, and the fonts and icons it carries.
//! `scripts/make-notices.py` makes the page, and has to run again whenever Cargo.lock changes.

/// The page About opens (`Cmd::ThirdPartyLicences`).
pub(crate) const PAGE: &str = include_str!("../assets/notices/third-party.html");

#[cfg(test)]
mod tests {
    use super::PAGE;

    /// The crates in Cargo.lock as one number, worked out as `lock_hash` in the script does (FNV-1a).
    /// Pyroxene itself is left out, so a new version of it alone doesn't need a new page.
    fn lock_hash(lock: &str) -> String {
        let lock: toml::Table = lock.parse().unwrap();
        let mut crates: Vec<String> = lock["package"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| (p["name"].as_str().unwrap(), p["version"].as_str().unwrap()))
            .filter(|(name, _)| *name != "pyroxene")
            .map(|(name, version)| format!("{name} {version}\n"))
            .collect();
        crates.sort();
        let hash = crates.concat().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        format!("{hash:016x}")
    }

    #[test]
    fn the_page_is_for_the_crates_in_cargo_lock() {
        let made_for = PAGE.split_once("name=\"cargo-lock\" content=\"").unwrap().1.split_once('"').unwrap().0;
        let now = lock_hash(include_str!("../Cargo.lock"));
        assert_eq!(made_for, now, "Cargo.lock changed: run scripts/make-notices.py");
    }

    /// What cargo-about leaves out, and the script adds.
    #[test]
    fn the_page_has_the_fonts_and_icons_too() {
        for wanted in [
            "<summary>Font Awesome Free</summary>",
            "<summary>Material Icon Theme</summary>",
            "<summary>Lucide</summary>",
            "<summary>Rust standard library</summary>",
            "The Libertinus Project Authors",
            "Bitstream Vera",
            "Ubuntu Font Licence".to_uppercase().as_str(),
            "Mozilla Public License",
        ] {
            assert!(PAGE.contains(wanted), "{wanted:?} isn't on the page");
        }
    }
}
