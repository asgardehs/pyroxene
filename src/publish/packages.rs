//! Typst packages (`#import "@preview/..."`): where they are on this computer, and downloading the
//! ones that aren't (FEATURES.md 2d).
//!
//! They're kept in the folders the `typst` program and Tinymist use, so a package downloaded by any
//! of them works in all of them. Nothing is downloaded unasked: the preview compiles while someone
//! types, and a note can come from anywhere, so a missing package waits for a click. Only
//! Typst's own collection is ever asked, and only for the name and version.
//!
//! typst-kit does the unpacking and storing. Its own downloader needs OpenSSL, so `Web` is ours.

use std::any::Any;
use std::collections::HashMap;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use typst::diag::PackageError;
use typst::syntax::package::PackageSpec;
use typst_kit::downloader::Downloader;
use typst_kit::files::FsRoot;
use typst_kit::packages::{FsPackages, UniversePackages};

/// A folder of packages, and the one namespace it serves (None: all).
pub type Folder = (PathBuf, Option<&'static str>);

/// Typst's package collection, and the folder its packages are kept in.
#[derive(Clone)]
pub struct Server {
    /// Shared, because it keeps the list of packages once it has read it.
    packages: Arc<UniversePackages>,
    keep: PathBuf,
}

impl Server {
    /// The real one, `packages.typst.org`. Making this doesn't connect to it. None on a computer with no
    /// cache folder to keep packages in.
    pub fn typst() -> Option<Self> {
        Some(Self::with(Web, cache_folder()?))
    }

    pub fn with(downloader: impl Downloader, keep: PathBuf) -> Self {
        Self { packages: Arc::new(UniversePackages::new(downloader)), keep }
    }
}

/// Where the `typst` program keeps the packages it downloads.
fn cache_folder() -> Option<PathBuf> {
    Some(dirs::cache_dir()?.join("typst").join("packages"))
}

/// The folders the `typst` program reads packages from, in its order: local packages in the data
/// folder (any namespace), then the downloaded ones in the cache folder (`@preview` only).
fn folders() -> Vec<Folder> {
    let mut out = Vec::new();
    if let Some(d) = dirs::data_dir() {
        out.push((d.join("typst").join("packages"), None));
    }
    if let Some(c) = cache_folder() {
        out.push((c, Some(UniversePackages::NAMESPACE)));
    }
    out
}

/// Why a package isn't there, and whether a download could change that.
struct Failure {
    message: String,
    again: bool,
}

/// Where one document's packages come from.
pub struct Packages {
    folders: Vec<Folder>,
    /// Set while the packages that aren't here may be downloaded.
    server: Option<Server>,
    /// What went wrong with each package that isn't here. Kept between compiles, so that the reason a
    /// download failed stays in view while someone types, and so that one compile asks only once.
    failed: Mutex<HashMap<PackageSpec, Failure>>,
}

impl Packages {
    /// The packages on this computer, with no downloading.
    pub fn new() -> Self {
        Self::in_folders(folders())
    }

    pub fn in_folders(folders: Vec<Folder>) -> Self {
        Self { folders, server: None, failed: Mutex::default() }
    }

    /// Sets whether the next compile may download what's missing. Allowing it tries again what failed
    /// before.
    pub fn download_from(&mut self, server: Option<Server>) {
        if let Some(s) = &server {
            self.failed.get_mut().expect("no panic holds it").clear();
            if !self.folders.iter().any(|(dir, _)| *dir == s.keep) {
                self.folders.push((s.keep.clone(), Some(UniversePackages::NAMESPACE)));
            }
        }
        self.server = server;
    }

    /// The package's folder, downloaded first if that's allowed and needed, or why there isn't one.
    pub fn obtain(&self, spec: &PackageSpec) -> Result<FsRoot, String> {
        let mut failed = self.failed.lock().expect("no panic holds it");
        if let Some(root) = self.find(spec) {
            failed.remove(spec);
            return Ok(root);
        }
        if let (Some(server), false) = (&self.server, failed.contains_key(spec)) {
            match self.download(server, spec) {
                Ok(root) => return Ok(root),
                Err(f) => {
                    failed.insert(spec.clone(), f);
                }
            }
        }
        Err(failed.entry(spec.clone()).or_insert_with(|| self.missing(spec)).message.clone())
    }

    /// Whether one of these messages is about a package that a download could bring.
    pub fn wanted_by(&self, problems: &[String]) -> bool {
        let failed = self.failed.lock().expect("no panic holds it");
        failed.values().any(|f| f.again && problems.contains(&f.message))
    }

    /// Whether `message` is one of ours, saying why a package isn't there.
    pub fn explains(&self, message: &str) -> bool {
        self.failed.lock().expect("no panic holds it").values().any(|f| f.message == message)
    }

    fn find(&self, spec: &PackageSpec) -> Option<FsRoot> {
        let serves = |only: &Option<&str>| only.is_none_or(|n| n == spec.namespace.as_str());
        self.folders.iter().filter(|(_, only)| serves(only)).find_map(|(dir, _)| FsPackages::new(dir).obtain(spec))
    }

    fn missing(&self, spec: &PackageSpec) -> Failure {
        let again = spec.namespace == UniversePackages::NAMESPACE;
        let mut message = format!("{spec} isn't on this computer.");
        if let (false, Some((dir, _))) = (again, self.folders.iter().find(|(_, only)| only.is_none())) {
            let place = dir.join(spec.namespace.as_str()).join(spec.name.as_str()).join(spec.version.to_string());
            message.push_str(&format!(" Only @preview packages can be downloaded. This one belongs in {}.", place.display()));
        }
        Failure { message, again }
    }

    fn download(&self, server: &Server, spec: &PackageSpec) -> Result<FsRoot, Failure> {
        if spec.namespace != UniversePackages::NAMESPACE {
            return Err(self.missing(spec));
        }
        let fail = |message: String| Failure { message, again: true };
        let dir = &server.keep;
        let unpack = |to: &std::path::Path| {
            let mut archive = server.packages.package(spec)?;
            archive.unpack(to).map_err(|e| PackageError::MalformedArchive(Some(e.to_string().into())))
        };
        let why = |e: Option<_>| e.map(|e: typst::ecow::EcoString| format!("\n({e})")).unwrap_or_default();
        FsPackages::new(dir).store(spec, unpack).map_err(|e| match e {
            PackageError::NotFound(_) => {
                Failure { message: format!("There's no Typst package called {spec}. Check its name."), again: false }
            }
            PackageError::VersionNotFound(_, newest) => Failure {
                message: format!("{spec} doesn't exist. The newest version of {} is {newest}.", spec.name),
                again: false,
            },
            PackageError::NetworkFailed(e) => fail(format!(
                "{spec} isn't on this computer, and it couldn't be downloaded. Check that you're online, then try again.{}",
                why(e)
            )),
            PackageError::MalformedArchive(e) => {
                fail(format!("{spec} was downloaded, but it couldn't be unpacked. Try again.{}", why(e)))
            }
            PackageError::Other(e) => fail(format!("{spec} couldn't be saved in {}.{}", dir.display(), why(e))),
        })?;
        self.find(spec).ok_or_else(|| fail(format!("{spec} was downloaded, but it isn't in {}.", dir.display())))
    }
}

/// The real server.
struct Web;

impl Downloader for Web {
    fn stream(&self, _: &dyn Any, url: &str) -> io::Result<(Option<usize>, Box<dyn Read>)> {
        let response = crate::web::agent(10).get(url).call().map_err(|e| match e {
            // typst-kit takes this to mean that there's no such package
            ureq::Error::StatusCode(404) => io::Error::new(io::ErrorKind::NotFound, e),
            e => io::Error::other(e),
        })?;
        let size = response.body().content_length().and_then(|n| n.try_into().ok());
        Ok((size, Box::new(response.into_body().into_reader())))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::publish::export::tests::temp_folder;
    use std::path::Path;
    use std::str::FromStr;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// A package collection in memory, which counts what it's asked for and can be offline.
    #[derive(Default)]
    pub(crate) struct Shelf {
        files: Mutex<HashMap<String, Vec<u8>>>,
        pub(crate) asked: AtomicUsize,
        pub(crate) offline: AtomicBool,
    }

    impl Shelf {
        /// Adds `@preview/<name>:0.1.0`, whose only file is `lib.typ`.
        pub(crate) fn package(&self, name: &str, lib: &str) {
            let toml = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nentrypoint = \"lib.typ\"\n");
            let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
            for (file, text) in [("typst.toml", toml.as_str()), ("lib.typ", lib)] {
                let mut header = tar::Header::new_gnu();
                header.set_size(text.len() as u64);
                header.set_mode(0o644);
                tar.append_data(&mut header, file, text.as_bytes()).unwrap();
            }
            self.file(&format!("{name}-0.1.0.tar.gz"), tar.into_inner().unwrap().finish().unwrap());
        }

        fn file(&self, name: &str, bytes: Vec<u8>) {
            self.files.lock().unwrap().insert(format!("https://packages.typst.org/preview/{name}"), bytes);
        }
    }

    /// The trait is typst-kit's, so it can't be given to `Arc<Shelf>` itself.
    struct Fetch(Arc<Shelf>);

    impl Downloader for Fetch {
        fn stream(&self, _: &dyn Any, url: &str) -> io::Result<(Option<usize>, Box<dyn Read>)> {
            self.0.asked.fetch_add(1, Ordering::SeqCst);
            if self.0.offline.load(Ordering::SeqCst) {
                return Err(io::Error::other("no such host"));
            }
            let bytes = self.0.files.lock().unwrap().get(url).cloned().ok_or(io::ErrorKind::NotFound)?;
            Ok((Some(bytes.len()), Box::new(io::Cursor::new(bytes))))
        }
    }

    pub(crate) fn server(shelf: &Arc<Shelf>, keep: &Path) -> Server {
        Server::with(Fetch(shelf.clone()), keep.to_path_buf())
    }

    fn spec(s: &str) -> PackageSpec {
        PackageSpec::from_str(s).unwrap()
    }

    fn why(p: &Packages, s: &str) -> String {
        p.obtain(&spec(s)).expect_err("not here")
    }

    /// Nothing is asked of the server until that's allowed, and a downloaded package is there afterwards.
    #[test]
    fn a_package_is_downloaded_once_and_kept() {
        let dir = temp_folder("packages-kept");
        let shelf = Arc::new(Shelf::default());
        shelf.package("pyx", "#let a = 1");
        let mut p = Packages::in_folders(Vec::new());
        let message = why(&p, "@preview/pyx:0.1.0");
        assert_eq!(message, "@preview/pyx:0.1.0 isn't on this computer.");
        assert!(p.wanted_by(&[message]));
        assert_eq!(shelf.asked.load(Ordering::SeqCst), 0);

        p.download_from(Some(server(&shelf, &dir)));
        assert!(p.obtain(&spec("@preview/pyx:0.1.0")).is_ok());
        assert_eq!(std::fs::read_to_string(dir.join("preview/pyx/0.1.0/lib.typ")).unwrap(), "#let a = 1");
        p.download_from(None);
        assert!(p.obtain(&spec("@preview/pyx:0.1.0")).is_ok(), "it stays");
        assert_eq!(shelf.asked.load(Ordering::SeqCst), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Offline, the message says so and names the package. It stays until someone tries again, and one
    /// compile that needs the package in several places waits for the server only once.
    #[test]
    fn being_offline_is_said_and_tried_again() {
        let dir = temp_folder("packages-offline");
        let shelf = Arc::new(Shelf::default());
        shelf.package("pyx", "");
        shelf.offline.store(true, Ordering::SeqCst);
        let mut p = Packages::in_folders(Vec::new());
        why(&p, "@preview/pyx:0.1.0");
        p.download_from(Some(server(&shelf, &dir)));
        let message = why(&p, "@preview/pyx:0.1.0");
        assert!(message.starts_with("@preview/pyx:0.1.0 isn't on this computer, and it couldn't be downloaded."), "{message}");
        assert!(message.contains("online") && message.contains("no such host"), "{message}");
        assert_eq!(why(&p, "@preview/pyx:0.1.0"), message);
        assert_eq!(shelf.asked.load(Ordering::SeqCst), 1);
        p.download_from(None);
        assert_eq!(why(&p, "@preview/pyx:0.1.0"), message, "the reason stays while someone types");
        assert!(p.wanted_by(&[message]));

        shelf.offline.store(false, Ordering::SeqCst);
        p.download_from(Some(server(&shelf, &dir)));
        assert!(p.obtain(&spec("@preview/pyx:0.1.0")).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A download can't help with a name or version that doesn't exist.
    #[test]
    fn a_wrong_name_or_version_says_so() {
        let dir = temp_folder("packages-wrong");
        let shelf = Arc::new(Shelf::default());
        shelf.file("index.json", br#"[{"name": "pyx", "version": "0.1.0"}, {"name": "pyx", "version": "0.3.0"}]"#.to_vec());
        let mut p = Packages::in_folders(Vec::new());
        p.download_from(Some(server(&shelf, &dir)));
        let name = why(&p, "@preview/pxy:0.1.0");
        assert_eq!(name, "There's no Typst package called @preview/pxy:0.1.0. Check its name.");
        let version = why(&p, "@preview/pyx:0.9.0");
        assert_eq!(version, "@preview/pyx:0.9.0 doesn't exist. The newest version of pyx is 0.3.0.");
        assert!(!p.wanted_by(&[name, version]));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Only Typst's own collection can be downloaded: the server isn't told the names of local packages.
    #[test]
    fn a_local_package_is_never_asked_for() {
        let dir = temp_folder("packages-local");
        let shelf = Arc::new(Shelf::default());
        let mut p = Packages::in_folders(vec![(dir.join("data"), None)]);
        p.download_from(Some(server(&shelf, &dir.join("cache"))));
        let message = why(&p, "@local/ours:1.0.0");
        assert!(message.contains(&dir.join("data").join("local").join("ours").join("1.0.0").display().to_string()), "{message}");
        assert!(!p.wanted_by(&[message]));
        assert_eq!(shelf.asked.load(Ordering::SeqCst), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A download that breaks off leaves nothing that looks like the package.
    #[test]
    fn a_broken_download_leaves_no_package() {
        let dir = temp_folder("packages-broken");
        let shelf = Arc::new(Shelf::default());
        shelf.file("pyx-0.1.0.tar.gz", b"not an archive".to_vec());
        let mut p = Packages::in_folders(Vec::new());
        p.download_from(Some(server(&shelf, &dir)));
        let message = why(&p, "@preview/pyx:0.1.0");
        assert!(message.contains("couldn't be unpacked"), "{message}");
        assert_eq!(std::fs::read_dir(dir.join("preview/pyx")).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The real server, over the network, so it only runs by name:
    /// `cargo test the_real_server_sends_a_package -- --ignored`.
    #[test]
    #[ignore = "uses the network"]
    fn the_real_server_sends_a_package() {
        let dir = temp_folder("packages-real");
        let mut p = Packages::in_folders(Vec::new());
        p.download_from(Some(Server::with(Web, dir.clone())));
        if let Err(e) = p.obtain(&spec("@preview/oxifmt:1.0.0")) {
            panic!("{e}");
        }
        assert!(dir.join("preview/oxifmt/1.0.0/typst.toml").is_file());
        assert!(why(&p, "@preview/oxifmt:99.0.0").contains("The newest version of oxifmt is"));
        assert!(why(&p, "@preview/no-such-package-here:1.0.0").contains("There's no Typst package"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
