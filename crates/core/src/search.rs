use crate::calc::try_calc;
use crate::kind::Kind;
use crate::score::{mask, score};
use crate::text::norm;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub path: String,
    pub kind: Kind,
    /// `norm(name)`, kept so a query never normalises the index again
    pub n: String,
    /// letter mask of `n` (see `score::mask`)
    pub mask: u64,
}

impl Item {
    pub fn new(name: String, path: String, kind: Kind) -> Item {
        let n = norm(&name);
        let mask = mask(&n);
        Item { name, path, kind, n, mask }
    }

    /// Folder shown under a file result (apps have none).
    pub fn sub(&self) -> Option<&str> {
        if self.kind == Kind::App {
            return None;
        }
        let p = self.path.as_str();
        let cut = p.rfind(['\\', '/'])?;
        // `C:ile` has the folder `C:\` (like path.dirname)
        if cut == 2 && p.as_bytes().get(1) == Some(&b':') {
            return Some(&p[..3]);
        }
        Some(&p[..cut])
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Top,
    Apps,
    Folders,
    Docs,
    Images,
    Audio,
    Videos,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    Quit,
    Rescan,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Calc(f64),
    Cmd(Cmd),
    Item { group: Group, top: bool, idx: usize },
    Web(String),
}

/// (kind, group, max results), in display order
const GROUPS: [(Kind, Group, usize); 7] = [
    (Kind::App, Group::Apps, 5),
    (Kind::Folder, Group::Folders, 4),
    (Kind::Doc, Group::Docs, 4),
    (Kind::Image, Group::Images, 3),
    (Kind::Audio, Group::Audio, 3),
    (Kind::Video, Group::Videos, 3),
    (Kind::Other, Group::Other, 3),
];

#[derive(Default)]
pub struct Index {
    pub items: Vec<Item>,
    /// how many times each path was opened (path -> count)
    pub usage: HashMap<String, u32>,
}

impl Index {
    pub fn search(&self, q: &str) -> Vec<Hit> {
        let q = q.trim();
        if q.is_empty() {
            return Vec::new();
        }
        let nq = norm(q);
        let mut out: Vec<Hit> = Vec::new();

        if let Some(v) = try_calc(q) {
            out.push(Hit::Calc(v));
        }
        if matches!(nq.as_str(), "quit" | "exit" | "cikis") {
            out.push(Hit::Cmd(Cmd::Quit));
        }
        if matches!(nq.as_str(), "rescan" | "scan" | "yeniden tara" | "tara") {
            out.push(Hit::Cmd(Cmd::Rescan));
        }

        let qmask = mask(&nq);
        let mut scored: Vec<(i32, usize)> = Vec::new();
        for (idx, it) in self.items.iter().enumerate() {
            if qmask & !it.mask != 0 {
                continue; // a letter of the query is missing
            }
            let s = score(&it.n, &nq);
            if s > 0 {
                let used = self.usage.get(&it.path).copied().unwrap_or(0).min(10) as i32;
                scored.push((s + if it.kind == Kind::App { 20 } else { 0 } + used * 2, idx));
            }
        }
        // stable sort, best first (ties keep the index order, like the JavaScript sort)
        scored.sort_by(|a, b| b.0.cmp(&a.0));
        scored.truncate(120);
        let mut top: Vec<usize> = scored.into_iter().map(|x| x.1).collect();

        if !top.is_empty() && out.is_empty() {
            let idx = top.remove(0);
            out.push(Hit::Item { group: Group::Top, top: true, idx });
        }
        for (kind, group, limit) in GROUPS {
            for &idx in top.iter().filter(|&&i| self.items[i].kind == kind).take(limit) {
                out.push(Hit::Item { group, top: false, idx });
            }
        }
        out.push(Hit::Web(q.to_string()));
        out
    }

    pub fn record_open(&mut self, path: &str) {
        *self.usage.entry(path.to_string()).or_insert(0) += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idx() -> Index {
        let mut i = Index::default();
        for (n, p, k) in [
            ("Google Chrome", "C:\\a\\Google Chrome.lnk", Kind::App),
            ("Chrome Notes", "C:\\d\\Chrome Notes.txt", Kind::Doc),
            ("Calculator", "shell:AppsFolder\\calc", Kind::App),
        ] {
            i.items.push(Item::new(n.into(), p.into(), k));
        }
        i
    }

    #[test]
    fn top_hit_then_groups_then_web() {
        let r = idx().search("chrome");
        assert_eq!(r[0], Hit::Item { group: Group::Top, top: true, idx: 0 });
        assert_eq!(r[1], Hit::Item { group: Group::Docs, top: false, idx: 1 });
        assert_eq!(r.last(), Some(&Hit::Web("chrome".into())));
    }

    #[test]
    fn calc_replaces_top_hit() {
        let r = idx().search("2+2");
        assert_eq!(r[0], Hit::Calc(4.0));
        assert!(!r.iter().any(|h| matches!(h, Hit::Item { top: true, .. })));
    }

    #[test]
    fn commands() {
        assert_eq!(idx().search("QUIT")[0], Hit::Cmd(Cmd::Quit));
        assert_eq!(idx().search("tara")[0], Hit::Cmd(Cmd::Rescan));
    }
}
