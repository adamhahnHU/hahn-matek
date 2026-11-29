/** Copy for the bank area (Feladatbank, shared document renderer). Owner: the bank workstream. */

const num = (n: number): string => n.toLocaleString("hu-HU");

export const bank = {
  heading: "Feladatbank",
  headingCaps: "FELADATBANK",
  count: (n: number) => `${num(n)} feladat`,
  countLoading: "Feladatok keresése…",
  fullView: "Teljes",
  fullViewTitle: "A Feladatbank kitölti a teljes ablakot — gyors böngészéshez",
  backToSplit: "Vissza az osztott nézethez",

  scope: {
    label: "Melyik feladatok látszódjanak",
    all: "Minden feladat",
    library: "Tankönyvek & Saját",
    erettsegi: "Érettségi",
  },

  search: {
    label: "Keresés a Feladatbankban",
    placeholder: "Keresés szövegre, témakörre, forrásra…",
    clear: "Törlés",
    clearTitle: "A keresőmező kiürítése",
    shortcutTitle: "Gyorsbillentyű: / vagy Ctrl+F",
  },

  filters: {
    region: "Szűrők",
    grade: "Évfolyam",
    level: "Szint",
    branch: "Témakör",
    difficulty: "Nehézség",
    source: "Könyv / Forrás",
    all: "MIND",
    allBranches: "Minden témakör",
    allSources: "Összes forrás",
    gradeChip: (g: number) => `${g}.`,
    gradeTitle: (g: number) => `${g}. évfolyam`,
    newSource: "+ Új könyv…",
    groupTextbooks: "Tankönyvek és feladatgyűjtemények",
    groupErettsegi: "Érettségi feladatsorok",
    groupOwn: "Saját és egyéb",
    sourceCount: (n: number) => `(${num(n)})`,
    summary: "Szűrés:",
    clear: "Szűrők törlése",
    removeOne: (label: string) => `Szűrő levétele: ${label}`,
    searchChip: (text: string) => `„${text}”`,
    tagChip: (tag: string) => `Címke: ${tag}`,
  },

  levels: {
    kozepszint: "Középszint",
    emelt: "Emelt / Fakt",
  },

  /** The five official NAT 2020 branches (SPEC §3.2). */
  branches: {
    gondolkodasi_modszerek: "Gondolkodási módszerek, halmazok, logika, kombinatorika, gráfok",
    szamelmelet_algebra: "Számelmélet és algebra",
    fuggvenyek_analizis: "Függvények és az analízis elemei",
    geometria: "Geometria, trigonometria és koordinátageometria",
    valoszinuseg_statisztika: "Valószínűségszámítás és statisztika",
  },
  branchShort: {
    gondolkodasi_modszerek: "Logika, kombinatorika",
    szamelmelet_algebra: "Algebra",
    fuggvenyek_analizis: "Függvények",
    geometria: "Geometria",
    valoszinuseg_statisztika: "Valószínűség, statisztika",
  },

  difficulty: {
    1: "Alap",
    2: "Közepes",
    3: "Összetett",
    4: "Nehéz",
    5: "Verseny",
  },
  difficultyHint: {
    1: "Alapfogalom, definíció — mint az érettségi I. részének bemelegítő feladatai (kb. 2 pont)",
    2: "Szokásos tananyag-gyakorlás",
    3: "Többlépéses feladat, érettségi II/A szint (kb. 4–6 pont)",
    4: "Összetett, többrészes feladat, érettségi II/B szint (kb. 12–17 pont)",
    5: "Versenyszint (Arany Dániel, OKTV) vagy mély fakultációs feladat",
  },
  difficultyChip: (n: number) => `${n} –`,
  difficultyStars: (n: number) => `Nehézség: ${n} az 5-ből`,

  tipus: {
    gyakorlo: "Gyakorló feladat",
    temazaro: "Témazáró feladat",
    beugro: "Beugró",
  },

  exam: {
    region: "Érettségi szűrők",
    year: "Év",
    allYears: "Minden év",
    yearOption: (y: number) => `${y}.`,
    session: "Időszak",
    level: "Szint",
    part: "Rész",
    all: "Mind",
    sessions: { majus: "Május", oktober: "Október", februar: "Február" },
    sessionsLower: { majus: "május", oktober: "október", februar: "február" },
    levels: { kozep: "Középszint", emelt: "Emelt szint" },
    levelsShort: { kozep: "Közép", emelt: "Emelt" },
    badge: "ÉRETTSÉGI",
    points: (n: number) => `${n} p`,
    partDivider: (part: string) => `${part} rész`,
    taskNumber: (n: number) => `${n}. feladat`,
    paperNote: "Teljes feladatsor a hivatalos sorrendben — bármelyik feladatot átmásolhatod vagy áthúzhatod a lapra.",
  },

  card: {
    id: (id: number) => `#${id}`,
    grade: (g: number) => `${g}. évf.`,
    points: (n: number) => `${n} pont`,
    copy: "ÁTMÁSOLÁS A LAPRA »",
    copyTitle: "A feladat egy példánya a jobb oldali lapra kerül (Ctrl+Enter)",
    copying: "Másolás…",
    copied: (n: number) => `A lapra másolva (${n}.)`,
    alreadyOnSheet: "Már a lapon",
    alreadyOnSheetTitle: "Ez a feladat már szerepel a lapon — ha kell, újra átmásolhatod.",
    details: "Részletek / Megoldás",
    detailsShort: "Részletek",
    hideDetails: "Részletek elrejtése",
    select: (id: number) => `A(z) #${id} feladat kijelölése`,
    figures: (n: number) => `${n} ábra`,
    hasSolution: "Van megoldás",
    noSource: "Saját feljegyzés",
    loadingRow: "Feladat betöltése…",
  },

  details: {
    loading: "Részletek betöltése…",
    source: "Forrás",
    chapter: "Fejezet",
    subtopic: "Altéma",
    type: "Típus",
    points: "Pontszám",
    officialPoints: "Hivatalos pontszám",
    tags: "Címkék",
    tagTitle: (tag: string) => `Csak a(z) „${tag}” címkéjű feladatok mutatása`,
    showSolution: "Megoldás megjelenítése",
    hideSolution: "Megoldás elrejtése",
    solutionHeading: "Modellmegoldás",
    noSolution: "Ehhez a feladathoz még nincs elmentett megoldás.",
    failed: "A részleteket most nem sikerült betölteni.",
  },

  batch: {
    copy: (n: number) => `Kijelöltek átmásolása (${n}) »`,
    clear: "Kijelölés törlése",
    selected: (n: number) => `${num(n)} feladat kijelölve`,
    copied: (n: number) => `${num(n)} feladat a lapra másolva.`,
    copying: "Másolás a lapra…",
  },

  drag: {
    label: (n: number) => `${num(n)} feladat`,
  },

  actions: {
    newProblem: "Új feladat",
    newProblemSoon: "Új feladatot a következő frissítéstől vehetsz fel közvetlenül a bankba. Addig írd meg a jobb oldali lapon.",
    import: "Importálás",
    importSoon: "A feladatcsomag-importálás a következő frissítéssel érkezik.",
  },

  states: {
    loading: "Feladatok betöltése…",
    emptyBank: "A Feladatbank még üres. Amint betöltesz egy feladatcsomagot vagy felveszel saját feladatokat, itt böngészheted őket.",
    noResults: "Nincs a szűrőknek megfelelő feladat.",
    noResultsHint: "Próbálj kevesebb szűrőt vagy más keresőszót.",
    errorRetry: "Újrapróbálás",
  },

  a11y: {
    list: "Feladatok listája",
    keyboardHint: "Nyilakkal léphetsz a feladatok között. Enter: részletek, Szóköz: kijelölés, Ctrl+Enter: átmásolás a lapra.",
    starsFilled: "teli csillag",
  },

  /** Shared document renderer (DocView). */
  doc: {
    formulaPlaceholder: "képlet",
    formulaPlaceholderTitle: "Ez a képlet most nem jeleníthető meg.",
    figureLoading: "Ábra betöltése…",
    figureMissing: "Az ábra most nem jeleníthető meg.",
    figureAlt: "Ábra",
  },
} as const;
