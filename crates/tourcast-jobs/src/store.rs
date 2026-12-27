//! On-disk job records: one readable JSON file per job, named by id.

use std::collections::HashMap;
use std::io;

use camino::{Utf8Path, Utf8PathBuf};
use tourcast_core::{Job, JobId};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("job store i/o error at `{path}`: {source}")]
    Io {
        path: Utf8PathBuf,
        source: io::Error,
    },
    #[error("could not encode job record: {0}")]
    Encode(#[from] serde_json::Error),
}

fn at(path: &Utf8Path) -> impl FnOnce(io::Error) -> StoreError {
    move |source| StoreError::Io {
        path: path.to_owned(),
        source,
    }
}

pub struct FileStore {
    root: Utf8PathBuf,
}

impl FileStore {
    pub fn new(root: impl Into<Utf8PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Write a job record, replacing any existing one.
    pub async fn put(&self, job: &Job) -> Result<(), StoreError> {
        tokio::fs::create_dir_all(&self.root)
            .await
            .map_err(at(&self.root))?;

        // Write-then-rename, so a crash cannot leave a truncated record.
        let path = self.root.join(format!("{}.json", job.id));
        let temp = path.with_extension("json.tmp");
        tokio::fs::write(&temp, serde_json::to_vec_pretty(job)?)
            .await
            .map_err(at(&temp))?;
        tokio::fs::rename(&temp, &path).await.map_err(at(&path))
    }

    /// Read every record. One that does not parse is logged and skipped: a
    /// corrupt file should not stop the server booting.
    pub async fn load_all(&self) -> Result<HashMap<JobId, Job>, StoreError> {
        let mut jobs = HashMap::new();

        let mut entries = match tokio::fs::read_dir(&self.root).await {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(jobs),
            entries => entries.map_err(at(&self.root))?,
        };

        while let Some(entry) = entries.next_entry().await.map_err(at(&self.root))? {
            let path = Utf8PathBuf::from_path_buf(entry.path()).unwrap_or_default();
            if path.extension() != Some("json") {
                continue;
            }
            let bytes = tokio::fs::read(&path).await.map_err(at(&path))?;
            match serde_json::from_slice::<Job>(&bytes) {
                Ok(job) => {
                    jobs.insert(job.id.clone(), job);
                }
                Err(error) => tracing::warn!(%path, %error, "skipping unreadable job record"),
            }
        }

        Ok(jobs)
    }
}
