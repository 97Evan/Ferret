use std::collections::HashSet;
use std::path::Path;
use std::sync::{mpsc, Arc, Mutex};

use ignore::types::TypesBuilder;

// ── ExtScanner ────────────────────────────────────────────────────────────────

pub struct ExtScanner {
    known_types: Arc<Mutex<HashSet<String>>>,
    available_exts: Vec<String>,
    rx: Option<mpsc::Receiver<Vec<String>>>,
}

impl ExtScanner {
    pub fn new() -> Self {
        let known_types = Arc::new(Mutex::new(HashSet::new()));
        let kt = Arc::clone(&known_types);
        std::thread::spawn(move || {
            *kt.lock().unwrap() = fetch_known_types();
        });
        Self {
            known_types,
            available_exts: vec!["all".into()],
            rx: None,
        }
    }

    pub fn trigger_scan(&mut self, path: &str, ctx: &egui::Context) {
        let path = path.trim().to_string();
        if path.is_empty() {
            return;
        }
        let pb = std::path::PathBuf::from(&path);
        if !pb.is_dir() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(scan_dir_extensions(&pb));
        });
        ctx.request_repaint();
    }

    /// Polls the scan result. Updates `ext_filter` if the current value is no longer valid.
    pub fn poll(&mut self, ext_filter: &mut String, ctx: &egui::Context) {
        let result = self.rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(exts) = result {
            let mut v = vec!["all".to_string()];
            v.extend(exts);
            if !v.contains(ext_filter) {
                *ext_filter = "all".into();
            }
            self.available_exts = v;
            self.rx = None;
            ctx.request_repaint();
        }
    }

    pub fn known_types(&self) -> std::sync::MutexGuard<'_, HashSet<String>> {
        self.known_types.lock().unwrap()
    }

    pub fn available_exts(&self) -> &[String] {
        &self.available_exts
    }

    pub fn is_scanning(&self) -> bool {
        self.rx.is_some()
    }
}

// ── Internal helpers ──────────────────────────────────────────────────────────

fn fetch_known_types() -> HashSet<String> {
    let mut tb = TypesBuilder::new();
    tb.add_defaults();
    tb.definitions()
        .iter()
        .map(|def| def.name().to_string())
        .collect()
}

pub fn scan_dir_extensions(path: &Path) -> Vec<String> {
    let mut exts = HashSet::new();
    let mut count = 0usize;
    for entry in ignore::Walk::new(path) {
        if count >= 2000 {
            break;
        }
        let Ok(entry) = entry else { continue };
        if entry.path().is_file() {
            count += 1;
            if let Some(ext) = entry.path().extension() {
                exts.insert(ext.to_string_lossy().to_lowercase());
            }
        }
    }
    let mut v: Vec<String> = exts.into_iter().collect();
    v.sort();
    v
}
