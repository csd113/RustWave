//! Shared state for the application gateway.

use crate::storage::{configuration, queue};
pub use queue::{IncomingQueue, QueuedFile};

#[derive(Clone)]
pub struct AppState {
    pub broadcaster_url: String,
    pub channet_url: String,
    pub wave_routes_enabled: bool,
    pub max_queue_depth: usize,
    pub incoming_queue: IncomingQueue,
}

impl AppState {
    #[must_use]
    pub fn new(wave_routes_enabled: bool) -> Self {
        Self {
            broadcaster_url: configuration::broadcaster_url(),
            channet_url: configuration::channet_url(),
            wave_routes_enabled,
            max_queue_depth: configuration::queue_depth(),
            incoming_queue: IncomingQueue::default(),
        }
    }

    pub async fn queue_depth(&self) -> usize {
        self.incoming_queue.lock().await.len()
    }

    /// Unconditional insertion for callers managing their own capacity.
    pub async fn enqueue(&self, file: QueuedFile) {
        self.incoming_queue.lock().await.push_back(file);
    }

    /// Queue a decoded file if there is capacity.
    ///
    /// # Errors
    ///
    /// Returns the original file when the queue is already at `max_queue_depth`.
    pub async fn try_enqueue(&self, file: QueuedFile) -> Result<(), QueuedFile> {
        queue::try_enqueue(&self.incoming_queue, file, self.max_queue_depth).await
    }

    pub async fn dequeue(&self) -> Option<QueuedFile> {
        self.incoming_queue.lock().await.pop_front()
    }
}
