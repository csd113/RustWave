//! FIFO of decoded application payloads. Capacity checks and inserts share a lock.

use bytes::Bytes;
use std::{collections::VecDeque, sync::Arc};
use tokio::sync::Mutex;
use uuid::Uuid;

#[derive(Debug)]
pub struct QueuedFile {
    pub queued_id: Uuid,
    pub bytes: Bytes,
}

pub type IncomingQueue = Arc<Mutex<VecDeque<QueuedFile>>>;

pub(crate) async fn try_enqueue(
    queue: &IncomingQueue,
    file: QueuedFile,
    limit: usize,
) -> Result<(), QueuedFile> {
    let mut queue = queue.lock().await;
    if queue.len() >= limit {
        return Err(file);
    }
    queue.push_back(file);
    drop(queue);
    Ok(())
}
