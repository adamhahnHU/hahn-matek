//! Embedded OLE equation objects (`word/embeddings/oleObject*.bin`, ADR-012).
//!
//! The object is an OLE compound file (opened with the `cfb` crate). A TeX annotation stream, when a MathType
//! version stored one, wins; otherwise the `Equation Native` stream is decoded by [`super::mtef`].

use std::io::{Cursor, Read};

use super::mtef::{self, MtefError};

const MAX_STREAM: u64 = 4 << 20;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OleError {
    #[error("not an OLE compound file")]
    NotCompound,
    #[error("no equation stream")]
    NoEquation,
    #[error(transparent)]
    Mtef(#[from] MtefError),
}

/// `ProgID`s of equation objects (`Equation.3`, `Equation.DSMT4`, `Equation.DSMT36` …).
pub fn is_equation_prog_id(prog_id: &str) -> bool {
    let p = prog_id.trim();
    p.starts_with("Equation.") || p.starts_with("MathType")
}

/// Raw LaTeX of the equation stored in an OLE object.
pub fn equation_latex(ole_bytes: &[u8]) -> Result<String, OleError> {
    let mut cf = cfb::CompoundFile::open(Cursor::new(ole_bytes)).map_err(|_| OleError::NotCompound)?;
    let entries: Vec<(String, std::path::PathBuf, bool)> = cf
        .walk()
        .map(|e| (e.name().to_string(), e.path().to_path_buf(), e.is_stream()))
        .collect();
    // MathType annotations (TeX translation stored next to the MTEF data by some versions)
    for (name, path, is_stream) in &entries {
        let lower = name.to_ascii_lowercase();
        if *is_stream
            && (lower.contains("latex") || lower == "tex" || lower.ends_with(" tex"))
            && let Some(bytes) = read_stream(&mut cf, path)
            && let Some(tex) = tex_annotation(&bytes)
        {
            return Ok(tex);
        }
    }
    let native = entries
        .iter()
        .find(|(name, _, s)| {
            *s && name
                .trim_start_matches('\u{1}')
                .eq_ignore_ascii_case("Equation Native")
        })
        .ok_or(OleError::NoEquation)?;
    let bytes = read_stream(&mut cf, &native.1).ok_or(OleError::NoEquation)?;
    Ok(mtef::decode_equation_native(&bytes)?)
}

fn read_stream(cf: &mut cfb::CompoundFile<Cursor<&[u8]>>, path: &std::path::Path) -> Option<Vec<u8>> {
    let stream = cf.open_stream(path).ok()?;
    let mut buf = Vec::new();
    stream.take(MAX_STREAM).read_to_end(&mut buf).ok()?;
    Some(buf)
}

/// `$…$`, `\[…\]` or bare TeX text → the formula.
fn tex_annotation(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let t = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    let t = t
        .strip_prefix("$$")
        .and_then(|s| s.strip_suffix("$$"))
        .or_else(|| t.strip_prefix('$').and_then(|s| s.strip_suffix('$')))
        .or_else(|| t.strip_prefix("\\[").and_then(|s| s.strip_suffix("\\]")))
        .or_else(|| t.strip_prefix("\\(").and_then(|s| s.strip_suffix("\\)")))
        .unwrap_or(t);
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Test support: an OLE compound file holding the given streams (`"/Equation Native"` …).
#[doc(hidden)]
pub fn build_compound<D: AsRef<[u8]>>(streams: &[(&str, D)]) -> std::io::Result<Vec<u8>> {
    use std::io::Write;
    let mut cf = cfb::CompoundFile::create(Cursor::new(Vec::new()))?;
    for (path, data) in streams {
        let mut s = cf.create_stream(path)?;
        s.write_all(data.as_ref())?;
    }
    cf.flush()?;
    Ok(cf.into_inner().into_inner())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::docx_import::mtef::build::{equation_native, v3};

    #[test]
    fn decodes_equation_native_inside_a_compound_file() {
        let mtef = [v3::HEADER.as_slice(), &v3::line(&v3::var('y')), &[v3::END]].concat();
        let ole = build_compound(&[("/Equation Native", &equation_native(&mtef))]).unwrap();
        assert_eq!(equation_latex(&ole).unwrap(), "y");
    }

    #[test]
    fn tex_annotation_wins_and_failures_are_typed() {
        let ole = build_compound(&[
            ("/Equation Native", b"broken".as_slice()),
            ("/LaTeX", b"$\\frac{a}{b}$".as_slice()),
        ])
        .unwrap();
        assert_eq!(equation_latex(&ole).unwrap(), "\\frac{a}{b}");
        assert_eq!(equation_latex(b"not ole"), Err(OleError::NotCompound));
        let ole = build_compound(&[("/Contents", b"x".as_slice())]).unwrap();
        assert_eq!(equation_latex(&ole), Err(OleError::NoEquation));
        assert!(is_equation_prog_id("Equation.3"));
        assert!(is_equation_prog_id("Equation.DSMT4"));
        assert!(!is_equation_prog_id("Excel.Sheet.8"));
    }
}
