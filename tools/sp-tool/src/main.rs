use spotlight_core::{scan, store, Hit, Index, Item};
use std::path::PathBuf;
use std::time::Instant;

fn data_dir() -> PathBuf {
    let d = std::env::var_os("SP_DATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let _ = std::fs::create_dir_all(&d);
    d
}

fn describe(idx: &Index, h: &Hit) -> String {
    match h {
        Hit::Calc(v) => format!("calc   = {}", spotlight_core::calc::show(*v)),
        Hit::Cmd(c) => format!("cmd    {:?}", c),
        Hit::Web(q) => format!("web    {}", q),
        Hit::Item { group, top, idx: i } => {
            let it: &Item = &idx.items[*i];
            format!("{:?}{} {} ({})", group, if *top { " *" } else { "" }, it.name, it.path)
        }
    }
}

fn load(dir: &PathBuf) -> Index {
    let t = Instant::now();
    let items = store::load_index(&dir.join("index.bin")).unwrap_or_else(|_| {
        eprintln!("no index.bin, scanning first");
        let it = scan::scan();
        let _ = store::save_index(&dir.join("index.bin"), &it);
        it
    });
    let usage = store::load_usage(&dir.join("usage.bin")).unwrap_or_default();
    eprintln!("loaded {} items in {:.1} ms", items.len(), t.elapsed().as_secs_f64() * 1000.0);
    Index { items, usage }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = data_dir();
    match args.get(1).map(String::as_str) {
        Some("scan") => {
            let t = Instant::now();
            let items = scan::scan();
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            let apps = items.iter().filter(|i| i.kind == spotlight_core::Kind::App).count();
            println!("scanned {} items ({} apps) in {:.0} ms", items.len(), apps, ms);
            store::save_index(&dir.join("index.bin"), &items).unwrap();
            println!("index.bin {} bytes", std::fs::metadata(dir.join("index.bin")).map(|m| m.len()).unwrap_or(0));
        }
        Some("startapps") => {
            let t = Instant::now();
            let l = spotlight_core::startapps::list();
            println!("{} start apps in {:.0} ms", l.len(), t.elapsed().as_secs_f64() * 1000.0);
            let all = args.get(2).map(String::as_str) == Some("all");
            for (n, p) in l.iter().take(if all { usize::MAX } else { 5 }) {
                println!("  {} -> {}", n, p);
            }
        }
        Some("import") => {
            // sp-tool import <index.json> [usage.json]
            let items = store::import_index_json(std::path::Path::new(&args[2])).unwrap();
            store::save_index(&dir.join("index.bin"), &items).unwrap();
            println!("imported {} items", items.len());
            if let Some(u) = args.get(3) {
                let usage = store::import_usage_json(std::path::Path::new(u)).unwrap();
                store::save_usage(&dir.join("usage.bin"), &usage).unwrap();
                println!("imported usage for {} paths", usage.len());
            }
        }
        Some("synth") => {
            // sp-tool synth <n>: grows the saved index to n items by repeating names with a number (for load/query timing)
            let n: usize = args[2].parse().unwrap();
            let base = store::load_index(&dir.join("index.bin")).unwrap();
            let items: Vec<Item> = (0..n)
                .map(|i| {
                    let b = &base[i % base.len()];
                    Item::new(format!("{} {}", b.name, i / base.len()), format!("{}#{}", b.path, i), b.kind)
                })
                .collect();
            store::save_index(&dir.join("index.bin"), &items).unwrap();
            println!("synthetic index: {} items, {} bytes", n, std::fs::metadata(dir.join("index.bin")).unwrap().len());
        }
        Some("export") => {
            for it in store::load_index(&dir.join("index.bin")).unwrap() {
                println!("{}	{}	{}", it.kind.as_str(), it.name, it.path);
            }
        }
        Some("search") => {
            let idx = load(&dir);
            let q = args[2..].join(" ");
            let t = Instant::now();
            let r = idx.search(&q);
            let us = t.elapsed().as_secs_f64() * 1e6;
            for h in &r {
                println!("{}", describe(&idx, h));
            }
            eprintln!("{} hits in {:.0} us", r.len(), us);
        }
        Some("bench") => {
            let idx = load(&dir);
            let qs = ["chrome", "vs", "calc", "doc", "foto", "müzik", "12*8+4", "zz", "a", "setup", "pdf", "istanbul", "game", "dis", "x"];
            let mut total = 0.0;
            let mut worst = 0.0f64;
            let rounds = 20;
            for _ in 0..rounds {
                for q in qs {
                    let t = Instant::now();
                    let r = idx.search(q);
                    let ms = t.elapsed().as_secs_f64() * 1000.0;
                    std::hint::black_box(r);
                    total += ms;
                    worst = worst.max(ms);
                }
            }
            println!(
                "{} items | {} queries | mean {:.2} ms | worst {:.2} ms",
                idx.items.len(),
                rounds * qs.len(),
                total / (rounds * qs.len()) as f64,
                worst
            );
        }
        _ => eprintln!("usage: sp-tool scan | startapps | import <index.json> [usage.json] | search <q> | bench   (SP_DATA = data folder)"),
    }
}
