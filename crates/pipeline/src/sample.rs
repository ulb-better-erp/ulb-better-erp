//! Random valid pipelines for the property tests and for the CI check that
//! the canonical form is a fixed point of `ruff format`
//! (`cargo xtask bi-pipeline-samples`). Deterministic per seed.

use super::{FORMAT, Kind, Layer, Node, SCHEDULES, Spec};

/// xorshift64*: small, deterministic, enough for generated test data.
#[derive(Debug)]
pub struct Rng(u64);

impl Rng {
    /// A generator for `seed` (any value, 0 included).
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }

    /// The next number.
    pub const fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number below `bound` (at least 1).
    pub fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound.max(1)).unwrap_or(1)).unwrap_or(0)
    }

    /// True in about one of `n` calls.
    pub fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }

    fn ident(&mut self, len: usize) -> String {
        const FIRST: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
        const REST: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
        let mut out = String::from(char::from(FIRST[self.below(FIRST.len())]));
        for _ in 1..len.max(1) {
            out.push(char::from(REST[self.below(REST.len())]));
        }
        out
    }
}

const WORDS: &[&str] = &[
    "tickets", "per", "day", "team's", "\"open\"", "lead", "time", "it's", "Bücher", "Ausleihe", "OPAC", "a", "of",
];

fn sentence(rng: &mut Rng, words: usize) -> String {
    let mut out: Vec<&str> = (0..words.max(1)).map(|_| rng.pick(WORDS)).collect();
    if out.last().is_some_and(|word| word.ends_with('"')) {
        out.push("end");
    }
    out.join(" ")
}

fn doc(rng: &mut Rng) -> String {
    let text = match rng.below(4) {
        0 => String::new(),
        1 => format!("{}.", {
            let words = 3 + rng.below(20);
            sentence(rng, words)
        }),
        2 => format!("{}.\n\n{}.", sentence(rng, 4), sentence(rng, 6)),
        _ => format!("{}:\n  indented {}\nlast line.", sentence(rng, 2), sentence(rng, 2)),
    };
    if text.starts_with('"') {
        format!("The {text}")
    } else {
        text
    }
}

/// A valid pipeline for `seed`.
#[must_use]
pub fn sample(seed: u64) -> Spec {
    let mut rng = Rng::new(seed);
    let key = format!("p{}", {
        let len = 2 + rng.below(38);
        rng.ident(len)
    });
    let mut title = {
        let words = 1 + rng.below(18);
        sentence(&mut rng, words)
    };
    title.truncate(title.char_indices().nth(110).map_or(title.len(), |(at, _)| at));
    let title = title.trim().to_owned();
    let title = if title.ends_with('\\') || title.is_empty() {
        "Title".to_owned()
    } else {
        title
    };
    let schedule = if rng.one_in(4) {
        None
    } else {
        Some(rng.pick(&SCHEDULES).to_owned())
    };
    let mut module_doc = doc(&mut rng);
    if module_doc.is_empty() {
        "Pipeline.".clone_into(&mut module_doc);
    }
    let mut nodes: Vec<Node> = Vec::new();
    for index in 0..=rng.below(12) {
        nodes.push(node(&mut rng, index, &nodes));
    }
    Spec {
        format: FORMAT.to_owned(),
        key,
        title,
        schedule,
        doc: module_doc,
        nodes,
    }
}

fn node(rng: &mut Rng, index: usize, before: &[Node]) -> Node {
    let layer = if index == 0 || rng.one_in(3) {
        Layer::Bronze
    } else if rng.one_in(2) {
        Layer::Silver
    } else {
        Layer::Gold
    };
    let long = rng.one_in(5);
    let len = if long { 40 } else { 1 + rng.below(12) };
    let name = format!("{}_{}{index}", layer.name(), rng.ident(len));
    let doc = doc(rng);
    if layer == Layer::Bronze {
        return Node {
            name,
            doc,
            inputs: Vec::new(),
            kind: source(rng),
        };
    }
    let mut inputs: Vec<String> = before
        .iter()
        .filter(|node| node.kind.layer() <= layer && rng.one_in(2))
        .map(|node| node.name.clone())
        .collect();
    if inputs.is_empty() || rng.one_in(6) {
        let len = 1 + rng.below(30);
        inputs.push(format!("silver_external_{}", rng.ident(len)));
    }
    let kind = if rng.one_in(3) {
        Kind::Python {
            layer,
            code: code(rng, &inputs),
        }
    } else {
        Kind::Sql {
            layer,
            sql: query(rng, &inputs),
        }
    };
    Node {
        name,
        doc,
        inputs,
        kind,
    }
}

fn source(rng: &mut Rng) -> Kind {
    let most = if rng.one_in(3) { 7 } else { 2 };
    if rng.one_in(8) {
        // One service too long for its line: stays alone between the brackets.
        let name = rng.ident(70);
        return Kind::Source {
            api: "/api/a".to_owned(),
            services: vec![format!("component:default/{name}")],
        };
    }
    let services = (0..=rng.below(most))
        .map(|at| {
            let len = 1 + rng.below(14);
            format!("component:default/{}{at}", rng.ident(len))
        })
        .collect();
    let (first, second) = (3 + rng.below(10), 1 + rng.below(30));
    let api = format!("/api/{}/{}", rng.ident(first), rng.ident(second));
    Kind::Source { api, services }
}

fn query(rng: &mut Rng, inputs: &[String]) -> String {
    let mut lines = vec![
        "SELECT".to_owned(),
        "    t0.id,".to_owned(),
        "    'x \"y\"' AS label".to_owned(),
    ];
    for (at, input) in inputs.iter().enumerate() {
        let join = if at == 0 { "FROM" } else { "JOIN" };
        lines.push(format!(
            "{join} {{{input}}} AS t{at}{}",
            if at == 0 { "" } else { " ON true" }
        ));
        if rng.one_in(4) {
            lines.push(String::new());
        }
    }
    if rng.one_in(3) {
        lines.push("WHERE doc->>'state' = 'open'  ".to_owned());
    }
    lines.join("\n").trim_end_matches('\n').to_owned()
}

fn code(rng: &mut Rng, inputs: &[String]) -> String {
    let mut lines = vec![format!("rows = list({})", inputs[0])];
    if rng.one_in(2) {
        lines.push("for row in rows:".to_owned());
        lines.push("    # keep open rows only".to_owned());
        lines.push("    row[\"open\"] = row.get(\"state\") == \"open\"".to_owned());
        lines.push(String::new());
    }
    lines.push("return rows".to_owned());
    lines.join("\n")
}
