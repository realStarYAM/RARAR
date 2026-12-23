//! Progression, vitesse, temps restant, pause et annulation.
//! Dérivé de RustyRAR (© Sujalx7, MIT).

use serde::Serialize;
use std::collections::VecDeque;
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::error::{Error, Marker, Result};

/// Jeton coopératif de pause et d'annulation, partagé entre les threads de travail.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.paused.store(false, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused && !self.is_cancelled(), Ordering::SeqCst);
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    /// Bloque pendant une pause, échoue après une annulation.
    pub fn check(&self) -> Result<()> {
        while self.is_paused() && !self.is_cancelled() {
            std::thread::sleep(Duration::from_millis(20));
        }
        if self.is_cancelled() { Err(Error::Cancelled) } else { Ok(()) }
    }

    pub(crate) fn check_io(&self) -> io::Result<()> {
        self.check().map_err(|_| Marker::Cancelled.io())
    }

    pub(crate) fn flag(&self) -> Arc<AtomicBool> {
        self.cancelled.clone()
    }
}

/// Instantané de la progression.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressEvent {
    pub operation: String,
    pub current_file: String,
    pub files_done: u64,
    pub files_total: u64,
    /// Octets décompressés traités.
    pub bytes_done: u64,
    /// Total décompressé, 0 quand le format ne l'annonce pas.
    pub bytes_total: u64,
    /// Temps actif, pauses exclues.
    pub elapsed_ms: u64,
    pub eta_ms: Option<u64>,
    /// Vitesse sur les dernières secondes, en octets par seconde.
    pub speed: f64,
    /// Entre 0 et 100, ou `None` tant que le total est inconnu.
    pub percent: Option<f64>,
    pub paused: bool,
}

const WINDOW: f64 = 4.0;

struct Clock {
    started: Instant,
    paused_at: Option<Instant>,
    paused_total: Duration,
    /// (secondes actives, octets, travail)
    samples: VecDeque<(f64, u64, u64)>,
}

impl Clock {
    fn active(&self) -> Duration {
        let end = self.paused_at.unwrap_or_else(Instant::now);
        end.duration_since(self.started).saturating_sub(self.paused_total)
    }
}

pub struct ProgressTracker {
    operation: String,
    files_done: AtomicU64,
    files_total: AtomicU64,
    bytes_done: AtomicU64,
    bytes_total: AtomicU64,
    /// Travail mesuré autrement qu'en octets décompressés : pour un `.tar.gz`, le total
    /// décompressé est inconnu, on suit donc la position de lecture dans l'archive.
    input_done: AtomicU64,
    input_total: AtomicU64,
    last_emit_ms: AtomicU64,
    clock: Mutex<Clock>,
    current_file: Mutex<String>,
    callback: Option<Box<dyn Fn(ProgressEvent) + Send + Sync>>,
}

impl ProgressTracker {
    pub fn new(
        operation: impl Into<String>,
        callback: impl Fn(ProgressEvent) + Send + Sync + 'static,
    ) -> Self {
        Self { callback: Some(Box::new(callback)), ..Self::silent(operation) }
    }

    /// Sans rappel : l'interface interroge `snapshot()` à son rythme.
    pub fn silent(operation: impl Into<String>) -> Self {
        Self {
            operation: operation.into(),
            files_done: AtomicU64::new(0),
            files_total: AtomicU64::new(0),
            bytes_done: AtomicU64::new(0),
            bytes_total: AtomicU64::new(0),
            input_done: AtomicU64::new(0),
            input_total: AtomicU64::new(0),
            last_emit_ms: AtomicU64::new(0),
            clock: Mutex::new(Clock {
                started: Instant::now(),
                paused_at: None,
                paused_total: Duration::ZERO,
                samples: VecDeque::new(),
            }),
            current_file: Mutex::new(String::new()),
            callback: None,
        }
    }

    pub fn set_totals(&self, files: u64, bytes: u64) {
        self.files_total.store(files, Ordering::Relaxed);
        self.bytes_total.store(bytes, Ordering::Relaxed);
    }

    pub fn set_input_total(&self, bytes: u64) {
        self.input_total.store(bytes, Ordering::Relaxed);
    }

    pub fn set_current_file(&self, name: &str) {
        if let Ok(mut cur) = self.current_file.lock() {
            cur.clear();
            cur.push_str(name);
        }
        self.emit(false);
    }

    pub fn inc_files(&self, n: u64) {
        self.files_done.fetch_add(n, Ordering::Relaxed);
        self.emit(false);
    }

    pub fn inc_bytes(&self, n: u64) {
        self.bytes_done.fetch_add(n, Ordering::Relaxed);
        self.emit(false);
    }

    pub fn inc_input(&self, n: u64) {
        self.input_done.fetch_add(n, Ordering::Relaxed);
    }

    /// Fige ou relance l'horloge, pour que la pause ne fausse ni la vitesse ni le temps restant.
    pub fn set_paused(&self, paused: bool) {
        let Ok(mut clock) = self.clock.lock() else { return };
        match (paused, clock.paused_at) {
            (true, None) => clock.paused_at = Some(Instant::now()),
            (false, Some(at)) => {
                clock.paused_total += at.elapsed();
                clock.paused_at = None;
            }
            _ => {}
        }
    }

    pub fn finish(&self) {
        self.emit(true);
    }

    pub fn files_done(&self) -> u64 {
        self.files_done.load(Ordering::Relaxed)
    }

    pub fn bytes_done(&self) -> u64 {
        self.bytes_done.load(Ordering::Relaxed)
    }

    pub fn elapsed(&self) -> Duration {
        self.clock.lock().map(|c| c.active()).unwrap_or_default()
    }

    pub fn snapshot(&self) -> ProgressEvent {
        let bytes_done = self.bytes_done();
        let bytes_total = self.bytes_total.load(Ordering::Relaxed);
        let input_total = self.input_total.load(Ordering::Relaxed);
        let (work, total) = if input_total > 0 {
            (self.input_done.load(Ordering::Relaxed), input_total)
        } else {
            (bytes_done, bytes_total)
        };

        let mut clock = self.clock.lock().unwrap_or_else(|e| e.into_inner());
        let paused = clock.paused_at.is_some();
        let now = clock.active().as_secs_f64();
        if !paused && clock.samples.back().is_none_or(|s| now - s.0 >= 0.05) {
            clock.samples.push_back((now, bytes_done, work));
            while clock.samples.len() > 2 && now - clock.samples[1].0 >= WINDOW {
                clock.samples.pop_front();
            }
        }
        // Tant que la fenêtre n'est pas remplie, la mesure part du début de l'opération.
        let (t0, b0, w0) = match clock.samples.front() {
            Some(&s) if now >= WINDOW => s,
            _ => (0.0, 0, 0),
        };
        let span = (now - t0).max(1e-3);
        let speed = bytes_done.saturating_sub(b0) as f64 / span;
        let work_rate = work.saturating_sub(w0) as f64 / span;
        drop(clock);

        let percent = (total > 0).then(|| (work as f64 / total as f64 * 100.0).min(100.0));
        // Les premiers instants ne permettent aucune estimation honnête.
        let eta_ms = (now > 0.8 && work > 0 && total > work && work_rate > 1.0)
            .then(|| ((total - work) as f64 / work_rate * 1000.0) as u64);

        ProgressEvent {
            operation: self.operation.clone(),
            current_file: self.current_file.lock().map(|s| s.clone()).unwrap_or_default(),
            files_done: self.files_done(),
            files_total: self.files_total.load(Ordering::Relaxed),
            bytes_done,
            bytes_total,
            elapsed_ms: (now * 1000.0) as u64,
            eta_ms,
            speed,
            percent,
            paused,
        }
    }

    fn emit(&self, force: bool) {
        let Some(callback) = &self.callback else { return };
        let now = self.elapsed().as_millis() as u64;
        let prev = self.last_emit_ms.load(Ordering::Relaxed);
        if !force
            && (now.saturating_sub(prev) < 60
                || self
                    .last_emit_ms
                    .compare_exchange(prev, now, Ordering::Relaxed, Ordering::Relaxed)
                    .is_err())
        {
            return;
        }
        callback(self.snapshot());
    }
}

/// Compte ce qui est lu, et s'arrête pendant une pause ou après une annulation.
pub struct TrackedReader<'a, R> {
    inner: R,
    cancel: &'a CancelToken,
    count: Box<dyn Fn(u64) + Send + 'a>,
}

impl<'a, R> TrackedReader<'a, R> {
    /// Compte des octets décompressés (création d'archive).
    pub fn source(inner: R, tracker: &'a ProgressTracker, cancel: &'a CancelToken) -> Self {
        Self { inner, cancel, count: Box::new(|n| tracker.inc_bytes(n)) }
    }

    /// Compte la position de lecture dans l'archive (formats sans total annoncé).
    pub fn input(inner: R, tracker: &'a ProgressTracker, cancel: &'a CancelToken) -> Self {
        Self { inner, cancel, count: Box::new(|n| tracker.inc_input(n)) }
    }
}

impl<R: Read> Read for TrackedReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.cancel.check_io()?;
        let n = self.inner.read(buf)?;
        (self.count)(n as u64);
        Ok(n)
    }
}
