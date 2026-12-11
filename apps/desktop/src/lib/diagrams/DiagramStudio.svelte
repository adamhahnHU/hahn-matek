<!--
  Parametric Diagram Studio (SPEC §5.4 pathway 3). Opened by `ui.openDiagramStudio({ initial, onSave })`: a new
  figure starts at the "Milyen ábrát készítesz?" gallery (plan §1.5); inside a kind the Hungarian form is on the left
  and the live print preview on the right. Rendering is done by the backend
  (`api.renderDiagram`), debounced; the last good drawing stays visible while the data is being corrected.
-->
<script lang="ts">
  import { onMount } from "svelte";
  import { Dialog } from "bits-ui";
  import ArrowLeft from "@lucide/svelte/icons/arrow-left";
  import Blend from "@lucide/svelte/icons/blend";
  import ChartColumn from "@lucide/svelte/icons/chart-column";
  import ChartSpline from "@lucide/svelte/icons/chart-spline";
  import Check from "@lucide/svelte/icons/check";
  import ChartNetwork from "@lucide/svelte/icons/chart-network";
  import DraftingCompass from "@lucide/svelte/icons/drafting-compass";
  import GitFork from "@lucide/svelte/icons/git-fork";
  import Cuboid from "@lucide/svelte/icons/cuboid";
  import ImagePlus from "@lucide/svelte/icons/image-plus";
  import RulerDimensionLine from "@lucide/svelte/icons/ruler-dimension-line";
  import Triangle from "@lucide/svelte/icons/triangle";
  import X from "@lucide/svelte/icons/x";

  import { api } from "../api/commands";
  import { transportKind } from "../api/transport";
  import type { DiagramSpec } from "../bindings/DiagramSpec";
  import type { GeometryFrame } from "../bindings/GeometryFrame";
  import type { RenderedDiagram } from "../bindings/RenderedDiagram";
  import type { VennRegion } from "../bindings/VennRegion";
  import Button from "../components/Button.svelte";
  import { hu } from "../i18n/hu";
  import { ui, type DiagramStudioRequest } from "../state/ui.svelte";
  import ChartForm from "./ChartForm.svelte";
  import { findProblemData } from "./fromProblem";
  import CoordinateForm from "./CoordinateForm.svelte";
  import { usesDemoUnsupported } from "./coordForms";
  import { moveVertex, toggleEdge, vertexName } from "./forms";
  import Gallery from "./Gallery.svelte";
  import GeometryForm from "./GeometryForm.svelte";
  import { canConvertToGeometry, draggable, moveFreePoint, objectName, pointName, pointTitle } from "./geometry";
  import { PRESETS, rememberKind, type PresetId } from "./gallery";
  import GraphForm from "./GraphForm.svelte";
  import { DEMO_SAMPLE_SHAPES, KINDS, defaultSpec, shapeUsesDemoUnsupported, toggleRegion, type DiagramKind, type SpecOf } from "./model";
  import { regionName } from "./names";
  import { fill } from "./num";
  import NumberLineForm from "./NumberLineForm.svelte";
  import Preview from "./Preview.svelte";
  import { describeProblem } from "./problems";
  import ShapeForm from "./ShapeForm.svelte";
  import TreeForm from "./TreeForm.svelte";
  import TriangleForm from "./TriangleForm.svelte";
  import VennForm from "./VennForm.svelte";

  const T = hu.diagrams;
  const ICONS = { coordinate: ChartSpline, triangle: Triangle, shape: Cuboid, venn: Blend, number_line: RulerDimensionLine, chart: ChartColumn, graph: ChartNetwork, geometry: DraftingCompass, tree: GitFork };

  /** Default print widths (the renderers' defaults: charts 110 mm, trees 100 mm, geometry 80 mm, graphs and the rest 70 mm). */
  const PRINT_MM: Partial<Record<DiagramKind, number>> = { chart: 110, geometry: 80, tree: 100 };

  type Specs = { [K in DiagramKind]?: SpecOf<K> };
  type Good = {
    rendered: RenderedDiagram;
    regions: VennRegion[];
    points: { id: string; path: string }[];
    frame: GeometryFrame | null;
  };

  let request = $state<DiagramStudioRequest | null>(null);
  let view = $state<"gallery" | "editor">("gallery");
  let active: DiagramKind = $state("coordinate");
  /** Remounts the form when a preset replaces the spec (forms keep local text state). */
  let generation = $state(0);
  let selectedVertex: string | null = $state(null);
  /** Geometry: the point or object selected in the preview (hit-region id), and grid snapping while dragging. */
  let geoSelected: string | null = $state(null);
  let geoSnap = $state(true);
  let converting = $state(false);
  let convertFailed = $state(false);
  // Read when the studio opens: the studio is mounted before the back-end is chosen at start-up.
  const demo = $derived(!!request && transportKind() === "mock");
  const demoNote = $derived.by(() => {
    if (!demo) return null;
    if (active === "chart" || active === "graph" || active === "geometry" || active === "tree") return T.gallery.demoSample;
    if (active === "coordinate" && specs.coordinate && usesDemoUnsupported(specs.coordinate)) return T.gallery.demoPartial;
    if (active === "shape" && specs.shape) {
      if (DEMO_SAMPLE_SHAPES.includes(specs.shape.shape)) return T.gallery.demoSample;
      if (shapeUsesDemoUnsupported(specs.shape)) return T.gallery.demoSolids;
    }
    return null;
  });
  let specs: Specs = $state({});
  let baselines: Partial<Record<DiagramKind, string>> = {};
  let lastGood: Partial<Record<DiagramKind, Good>> = $state({});
  let renderError: unknown = $state(null);
  let busy = $state(false);
  let confirmDiscard = $state(false);
  let keepButton: HTMLDivElement | undefined = $state();

  const editing = $derived(!!request?.initial);
  const problemData = $derived(findProblemData(request?.context));
  const current = $derived(specs[active] as DiagramSpec | undefined);
  const good = $derived(lastGood[active] ?? null);
  const problem = $derived(renderError && current ? describeProblem(renderError, current) : null);
  const canSave = $derived(view === "editor" && !!current && !!good && !renderError);

  // A new request (re)initialises the studio; clearing `ui.diagramStudio` closes it.
  $effect(() => {
    const req = ui.diagramStudio;
    if (req && req !== request) start(req);
    if (!req) request = null;
  });

  function put(spec: DiagramSpec) {
    (specs as Record<string, DiagramSpec>)[spec.kind] = spec;
    baselines[spec.kind] = JSON.stringify(spec);
  }

  function start(req: DiagramStudioRequest) {
    request = req;
    specs = {};
    baselines = {};
    lastGood = {};
    renderError = null;
    confirmDiscard = false;
    selectedVertex = null;
    geoSelected = null;
    convertFailed = false;
    if (req.initial) {
      put(structuredClone($state.snapshot(req.initial) as DiagramSpec));
      active = req.initial.kind;
      view = "editor";
    } else {
      view = "gallery";
    }
  }

  function pick(kind: DiagramKind, preset?: PresetId) {
    const p = preset ? PRESETS.find((x) => x.id === preset) : undefined;
    if (p) put(p.build());
    else ensure(kind);
    rememberKind(kind);
    active = kind;
    renderError = null;
    selectedVertex = null;
    geoSelected = null;
    convertFailed = false;
    confirmConvert = false;
    generation++;
    view = "editor";
  }

  /** "Szabad szerkesztésként folytatom": the triangle or quadrilateral becomes an editable geometry scene. */
  /** True when an edited geometry scene would be overwritten by the conversion (asks once more first). */
  let confirmConvert = $state(false);
  const geometryDirty = $derived(
    !!specs.geometry && JSON.stringify($state.snapshot(specs.geometry)) !== baselines.geometry,
  );

  async function convertToGeometry() {
    if (!current || converting) return;
    if (geometryDirty && !confirmConvert) {
      confirmConvert = true;
      return;
    }
    confirmConvert = false;
    converting = true;
    convertFailed = false;
    try {
      const scene = await api.diagramToGeometry($state.snapshot(current) as DiagramSpec);
      (specs as Record<string, DiagramSpec>).geometry = { kind: "geometry", ...scene };
      baselines.geometry = "";
      active = "geometry";
      renderError = null;
      geoSelected = null;
      generation++;
    } catch {
      convertFailed = true;
    } finally {
      converting = false;
    }
  }

  /** The selected point or object as the lists name it ("A pont", "BC szakasz"); null when it no longer exists. */
  function geoTitle(id: string): string | null {
    const g = specs.geometry;
    if (!g) return null;
    if (id.startsWith("point:")) {
      const p = g.points.find((q) => q.id === id.slice(6));
      return p ? pointTitle(p) : null;
    }
    const m = /^object:(\d+)$/u.exec(id);
    return m && g.objects[Number(m[1])] ? objectName(g, Number(m[1])) : null;
  }

  /** Accessible name of a preview target: what a press or the arrow keys will do. */
  function geoLabel(id: string): string | null {
    const g = specs.geometry;
    if (!g || !id.startsWith("point:")) return geoTitle(id);
    const p = g.points.find((q) => q.id === id.slice(6));
    if (!p) return null;
    return fill(draggable(g).has(id) ? T.geometry.dragPoint : T.geometry.fixedPoint, { name: pointName(p) });
  }


  function clickVertex(id: string) {
    const g = specs.graph;
    if (!g) return;
    if (selectedVertex === null) selectedVertex = id;
    else if (selectedVertex === id) selectedVertex = null;
    else {
      specs.graph = toggleEdge($state.snapshot(g) as SpecOf<"graph">, selectedVertex, id);
      selectedVertex = null;
    }
  }

  /** Local default at once (mirrors the backend), replaced by the backend's default if still untouched. */
  function ensure(kind: DiagramKind) {
    if (specs[kind]) return;
    put(defaultSpec(kind));
    api
      .defaultDiagram(kind)
      .then((spec) => {
        if (spec.kind === kind && JSON.stringify($state.snapshot(specs[kind])) === baselines[kind]) put(spec);
      })
      .catch(() => {
        /* keep the local default */
      });
  }

  // Debounced live render; stale responses are dropped.
  let seq = 0;
  $effect(() => {
    if (!current) return;
    const snap = $state.snapshot(current) as DiagramSpec;
    const my = ++seq;
    const t = setTimeout(async () => {
      busy = true;
      try {
        const rendered = await api.renderDiagram(snap);
        const regions = snap.kind === "venn" ? await api.vennRegions(snap) : [];
        const points =
          (snap.kind === "graph" && snap.blank === "none") || snap.kind === "geometry" ? await api.diagramHitRegions(snap) : [];
        const frame = snap.kind === "geometry" ? await api.geometryFrame(snap) : null;
        if (my !== seq) return;
        lastGood[snap.kind] = { rendered, regions, points, frame };
        renderError = null;
      } catch (err) {
        if (my === seq) renderError = err;
      } finally {
        if (my === seq) busy = false;
      }
    }, 80);
    return () => clearTimeout(t);
  });

  function isDirty(): boolean {
    return KINDS.some((k) => specs[k] !== undefined && JSON.stringify($state.snapshot(specs[k])) !== baselines[k]);
  }

  function close() {
    confirmDiscard = false;
    ui.diagramStudio = null;
  }

  function requestClose() {
    if (confirmDiscard) return close();
    if (isDirty()) {
      confirmDiscard = true;
      queueMicrotask(() => keepButton?.querySelector("button")?.focus());
    } else close();
  }

  function save() {
    if (view !== "editor" || !current || !canSave || !request) return;
    request.onSave($state.snapshot(current) as DiagramSpec);
    close();
  }

  function toggleShade(id: string) {
    const v = specs.venn;
    if (v) v.shaded = toggleRegion(v.shaded, id, v.set_count, v.layout ?? "standard");
  }

  onMount(() => {
    if (import.meta.env.DEV) {
      const w = window as unknown as Record<string, unknown>;
      w.__openDiagramStudio = (initial: DiagramSpec | null = null, context: unknown = null) =>
        ui.openDiagramStudio({ initial, context, onSave: (spec) => (w.__lastDiagram = spec) });
    }
  });
</script>

<Dialog.Root
  open={!!ui.diagramStudio}
  onOpenChange={(open) => {
    if (!open) requestClose();
  }}
>
  <Dialog.Portal>
    <Dialog.Overlay class="fixed inset-0 z-40 bg-ink/40" />
    <Dialog.Content
      class="fixed inset-3 z-50 flex flex-col overflow-hidden rounded-card border border-line-strong bg-paper shadow-paper wide:inset-x-[4vw] wide:inset-y-[3vh]"
      interactOutsideBehavior="ignore"
      onEscapeKeydown={(e) => {
        e.preventDefault();
        if (confirmDiscard) confirmDiscard = false;
        else requestClose();
      }}
    >
      <header class="flex shrink-0 items-center gap-4 border-b border-line px-5 py-3">
        <div class="flex min-w-0 flex-col">
          <Dialog.Title class="text-xl font-bold text-ink">{editing ? T.headingEdit : T.heading}</Dialog.Title>
          <Dialog.Description class="text-base text-ink-muted">{T.description}</Dialog.Description>
        </div>
        <div class="ml-auto"><Button variant="ghost" icon={X} label={hu.actions.close} onclick={requestClose} /></div>
      </header>

      {#if view === "gallery"}
        <Gallery onPick={pick} />
      {:else}
        {@const Icon = ICONS[active]}
        <div class="flex shrink-0 items-center gap-3 border-b border-line bg-archive px-3 py-1.5">
          <Button variant="ghost" icon={ArrowLeft} label={T.gallery.back} onclick={() => (view = "gallery")} />
          <span class="h-5 border-l border-line-strong" aria-hidden="true"></span>
          <h3 class="inline-flex items-center gap-2 text-lg font-semibold text-ink">
            <Icon size={18} aria-hidden="true" />{T.tabs[active]}
          </h3>
          {#if current && !demo && canConvertToGeometry(current)}
            <div class="ml-auto flex items-center gap-3">
              {#if convertFailed}<span class="text-base text-danger" role="status">{T.geometry.convertFailed}</span>{/if}
              {#if confirmConvert}
                <span class="max-w-[36rem] text-base text-ink" role="alert">{T.geometry.convertReplace}</span>
                <Button label={T.discard.keep} onclick={() => (confirmConvert = false)} />
              {/if}
              <Button
                icon={DraftingCompass}
                label={confirmConvert ? T.geometry.convertConfirm : T.geometry.convert}
                title={T.geometry.convertHint}
                loading={converting}
                disabled={!!renderError}
                onclick={convertToGeometry}
              />
            </div>
          {/if}
        </div>
        {#key `${active}:${generation}`}
          <div class="grid min-h-0 flex-1 grid-cols-[minmax(500px,42%)_1fr] wide:grid-cols-[minmax(900px,48%)_1fr]">
            <form
              class="min-h-0 overflow-y-auto border-r border-line px-5 py-2"
              aria-label={T.tabs[active]}
              onsubmit={(e) => {
                e.preventDefault();
                save();
              }}
            >
              <div class="grid grid-cols-1 gap-x-8 wide:grid-cols-2">
                {#if active === "coordinate" && specs.coordinate}
                  <CoordinateForm bind:spec={specs.coordinate} {problem} />
                {:else if active === "triangle" && specs.triangle}
                  <TriangleForm bind:spec={specs.triangle} {problem} />
                {:else if active === "shape" && specs.shape}
                  <ShapeForm bind:spec={specs.shape} {problem} />
                {:else if active === "venn" && specs.venn}
                  <VennForm bind:spec={specs.venn} {problem} />
                {:else if active === "number_line" && specs.number_line}
                  <NumberLineForm bind:spec={specs.number_line} {problem} />
                {:else if active === "chart" && specs.chart}
                  <ChartForm
                    spec={specs.chart}
                    {problem}
                    source={problemData}
                    onChange={(next) => (specs.chart = next)}
                  />
                {:else if active === "graph" && specs.graph}
                  <GraphForm
                    spec={specs.graph}
                    {problem}
                    onChange={(next) => {
                      specs.graph = next;
                      selectedVertex = null;
                    }}
                  />
                {:else if active === "tree" && specs.tree}
                  <TreeForm spec={specs.tree} {problem} onChange={(next) => (specs.tree = next)} />
                {:else if active === "geometry" && specs.geometry}
                  <GeometryForm
                    spec={specs.geometry}
                    {problem}
                    selected={geoSelected}
                    bind:snap={geoSnap}
                    onChange={(next) => {
                      // Deleting an object shifts the indices: drop the selection rather than move it to another object.
                      if (geoSelected?.startsWith("object:") && next.objects.length !== specs.geometry?.objects.length) geoSelected = null;
                      specs.geometry = next;
                      if (geoSelected && !geoTitle(geoSelected)) geoSelected = null;
                    }}
                  />
                {/if}
              </div>
            </form>
            <section class="flex min-h-0 min-w-0 flex-col gap-3 bg-desk p-5" aria-label={T.preview.heading}>
              <div class="flex flex-wrap items-baseline gap-x-4 gap-y-1">
                <h3 class="text-lg font-bold text-ink">{T.preview.heading}</h3>
                <span class="text-base text-ink-muted">{T.preview.printSafe}</span>
                <span class="ml-auto text-base text-ink-muted">{fill(T.preview.printWidth, { mm: PRINT_MM[active] ?? 70 })}</span>
              </div>
              <Preview
                rendered={good?.rendered ?? null}
                regions={active === "venn" ? (good?.regions ?? []) : []}
                shaded={specs.venn?.shaded ?? []}
                regionLabel={(id) => regionName(id, specs.venn?.set_labels ?? [], specs.venn?.set_count ?? 2)}
                onToggle={toggleShade}
                points={active === "graph" || (active === "geometry" && !demo) ? (good?.points ?? []) : []}
                selected={active === "geometry" ? geoSelected : selectedVertex ? `vertex:${selectedVertex}` : null}
                pointLabel={(id) =>
                  active === "geometry"
                    ? (geoLabel(id) ?? id)
                    : fill(T.graph.clickVertex, { name: specs.graph ? vertexName(specs.graph, id.replace(/^vertex:/u, "")) : id })}
                onPoint={(id) => {
                  if (active === "geometry") geoSelected = geoSelected === id ? null : id;
                  else clickVertex(id.replace(/^vertex:/u, ""));
                }}
                canMove={(id) => active !== "geometry" || (!!specs.geometry && draggable(specs.geometry).has(id))}
                onMove={(id, dx, dy) => {
                  if (!good) return;
                  if (active === "geometry") {
                    const g = specs.geometry;
                    if (!g || !good.frame || !id.startsWith("point:")) return;
                    const next = structuredClone($state.snapshot(g) as SpecOf<"geometry">);
                    if (moveFreePoint(next, id.slice(6), dx, dy, good.frame, geoSnap ? 0.5 : 0)) {
                      specs.geometry = next;
                      geoSelected = id;
                    }
                    return;
                  }
                  if (!specs.graph) return;
                  selectedVertex = null;
                  specs.graph = moveVertex($state.snapshot(specs.graph) as SpecOf<"graph">, good.points, id.replace(/^vertex:/u, ""), dx, dy);
                }}
                pointHint={active === "geometry"
                  ? geoSelected && geoTitle(geoSelected)
                    ? fill(T.geometry.selected, { name: geoTitle(geoSelected) ?? "" })
                    : T.geometry.dragHint
                  : selectedVertex && specs.graph
                    ? fill(T.graph.pickSecond, { name: vertexName(specs.graph, selectedVertex) })
                    : T.graph.edgesHint}
                note={demoNote}
                problem={problem?.message ?? null}
                {busy}
              />
            </section>
          </div>
        {/key}
      {/if}

      <footer class="flex shrink-0 items-center gap-3 border-t border-line bg-paper px-5 py-3">
        {#if confirmDiscard}
          <p class="text-body font-semibold text-ink" role="alert">{T.discard.question}</p>
          <div class="ml-auto flex items-center gap-2" bind:this={keepButton}>
            <Button label={T.discard.keep} onclick={() => (confirmDiscard = false)} />
            <Button variant="danger" icon={X} label={T.discard.confirm} onclick={close} />
          </div>
        {:else}
          {#if problem}<p class="text-base text-ink-muted">{T.cannotSave}</p>{/if}
          <div class="ml-auto flex items-center gap-2">
            <Button label={T.cancel} onclick={requestClose} />
            <Button
              variant="primary"
              icon={editing ? Check : ImagePlus}
              label={editing ? T.saveChanges : T.insert}
              disabled={!canSave}
              title={canSave ? undefined : T.cannotSave}
              onclick={save}
            />
          </div>
        {/if}
      </footer>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>
