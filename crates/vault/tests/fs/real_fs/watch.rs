//! The watch on a real disk.

use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::executor::block_on;
use inkra_vault::{Fs, RealFs, Watch};

use crate::TempDir;

/// `FSEvents` reports resolved paths: the event strips against the canonical root, not the link.
#[test]
fn watch_through_a_symlink_reports_a_new_note_under_one_of_its_roots() {
    let dir = TempDir::new("watch");
    let real = dir.0.join("real");
    fs::create_dir(&real).expect("create the watched folder");
    let link = dir.0.join("link");
    std::os::unix::fs::symlink(&real, &link).expect("symlink");
    let Watch {
        mut events,
        root,
        resolved,
        watcher,
    } = RealFs.watch(&link).expect("watch");
    // A plain thread, so the wait is a bounded `recv_timeout`, not a sleep.
    let (forward, received) = mpsc::channel();
    std::thread::spawn(move || {
        while let Some(event) = block_on(events.next()) {
            if forward.send(event).is_err() {
                break;
            }
        }
    });

    fs::write(link.join("a.md"), "a").expect("write");

    let deadline = Instant::now() + Duration::from_secs(1);
    let seen = loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let Ok(event) = received.recv_timeout(left) else {
            panic!("no event for a.md within a second");
        };
        if [&root, &resolved]
            .iter()
            .any(|root| event.path.strip_prefix(root) == Ok(Path::new("a.md")))
        {
            break event;
        }
    };
    assert!(!seen.rescan);
    drop(watcher);
}
