//! Minimal in-memory Typst [`World`]: one generated main source, virtual figure files, embedded fonts only
//! (no system font discovery, no file system, no packages, no network). The standard library and the font book are
//! built once per process and shared, so warm compiles cost only layout time.

use std::collections::HashMap;
use std::sync::OnceLock;

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

use crate::fonts::font_set;

/// Name of the main source in the virtual file system.
pub(crate) const MAIN_PATH: &str = "main.typ";

fn library() -> &'static LazyHash<Library> {
    static LIB: OnceLock<LazyHash<Library>> = OnceLock::new();
    LIB.get_or_init(|| LazyHash::new(Library::builder().build()))
}

/// Interns a project-rooted virtual path. Our paths are generated ASCII names (`main.typ`, `fig/3.svg`), so `None`
/// only signals a programming error and is mapped to an export error by the caller.
pub(crate) fn file_id(path: &str) -> Option<FileId> {
    let vpath = VirtualPath::new(path).ok()?;
    Some(RootedPath::new(VirtualRoot::Project, vpath).intern())
}

/// One compilation's world.
pub(crate) struct ExamWorld {
    main: Source,
    files: HashMap<FileId, Bytes>,
    today: Datetime,
}

impl ExamWorld {
    pub(crate) fn new(
        markup: String,
        files: Vec<(String, Vec<u8>)>,
        today: Datetime,
    ) -> Option<Self> {
        let main = Source::new(file_id(MAIN_PATH)?, markup);
        let mut map = HashMap::with_capacity(files.len());
        for (path, data) in files {
            map.insert(file_id(&path)?, Bytes::new(data));
        }
        Some(Self {
            main,
            files: map,
            today,
        })
    }

    pub(crate) fn main_source(&self) -> &Source {
        &self.main
    }
}

impl World for ExamWorld {
    fn library(&self) -> &LazyHash<Library> {
        library()
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &font_set().book
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else if self.files.contains_key(&id) {
            Err(FileError::NotSource)
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.main.id() {
            return Ok(Bytes::from_string(self.main.clone()));
        }
        self.files.get(&id).cloned().ok_or(FileError::AccessDenied)
    }

    fn font(&self, index: usize) -> Option<Font> {
        font_set().fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<typst::foundations::Duration>) -> Option<Datetime> {
        Some(self.today)
    }
}
