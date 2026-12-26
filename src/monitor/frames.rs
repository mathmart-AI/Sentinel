//! User-supplied PresentMon CSVs. Never start, install or contact a collector.
//! Summaries, not the capture, are retained for the duration of this session.
mod csv;
mod panel;
pub use panel::{Action, Imports, Slot};
#[cfg(test)]
mod tests;

use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Basis {
    Present,
    Cpu,
    Display,
}

impl Basis {
    pub fn name(self) -> &'static str {
        match self {
            Self::Present => "Présentations · appels Present",
            Self::Cpu => "Production · intervalles CPU",
            Self::Display => "Affichage · durée à l’écran",
        }
    }

    pub fn rate(self) -> &'static str {
        match self {
            Self::Present => "FPS présentés",
            Self::Cpu => "Images CPU/s",
            Self::Display => "FPS affichés",
        }
    }
}

#[derive(Debug)]
pub struct Stats {
    pub count: usize,
    pub seconds: f64,
    pub fps: f64,
    pub median: f64,
    pub p95: f64,
    pub p99: f64,
    pub slow: usize,
    pub slow_one_percent_fps: f64,
}

impl Stats {
    fn from_intervals(mut ms: Vec<f64>) -> Option<Self> {
        let count = ms.len();
        if count == 0 {
            return None;
        }
        let seconds = ms.iter().sum::<f64>() / 1000.0;
        ms.sort_unstable_by(f64::total_cmp);
        let percentile = |p: usize| ms[(count * p).div_ceil(100) - 1];
        let slowest = &ms[count - count.div_ceil(100)..];
        Some(Self {
            count,
            seconds,
            fps: count as f64 / seconds,
            median: percentile(50),
            p95: percentile(95),
            p99: percentile(99),
            slow: ms.iter().filter(|&&t| t > 1000.0 / 30.0).count(),
            slow_one_percent_fps: 1000.0 * slowest.len() as f64 / slowest.iter().sum::<f64>(),
        })
    }
}

#[derive(Debug)]
pub struct Stream {
    pub program: String,
    pub pid: u32,
    pub chain: u64,
    pub basis: Basis,
    pub stats: Stats,
    pub invalid: usize,
    pub no_baseline: bool,
    pub not_displayed: usize,
}

#[derive(Debug)]
pub struct Capture {
    pub streams: Vec<Stream>,
    pub empty: usize,
}

#[derive(Clone, Debug)]
pub struct Selection {
    pub capture: Arc<Capture>,
    pub index: usize,
}

impl Selection {
    pub fn stream(&self) -> &Stream {
        &self.capture.streams[self.index]
    }
}

impl Stream {
    pub fn comparable(&self, b: &Self) -> Result<(), &'static str> {
        if !self.program.eq_ignore_ascii_case(&b.program) {
            return Err("Exécutables différents.");
        }
        if self.basis != b.basis {
            return Err("Méthodes différentes. Sélectionnez le même indicateur.");
        }
        if self.invalid != 0 || b.invalid != 0 {
            return Err("Intervalles manquants ou invalides.");
        }
        let (a, b) = (&self.stats, &b.stats);
        if a.seconds.min(b.seconds) < 10. || a.count.min(b.count) < 100 {
            return Err("Prévoyez au moins 10 s et 100 intervalles valides par capture.");
        }
        if (a.seconds - b.seconds).abs() > 0.1 * a.seconds.max(b.seconds) {
            return Err("Les durées mesurées diffèrent de plus de 10 %.");
        }
        Ok(())
    }
}
