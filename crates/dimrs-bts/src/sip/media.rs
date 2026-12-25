use std::sync::Arc;

use crossbeam_queue::ArrayQueue;

pub(crate) type SpeechFrames = crate::voice::SpeechUnit;

#[derive(Clone)]
pub(crate) struct Audio {
    pub downlink: Arc<ArrayQueue<SpeechFrames>>,
    pub uplink: Arc<ArrayQueue<SpeechFrames>>,
    diagnostics: Arc<std::sync::Mutex<Option<crate::operations::proto::MediaDiagnostics>>>,
    pub dtmf: Arc<std::sync::atomic::AtomicBool>,
}

impl Default for Audio {
    fn default() -> Self {
        const QUEUE_UNITS: usize = 4;
        Self {
            downlink: Arc::new(ArrayQueue::new(QUEUE_UNITS)),
            uplink: Arc::new(ArrayQueue::new(QUEUE_UNITS)),
            diagnostics: Default::default(),
            dtmf: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }
}

impl Audio {
    pub(crate) fn take_diagnostics(&self) -> Option<crate::operations::proto::MediaDiagnostics> {
        self.diagnostics.lock().ok()?.take()
    }

    #[cfg(feature = "sip-backend")]
    pub(super) fn set_diagnostics(&self, diagnostics: crate::operations::proto::MediaDiagnostics) {
        if let Ok(mut current) = self.diagnostics.lock() {
            *current = Some(diagnostics);
        }
    }
}
