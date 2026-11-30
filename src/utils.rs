use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::mpsc::{self, Receiver};

use crate::constants::{APP_NAME, KB_PER_GB, KB_PER_MB, LOG_FILE};

/// Roda `work` numa thread; o resultado chega pelo canal.
pub fn in_background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    receiver
}

/// Diretório de estado do pmkill.
fn state_dir() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .map(|dir| dir.join(APP_NAME))
}

/// Acrescenta uma linha com data e hora ao log, ignorando falhas.
pub fn log(message: &str) {
    let Some(dir) = state_dir() else { return };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(dir.join(LOG_FILE)) else {
        return;
    };
    let now = jiff::Zoned::now().strftime("%Y-%m-%d %H:%M:%S");
    let _ = writeln!(file, "[{now}] {message}");
}

/// Primeiro número de um texto como "1234 kB"; ausente vira o padrão.
pub fn leading_number<T: FromStr + Default>(text: &str) -> T {
    text.split_whitespace().next().and_then(|word| word.parse().ok()).unwrap_or_default()
}

/// Quilobytes em MB ou GB legíveis.
pub fn human_kb(kb: u64) -> String {
    if kb >= KB_PER_GB {
        format!("{:.1} GB", kb as f64 / KB_PER_GB as f64)
    } else {
        format!("{} MB", kb / KB_PER_MB)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_leading_number() {
        assert_eq!(leading_number::<u64>("  1234 kB"), 1234);
        assert_eq!(leading_number::<u64>("x"), 0);
    }

    #[test]
    fn formats_sizes() {
        assert_eq!(human_kb(512 * KB_PER_MB), "512 MB");
        assert_eq!(human_kb(3 * KB_PER_GB / 2), "1.5 GB");
    }
}
