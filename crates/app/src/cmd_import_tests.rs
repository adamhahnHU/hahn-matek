//! Unit tests of the import commands (`cmd_import.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write;
use std::sync::Mutex;

use base64::Engine as _;
use serde_json::{Value, json};

use super::IMPORT_PROGRESS_EVENT;
use crate::contracts::{PackPreview, WordImportResult};
use crate::{AppService, CommandError, EventSink, NoEvents};

#[derive(Default)]
struct Rec(Mutex<Vec<(String, Value)>>);
impl EventSink for Rec {
    fn emit(&self, name: &str, payload: Value) {
        self.0.lock().unwrap().push((name.to_string(), payload));
    }
}

fn svc() -> (AppService, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let s = AppService::open_in_memory_for_tests(&dir.path().join("assets")).unwrap();
    (s, dir)
}

fn zip_bytes(files: &[(&str, String)]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn pack(n: usize, text: &str) -> Vec<u8> {
    let manifest = json!({
        "schema_version": 1, "pack_id": "proba-csomag", "created_at": "2026-12-05T10:00:00Z",
        "source": {"id": "proba-forras", "title": "Próba feladatgyűjtemény", "short_label": "Próba",
                   "category": "feladatgyujtemeny"},
        "problem_count": n
    });
    let lines: String = (1..=n)
        .map(|i| {
            json!({"external_id": format!("{i}"), "evfolyam": 10, "szint": "kozepszint",
                   "temakor_fo": "szamelmelet_algebra", "nehezseg": 2, "tipus": "gyakorlo",
                   "statement_markdown_math": format!("{text} {i}: $x + {i} = 2{i}$")})
            .to_string()
                + "\n"
        })
        .collect();
    zip_bytes(&[("manifest.json", manifest.to_string()), ("problems.jsonl", lines)])
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

#[tokio::test]
async fn pack_preview_import_progress_and_duplicate_policy() {
    let (s, dir) = svc();
    let path = dir.path().join("p.hahnpack.zip");
    std::fs::write(&path, pack(60, "Oldd meg")).unwrap();
    let path_str = path.to_string_lossy().to_string();

    let pv: PackPreview = serde_json::from_value(
        s.call("preview_pack", json!({ "path": path_str }), &NoEvents)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!((pv.problem_count, pv.new_count, pv.duplicate_count), (60, 60, 0));
    assert!(pv.source_is_new);

    // the same preview from uploaded bytes (browser mode): identical counts, nothing left behind
    let bytes_args = json!({ "file_name": "p.hahnpack.zip", "bytes_base64": b64(&pack(60, "Oldd meg")) });
    let pvb: PackPreview = serde_json::from_value(
        s.call("preview_pack_bytes", bytes_args.clone(), &NoEvents)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(pvb, pv);

    let rec = Rec::default();
    let summary = s
        .call("import_pack", json!({ "path": path_str }), &rec)
        .await
        .unwrap();
    assert_eq!(summary["inserted"], 60);
    let events = rec.0.lock().unwrap().clone();
    let done: Vec<u64> = events
        .iter()
        .filter(|(n, _)| n == IMPORT_PROGRESS_EVENT)
        .map(|(_, p)| p["done"].as_u64().unwrap())
        .collect();
    assert_eq!(done, vec![50, 60]);

    // after the import, the preview reports every problem as a duplicate
    let pvd: PackPreview =
        serde_json::from_value(s.call("preview_pack_bytes", bytes_args, &NoEvents).await.unwrap()).unwrap();
    assert_eq!((pvd.new_count, pvd.duplicate_count), (0, 60));
    assert!(!pvd.source_is_new);
    let broken_preview = s
        .call(
            "preview_pack_bytes",
            json!({ "file_name": "x.zip", "bytes_base64": "%%%" }),
            &NoEvents,
        )
        .await;
    assert!(matches!(broken_preview, Err(CommandError::InvalidInput { .. })));

    // changed pack via bytes with keep_both → 60 copies; repeating it adds nothing
    let v2 = b64(&pack(60, "Számítsd ki"));
    let args = json!({ "file_name": "p.hahnpack.zip", "bytes_base64": v2, "on_duplicate": "keep_both" });
    let r = s
        .call("import_pack_bytes", args.clone(), &NoEvents)
        .await
        .unwrap();
    assert_eq!(r["inserted"], 60, "{r}");
    let r = s.call("import_pack_bytes", args, &NoEvents).await.unwrap();
    assert_eq!(r["inserted"], 0);
    // unknown policy → invalid arguments
    let bad = s
        .call(
            "import_pack",
            json!({ "path": path_str, "on_duplicate": "merge" }),
            &NoEvents,
        )
        .await;
    assert_eq!(bad, Err(CommandError::InvalidArgs));
    // a rejected pack crosses IPC with its Hungarian reason
    let broken = b64(&zip_bytes(&[
        ("manifest.json", "{\"schema_version\": 2}".into()),
        ("problems.jsonl", String::new()),
    ]));
    let err = s
        .call(
            "import_pack_bytes",
            json!({ "file_name": "x.zip", "bytes_base64": broken }),
            &NoEvents,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CommandError::PackRejected { .. }), "{err:?}");
}

fn docx() -> Vec<u8> {
    let doc = r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><w:body>
<w:p><w:r><w:t xml:space="preserve">1. Számítsd ki! (3 pont) </w:t></w:r><m:oMath><m:f><m:num><m:r><m:t>1</m:t></m:r></m:num><m:den><m:r><m:t>2</m:t></m:r></m:den></m:f></m:oMath></w:p>
<w:p><w:r><w:t>2. feladat: Oldd meg az egyenletet!</w:t></w:r></w:p>
</w:body></w:document>"#;
    zip_bytes(&[("word/document.xml", doc.to_string())])
}

#[tokio::test]
async fn word_import_commands_stage_problems() {
    let (s, dir) = svc();
    let r: WordImportResult = serde_json::from_value(
        s.call(
            "import_word_bytes",
            json!({ "file_name": "temazaro.docx", "bytes_base64": b64(&docx()) }),
            &NoEvents,
        )
        .await
        .unwrap(),
    )
    .unwrap();
    assert_eq!(r.file_name, "temazaro.docx");
    assert_eq!(r.problems.len(), 2);
    assert_eq!(r.problems[0].label, "1.");
    assert_eq!(r.problems[0].points, Some(3));
    assert_eq!(r.problems[1].label, "2. feladat");
    assert!(r.problems[0].content_doc.to_string().contains("\\\\frac{1}{2}"));

    let path = dir.path().join("régi dolgozat.docx");
    std::fs::write(&path, docx()).unwrap();
    let r = s
        .call(
            "import_word",
            json!({ "path": path.to_string_lossy() }),
            &NoEvents,
        )
        .await
        .unwrap();
    assert_eq!(r["file_name"], "régi dolgozat.docx");

    // not a Word file
    let err = s
        .call(
            "import_word_bytes",
            json!({ "file_name": "x.docx", "bytes_base64": b64(b"hello") }),
            &NoEvents,
        )
        .await;
    assert_eq!(err, Err(CommandError::WordUnreadable));
    // legacy .doc without Microsoft Word
    #[cfg(not(windows))]
    {
        let doc = hm_export::docx_import::ole::build_compound(&[("/WordDocument", b"x".as_slice())]).unwrap();
        let err = s
            .call(
                "import_word_bytes",
                json!({ "file_name": "regi.doc", "bytes_base64": b64(&doc) }),
                &NoEvents,
            )
            .await;
        assert_eq!(err, Err(CommandError::WordNotInstalled));
    }
    let err = s
        .call(
            "import_word_bytes",
            json!({ "file_name": "x.docx", "bytes_base64": "%%%" }),
            &NoEvents,
        )
        .await;
    assert!(matches!(err, Err(CommandError::InvalidInput { .. })), "{err:?}");
}

#[tokio::test]
async fn coded_labels_are_resolved_to_papers() {
    let doc = r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:r><w:t xml:space="preserve">3/050528/7.) Az ábrán egy függvény grafikonja látható.</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">4/1505/3.) Döntse el, igaz-e!</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">5/24M/9) Adja meg a mediánt!</w:t></w:r></w:p>
</w:body></w:document>"#;
    let bytes = zip_bytes(&[("word/document.xml", doc.to_string())]);
    let (s, _dir) = svc();
    let call = |name: &'static str| {
        let s = &s;
        let bytes = &bytes;
        async move {
            let v = s
                .call(
                    "import_word_bytes",
                    json!({ "file_name": name, "bytes_base64": b64(bytes) }),
                    &NoEvents,
                )
                .await
                .unwrap();
            serde_json::from_value::<WordImportResult>(v).unwrap()
        }
    };
    let r = call("12. Sorozatok - középszint.docx").await;
    let refs: Vec<_> = r
        .problems
        .iter()
        .map(|p| p.exam_ref.clone().expect("coded"))
        .collect();
    assert_eq!(refs[0].raw, "3/050528/7.)");
    assert_eq!(refs[0].number, 7);
    assert_eq!(
        refs[0].sure_paper().map(|p| p.id.as_str()),
        Some("erettsegi-2005-majus-kozep-0528")
    );
    assert_eq!(
        refs[1].sure_paper().map(|p| p.id.as_str()),
        Some("erettsegi-2015-majus-kozep")
    );
    // The level hint removes the emelt candidate entirely.
    assert_eq!(refs[1].candidates.len(), 1);
    assert!(refs[2].needs_confirmation(), "24M is the May paper or the sample");
    // The serialized form names the candidates for the review screen.
    let v = serde_json::to_value(&r.problems[0]).unwrap();
    assert_eq!(
        v["exam_ref"]["candidates"][0]["paper"]["title"],
        "Érettségi 2005. május 28. – Középszint"
    );

    // An emelt sheet resolves to the emelt paper.
    let r = call("emelt gyakorló.docx").await;
    let p = r.problems[1].exam_ref.as_ref().unwrap();
    assert_eq!(
        p.sure_paper().map(|p| p.id.as_str()),
        Some("erettsegi-2015-majus-emelt")
    );
}
