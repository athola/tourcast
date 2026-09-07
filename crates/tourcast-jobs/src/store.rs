//! On-disk persistence for job records.
//!
//! One JSON file per job, named by ID. This is deliberately the simplest thing
//! that survives a restart: job volume is bounded by how many captures a
//! machine can physically run, which is small, and a directory of readable
//! JSON is far easier to inspect when a capture goes wrong than a database.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use thiserror::Error;
use tourcast_core::{Job, JobId};

/// Why a job record could not be read or written.
#[derive(Debug, Error)]
pub enum StoreError {
    /// Filesystem failure.
    #[error("job store i/o error at `{path}`: {source}")]
    Io {
        /// Path being read or written.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: std::io::Error,
    },

    /// A record could not be encoded or decoded.
    #[error("could not decode job record at `{path}`: {source}")]
    Decode {
        /// Path being decoded.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: serde_json::Error,
    },
}

/// A directory of JSON job records.
#[derive(Debug, Clone)]
pub struct FileStore {
    root: PathBuf,
}

impl FileStore {
    /// Store records under `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The directory records are written to.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn path_for(&self, id: &JobId) -> PathBuf {
        // IDs are server-minted UUIDs, so they cannot contain path separators.
        self.root.join(format!("{id}.json"))
    }

    /// Write a job record, replacing any existing one.
    pub async fn put(&self, job: &Job) -> Result<(), StoreError> {
        tokio::fs::create_dir_all(&self.root)
            .await
            .map_err(|source| StoreError::Io {
                path: self.root.clone(),
                source,
            })?;

        let path = self.path_for(&job.id);
        let encoded = serde_json::to_vec_pretty(job).map_err(|source| StoreError::Decode {
            path: path.clone(),
            source,
        })?;

        // Write-then-rename so a crash mid-write cannot leave a truncated
        // record that fails to parse on the next start.
        let temp = path.with_extension("json.tmp");
        tokio::fs::write(&temp, &encoded)
            .await
            .map_err(|source| StoreError::Io {
                path: temp.clone(),
                source,
            })?;
        tokio::fs::rename(&temp, &path)
            .await
            .map_err(|source| StoreError::Io {
                path: path.clone(),
                source,
            })
    }

    /// Read every record in the directory.
    ///
    /// A record that fails to parse is logged and skipped rather than failing
    /// the whole load: one corrupt file should not stop the server booting.
    pub async fn load_all(&self) -> Result<HashMap<JobId, Job>, StoreError> {
        let mut jobs = HashMap::new();

        let mut entries = match tokio::fs::read_dir(&self.root).await {
            Ok(entries) => entries,
            // A store that has never been written to is empty, not broken.
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => return Ok(jobs),
            Err(source) => {
                return Err(StoreError::Io {
                    path: self.root.clone(),
                    source,
                })
            }
        };

        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|source| StoreError::Io {
                path: self.root.clone(),
                source,
            })?
        {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let bytes = tokio::fs::read(&path)
                .await
                .map_err(|source| StoreError::Io {
                    path: path.clone(),
                    source,
                })?;
            match serde_json::from_slice::<Job>(&bytes) {
                Ok(job) => {
                    jobs.insert(job.id.clone(), job);
                }
                Err(error) => {
                    tracing::warn!(
                        target: "tourcast::jobs",
                        path = %path.display(),
                        %error,
                        "skipping unreadable job record"
                    );
                }
            }
        }

        Ok(jobs)
    }
}
