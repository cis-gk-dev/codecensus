//! Deterministic synthetic corpus for the benchmark (`scripts/bench.sh`).
//!
//! `cargo run --release --example gen_corpus -- <dir> <target-lines>` writes
//! Java, C#, JavaScript, TypeScript and PHP files of about 500 lines each, in
//! nested directories, until the target number of lines is reached. The same
//! arguments always give the same bytes. The code has branches, loops and
//! types, so the extractors do real work (parsing, metrics, graph).

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Lang {
    Java,
    CSharp,
    JavaScript,
    TypeScript,
    Php,
}

const LANGS: [Lang; 5] = [
    Lang::Java,
    Lang::CSharp,
    Lang::JavaScript,
    Lang::TypeScript,
    Lang::Php,
];

impl Lang {
    fn ext(self) -> &'static str {
        match self {
            Lang::Java => "java",
            Lang::CSharp => "cs",
            Lang::JavaScript => "js",
            Lang::TypeScript => "ts",
            Lang::Php => "php",
        }
    }

    /// How a local variable is spelled at its declaration and at later uses.
    fn declare(self, name: &str) -> String {
        match self {
            Lang::Java | Lang::CSharp => format!("int {name}"),
            Lang::JavaScript => format!("let {name}"),
            Lang::TypeScript => format!("let {name}: number"),
            Lang::Php => format!("${name}"),
        }
    }

    fn var(self, name: &str) -> String {
        match self {
            Lang::Php => format!("${name}"),
            _ => name.to_string(),
        }
    }
}

fn body(lang: Lang, rng: &mut Rng, out: &mut String, indent: &str) {
    let total = lang.var("total");
    let _ = writeln!(out, "{indent}{} = 0;", lang.declare("total"));
    for i in 0..(2 + rng.below(4)) {
        let name = format!("i{i}");
        let v = lang.var(&name);
        let _ = writeln!(
            out,
            "{indent}for ({} = 0; {v} < {}; {v}++) {{",
            lang.declare(&name),
            3 + rng.below(40)
        );
        let _ = writeln!(
            out,
            "{indent}    if ({v} % {} == 0 && {total} < {}) {{",
            2 + rng.below(5),
            100 + rng.below(900)
        );
        let _ = writeln!(
            out,
            "{indent}        {total} += {v} * {};",
            1 + rng.below(9)
        );
        let _ = writeln!(
            out,
            "{indent}    }} else if ({total} > {}) {{",
            rng.below(50)
        );
        let _ = writeln!(out, "{indent}        {total} -= {};", 1 + rng.below(5));
        let _ = writeln!(out, "{indent}    }}\n{indent}}}");
    }
    let _ = writeln!(out, "{indent}return {total};");
}

fn file(lang: Lang, index: usize, rng: &mut Rng) -> String {
    let mut out = String::new();
    let class = format!("Account{index}");
    let methods = 14 + rng.below(8);
    let package = index / 100;
    match lang {
        Lang::Java => {
            let _ = writeln!(
                out,
                "package acme.pkg{package};\n\nimport java.util.ArrayList;\nimport java.util.List;\n"
            );
            let _ = writeln!(
                out,
                "public class {class} {{\n    private final List<Integer> items = new ArrayList<>();\n"
            );
            for m in 0..methods {
                let _ = writeln!(out, "    public int compute{m}(int a, int b) {{");
                body(lang, rng, &mut out, "        ");
                let _ = writeln!(out, "    }}\n");
            }
            let _ = writeln!(out, "}}");
        }
        Lang::CSharp => {
            let _ = writeln!(
                out,
                "using System;\nusing System.Collections.Generic;\n\nnamespace Acme.Pkg{package}\n{{"
            );
            let _ = writeln!(
                out,
                "    public class {class}\n    {{\n        private readonly List<int> items = new List<int>();\n"
            );
            for m in 0..methods {
                let _ = writeln!(
                    out,
                    "        public int Compute{m}(int a, int b)\n        {{"
                );
                body(lang, rng, &mut out, "            ");
                let _ = writeln!(out, "        }}\n");
            }
            let _ = writeln!(out, "    }}\n}}");
        }
        Lang::JavaScript | Lang::TypeScript => {
            let args = if lang == Lang::TypeScript {
                "(a: number, b: number): number"
            } else {
                "(a, b)"
            };
            let _ = writeln!(out, "export class {class} {{");
            for m in 0..methods {
                let _ = writeln!(out, "  compute{m}{args} {{");
                body(lang, rng, &mut out, "    ");
                let _ = writeln!(out, "  }}\n");
            }
            let _ = writeln!(out, "}}");
        }
        Lang::Php => {
            let _ = writeln!(
                out,
                "<?php\nnamespace Acme\\Pkg{package};\n\nclass {class}\n{{"
            );
            for m in 0..methods {
                let _ = writeln!(out, "    public function compute{m}($a, $b)\n    {{");
                body(lang, rng, &mut out, "        ");
                let _ = writeln!(out, "    }}\n");
            }
            let _ = writeln!(out, "}}");
        }
    }
    out
}

fn main() {
    let usage = "usage: gen_corpus <dir> <target-lines>";
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().expect(usage));
    let target: u64 = args.next().and_then(|a| a.parse().ok()).expect(usage);
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut lines = 0u64;
    let mut index = 0usize;
    while lines < target {
        let lang = LANGS[index % LANGS.len()];
        let text = file(lang, index, &mut rng);
        lines += text.lines().count() as u64;
        let folder = dir
            .join(format!("m{}", index / 2000))
            .join(format!("p{}", (index / 40) % 50));
        fs::create_dir_all(&folder).expect("create directory");
        fs::write(folder.join(format!("Account{index}.{}", lang.ext())), text).expect("write file");
        index += 1;
    }
    eprintln!("wrote {index} files, {lines} lines under {}", dir.display());
}
