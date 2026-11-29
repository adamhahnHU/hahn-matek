/**
 * Matematikai Eszköztár contents, grouped exactly as SPEC §5.3. `template` is inserted into the live field
 * (`#@` = current selection, `#?` = empty placeholder box); `glyph` is the static preview on the button.
 */
import { hu } from "../../i18n/hu";

type ItemKey = keyof typeof hu.editor.ribbon.items;

export interface RibbonItem {
  key: ItemKey;
  template: string;
  glyph: string;
  label: string;
  tip: string;
  /** Wide structure buttons get a bigger preview. */
  big?: boolean;
}

export interface RibbonGroup {
  id: "structures" | "functions" | "greek" | "operators";
  label: string;
  items: RibbonItem[];
}

const B = "\\square";

function item(key: ItemKey, template: string, glyph = template, big = false): RibbonItem {
  const tips = hu.editor.ribbon.tips as Partial<Record<ItemKey, string>>;
  const label = hu.editor.ribbon.items[key];
  return { key, template, glyph, label, tip: tips[key] ?? label, big };
}

export const RIBBON: RibbonGroup[] = [
  {
    id: "structures",
    label: hu.editor.ribbon.structures,
    items: [
      item("frac", "\\frac{#@}{#?}", `\\frac{${B}}{${B}}`, true),
      item("sqrt", "\\sqrt{#@}", `\\sqrt{${B}}`, true),
      item("nroot", "\\sqrt[#?]{#@}", `\\sqrt[${B}]{${B}}`, true),
      item("power", "#@^{#?}", `${B}^{${B}}`, true),
      item("sub", "#@_{#?}", `${B}_{${B}}`, true),
      item("abs", "\\left|#@\\right|", `\\left|${B}\\right|`, true),
      item("paren", "\\left(#@\\right)", `\\left(${B}\\right)`, true),
      item("system", "\\begin{cases}#?\\\\#?\\end{cases}", `\\begin{cases}${B}\\\\${B}\\end{cases}`, true),
    ],
  },
  {
    id: "functions",
    label: hu.editor.ribbon.functions,
    items: [
      item("tg", "\\operatorname{tg}"),
      item("ctg", "\\operatorname{ctg}"),
      item("sin", "\\sin"),
      item("cos", "\\cos"),
      item("log", "\\log_{#?}", `\\log_{${B}}`),
      item("lg", "\\lg"),
      item("ln", "\\ln"),
      item("vec", "\\vec{#@}", "\\vec{v}"),
      item("vecAB", "\\overrightarrow{#@}", "\\overrightarrow{AB}"),
    ],
  },
  {
    id: "greek",
    label: hu.editor.ribbon.greek,
    items: [
      item("alpha", "\\alpha"),
      item("beta", "\\beta"),
      item("gamma", "\\gamma"),
      item("delta", "\\delta"),
      item("epsilon", "\\varepsilon"),
      item("pi", "\\pi"),
      item("phi", "\\varphi"),
      item("omega", "\\omega"),
    ],
  },
  {
    id: "operators",
    label: hu.editor.ribbon.operators,
    items: [
      item("cdot", "\\cdot"),
      item("div", ":"),
      item("pm", "\\pm"),
      item("eq", "="),
      item("neq", "\\neq"),
      item("approx", "\\approx"),
      item("lt", "<"),
      item("gt", ">"),
      item("le", "\\le"),
      item("ge", "\\ge"),
      item("in", "\\in"),
      item("notin", "\\notin"),
      item("subset", "\\subset"),
      item("cup", "\\cup"),
      item("cap", "\\cap"),
      item("setminus", "\\setminus"),
      item("N", "\\mathbb{N}"),
      item("Z", "\\mathbb{Z}"),
      item("Q", "\\mathbb{Q}"),
      item("R", "\\mathbb{R}"),
      item("empty", "\\emptyset"),
      item("infty", "\\infty"),
      item("degree", "^{\\circ}", `${B}^{\\circ}`),
    ],
  },
];
