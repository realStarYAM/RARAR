//! Tailles, durées et phrases affichées.

use rarar_core::{OperationSummary, ProgressEvent};

/// Espace insécable, entre un nombre et son unité.
const NBSP: char = '\u{a0}';

/// « 4,2 Mo », avec les mêmes unités que les gestionnaires de fichiers de Linux (1 ko = 1000 octets).
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["o", "ko", "Mo", "Go", "To", "Po"];
    let (mut value, mut unit) = (bytes as f64, 0);
    while value >= 999.5 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    let digits = if unit == 0 || value >= 99.95 { 0 } else { 1 };
    let number = format!("{value:.digits$}");
    let number = number.strip_suffix(".0").unwrap_or(&number).replace('.', ",");
    format!("{number}{NBSP}{}", UNITS[unit])
}

/// « 1 fichier », « 4 384 fichiers ».
pub fn count(n: u64, singular: &str, plural: &str) -> String {
    let digits = n.to_string();
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(NBSP);
        }
        grouped.push(c);
    }
    format!("{grouped} {}", if n < 2 { singular } else { plural })
}

pub fn files(n: u64) -> String {
    count(n, "fichier", "fichiers")
}

/// Durée courte : « 8 s », « 3 min 20 s », « 1 h 05 min ».
pub fn duration(milliseconds: u64) -> String {
    let s = milliseconds.div_ceil(1000).max(1);
    match (s, s % 60) {
        (..60, _) => format!("{s} s"),
        (..3600, 0) => format!("{} min", s / 60),
        (..3600, rest) => format!("{} min {rest} s", s / 60),
        _ => format!("{} h {:02} min", s / 3600, s % 3600 / 60),
    }
}

/// Ligne d'état d'un travail en cours : « 42 %, 312 Mo/s, reste 12 s ».
pub fn status(p: &ProgressEvent) -> String {
    let mut parts = Vec::new();
    if let Some(percent) = p.percent {
        parts.push(format!("{}{NBSP}%", percent as u32));
    }
    if p.paused {
        parts.push("en pause".into());
    } else {
        if p.speed >= 1.0 {
            parts.push(format!("{}/s", size(p.speed as u64)));
        }
        if let Some(eta) = p.eta_ms.filter(|&eta| eta > 0) {
            parts.push(format!("reste {}", duration(eta)));
        }
    }
    if parts.is_empty() { "Préparation…".into() } else { parts.join("  ·  ") }
}

pub fn summary(s: &OperationSummary) -> String {
    let mut parts = vec![files(s.files_processed)];
    parts.push(match s.archive_size {
        Some(packed) => {
            let saved = match s.bytes_processed {
                total if total > packed => (100.0 - packed as f64 / total as f64 * 100.0) as u32,
                _ => 0,
            };
            if saved > 0 { format!("{}, soit {saved}{NBSP}% de moins", size(packed)) } else { size(packed) }
        }
        None => size(s.bytes_processed),
    });
    parts.push(format!("en {}", duration(s.elapsed_ms)));
    if s.skipped > 0 {
        parts.push(count(s.skipped, "élément ignoré", "éléments ignorés"));
    }
    parts.join("  ·  ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_counts_and_durations() {
        assert_eq!(size(0), "0\u{a0}o");
        assert_eq!(size(999), "999\u{a0}o");
        assert_eq!(size(1500), "1,5\u{a0}ko");
        assert_eq!(size(1_000_000), "1\u{a0}Mo");
        assert_eq!(size(999_999), "1\u{a0}Mo");
        assert_eq!(size(123_456_789), "123\u{a0}Mo");
        assert_eq!(files(1), "1 fichier");
        assert_eq!(files(4384), "4\u{a0}384 fichiers");
        assert_eq!(duration(10), "1 s");
        assert_eq!(duration(200_000), "3 min 20 s");
        assert_eq!(duration(3_900_000), "1 h 05 min");
    }
}
