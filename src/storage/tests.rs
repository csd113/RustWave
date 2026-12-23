use super::queue::{IncomingQueue, QueuedFile, try_enqueue};
use bytes::Bytes;
use uuid::Uuid;

#[tokio::test]
async fn queue_enqueue_dequeue() -> Result<(), QueuedFile> {
    let queue = IncomingQueue::default();
    assert!(queue.lock().await.is_empty());
    let queued_id = Uuid::new_v4();
    try_enqueue(
        &queue,
        QueuedFile {
            queued_id,
            bytes: Bytes::from_static(b"hello"),
        },
        1,
    )
    .await?;

    let mut files = queue.lock().await;
    assert_eq!(files.len(), 1);
    let file = files.pop_front();
    assert!(files.is_empty());
    drop(files);
    assert_eq!(file.as_ref().map(|file| file.queued_id), Some(queued_id));
    assert_eq!(
        file.map(|file| file.bytes),
        Some(Bytes::from_static(b"hello"))
    );
    Ok(())
}
