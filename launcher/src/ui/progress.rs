use super::{MainWindow, State};
use crate::tools::{Progress, Reporter};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::Arc,
    time::Instant,
};

pub(super) fn progress_detail(progress: &Progress) -> String {
    let status = progress
        .status
        .rsplit(['\r', '\n'])
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim();
    let status = if progress.activity == "Extracting disc" {
        status
            .strip_prefix("extracting ")
            .and_then(|path| path.rsplit(['\\', '/']).next())
            .unwrap_or(status)
    } else {
        status
    };
    let percent = if progress.percent >= 0 {
        format!(" ({}%)", progress.percent)
    } else {
        String::new()
    };
    format!("{} / {status}{percent}", progress.activity)
}

pub(super) fn fail(window: &MainWindow, state: &mut State, message: &str) {
    state.failure = true;
    window.set_busy(false);
    window.set_heading("Needs attention".into());
    window.set_status("Needs attention".into());
    window.set_description(message.into());
    window.set_primary_label("Back to game".into());
    window.set_primary_enabled(true);
    if let Some(path) = state
        .destination
        .as_ref()
        .map(|p| p.join("out/launcher/latest.log"))
        .filter(|p| p.is_file())
    {
        window.set_secondary_label("Open launcher log".into());
        let log = log_preview(&path).unwrap_or_else(|e| format!("Could not read the log: {e}"));
        window.set_log_text(log.into());
    }
}

pub(super) fn log_preview(path: &Path) -> std::io::Result<String> {
    const BYTES: u64 = 64 * 1024;
    let mut file = fs::File::open(path)?;
    let start = file.metadata()?.len().saturating_sub(BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(BYTES).read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    let text = if start > 0 {
        text.split_once(['\r', '\n'])
            .map_or(text.as_ref(), |(_, tail)| tail)
    } else {
        &text
    };
    let mut lines: Vec<_> = text
        .rsplit(['\r', '\n'])
        .filter(|line| !line.is_empty())
        .take(200)
        .map(|line| {
            let mut preview: String = line.chars().take(512).collect();
            if preview.len() < line.len() {
                preview.push('…');
            }
            preview
        })
        .collect();
    lines.reverse();
    Ok(lines.join("\n"))
}

pub(super) fn reporter(state: &State) -> Reporter {
    let progress = state.progress.clone();
    Arc::new(move |p| {
        *progress.lock().unwrap() = Some(p);
    })
}

pub(super) fn begin(window: &MainWindow, state: &mut State, heading: &str) {
    *state.progress.lock().unwrap() = None;
    window.set_elapsed("Elapsed 00:00:00".into());
    window.set_busy(true);
    window.set_heading(heading.into());
    window.set_description("Keep the launcher open while this finishes.".into());
    window.set_status("Working".into());
    window.set_primary_label("Working…".into());
    window.set_detail("".into());
    window.set_progress(-1);
    state.start = Instant::now();
}
