/**
 * Every teacher-facing string (INV-09). Components import from here; no ad-hoc UI copy elsewhere.
 * `hu.test.ts` rejects developer jargon in these strings.
 */
export const hu = {
  app: {
    title: "Hahn-Matek",
    untitledSheet: "Névtelen dolgozat",
  },
  topBar: {
    previousTests: "Korábbi dolgozatok",
    inbox: "Beérkezett fotók",
    telegram: "Telegram kapcsolat",
    settings: "Beállítások",
  },
  bank: {
    heading: "Feladatbank",
    fullscreen: "Teljes",
    count: (n: number) => `${n} feladat`,
    emptyTitle: "A Feladatbank még üres",
    emptyBody: "A kezdő feladatgyűjtemény a következő frissítéssel érkezik. Addig is itt fogod látni a feladataidat.",
  },
  editor: {
    heading: "Szerkesztő és előnézet",
    tabA: "(A) Csoport",
    tabB: "(B) Csoport",
    tabSolution: "Modellmegoldás",
    emptyTitle: "Még nincs feladat a lapon",
    emptyBody: "Válassz a bal oldali Feladatbankból, és másold át a feladatot a lapra.",
  },
  split: {
    divider: "Panelek közötti elválasztó — húzd, vagy használd a nyilakat",
  },
  status: {
    offlineReady: "Internet nélkül is működik",
    loading: "Betöltés…",
    loadError: "Nem sikerült megnyitni a feladatbankot. Indítsd újra a programot; ha a hiba megmarad, szólj nekünk.",
  },
} as const;
