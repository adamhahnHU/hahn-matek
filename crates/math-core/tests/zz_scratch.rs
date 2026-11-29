#[test]
fn dump() {
    let cases = [
        "3.5", "x = 3,5", "\\tan(x)", "\\cot x", "\\tg x + \\ctg(2x)", "2*3", "a \\times b", "\\vec{a}\\times\\vec{b}",
        "(2.5, -1)", "P(2.5, -1)", "[1, 4]", "]a, b[", "x \\in (1, 2)", "\\{1, 2, 3\\}", "f(2.5)", "f(x, y)", "(3,5)",
        "x <= 3", "x >= 3", "a != b", "n!=6", "x = 3 +- 2", "\\mathbf{v}", "\\mathbf{R}", "x \\in R", "f: R \\to R",
        "10cm", "5 m^2", "30°", "30^{\\circ}", "30\\degree", "20°C", "12 \\div 4", "1/2", "(a+b)/c", "2a/3b", "x^{1/2}",
        "\\sqrt[3]{x}", "-0.25", "\\overrightarrow{AB}", "\\begin{cases} x+y=3 \\\\ x-y=1 \\end{cases}", "x_{1,2} = 3",
        "sin x + cosx", "\\log_2 8", "\\lim_{x\\to 0} \\frac{\\sin x}{x}", "\\sum_{i=1}^{n} i^2", "|x-1| = 3",
        "\\left( \\frac{1}{2} \\right)^2", "\\binom{5}{2}", "x² − 5x + 6 = 0", "√(x+1)", "α + β = 90°", "10\\,\\text{cm}",
        "\\foo{x}", "{tg}x", "\\left\\rbrack a;b \\right\\lbrack", "\\frac{1}{x-2}", "A = \\{x \\in \\mathbb{R} : x > 0, x < 5\\}",
        "P(3{,}5;\\ -2)", "5min", "2 \\cdot 3", "x^2 - 5x + 6 = 0", "\\mathrm{sin} x",
    ];
    for c in cases {
        let n = hm_math_core::normalize(c);
        let n2 = hm_math_core::normalize(&n.latex);
        let codes: Vec<_> = n.warnings.iter().map(|w| format!("{:?}", w.code)).collect();
        println!("{c:40} => {:40} {} | typst: {} | plain: {}", n.latex, if n2.latex == n.latex {""} else {"!!NOT IDEMPOTENT!!"}, hm_math_core::to_typst(c), hm_math_core::to_plain_text(c));
        println!("    {codes:?}");
    }
}
