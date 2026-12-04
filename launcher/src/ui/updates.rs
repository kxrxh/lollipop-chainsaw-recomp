use super::{Event, MainWindow, NoteBlock, outcome};
use crate::{notes, releases};
use slint::{ModelRc, VecModel};
use std::sync::mpsc;

pub(super) fn set_notes(window: &MainWindow, markdown: &str) {
    let blocks = notes::blocks(markdown);
    if blocks.is_empty() {
        window.set_release_notes_open(false);
    }
    window.set_notes(ModelRc::new(VecModel::from(
        blocks
            .into_iter()
            .map(|b| NoteBlock {
                content: slint::StyledText::from_markdown(&b.markdown)
                    .unwrap_or_else(|_| slint::StyledText::from_plain_text(&b.plain)),
                size: b.size,
                code: b.code,
            })
            .collect::<Vec<_>>(),
    )));
}

pub(super) fn check_release(window: &MainWindow, tx: &mpsc::Sender<Event>) {
    if crate::platform::managed() {
        window.set_update_status(crate::platform::MANAGED_UPDATES.into());
        return;
    }
    if window.get_checking() || window.get_busy() {
        return;
    }
    window.set_checking(true);
    window.set_update_detail("".into());
    let tx = tx.clone();
    std::thread::spawn(move || {
        let _ = tx.send(Event::Release(outcome(releases::latest())));
    });
}
