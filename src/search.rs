use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Instant;

use grep_regex::RegexMatcherBuilder;
use grep_searcher::{sinks, BinaryDetection, MmapChoice, SearcherBuilder};
use ignore::{types::TypesBuilder, WalkBuilder, WalkState};

// ── Public types ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct SearchResult {
    pub path: String,
    pub line: usize,
    pub text: String,
}

pub struct SearchOpts {
    pub case_insensitive: bool,
    pub whole_word: bool,
    pub use_regex: bool,
    pub file_type: String,
}

pub enum SearchEvent {
    Done(String),
    Error(String),
}

// ── Worker message (internal) ─────────────────────────────────────────────────

enum WorkerMsg {
    Batch(Vec<SearchResult>),
    Done(usize), // total files searched
    Error(String),
}

// ── BatchGuard ────────────────────────────────────────────────────────────────
// Accumulates results per worker thread and flushes on drop (thread end).

struct BatchGuard {
    batch: Vec<SearchResult>,
    tx: mpsc::Sender<WorkerMsg>,
}

impl BatchGuard {
    fn push_and_flush(&mut self, result: SearchResult) -> bool {
        self.batch.push(result);
        let batch = std::mem::take(&mut self.batch);
        self.tx.send(WorkerMsg::Batch(batch)).is_ok()
    }
}

impl Drop for BatchGuard {
    fn drop(&mut self) {
        if !self.batch.is_empty() {
            let items = std::mem::take(&mut self.batch);
            let _ = self.tx.send(WorkerMsg::Batch(items));
        }
    }
}

// ── SearchEngine ──────────────────────────────────────────────────────────────

pub struct SearchEngine {
    results: Vec<SearchResult>,
    running: bool,
    start: Option<Instant>,
    elapsed_secs: f32,
    files_searched: usize,
    rx: Option<mpsc::Receiver<WorkerMsg>>,
    cancel: Arc<AtomicBool>,
    selected_row: Option<usize>,
}

impl SearchEngine {
    pub fn new() -> Self {
        Self {
            results: Vec::new(),
            running: false,
            start: None,
            elapsed_secs: 0.0,
            files_searched: 0,
            rx: None,
            cancel: Arc::new(AtomicBool::new(false)),
            selected_row: None,
        }
    }

    pub fn start(
        &mut self,
        query: &str,
        dir: &str,
        opts: SearchOpts,
        known_types: HashSet<String>,
    ) {
        self.cancel.store(true, Ordering::SeqCst);
        self.cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.results.clear();
        self.selected_row = None;
        self.files_searched = 0;
        self.running = true;
        self.start = Some(Instant::now());
        self.elapsed_secs = 0.0;
        let query = query.to_string();
        let dir = dir.to_string();
        let flag = Arc::clone(&self.cancel);
        std::thread::spawn(move || run_search(query, dir, opts, known_types, tx, flag));
    }

    pub fn stop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.running = false;
    }

    /// Drains all available batches from the channel.
    /// Returns Some(event) only when the search naturally completes or errors.
    /// Suppresses Done/Error events if stop() was called first.
    pub fn poll(&mut self, ctx: &egui::Context) -> Option<SearchEvent> {
        let mut event = None;
        loop {
            let msg = match self.rx.as_ref().map(|rx| rx.try_recv()) {
                None => break,
                Some(Err(mpsc::TryRecvError::Empty)) => break,
                Some(Err(mpsc::TryRecvError::Disconnected)) => {
                    self.running = false;
                    self.rx = None;
                    break;
                }
                Some(Ok(m)) => m,
            };
            match msg {
                WorkerMsg::Batch(batch) => {
                    self.results.extend(batch);
                    ctx.request_repaint();
                }
                WorkerMsg::Done(files) => {
                    let was_running = self.running;
                    self.running = false;
                    self.files_searched = files;
                    self.elapsed_secs = self.start.map_or(0.0, |t| t.elapsed().as_secs_f32());
                    if was_running {
                        event = Some(SearchEvent::Done(format!(
                            "done  ·  {} matches  ·  {} files  ·  click row to copy path",
                            self.results.len(),
                            files
                        )));
                    }
                    self.rx = None;
                    ctx.request_repaint();
                    break;
                }
                WorkerMsg::Error(e) => {
                    let was_running = self.running;
                    self.running = false;
                    if was_running {
                        event = Some(SearchEvent::Error(format!("error: {}", e)));
                    }
                    self.rx = None;
                    ctx.request_repaint();
                    break;
                }
            }
        }
        event
    }

    pub fn tick_elapsed(&mut self) {
        if self.running {
            if let Some(start) = self.start {
                self.elapsed_secs = start.elapsed().as_secs_f32();
            }
        }
    }

    pub fn select_row(&mut self, idx: usize) -> String {
        self.selected_row = Some(idx);
        self.results[idx].path.clone()
    }

    pub fn is_running(&self) -> bool {
        self.running
    }
    pub fn results(&self) -> &[SearchResult] {
        &self.results
    }
    pub fn elapsed_secs(&self) -> f32 {
        self.elapsed_secs
    }
    pub fn selected_row(&self) -> Option<usize> {
        self.selected_row
    }
    pub fn match_count(&self) -> usize {
        self.results.len()
    }
    pub fn files_searched(&self) -> usize {
        self.files_searched
    }
}

// ── Worker thread ─────────────────────────────────────────────────────────────

fn run_search(
    query: String,
    dir: String,
    opts: SearchOpts,
    known_types: HashSet<String>,
    tx: mpsc::Sender<WorkerMsg>,
    cancel: Arc<AtomicBool>,
) {
    // Validate pattern upfront before spawning any thread
    if let Err(e) = RegexMatcherBuilder::new()
        .case_insensitive(opts.case_insensitive)
        .word(opts.whole_word)
        .fixed_strings(!opts.use_regex)
        .line_terminator(Some(b'\n'))
        .build(&query)
    {
        let _ = tx.send(WorkerMsg::Error(format!("invalid pattern: {}", e)));
        let _ = tx.send(WorkerMsg::Done(0));
        return;
    }

    // Build directory walker with optional file-type filter
    let mut walk = WalkBuilder::new(&dir);
    let ft = opts.file_type.trim().trim_start_matches('.');
    if !ft.is_empty() && ft != "all" {
        let mut tb = TypesBuilder::new();
        tb.add_defaults();
        if known_types.contains(ft) {
            tb.select(ft);
        } else {
            let _ = tb.add("_ext", &format!("*.{}", ft));
            tb.select("_ext");
        }
        if let Ok(types) = tb.build() {
            walk.types(types);
        }
    }

    let case_insensitive = opts.case_insensitive;
    let whole_word = opts.whole_word;
    let fixed_strings = !opts.use_regex;
    let files_counter = Arc::new(AtomicUsize::new(0));

    walk.build_parallel().run(|| {
        let tx = tx.clone();
        let cancel = Arc::clone(&cancel);
        let q = query.clone();
        let counter = Arc::clone(&files_counter);

        let matcher = match RegexMatcherBuilder::new()
            .case_insensitive(case_insensitive)
            .word(whole_word)
            .fixed_strings(fixed_strings)
            .line_terminator(Some(b'\n')) // enables FastLineSearcher / SliceByLine path
            .build(&q)
        {
            Ok(m) => m,
            Err(_) => return Box::new(|_| WalkState::Quit),
        };

        // encoding = None (default) + bom_sniffing = true (default):
        //   - UTF-8 files: slice_needs_transcoding = false → SliceByLine on mmap (zero-copy)
        //   - UTF-16 BOM files: bom detected → transcoding path (correct)
        // Previously setting encoding(UTF-8) forced slice_needs_transcoding = true for ALL
        // files, defeating memory_map entirely. Removing it restores the fast path.
        let mut searcher = SearcherBuilder::new()
            .line_number(true)
            .memory_map(unsafe { MmapChoice::auto() })
            .binary_detection(BinaryDetection::quit(0))
            .build();

        // BatchGuard keeps the worker/UI channel handoff in one place.
        let mut guard = BatchGuard {
            batch: Vec::with_capacity(1),
            tx: tx.clone(),
        };

        Box::new(move |result: Result<ignore::DirEntry, ignore::Error>| {
            if cancel.load(Ordering::Relaxed) {
                return WalkState::Quit;
            }
            let Ok(entry) = result else {
                return WalkState::Continue;
            };
            if !entry.path().is_file() {
                return WalkState::Continue;
            }

            counter.fetch_add(1, Ordering::Relaxed);
            let path_str = entry.path().to_string_lossy().to_string();

            // Non-move sink borrows guard, cancel, path_str from this scope.
            // search_path is synchronous, so all borrows are valid for its duration.
            let sink = sinks::UTF8(|lnum, line| {
                if cancel.load(Ordering::Relaxed) {
                    return Ok(false);
                }
                if !guard.push_and_flush(SearchResult {
                    path: path_str.clone(),
                    line: lnum as usize,
                    text: line
                        .trim_end_matches(|c| c == '\n' || c == '\r')
                        .to_string(),
                }) {
                    return Ok(false);
                }
                Ok(true)
            });

            let _ = searcher.search_path(&matcher, entry.path(), sink);
            WalkState::Continue
        })
    });

    let _ = tx.send(WorkerMsg::Done(files_counter.load(Ordering::Relaxed)));
}
