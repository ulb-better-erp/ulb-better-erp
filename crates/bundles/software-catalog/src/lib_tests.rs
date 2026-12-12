//! Tests of whole files, and the generators the other test files share
//! (a fixed-seed generator: the same values on every run).

use serde_json::{Map, Value, json};

use super::{DEMO, Kind, read_file, write_file};

/// xorshift64*: small, deterministic, enough for generated test data.
#[derive(Debug)]
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub(crate) fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % bound as u64).unwrap_or(0)
    }

    pub(crate) fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    pub(crate) fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    pub(crate) fn text(&mut self) -> String {
        if self.chance(40) {
            return (*self.pick(tricky_texts())).to_owned();
        }
        let alphabet: Vec<char> = "abcXYZ019 -_.:#'\"\\äß€\n\t{}[]&*!|>%@`,?".chars().collect();
        (0..self.below(12)).map(|_| *self.pick(&alphabet)).collect()
    }

    pub(crate) fn scalar(&mut self) -> Value {
        match self.below(6) {
            0 => Value::Null,
            1 => json!(self.chance(50)),
            2 => json!(i64::try_from(self.next() >> 1).unwrap_or(0) - (1 << 62)),
            3 => json!(f64::from(u32::try_from(self.next() >> 40).unwrap_or(0)) / 8.0 + 0.5),
            _ => Value::String(self.text()),
        }
    }

    pub(crate) fn value(&mut self, depth: usize) -> Value {
        match if depth == 0 { 0 } else { self.below(4) } {
            0 | 1 => self.scalar(),
            2 => Value::Array((0..self.below(4)).map(|_| self.value(depth - 1)).collect()),
            _ => self.map_value(depth - 1),
        }
    }

    pub(crate) fn map_value(&mut self, depth: usize) -> Value {
        let mut map = Map::new();
        for _ in 0..self.below(5) {
            let key = self.text();
            let value = self.value(depth);
            map.insert(key, value);
        }
        Value::Object(map)
    }

    /// A name by Backstage's rule.
    pub(crate) fn name(&mut self) -> String {
        let words = ["katalog", "api", "db", "Suche", "v2", "x", "OPAC", "ezb", "doi"];
        let separators = ["-", "_", "."];
        let mut name = (*self.pick(&words)).to_owned();
        for _ in 0..self.below(3) {
            name.push_str(self.pick(&separators));
            name.push_str(self.pick(&words));
        }
        name
    }

    /// A valid document of a shown kind, with unknown fields sprinkled in.
    pub(crate) fn document(&mut self) -> Value {
        let kind = *self.pick(&Kind::ALL);
        json!({
            "apiVersion": "backstage.io/v1alpha1",
            "kind": kind.label(),
            "metadata": self.metadata(),
            "spec": self.spec(kind),
        })
    }

    fn metadata(&mut self) -> Value {
        let mut metadata = json!({ "name": self.name() });
        let namespace = json!(*self.pick(&["default", "ulb", "extern-1"]));
        let optional = [
            ("namespace", namespace),
            ("title", Value::String(self.text())),
            ("description", Value::String(self.text())),
            ("tags", json!(["java", "c++", "team:it-1"])),
            (
                "links",
                json!([{ "url": "https://gitlab.example.org/a", "title": self.text() }]),
            ),
            (
                "annotations",
                json!({ "backstage.io/techdocs-ref": "dir:.", "x": self.text() }),
            ),
        ];
        for (key, value) in optional {
            if self.chance(50) {
                metadata[key] = value;
            }
        }
        if self.chance(30) {
            metadata[self.text()] = self.value(2);
        }
        metadata
    }

    fn spec(&mut self, kind: Kind) -> Value {
        let mut spec = json!({ "owner": format!("group:{}", self.name()) });
        let (kind_type, lifecycle) = match kind {
            Kind::Component | Kind::Api => (Some("service"), true),
            Kind::Resource => (Some("database"), false),
            Kind::System | Kind::Domain => (None, false),
        };
        if let Some(kind_type) = kind_type {
            spec["type"] = json!(kind_type);
        }
        if lifecycle {
            spec["lifecycle"] = json!("production");
        }
        if kind == Kind::Api {
            spec["definition"] = Value::String(self.text() + "x");
        }
        if matches!(kind, Kind::Component | Kind::Resource) && self.chance(60) {
            spec["dependsOn"] = json!([
                format!("resource:{}", self.name()),
                format!("component:ulb/{}", self.name())
            ]);
        }
        if kind == Kind::Component && self.chance(50) {
            spec["providesApis"] = json!([self.name()]);
            spec["system"] = json!(self.name());
        }
        if self.chance(30) {
            spec[self.text()] = self.value(2);
        }
        spec
    }
}

/// Texts that a careless writer would turn into another value or broken
/// YAML.
pub(crate) fn tricky_texts() -> &'static [&'static str] {
    &TRICKY
}

const TRICKY: [&str; 51] = [
    "",
    " ",
    "true",
    "False",
    "null",
    "~",
    "12",
    "-3",
    "0x10",
    "1.5",
    "1e3",
    ".inf",
    "-.inf",
    ".nan",
    "yes",
    "no",
    "a: b",
    "a #b",
    "#x",
    "- x",
    "-",
    "? x",
    ": x",
    "[x]",
    "{x}",
    "'q'",
    "\"d\"",
    "@x",
    "`x`",
    "&a",
    "*a",
    "!tag",
    "|",
    ">",
    "%x",
    "x ",
    " x",
    "a\tb",
    "zeile\nzwei",
    "zeile\nzwei\n",
    "\n",
    "\nx",
    "x\n\n",
    "ä ö ü ß",
    "<script>alert(1)</script>",
    "a\\b",
    "---",
    "...",
    "x,y",
    "=",
    "<<",
];

#[test]
fn a_file_takes_good_documents_and_numbers_the_problems_of_bad_ones() {
    let text = "apiVersion: backstage.io/v1alpha1\nkind: System\nmetadata:\n  name: suche\nspec:\n  owner: team-a\n\
                ---\napiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: -bad\nspec:\n  owner: t\n";
    let read = read_file(text).expect("readable");
    assert_eq!(read.entities.len(), 1);
    assert_eq!(read.entities[0].reference.to_string(), "system:default/suche");
    let fields: Vec<(usize, &str)> = read
        .problems
        .iter()
        .map(|(at, problem)| (*at, problem.field.as_str()))
        .collect();
    assert_eq!(fields, [(2, "metadata.name"), (2, "spec.lifecycle"), (2, "spec.type")]);
}

#[test]
fn generated_files_round_trip_through_write_and_read() {
    let mut rng = Rng::new(0x00c0_ffee);
    for round in 0..300 {
        let documents: Vec<Value> = (0..=rng.below(4)).map(|_| rng.document()).collect();
        let text = write_file(&documents);
        let read = read_file(&text).unwrap_or_else(|error| panic!("round {round}: {error}\n{text}"));
        assert_eq!(read.problems, [], "round {round}:\n{text}");
        let back: Vec<Value> = read.entities.iter().map(|entity| entity.document.clone()).collect();
        assert_eq!(back, documents, "round {round}:\n{text}");
        // Writing again gives the same text: the order is canonical.
        assert_eq!(write_file(&back), text, "round {round}");
    }
}

#[test]
fn the_canonical_order_puts_the_envelope_and_known_keys_first() {
    let document = json!({
        "spec": { "x-own": 1, "owner": "t", "lifecycle": "production", "type": "service" },
        "metadata": { "tags": ["a"], "own": true, "name": "n", "title": "T" },
        "kind": "Component",
        "apiVersion": "backstage.io/v1alpha1",
    });
    assert_eq!(
        write_file(&[document]),
        "apiVersion: backstage.io/v1alpha1\nkind: Component\nmetadata:\n  name: n\n  title: T\n  tags:\n    - a\n  \
         own: true\nspec:\n  type: service\n  lifecycle: production\n  owner: t\n  x-own: 1\n"
    );
}

#[test]
fn the_demo_catalog_is_complete_and_points_nowhere_else() {
    let read = read_file(DEMO).expect("readable");
    assert_eq!(read.problems, []);
    assert_eq!(read.entities.len(), 14);
    assert_eq!(crate::entity::dangling(&read.entities), []);
    assert_eq!(crate::entity::duplicates(&read.entities), []);
    // Every shown kind is there, so every page has something to show.
    for kind in Kind::ALL {
        assert!(read.entities.iter().any(|entity| entity.kind == Some(kind)), "{kind:?}");
    }
}
