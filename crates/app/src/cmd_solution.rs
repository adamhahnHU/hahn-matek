//! Megoldás készítése (ADR-032): `generate_model_solution { item, force?, level? }` → [`ModelSolutionResult`].
//!
//! The task's pictures are read from `assets/`, turned into what a vision model reads best (the same path as the
//! figure redraw: `hm_export::picture_for_vision` → `hm_capture::enhance::ai_view`, colour, enlarged when small) and
//! sent with the statement.

use hm_ai::solution::{MAX_PICTURES, ProblemPicture, SolutionLevel};
use hm_math_core::doc;
use hm_store::model::{Figure, SheetItem};
use serde::Deserialize;
use serde_json::Value;

use crate::service::{parse, safe_asset_path, to_json};
use crate::{AppService, CommandError, EventSink, ModelSolutionResult, convert};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SolutionArgs {
    item: SheetItem,
    /// Generate even though the item has the official solution (the teacher confirmed).
    #[serde(default)]
    force: bool,
    /// How much the solution says; older callers get the step-by-step Modellmegoldás.
    #[serde(default)]
    level: SolutionLevel,
}

fn hu_pictures_unreadable(n: usize) -> String {
    format!("A feladat {n} képét nem sikerült beolvasni, ezért a megoldás ezek nélkül készült.")
}

/// Raster figures of the task in the order the statement shows them; pictures of the official guide (`ut-…`) are
/// left out (they belong to the solution being replaced). Returns the pictures and how many could not be read.
async fn task_pictures(svc: &AppService, item: &SheetItem) -> (Vec<ProblemPicture>, usize) {
    let statement = doc::to_markdown_math(&item.content_doc);
    let mut assets: Vec<(usize, String, String)> = item
        .diagrams
        .iter()
        .filter_map(|f| match f {
            Figure::Asset { id, path, .. } if !id.starts_with("ut-") => {
                let at = statement.find(&format!("asset:{id})")).unwrap_or(usize::MAX);
                Some((at, id.clone(), path.clone()))
            }
            _ => None,
        })
        .collect();
    assets.sort_by_key(|(at, _, _)| *at);
    assets.truncate(MAX_PICTURES);

    let dir = svc.assets_dir.clone();
    let loaded = tokio::task::spawn_blocking(move || {
        assets
            .into_iter()
            .map(|(_, id, path)| {
                let png = safe_asset_path(&path)
                    .and_then(|rel| std::fs::read(dir.join(rel)).ok())
                    .and_then(|bytes| hm_export::picture_for_vision(&bytes))
                    .and_then(|raster| hm_capture::enhance::ai_view(&raster).ok());
                (id, png)
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    let unreadable = loaded.iter().filter(|(_, png)| png.is_none()).count();
    let pictures = loaded
        .into_iter()
        .filter_map(|(id, png)| png.map(|png| ProblemPicture { id, png }))
        .collect();
    (pictures, unreadable)
}

pub(crate) async fn dispatch(
    svc: &AppService,
    cmd: &str,
    args: &Value,
    _events: &dyn EventSink,
) -> Option<Result<Value, CommandError>> {
    if cmd != "generate_model_solution" {
        return None;
    }
    Some(generate(svc, args.clone()).await)
}

async fn generate(svc: &AppService, args: Value) -> Result<Value, CommandError> {
    let a = parse::<SolutionArgs>(args)?;
    let item = a.item;
    // An official scoring guide is never silently replaced by an AI text (ADR-020).
    if item.scoring_guide.is_some() && !a.force {
        return Err(CommandError::OfficialSolutionExists);
    }
    let router = svc.router()?;
    let problem = convert::problem_for_ai(&item);
    let (pictures, unreadable) = task_pictures(svc, &item).await;
    let sol = hm_ai::solution::generate_solution(&router, &problem, &pictures, a.level).await?;
    let mut notes_hu = sol.notes_hu;
    if unreadable > 0 {
        notes_hu.push(hu_pictures_unreadable(unreadable));
    }
    to_json(ModelSolutionResult {
        solution_doc: convert::solution_doc(&sol.body),
        notes_hu,
    })
}
