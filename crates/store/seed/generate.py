#!/usr/bin/env python3
"""Generates the built-in starter bank packs (Problem Pack v1, ADR-006) under crates/store/seed/.

Run from anywhere:  python3 crates/store/seed/generate.py
Outputs (committed): <source-id>/manifest.json, <source-id>/problems.jsonl, pelda-tankonyv-10/assets/*.png

The statements are written in the Markdown-math dialect of hm_math_core::doc (ADR-015): blank-line separated
paragraphs, `a)`/`b)` lines = sub-part list, `$…$` / `$$…$$` math, `![alt](diagram:<id>)` parametric figures and
`![alt](assets/<file>)` raster figures. Math is intentionally written partly in "input" form (e.g. `\\tg`, `\\ctg`)
so that installing the seed exercises the normalizer (ADR-014 tricky matrix, checked by tests/seed_bank.rs).
"""

import json
import os

HERE = os.path.dirname(os.path.abspath(__file__))
CREATED_AT = "2026-11-28T09:00:00Z"
OH_AUTHORS = "Az Oktatási Hivatal feladatsorainak mintájára összeállított bemutató feladatok"

# ----------------------------------------------------------------------------- diagram helpers


def coordinate(x_min, x_max, y_min, y_max, functions, points=(), auto_key_points=False):
    return {
        "kind": "coordinate",
        "x_min": x_min, "x_max": x_max, "y_min": y_min, "y_max": y_max,
        "grid": True, "tick_labels": True,
        "functions": list(functions),
        "points": [{"x": x, "y": y, "label": label, "show_coords": show} for (x, y, label, show) in points],
        "auto_key_points": auto_key_points,
    }


def fn(name, family, dashed=False, show_label=True):
    return {"name": name, "family": family, "dashed": dashed, "show_label": show_label}


# ----------------------------------------------------------------------------- sources

SOURCES = {
    "sajat-feladatok": {
        "id": "sajat-feladatok",
        "title": "Saját feladatok",
        "short_label": "Saját",
        "category": "sajat",
        "kind": "own",
        "authors": None,
        "grade_hint": None,
    },
    "pelda-tankonyv-10": {
        "id": "pelda-tankonyv-10",
        "title": "Példa tankönyv – Matematika 10.",
        "short_label": "Példa tankönyv 10.",
        "category": "tankonyv",
        "kind": "textbook",
        "authors": "Bemutató helykitöltő – a valódi tankönyvek később tölthetők be feladatcsomagként",
        "grade_hint": 10,
        "edition_year": "2026",
    },
    "erettsegi-2011-majus-kozep": {
        "id": "erettsegi-2011-majus-kozep",
        "title": "Érettségi 2011. május – Középszint",
        "short_label": "Érettségi",
        "category": "erettsegi",
        "kind": "erettsegi",
        "authors": OH_AUTHORS,
        "grade_hint": 12,
        "exam_year": 2011,
        "exam_session": "majus",
        "exam_level": "kozep",
    },
    "erettsegi-2024-majus-kozep": {
        "id": "erettsegi-2024-majus-kozep",
        "title": "Érettségi 2024. május – Középszint",
        "short_label": "Érettségi",
        "category": "erettsegi",
        "kind": "erettsegi",
        "authors": OH_AUTHORS,
        "grade_hint": 12,
        "exam_year": 2024,
        "exam_session": "majus",
        "exam_level": "kozep",
    },
}

PROBLEMS = {k: [] for k in SOURCES}


def problem(source, **fields):
    PROBLEMS[source].append(fields)


# ============================================================================= Saját feladatok (12)

problem(
    "sajat-feladatok",
    external_id="sajat-01",
    evfolyam=9, szint="kozepszint", temakor_fo="gondolkodasi_modszerek", temakor_al="Venn-ábrák",
    nehezseg=2, tipus="gyakorlo", chapter_hint="Halmazok", ajanlott_pontszam=6,
    cimkek=["Bemutató", "Szöveges feladat"],
    diagrams=[{
        "id": "venn-szakkor",
        "width_mm": 70,
        "spec": {
            "kind": "venn", "set_count": 2, "set_labels": ["M", "F"], "universe": True, "universe_label": "H",
            "shaded": ["a"], "region_texts": {},
        },
    }],
    statement_markdown_math=r"""Egy 30 fős osztályban felmérték, ki jár matematika-, illetve fizikaszakkörre. Matematikaszakkörre 14, fizikaszakkörre 11 tanuló jár, és közülük 5 tanuló mindkét szakkör tagja. Jelölje $M$ a matematikaszakkörösök, $F$ a fizikaszakkörösök halmazát, $H$ pedig az osztály tanulóinak halmazát.

![Két halmaz Venn-ábrája, az M halmaz F-en kívüli része satírozva](diagram:venn-szakkor)

a) Hány tanuló nem jár egyik szakkörre sem?
b) Hány tanuló jár pontosan egy szakkörre?
c) Írd fel jelekkel, melyik halmazt jelöli az ábrán a satírozott rész, és add meg az elemszámát!""",
    solution_markdown_math=r"""**a)** A két halmaz uniójának elemszámát a logikai szita formulájával kapjuk:

$$|M \cup F| = |M| + |F| - |M \cap F| = 14 + 11 - 5 = 20.$$

Egyik szakkörre sem jár $30 - 20 = 10$ tanuló.

**b)** Csak matematikaszakkörre $14 - 5 = 9$, csak fizikaszakkörre $11 - 5 = 6$ tanuló jár, így pontosan egy szakkörre $9 + 6 = 15$ tanuló jár.

**c)** A satírozott rész azokat a tanulókat jelöli, akik az $M$ halmazba tartoznak, de az $F$ halmazba nem: ez az $M \setminus F$ különbséghalmaz, elemszáma $|M \setminus F| = 9$.

**Ellenőrzés:** $9 + 5 + 6 + 10 = 30$, ez éppen az osztálylétszám.

**Válasz:** a) 10 tanuló; b) 15 tanuló; c) $M \setminus F$, 9 eleme van.""",
)

problem(
    "sajat-feladatok",
    external_id="sajat-02",
    evfolyam=11, szint="kozepszint", temakor_fo="gondolkodasi_modszerek", temakor_al="Kombináció",
    nehezseg=3, tipus="gyakorlo", chapter_hint="Kombinatorika", ajanlott_pontszam=7,
    cimkek=["Bemutató"],
    statement_markdown_math=r"""Egy 12 fős szakköri csoport 5 fiúból és 7 lányból áll. A csoportból négytagú küldöttséget választanak egy matematikaversenyre.

a) Hányféleképpen választhatják ki a küldöttséget?
b) Hányféleképpen választhatják ki, ha a küldöttségben pontosan egy fiúnak kell lennie?
c) A verseny után a 12 fő közül elnököt, titkárt és jegyzőt választanak (egy ember legfeljebb egy tisztséget tölthet be). Hányféleképpen tehetik ezt meg?""",
    solution_markdown_math=r"""**a)** A küldöttség tagjainak sorrendje nem számít, ezért 12 elem 4-ed osztályú ismétlés nélküli kombinációinak számát keressük:

$$\binom{12}{4} = \frac{12 \cdot 11 \cdot 10 \cdot 9}{4 \cdot 3 \cdot 2 \cdot 1} = 495.$$

**b)** Az egy fiút 5-féleképpen, a mellé kerülő három lányt $\binom{7}{3} = 35$-féleképpen választhatjuk ki. A két választás független, ezért a lehetőségek száma $5 \cdot 35 = 175$.

**c)** Itt a sorrend számít (a tisztségek különbözők): 12 elem 3-ad osztályú ismétlés nélküli variációinak száma

$$12 \cdot 11 \cdot 10 = 1320.$$

**Válasz:** a) 495-féleképpen; b) 175-féleképpen; c) 1320-féleképpen.""",
)

problem(
    "sajat-feladatok",
    external_id="sajat-03",
    evfolyam=10, szint="emelt", temakor_fo="gondolkodasi_modszerek", temakor_al="Egyszerű gráfok",
    nehezseg=3, tipus="gyakorlo", chapter_hint="Gráfok", ajanlott_pontszam=8,
    cimkek=["Bemutató", "Bizonyítás"],
    statement_markdown_math=r"""Egy sakkversenyen mindenki mindenkivel pontosan egy mérkőzést játszott. A verseny végéig összesen 21 mérkőzés zajlott le.

a) Hányan vettek részt a versenyen?
b) Lehetséges-e, hogy egy 7 csúcsú egyszerű gráfban minden csúcs fokszáma 3? Válaszodat indokold!""",
    solution_markdown_math=r"""**a)** Ha $n$ versenyző volt, a mérkőzések száma a teljes $n$ csúcsú gráf éleinek száma:

$$\frac{n(n-1)}{2} = 21 \quad\Longrightarrow\quad n^2 - n - 42 = 0.$$

A másodfokú egyenlet megoldásai $n_1 = 7$ és $n_2 = -6$. Létszám nem lehet negatív, ezért $n = 7$.

**Ellenőrzés:** $\frac{7 \cdot 6}{2} = 21$.

**b)** Bármely gráfban a fokszámok összege az élek számának kétszerese, tehát páros szám. Ha 7 csúcs mindegyikének 3 lenne a fokszáma, a fokszámok összege $7 \cdot 3 = 21$ lenne, ami páratlan. Ez ellentmondás.

**Válasz:** a) 7 versenyző vett részt; b) nem lehetséges, mert a fokszámösszeg páratlan lenne.""",
)

problem(
    "sajat-feladatok",
    external_id="sajat-04",
    evfolyam=9, szint="kozepszint", temakor_fo="szamelmelet_algebra", temakor_al="Hatványozás",
    nehezseg=1, tipus="beugro", chapter_hint="Műveletek racionális számokkal", ajanlott_pontszam=3,
    cimkek=["Bemutató", "Röpdolgozat"],
    statement_markdown_math=r"""Számítsd ki a kifejezések pontos értékét számológép használata nélkül!

a) $3{,}5 \cdot 4 - 2{,}25 : 0{,}5$
b) $(-0{,}25)^2 \cdot 16$
c) $2^{-3} \cdot 4^2$""",
    solution_markdown_math=r"""**a)** A szorzást és az osztást végezzük el először:

$$3{,}5 \cdot 4 - 2{,}25 : 0{,}5 = 14 - 4{,}5 = 9{,}5.$$

**b)** Negatív szám négyzete pozitív: $(-0{,}25)^2 = 0{,}0625$, és $0{,}0625 \cdot 16 = 1$. (Törtekkel: $\left(-\frac{1}{4}\right)^2 \cdot 16 = \frac{1}{16} \cdot 16 = 1$.)

**c)** $2^{-3} = \frac{1}{8}$ és $4^2 = 16$, így $\frac{1}{8} \cdot 16 = 2$.

**Válasz:** a) $9{,}5$; b) $1$; c) $2$.""",
)

problem(
    "sajat-feladatok",
    external_id="sajat-05",
    evfolyam=10, szint="kozepszint", temakor_fo="szamelmelet_algebra", temakor_al="Egyenletrendszerek",
    nehezseg=2, tipus="gyakorlo", chapter_hint="Elsőfokú egyenletrendszerek", ajanlott_pontszam=5,
    cimkek=["Bemutató"],
    statement_markdown_math=r"""Oldd meg a valós számpárok halmazán az alábbi egyenletrendszert!

$$\begin{cases} 3x + 2y = 7 \\ 5x - 4y = 19 \end{cases}$$""",
    solution_markdown_math=r"""Az egyenlő együtthatók módszerét alkalmazzuk. Az első egyenlet kétszerese $6x + 4y = 14$; ezt a második egyenlethez adva $y$ kiesik:

$$11x = 33 \quad\Longrightarrow\quad x = 3.$$

Visszahelyettesítve az első egyenletbe: $9 + 2y = 7$, ahonnan $y = -1$.

**Ellenőrzés:** $3 \cdot 3 + 2 \cdot (-1) = 7$ és $5 \cdot 3 - 4 \cdot (-1) = 19$. Mindkét egyenlet teljesül.

**Válasz:** $(x; y) = (3; -1)$.""",
)

problem(
    "sajat-feladatok",
    external_id="sajat-06",
    evfolyam=11, szint="emelt", temakor_fo="szamelmelet_algebra", temakor_al="Logaritmikus egyenletek",
    nehezseg=4, tipus="temazaro", chapter_hint="A logaritmus", ajanlott_pontszam=10,
    cimkek=["Bemutató", "Témazáró"],
    statement_markdown_math=r"""Oldd meg a valós számok halmazán az alábbi egyenleteket!

a) $\log_2 (x + 2) + \log_2 (x - 1) = 2$
b) $\lg x + \lg (x - 3) = 1$""",
    solution_markdown_math=r"""**a)** *Értelmezési tartomány:* a logaritmus csak pozitív számra értelmezett, ezért $x + 2 > 0$ és $x - 1 > 0$, azaz $x > 1$.

A logaritmus azonossága szerint a bal oldal $\log_2 \big((x+2)(x-1)\big)$, így

$$(x + 2)(x - 1) = 2^2 \quad\Longrightarrow\quad x^2 + x - 6 = 0.$$

A megoldóképlettel $x_1 = 2$, $x_2 = -3$. A $-3$ nem eleme az értelmezési tartománynak.

**Ellenőrzés:** $\log_2 4 + \log_2 1 = 2 + 0 = 2$. ✓

**b)** *Értelmezési tartomány:* $x > 0$ és $x - 3 > 0$, azaz $x > 3$.

$$\lg \big(x(x-3)\big) = 1 \quad\Longrightarrow\quad x^2 - 3x - 10 = 0,$$

ahonnan $x_1 = 5$, $x_2 = -2$; a $-2$ nem felel meg a feltételnek.

**Ellenőrzés:** $\lg 5 + \lg 2 = \lg 10 = 1$. ✓

**Válasz:** a) $x = 2$; b) $x = 5$.""",
)

problem(
    "sajat-feladatok",
    external_id="sajat-07",
    evfolyam=9, szint="kozepszint", temakor_fo="szamelmelet_algebra", temakor_al="Lnko, lkkt",
    nehezseg=2, tipus="gyakorlo", chapter_hint="Oszthatóság", ajanlott_pontszam=7,
    cimkek=["Bemutató", "Szöveges feladat"],
    statement_markdown_math=r"""a) Írd fel a 360 és a 84 prímtényezős felbontását!
b) Határozd meg a két szám legnagyobb közös osztóját és legkisebb közös többszörösét, azaz $(360; 84)$ és $[360; 84]$ értékét!
c) Két villamos reggel 6 órakor egyszerre indul ugyanarról a végállomásról. Az egyik 12, a másik 18 percenként indul. Mikor indulnak legközelebb ismét egyszerre?""",
    solution_markdown_math=r"""**a)** $360 = 2^3 \cdot 3^2 \cdot 5$ és $84 = 2^2 \cdot 3 \cdot 7$.

**b)** A legnagyobb közös osztóban a közös prímtényezők a kisebbik kitevőn szerepelnek:

$$(360; 84) = 2^2 \cdot 3 = 12.$$

A legkisebb közös többszörösben minden előforduló prímtényező a nagyobbik kitevőn szerepel:

$$[360; 84] = 2^3 \cdot 3^2 \cdot 5 \cdot 7 = 2520.$$

**Ellenőrzés:** $(360; 84) \cdot [360; 84] = 12 \cdot 2520 = 30\,240 = 360 \cdot 84$. ✓

**c)** A két villamos akkor indul ismét egyszerre, amikor az eltelt percek száma 12-nek és 18-nak is többszöröse; a legelső ilyen időpont $[12; 18] = 36$ perc múlva van.

**Válasz:** c) 6 óra 36 perckor.""",
)

problem(
    "sajat-feladatok",
    external_id="sajat-08",
    evfolyam=9, szint="kozepszint", temakor_fo="fuggvenyek_analizis", temakor_al="Lineáris függvények",
    nehezseg=2, tipus="gyakorlo", chapter_hint="Lineáris függvények", ajanlott_pontszam=6,
    cimkek=["Bemutató", "Grafikon"],
    diagrams=[{
        "id": "fv-linearis",
        "width_mm": 80,
        "spec": coordinate(
            -2, 6, -4, 5,
            [fn("f", {"type": "linear", "m": 2.0, "b": -3.0}),
             fn("g", {"type": "linear", "m": -0.5, "b": 2.0}, dashed=True)],
            points=[(2.0, 1.0, "M", False)],
        ),
    }],
    statement_markdown_math=r"""Az ábrán az $f(x) = 2x - 3$ és a $g(x) = -\frac{1}{2}x + 2$ hozzárendelési szabályú függvény grafikonja látható ($x \in \mathbb{R}$).

![Két egyenes a koordináta-rendszerben, metszéspontjuk M](diagram:fv-linearis)

a) Olvasd le a két grafikon $M$ metszéspontjának koordinátáit, és számítással is ellenőrizd!
b) Mely $x$ értékekre teljesül, hogy $f(x) > g(x)$?
c) Hol metszi az $f$ grafikonja az $x$ tengelyt?""",
    solution_markdown_math=r"""**a)** Az ábráról $M(2; 1)$ olvasható le. Számítással: a metszéspontban a két függvényérték egyenlő,

$$2x - 3 = -\frac{1}{2}x + 2 \quad\Longrightarrow\quad \frac{5}{2}x = 5 \quad\Longrightarrow\quad x = 2,$$

és $f(2) = 2 \cdot 2 - 3 = 1$, tehát valóban $M(2; 1)$.

**b)** Az $f$ növekvő, a $g$ csökkenő, ezért a metszésponttól jobbra az $f$ grafikonja halad felül: $f(x) > g(x)$ pontosan akkor, ha $x > 2$, azaz $x \in \,]2; \infty[$.

**c)** $2x - 3 = 0$, ahonnan $x = 1{,}5$. A metszéspont $(1{,}5; 0)$.

**Válasz:** a) $M(2; 1)$; b) $x > 2$; c) a $(1{,}5; 0)$ pontban.""",
)

problem(
    "sajat-feladatok",
    external_id="sajat-09",
    evfolyam=12, szint="emelt", temakor_fo="fuggvenyek_analizis", temakor_al="Differenciálszámítás",
    nehezseg=4, tipus="temazaro", chapter_hint="A derivált alkalmazásai", ajanlott_pontszam=14,
    cimkek=["Bemutató", "Szélsőérték"],
    statement_markdown_math=r"""Egy $30\text{ cm}$ oldalú, négyzet alakú kartonlap négy sarkából egybevágó, $x$ cm oldalú négyzeteket vágunk ki, majd a széleket felhajtva felül nyitott, téglatest alakú dobozt készítünk.

a) Írd fel a doboz térfogatát $x$ függvényében, és add meg a függvény értelmezési tartományát!
b) Mekkora legyen $x$, hogy a doboz térfogata a lehető legnagyobb legyen? Mekkora ez a legnagyobb térfogat?""",
    solution_markdown_math=r"""**a)** A doboz alaplapja $(30 - 2x)$ cm oldalú négyzet, magassága $x$ cm, így

$$V(x) = x(30 - 2x)^2 = 4x^3 - 120x^2 + 900x.$$

Doboz csak akkor készíthető, ha $x > 0$ és $30 - 2x > 0$, tehát az értelmezési tartomány a $]0; 15[$ nyílt intervallum.

**b)** A szélsőérték helyén a derivált nulla:

$$V'(x) = 12x^2 - 240x + 900 = 12(x - 5)(x - 15).$$

Az értelmezési tartományban egyetlen zérushely van: $x = 5$. Itt a derivált előjelet vált (pozitívból negatívba), vagy másképp: $V''(x) = 24x - 240$, és $V''(5) = -120 < 0$, tehát $x = 5$-ben maximum van.

$$V(5) = 5 \cdot 20^2 = 2000.$$

**Ellenőrzés:** például $V(4) = 4 \cdot 22^2 = 1936$ és $V(6) = 6 \cdot 18^2 = 1944$, mindkettő kisebb 2000-nél.

**Válasz:** $x = 5\text{ cm}$ esetén a térfogat maximális, $V_{\max} = 2000\text{ cm}^3$.""",
)

problem(
    "sajat-feladatok",
    external_id="sajat-10",
    evfolyam=12, szint="emelt", temakor_fo="szamelmelet_algebra", temakor_al="Oszthatóság",
    nehezseg=5, tipus="gyakorlo", chapter_hint="Számelméleti bizonyítások", ajanlott_pontszam=10,
    cimkek=["Bemutató", "Bizonyítás", "Szakkör"],
    statement_markdown_math=r"""Bizonyítsd be, hogy az $n^5 - n$ kifejezés értéke minden $n$ egész szám esetén osztható 30-cal!""",
    solution_markdown_math=r"""Alakítsuk szorzattá a kifejezést:

$$n^5 - n = n(n^4 - 1) = n(n^2 - 1)(n^2 + 1) = (n - 1)\,n\,(n + 1)\,(n^2 + 1).$$

Mivel $30 = 2 \cdot 3 \cdot 5$, és ezek páronként relatív prímek, elég igazolni, hogy a kifejezés osztható 2-vel, 3-mal és 5-tel.

*Oszthatóság 2-vel és 3-mal:* $(n-1)\,n\,(n+1)$ három egymást követő egész szorzata; ezek között biztosan van páros és biztosan van 3-mal osztható szám.

*Oszthatóság 5-tel:* vizsgáljuk az $n$ szám 5-ös maradékait.
- Ha $n$ maradéka 0, 1 vagy 4, akkor $n$, $n - 1$, illetve $n + 1$ osztható 5-tel.
- Ha $n$ maradéka 2 vagy 3, akkor $n^2$ maradéka 4 (mert $4$ és $9$ maradéka is 4), így $n^2 + 1$ osztható 5-tel.

Tehát minden esetben van 5-tel osztható tényező.

**Következtetés:** a kifejezés osztható 2-vel, 3-mal és 5-tel, ezért a szorzatukkal, 30-cal is. $\blacksquare$

**Ellenőrzés néhány értékre:** $n = 2$: $32 - 2 = 30$; $n = 3$: $243 - 3 = 240 = 8 \cdot 30$.""",
)

problem(
    "sajat-feladatok",
    external_id="sajat-11",
    evfolyam=11, szint="emelt", temakor_fo="geometria", temakor_al="Vektorok",
    nehezseg=4, tipus="temazaro", chapter_hint="Vektorok a koordináta-rendszerben", ajanlott_pontszam=12,
    cimkek=["Bemutató", "Koordinátageometria"],
    statement_markdown_math=r"""Adott az $A(-1; 2)$, a $B(3; 5)$ és a $C(6; 1)$ pont.

a) Add meg az $\overrightarrow{AB}$ és az $\overrightarrow{AC}$ vektor koordinátáit!
b) Számítsd ki a két vektor skaláris szorzatát! Mekkora szöget zár be egymással a két vektor?
c) Igazold, hogy a $\vec{v}(8; 6)$ vektor párhuzamos az $\overrightarrow{AB}$ vektorral, és számítsd ki az $ABC$ háromszög területét!""",
    solution_markdown_math=r"""**a)** A vektor koordinátái a végpont és a kezdőpont koordinátáinak különbségei:

$$\overrightarrow{AB}(4; 3), \qquad \overrightarrow{AC}(7; -1).$$

**b)** $\overrightarrow{AB} \cdot \overrightarrow{AC} = 4 \cdot 7 + 3 \cdot (-1) = 25.$

A vektorok hossza $|\overrightarrow{AB}| = \sqrt{16 + 9} = 5$ és $|\overrightarrow{AC}| = \sqrt{49 + 1} = 5\sqrt{2}$. A bezárt szög $\varphi$:

$$\cos \varphi = \frac{25}{5 \cdot 5\sqrt{2}} = \frac{1}{\sqrt{2}} = \frac{\sqrt{2}}{2} \quad\Longrightarrow\quad \varphi = 45^\circ.$$

**c)** $\vec{v}(8; 6) = 2 \cdot \overrightarrow{AB}$, tehát $\vec{v}$ az $\overrightarrow{AB}$ pozitív számszorosa, így vele párhuzamos (és azonos irányú).

A háromszög területe a két oldalvektorral és a közbezárt szöggel:

$$T = \frac{|\overrightarrow{AB}| \cdot |\overrightarrow{AC}| \cdot \sin 45^\circ}{2} = \frac{5 \cdot 5\sqrt{2} \cdot \frac{\sqrt{2}}{2}}{2} = 12{,}5.$$

**Ellenőrzés** a koordinátás területképlettel: $T = \frac{|4 \cdot (-1) - 3 \cdot 7|}{2} = \frac{25}{2} = 12{,}5$. ✓

**Válasz:** a) $\overrightarrow{AB}(4; 3)$, $\overrightarrow{AC}(7; -1)$; b) 25, a szög $45^\circ$; c) $T = 12{,}5$ területegység.""",
)

problem(
    "sajat-feladatok",
    external_id="sajat-12",
    evfolyam=11, szint="emelt", temakor_fo="valoszinuseg_statisztika", temakor_al="Binomiális eloszlás",
    nehezseg=4, tipus="gyakorlo", chapter_hint="Valószínűségszámítás", ajanlott_pontszam=8,
    cimkek=["Bemutató"],
    statement_markdown_math=r"""Egy szabályos dobókockával ötször dobunk egymás után.

a) Mekkora a valószínűsége, hogy pontosan kétszer dobunk hatost?
b) Mekkora a valószínűsége, hogy legalább egyszer dobunk hatost?

Az eredményeket három tizedesjegyre kerekítve add meg!""",
    solution_markdown_math=r"""Egy dobásnál a hatos valószínűsége $p = \frac{1}{6}$, a dobások függetlenek, így a hatosok száma binomiális eloszlású ($n = 5$, $p = \frac{1}{6}$).

**a)** $$P(\xi = 2) = \binom{5}{2} \left(\frac{1}{6}\right)^2 \left(\frac{5}{6}\right)^3 = 10 \cdot \frac{1}{36} \cdot \frac{125}{216} = \frac{1250}{7776} \approx 0{,}161.$$

**b)** A komplementer esemény az, hogy egyszer sem dobunk hatost:

$$P(\xi \ge 1) = 1 - \left(\frac{5}{6}\right)^5 = 1 - \frac{3125}{7776} = \frac{4651}{7776} \approx 0{,}598.$$

**Válasz:** a) $\approx 0{,}161$; b) $\approx 0{,}598$.""",
)

# ============================================================================= Példa tankönyv 10. (10)

problem(
    "pelda-tankonyv-10",
    external_id="pt10-01",
    evfolyam=10, szint="kozepszint", temakor_fo="szamelmelet_algebra",
    temakor_al="Másodfokú egyenletek és egyenlőtlenségek",
    nehezseg=2, tipus="gyakorlo", source_ref="54. oldal / 3. feladat", chapter_hint="II. Másodfokú egyenletek",
    ajanlott_pontszam=6, cimkek=["Bemutató"],
    statement_markdown_math=r"""Oldd meg a valós számok halmazán a következő egyenleteket! A megoldás előtt határozd meg a diszkrimináns értékét!

a) $x^2 - 5x + 6 = 0$
b) $2x^2 + 3x - 2 = 0$
c) $x^2 - 4x + 5 = 0$""",
    solution_markdown_math=r"""Az $ax^2 + bx + c = 0$ egyenlet diszkriminánsa $D = b^2 - 4ac$, a megoldóképlet $x_{1,2} = \frac{-b \pm \sqrt{D}}{2a}$.

**a)** $D = 25 - 24 = 1 > 0$, két megoldás van: $x_{1,2} = \frac{5 \pm 1}{2}$, azaz $x_1 = 3$, $x_2 = 2$.

**b)** $D = 9 + 16 = 25$, így $x_{1,2} = \frac{-3 \pm 5}{4}$, azaz $x_1 = 0{,}5$, $x_2 = -2$.

**c)** $D = 16 - 20 = -4 < 0$, az egyenletnek nincs valós megoldása.

**Ellenőrzés** (Viète-formulákkal): a) $3 + 2 = 5$ és $3 \cdot 2 = 6$; b) $0{,}5 + (-2) = -\frac{3}{2}$ és $0{,}5 \cdot (-2) = -1 = \frac{-2}{2}$. ✓

**Válasz:** a) $x \in \{2; 3\}$; b) $x \in \{-2; 0{,}5\}$; c) nincs valós megoldás.""",
)

problem(
    "pelda-tankonyv-10",
    external_id="pt10-02",
    evfolyam=10, szint="kozepszint", temakor_fo="szamelmelet_algebra",
    temakor_al="Másodfokú egyenletek és egyenlőtlenségek",
    nehezseg=3, tipus="temazaro", source_ref="61. oldal / 7. feladat", chapter_hint="II. Másodfokú egyenlőtlenségek",
    ajanlott_pontszam=6, cimkek=["Bemutató", "Témazáró"],
    diagrams=[{
        "id": "szamegyenes-1-4",
        "width_mm": 90,
        "spec": {
            "kind": "number_line", "min": -1, "max": 6, "step": 1, "label_every": 1,
            "intervals": [{"from": {"value": 1, "closed": True}, "to": {"value": 4, "closed": True},
                           "label": "1 ≤ x ≤ 4"}],
        },
    }],
    statement_markdown_math=r"""a) Oldd meg a valós számok halmazán az $x^2 - 5x + 4 \le 0$ egyenlőtlenséget, és ábrázold a megoldáshalmazt számegyenesen!
b) Mely valós számokra teljesül az $x^2 - 5x + 4 > 0$ egyenlőtlenség?""",
    solution_markdown_math=r"""**a)** Az $x^2 - 5x + 4 = 0$ egyenlet gyökei $x_1 = 1$ és $x_2 = 4$, így $x^2 - 5x + 4 = (x - 1)(x - 4)$. A $p(x) = x^2 - 5x + 4$ parabola felfelé nyílik, ezért a két zérushely között (és a zérushelyekben) vesz fel nempozitív értéket:

$$1 \le x \le 4, \quad\text{azaz}\quad x \in [1; 4].$$

![A megoldáshalmaz számegyenesen: zárt intervallum 1-től 4-ig](diagram:szamegyenes-1-4)

**b)** Ez az a) rész komplementere a valós számok halmazában: $x < 1$ vagy $x > 4$, azaz $x \in \,]-\infty; 1[\, \cup \,]4; \infty[$.

**Ellenőrzés:** $x = 2$ esetén $4 - 10 + 4 = -2 \le 0$ ✓; $x = 0$ esetén $4 > 0$ ✓.""",
)

problem(
    "pelda-tankonyv-10",
    external_id="pt10-03",
    evfolyam=10, szint="kozepszint", temakor_fo="fuggvenyek_analizis", temakor_al="Másodfokú függvények",
    nehezseg=3, tipus="gyakorlo", source_ref="72. oldal / 4. feladat", chapter_hint="III. Másodfokú függvények",
    ajanlott_pontszam=8, cimkek=["Bemutató", "Grafikon"],
    diagrams=[{
        "id": "parabola",
        "width_mm": 75,
        "spec": coordinate(
            -1, 5, -2, 6,
            [fn("f", {"type": "quadratic", "a": 1.0, "b": -4.0, "c": 3.0})],
            auto_key_points=True,
        ),
    }],
    statement_markdown_math=r"""Az ábrán az $f(x) = x^2 - 4x + 3$ függvény grafikonja látható ($x \in \mathbb{R}$).

![Felfelé nyíló parabola, zérushelyei 1 és 3](diagram:parabola)

a) Alakítsd teljes négyzetté a hozzárendelési szabályt, és add meg a függvény minimumhelyét és minimumértékét!
b) Add meg a függvény zérushelyeit!
c) Az $f$ függvény az $]a; b[$ nyílt intervallumon negatív értékeket vesz fel. Add meg $a$ és $b$ értékét!
d) Add meg a függvény értékkészletét!""",
    solution_markdown_math=r"""**a)** $f(x) = x^2 - 4x + 3 = (x - 2)^2 - 4 + 3 = (x - 2)^2 - 1$. Mivel $(x-2)^2 \ge 0$, a függvény minimumhelye $x = 2$, minimumértéke $-1$.

**b)** $(x - 2)^2 = 1$, azaz $x - 2 = \pm 1$, ahonnan $x_1 = 1$, $x_2 = 3$.

**c)** A felfelé nyíló parabola a két zérushelye között halad az $x$ tengely alatt, tehát $a = 1$ és $b = 3$: a függvény az $]1; 3[$ intervallumon negatív.

**d)** Az értékkészlet: $[-1; \infty[$.

**Ellenőrzés:** $f(2) = 4 - 8 + 3 = -1$ ✓, $f(1) = 1 - 4 + 3 = 0$ ✓.""",
)

problem(
    "pelda-tankonyv-10",
    external_id="pt10-04",
    evfolyam=10, szint="kozepszint", temakor_fo="szamelmelet_algebra", temakor_al="Gyökvonás",
    nehezseg=2, tipus="gyakorlo", source_ref="23. oldal / 5. feladat", chapter_hint="I. Gyökvonás",
    ajanlott_pontszam=6, cimkek=["Bemutató"],
    statement_markdown_math=r"""Hozd a lehető legegyszerűbb alakra a kifejezéseket!

a) $\sqrt{50} - \sqrt{18} + \sqrt{8}$
b) $\sqrt[3]{54} \cdot \sqrt[3]{4}$
c) $\frac{6}{\sqrt{3}}$ (gyöktelenítsd a nevezőt!)
d) Oldd meg a valós számok halmazán: $\sqrt[3]{x} = -2$.""",
    solution_markdown_math=r"""**a)** Kiemelünk a gyökjel alól: $\sqrt{50} = 5\sqrt{2}$, $\sqrt{18} = 3\sqrt{2}$, $\sqrt{8} = 2\sqrt{2}$, így

$$5\sqrt{2} - 3\sqrt{2} + 2\sqrt{2} = 4\sqrt{2}.$$

**b)** Azonos kitevőjű gyökök szorzata: $\sqrt[3]{54} \cdot \sqrt[3]{4} = \sqrt[3]{216} = 6$.

**c)** Bővítünk $\sqrt{3}$-mal: $\frac{6}{\sqrt{3}} = \frac{6\sqrt{3}}{3} = 2\sqrt{3}$.

**d)** A köbgyökvonás negatív számokra is értelmezett. Mindkét oldalt köbre emelve $x = (-2)^3 = -8$.

**Ellenőrzés:** $\sqrt[3]{-8} = -2$. ✓

**Válasz:** a) $4\sqrt{2}$; b) $6$; c) $2\sqrt{3}$; d) $x = -8$.""",
)

problem(
    "pelda-tankonyv-10",
    external_id="pt10-05",
    evfolyam=10, szint="kozepszint", temakor_fo="geometria", temakor_al="Szögfüggvények derékszögű háromszögben",
    nehezseg=2, tipus="gyakorlo", source_ref="145. oldal / 8. feladat", chapter_hint="VI. Hegyesszögek szögfüggvényei",
    ajanlott_pontszam=7, cimkek=["Bemutató"],
    diagrams=[{
        "id": "derekszogu",
        "width_mm": 70,
        "spec": {
            "kind": "triangle", "template": "right", "sides": [5.0, 8.66, 10.0],
            "vertex_labels": ["A", "B", "C"], "side_labels": ["a", "b", "c = 10 cm"],
            "angle_labels": ["α = 30°", "", ""], "angle_arcs": [True, False, False],
            "right_angle_mark": True, "altitude": "c", "median": None, "bisector": None,
            "circumcircle": False, "incircle": False,
        },
    }],
    statement_markdown_math=r"""Az $ABC$ derékszögű háromszög átfogója $c = 10\text{ cm}$, az $A$ csúcsnál lévő hegyesszöge $\alpha = 30^\circ$.

![Derékszögű háromszög a C csúcsnál derékszöggel és az átfogóhoz tartozó magassággal](diagram:derekszogu)

a) Számítsd ki a befogók hosszát!
b) Számítsd ki az átfogóhoz tartozó $m_c$ magasság hosszát!
c) Add meg $\tg \alpha$ és $\ctg \alpha$ pontos értékét!""",
    solution_markdown_math=r"""**a)** Az $\alpha$ szöggel szemközti befogó $a$, a szög melletti befogó $b$:

$$a = c \cdot \sin 30^\circ = 10 \cdot \frac{1}{2} = 5\text{ cm}, \qquad b = c \cdot \cos 30^\circ = 10 \cdot \frac{\sqrt{3}}{2} = 5\sqrt{3}\text{ cm} \approx 8{,}66\text{ cm}.$$

**b)** A háromszög területét kétféleképpen felírva $\frac{a \cdot b}{2} = \frac{c \cdot m_c}{2}$, így

$$m_c = \frac{a \cdot b}{c} = \frac{5 \cdot 5\sqrt{3}}{10} = 2{,}5\sqrt{3}\text{ cm} \approx 4{,}33\text{ cm}.$$

**c)** $\tg 30^\circ = \frac{a}{b} = \frac{5}{5\sqrt{3}} = \frac{\sqrt{3}}{3}$ és $\ctg 30^\circ = \frac{b}{a} = \sqrt{3}$.

**Ellenőrzés:** $a^2 + b^2 = 25 + 75 = 100 = c^2$ ✓, és $\tg \alpha \cdot \ctg \alpha = 1$ ✓.

**Válasz:** a) $a = 5\text{ cm}$, $b = 5\sqrt{3} \approx 8{,}66\text{ cm}$; b) $m_c \approx 4{,}33\text{ cm}$; c) $\tg \alpha = \frac{\sqrt{3}}{3}$, $\ctg \alpha = \sqrt{3}$.""",
)

problem(
    "pelda-tankonyv-10",
    external_id="pt10-06",
    evfolyam=10, szint="kozepszint", temakor_fo="geometria", temakor_al="Hasonlóság",
    nehezseg=3, tipus="temazaro", source_ref="118. oldal / 2. feladat", chapter_hint="V. Hasonlóság",
    ajanlott_pontszam=5, cimkek=["Bemutató", "Szöveges feladat"],
    statement_markdown_math=r"""Egy $1{,}8\text{ m}$ magas ember árnyéka egy adott pillanatban $2{,}4\text{ m}$ hosszú. Ugyanekkor a közelben álló fa árnyéka $14\text{ m}$.

a) Milyen magas a fa?
b) Mekkora a fa és árnyéka, illetve az ember és árnyéka által meghatározott derékszögű háromszögek hasonlóságának aránya?""",
    solution_markdown_math=r"""A napsugarak párhuzamosak, ezért az ember és árnyéka, illetve a fa és árnyéka által meghatározott derékszögű háromszögek szögei páronként egyenlők: a két háromszög hasonló.

**a)** A megfelelő oldalak aránya egyenlő; a fa magassága $x$:

$$\frac{x}{14} = \frac{1{,}8}{2{,}4} = 0{,}75 \quad\Longrightarrow\quad x = 10{,}5\text{ m}.$$

**b)** A hasonlóság aránya $\lambda = \frac{14}{2{,}4} = \frac{35}{6} \approx 5{,}83$.

**Ellenőrzés:** $1{,}8 \cdot \frac{35}{6} = 10{,}5$. ✓

**Válasz:** a) a fa $10{,}5\text{ m}$ magas; b) $\lambda = \frac{35}{6} \approx 5{,}83$.""",
)

problem(
    "pelda-tankonyv-10",
    external_id="pt10-07",
    evfolyam=10, szint="kozepszint", temakor_fo="geometria", temakor_al="Thálész-tétel",
    nehezseg=3, tipus="gyakorlo", source_ref="131. oldal / 6. feladat", chapter_hint="V. Kerületi szögek, Thalész-tétel",
    ajanlott_pontszam=7, cimkek=["Bemutató"],
    statement_markdown_math=r"""Egy kör átmérője $AB = 13\text{ cm}$. A kör $C$ pontjára $AC = 5\text{ cm}$ teljesül.

a) Milyen hosszú a $BC$ húr?
b) Mekkora az $ABC$ háromszög területe?
c) Mekkora szöget zár be az $AC$ húr az $AB$ átmérővel?""",
    solution_markdown_math=r"""**a)** Thalész tétele szerint az átmérő fölé írt kerületi szög derékszög, tehát az $ABC$ háromszög $C$-nél derékszögű, átfogója $AB$. Pitagorasz tételével

$$BC = \sqrt{13^2 - 5^2} = \sqrt{144} = 12\text{ cm}.$$

**b)** $T = \frac{AC \cdot BC}{2} = \frac{5 \cdot 12}{2} = 30\text{ cm}^2$.

**c)** A keresett szög a háromszög $A$ csúcsnál lévő $\alpha$ szöge: $\cos \alpha = \frac{AC}{AB} = \frac{5}{13}$, ahonnan $\alpha \approx 67{,}38^\circ$.

**Válasz:** a) $12\text{ cm}$; b) $30\text{ cm}^2$; c) $\approx 67{,}4^\circ$.""",
)

problem(
    "pelda-tankonyv-10",
    external_id="pt10-08",
    evfolyam=10, szint="kozepszint", temakor_fo="valoszinuseg_statisztika", temakor_al="Klasszikus valószínűségi modell",
    nehezseg=2, tipus="gyakorlo", source_ref="196. oldal / 3. feladat", chapter_hint="VIII. Valószínűség",
    ajanlott_pontszam=6, cimkek=["Bemutató"],
    statement_markdown_math=r"""Két szabályos dobókockával egyszerre dobunk.

a) Mekkora a valószínűsége, hogy a dobott számok összege 7?
b) Mekkora a valószínűsége, hogy a dobott számok szorzata páros?
c) Mekkora a valószínűsége, hogy legalább az egyik kockán hatos van?""",
    solution_markdown_math=r"""A két kockát megkülönböztetve az összes (egyenlően valószínű) elemi esemény száma $6 \cdot 6 = 36$.

**a)** Kedvező esetek: $(1; 6), (2; 5), (3; 4), (4; 3), (5; 2), (6; 1)$, azaz 6 eset. $P = \frac{6}{36} = \frac{1}{6}$.

**b)** A szorzat pontosan akkor páratlan, ha mindkét szám páratlan: ez $3 \cdot 3 = 9$ eset. A komplementer eseménnyel $P = 1 - \frac{9}{36} = \frac{27}{36} = \frac{3}{4}$.

**c)** Egyik kockán sincs hatos $5 \cdot 5 = 25$ esetben, így $P = 1 - \frac{25}{36} = \frac{11}{36}$.

**Válasz:** a) $\frac{1}{6}$; b) $\frac{3}{4}$; c) $\frac{11}{36} \approx 0{,}306$.""",
)

problem(
    "pelda-tankonyv-10",
    external_id="pt10-09",
    evfolyam=10, szint="kozepszint", temakor_fo="valoszinuseg_statisztika", temakor_al="Statisztikai mutatók",
    nehezseg=2, tipus="gyakorlo", source_ref="208. oldal / 1. feladat", chapter_hint="IX. Statisztika",
    ajanlott_pontszam=7, cimkek=["Bemutató", "Diagram"],
    assets=[{"path": "assets/jegyek-oszlopdiagram.png", "role": "figure",
             "alt_hu": "Oszlopdiagram: egyes 2, kettes 4, hármas 7, négyes 8, ötös 4 tanuló"}],
    statement_markdown_math=r"""Egy osztály 25 tanulójának matematikadolgozat-jegyeit az alábbi oszlopdiagram mutatja.

![Oszlopdiagram a dolgozatjegyek gyakoriságáról](assets/jegyek-oszlopdiagram.png)

a) Készíts gyakorisági táblázatot a diagram alapján!
b) Számítsd ki a jegyek átlagát, mediánját és móduszát!
c) A tanulók hány százaléka kapott legalább négyest?""",
    solution_markdown_math=r"""**a)** A diagramról: egyes: 2, kettes: 4, hármas: 7, négyes: 8, ötös: 4 tanuló. **Ellenőrzés:** $2 + 4 + 7 + 8 + 4 = 25$. ✓

**b)** Az átlag a jegyek összege osztva a tanulók számával:

$$\bar{x} = \frac{1 \cdot 2 + 2 \cdot 4 + 3 \cdot 7 + 4 \cdot 8 + 5 \cdot 4}{25} = \frac{83}{25} = 3{,}32.$$

A medián a nagyság szerint rendezett 25 jegy közül a 13.: az első két jegy egyes, a 3–6. kettes, a 7–13. hármas, így a medián 3. A módusz a leggyakoribb jegy, a 4 (8 tanuló).

**c)** Legalább négyest $8 + 4 = 12$ tanuló kapott: $\frac{12}{25} = 0{,}48$, azaz 48%.

**Válasz:** b) átlag $3{,}32$, medián 3, módusz 4; c) 48%.""",
)

problem(
    "pelda-tankonyv-10",
    external_id="pt10-10",
    evfolyam=10, szint="kozepszint", temakor_fo="gondolkodasi_modszerek", temakor_al="Permutáció",
    nehezseg=2, tipus="beugro", source_ref="12. oldal / 2. feladat", chapter_hint="Ismétlés: kombinatorika",
    ajanlott_pontszam=4, cimkek=["Bemutató", "Röpdolgozat"],
    statement_markdown_math=r"""a) Hányféle sorrendben ülhet le öt barát egy ötszemélyes padra?
b) Hányféle sorrendben ülhetnek le, ha Anna és Bence mindenképpen egymás mellé szeretne ülni?""",
    solution_markdown_math=r"""**a)** Öt különböző elem permutációinak száma $5! = 120$.

**b)** Annát és Bencét tekintsük egyetlen „egységnek”. Ekkor négy elemet rendezünk sorba, ez $4! = 24$ lehetőség, és az egységen belül a két barát kétféle sorrendben ülhet. Összesen $24 \cdot 2 = 48$ sorrend van.

**Válasz:** a) 120; b) 48.""",
)

# ============================================================================= Érettségi 2011. május – közép (4)

problem(
    "erettsegi-2011-majus-kozep",
    external_id="2011-maj-k-02",
    evfolyam=12, szint="kozepszint", temakor_fo="gondolkodasi_modszerek", temakor_al="Halmazműveletek",
    nehezseg=1, tipus="gyakorlo", source_ref="2011. május I/2", chapter_hint="Halmazok",
    exam_part="I.", exam_number=2, official_points=3, ajanlott_pontszam=3,
    cimkek=["Érettségi-felkészítés"],
    statement_markdown_math=r"""Az $A$ halmaz elemei a 12 pozitív osztói, a $B$ halmaz elemei a 3-mal osztható egyjegyű pozitív egész számok. Adja meg az $A \cap B$ és az $A \setminus B$ halmazt elemei felsorolásával!""",
    solution_markdown_math=r"""$A = \{1; 2; 3; 4; 6; 12\}$ és $B = \{3; 6; 9\}$.

$A \cap B = \{3; 6\}$ *(1 pont)*, $A \setminus B = \{1; 2; 4; 12\}$ *(2 pont)*.

**Válasz:** $A \cap B = \{3; 6\}$, $A \setminus B = \{1; 2; 4; 12\}$.""",
)

problem(
    "erettsegi-2011-majus-kozep",
    external_id="2011-maj-k-05",
    evfolyam=12, szint="kozepszint", temakor_fo="fuggvenyek_analizis", temakor_al="Számtani sorozatok",
    nehezseg=2, tipus="gyakorlo", source_ref="2011. május I/5", chapter_hint="Sorozatok",
    exam_part="I.", exam_number=5, official_points=3, ajanlott_pontszam=3,
    cimkek=["Érettségi-felkészítés"],
    statement_markdown_math=r"""Egy számtani sorozat első tagja $-3$, differenciája $2{,}5$. Számítsa ki a sorozat 20. tagját és az első 20 tagjának összegét!""",
    solution_markdown_math=r"""$a_{20} = a_1 + 19d = -3 + 19 \cdot 2{,}5 = 44{,}5$ *(1 pont)*.

$$S_{20} = \frac{a_1 + a_{20}}{2} \cdot 20 = \frac{-3 + 44{,}5}{2} \cdot 20 = 415 \quad\text{(2 pont)}.$$

**Válasz:** $a_{20} = 44{,}5$, $S_{20} = 415$.""",
)

problem(
    "erettsegi-2011-majus-kozep",
    external_id="2011-maj-k-13",
    evfolyam=12, szint="kozepszint", temakor_fo="geometria", temakor_al="A kör egyenlete",
    nehezseg=3, tipus="gyakorlo", source_ref="2011. május II/A 13", chapter_hint="Koordinátageometria",
    exam_part="II/A.", exam_number=13, official_points=12, ajanlott_pontszam=12,
    cimkek=["Érettségi-felkészítés", "Koordinátageometria"],
    statement_markdown_math=r"""Adott a $k$ kör, amelynek egyenlete $x^2 + y^2 + 2x - 6y - 15 = 0$, valamint a $P(2{,}5; -1)$ pont.

a) Határozza meg a kör $K$ középpontjának koordinátáit és a kör sugarát! *(4 pont)*
b) Döntse el, hogy a $P$ pont a körön belül vagy a körön kívül helyezkedik-el! Válaszát indokolja! *(3 pont)*
c) Írja fel a $K$ és a $P$ ponton átmenő egyenes egyenletét! *(5 pont)*""",
    solution_markdown_math=r"""**a)** Teljes négyzetté alakítással:

$$(x + 1)^2 - 1 + (y - 3)^2 - 9 - 15 = 0 \quad\Longrightarrow\quad (x + 1)^2 + (y - 3)^2 = 25.$$

A kör középpontja $K(-1; 3)$, sugara $r = 5$.

**b)** $\overrightarrow{KP}(3{,}5; -4)$, így

$$KP = \sqrt{3{,}5^2 + (-4)^2} = \sqrt{12{,}25 + 16} = \sqrt{28{,}25} \approx 5{,}32.$$

Mivel $KP > r = 5$, a $P$ pont a körön kívül van. (Másképp: a $P$ koordinátáit a kör egyenletének bal oldalába helyettesítve $28{,}25 > 25$.)

**c)** Az egyenes irányvektora $\overrightarrow{KP}(3{,}5; -4)$, ennek kétszerese $(7; -8)$; egy normálvektor $\vec{n}(8; 7)$. A $K(-1; 3)$ ponton átmenő egyenes egyenlete

$$8x + 7y = 8 \cdot (-1) + 7 \cdot 3 = 13.$$

**Ellenőrzés:** $P$-re $8 \cdot 2{,}5 + 7 \cdot (-1) = 20 - 7 = 13$. ✓

**Válasz:** a) $K(-1; 3)$, $r = 5$; b) a körön kívül; c) $8x + 7y = 13$.""",
)

problem(
    "erettsegi-2011-majus-kozep",
    external_id="2011-maj-k-17",
    evfolyam=12, szint="kozepszint", temakor_fo="geometria", temakor_al="Térgeometria",
    nehezseg=4, tipus="temazaro", source_ref="2011. május II/B 17", chapter_hint="Térgeometria",
    exam_part="II/B.", exam_number=17, official_points=17, ajanlott_pontszam=17,
    cimkek=["Érettségi-felkészítés", "Térgeometria"],
    diagrams=[{
        "id": "forgaskup",
        "width_mm": 55,
        "spec": {
            "kind": "shape", "shape": "cone", "a": 0, "b": 0, "c": 0, "h": 8, "r": 6, "angle_deg": 0,
            "labels": {"r": "6 cm", "m": "8 cm", "s": "a"},
            "vertex_labels": False, "show_height": True, "show_radius": True,
        },
    }],
    statement_markdown_math=r"""Egy forgáskúp alapkörének sugara $6\text{ cm}$, magassága $8\text{ cm}$.

![Forgáskúp a sugár, a magasság és az alkotó jelölésével](diagram:forgaskup)

a) Számítsa ki a kúp térfogatát és felszínét! *(6 pont)*
b) Mekkora a kúp kiterített palástjának (körcikkének) középponti szöge? *(5 pont)*
c) A kúpot az alaplappal párhuzamos síkkal úgy vágjuk ketté, hogy a levágott kis kúp magassága $4\text{ cm}$ legyen. Az eredeti kúp térfogatának hány százaléka a kis kúp térfogata? *(6 pont)*""",
    solution_markdown_math=r"""**a)** $$V = \frac{r^2 \pi \cdot m}{3} = \frac{36\pi \cdot 8}{3} = 96\pi \approx 301{,}6\text{ cm}^3.$$

Az alkotó Pitagorasz tételével $a = \sqrt{6^2 + 8^2} = 10\text{ cm}$, így

$$A = r^2\pi + r\pi a = 36\pi + 60\pi = 96\pi \approx 301{,}6\text{ cm}^2.$$

**b)** A kiterített palást $a = 10\text{ cm}$ sugarú körcikk, ívhossza az alapkör kerülete, $2r\pi = 12\pi$. A középponti szög $\varphi$ az ívhosszal arányos:

$$\frac{\varphi}{360^\circ} = \frac{12\pi}{20\pi} \quad\Longrightarrow\quad \varphi = 216^\circ.$$

**c)** A levágott kis kúp hasonló az eredetihez, a hasonlóság aránya $\lambda = \frac{4}{8} = \frac{1}{2}$. Hasonló testek térfogatának aránya a hasonlósági arány köbe:

$$\frac{V_{\text{kis}}}{V} = \lambda^3 = \frac{1}{8} = 0{,}125.$$

**Válasz:** a) $V = 96\pi \approx 301{,}6\text{ cm}^3$, $A = 96\pi \approx 301{,}6\text{ cm}^2$; b) $216^\circ$; c) 12,5%.""",
)

# ============================================================================= Érettségi 2024. május – közép (4)

problem(
    "erettsegi-2024-majus-kozep",
    external_id="2024-maj-k-03",
    evfolyam=12, szint="kozepszint", temakor_fo="szamelmelet_algebra", temakor_al="Exponenciális egyenletek",
    nehezseg=1, tipus="beugro", source_ref="2024. május I/3", chapter_hint="Exponenciális egyenletek",
    exam_part="I.", exam_number=3, official_points=2, ajanlott_pontszam=2,
    cimkek=["Érettségi-felkészítés"],
    statement_markdown_math=r"""Oldja meg a valós számok halmazán a $3^{2x - 1} = 27$ egyenletet!""",
    solution_markdown_math=r"""$27 = 3^3$, és az exponenciális függvény kölcsönösen egyértelmű, ezért $2x - 1 = 3$ *(1 pont)*, ahonnan $x = 2$ *(1 pont)*.

**Ellenőrzés:** $3^{3} = 27$. ✓

**Válasz:** $x = 2$.""",
)

problem(
    "erettsegi-2024-majus-kozep",
    external_id="2024-maj-k-07",
    evfolyam=12, szint="kozepszint", temakor_fo="valoszinuseg_statisztika", temakor_al="Klasszikus valószínűségi modell",
    nehezseg=2, tipus="gyakorlo", source_ref="2024. május I/7", chapter_hint="Valószínűség",
    exam_part="I.", exam_number=7, official_points=3, ajanlott_pontszam=3,
    cimkek=["Érettségi-felkészítés"],
    statement_markdown_math=r"""Egy dobozban 4 piros és 6 kék golyó van. Visszatevés nélkül véletlenszerűen kihúzunk két golyót. Mekkora a valószínűsége, hogy mindkét kihúzott golyó piros? Válaszát indokolja!""",
    solution_markdown_math=r"""Az összes eset száma $\binom{10}{2} = 45$ *(1 pont)*, a kedvező eseteké $\binom{4}{2} = 6$ *(1 pont)*.

$$P = \frac{6}{45} = \frac{2}{15} \approx 0{,}133 \quad\text{(1 pont)}.$$

(Másképp: $\frac{4}{10} \cdot \frac{3}{9} = \frac{2}{15}$.)

**Válasz:** $\frac{2}{15} \approx 0{,}133$.""",
)

problem(
    "erettsegi-2024-majus-kozep",
    external_id="2024-maj-k-14",
    evfolyam=12, szint="kozepszint", temakor_fo="fuggvenyek_analizis", temakor_al="Kamatoskamat-számítás",
    nehezseg=3, tipus="gyakorlo", source_ref="2024. május II/A 14", chapter_hint="Mértani sorozatok",
    exam_part="II/A.", exam_number=14, official_points=12, ajanlott_pontszam=12,
    cimkek=["Érettségi-felkészítés", "Szöveges feladat"],
    statement_markdown_math=r"""Kata 500 000 forintot helyez el egy bankban évi 4%-os kamatos kamatra. A kamatot a bank minden év végén tőkésíti, és Kata a futamidő alatt nem vesz fel pénzt.

a) Mennyi pénz lesz a számlán 5 év elteltével? Válaszát ezer forintra kerekítve adja meg! *(4 pont)*
b) Legalább hány teljes év alatt nőne a betét értéke 800 000 forint fölé? *(5 pont)*
c) Egy másik bankban ugyanez az összeg 5 év alatt 620 000 forintra nő. Hány százalékos ebben a bankban az éves kamatláb? Válaszát egy tizedesjegyre kerekítve adja meg! *(3 pont)*""",
    solution_markdown_math=r"""**a)** Az évenkénti növekedés szorzója $q = 1{,}04$, így 5 év múlva

$$500\,000 \cdot 1{,}04^5 \approx 500\,000 \cdot 1{,}2167 \approx 608\,326 \text{ Ft},$$

azaz körülbelül $608\,000$ Ft lesz a számlán.

**b)** Az $500\,000 \cdot 1{,}04^n > 800\,000$ egyenlőtlenséget kell megoldani a pozitív egészek körében: $1{,}04^n > 1{,}6$. Mindkét oldal tízes alapú logaritmusát véve (a $\lg$ függvény szigorúan növekvő):

$$n > \frac{\lg 1{,}6}{\lg 1{,}04} \approx \frac{0{,}2041}{0{,}0170} \approx 11{,}98.$$

Tehát legalább 12 év kell. **Ellenőrzés:** $1{,}04^{11} \approx 1{,}539 < 1{,}6$, de $1{,}04^{12} \approx 1{,}601 > 1{,}6$.

**c)** Ha az éves szorzó $q$, akkor $500\,000 \cdot q^5 = 620\,000$, azaz $q^5 = 1{,}24$, így

$$q = \sqrt[5]{1{,}24} \approx 1{,}044.$$

**Válasz:** a) $\approx 608\,000$ Ft; b) 12 év; c) $\approx 4{,}4\%$.""",
)

problem(
    "erettsegi-2024-majus-kozep",
    external_id="2024-maj-k-16",
    evfolyam=12, szint="kozepszint", temakor_fo="valoszinuseg_statisztika", temakor_al="Statisztikai mutatók",
    nehezseg=4, tipus="temazaro", source_ref="2024. május II/B 16", chapter_hint="Statisztika",
    exam_part="II/B.", exam_number=16, official_points=17, ajanlott_pontszam=17,
    cimkek=["Érettségi-felkészítés", "Szöveges feladat"],
    statement_markdown_math=r"""Egy kosárlabdacsapat a bajnokság első tíz mérkőzésén a következő pontszámokat érte el:

72, 85, 64, 90, 78, 85, 69, 81, 85, 71.

a) Határozza meg a pontszámok átlagát, mediánját és móduszát! *(5 pont)*
b) Számítsa ki a pontszámok szórását! Válaszát egy tizedesjegyre kerekítve adja meg! *(4 pont)*
c) A csapat 12 játékosa közül az edző 5 kezdőjátékost választ. Hányféleképpen teheti ezt meg, ha a csapatkapitánynak mindenképpen a kezdők között kell lennie? *(3 pont)*
d) Mekkora a valószínűsége, hogy ha az edző a 12 játékos közül véletlenszerűen választaná ki az 5 kezdőt, akkor a csapat két legmagasabb játékosa is a kezdők között lenne? *(5 pont)*""",
    solution_markdown_math=r"""**a)** A pontszámok összege 780, így az átlag $\bar{x} = \frac{780}{10} = 78$. Nagyság szerint rendezve:

64, 69, 71, 72, 78, 81, 85, 85, 85, 90.

A medián a két középső érték átlaga: $\frac{78 + 81}{2} = 79{,}5$. A módusz a leggyakoribb érték: 85.

**b)** Az átlagtól való eltérések négyzetösszege

$$36 + 49 + 196 + 144 + 0 + 49 + 81 + 9 + 49 + 49 = 662,$$

így a szórás $\sigma = \sqrt{\frac{662}{10}} = \sqrt{66{,}2} \approx 8{,}1$.

**c)** A kapitány biztosan kezd, a további 4 kezdőt a maradék 11 játékosból választjuk: $\binom{11}{4} = 330$-féleképpen.

**d)** Összes eset: $\binom{12}{5} = 792$. Kedvező esetek: a két legmagasabb játékos mellé a többi 10 közül 3 játékost választunk, $\binom{10}{3} = 120$-féleképpen.

$$P = \frac{120}{792} = \frac{5}{33} \approx 0{,}152.$$

**Válasz:** a) átlag 78, medián $79{,}5$, módusz 85; b) $\sigma \approx 8{,}1$; c) 330; d) $\frac{5}{33} \approx 0{,}152$.""",
)


# ----------------------------------------------------------------------------- raster figure


def write_bar_chart(path):
    """Black-on-white bar chart of the test grades (pt10-09): 1→2, 2→4, 3→7, 4→8, 5→4."""
    from PIL import Image, ImageDraw, ImageFont

    w, h = 640, 420
    img = Image.new("L", (w, h), 255)
    d = ImageDraw.Draw(img)
    font_path = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
    font = ImageFont.truetype(font_path, 18)
    small = ImageFont.truetype(font_path, 16)
    left, bottom, top, right = 80, 350, 30, 610
    unit = (bottom - top - 20) / 9  # y axis 0..9
    # axes
    d.line([(left, bottom), (right, bottom)], fill=0, width=2)
    d.line([(left, bottom), (left, top)], fill=0, width=2)
    d.polygon([(left - 6, top + 10), (left + 6, top + 10), (left, top - 4)], fill=0)
    d.polygon([(right - 10, bottom - 6), (right - 10, bottom + 6), (right + 4, bottom)], fill=0)
    for v in range(0, 10):
        y = bottom - v * unit
        d.line([(left - 6, y), (left, y)], fill=0, width=2)
        if v:
            d.line([(left + 1, y), (right - 20, y)], fill=200, width=1)
        tw = d.textlength(str(v), font=small)
        d.text((left - 12 - tw, y - 9), str(v), fill=0, font=small)
    counts = [2, 4, 7, 8, 4]
    bar_w, gap = 60, 40
    for i, c in enumerate(counts):
        x0 = left + gap + i * (bar_w + gap)
        y0 = bottom - c * unit
        d.rectangle([x0, y0, x0 + bar_w, bottom - 1], fill=255, outline=0, width=2)
        for k in range(int(x0) - int(bottom - y0), int(x0 + bar_w), 10):  # hatching
            d.line([(max(k, x0), bottom - 1 - (max(k, x0) - k)),
                    (min(k + (bottom - y0), x0 + bar_w), bottom - 1 - (min(k + (bottom - y0), x0 + bar_w) - k))],
                   fill=0, width=1)
        label = str(i + 1)
        tw = d.textlength(label, font=font)
        d.text((x0 + bar_w / 2 - tw / 2, bottom + 8), label, fill=0, font=font)
    d.text((right - d.textlength("jegy", font=font) - 10, bottom + 34), "jegy", fill=0, font=font)
    d.text((left - 60, top - 26), "tanulók száma", fill=0, font=small)
    img = img.convert("1", dither=Image.Dither.NONE)
    img.save(path, optimize=True)


# ----------------------------------------------------------------------------- output


def main():
    for sid, source in SOURCES.items():
        out = os.path.join(HERE, sid)
        os.makedirs(out, exist_ok=True)
        lines = PROBLEMS[sid]
        manifest = {
            "schema_version": 1,
            "pack_id": f"hahn-matek-seed-{sid}",
            "created_at": CREATED_AT,
            "source": source,
            "problem_count": len(lines),
        }
        with open(os.path.join(out, "manifest.json"), "w", encoding="utf-8") as f:
            json.dump(manifest, f, ensure_ascii=False, indent=2)
            f.write("\n")
        with open(os.path.join(out, "problems.jsonl"), "w", encoding="utf-8") as f:
            for p in lines:
                f.write(json.dumps(p, ensure_ascii=False) + "\n")
    assets = os.path.join(HERE, "pelda-tankonyv-10", "assets")
    os.makedirs(assets, exist_ok=True)
    write_bar_chart(os.path.join(assets, "jegyek-oszlopdiagram.png"))
    total = sum(len(v) for v in PROBLEMS.values())
    print(f"{total} problems written")


if __name__ == "__main__":
    main()
