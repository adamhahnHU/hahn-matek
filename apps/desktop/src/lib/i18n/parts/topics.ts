/** Copy for the topic tree (Témakörök): bank filter, Beállítások page and the problem's topic picker. */

const num = (n: number): string => n.toLocaleString("hu-HU");

export const topics = {
  /** Bank → left pane tree filter. */
  filter: {
    heading: "Témakörök",
    toggleOpen: "Témakörök",
    treeLabel: "Témakörök fája",
    loading: "Témakörök betöltése…",
    empty: "Még nincsenek témakörök.",
    noneVisible: "Ebben a keresésben egyik témakörben sincs találat.",
    showEmpty: "Üres témakörök mutatása",
    clear: "Témakör-szűrő törlése",
    chip: (path: string) => `Témakör: ${path}`,
    count: (n: number) => `${num(n)} feladat`,
    expand: (name: string) => `${name} kibontása`,
    collapse: (name: string) => `${name} összecsukása`,
    manage: "Témakörök kezelése…",
    manageTitle: "Átnevezés, áthelyezés, összevonás a Beállításokban",
  },

  /** Beállítások → Témakörök. */
  settings: {
    nav: "Témakörök",
    title: "Témakörök",
    intro:
      "A feladatbank témakörei fába rendezve. A hivatalos (NAT) témakörök mellé saját altémákat is felvehetsz; a feladatok a témakörök között átrendezhetők.",
    treeLabel: "Témakörök fája",
    loading: "Témakörök betöltése…",
    undo: "Visszavonás",
    undoTitle: "Az utolsó témakör-módosítás visszavonása",
    nothingToUndo: "Nincs visszavonható módosítás.",
    dragHint: "Húzással is átrendezhetsz: ugyanazon a NAT-témaköri ágon belül húzd az altémát a kívánt helyre.",
    selectHint: "Válassz egy témakört a fában, hogy módosíthasd.",
    problemCount: (n: number) => (n === 0 ? "nincs feladat" : `${num(n)} feladat`),
    badgeOfficial: "NAT",
    badgeOfficialTitle: "Hivatalos NAT-altéma",
    badgeOwn: "saját",
    badgeOwnTitle: "A saját altémád",
    actionsFor: (name: string) => `Teendők: ${name}`,
    actions: {
      rename: "Átnevezés",
      addChild: "Új altéma",
      move: "Áthelyezés…",
      merge: "Összevonás…",
      delete: "Törlés",
    },
    disabled: {
      rootRename: "A NAT-témakörök nem nevezhetők át, csak az alattuk lévő altémák.",
      rootMove: "A NAT-témakörök helye nem módosítható.",
      rootMerge: "A NAT-témakörök nem vonhatók össze.",
      rootDelete: "A NAT-témakörök nem törölhetők, csak átnevezhetők.",
      anchorMerge: "A hivatalos altémák nem vonhatók össze másikba; csak a saját altémáidat vonhatod össze.",
      anchorDelete: "A hivatalos altémák nem törölhetők, csak átnevezhetők.",
      containsAnchor: "Ez az altéma hivatalos altémát tartalmaz, ezért nem törölhető.",
      tooDeep: "Ennél mélyebbre már nem lehet új altémát felvenni.",
    },
    rename: {
      heading: (name: string) => `„${name}” átnevezése`,
      label: "Új név",
      save: "Átnevezés",
    },
    add: {
      heading: (name: string) => `Új altéma ide: „${name}”`,
      label: "Az altéma neve",
      save: "Létrehozás",
    },
    move: {
      heading: (name: string) => `„${name}” áthelyezése`,
      intro: "Válaszd ki, melyik témakör alá kerüljön. Csak ugyanazon a NAT-témaköri ágon belülre helyezheted.",
      save: "Áthelyezés ide",
      current: "jelenlegi hely",
    },
    merge: {
      heading: (name: string) => `„${name}” összevonása`,
      intro: "A feladatok és az altémák átkerülnek a kiválasztott témakörbe, ez az altéma pedig megszűnik.",
      save: "Összevonás",
    },
    remove: {
      heading: (name: string) => `„${name}” törlése`,
      emptyNote: "Ebben az altémában nincs feladat, a törlés nem érint feladatot.",
      withProblems: (n: number) => `Ebben az altémában ${num(n)} feladat van. A feladatok nem törlődnek, átkerülnek egy másik témakörbe.`,
      moveTo: "A feladatok átkerülnek ide:",
      save: "Törlés",
    },
    cancel: "Mégse",
    done: {
      create: (name: string) => `Új altéma: „${name}”.`,
      rename: (name: string) => `Átnevezve: „${name}”.`,
      move: (name: string) => `Áthelyezve: „${name}”.`,
      reorder: (name: string) => `Átrendezve: „${name}”.`,
      merge: (name: string, into: string) => `„${name}” összevonva ide: „${into}”.`,
      delete: (name: string) => `Törölve: „${name}”.`,
    },
    undone: {
      create: "Az új altéma létrehozása visszavonva.",
      rename: "Az átnevezés visszavonva.",
      move: "Az áthelyezés visszavonva.",
      merge: "Az összevonás visszavonva.",
      delete: "A törlés visszavonva.",
    },
    errors: {
      name: "Ilyen nevű altéma már van ezen a szinten, vagy üres a név. Adj meg másik nevet.",
      parent: "Ide nem lehet áthelyezni: túl mély lenne, vagy a másik NAT-témaköri ágra mutat.",
      target: "Ide nem lehet áthelyezni vagy összevonni. Válassz másik témakört.",
      moveProblems: "Válaszd ki, hová kerüljenek a feladatok.",
      fallback: "A módosítás nem sikerült. Próbáld újra.",
    },
  },

  /** Feladat részletei: a feladat témakörei. */
  problem: {
    heading: "Témakör",
    none: "Nincs témakörhöz rendelve",
    primary: "fő témakör",
    change: "Témakör módosítása…",
    pickerHeading: "A feladat témakörei",
    pickerIntro: "Jelölj ki egy vagy több témakört ugyanazon az ágon. Az első kijelölt a fő témakör.",
    makePrimary: "Legyen a fő",
    save: "Mentés",
    saved: "A feladat témakörei elmentve.",
    selectedCount: (n: number) => `${num(n)} témakör kijelölve`,
    needOne: "Legalább egy témakört jelölj ki.",
  },
} as const;
