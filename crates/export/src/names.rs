//! Suggested export file names (ASCII only, safe on every file system), e.g. `10B_masodfoku_TZ_A.pdf`.

use hm_store::model::{PrintPrefs, Worksheet, group_label};

use crate::Variant;

/// Folds Hungarian (and other Latin) letters to ASCII: `ő` → `o`, `Ű` → `U`, `ß` → `ss`. Other characters are
/// dropped or mapped to `_` by the caller.
pub(crate) fn ascii_fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let m: &str = match c {
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' => "a",
            'Á' | 'À' | 'Â' | 'Ä' | 'Ã' | 'Å' | 'Ā' | 'Ă' | 'Ą' => "A",
            'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "e",
            'É' | 'È' | 'Ê' | 'Ë' | 'Ē' | 'Ė' | 'Ę' | 'Ě' => "E",
            'í' | 'ì' | 'î' | 'ï' | 'ī' => "i",
            'Í' | 'Ì' | 'Î' | 'Ï' | 'Ī' => "I",
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ő' | 'ø' | 'ō' => "o",
            'Ó' | 'Ò' | 'Ô' | 'Ö' | 'Õ' | 'Ő' | 'Ø' | 'Ō' => "O",
            'ú' | 'ù' | 'û' | 'ü' | 'ű' | 'ū' | 'ů' => "u",
            'Ú' | 'Ù' | 'Û' | 'Ü' | 'Ű' | 'Ū' | 'Ů' => "U",
            'ç' | 'č' | 'ć' => "c",
            'Ç' | 'Č' | 'Ć' => "C",
            'š' | 'ś' => "s",
            'Š' | 'Ś' => "S",
            'ž' | 'ź' | 'ż' => "z",
            'Ž' | 'Ź' | 'Ż' => "Z",
            'ñ' | 'ń' | 'ň' => "n",
            'Ñ' | 'Ń' | 'Ň' => "N",
            'ř' => "r",
            'Ř' => "R",
            'ý' | 'ÿ' => "y",
            'Ý' => "Y",
            'ł' => "l",
            'Ł' => "L",
            'ß' => "ss",
            _ => {
                out.push(c);
                continue;
            }
        };
        out.push_str(m);
    }
    out
}

/// Words that never make a good file-name keyword.
const SKIP_WORDS: [&str; 10] = [
    "tz",
    "gy",
    "temazaro",
    "dolgozat",
    "gyakorlo",
    "feladatsor",
    "feladatlap",
    "es",
    "a",
    "az",
];

/// Suggested file name for a sheet: `<class>_<keyword>_<TZ|GY>[_<A|B|…>][_megoldas].<ext>`, ASCII only,
/// e.g. `"10.B - Másodfokú egyenletek és geometria TZ"` → `10B_masodfoku_TZ_A.pdf`. The version letter is only
/// added when the worksheet has ≥ 2 versions.
pub fn suggested_file_name(ws: &Worksheet, variant: Variant, ext: &str) -> String {
    suggested_file_name_with(ws, variant, ext, None)
}

/// Like [`suggested_file_name`], with the document type's file code taken from the print preferences (ADR-018).
pub fn suggested_file_name_with(
    ws: &Worksheet,
    variant: Variant,
    ext: &str,
    prefs: Option<&PrintPrefs>,
) -> String {
    let folded = ascii_fold(&ws.title);
    let tokens: Vec<&str> = folded
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    let mut parts: Vec<String> = Vec::new();
    let mut rest = &tokens[..];
    // Class such as `10.B`, `9. c`, `11A`, `12.Ny`.
    if let Some(first) = rest.first() {
        let digits: String = first.chars().take_while(char::is_ascii_digit).collect();
        let suffix = &first[digits.len()..];
        if let Ok(grade) = digits.parse::<u8>()
            && (5..=13).contains(&grade)
        {
            if suffix.len() == 1 && suffix.chars().all(|c| c.is_ascii_alphabetic()) {
                parts.push(format!("{grade}{}", suffix.to_ascii_uppercase()));
                rest = &rest[1..];
            } else if suffix.is_empty() {
                match rest.get(1) {
                    Some(letter)
                        if letter.len() <= 2
                            && letter.chars().all(|c| c.is_ascii_alphabetic())
                            && !["tz", "gy"].contains(&letter.to_ascii_lowercase().as_str()) =>
                    {
                        parts.push(format!("{grade}{}", letter.to_ascii_uppercase()));
                        rest = &rest[2..];
                    }
                    _ => {
                        parts.push(grade.to_string());
                        rest = &rest[1..];
                    }
                }
            }
        }
    }
    if let Some(word) = rest
        .iter()
        .map(|t| t.to_ascii_lowercase())
        .find(|t| t.len() > 1 && !SKIP_WORDS.contains(&t.as_str()))
    {
        let word: String = word.chars().take(24).collect();
        parts.push(word);
    }
    if parts.is_empty() {
        parts.push("feladatlap".to_string());
    }
    let code = match prefs {
        Some(p) if p.doc_types.iter().any(|d| d.id == ws.doc_type) => {
            p.doc_type(&ws.doc_type).file_code.clone()
        }
        _ => hm_store::model::default_file_code(&ws.doc_type),
    };
    parts.push(code);
    if let Some(label) = group_label(variant.group, ws.doc.groups.len()) {
        parts.push(label);
    }
    if variant.is_solutions() {
        parts.push("megoldas".to_string());
    }
    let ext: String = ext
        .trim_start_matches('.')
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    if ext.is_empty() {
        parts.join("_")
    } else {
        format!("{}.{}", parts.join("_"), ext.to_ascii_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use hm_store::model::{DocType, SheetGroup, Worksheet, WorksheetDoc};

    use super::*;

    fn ws(title: &str, doc_type: DocType) -> Worksheet {
        Worksheet {
            id: None,
            uuid: "u".into(),
            title: title.into(),
            doc_type,
            doc: WorksheetDoc {
                groups: vec![SheetGroup::new(), SheetGroup::new()],
                ..WorksheetDoc::default()
            },
            is_draft: true,
            updated_at: None,
        }
    }

    #[test]
    fn folds_hungarian_letters() {
        assert_eq!(ascii_fold("ő ű Ő Ű á é í ó ö ú ü"), "o u O U a e i o o u u");
        assert_eq!(ascii_fold("Győző tűzőgépe"), "Gyozo tuzogepe");
    }

    #[test]
    fn spec_example_name() {
        let w = ws("10.B - Másodfokú egyenletek és geometria TZ", DocType::Temazaro);
        let a = Variant::student(0);
        assert_eq!(suggested_file_name(&w, a, "pdf"), "10B_masodfoku_TZ_A.pdf");
        let b = Variant::solutions(1);
        assert_eq!(
            suggested_file_name(&w, b, ".docx"),
            "10B_masodfoku_TZ_B_megoldas.docx"
        );
    }

    #[test]
    fn other_titles() {
        let g = Variant::student(0);
        assert_eq!(
            suggested_file_name(&ws("Őszi ismétlés – törtek", DocType::Gyakorlo), g, "pdf"),
            "oszi_GY_A.pdf"
        );
        assert_eq!(
            suggested_file_name(&ws("9. c Témazáró: Űrtartalom", DocType::Temazaro), g, "pdf"),
            "9C_urtartalom_TZ_A.pdf"
        );
        assert_eq!(
            suggested_file_name(&ws("", DocType::Temazaro), g, "pdf"),
            "feladatlap_TZ_A.pdf"
        );
        assert_eq!(
            suggested_file_name(&ws("11A trigonometria", DocType::Temazaro), g, "pdf"),
            "11A_trigonometria_TZ_A.pdf"
        );
        let name = suggested_file_name(&ws("Ünnepi \"feladat\" / próba?*", DocType::Gyakorlo), g, "pdf");
        assert!(
            name.is_ascii() && !name.contains(['/', '"', '?', '*', ' ']),
            "{name}"
        );
    }

    #[test]
    fn single_version_has_no_letter_and_third_version_is_c() {
        let mut w = ws("10.B - Másodfokú egyenletek TZ", DocType::Temazaro);
        w.doc.groups.truncate(1);
        assert_eq!(
            suggested_file_name(&w, Variant::student(0), "pdf"),
            "10B_masodfoku_TZ.pdf"
        );
        assert_eq!(
            suggested_file_name(&w, Variant::solutions(0), "pdf"),
            "10B_masodfoku_TZ_megoldas.pdf"
        );
        w.doc.groups.extend([SheetGroup::new(), SheetGroup::new()]);
        assert_eq!(
            suggested_file_name(&w, Variant::student(2), "docx"),
            "10B_masodfoku_TZ_C.docx"
        );
    }
}
