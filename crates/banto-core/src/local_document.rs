//! Opening a local PDF from the app, inside the documents folder only
//! (Issue #1071 second half, ADR-0040): the path rule, as pure functions.
//!
//! The desktop wiring (the template's `src-tauri/src/local_documents.rs`)
//! shows a PDF in a window of its own, served by a custom URI scheme. What
//! that scheme may read is decided here, on every request, from two values:
//! the configured documents folder (`root`) and a **relative** path the
//! screen asked for. Nothing here knows about Tauri, so the rule is pinned by
//! `cargo test -p banto-core` on every platform, including the CI jobs that
//! do not compile `src-tauri`.
//!
//! The rule (conventions §6 "ファイルパスにユーザー入力を使わない" - this is
//! the one place where a path does come from a caller, so it is refused
//! unless every step below passes):
//!
//! 1. **The text** ([`check_relative_path`]), before the file system is
//!    touched: not empty, at most [`MAX_RELATIVE_PATH_BYTES`], no control
//!    characters (NUL included), no `:` (a drive, `C:x.pdf`, an NTFS stream
//!    `a.pdf:s`), no `* ? " < > |`, not starting with `/` or `\` (absolute,
//!    UNC, `\\?\`), and every segment - split on **both** `/` and `\`, on
//!    every OS - is a plain name: not empty, not `.` / `..`, not ending in a
//!    dot or a space (Windows drops those, so `.. ` would become `..`), not a
//!    Windows device name (`NUL.pdf` opens the device). The last segment ends
//!    in `.pdf` (ASCII case-insensitive). Nothing is percent-decoded: `%2e%2e`
//!    is a folder literally named `%2e%2e`.
//! 2. **The folder**: `root` is absolute and `canonicalize`s to a directory.
//! 3. **The file**: the checked segments are joined onto the canonical root
//!    one by one and the result is `canonicalize`d (symbolic links, junctions
//!    and case are resolved by the OS). It must still be under the canonical
//!    root - compared by path components (`Path::starts_with`), so a sibling
//!    `docs2` is not "under" `docs` - and its real name must still end in
//!    `.pdf` (a link `a.pdf` -> `secret.txt` is refused).
//! 4. **The content** ([`read_local_document`]): a regular file, at most the
//!    given size, starting with `%PDF-` (the magic bytes, like attachments'
//!    `detect_mime` - the extension is not proof).
//!
//! What is NOT closed here (ADR-0040 "TOCTOU"): between step 3 and the read,
//! someone who can already write inside the documents folder could swap a
//! path component for a link. `std` cannot open "this path, following no
//! links"; closing it needs per-OS handle calls. The content check of step 4
//! runs on the bytes actually read, so such a swap can only ever show another
//! PDF the same OS user can read. A hard link inside the folder to a file
//! outside it cannot be told apart at all.

use std::io::Read;
use std::path::{Path, PathBuf};

/// The longest relative path accepted, in bytes (UTF-8).
pub const MAX_RELATIVE_PATH_BYTES: usize = 1024;

/// The largest document read, in bytes, unless the caller passes its own
/// limit: 256 MiB. The whole file is held in memory for the response.
pub const DEFAULT_MAX_DOCUMENT_BYTES: u64 = 256 * 1024 * 1024;

/// What a PDF file starts with.
pub const PDF_MAGIC: &[u8] = b"%PDF-";

/// Why a document was not opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalDocumentError {
    /// No documents folder is configured: the feature is off.
    NotConfigured,
    /// A documents folder is configured but cannot be used (not absolute,
    /// missing, not a directory, unreadable).
    RootUnavailable,
    /// The relative path's text is refused (step 1).
    InvalidPath,
    /// Nothing readable at that path.
    NotFound,
    /// The path resolves (through a link) to somewhere outside the folder.
    OutsideRoot,
    /// Not a `.pdf` name, or the content does not start with `%PDF-`.
    NotPdf,
    /// Larger than the limit.
    TooLarge,
}

impl LocalDocumentError {
    /// The code sent to the frontend (the text per code is the app's,
    /// conventions §13). [`Self::OutsideRoot`] is reported as `not-found`:
    /// telling the two apart would say whether a file exists outside the
    /// folder.
    pub fn code(self) -> &'static str {
        match self {
            Self::NotConfigured => "not-configured",
            Self::RootUnavailable => "root-unavailable",
            Self::InvalidPath => "invalid-path",
            Self::NotFound | Self::OutsideRoot => "not-found",
            Self::NotPdf => "not-pdf",
            Self::TooLarge => "too-large",
        }
    }
}

impl std::fmt::Display for LocalDocumentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

impl std::error::Error for LocalDocumentError {}

/// A document that passed steps 1-3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedDocument {
    /// The canonical path (under the canonical root).
    pub path: PathBuf,
    /// The last segment as it was asked for, for a window title. Display
    /// only - never joined onto a path again.
    pub file_name: String,
}

/// A document that passed all four steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalDocument {
    /// The canonical path that was read (under the canonical root). For
    /// telling "the same file as before" - not for opening it again.
    pub path: PathBuf,
    pub file_name: String,
    pub bytes: Vec<u8>,
}

/// The documents folder from its stored setting: `None` (the feature is off)
/// when the value is absent or blank.
pub fn document_root_from_setting(value: Option<&str>) -> Option<PathBuf> {
    let trimmed = value?.trim();
    (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
}

fn is_separator(c: char) -> bool {
    c == '/' || c == '\\'
}

/// `CON`, `NUL`, `COM1`, `LPT¹` ... - with or without an extension, Windows
/// opens the device, not a file (`NUL.pdf`).
fn is_windows_device_name(segment: &str) -> bool {
    let stem = segment
        .split('.')
        .next()
        .unwrap_or(segment)
        .trim_end_matches(' ');
    let upper = stem.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let mut chars = upper.chars();
    let prefix: String = chars.by_ref().take(3).collect();
    let (Some(digit), None) = (chars.next(), chars.next()) else {
        return false;
    };
    (prefix == "COM" || prefix == "LPT")
        && (digit.is_ascii_digit() || matches!(digit, '\u{b9}' | '\u{b2}' | '\u{b3}'))
}

fn has_pdf_extension(name: &str) -> bool {
    // By bytes: ".pdf" is ASCII, and a char boundary is not guaranteed 4
    // bytes from the end of an arbitrary name.
    let bytes = name.as_bytes();
    bytes.len() > 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".pdf")
}

/// Step 1: the text of the relative path. On success, its segments.
/// Touches no file.
pub fn check_relative_path(relative: &str) -> Result<Vec<&str>, LocalDocumentError> {
    if relative.is_empty() || relative.len() > MAX_RELATIVE_PATH_BYTES {
        return Err(LocalDocumentError::InvalidPath);
    }
    if relative
        .chars()
        .any(|c| c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|'))
    {
        return Err(LocalDocumentError::InvalidPath);
    }
    if relative.starts_with(is_separator) {
        return Err(LocalDocumentError::InvalidPath);
    }
    let segments: Vec<&str> = relative.split(is_separator).collect();
    for segment in &segments {
        if segment.is_empty()
            || *segment == "."
            || *segment == ".."
            || segment.ends_with('.')
            || segment.ends_with(' ')
            || segment.starts_with(' ')
            || is_windows_device_name(segment)
        {
            return Err(LocalDocumentError::InvalidPath);
        }
    }
    let last = segments.last().ok_or(LocalDocumentError::InvalidPath)?;
    if !has_pdf_extension(last) {
        return Err(LocalDocumentError::NotPdf);
    }
    Ok(segments)
}

/// The folder itself: an absolute path to an existing directory, as its
/// canonical path. The part of steps 1-3 that does not look at a file - also
/// what the settings screen checks before it stores the folder
/// ([`check_document_root`]). Blocking (file IO).
fn canonical_document_root(root: &Path) -> Result<PathBuf, LocalDocumentError> {
    if !root.is_absolute() {
        return Err(LocalDocumentError::RootUnavailable);
    }
    let canonical = std::fs::canonicalize(root).map_err(|_| LocalDocumentError::RootUnavailable)?;
    if !canonical.is_dir() {
        return Err(LocalDocumentError::RootUnavailable);
    }
    Ok(canonical)
}

/// Is `root` usable as the documents folder (absolute, an existing
/// directory)? For checking a value before it is stored; every open checks
/// the folder again. Blocking (file IO).
pub fn check_document_root(root: &Path) -> Result<(), LocalDocumentError> {
    canonical_document_root(root).map(|_| ())
}

/// Steps 1-3: where `relative` is, if it is a `.pdf` inside `root`.
/// `root: None` = no folder configured.
pub fn resolve_local_document(
    root: Option<&Path>,
    relative: &str,
) -> Result<ResolvedDocument, LocalDocumentError> {
    let root = root.ok_or(LocalDocumentError::NotConfigured)?;
    // The text first: a refused path never reaches the file system, whatever
    // the folder's state.
    let segments = check_relative_path(relative)?;
    let canonical_root = canonical_document_root(root)?;
    let mut candidate = canonical_root.clone();
    for segment in &segments {
        // One checked name at a time: `push` with a plain name can only go
        // one level down (an absolute or prefixed argument would REPLACE the
        // path - step 1 has refused those).
        candidate.push(segment);
    }
    let canonical = std::fs::canonicalize(&candidate).map_err(|_| LocalDocumentError::NotFound)?;
    // Component-wise: `docs2\a.pdf` does not start with `docs`.
    if !canonical.starts_with(&canonical_root) || canonical == canonical_root {
        return Err(LocalDocumentError::OutsideRoot);
    }
    // The real name, after links: `a.pdf` -> `notes.txt` is not a PDF name.
    let real_name = canonical
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(LocalDocumentError::NotFound)?;
    if !has_pdf_extension(real_name) {
        return Err(LocalDocumentError::NotPdf);
    }
    Ok(ResolvedDocument {
        path: canonical,
        file_name: segments.last().copied().unwrap_or_default().to_string(),
    })
}

/// Step 4's first half: open the resolved file and check, from the handle
/// (what is measured is what is read), that it is a regular file within the
/// size limit.
fn open_checked(
    root: Option<&Path>,
    relative: &str,
    max_bytes: u64,
) -> Result<(ResolvedDocument, std::fs::File, u64), LocalDocumentError> {
    let resolved = resolve_local_document(root, relative)?;
    let file = std::fs::File::open(&resolved.path).map_err(|_| LocalDocumentError::NotFound)?;
    let metadata = file.metadata().map_err(|_| LocalDocumentError::NotFound)?;
    if !metadata.is_file() {
        return Err(LocalDocumentError::NotFound);
    }
    if metadata.len() > max_bytes {
        return Err(LocalDocumentError::TooLarge);
    }
    Ok((resolved, file, metadata.len()))
}

/// All four steps without reading the body: is `relative` a PDF inside
/// `root`, at most `max_bytes`? Reads only the first bytes (the magic). For
/// answering "can this be opened" before a window is made; the read that
/// serves it runs [`read_local_document`] again. Blocking (file IO).
pub fn probe_local_document(
    root: Option<&Path>,
    relative: &str,
    max_bytes: u64,
) -> Result<ResolvedDocument, LocalDocumentError> {
    let (resolved, mut file, _) = open_checked(root, relative, max_bytes)?;
    let mut head = [0u8; PDF_MAGIC.len()];
    file.read_exact(&mut head)
        .map_err(|_| LocalDocumentError::NotPdf)?;
    if head != PDF_MAGIC {
        return Err(LocalDocumentError::NotPdf);
    }
    Ok(resolved)
}

/// All four steps: the bytes of the PDF at `relative` inside `root`, at most
/// `max_bytes`. Blocking (file IO) - call it off the async runtime.
pub fn read_local_document(
    root: Option<&Path>,
    relative: &str,
    max_bytes: u64,
) -> Result<LocalDocument, LocalDocumentError> {
    let (resolved, file, len) = open_checked(root, relative, max_bytes)?;
    let mut bytes = Vec::with_capacity(usize::try_from(len).unwrap_or(0));
    // `take(max + 1)`: a file that grew after `metadata` is still bounded.
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| LocalDocumentError::NotFound)?;
    if bytes.len() as u64 > max_bytes {
        return Err(LocalDocumentError::TooLarge);
    }
    if !bytes.starts_with(PDF_MAGIC) {
        return Err(LocalDocumentError::NotPdf);
    }
    Ok(LocalDocument {
        path: resolved.path,
        file_name: resolved.file_name,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const PDF: &[u8] = b"%PDF-1.7\n%%EOF\n";

    /// `<tmp>/docs` (the root, with `a.pdf` and `sub/b.pdf`), a sibling
    /// `<tmp>/docs2/c.pdf` whose name only shares the prefix, and
    /// `<tmp>/secret.pdf` outside.
    struct Fixture {
        _tmp: tempfile::TempDir,
        base: PathBuf,
        root: PathBuf,
    }

    fn fixture() -> Fixture {
        let tmp = tempfile::tempdir().expect("tempdir");
        let base = tmp.path().to_path_buf();
        let root = base.join("docs");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::create_dir_all(base.join("docs2")).unwrap();
        fs::write(root.join("a.pdf"), PDF).unwrap();
        fs::write(root.join("sub").join("b.pdf"), PDF).unwrap();
        fs::write(root.join("notes.txt"), b"plain").unwrap();
        fs::write(base.join("docs2").join("c.pdf"), PDF).unwrap();
        fs::write(base.join("secret.pdf"), PDF).unwrap();
        Fixture {
            _tmp: tmp,
            base,
            root,
        }
    }

    fn resolve(f: &Fixture, relative: &str) -> Result<ResolvedDocument, LocalDocumentError> {
        resolve_local_document(Some(&f.root), relative)
    }

    fn read(f: &Fixture, relative: &str) -> Result<LocalDocument, LocalDocumentError> {
        read_local_document(Some(&f.root), relative, DEFAULT_MAX_DOCUMENT_BYTES)
    }

    /// The text rule's cases, shared with `@banto/admin-core`'s
    /// `checkLocalDocumentPath` (`packages/admin-core/tests/localDocument.test.ts`
    /// reads the same file): change the rule on both sides together.
    #[test]
    fn the_text_rule_matches_the_shared_fixture() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../testdata/local-document-paths.json"))
                .expect("fixture json");
        let cases = fixture["cases"].as_array().expect("cases");
        assert!(cases.len() > 80, "the fixture lost its cases");
        for case in cases {
            let path = case["path"].as_str().expect("path");
            let got = match check_relative_path(path) {
                Ok(_) => "ok",
                Err(error) => error.code(),
            };
            assert_eq!(got, case["expect"].as_str().expect("expect"), "{path:?}");
        }
    }

    #[test]
    fn a_pdf_in_the_folder_and_in_a_subfolder_opens() {
        let f = fixture();
        let canonical_root = fs::canonicalize(&f.root).unwrap();
        let a = resolve(&f, "a.pdf").unwrap();
        assert_eq!(a.path, canonical_root.join("a.pdf"));
        assert_eq!(a.file_name, "a.pdf");
        // Both separators, on every OS.
        for relative in ["sub/b.pdf", "sub\\b.pdf"] {
            let b = resolve(&f, relative).unwrap();
            assert_eq!(b.path, canonical_root.join("sub").join("b.pdf"));
            assert_eq!(b.file_name, "b.pdf");
        }
        assert_eq!(read(&f, "sub/b.pdf").unwrap().bytes, PDF);
    }

    #[test]
    fn not_configured_when_there_is_no_folder() {
        assert_eq!(
            resolve_local_document(None, "a.pdf"),
            Err(LocalDocumentError::NotConfigured)
        );
        assert_eq!(
            read_local_document(None, "a.pdf", DEFAULT_MAX_DOCUMENT_BYTES),
            Err(LocalDocumentError::NotConfigured)
        );
        assert_eq!(document_root_from_setting(None), None);
        assert_eq!(document_root_from_setting(Some("")), None);
        assert_eq!(document_root_from_setting(Some("  \t")), None);
        assert_eq!(
            document_root_from_setting(Some(" /srv/docs ")),
            Some(PathBuf::from("/srv/docs"))
        );
    }

    #[test]
    fn a_folder_that_is_relative_missing_or_a_file_is_unavailable() {
        let f = fixture();
        for root in [
            PathBuf::from("docs"),
            PathBuf::from(""),
            f.base.join("no-such-folder"),
            f.root.join("a.pdf"),
        ] {
            assert_eq!(
                resolve_local_document(Some(&root), "a.pdf"),
                Err(LocalDocumentError::RootUnavailable),
                "root {root:?}"
            );
        }
    }

    #[test]
    fn check_document_root_accepts_only_an_absolute_existing_folder() {
        let f = fixture();
        assert_eq!(check_document_root(&f.root), Ok(()));
        for root in [
            PathBuf::from("docs"),
            PathBuf::from(""),
            f.base.join("no-such-folder"),
            f.root.join("a.pdf"),
        ] {
            assert_eq!(
                check_document_root(&root),
                Err(LocalDocumentError::RootUnavailable),
                "root {root:?}"
            );
        }
    }

    #[test]
    fn dot_dot_segments_are_refused_before_the_file_system() {
        let f = fixture();
        for relative in [
            "../secret.pdf",
            "..\\secret.pdf",
            "sub/../../secret.pdf",
            "sub\\..\\..\\secret.pdf",
            "sub/../a.pdf",
            "./a.pdf",
            "sub/./b.pdf",
            "..",
            "../docs2/c.pdf",
            // Windows drops trailing dots and spaces: these would be `..`.
            ".. /secret.pdf",
            "..../secret.pdf",
            "sub./b.pdf",
            "a.pdf.",
            "a.pdf ",
        ] {
            assert_eq!(
                resolve(&f, relative),
                Err(LocalDocumentError::InvalidPath),
                "{relative:?}"
            );
        }
    }

    #[test]
    fn absolute_drive_unc_and_verbatim_paths_are_refused() {
        let f = fixture();
        let secret = f.base.join("secret.pdf");
        let secret = secret.to_str().unwrap();
        for relative in [
            secret,
            "/etc/a.pdf",
            "\\a.pdf",
            "//server/share/a.pdf",
            "\\\\server\\share\\a.pdf",
            "\\\\?\\C:\\docs\\a.pdf",
            "\\\\.\\C:\\docs\\a.pdf",
            "\\??\\C:\\docs\\a.pdf",
            "C:\\docs\\a.pdf",
            "C:/docs/a.pdf",
            // Drive-relative.
            "C:a.pdf",
            "c:a.pdf",
            "sub/C:a.pdf",
            // An NTFS alternate data stream.
            "a.pdf:hidden.pdf",
            "a.pdf::$DATA.pdf",
            "file:///C:/docs/a.pdf",
        ] {
            assert_eq!(
                resolve(&f, relative),
                Err(LocalDocumentError::InvalidPath),
                "{relative:?}"
            );
        }
    }

    #[test]
    fn empty_nul_control_wildcard_and_overlong_paths_are_refused() {
        let f = fixture();
        let overlong = format!("{}.pdf", "a".repeat(MAX_RELATIVE_PATH_BYTES));
        for relative in [
            "",
            "a.pdf\0",
            "a\0.pdf",
            "a.pdf\0.txt",
            "sub/\nb.pdf",
            "a\t.pdf",
            "*.pdf",
            "a?.pdf",
            "a<.pdf",
            "a>.pdf",
            "\"a\".pdf",
            "a|b.pdf",
            "sub//b.pdf",
            "sub/",
            " a.pdf",
            overlong.as_str(),
        ] {
            assert_eq!(
                resolve(&f, relative),
                Err(LocalDocumentError::InvalidPath),
                "{relative:?}"
            );
        }
    }

    #[test]
    fn windows_device_names_are_refused() {
        let f = fixture();
        for relative in [
            "NUL.pdf",
            "nul.pdf",
            "CON.pdf",
            "con.tar.pdf",
            "sub/AUX.pdf",
            "PRN.pdf",
            "COM1.pdf",
            "lpt9.pdf",
            "COM\u{b9}.pdf",
            "NUL/a.pdf",
            "CONIN$.pdf",
        ] {
            assert_eq!(
                resolve(&f, relative),
                Err(LocalDocumentError::InvalidPath),
                "{relative:?}"
            );
        }
        // Names that only look alike are ordinary files.
        for name in ["COM10.pdf", "CONSOLE.pdf", "nulls.pdf", "COM.pdf"] {
            assert_eq!(check_relative_path(name), Ok(vec![name]), "{name:?}");
        }
    }

    #[test]
    fn only_a_pdf_extension_is_accepted_in_any_case() {
        let f = fixture();
        fs::write(f.root.join("UPPER.PDF"), PDF).unwrap();
        fs::write(f.root.join("Mixed.PdF"), PDF).unwrap();
        assert!(resolve(&f, "UPPER.PDF").is_ok());
        assert!(resolve(&f, "Mixed.PdF").is_ok());
        for relative in [
            "notes.txt",
            "a",
            "a.pdfx",
            "a.pdf.exe",
            "a.pd",
            "apdf",
            ".pdf",
            "sub",
            "a.pdf/b.txt",
            "a.ｐｄｆ",
        ] {
            assert_eq!(
                resolve(&f, relative),
                Err(LocalDocumentError::NotPdf),
                "{relative:?}"
            );
        }
    }

    #[test]
    fn percent_encoding_is_not_decoded() {
        let f = fixture();
        // `%2e%2e` is a folder literally named `%2e%2e` (absent), `%5c` and
        // `%2f` are ordinary characters of a name - never `..`, `\` or `/`.
        for relative in [
            "%2e%2e/secret.pdf",
            "%2E%2E%2Fsecret.pdf",
            "%2e%2e%5csecret.pdf",
            "sub%5cb.pdf",
            "sub%2fb.pdf",
            "..%2fsecret.pdf",
            "%252e%252e/secret.pdf",
            "a.pdf%00.txt.pdf",
        ] {
            assert_eq!(
                resolve(&f, relative),
                Err(LocalDocumentError::NotFound),
                "{relative:?}"
            );
        }
        // A real file whose name has a `%` opens under exactly that name.
        fs::write(f.root.join("100%2e.pdf"), PDF).unwrap();
        assert!(resolve(&f, "100%2e.pdf").is_ok());
    }

    #[test]
    fn a_sibling_folder_sharing_the_name_prefix_is_outside() {
        let f = fixture();
        // No relative path reaches `docs2` (it needs `..`), so compare the
        // way `resolve_local_document` does: by components, not by text.
        let canonical_root = fs::canonicalize(&f.root).unwrap();
        let sibling = fs::canonicalize(f.base.join("docs2").join("c.pdf")).unwrap();
        assert!(sibling
            .to_str()
            .unwrap()
            .starts_with(canonical_root.to_str().unwrap()));
        assert!(!sibling.starts_with(&canonical_root));
        assert_eq!(
            resolve(&f, "../docs2/c.pdf"),
            Err(LocalDocumentError::InvalidPath)
        );
        // And with `docs2` as the root, `docs` is just as far away.
        let docs2 = f.base.join("docs2");
        assert!(resolve_local_document(Some(&docs2), "c.pdf").is_ok());
        assert_eq!(
            resolve_local_document(Some(&docs2), "a.pdf"),
            Err(LocalDocumentError::NotFound)
        );
    }

    #[test]
    fn missing_files_and_folders_are_not_found() {
        let f = fixture();
        fs::create_dir(f.root.join("folder.pdf")).unwrap();
        assert_eq!(resolve(&f, "nope.pdf"), Err(LocalDocumentError::NotFound));
        assert_eq!(resolve(&f, "nope/a.pdf"), Err(LocalDocumentError::NotFound));
        // A directory named like a PDF resolves, but is not a file to read.
        assert_eq!(read(&f, "folder.pdf"), Err(LocalDocumentError::NotFound));
    }

    #[test]
    fn the_content_must_start_with_the_pdf_magic_bytes() {
        let f = fixture();
        fs::write(f.root.join("page.pdf"), b"<html><script>1</script></html>").unwrap();
        fs::write(f.root.join("empty.pdf"), b"").unwrap();
        fs::write(f.root.join("late.pdf"), b"\n%PDF-1.7").unwrap();
        for relative in ["page.pdf", "empty.pdf", "late.pdf"] {
            assert_eq!(
                read(&f, relative),
                Err(LocalDocumentError::NotPdf),
                "{relative:?}"
            );
            assert_eq!(
                probe_local_document(Some(&f.root), relative, DEFAULT_MAX_DOCUMENT_BYTES),
                Err(LocalDocumentError::NotPdf),
                "{relative:?}"
            );
        }
        assert_eq!(
            probe_local_document(Some(&f.root), "a.pdf", DEFAULT_MAX_DOCUMENT_BYTES),
            resolve(&f, "a.pdf")
        );
    }

    #[test]
    fn a_file_over_the_limit_is_too_large() {
        let f = fixture();
        let len = PDF.len() as u64;
        assert!(read_local_document(Some(&f.root), "a.pdf", len).is_ok());
        assert_eq!(
            read_local_document(Some(&f.root), "a.pdf", len - 1),
            Err(LocalDocumentError::TooLarge)
        );
        assert_eq!(
            probe_local_document(Some(&f.root), "a.pdf", len - 1),
            Err(LocalDocumentError::TooLarge)
        );
    }

    #[test]
    fn outside_root_is_reported_as_not_found() {
        assert_eq!(LocalDocumentError::OutsideRoot.code(), "not-found");
        assert_eq!(LocalDocumentError::NotFound.code(), "not-found");
        let codes: Vec<&str> = [
            LocalDocumentError::NotConfigured,
            LocalDocumentError::RootUnavailable,
            LocalDocumentError::InvalidPath,
            LocalDocumentError::NotPdf,
            LocalDocumentError::TooLarge,
        ]
        .iter()
        .map(|e| e.code())
        .collect();
        assert_eq!(
            codes,
            [
                "not-configured",
                "root-unavailable",
                "invalid-path",
                "not-pdf",
                "too-large"
            ]
        );
    }

    /// A link to a file. `None` (with the reason printed) where this process
    /// may not create one: Windows without Developer Mode or the
    /// `SeCreateSymbolicLink` privilege.
    fn symlink_file(target: &Path, link: &Path) -> Option<()> {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, link);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(target, link);
        match made {
            Ok(()) => Some(()),
            Err(err) => {
                eprintln!("SKIPPED: cannot create a file symlink here ({err})");
                None
            }
        }
    }

    /// A link to a directory: a symlink on Unix, a junction on Windows
    /// (`mklink /J` needs no privilege, so this one runs on every Windows
    /// machine and CI runner).
    fn link_dir(target: &Path, link: &Path) -> Option<()> {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).ok()
        }
        #[cfg(windows)]
        {
            let status = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(link)
                .arg(target)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            match status {
                Ok(s) if s.success() => Some(()),
                other => {
                    eprintln!("SKIPPED: cannot create a junction here ({other:?})");
                    None
                }
            }
        }
    }

    #[test]
    fn a_file_symlink_pointing_outside_the_folder_is_refused() {
        let f = fixture();
        if symlink_file(&f.base.join("secret.pdf"), &f.root.join("link.pdf")).is_none() {
            return;
        }
        assert_eq!(
            resolve(&f, "link.pdf"),
            Err(LocalDocumentError::OutsideRoot)
        );
        assert_eq!(read(&f, "link.pdf"), Err(LocalDocumentError::OutsideRoot));
        // To the sibling whose name shares the prefix: still outside.
        if symlink_file(&f.base.join("docs2").join("c.pdf"), &f.root.join("c.pdf")).is_some() {
            assert_eq!(resolve(&f, "c.pdf"), Err(LocalDocumentError::OutsideRoot));
        }
    }

    #[test]
    fn a_file_symlink_inside_the_folder_follows_the_real_name() {
        let f = fixture();
        // To a PDF inside: fine, and what is read is the target.
        if symlink_file(&f.root.join("sub").join("b.pdf"), &f.root.join("alias.pdf")).is_none() {
            return;
        }
        assert_eq!(read(&f, "alias.pdf").unwrap().bytes, PDF);
        // A PDF name that points at a non-PDF name inside: refused.
        if symlink_file(&f.root.join("notes.txt"), &f.root.join("notes.pdf")).is_some() {
            assert_eq!(resolve(&f, "notes.pdf"), Err(LocalDocumentError::NotPdf));
        }
    }

    #[test]
    fn a_directory_link_or_junction_pointing_outside_the_folder_is_refused() {
        let f = fixture();
        // `docs/out` -> `<tmp>` (the parent, where secret.pdf is).
        if link_dir(&f.base, &f.root.join("out")).is_none() {
            return;
        }
        assert_eq!(
            resolve(&f, "out/secret.pdf"),
            Err(LocalDocumentError::OutsideRoot)
        );
        assert_eq!(
            read(&f, "out/secret.pdf"),
            Err(LocalDocumentError::OutsideRoot)
        );
        // `docs/twin` -> `<tmp>/docs2`: the prefix-sharing sibling.
        if link_dir(&f.base.join("docs2"), &f.root.join("twin")).is_some() {
            assert_eq!(
                resolve(&f, "twin/c.pdf"),
                Err(LocalDocumentError::OutsideRoot)
            );
        }
        // A link that comes back inside is inside.
        if link_dir(&f.root.join("sub"), &f.root.join("loop")).is_some() {
            assert!(resolve(&f, "loop/b.pdf").is_ok());
        }
    }

    #[test]
    fn a_root_that_is_itself_a_link_serves_its_target_only() {
        let f = fixture();
        // The configured folder may be a junction (e.g. to another drive):
        // the canonical root is its target, and the bound is that target.
        let via = f.base.join("via");
        if link_dir(&f.root, &via).is_none() {
            return;
        }
        assert!(resolve_local_document(Some(&via), "a.pdf").is_ok());
        assert_eq!(
            resolve_local_document(Some(&via), "../secret.pdf"),
            Err(LocalDocumentError::InvalidPath)
        );
    }
}
