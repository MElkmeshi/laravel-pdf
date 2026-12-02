//! The queued job of `save_queued`: spatie's `GeneratePdfJob`.

use laravel::queue::{Queueable, job};
use serde::{Deserialize, Serialize};

use crate::engine::{self, Document};

/// Renders a PDF and saves it, on a queue worker.
#[derive(Debug, Clone, Serialize, Deserialize, Queueable)]
pub struct GeneratePdf {
    pub(crate) document: Document,
    pub(crate) path: String,
    pub(crate) disk: Option<String>,
}

#[job]
impl GeneratePdf {
    async fn handle(self) -> laravel::Result<()> {
        let pdf = engine::render(&self.document)?;
        crate::builder::write(self.disk.as_deref(), &self.path, pdf).await
    }
}

/// Dispatches the job, on a connection and queue when given.
pub(crate) async fn dispatch(job: GeneratePdf, connection: Option<&str>, queue: Option<&str>) -> laravel::Result<()> {
    let mut pending = job.dispatch();
    if let Some(connection) = connection {
        pending = pending.on_connection(connection);
    }
    if let Some(queue) = queue {
        pending = pending.on_queue(queue);
    }
    pending.await?;
    Ok(())
}
