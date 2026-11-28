//! Domain vocabulary shared by the store, importers and IPC layer (SPEC §3.2–3.3).

use serde::{Deserialize, Serialize};

/// The five official NAT 2020 branches (`temakor_fo`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemakorFo {
    GondolkodasiModszerek,
    SzamelmeletAlgebra,
    FuggvenyekAnalizis,
    Geometria,
    ValoszinusegStatisztika,
}

impl TemakorFo {
    pub const ALL: [TemakorFo; 5] = [
        TemakorFo::GondolkodasiModszerek,
        TemakorFo::SzamelmeletAlgebra,
        TemakorFo::FuggvenyekAnalizis,
        TemakorFo::Geometria,
        TemakorFo::ValoszinusegStatisztika,
    ];

    /// Database / pack code.
    pub fn code(self) -> &'static str {
        match self {
            TemakorFo::GondolkodasiModszerek => "gondolkodasi_modszerek",
            TemakorFo::SzamelmeletAlgebra => "szamelmelet_algebra",
            TemakorFo::FuggvenyekAnalizis => "fuggvenyek_analizis",
            TemakorFo::Geometria => "geometria",
            TemakorFo::ValoszinusegStatisztika => "valoszinuseg_statisztika",
        }
    }

    /// Official Hungarian display name.
    pub fn label_hu(self) -> &'static str {
        match self {
            TemakorFo::GondolkodasiModszerek => {
                "Gondolkodási módszerek, halmazok, logika, kombinatorika, gráfok"
            }
            TemakorFo::SzamelmeletAlgebra => "Számelmélet és algebra",
            TemakorFo::FuggvenyekAnalizis => "Függvények és az analízis elemei",
            TemakorFo::Geometria => "Geometria, trigonometria és koordinátageometria",
            TemakorFo::ValoszinusegStatisztika => "Valószínűségszámítás és statisztika",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Szint {
    Kozepszint,
    Emelt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tipus {
    Gyakorlo,
    Temazaro,
    Beugro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceCategory {
    Tankonyv,
    Feladatgyujtemeny,
    Erettsegi,
    Sajat,
    Egyeb,
}

/// Status bar summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub problems: i64,
    pub sources: i64,
    pub inbox_pending: i64,
}
