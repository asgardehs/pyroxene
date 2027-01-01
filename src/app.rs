//! The main window: menus, toolbar, sidebar, tabs, editor, preview and status bar.

use crate::folder::FolderBrowser;
use crate::git;
use crate::markup::MarkupAction;
use crate::preview::Block;
use crate::settings::Settings;
use egui::text::{CCursor, CCursorRange, LayoutJob};
use egui::{Context, Event, Id, Key};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Instant;

pub struct Doc {
    pub path: Option<PathBuf>,
    pub title: String,
    pub text: String,
    pub dirty: bool,
    pub id: u64,
    pub crlf: bool,
    /// Set if the file isn't UTF-8. Pyroxene writes only UTF-8, so saving asks first.
    pub not_utf8: Option<NotUtf8>,
    /// The file as it was on disk when this tab last read or wrote it.
    /// If the file no longer matches, another program (or a Git pull) has changed it.
    pub disk: Option<DiskStamp>,
    /// A note's preview shows its pages in its Typst template, not the Markdown preview. Only for
    /// this session: it isn't saved with the open tabs.
    pub pages: bool,
}

/// Why a text file isn't UTF-8.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NotUtf8 {
    /// It's in another encoding, as old programs write it
    Other(&'static encoding_rs::Encoding),
    /// It's UTF-8 with some bytes in it that aren't, which are shown as `\u{fffd}`
    Damaged,
}

impl NotUtf8 {
    pub fn name(self) -> &'static str {
        match self {
            NotUtf8::Other(e) if e == encoding_rs::WINDOWS_1252 => "Windows-1252",
            NotUtf8::Other(_) => "UTF-16",
            NotUtf8::Damaged => "Damaged UTF-8",
        }
    }
}

/// A file's modified time and size, used to notice when it changes on disk.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DiskStamp {
    pub modified: std::time::SystemTime,
    pub len: u64,
}

impl DiskStamp {
    pub fn of(p: &std::path::Path) -> Option<Self> {
        let m = std::fs::metadata(p).ok()?;
        Some(DiskStamp { modified: m.modified().ok()?, len: m.len() })
    }
}

/// The path from the root, so it means the same file from any folder and one file has one path.
/// `..` is followed the way the system does (through a linked folder it isn't the folder above in the
/// text); without one, links in the path are left as they are.
pub(crate) fn full_path(p: &std::path::Path) -> PathBuf {
    let full = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    if !full.components().any(|c| c == std::path::Component::ParentDir) {
        return full;
    }
    match (full.parent(), full.file_name()) {
        // only the folder, so a linked file keeps its own name
        (Some(dir), Some(name)) => dir.canonicalize().map(|d| d.join(name)),
        _ => full.canonicalize(),
    }
    .unwrap_or(full)
}

/// Reads a text file the way Pyroxene opens it: a UTF-8 BOM is dropped. Also says if the file isn't UTF-8, because
/// writing the text back would then change more than what was edited. A file that isn't text is an error.
pub(crate) fn read_text(p: &std::path::Path) -> std::io::Result<(String, Option<NotUtf8>)> {
    let not_text = || std::io::Error::new(std::io::ErrorKind::InvalidData, "it isn't a text file, so it needs its own program");
    decode(&std::fs::read(p)?).ok_or_else(not_text)
}

fn decode(bytes: &[u8]) -> Option<(String, Option<NotUtf8>)> {
    // a PDF can be all text, but it says where each part is in bytes, so no change to it is safe
    if bytes.starts_with(b"%PDF-") {
        return None;
    }
    // Windows' Notepad and PowerShell wrote UTF-16 for years, always with a BOM
    if let Some((utf16, _)) = encoding_rs::Encoding::for_bom(bytes).filter(|(e, _)| *e != encoding_rs::UTF_8) {
        let (text, _, wrong) = utf16.decode(bytes);
        return (!wrong).then(|| (text.into_owned(), Some(NotUtf8::Other(utf16))));
    }
    let bytes = bytes.strip_prefix(BOM).unwrap_or(bytes);
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Some((text.to_string(), None));
    }
    if bytes.iter().any(|b| *b < b' ' && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0c | 0x1b)) {
        return None;
    }
    // Letters such as é are hardly ever right in UTF-8 by accident. So if most are, it's UTF-8 with a mistake
    // in it, and read as anything else every one of them would be wrong.
    let (mut right, mut wrong) = (0, 0);
    for part in bytes.utf8_chunks() {
        right += part.valid().chars().filter(|c| !c.is_ascii()).count();
        wrong += usize::from(!part.invalid().is_empty());
    }
    if right >= wrong {
        return Some((String::from_utf8_lossy(bytes).into_owned(), Some(NotUtf8::Damaged)));
    }
    // Windows-1252 has a character for every byte, and Latin-1's letters are the same in it
    let (text, _) = encoding_rs::WINDOWS_1252.decode_without_bom_handling(bytes);
    Some((text.into_owned(), Some(NotUtf8::Other(encoding_rs::WINDOWS_1252))))
}

const BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

/// Saves `bytes` to `path` so the file is either fully replaced or left as it was, even if
/// the program crashes or the disk fills partway through. The bytes go to a temporary file
/// in the same folder first, which is then renamed over `path`. It has to be the same
/// folder because a rename is only all-or-nothing within one disk.
pub(crate) fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind, Write};
    // saving through a symbolic link updates the file it points at, and keeps the link
    let target = match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => std::fs::canonicalize(path)?,
        _ => path.to_path_buf(),
    };
    let name = target.file_name().ok_or_else(|| Error::new(ErrorKind::InvalidInput, "not a file name"))?;
    let mut tmp_name = std::ffi::OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(".pyroxene-tmp");
    let tmp = target.with_file_name(tmp_name);

    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        // make sure the new text is really on the disk before it replaces the old file
        f.sync_all()?;
        drop(f);
        #[cfg(unix)]
        if let Ok(m) = std::fs::metadata(&target) {
            let _ = std::fs::set_permissions(&tmp, m.permissions());
        }
        rename_over(&tmp, &target)?;
        #[cfg(unix)]
        if let Some(dir) = target.parent().and_then(|d| std::fs::File::open(d).ok()) {
            let _ = dir.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Renames `from` over `to`. On Windows a virus scanner or sync tool (OneDrive, Dropbox)
/// can hold the file open for a moment, so a refused rename is tried again a few times.
pub(crate) fn rename_over(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && tries < 4 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            r => return r,
        }
    }
}

impl Doc {
    pub(crate) fn editor_id(&self) -> Id {
        Id::new(("editor", self.id))
    }
}

#[derive(Clone, Debug)]
pub enum Cmd {
    New,
    /// Ask for a new note's name in the folder browser, in this folder or else the open one.
    NewNote(Option<PathBuf>),
    /// The same for a new folder.
    NewFolder(Option<PathBuf>),
    /// Make the note that was named, and open it.
    CreateNote { dir: PathBuf, name: String },
    CreateFolder { dir: PathBuf, name: String },
    /// Pick a template for a new note (FEATURES.md 9c), with as much of its title as is known.
    NoteFromTemplate(String),
    /// Ask for what this template needs.
    UseNoteTemplate { template: Box<crate::note_templates::Template>, title: String },
    /// Make the note from the filled-in template, and open it.
    CreateNoteFromTemplate(Box<crate::note_templates::Form>),
    /// Ask for a new note template's name.
    NewNoteTemplate,
    /// Make that template, in the open folder or in Pyroxene's own template folder, and open it.
    CreateNoteTemplate { name: String, place: crate::publish::library::Place },
    /// Ask for a file's or folder's new name in the folder browser. None is the active document's file.
    RenamePath(Option<PathBuf>),
    /// Give it the name that was typed.
    Rename { from: PathBuf, name: String },
    /// Move a file or folder into another folder.
    MovePath { from: PathBuf, dir: PathBuf },
    /// Ask before moving a file or folder to the Recycle Bin or Trash. None is the active document's file.
    DeletePath(Option<PathBuf>),
    /// Open a file Pyroxene can't edit in its own program, or show it in the file manager if it isn't
    /// a document.
    OpenOutside(PathBuf),
    /// Show a file or folder in the system's file manager.
    ShowInFiles(PathBuf),
    Open,
    OpenPath(PathBuf),
    OpenFolder,
    SetFolder(PathBuf),
    Save,
    SaveAs,
    SaveAll,
    SaveHtml,
    /// Write `<note>.typ` next to the note and compile it with Typst (FEATURES.md §2a).
    ExportTypst,
    ChooseTypstTemplate,
    /// Pick a `template.json` anywhere with a file dialog. Export afterwards if asked to.
    BrowseTypstTemplate { export_after: bool },
    /// Export with this template from now on. Export afterwards if asked to.
    SetTypstTemplate { json: Option<PathBuf>, export_after: bool },
    /// Work out a template's entry function and write its `template.json` (FEATURES.md 2b).
    ImportTypstTemplate,
    /// The template's entry function is known: offer its look-alike callouts and tables, then save.
    UseTypstEntry { dir: PathBuf, package: Option<String>, entry: crate::publish::import::Entry },
    /// Write the `template.json` for this entry function, with the accepted look-alikes, into the
    /// template's folder.
    SaveTypstTemplate {
        dir: PathBuf,
        package: Option<String>,
        entry: crate::publish::import::Entry,
        calls: Vec<crate::publish::import::Suggestion>,
    },
    /// Pick a Typst template for a new document (FEATURES.md 2b).
    NewFromTemplate,
    /// Open a new document whose front matter lists this template's fields.
    CreateFromTemplate { name: String, json: Option<PathBuf> },
    Close,
    /// Close the document with this `Doc::id`.
    CloseDoc(u64),
    CloseAll,
    CloseOthers,
    /// Switch to the document with this `Doc::id`.
    ActivateDoc(u64),
    NextTab,
    PrevTab,
    Markup(MarkupAction),
    Link,
    Image,
    /// Put the image on the clipboard into the active note
    PasteImage,
    /// Put these image files into the active note
    AddImages(Vec<PathBuf>),
    Code,
    Table,
    InsertText(String),
    Indent,
    Outdent,
    SoftBreak,
    RemoveFormatting,
    DeleteLine,
    CopyHtml,
    Undo,
    Redo,
    Cut,
    Copy,
    SelectAll,
    Find,
    Replace,
    FindNext,
    FindPrev,
    GotoLine,
    GotoLineNumber(usize),
    /// Open the sidebar's Search tab, ready to type in
    Search,
    /// Run the saved search with this name
    RunSavedSearch(String),
    /// Ask for a name for the search in the Search tab
    SaveSearch,
    /// Ask for a saved search's new name
    RenameSearch(String),
    /// Save it, in the place of the one called `old` if it's given another name
    KeepSearch { old: Option<String>, search: crate::saved::Saved },
    /// Ask before deleting the saved search with this name
    DeleteSearch(String),
    /// Delete it
    ForgetSearch(String),
    /// Ask where the notes that the search found should go
    MoveFound,
    /// Move these notes into a folder
    MoveNotes { files: Vec<PathBuf>, dir: PathBuf },
    /// Move the notes that were moved last back to where they were
    MoveNotesBack,
    /// Open the sidebar's Backlinks tab
    Backlinks,
    /// Open what a link in the document with this `Doc::id` leads to
    FollowLink { doc: u64, link: crate::links::Link },
    /// Run this, which may open these addresses on another computer: `Dialog::OtherComputer` was answered.
    OnOtherComputer { paths: Vec<String>, then: Box<Cmd> },
    /// Open a search result, with its match selected
    OpenResult { place: crate::search::Place, hit: Option<crate::search::Hit> },
    TogglePreview,
    /// The active note's preview: its pages, or the Markdown preview.
    TogglePages,
    /// Downloads the Typst packages this document needs, by `Doc::id`, for its pages
    DownloadPackages(u64),
    ToggleSidebar,
    ToggleWrap,
    ToggleLineNumbers,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Presentation,
    DistractionFree,
    ToggleTheme,
    Settings,
    Shortcuts,
    About,
    /// Opens the licences of everything Pyroxene is built from, in the browser.
    ThirdPartyLicences,
    /// Opens the page of the newer version that's out.
    OpenRelease,
    Sample,
    Exit,
    Palette,
    /// Open the quick switcher, or close it
    QuickOpen,
    GitCommit,
    GitPull,
    GitPush,
    GitInit,
    GitClone,
    GitRemote,
    GitBranch,
    GitDiff(Option<PathBuf>),
    GitUndo(Option<PathBuf>),
    GitRefresh,
    ReplaceRange(usize, usize, String),
    AddWord(String),
    /// Leave a finding alone until Pyroxene closes: (rule, the text it found)
    IgnoreFinding(String, String),
    /// Grammar checking on or off as a whole
    ToggleGrammar,
    /// Turn one of Harper's rules off, or back on, by name
    RuleOff(String),
    RuleOn(String),
    SetLanguage(String),
    ToggleSpell,
    WindowSize(f32, f32),
    TrackDocument,
    ToggleShowAll,
    PreviewZoom,
    ExternalPreview,
}

/// Which template a note is published with (`App::note_template`).
pub(crate) enum NoteTemplate {
    /// The template's `template.json`, or None for the built-in template.
    Found(Option<PathBuf>),
    /// The note names none, and the one chosen for every export isn't there any more.
    ChosenIsGone,
    /// The front matter is broken, or names a template that can't be found.
    Problem(String),
}

pub(crate) enum Dialog {
    Link { text: String, url: String },
    Image { alt: String, url: String },
    Code { lang: String },
    Table { rows: usize, cols: usize },
    GotoLine(String),
    /// A name for a search. `old` is the one it has, when it's renamed.
    SaveSearch { name: String, query: String, old: Option<String> },
    /// Delete the saved search with this name?
    DeleteSearch(String),
    /// Which of the notes that were found should go, and into which folder?
    MoveNotes(Box<crate::moving::Moving>),
    Settings,
    Shortcuts,
    About,
    Info(String, String),
    /// Asks whether to save before closing the document with this `Doc::id`.
    ConfirmClose(u64),
    /// The document with this `Doc::id` has unsaved changes, and its file changed on disk.
    ChangedOnDisk(u64),
    /// The file of the document with this `Doc::id` isn't UTF-8. Save it as UTF-8? `over`: it changed on disk too, and
    /// "Save Mine Over It" was the answer to that.
    SaveAsUtf8 { doc: u64, over: bool },
    ConfirmExit,
    /// Move this to the Recycle Bin or Trash? `files` is how many a folder holds, None for a file.
    ConfirmDelete { path: PathBuf, files: Option<usize> },
    /// `then` would open these addresses on another computer. Go on?
    OtherComputer { paths: Vec<String>, then: Box<Cmd> },
    /// A rename or move left these notes with links that no longer lead where they did. Update them?
    UpdateLinks(Vec<crate::relink::Rewrite>),
    /// Unsaved text left by a crash. `sure` is the one whose Discard was clicked once.
    Recover { found: Vec<crate::recovery::Found>, sure: Option<usize> },
    /// `merge`: the commit finishes a merge, which every file that's `staged` is part of
    GitCommit { root: PathBuf, files: Vec<(git::Change, bool)>, message: String, merge: bool },
    GitClone { url: String, path: String },
    GitRemote(String),
    GitBranch(String),
    Diff { title: String, text: String },
    ConfirmUndo { root: PathBuf, rel: String, state: git::FileState },
    /// A template without an example has several functions that could start a document.
    TemplateEntry { dir: PathBuf, package: Option<String>, entries: Vec<crate::publish::import::Entry>, pick: usize },
    /// Which template Export to Typst uses. `export_after` when the export asked.
    ChooseTemplate { list: Vec<crate::publish::library::Listed>, pick: usize, export_after: bool },
    /// Which template a new document is for.
    NewFromTemplate { list: Vec<crate::publish::library::Listed>, pick: usize },
    /// Which template a new note is made from.
    PickNoteTemplate { list: Vec<crate::note_templates::Listed>, pick: usize, title: String },
    /// A new note template's name, whether it's for this folder or every one, and why it couldn't be made.
    NewNoteTemplate { name: String, place: crate::publish::library::Place, problem: Option<String> },
    /// What the new note's template asks for.
    NewNote(Box<crate::note_templates::Form>),
    /// The template has its own callouts or tables: which should the export use?
    TemplateCalls {
        dir: PathBuf,
        package: Option<String>,
        entry: crate::publish::import::Entry,
        suggestions: Vec<crate::publish::import::Suggestion>,
    },
}

#[derive(Default)]
pub(crate) struct FindState {
    pub query: String,
    pub replace: String,
    pub show_replace: bool,
    pub case: bool,
    pub focus: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum SideTop {
    Files,
    Outline,
    /// Search the open folder's notes
    Search,
    /// The notes that link to the active one
    Backlinks,
}

/// One command in the command palette. Choosing it pushes `cmd` itself, so there's no second
/// list of names to keep in step, and no name that can fall through to the wrong command.
pub(crate) struct PaletteEntry {
    pub name: &'static str,
    /// Shown beside the name, and in the Keyboard Shortcuts dialog. Empty if there's no shortcut.
    pub keys: &'static str,
    pub cmd: Cmd,
}

const fn entry(name: &'static str, keys: &'static str, cmd: Cmd) -> PaletteEntry {
    PaletteEntry { name, keys, cmd }
}

pub(crate) const PALETTE: &[PaletteEntry] = &[
    entry("New Document", "Ctrl+N", Cmd::New),
    entry("New Document from Typst Template", "", Cmd::NewFromTemplate),
    entry("New Note in Folder", "", Cmd::NewNote(None)),
    entry("New Note from Template", "Ctrl+Shift+N", Cmd::NoteFromTemplate(String::new())),
    entry("New Note Template", "", Cmd::NewNoteTemplate),
    entry("New Folder", "", Cmd::NewFolder(None)),
    entry("Open Document", "Ctrl+O", Cmd::Open),
    entry("Open Folder", "", Cmd::OpenFolder),
    entry("Go to File", "Ctrl+P", Cmd::QuickOpen),
    entry("Rename File", "F2", Cmd::RenamePath(None)),
    entry("Delete File", "", Cmd::DeletePath(None)),
    entry("Save", "Ctrl+S", Cmd::Save),
    entry("Save As", "Ctrl+Shift+S", Cmd::SaveAs),
    entry("Save All", "Alt+Shift+S", Cmd::SaveAll),
    entry("Save as HTML", "", Cmd::SaveHtml),
    entry("Export to Typst", "", Cmd::ExportTypst),
    entry("Choose Typst Template", "", Cmd::ChooseTypstTemplate),
    entry("Import Typst Template", "", Cmd::ImportTypstTemplate),
    entry("Close Document", "Ctrl+W", Cmd::Close),
    entry("Bold", "Ctrl+B", Cmd::Markup(MarkupAction::Bold)),
    entry("Italic", "Ctrl+I", Cmd::Markup(MarkupAction::Italic)),
    entry("Strikethrough", "", Cmd::Markup(MarkupAction::Strikethrough)),
    entry("Inline Code", "Ctrl+`", Cmd::Markup(MarkupAction::InlineCode)),
    entry("Quote", "Ctrl+Q", Cmd::Markup(MarkupAction::Quote)),
    entry("Insert Callout", "", Cmd::Markup(MarkupAction::Callout)),
    entry("Bullet List", "Ctrl+L", Cmd::Markup(MarkupAction::BulletList)),
    entry("Numbered List", "Ctrl+Shift+L", Cmd::Markup(MarkupAction::NumberedList)),
    entry("Checkbox List", "Ctrl+Alt+L", Cmd::Markup(MarkupAction::CheckList)),
    entry("Insert Link", "Ctrl+K", Cmd::Link),
    entry("Insert Image", "Alt+I", Cmd::Image),
    entry("Paste Image", "", Cmd::PasteImage),
    entry("Insert Code Block", "Alt+C", Cmd::Code),
    entry("Insert Table", "", Cmd::Table),
    entry("Heading 1", "Ctrl+1", Cmd::Markup(MarkupAction::Heading(1))),
    entry("Heading 2", "Ctrl+2", Cmd::Markup(MarkupAction::Heading(2))),
    entry("Heading 3", "Ctrl+3", Cmd::Markup(MarkupAction::Heading(3))),
    entry("Heading 4", "Ctrl+4", Cmd::Markup(MarkupAction::Heading(4))),
    entry("Heading 5", "Ctrl+5", Cmd::Markup(MarkupAction::Heading(5))),
    entry("Horizontal Rule", "", Cmd::Markup(MarkupAction::HorizontalRule)),
    entry("Page Break", "", Cmd::Markup(MarkupAction::PageBreak)),
    entry("Remove Markdown Formatting", "Ctrl+Shift+Z", Cmd::RemoveFormatting),
    entry("Copy as HTML", "Ctrl+Shift+C", Cmd::CopyHtml),
    entry("Find", "Ctrl+F", Cmd::Find),
    entry("Replace", "Ctrl+H", Cmd::Replace),
    entry("Search Notes", "Ctrl+Shift+F", Cmd::Search),
    entry("Save This Search", "", Cmd::SaveSearch),
    entry("Move These Notes", "", Cmd::MoveFound),
    entry("Move Notes Back", "", Cmd::MoveNotesBack),
    entry("Show Backlinks", "", Cmd::Backlinks),
    entry("Go to Line", "Ctrl+G", Cmd::GotoLine),
    entry("Toggle Preview", "F12", Cmd::TogglePreview),
    entry("Toggle Sidebar", "Ctrl+Shift+B", Cmd::ToggleSidebar),
    entry("Toggle Word Wrap", "Alt+Z", Cmd::ToggleWrap),
    entry("Toggle Line Numbers", "", Cmd::ToggleLineNumbers),
    entry("Toggle Document Pages", "", Cmd::TogglePages),
    entry("Presentation Mode", "F11", Cmd::Presentation),
    entry("Distraction Free Mode", "Alt+Shift+Enter", Cmd::DistractionFree),
    entry("Switch Light/Dark Theme", "", Cmd::ToggleTheme),
    entry("Zoom In", "Ctrl+=", Cmd::ZoomIn),
    entry("Zoom Out", "Ctrl+-", Cmd::ZoomOut),
    entry("Settings", "", Cmd::Settings),
    entry("Keyboard Shortcuts", "", Cmd::Shortcuts),
    entry("Markdown Basics", "", Cmd::Sample),
    entry("Commit to Git", "Alt+G", Cmd::GitCommit),
    entry("Git Pull", "", Cmd::GitPull),
    entry("Git Push", "", Cmd::GitPush),
    entry("Show Changes Since Last Commit", "", Cmd::GitDiff(None)),
    entry("Undo Changes in Git", "", Cmd::GitUndo(None)),
    entry("Create Git Repository", "", Cmd::GitInit),
    entry("Clone a Repository", "", Cmd::GitClone),
    entry("Connect to a Remote", "", Cmd::GitRemote),
    entry("New Git Branch", "", Cmd::GitBranch),
];

/// The most commands the palette shows at once.
const MOST_COMMANDS: usize = 16;

/// The palette entries whose names contain `query`, ignoring case, at most 16 of them.
pub(crate) fn palette_matches(query: &str) -> Vec<&'static PaletteEntry> {
    let query = query.to_lowercase();
    PALETTE.iter().filter(|e| e.name.to_lowercase().contains(&query)).take(MOST_COMMANDS).collect()
}

/// What the palette lists for `query`, as (name, keys, command): its own commands, then the saved searches.
pub(crate) fn palette_rows(query: &str, saved: &[crate::saved::Saved]) -> Vec<(String, &'static str, Cmd)> {
    let commands = palette_matches(query).into_iter().map(|e| (e.name.to_string(), e.keys, e.cmd.clone()));
    let query = query.to_lowercase();
    // the word in front tells a search from a command: a project can call one "Save All"
    let searches = saved.iter().map(|s| (format!("Search: {}", s.name), "", Cmd::RunSavedSearch(s.name.clone())));
    commands.chain(searches.filter(|(name, ..)| name.to_lowercase().contains(&query))).take(MOST_COMMANDS).collect()
}

pub(crate) const SAMPLE: &str = "# Markdown Basics\n\nA quick tour of the Markdown you can write here.\n\n## Emphasis\nThis text **is bold**.  \nThis text *is italic*.  \nThis text ~~is struck out~~.\n\n## Lists\n* First item\n* Second item\n    * A nested item\n\n1. Step one\n2. Step two\n\n* [x] Done task\n* [ ] Open task\n\n## Links and images\n[An example link](https://example.com)\n\n![An image](picture.png)\n\n## Quotes\n> Two spaces at the end of a line  \n> make a soft line break.\n\n## Code\nInline `code` and a block:\n\n```js\nfunction hello() {\n    console.log('hello');\n}\n```\n\n## Tables\n| Key | What it does |\n|-----|--------------|\n| Ctrl+B | Bold |\n| Ctrl+I | Italic |\n| F12 | Toggle preview |\n";

pub struct App {
    pub(crate) s: Settings,
    pub(crate) docs: Vec<Doc>,
    pub(crate) active: Option<usize>,
    pub(crate) next_id: u64,
    pub(crate) untitled: usize,
    pub(crate) queue: Vec<Cmd>,
    pub(crate) dialog: Option<Dialog>,
    /// A dialog took the keyboard from the editor, which gets it back when the dialog closes
    pub(crate) dialog_took_keys: bool,
    pub(crate) find: Option<FindState>,
    pub(crate) status: String,
    pub(crate) status_err: bool,
    pub(crate) status_at: Instant,
    pub(crate) palette: String,
    /// The quick switcher, while it's open, and the files it knows
    pub(crate) switcher: Option<crate::app_switcher::Switcher>,
    pub(crate) finder: crate::switcher::Finder,
    pub(crate) side_top: SideTop,
    /// The sidebar's Search tab
    pub(crate) search: crate::app_search::Search,
    /// The searches kept under a name
    pub(crate) saved: crate::saved::Searches,
    pub(crate) file_search: String,
    pub(crate) folders: FolderBrowser,
    /// The folder browser's icons, drawn into textures as they are needed.
    pub(crate) file_icons: crate::file_icons::Textures,
    /// The chrome's line icons (toolbar, tool strip, tabs), drawn into textures as they are needed.
    pub(crate) ui_icons: crate::ui_icons::Textures,
    pub(crate) hl_cache: Option<(u64, LayoutJob)>,
    /// What the editor knows about the code it shows, so typing only recolours what changed.
    pub(crate) code_colours: crate::code_colours::Colours,
    pub(crate) pv_cache: Option<(u64, Vec<Block>)>,
    /// The note's link fields and broken links, which the preview shows
    pub(crate) pv_links: crate::app_links::PreviewLinks,
    /// The pictures of the notes in the preview
    pub(crate) pictures: crate::pictures::Pictures,
    /// The files that links between notes can lead to
    pub(crate) links: crate::links::Index,
    /// Works out which links a rename or move breaks
    pub(crate) relinker: crate::relink::Relinker,
    /// What the Backlinks tab lists
    pub(crate) backlinks: crate::app_links::Backlinks,
    pub(crate) outgoing: crate::app_links::OutgoingLinks,
    pub(crate) presentation: bool,
    pub(crate) distraction: bool,
    pub(crate) scroll_to: Option<usize>,
    pub(crate) editor_frac: f32,
    pub(crate) sync_preview: Option<f32>,
    pub(crate) preview_max: f32,
    pub(crate) shot: Option<PathBuf>,
    pub(crate) frames: u32,
    pub(crate) shot_done: bool,
    pub(crate) visuals_for: Option<bool>,
    pub(crate) title_for: String,
    pub(crate) exit_ok: bool,
    pub(crate) focus_editor: bool,
    pub(crate) git: git::StatusCache,
    pub(crate) git_job: Option<(String, Receiver<Result<String, String>>)>,
    pub(crate) git_checked: Instant,
    /// A running Typst job: Export to Typst, or an imported template's test compile. With the title
    /// for the dialog that shows its errors.
    pub(crate) typst_job: Option<(String, Receiver<Result<String, String>>)>,
    /// The file to open in the browser when the running Typst job has made it.
    pub(crate) typst_opens: Option<PathBuf>,
    /// Pyroxene's own template folder. None in tests and screenshot mode, so they never write there.
    pub(crate) own_templates: Option<PathBuf>,
    pub(crate) speller: crate::spell::Speller,
    /// (hash of the checked text, byte ranges of the findings and their kind): what the editor
    /// underlines, in red for spelling and another colour for grammar
    pub(crate) spell_cache: Option<(u64, crate::spell::Marks)>,
    /// The checker's findings for the text in `spell_cache`, ignored words included, for the
    /// right-click menu's suggestions
    pub(crate) spell_findings: Vec<crate::spell::Finding>,
    /// The key of the text last sent to the checker, so it's sent once, not every frame
    pub(crate) spell_sent: Option<u64>,
    /// Pyroxene's own dictionary file, for words added with no folder open. None in tests and
    /// screenshot mode, so they never write there.
    pub(crate) own_words: Option<PathBuf>,
    /// Moves a file to the Recycle Bin or Trash. Tests put their own here, and never use the real one.
    pub(crate) trash: fn(&std::path::Path) -> Result<(), String>,
    /// Shows a file in the system's file manager. Tests put their own here, and never open a window.
    pub(crate) show_in_files: fn(&std::path::Path) -> Result<(), String>,
    /// Opens a file in its own program. Tests put their own here too.
    pub(crate) open_outside: fn(&std::path::Path) -> Result<(), String>,
    /// The addresses on another computer the command that's running may open. Empty between commands, so
    /// a yes is for once, and only for what the dialog showed.
    pub(crate) network_ok: Vec<String>,
    /// Where missing Typst packages are downloaded from, after a click. None in tests and screenshot
    /// mode, which stay off the network.
    pub(crate) packages: Option<crate::publish::packages::Server>,
    /// The check for a new version, once it's turned on
    pub(crate) update: crate::update::Check,
    /// The images on the clipboard. Tests put their own here, and never read the real one.
    pub(crate) clipboard: fn() -> Result<Option<crate::images::Pasted>, String>,
    /// Notices when Ctrl+V has no text to paste
    pub(crate) paste_key: crate::images::PasteKey,
    /// Watches the open folder for changes made outside Pyroxene. None with no folder open.
    pub(crate) watcher: Option<crate::watch::Watcher>,
    /// False in tests and screenshot mode, which don't watch anything
    pub(crate) watch_folder: bool,
    /// Copies of unsaved text, for after a crash
    pub(crate) recovery: crate::recovery::Recovery,
    /// When the text last changed. Spell checking and both previews wait for typing to stop.
    pub(crate) last_edit: Instant,
    /// The spelling or grammar finding under the editor's last right-click, for its menu
    pub(crate) finding_menu: Option<crate::spell::Finding>,
    /// The link under the editor's last right-click, for the same menu
    pub(crate) link_menu: Option<crate::links::Link>,
    /// The links in the editor's text
    pub(crate) editor_links: crate::app_links::EditorLinks,
    pub(crate) logos: std::collections::HashMap<&'static str, egui::TextureHandle>,
    pub(crate) preview_only: bool,
    /// which document the preview cache belongs to
    pub(crate) pv_doc: Option<u64>,
    /// the pages preview for Typst files: its compiling thread and what it shows
    pub(crate) pages: crate::app_pages::Pages,
    /// Where settings are saved. `None` (screenshot mode, tests) means they're never written.
    pub(crate) settings_file: Option<PathBuf>,
    /// The settings as last loaded or saved, to notice changes.
    pub(crate) settings_saved: String,
    /// When the settings first differed from `settings_saved`, if they do.
    pub(crate) settings_changed: Option<Instant>,
}


pub(crate) fn hash_str(s: &str, extra: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    extra.hash(&mut h);
    h.finish()
}

pub(crate) fn get_sel(ctx: &Context, id: Id, len: usize) -> (usize, usize) {
    egui::TextEdit::load_state(ctx, id)
        .and_then(|s| s.cursor.char_range())
        .map(|r| {
            let [a, b] = r.sorted_cursors();
            (a.index.min(len), b.index.min(len))
        })
        .unwrap_or((len, len))
}

pub(crate) fn set_sel(ctx: &Context, id: Id, sel: (usize, usize)) {
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    st.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(sel.0), CCursor::new(sel.1))));
    st.store(ctx, id);
}

/// Takes a key press with exactly these modifiers out of this frame's input.
pub(crate) fn take_key(ctx: &Context, ctrl: bool, shift: bool, alt: bool, key: Key) -> bool {
    ctx.input_mut(|i| {
        let pos = i.events.iter().position(|e| {
            matches!(e, Event::Key { key: k, pressed: true, modifiers, .. }
                if *k == key && modifiers.ctrl == ctrl && modifiers.shift == shift && modifiers.alt == alt)
        });
        if let Some(p) = pos {
            i.events.remove(p);
            if alt {
                i.events.retain(|e| !matches!(e, Event::Text(_)));
            }
            true
        } else {
            false
        }
    })
}

pub(crate) fn find_in(text: &str, query: &str, from: usize, case: bool, back: bool) -> Option<(usize, usize)> {
    if query.is_empty() {
        return None;
    }
    let norm = |c: char| if case { c } else { c.to_lowercase().next().unwrap_or(c) };
    let hay: Vec<char> = text.chars().map(norm).collect();
    let pat: Vec<char> = query.chars().map(norm).collect();
    if pat.len() > hay.len() {
        return None;
    }
    let last = hay.len() - pat.len();
    let matches = |i: usize| hay[i..i + pat.len()] == pat[..];
    if !back {
        (from.min(last + 1)..=last).find(|&i| matches(i)).or_else(|| (0..=last).find(|&i| matches(i)))
    } else {
        let start = from.min(last + 1);
        (0..start).rev().find(|&i| matches(i)).or_else(|| (0..=last).rev().find(|&i| matches(i)))
    }
    .map(|i| (i, i + pat.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Find Next starts after the selection and Find Previous before it, and both go on from the other end
    /// of the text. Positions are characters.
    #[test]
    fn find_goes_on_from_the_other_end() {
        let text = "é oven, Oven, oven";
        let next = |from| find_in(text, "oven", from, true, false).map(|r| r.0);
        assert_eq!([0, 2, 3, 14, 15, 18, 99].map(next), [2, 2, 14, 14, 2, 2, 2].map(Some));
        let back = |from| find_in(text, "oven", from, true, true).map(|r| r.0);
        assert_eq!([99, 18, 14, 3, 2, 0].map(back), [14, 14, 2, 2, 14, 14].map(Some));
        // one match is found again from itself, both ways
        for backwards in [false, true] {
            assert_eq!(find_in("an oven", "oven", if backwards { 3 } else { 7 }, true, backwards), Some((3, 7)));
        }
    }

    #[test]
    fn find_can_ignore_case() {
        let text = "Öfen ÖFEN öfen";
        let all = |case| (0..text.chars().count()).filter(|&i| find_in(text, "öFen", i, case, false).is_some_and(|r| r.0 == i)).collect::<Vec<_>>();
        assert_eq!((all(false), all(true)), (vec![0, 5, 10], vec![]));
        // a character whose lower case is two characters doesn't move the positions after it
        assert_eq!(find_in("İİ oven", "OVEN", 0, false, false), Some((3, 7)));
    }

    #[test]
    fn find_has_nothing_to_find() {
        for back in [false, true] {
            for (text, query) in [("oven", "ovens"), ("", "o"), ("", ""), ("oven", ""), ("oven", "x")] {
                assert_eq!(find_in(text, query, 2, false, back), None, "{query:?} in {text:?}");
            }
            assert_eq!(find_in("oven", "oven", 2, false, back), Some((0, 4)), "as long as the text");
        }
    }

    #[test]
    fn palette_names_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for e in PALETTE {
            assert!(!e.name.trim().is_empty(), "a palette entry has no name");
            assert!(seen.insert(e.name.to_lowercase()), "\"{}\" is in the palette twice", e.name);
        }
    }

    #[test]
    fn palette_shortcuts_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for e in PALETTE.iter().filter(|e| !e.keys.is_empty()) {
            assert!(seen.insert(e.keys), "{} is the shortcut for more than one palette entry", e.keys);
        }
    }

    /// A palette `keys` text such as "Ctrl+Shift+S" as (Ctrl, Shift, Alt, key), the form the key
    /// tables in app_cmd.rs use.
    fn parse_keys(text: &str) -> (bool, bool, bool, egui::Key) {
        let (mut ctrl, mut shift, mut alt, mut rest) = (false, false, false, text);
        loop {
            if let Some(r) = rest.strip_prefix("Ctrl+") {
                (ctrl, rest) = (true, r);
            } else if let Some(r) = rest.strip_prefix("Shift+") {
                (shift, rest) = (true, r);
            } else if let Some(r) = rest.strip_prefix("Alt+") {
                (alt, rest) = (true, r);
            } else {
                break;
            }
        }
        let key = egui::Key::from_name(rest).unwrap_or_else(|| panic!("\"{text}\": egui has no key named \"{rest}\""));
        (ctrl, shift, alt, key)
    }

    /// The palette and the Keyboard Shortcuts dialog show `keys`, but `handle_keys` reads the
    /// key tables. The keys shown must run the entry's command, and an entry that shows no keys
    /// must have none.
    #[test]
    fn palette_shortcut_text_matches_the_real_keys() {
        use crate::app_cmd::{DOC_KEYS, GLOBAL_KEYS};
        // the order handle_keys tries them in: the first binding for a key combination wins
        let bindings: Vec<_> = GLOBAL_KEYS.iter().chain(DOC_KEYS).collect();
        for e in PALETTE {
            let cmd = format!("{:?}", e.cmd);
            if e.keys.is_empty() {
                let bound = bindings.iter().find(|b| format!("{:?}", b.4) == cmd);
                assert!(bound.is_none(), "\"{}\" shows no shortcut, but the key tables give it one", e.name);
                continue;
            }
            let combo = parse_keys(e.keys);
            let runs = bindings.iter().find(|b| (b.0, b.1, b.2, b.3) == combo).map(|b| format!("{:?}", b.4));
            assert_eq!(runs.as_deref(), Some(cmd.as_str()), "\"{}\" shows {}, but that key runs something else", e.name, e.keys);
        }
    }

    #[test]
    fn markdown_basics_opens_the_sample_on_purpose() {
        let basics = PALETTE.iter().find(|e| e.name == "Markdown Basics").expect("Markdown Basics is in the palette");
        assert!(matches!(basics.cmd, Cmd::Sample));
        let others: Vec<_> = PALETTE.iter().filter(|e| matches!(e.cmd, Cmd::Sample)).map(|e| e.name).collect();
        assert_eq!(others, ["Markdown Basics"], "only Markdown Basics should open the sample document");
    }

    #[test]
    fn palette_search_ignores_case() {
        let names: Vec<_> = palette_matches("git PU").iter().map(|e| e.name).collect();
        assert_eq!(names, ["Git Pull", "Git Push"]);
        assert!(matches!(palette_matches("bold")[0].cmd, Cmd::Markup(MarkupAction::Bold)));
    }

    #[test]
    fn palette_search_with_no_match_runs_nothing() {
        assert!(palette_matches("no such command").is_empty());
    }

    #[test]
    fn palette_search_shows_at_most_16() {
        assert!(PALETTE.len() > 16);
        assert_eq!(palette_matches("").len(), 16);
    }
}
