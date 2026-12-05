//! A listener that reads a signal reports nothing.
//!
//! A debug build reports every signal read outside a tracking context on standard error. A
//! listener body reads signals as snapshots by design, so a report there is a false positive. The
//! report goes straight to standard error, so each case runs in a child process and the parent
//! reads what it wrote.

use std::process::Command;

use zgui_geom::{CssPx, Point};
use zgui_reactive::prelude::*;
use zgui_reactive::{Mounted, RwSignal, install};
use zgui_view::events::{self, EventType};
use zgui_view::{DiscardCommands, DocumentId, EventControl, EventCx, NodeId, erase};
use zgui_vocab::{Modifiers, Payload, Phase, PointerEvent, Timestamp};

/// The variable that makes the `worker` test do its work, and names the case.
const WORKER: &str = "ZGUI_LISTENER_ZONE_WORKER";

/// The text of the diagnostic.
const DIAGNOSTIC: &str = "outside a reactive tracking context";

/// Reads a signal as the case in [`WORKER`] says. Does nothing when the variable is not set.
#[test]
fn worker() {
    let Ok(case) = std::env::var(WORKER) else {
        return;
    };
    install().ok();
    let scope = Mounted::new();
    scope.with(|| {
        let count = RwSignal::new(1);
        match case.as_str() {
            "bare" => {
                let _ = count.get();
            }
            "listener" => {
                let handler = erase(
                    events::CLICK,
                    move |_ev: &mut EventCx<'_, events::Click>| {
                        let _ = count.get();
                    },
                );
                let node = NodeId::new(DocumentId::FIRST, 1).expect("in range");
                let payload =
                    Payload::Pointer(PointerEvent::mouse(Point::new(CssPx(0.0), CssPx(0.0))));
                let control = EventControl::new();
                let mut sink = DiscardCommands;
                let mut cx = EventCx::new(
                    events::CLICK.kind(),
                    node,
                    node,
                    Phase::Target,
                    Modifiers::NONE,
                    Timestamp::ORIGIN,
                    &payload,
                    &control,
                    &mut sink,
                );
                handler(&mut cx);
            }
            other => panic!("no case named {other}"),
        }
    });
    scope.unmount();
}

/// Runs the case `case` in a child process and returns what it wrote to standard error.
fn run(case: &str) -> String {
    let output = Command::new(std::env::current_exe().expect("the test binary"))
        .args(["--exact", "worker", "--nocapture", "--test-threads=1"])
        .env(WORKER, case)
        .output()
        .expect("the worker runs");
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "the worker failed:\n{stderr}");
    stderr
}

#[test]
fn a_listener_that_reads_a_signal_reports_nothing() {
    // The control: the same read outside a listener is reported, so the check below can fail.
    if cfg!(debug_assertions) {
        assert!(
            run("bare").contains(DIAGNOSTIC),
            "a read outside a listener is reported in a debug build"
        );
    }
    let stderr = run("listener");
    assert!(
        !stderr.contains(DIAGNOSTIC),
        "a listener body runs in a non-reactive zone:\n{stderr}"
    );
}
