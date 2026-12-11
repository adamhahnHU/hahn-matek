//! Database codes of the model enums (the strings stored in CHECK-constrained TEXT columns).

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};

use crate::model::{
    ExamLevel, ExamPart, ExamSession, ExamVariant, SolutionOrigin, SourceCategory, SourceKind, Szint,
    TemakorFo, Tipus,
};

/// Enum ⇄ database code.
pub(crate) trait DbCode: Sized + Copy + 'static {
    const ALL: &'static [Self];
    fn db_code(self) -> &'static str;
    fn from_db_code(code: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|v| v.db_code() == code)
    }
}

macro_rules! db_code {
    ($ty:ty { $($variant:ident => $code:literal),+ $(,)? }) => {
        impl DbCode for $ty {
            const ALL: &'static [Self] = &[$(<$ty>::$variant),+];
            fn db_code(self) -> &'static str {
                match self { $(<$ty>::$variant => $code),+ }
            }
        }
    };
}

db_code!(TemakorFo {
    GondolkodasiModszerek => "gondolkodasi_modszerek",
    SzamelmeletAlgebra => "szamelmelet_algebra",
    FuggvenyekAnalizis => "fuggvenyek_analizis",
    Geometria => "geometria",
    ValoszinusegStatisztika => "valoszinuseg_statisztika",
});
db_code!(Szint { Kozepszint => "kozepszint", Emelt => "emelt" });
db_code!(Tipus { Gyakorlo => "gyakorlo", Temazaro => "temazaro", Beugro => "beugro" });
db_code!(SourceCategory {
    Tankonyv => "tankonyv",
    Feladatgyujtemeny => "feladatgyujtemeny",
    Erettsegi => "erettsegi",
    Sajat => "sajat",
    Egyeb => "egyeb",
});
db_code!(SourceKind { Textbook => "textbook", Erettsegi => "erettsegi", Own => "own", Worksheet => "worksheet" });
db_code!(ExamSession { Majus => "majus", Oktober => "oktober", Februar => "februar" });
db_code!(ExamLevel { Kozep => "kozep", Emelt => "emelt" });
db_code!(ExamVariant { Fo => "fo", Id => "id", Potlo => "potlo", Minta => "minta" });
db_code!(ExamPart { I => "I.", II => "II.", IIA => "II/A.", IIB => "II/B." });
db_code!(SolutionOrigin { Official => "official", Ai => "ai", Teacher => "teacher" });

/// Newtype that lets any [`DbCode`] enum be bound to / read from SQLite directly.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Code<T>(pub T);

impl<T: DbCode> ToSql for Code<T> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(ToSqlOutput::from(self.0.db_code()))
    }
}

impl<T: DbCode> FromSql for Code<T> {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let s = value.as_str()?;
        T::from_db_code(s)
            .map(Code)
            .ok_or_else(|| FromSqlError::Other(format!("unknown code {s:?}").into()))
    }
}

/// Reads an optional code column.
pub(crate) fn opt_code<T: DbCode>(row: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<Option<T>> {
    Ok(row.get::<_, Option<Code<T>>>(idx)?.map(|c| c.0))
}

/// Reads a required code column.
pub(crate) fn code<T: DbCode>(row: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<T> {
    Ok(row.get::<_, Code<T>>(idx)?.0)
}

/// Binds an optional code.
pub(crate) fn opt<T: DbCode>(v: Option<T>) -> Option<Code<T>> {
    v.map(Code)
}

/// Parses a JSON text column, mapping failures to a conversion error (reported as corrupt data).
pub(crate) fn json_col(row: &rusqlite::Row<'_>, idx: usize) -> rusqlite::Result<serde_json::Value> {
    let text: String = row.get(idx)?;
    serde_json::from_str(&text)
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Text, Box::new(e)))
}

pub(crate) fn opt_json_col(
    row: &rusqlite::Row<'_>,
    idx: usize,
) -> rusqlite::Result<Option<serde_json::Value>> {
    match row.get::<_, Option<String>>(idx)? {
        None => Ok(None),
        Some(text) => serde_json::from_str(&text).map(Some).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(idx, rusqlite::types::Type::Text, Box::new(e))
        }),
    }
}
