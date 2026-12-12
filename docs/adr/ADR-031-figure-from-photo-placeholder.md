# ADR-031 — „Ábra fotóról”: a placeholder that takes the next Telegram photo as an editable figure

- Status: Accepted
- Date: 2026-12-12
- Context: Adam's request (project thread "Add figure from Telegram photo"): the main user does not want to build
  figures in the Diagram Studio. He draws the figure on paper, photographs it with the phone, and the figure should
  land in the task without a detour through Beérkezett fotók. Adam chose "AI redraws it as an editable figure" over a
  cleaned picture.

## Decision

### §1 Flow
- Every task has a **„+ Ábra fotóról”** button next to „+ Ábra”. It opens a dashed placeholder card under the
  statement: *„Várom a fotót a Telegramon…”* with the bot's name (or a Telegram setup link when not paired),
  **„Fotó választása a gépről”** and **„Mégse”**.
- The next photo the paired account sends to the bot does **not** become an inbox job: the worker hands it to the
  waiting placeholder (`hm_capture::figure_claim::FigureClaims`). The phone gets *„Megkaptam! Az ábra bekerült…”*.
  A photo picked on the computer (`figure_listen_photo`, desktop path or browser bytes) goes through exactly the same
  code, so the flow can be tested without Telegram.
- The placeholder shows *„Megérkezett a fotó, most rajzolom meg az ábrát…”* and, when done, the figure is inserted
  where figures of the task go (at the cursor while the task is being edited, else at the end of the statement — the
  same place as the placeholder), and the placeholder disappears.

### §2 Claims (one at a time, in memory)
- `figure_listen_start` opens a claim and closes any older waiting one, so one photo can never land in two places.
  The UI polls `figure_listen_status` (1,5 s) — no new event channel, works the same in Tauri and the dev bridge.
- States: `waiting` → `working` → `ready {figure, fallback}` | `failed`; `closed` when the claim is gone (another
  placeholder, restart). `figure_listen_cancel` releases it (Mégse, task closed, figure inserted).
- Only the first photo is taken (the rest of an album goes to the inbox as before). Claims are not persisted: a
  restart forgets them and the placeholder says so.

### §3 Photo → figure
1. **Clean** (`enhance::photo_figure`, deterministic, offline): the inbox page cleanup, Sauvola binarization and speck
   removal of the figure crops (ADR-011), then trimmed to the ink with a small white margin. Saved as
   `assets/photos/<uuid>.png`.
2. **Redraw** (`hm_ai::figure_redraw`, Tier 1 vision): call 1 classifies the drawing into one of the nine Diagram
   Studio kinds (or `none`) with a short description; call 2 fills that kind's spec. Its prompt carries the kind's
   TypeScript type reference generated **at run time from the ts-rs declarations** (field docs included, so the
   prompt cannot drift from `hm_diagrams`) and the kind's default spec as an example. The answer must deserialize
   into `DiagramSpec` and draw with `hm_diagrams::render`; one repair call gets the error back. Labels get the
   Hungarian decimal comma.
3. **Fallback**: when the redraw is not possible the cleaned photo is the figure and the UI says why
   (`RedrawFallback`: `not_drawable`, `no_key`, `offline`, `failed`) in a toast. The teacher always gets a figure.
- The redraw does **not** take the ingestor's OCR turn: it can take half a minute and must not hold up the inbox.
- A claimed photo is acknowledged to Telegram before the figure exists and is kept only in memory: a crash while it is
  being made loses that photo (the teacher sends it again). A placeholder closed meanwhile gets nothing; the cleaned
  picture is deleted and the phone is told the photo did not go in.

### §4 Revision 2026-12-12 (Adam's samples: small GeoGebra / textbook screenshots fell back to a blurry B&W picture)
- **The AI sees the original**, never the binarized picture: colour kept (graphs are told apart by colour),
  transparency on white, enlarged to a 1280 px long edge with Lanczos (`enhance::ai_view`; 300 px screenshots were
  unreadable after thresholding), reduced above 2048 px.
- **Clean pictures stay as they are** in the fallback: a picture under 1000 px or mostly pure white (screenshot,
  scan, Word figure) is stored unchanged; only phone photos of paper are binarized (`enhance::is_clean_picture`).
- **Reading rules per kind** in the fill prompt (coordinate systems: axis range from the tick labels, exact formulas
  from grid points, restricted domains, line styles for several graphs; Venn: label order, boxed names).
- **Forgiving check**: fields the model leaves out are filled from the kind's default spec (data lists start
  empty), function graphs and points get their plain flags; up to two repair calls.
- **„Átrajzolás szerkeszthető ábrává”** in the figure toolbar of every picture (Word imports, uploads, photo
  fallbacks): `redraw_image_figure {path}` rasterizes vector/EMF pictures (`hm_export::picture_for_vision`), runs the
  same redraw and the UI swaps the picture for the editable figure under the same figure id. Without a figure the
  picture stays and a toast says why.
- **The spec travels as JSON text** (`spec_json: string`): a free-form object field cannot be expressed in the
  providers' strict modes, and a real model answered it with an empty object, which the default-filling then turned
  into the example figure (Adam's 3-set Venn came back as the default A/B diagram). Now an answer is refused and sent
  back for repair when it has no field of the type, has unknown fields (a wrapper like `{"venn": {…}}` is taken off
  first) or is the example unchanged — the default figure is never inserted silently.
- Hand-written answers for the three sample kinds (six graphs incl. restricted √ and |x| graphs, one line, a
  three-set Venn with boxed names) are a regression test: the native engine draws each of them.

## Consequences
- The redrawn figure is a normal parametric figure: a click opens it in the Diagram Studio for corrections.
- Accuracy depends on the vision model; nothing checks the redraw against the photo beyond "it draws". The fallback
  toast and the editable result keep the teacher in control.
- `hm_ai::figure_redraw` is reusable for the Word import's `figure_hints` (BACKLOG).
