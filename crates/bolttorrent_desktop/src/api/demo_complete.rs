//! "Mark as complete" (issue #29) in the demo: every chosen file is there with its size, except
//! in a download that has nothing yet, whose files are not on the disk. The refusals are the real
//! engine's words (`bolttorrent_core::engine::trust`).

use super::{Batch, State, StateName};
use crate::api::{CompleteFile, CompleteReport, Kind};

impl State {
    pub(super) fn completion_report(
        &mut self,
        hashes: &[String],
    ) -> anyhow::Result<Vec<CompleteReport>> {
        let mut out = Vec::with_capacity(hashes.len());
        for h in hashes {
            let rows = self.files(h)?;
            let t = &self.find(h)?.t;
            let (name, kind, nothing) = (t.name.clone(), t.kind, t.progress_bytes == 0);
            let files: Vec<CompleteFile> = rows
                .iter()
                .map(|f| CompleteFile {
                    index: f.index as usize,
                    path: f.path.join("/"),
                    expected: f.length,
                    chosen: f.included,
                    on_disk: None,
                    found: (!nothing).then_some(f.length),
                    both_names: false,
                    unreadable: None,
                })
                .collect();
            let chosen = files.iter().filter(|f| f.chosen);
            let chosen_bytes = chosen.clone().map(|f| f.expected).sum();
            let claimed_bytes = chosen.clone().filter(|f| f.fits()).map(|f| f.expected).sum();
            let mut refused: Vec<String> = Vec::new();
            if kind != Kind::Intake {
                refused.push("Only downloads can be marked complete".to_owned());
            }
            refused.extend(chosen.filter(|f| !f.fits()).map(|f| format!("{} is missing", f.path)));
            out.push(CompleteReport {
                hash: h.clone(),
                name,
                files,
                chosen_bytes,
                claimed_bytes,
                refused,
            });
        }
        Ok(out)
    }

    pub(super) fn mark_complete(&mut self, hashes: Vec<String>) -> Batch {
        self.each(hashes, |s, h| {
            let t = &mut s.find(h)?.t;
            t.progress_bytes = t.selected_bytes;
            t.down_bps = 0;
            t.eta_secs = None;
            t.finished = true;
            t.state = StateName::Seeding;
            s.emit();
            Ok(())
        })
    }
}
