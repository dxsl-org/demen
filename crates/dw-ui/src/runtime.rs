//! Synchronous `rfd` native file-dialog bridge onto Lipos's UI channel (zero Tokio).

use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;

use dw_doc::DemenExportFormat;
use lipos::Sender;

/// Messages sent from native file-picker threads back into the Lipos UI loop.
#[derive(Debug)]
pub enum UiMsg {
    PickedOpen(Option<String>),
    PickedSave(Option<String>),
    PickedImport(Option<String>),
    PickedImage(Option<String>),
    PickedExport(DemenExportFormat, Option<String>),
    Toast { message: String, is_error: bool },
}

/// Dispatches native file dialogs without blocking the UI frame loop.
///
/// The future itself is created on the UI main thread (required on macOS AppKit)
/// and driven to completion via `pollster::block_on` on a background thread.
#[derive(Clone, Default)]
pub struct DialogBridge {
    tx: Rc<RefCell<Option<Sender<UiMsg>>>>,
}

impl DialogBridge {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn attach_sender(&self, tx: Sender<UiMsg>) {
        *self.tx.borrow_mut() = Some(tx);
    }

    pub fn sender(&self) -> Option<Sender<UiMsg>> {
        self.tx.borrow().clone()
    }

    pub fn spawn_future<F, T, M>(&self, fut: F, map: M)
    where
        F: Future<Output = T> + Send + 'static,
        M: FnOnce(T) -> UiMsg + Send + 'static,
    {
        let Some(tx) = self.sender() else {
            return;
        };
        std::thread::spawn(move || {
            let result = pollster::block_on(fut);
            tx.send(map(result));
        });
    }
}
