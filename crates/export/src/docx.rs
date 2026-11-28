//! Native `.docx` writer (ADR-008 §2).
use hm_store::model::Worksheet;

use crate::content::Engines;
use crate::{AssetSource, DocxOutput, ExportError, Variant};

pub(crate) fn export(
    _ws: &Worksheet,
    _variant: Variant,
    _assets: &dyn AssetSource,
    _engines: &Engines,
) -> Result<DocxOutput, ExportError> {
    Err(ExportError::DocxPackage { detail: "todo".into() })
}
