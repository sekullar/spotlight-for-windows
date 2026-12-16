//! The Rust core must answer like the 1.x JavaScript. The expected values in `tests/fixtures/*.json` are produced by
//! `tools/js-fixture/gen.js`, which runs the original functions from `main.js`.

use serde::Deserialize;
use spotlight_core::calc::{show, try_calc};
use spotlight_core::score::score;
use spotlight_core::text::norm;
use spotlight_core::{Cmd, Group, Hit, Index, Item, Kind};
use std::collections::HashMap;
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[derive(Deserialize)]
struct Pure {
    score: Vec<ScoreCase>,
    norm: Vec<NormCase>,
    calc: Vec<CalcCase>,
}
#[derive(Deserialize)]
struct ScoreCase {
    n: String,
    q: String,
    v: i32,
}
#[derive(Deserialize)]
struct NormCase {
    s: String,
    v: String,
}
#[derive(Deserialize)]
struct CalcCase {
    q: String,
    v: Option<f64>,
    s: Option<String>,
}

#[test]
fn score_norm_and_calc_match_js() {
    let p: Pure = serde_json::from_slice(&std::fs::read(fixtures().join("js_pure.json")).unwrap()).unwrap();
    for c in &p.score {
        assert_eq!(score(&c.n, &c.q), c.v, "score({:?}, {:?})", c.n, c.q);
    }
    for c in &p.norm {
        assert_eq!(norm(&c.s), c.v, "norm({:?})", c.s);
    }
    for c in &p.calc {
        let got = try_calc(&c.q);
        assert_eq!(got, c.v, "calc({:?})", c.q);
        if let (Some(g), Some(s)) = (got, &c.s) {
            assert_eq!(show(g), *s, "calc text {:?}", c.q);
        }
    }
}

#[derive(Deserialize)]
struct SearchFile {
    items: Vec<J>,
    usage: HashMap<String, u32>,
    cases: Vec<SCase>,
}
#[derive(Deserialize)]
struct J {
    name: String,
    path: String,
    kind: String,
}
#[derive(Deserialize)]
struct SCase {
    q: String,
    r: Vec<R>,
}
#[derive(Deserialize, Debug, PartialEq)]
struct R {
    group: String,
    kind: String,
    name: String,
    path: Option<String>,
    sub: Option<String>,
    top: bool,
}

fn group_name(g: Group) -> &'static str {
    match g {
        Group::Top => "top",
        Group::Apps => "apps",
        Group::Folders => "folders",
        Group::Docs => "docs",
        Group::Images => "images",
        Group::Audio => "audio",
        Group::Videos => "videos",
        Group::Other => "other",
    }
}

fn as_r(idx: &Index, h: &Hit) -> R {
    match h {
        Hit::Calc(v) => R { group: "calc".into(), kind: "calc".into(), name: format!("= {}", show(*v)), path: None, sub: Some("copy".into()), top: false },
        Hit::Cmd(Cmd::Quit) => R { group: "cmd".into(), kind: "cmd".into(), name: "quit".into(), path: None, sub: None, top: false },
        Hit::Cmd(Cmd::Rescan) => R { group: "cmd".into(), kind: "cmd".into(), name: "rescan".into(), path: None, sub: None, top: false },
        Hit::Web(q) => R { group: "web".into(), kind: "web".into(), name: q.clone(), path: None, sub: None, top: false },
        Hit::Item { group, top, idx: i } => {
            let it = &idx.items[*i];
            R {
                group: group_name(*group).into(),
                kind: it.kind.as_str().into(),
                name: it.name.clone(),
                path: Some(it.path.clone()),
                sub: it.sub().map(str::to_string),
                top: *top,
            }
        }
    }
}

/// Needs the private fixture made from the user's real index; skipped when it is not there.
#[test]
fn whole_search_matches_js_on_the_real_index() {
    let f = fixtures().join("js_search.json");
    let Ok(bytes) = std::fs::read(&f) else {
        eprintln!("skipped: {} not found", f.display());
        return;
    };
    let s: SearchFile = serde_json::from_slice(&bytes).unwrap();
    let idx = Index {
        items: s.items.into_iter().map(|j| Item::new(j.name, j.path, Kind::parse(&j.kind))).collect(),
        usage: s.usage,
    };
    let mut bad = 0;
    for c in &s.cases {
        let got: Vec<R> = idx.search(&c.q).iter().map(|h| as_r(&idx, h)).collect();
        if got != c.r {
            bad += 1;
            if bad <= 5 {
                eprintln!("MISMATCH for {:?}\n  js:   {:?}\n  rust: {:?}", c.q, c.r.iter().map(|r| (&r.group, &r.name)).collect::<Vec<_>>(), got.iter().map(|r| (&r.group, &r.name)).collect::<Vec<_>>());
            }
        }
    }
    assert_eq!(bad, 0, "{} of {} queries differ from the JavaScript", bad, s.cases.len());
}
