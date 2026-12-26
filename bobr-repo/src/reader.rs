//! Authenticated immutable repository snapshots.

use crate::{
    BuildIndex, BuildIndexHash, CurrentPublication, FetchPurpose, FetchRequest, FetchResult,
    FetchedFsFileRepresentation, FsFileList, FsFileListHash, HttpTransport,
    MAX_ENCODED_CONTENT_BYTES, MAX_MASTER_BYTES, MAX_METADATA_BYTES, Master, ObjectKind,
    ObjectList, ObjectListHash, RepositoryCache, RepositoryError, RepositoryTlsConfig,
    RepositoryTransport, ReuseIndex, ReuseIndexHash, Slot, TrustedKeys, VerifiedMaster,
    decode_object,
};
use bobr_core::{BuildKey, ObjectHash, ReuseKey};
use bobr_store::fs_tree::FsFileHash;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::{OnceCell, Semaphore};
use url::Url;

const OCTET_STREAM: &str = "application/octet-stream";
const OBJECT_MEDIA_TYPE: &str = "application/vnd.bobr.repository-object+cbor";
const FS_FILE_MEDIA_TYPE: &str = "application/vnd.bobr.repository-fs-file+cbor";

/// Configured authenticated repository reader.
#[derive(Clone)]
pub struct RepositoryReader {
    inner: Arc<ReaderInner>,
    run_transport: Option<Arc<crate::transport::RunTransport>>,
}

struct ReaderInner {
    master_url: Url,
    trusted_keys: TrustedKeys,
    cache: RepositoryCache,
    transport: Arc<dyn RepositoryTransport>,
    blocking_decoders: Arc<Semaphore>,
}

/// Runtime policy for local repository-reader work.
///
/// These values do not affect the repository wire format or whether remote
/// data is valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReaderPolicy {
    /// Maximum number of simultaneous synchronous content decoders.
    pub max_blocking_decoders: usize,
}

impl Default for ReaderPolicy {
    fn default() -> Self {
        Self {
            max_blocking_decoders: std::thread::available_parallelism()
                .map(usize::from)
                .unwrap_or(1),
        }
    }
}

/// One immutable, internally consistent view selected by a verified master.
pub struct RepositorySnapshot {
    reader: RepositoryReader,
    master: Master,
    slots: Vec<SnapshotSlot>,
}

impl std::fmt::Debug for RepositoryReader {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RepositoryReader")
            .field("master_url", &self.inner.master_url)
            .field("cache", &self.inner.cache)
            .field("run_scoped", &self.run_transport.is_some())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for RepositorySnapshot {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RepositorySnapshot")
            .field("master", &self.master)
            .field("current_slot_count", &self.slots.len())
            .finish_non_exhaustive()
    }
}

struct SnapshotSlot {
    descriptor: Slot,
    build: OnceCell<Arc<BuildIndex>>,
    reuse: OnceCell<Arc<ReuseIndex>>,
    objects: OnceCell<Arc<ObjectList>>,
    files: OnceCell<Arc<FsFileList>>,
}

impl RepositoryReader {
    /// Creates a reader using an explicit metadata cache and transport.
    pub fn new(
        master_url: Url,
        trusted_keys: TrustedKeys,
        cache_root: &Path,
        transport: Arc<dyn RepositoryTransport>,
    ) -> Result<Self, RepositoryError> {
        Self::with_policy(
            master_url,
            trusted_keys,
            cache_root,
            transport,
            ReaderPolicy::default(),
        )
    }

    /// Creates a reader with explicit runtime scheduling policy.
    pub fn with_policy(
        master_url: Url,
        trusted_keys: TrustedKeys,
        cache_root: &Path,
        transport: Arc<dyn RepositoryTransport>,
        policy: ReaderPolicy,
    ) -> Result<Self, RepositoryError> {
        if master_url.scheme() != "https" {
            return Err(RepositoryError::configuration("master URL must use HTTPS"));
        }
        if policy.max_blocking_decoders == 0 {
            return Err(RepositoryError::configuration(
                "max_blocking_decoders must be greater than zero",
            ));
        }
        let cache = RepositoryCache::open(cache_root, &master_url)?;
        Ok(Self {
            inner: Arc::new(ReaderInner {
                master_url,
                trusted_keys,
                cache,
                transport,
                blocking_decoders: Arc::new(Semaphore::new(policy.max_blocking_decoders)),
            }),
            run_transport: None,
        })
    }

    /// Creates a reader scope remembering failed network URLs for one run.
    ///
    /// Only transport failures are remembered, after the supplied transport's
    /// retry budget is exhausted. Failure of one URL never disables another.
    /// Clones share this scope; another call creates a fresh scope even when
    /// called on a scoped reader. Verified metadata and decoder limits remain
    /// shared, and a failed master revalidation never falls back to stale bytes.
    pub fn for_run(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            run_transport: Some(Arc::new(crate::transport::RunTransport::new(
                self.inner.transport.clone(),
            ))),
        }
    }

    async fn fetch(&self, request: FetchRequest) -> Result<FetchResult, RepositoryError> {
        match &self.run_transport {
            Some(transport) => transport.fetch(request).await,
            None => self.inner.transport.fetch(request).await,
        }
    }

    /// Creates an anonymous HTTPS reader with default network policy.
    pub fn https(
        master_url: Url,
        trusted_keys: TrustedKeys,
        cache_root: &Path,
        tls_config: &RepositoryTlsConfig,
    ) -> Result<Self, RepositoryError> {
        Self::new(
            master_url,
            trusted_keys,
            cache_root,
            Arc::new(HttpTransport::anonymous(tls_config)?),
        )
    }

    /// Creates an HTTPS reader using a caller-configured HTTP client.
    pub fn https_with_client(
        master_url: Url,
        trusted_keys: TrustedKeys,
        cache_root: &Path,
        client: reqwest::Client,
    ) -> Result<Self, RepositoryError> {
        Self::new(
            master_url,
            trusted_keys,
            cache_root,
            Arc::new(HttpTransport::new(client)),
        )
    }

    /// Revalidates `/master` without fetching any immutable slot metadata.
    ///
    /// Mapping indexes and content lists are loaded independently on their
    /// first use, so a mapping-only or content-only client does not fetch
    /// capabilities it never queries.
    pub async fn snapshot(&self) -> Result<RepositorySnapshot, RepositoryError> {
        let master = self.fetch_master().await?.master;
        let slots = master
            .current_slots_newest_first()
            .map(|descriptor| SnapshotSlot {
                descriptor: descriptor.clone(),
                build: OnceCell::new(),
                reuse: OnceCell::new(),
                objects: OnceCell::new(),
                files: OnceCell::new(),
            })
            .collect();
        Ok(RepositorySnapshot {
            reader: self.clone(),
            master,
            slots,
        })
    }

    /// Loads every current and retained metadata object needed by a publisher
    /// or garbage collector to reconstruct durable repository state.
    pub async fn publication_metadata(&self) -> Result<CurrentPublication, RepositoryError> {
        let verified = self.fetch_master().await?;
        let master_hash = verified.signed_hash;
        let key_id = verified.key_id;
        let master = verified.master;
        let mut builds = std::collections::BTreeMap::new();
        let mut reuses = std::collections::BTreeMap::new();
        let mut object_lists = std::collections::BTreeMap::new();
        let mut file_lists = std::collections::BTreeMap::new();
        for slot in master.slots() {
            let build = self.fetch_build(master.data_base_url(), slot.build).await?;
            let reuse = self.fetch_reuse(master.data_base_url(), slot.reuse).await?;
            let objects = self
                .fetch_object_list(master.data_base_url(), slot.object_list)
                .await?;
            let files = self
                .fetch_file_list(master.data_base_url(), slot.file_list)
                .await?;
            builds.insert(slot.build, build.as_bytes().to_vec());
            reuses.insert(slot.reuse, reuse.as_bytes().to_vec());
            object_lists.insert(slot.object_list, objects.as_bytes().to_vec());
            file_lists.insert(slot.file_list, files.as_bytes().to_vec());
        }
        Ok(CurrentPublication {
            master_hash,
            key_id,
            metadata: crate::PublicationMetadata {
                master,
                builds,
                reuses,
                object_lists,
                file_lists,
            },
        })
    }

    async fn fetch_master(&self) -> Result<VerifiedMaster, RepositoryError> {
        let cache = &self.inner.cache;
        let cached_path = cache.master_path();
        let etag = std::fs::read_to_string(cache.master_etag_path()).ok();
        let temporary = cache.create_temporary("master-")?;
        let result = self
            .fetch(FetchRequest {
                purpose: FetchPurpose::Master,
                url: self.inner.master_url.clone(),
                destination: temporary.path().to_path_buf(),
                max_bytes: MAX_MASTER_BYTES,
                if_none_match: etag,
                progress: None,
            })
            .await?;
        let bytes = match result {
            FetchResult::Stored(metadata) => {
                require_master_representation(&metadata)?;
                let bytes = std::fs::read(temporary.path())?;
                self.inner.trusted_keys.verify(&bytes)?;
                persist_replace(temporary, &cached_path)?;
                match metadata.etag {
                    Some(etag) => atomic_write(cache.master_etag_path(), etag.as_bytes())?,
                    None => remove_if_exists(&cache.master_etag_path())?,
                }
                bytes
            }
            FetchResult::NotModified => read_cached_master(&cached_path).map_err(|error| {
                RepositoryError::new(format!(
                    "origin returned 304 but cached master is unavailable: {error}"
                ))
            })?,
            FetchResult::Missing => {
                return Err(RepositoryError::new("repository master is missing"));
            }
        };
        self.inner.trusted_keys.verify(&bytes)
    }

    async fn fetch_build(
        &self,
        base: &Url,
        hash: BuildIndexHash,
    ) -> Result<BuildIndex, RepositoryError> {
        let path = self
            .fetch_metadata(
                base,
                "b",
                hash.to_string(),
                FetchPurpose::BuildIndex(hash),
                |path| BuildIndex::open(path, hash).map(|_| ()),
            )
            .await?;
        BuildIndex::open(&path, hash)
    }

    async fn fetch_reuse(
        &self,
        base: &Url,
        hash: ReuseIndexHash,
    ) -> Result<ReuseIndex, RepositoryError> {
        let path = self
            .fetch_metadata(
                base,
                "r",
                hash.to_string(),
                FetchPurpose::ReuseIndex(hash),
                |path| ReuseIndex::open(path, hash).map(|_| ()),
            )
            .await?;
        ReuseIndex::open(&path, hash)
    }

    async fn fetch_object_list(
        &self,
        base: &Url,
        hash: ObjectListHash,
    ) -> Result<ObjectList, RepositoryError> {
        let path = self
            .fetch_metadata(
                base,
                "lo",
                hash.to_string(),
                FetchPurpose::ObjectList(hash),
                |path| ObjectList::open(path, hash).map(|_| ()),
            )
            .await?;
        ObjectList::open(&path, hash)
    }

    async fn fetch_file_list(
        &self,
        base: &Url,
        hash: FsFileListHash,
    ) -> Result<FsFileList, RepositoryError> {
        let path = self
            .fetch_metadata(
                base,
                "lf",
                hash.to_string(),
                FetchPurpose::FsFileList(hash),
                |path| FsFileList::open(path, hash).map(|_| ()),
            )
            .await?;
        FsFileList::open(&path, hash)
    }

    async fn fetch_metadata(
        &self,
        base: &Url,
        namespace: &str,
        hash: String,
        purpose: FetchPurpose,
        validate: impl Fn(&Path) -> Result<(), RepositoryError>,
    ) -> Result<PathBuf, RepositoryError> {
        let path = self.inner.cache.metadata_path(namespace, &hash);
        if path.is_file() && validate(&path).is_ok() {
            return Ok(path);
        }
        remove_if_exists(&path)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temporary = self.inner.cache.create_temporary("metadata-")?;
        let result = self
            .fetch(FetchRequest {
                purpose,
                url: base.join(&format!("{namespace}/{hash}")).map_err(|error| {
                    RepositoryError::new(format!("failed to construct repository URL: {error}"))
                })?,
                destination: temporary.path().to_path_buf(),
                max_bytes: MAX_METADATA_BYTES,
                if_none_match: None,
                progress: None,
            })
            .await?;
        match result {
            FetchResult::Stored(metadata) => {
                require_immutable_representation(&metadata, OCTET_STREAM)?;
                persist_noclobber(temporary, &path)?;
                validate(&path)?;
                Ok(path)
            }
            FetchResult::Missing => Err(RepositoryError::new(format!(
                "repository metadata '{namespace}/{hash}' is missing"
            ))),
            FetchResult::NotModified => Err(RepositoryError::new(
                "unexpected 304 response for uncached immutable metadata",
            )),
        }
    }

    async fn fetch_content(
        &self,
        master: &Master,
        namespace: &str,
        hash: &str,
        media_type: &str,
        purpose: FetchPurpose,
    ) -> Result<tempfile::TempPath, RepositoryError> {
        // The transport opens the destination itself. Keep only the cleanup
        // guard while waiting for a network permit and for batch publication.
        let temporary = self
            .inner
            .cache
            .create_temporary("content-")?
            .into_temp_path();
        let result = self
            .fetch(FetchRequest {
                purpose,
                url: data_url_for(master, namespace, hash)?,
                destination: temporary.to_path_buf(),
                max_bytes: MAX_ENCODED_CONTENT_BYTES,
                if_none_match: None,
                progress: None,
            })
            .await?;
        match result {
            FetchResult::Stored(metadata) => {
                require_immutable_representation(&metadata, media_type)?;
                Ok(temporary)
            }
            FetchResult::Missing => Err(RepositoryError::new(format!(
                "repository advertises unavailable content '{namespace}/{hash}'"
            ))),
            FetchResult::NotModified => Err(RepositoryError::new(
                "unexpected 304 response for uncached repository content",
            )),
        }
    }
}

/// One verified ordinary object downloaded from a remote repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FetchedObject {
    /// Decoded object kind published into the caller-owned staging path.
    pub kind: ObjectKind,
    /// Complete encoded representation length received from the repository.
    pub encoded_bytes: u64,
}

impl RepositorySnapshot {
    /// Returns the authenticated logical master for this immutable snapshot.
    pub fn master(&self) -> &Master {
        &self.master
    }

    /// Lazily fetches build indexes and returns ordered distinct candidates.
    ///
    /// Unavailable indexes do not hide candidates from readable slots. If no
    /// candidate was found and an index could not be read, returns its transport
    /// error rather than claiming a definite miss. Invalid metadata is fatal.
    pub async fn build_candidates(
        &self,
        key: BuildKey,
    ) -> Result<Vec<ObjectHash>, RepositoryError> {
        let mut candidates = Vec::new();
        let mut seen = HashSet::new();
        let mut unavailable = None;
        for slot in &self.slots {
            let index = slot
                .build
                .get_or_try_init(|| async {
                    self.reader
                        .fetch_build(self.master.data_base_url(), slot.descriptor.build)
                        .await
                        .map(Arc::new)
                })
                .await;
            let Some(index) = available_metadata(index, &mut unavailable)? else {
                continue;
            };
            for candidate in index.candidates(key) {
                if seen.insert(candidate) {
                    candidates.push(candidate);
                }
            }
        }
        finish_lookup(candidates, unavailable)
    }

    /// Lazily fetches reuse indexes and returns ordered distinct candidates.
    ///
    /// Readable slots remain usable after another index's transport failure;
    /// an uncertain miss is returned as an error, not an empty candidate list.
    pub async fn reuse_candidates(
        &self,
        key: ReuseKey,
    ) -> Result<Vec<ObjectHash>, RepositoryError> {
        let mut candidates = Vec::new();
        let mut seen = HashSet::new();
        let mut unavailable = None;
        for slot in &self.slots {
            let index = slot
                .reuse
                .get_or_try_init(|| async {
                    self.reader
                        .fetch_reuse(self.master.data_base_url(), slot.descriptor.reuse)
                        .await
                        .map(Arc::new)
                })
                .await;
            let Some(index) = available_metadata(index, &mut unavailable)? else {
                continue;
            };
            for candidate in index.candidates(key) {
                if seen.insert(candidate) {
                    candidates.push(candidate);
                }
            }
        }
        finish_lookup(candidates, unavailable)
    }

    /// Lazily checks whether current slot lists advertise an ordinary object.
    pub async fn contains_object(&self, hash: ObjectHash) -> Result<bool, RepositoryError> {
        let mut unavailable = None;
        for slot in &self.slots {
            let list = slot
                .objects
                .get_or_try_init(|| async {
                    self.reader
                        .fetch_object_list(self.master.data_base_url(), slot.descriptor.object_list)
                        .await
                        .map(Arc::new)
                })
                .await;
            let Some(list) = available_metadata(list, &mut unavailable)? else {
                continue;
            };
            if list.contains(hash) {
                return Ok(true);
            }
        }
        unavailable.map_or(Ok(false), Err)
    }

    /// Lazily checks whether current slot lists advertise a filesystem file.
    pub async fn contains_fs_file(&self, hash: FsFileHash) -> Result<bool, RepositoryError> {
        let mut unavailable = None;
        for slot in &self.slots {
            let list = slot
                .files
                .get_or_try_init(|| async {
                    self.reader
                        .fetch_file_list(self.master.data_base_url(), slot.descriptor.file_list)
                        .await
                        .map(Arc::new)
                })
                .await;
            let Some(list) = available_metadata(list, &mut unavailable)? else {
                continue;
            };
            if list.contains(hash) {
                return Ok(true);
            }
        }
        unavailable.map_or(Ok(false), Err)
    }

    /// Downloads and verifies one advertised ordinary object.
    pub async fn fetch_object(
        &self,
        hash: ObjectHash,
        destination: &Path,
    ) -> Result<Option<FetchedObject>, RepositoryError> {
        if !self.contains_object(hash).await? {
            return Ok(None);
        }
        let encoded = self
            .reader
            .fetch_content(
                &self.master,
                "o",
                &hash.to_string(),
                OBJECT_MEDIA_TYPE,
                FetchPurpose::Object(hash),
            )
            .await?;
        let encoded_bytes = encoded.metadata()?.len();
        let destination = destination.to_path_buf();
        let permit = self
            .reader
            .inner
            .blocking_decoders
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| RepositoryError::runtime("repository decoder semaphore is closed"))?;
        let kind = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            decode_object(&encoded, hash, &destination)
        })
        .await
        .map_err(|error| {
            RepositoryError::runtime(format!("object decoder task failed: {error}"))
        })??;
        Ok(Some(FetchedObject {
            kind,
            encoded_bytes,
        }))
    }

    /// Downloads one advertised filesystem-file representation.
    ///
    /// The response metadata and encoded-size limit are checked, but the bytes
    /// remain untrusted until a caller passes one or more returned values to
    /// [`crate::publish_fs_file_batch`].
    pub async fn fetch_fs_file_representation(
        &self,
        hash: FsFileHash,
    ) -> Result<Option<FetchedFsFileRepresentation>, RepositoryError> {
        if !self.contains_fs_file(hash).await? {
            return Ok(None);
        }
        let encoded = self
            .reader
            .fetch_content(
                &self.master,
                "f",
                &hash.to_string(),
                FS_FILE_MEDIA_TYPE,
                FetchPurpose::FsFile(hash),
            )
            .await?;
        FetchedFsFileRepresentation::new(hash, encoded).map(Some)
    }
}

fn available_metadata<T>(
    result: Result<T, RepositoryError>,
    unavailable: &mut Option<RepositoryError>,
) -> Result<Option<T>, RepositoryError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if matches!(error.kind(), crate::RepositoryErrorKind::Transport { .. }) => {
            unavailable.get_or_insert(error);
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

fn finish_lookup(
    candidates: Vec<ObjectHash>,
    unavailable: Option<RepositoryError>,
) -> Result<Vec<ObjectHash>, RepositoryError> {
    if candidates.is_empty()
        && let Some(error) = unavailable
    {
        return Err(error);
    }
    Ok(candidates)
}

#[cfg(test)]
fn combine_candidates(iter: impl IntoIterator<Item = Vec<ObjectHash>>) -> Vec<ObjectHash> {
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();
    for group in iter {
        for candidate in group {
            if seen.insert(candidate) {
                candidates.push(candidate);
            }
        }
    }
    candidates
}

fn data_url_for(master: &Master, namespace: &str, hash: &str) -> Result<Url, RepositoryError> {
    master
        .data_base_url()
        .join(&format!("{namespace}/{hash}"))
        .map_err(|error| {
            RepositoryError::new(format!("failed to construct repository URL: {error}"))
        })
}

fn require_master_representation(
    metadata: &crate::RepresentationMetadata,
) -> Result<(), RepositoryError> {
    let mut content_type = metadata
        .content_type
        .as_deref()
        .unwrap_or_default()
        .split(';')
        .map(str::trim);
    if !content_type
        .next()
        .is_some_and(|value| value.eq_ignore_ascii_case("application/cose"))
        || content_type.next() != Some("cose-type=\"cose-sign1\"")
        || content_type.next().is_some()
    {
        return Err(RepositoryError::new(
            "master has an invalid HTTP Content-Type",
        ));
    }
    if !metadata
        .cache_control
        .as_deref()
        .unwrap_or_default()
        .split(',')
        .any(|item| item.trim().eq_ignore_ascii_case("no-cache"))
    {
        return Err(RepositoryError::new("master lacks Cache-Control: no-cache"));
    }
    Ok(())
}

fn require_immutable_representation(
    metadata: &crate::RepresentationMetadata,
    media_type: &str,
) -> Result<(), RepositoryError> {
    if metadata.content_encoding.is_some() {
        return Err(RepositoryError::new(
            "immutable repository response must not use Content-Encoding",
        ));
    }
    if !metadata
        .content_type
        .as_deref()
        .is_some_and(|value| value.eq_ignore_ascii_case(media_type))
    {
        return Err(RepositoryError::new(
            "immutable object has an invalid HTTP Content-Type",
        ));
    }
    let cache_control = metadata.cache_control.as_deref().unwrap_or_default();
    if !cache_control
        .split(',')
        .any(|item| item.trim().eq_ignore_ascii_case("immutable"))
    {
        return Err(RepositoryError::new(
            "immutable object lacks Cache-Control: immutable",
        ));
    }
    if !cache_control.split(',').map(str::trim).any(|item| {
        item.to_ascii_lowercase()
            .strip_prefix("max-age=")
            .and_then(|value| value.parse::<u64>().ok())
            .is_some_and(|seconds| seconds >= 31_536_000)
    }) {
        return Err(RepositoryError::new(
            "immutable object lacks a one-year Cache-Control max-age",
        ));
    }
    Ok(())
}

fn persist_noclobber(file: tempfile::NamedTempFile, path: &Path) -> Result<(), RepositoryError> {
    match file.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error.error.into()),
    }
}

fn persist_replace(file: tempfile::NamedTempFile, path: &Path) -> Result<(), RepositoryError> {
    file.persist(path)
        .map(|_| ())
        .map_err(|error| error.error.into())
}

fn atomic_write(path: PathBuf, bytes: &[u8]) -> Result<(), RepositoryError> {
    let parent = path
        .parent()
        .ok_or_else(|| RepositoryError::new("cache path has no parent"))?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    std::io::Write::write_all(&mut file, bytes)?;
    persist_replace(file, &path)
}

fn remove_if_exists(path: &Path) -> Result<(), RepositoryError> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn read_cached_master(path: &Path) -> Result<Vec<u8>, RepositoryError> {
    if std::fs::metadata(path)?.len() > MAX_MASTER_BYTES {
        return Err(RepositoryError::new(
            "cached master exceeds the format size limit",
        ));
    }
    Ok(std::fs::read(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Compression, MasterHash, MemoryTransport, Slot, TrustedKeys, encode_fs_file, encode_object,
        publish_fs_file_batch,
    };
    use bobr_runtime::runtime_provider::RuntimeProvider;
    use bobr_store::Store;
    use ed25519_dalek::SigningKey;

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn content_waiting_for_transport_or_publication_holds_no_descriptor() {
        #[derive(Default)]
        struct Transport(std::sync::OnceLock<PathBuf>);

        #[async_trait::async_trait]
        impl RepositoryTransport for Transport {
            async fn fetch(&self, request: FetchRequest) -> Result<FetchResult, RepositoryError> {
                self.0.set(request.destination.clone()).unwrap();
                tokio::task::yield_now().await;
                std::fs::write(request.destination, b"encoded")?;
                Ok(FetchResult::Stored(crate::RepresentationMetadata {
                    content_type: Some(FS_FILE_MEDIA_TYPE.into()),
                    cache_control: Some("public, max-age=31536000, immutable".into()),
                    ..Default::default()
                }))
            }
        }

        fn assert_closed(path: &Path) {
            let path = path.canonicalize().unwrap();
            assert!(
                !std::fs::read_dir("/proc/self/fd").unwrap().any(|entry| {
                    entry
                        .unwrap()
                        .path()
                        .read_link()
                        .is_ok_and(|target| target == path)
                }),
                "open descriptor for {}",
                path.display()
            );
        }

        let temp = tempfile::tempdir().unwrap();
        let base = Url::parse("https://data.example/").unwrap();
        let signing = SigningKey::from_bytes(&[4; 32]);
        let keys = TrustedKeys::new([(b"key".to_vec(), signing.verifying_key())]).unwrap();
        let transport = Arc::new(Transport::default());
        let reader = RepositoryReader::new(
            base.join("master").unwrap(),
            keys,
            temp.path(),
            transport.clone(),
        )
        .unwrap();
        let slot = Slot {
            serial: 1,
            build: BuildIndexHash::digest(b"build"),
            reuse: ReuseIndexHash::digest(b"reuse"),
            object_list: ObjectListHash::digest(b"objects"),
            file_list: FsFileListHash::digest(b"files"),
            retain_until: None,
        };
        let master = Master::new(None, base, vec![slot]).unwrap();
        let hash = FsFileHash::from_bytes([1; 32]);
        let key = hash.to_string();
        let fetch = reader.fetch_content(
            &master,
            "f",
            &key,
            FS_FILE_MEDIA_TYPE,
            FetchPurpose::FsFile(hash),
        );
        tokio::pin!(fetch);
        assert!(futures_util::poll!(&mut fetch).is_pending());
        let path = transport.0.get().unwrap();
        assert_closed(path);
        let representation = FetchedFsFileRepresentation::new(hash, fetch.await.unwrap()).unwrap();
        assert_eq!(representation.encoded_bytes(), 7);
        assert_closed(path);
        drop(representation);
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn snapshot_looks_up_and_fetches_advertised_object() {
        let signing = SigningKey::from_bytes(&[4; 32]);
        let base = Url::parse("https://data.example/").unwrap();
        let master_url = Url::parse("https://master.example/master").unwrap();
        let transport = MemoryTransport::default();
        let temp = tempfile::tempdir().unwrap();

        let source = temp.path().join("source");
        let encoded = temp.path().join("object.cbor");
        std::fs::write(&source, b"repository object").unwrap();
        let object_hash = encode_object(&source, Compression::Zstd, &encoded).unwrap();
        let fs_file_source = temp.path().join("fs-file-source");
        let encoded_fs_file = temp.path().join("fs-file.cbor");
        std::fs::write(&fs_file_source, b"filesystem file").unwrap();
        let fs_file_hash =
            encode_fs_file(&fs_file_source, Compression::Zstd, &encoded_fs_file).unwrap();
        let build_key = BuildKey::from_bytes([1; 32]);
        let reuse_key = ReuseKey::from_bytes([2; 32]);
        let build_bytes = BuildIndex::encode(&[(build_key, object_hash)]).unwrap();
        let reuse_bytes = ReuseIndex::encode(&[(reuse_key, object_hash)]).unwrap();
        let object_list_bytes = ObjectList::encode([object_hash]);
        let file_list_bytes = FsFileList::encode([fs_file_hash]);
        let build_hash = BuildIndexHash::digest(&build_bytes);
        let reuse_hash = ReuseIndexHash::digest(&reuse_bytes);
        let object_list_hash = ObjectListHash::digest(&object_list_bytes);
        let file_list_hash = FsFileListHash::digest(&file_list_bytes);
        let master = Master::new(
            None,
            base.clone(),
            vec![Slot {
                serial: 1,
                build: build_hash,
                reuse: reuse_hash,
                object_list: object_list_hash,
                file_list: file_list_hash,
                retain_until: None,
            }],
        )
        .unwrap();
        let signed_master = master.sign(b"key", &signing).unwrap();
        let signed_master_hash = MasterHash::digest(&signed_master);
        transport.insert(
            master_url.clone(),
            signed_master,
            "application/cose; cose-type=\"cose-sign1\"",
            "no-cache",
        );
        for (namespace, hash, bytes) in [
            ("b", build_hash.to_string(), build_bytes),
            ("r", reuse_hash.to_string(), reuse_bytes),
            ("lo", object_list_hash.to_string(), object_list_bytes),
            ("lf", file_list_hash.to_string(), file_list_bytes),
        ] {
            transport.insert(
                base.join(&format!("{namespace}/{hash}")).unwrap(),
                bytes,
                OCTET_STREAM,
                "public, max-age=31536000, immutable",
            );
        }
        transport.insert(
            base.join(&format!("o/{object_hash}")).unwrap(),
            std::fs::read(encoded).unwrap(),
            OBJECT_MEDIA_TYPE,
            "public, max-age=31536000, immutable",
        );
        transport.insert(
            base.join(&format!("f/{fs_file_hash}")).unwrap(),
            std::fs::read(encoded_fs_file).unwrap(),
            FS_FILE_MEDIA_TYPE,
            "public, max-age=31536000, immutable",
        );
        let keys = TrustedKeys::new([(b"key".to_vec(), signing.verifying_key())]).unwrap();
        let reader = RepositoryReader::new(
            master_url.clone(),
            keys,
            &temp.path().join("cache"),
            Arc::new(transport.clone()),
        )
        .unwrap();
        let snapshot = reader.snapshot().await.unwrap();
        assert_eq!(
            transport.requested_purposes(&master_url),
            vec![FetchPurpose::Master]
        );
        let build_url = base.join(&format!("b/{build_hash}")).unwrap();
        let reuse_url = base.join(&format!("r/{reuse_hash}")).unwrap();
        let object_list_url = base.join(&format!("lo/{object_list_hash}")).unwrap();
        let file_list_url = base.join(&format!("lf/{file_list_hash}")).unwrap();
        assert_eq!(transport.request_count(&build_url), 0);
        assert_eq!(transport.request_count(&reuse_url), 0);
        assert_eq!(transport.request_count(&object_list_url), 0);
        assert_eq!(transport.request_count(&file_list_url), 0);
        assert_eq!(
            snapshot.build_candidates(build_key).await.unwrap(),
            vec![object_hash]
        );
        assert_eq!(transport.request_count(&build_url), 1);
        assert_eq!(
            transport.requested_purposes(&build_url),
            vec![FetchPurpose::BuildIndex(build_hash)]
        );
        assert_eq!(transport.request_count(&reuse_url), 0);
        assert_eq!(transport.request_count(&object_list_url), 0);
        assert_eq!(transport.request_count(&file_list_url), 0);
        assert_eq!(
            snapshot.reuse_candidates(reuse_key).await.unwrap(),
            vec![object_hash]
        );
        assert_eq!(transport.request_count(&reuse_url), 1);
        assert_eq!(
            transport.requested_purposes(&reuse_url),
            vec![FetchPurpose::ReuseIndex(reuse_hash)]
        );
        let destination = temp.path().join("decoded");
        assert!(
            snapshot
                .fetch_object(object_hash, &destination)
                .await
                .unwrap()
                .is_some()
        );
        assert_eq!(transport.request_count(&object_list_url), 1);
        assert_eq!(
            transport.requested_purposes(&object_list_url),
            vec![FetchPurpose::ObjectList(object_list_hash)]
        );
        let object_url = base.join(&format!("o/{object_hash}")).unwrap();
        assert_eq!(
            transport.requested_purposes(&object_url),
            vec![FetchPurpose::Object(object_hash)]
        );
        assert_eq!(transport.request_count(&file_list_url), 0);
        assert_eq!(std::fs::read(destination).unwrap(), b"repository object");
        let representation = snapshot
            .fetch_fs_file_representation(fs_file_hash)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(transport.request_count(&file_list_url), 1);
        assert_eq!(
            transport.requested_purposes(&file_list_url),
            vec![FetchPurpose::FsFileList(file_list_hash)]
        );
        let fs_file_url = base.join(&format!("f/{fs_file_hash}")).unwrap();
        assert_eq!(
            transport.requested_purposes(&fs_file_url),
            vec![FetchPurpose::FsFile(fs_file_hash)]
        );
        let store_root = temp.path().join("store");
        std::fs::create_dir(&store_root).unwrap();
        let store = Store::create(&store_root).unwrap();
        let report = publish_fs_file_batch(
            &RuntimeProvider::host(),
            &store,
            std::slice::from_ref(&representation),
        )
        .unwrap();
        assert_eq!(report.published, 1);
        store.verify_fs_file(fs_file_hash).unwrap();
        assert!(
            snapshot
                .fetch_object(ObjectHash::from_bytes([9; 32]), &temp.path().join("absent"))
                .await
                .unwrap()
                .is_none()
        );
        let absent_url = base
            .join(&format!("o/{}", ObjectHash::from_bytes([9; 32])))
            .unwrap();
        assert_eq!(transport.request_count(&absent_url), 0);

        // A new snapshot revalidates the mutable master, receives 304 from
        // MemoryTransport, and reuses already verified immutable metadata.
        let warm = reader.snapshot().await.unwrap();
        assert_eq!(
            warm.build_candidates(build_key).await.unwrap(),
            vec![object_hash]
        );
        assert_eq!(transport.request_count(&master_url), 2);
        assert_eq!(transport.request_count(&build_url), 1);

        let cached_build = reader
            .inner
            .cache
            .metadata_path("b", &build_hash.to_string());
        std::fs::write(&cached_build, b"corrupt cache entry").unwrap();
        let refreshed = reader.snapshot().await.unwrap();
        assert_eq!(
            refreshed.build_candidates(build_key).await.unwrap(),
            vec![object_hash]
        );
        assert_eq!(transport.request_count(&master_url), 3);
        assert_eq!(transport.request_count(&build_url), 2);

        let current = reader.publication_metadata().await.unwrap();
        assert_eq!(current.master_hash, signed_master_hash);
        assert_eq!(
            current
                .state()
                .unwrap()
                .metadata()
                .unwrap()
                .master
                .previous_master_hash(),
            Some(signed_master_hash)
        );
    }

    #[tokio::test]
    async fn invalid_authenticated_metadata_is_not_stuck_in_the_cache() {
        let signing = SigningKey::from_bytes(&[5; 32]);
        let base = Url::parse("https://data.example/invalid-metadata/").unwrap();
        let master_url = Url::parse("https://master.example/invalid-metadata").unwrap();
        let transport = MemoryTransport::default();
        let temp = tempfile::tempdir().unwrap();
        let build_key = BuildKey::from_bytes([1; 32]);
        let object_hash = ObjectHash::from_bytes([2; 32]);
        let build_bytes = BuildIndex::encode(&[(build_key, object_hash)]).unwrap();
        let build_hash = BuildIndexHash::digest(&build_bytes);
        let reuse_bytes = ReuseIndex::encode(&[]).unwrap();
        let object_list_bytes = ObjectList::encode([]);
        let file_list_bytes = FsFileList::encode([]);
        let reuse_hash = ReuseIndexHash::digest(&reuse_bytes);
        let object_list_hash = ObjectListHash::digest(&object_list_bytes);
        let file_list_hash = FsFileListHash::digest(&file_list_bytes);
        let master = Master::new(
            None,
            base.clone(),
            vec![Slot {
                serial: 1,
                build: build_hash,
                reuse: reuse_hash,
                object_list: object_list_hash,
                file_list: file_list_hash,
                retain_until: None,
            }],
        )
        .unwrap();
        transport.insert(
            master_url.clone(),
            master.sign(b"key", &signing).unwrap(),
            "application/cose; cose-type=\"cose-sign1\"",
            "no-cache",
        );
        let build_url = base.join(&format!("b/{build_hash}")).unwrap();
        transport.insert(
            build_url.clone(),
            b"not the authenticated build index".to_vec(),
            OCTET_STREAM,
            "public, max-age=31536000, immutable",
        );
        let keys = TrustedKeys::new([(b"key".to_vec(), signing.verifying_key())]).unwrap();
        let reader = RepositoryReader::new(
            master_url,
            keys,
            &temp.path().join("cache"),
            Arc::new(transport.clone()),
        )
        .unwrap();

        let first = reader
            .snapshot()
            .await
            .unwrap()
            .build_candidates(build_key)
            .await
            .unwrap_err();
        assert_eq!(first.kind(), crate::RepositoryErrorKind::InvalidRepository);
        assert_eq!(transport.request_count(&build_url), 1);

        transport.insert(
            build_url.clone(),
            build_bytes,
            OCTET_STREAM,
            "public, max-age=31536000, immutable",
        );
        assert_eq!(
            reader
                .snapshot()
                .await
                .unwrap()
                .build_candidates(build_key)
                .await
                .unwrap(),
            vec![object_hash]
        );
        assert_eq!(transport.request_count(&build_url), 2);
    }

    #[tokio::test]
    async fn invalid_master_signature_is_not_cached() {
        let signing = SigningKey::from_bytes(&[14; 32]);
        let wrong_signing = SigningKey::from_bytes(&[15; 32]);
        let base = Url::parse("https://data.example/bad-signature/").unwrap();
        let master_url = Url::parse("https://master.example/bad-signature").unwrap();
        let empty_build = BuildIndex::encode(&[]).unwrap();
        let empty_reuse = ReuseIndex::encode(&[]).unwrap();
        let empty_objects = ObjectList::encode([]);
        let empty_files = FsFileList::encode([]);
        let master = Master::new(
            None,
            base,
            vec![Slot {
                serial: 1,
                build: BuildIndexHash::digest(&empty_build),
                reuse: ReuseIndexHash::digest(&empty_reuse),
                object_list: ObjectListHash::digest(&empty_objects),
                file_list: FsFileListHash::digest(&empty_files),
                retain_until: None,
            }],
        )
        .unwrap();
        let transport = MemoryTransport::default();
        transport.insert(
            master_url.clone(),
            master.sign(b"key", &signing).unwrap(),
            "application/cose; cose-type=\"cose-sign1\"",
            "no-cache",
        );
        let trusted = TrustedKeys::new([(b"key".to_vec(), wrong_signing.verifying_key())]).unwrap();
        let cache_root = tempfile::tempdir().unwrap();
        let reader = RepositoryReader::new(
            master_url.clone(),
            trusted,
            cache_root.path(),
            Arc::new(transport.clone()),
        )
        .unwrap();

        let error = reader.snapshot().await.unwrap_err();
        assert_eq!(error.kind(), crate::RepositoryErrorKind::Authentication);
        assert!(!reader.inner.cache.master_path().exists());
        assert_eq!(transport.request_count(&master_url), 1);
    }

    #[tokio::test]
    async fn advertised_missing_and_hash_mismatched_objects_are_not_published() {
        let signing = SigningKey::from_bytes(&[6; 32]);
        let base = Url::parse("https://data.example/broken-content/").unwrap();
        let master_url = Url::parse("https://master.example/broken-content").unwrap();
        let transport = MemoryTransport::default();
        let temp = tempfile::tempdir().unwrap();
        let missing = ObjectHash::from_bytes([7; 32]);
        let expected = ObjectHash::from_bytes([8; 32]);
        let wrong_source = temp.path().join("wrong-source");
        let wrong_encoded = temp.path().join("wrong.cbor");
        std::fs::write(&wrong_source, b"wrong object bytes").unwrap();
        encode_object(&wrong_source, Compression::Identity, &wrong_encoded).unwrap();
        let build_bytes = BuildIndex::encode(&[]).unwrap();
        let reuse_bytes = ReuseIndex::encode(&[]).unwrap();
        let object_list_bytes = ObjectList::encode([missing, expected]);
        let file_list_bytes = FsFileList::encode([]);
        let build_hash = BuildIndexHash::digest(&build_bytes);
        let reuse_hash = ReuseIndexHash::digest(&reuse_bytes);
        let object_list_hash = ObjectListHash::digest(&object_list_bytes);
        let file_list_hash = FsFileListHash::digest(&file_list_bytes);
        let master = Master::new(
            None,
            base.clone(),
            vec![Slot {
                serial: 1,
                build: build_hash,
                reuse: reuse_hash,
                object_list: object_list_hash,
                file_list: file_list_hash,
                retain_until: None,
            }],
        )
        .unwrap();
        transport.insert(
            master_url.clone(),
            master.sign(b"key", &signing).unwrap(),
            "application/cose; cose-type=\"cose-sign1\"",
            "no-cache",
        );
        let object_list_url = base.join(&format!("lo/{object_list_hash}")).unwrap();
        transport.insert(
            object_list_url,
            object_list_bytes,
            OCTET_STREAM,
            "public, max-age=31536000, immutable",
        );
        let expected_url = base.join(&format!("o/{expected}")).unwrap();
        transport.insert(
            expected_url,
            std::fs::read(wrong_encoded).unwrap(),
            OBJECT_MEDIA_TYPE,
            "public, max-age=31536000, immutable",
        );
        let keys = TrustedKeys::new([(b"key".to_vec(), signing.verifying_key())]).unwrap();
        let snapshot = RepositoryReader::new(
            master_url,
            keys,
            &temp.path().join("cache"),
            Arc::new(transport),
        )
        .unwrap()
        .snapshot()
        .await
        .unwrap();

        let missing_destination = temp.path().join("missing-destination");
        let missing_error = snapshot
            .fetch_object(missing, &missing_destination)
            .await
            .unwrap_err();
        assert_eq!(
            missing_error.kind(),
            crate::RepositoryErrorKind::InvalidRepository
        );
        assert!(!missing_destination.exists());

        let mismatched_destination = temp.path().join("mismatched-destination");
        let mismatched_error = snapshot
            .fetch_object(expected, &mismatched_destination)
            .await
            .unwrap_err();
        assert_eq!(
            mismatched_error.kind(),
            crate::RepositoryErrorKind::InvalidRepository
        );
        assert!(!mismatched_destination.exists());
    }

    #[tokio::test]
    async fn mapping_candidates_follow_newest_slot_and_wire_order() {
        let signing = SigningKey::from_bytes(&[7; 32]);
        let base = Url::parse("https://data.example/slots/").unwrap();
        let master_url = Url::parse("https://master.example/slots").unwrap();
        let transport = MemoryTransport::default();
        let temp = tempfile::tempdir().unwrap();
        let key = BuildKey::from_bytes([1; 32]);
        let first = ObjectHash::from_bytes([1; 32]);
        let second = ObjectHash::from_bytes([2; 32]);
        let third = ObjectHash::from_bytes([3; 32]);
        let older_build = BuildIndex::encode(&[(key, first), (key, second)]).unwrap();
        let newer_build = BuildIndex::encode(&[(key, second), (key, third)]).unwrap();
        let older_build_hash = BuildIndexHash::digest(&older_build);
        let newer_build_hash = BuildIndexHash::digest(&newer_build);
        let reuse_bytes = ReuseIndex::encode(&[]).unwrap();
        let object_list_bytes = ObjectList::encode([]);
        let file_list_bytes = FsFileList::encode([]);
        let reuse_hash = ReuseIndexHash::digest(&reuse_bytes);
        let object_list_hash = ObjectListHash::digest(&object_list_bytes);
        let file_list_hash = FsFileListHash::digest(&file_list_bytes);
        let master = Master::new(
            None,
            base.clone(),
            vec![
                Slot {
                    serial: 1,
                    build: older_build_hash,
                    reuse: reuse_hash,
                    object_list: object_list_hash,
                    file_list: file_list_hash,
                    retain_until: None,
                },
                Slot {
                    serial: 2,
                    build: newer_build_hash,
                    reuse: reuse_hash,
                    object_list: object_list_hash,
                    file_list: file_list_hash,
                    retain_until: None,
                },
            ],
        )
        .unwrap();
        transport.insert(
            master_url.clone(),
            master.sign(b"key", &signing).unwrap(),
            "application/cose; cose-type=\"cose-sign1\"",
            "no-cache",
        );
        for (hash, bytes) in [
            (older_build_hash, older_build),
            (newer_build_hash, newer_build),
        ] {
            transport.insert(
                base.join(&format!("b/{hash}")).unwrap(),
                bytes,
                OCTET_STREAM,
                "public, max-age=31536000, immutable",
            );
        }
        let trusted = TrustedKeys::new([(b"key".to_vec(), signing.verifying_key())]).unwrap();
        let snapshot = RepositoryReader::new(
            master_url,
            trusted,
            &temp.path().join("cache"),
            Arc::new(transport),
        )
        .unwrap()
        .snapshot()
        .await
        .unwrap();

        assert_eq!(
            snapshot.build_candidates(key).await.unwrap(),
            vec![second, third, first]
        );
    }

    #[test]
    fn candidates_preserve_slot_order_and_deduplicate() {
        let first = ObjectHash::from_bytes([1; 32]);
        let second = ObjectHash::from_bytes([2; 32]);
        let third = ObjectHash::from_bytes([3; 32]);
        assert_eq!(
            combine_candidates([vec![first, second], vec![second, third]]),
            vec![first, second, third]
        );
    }
}
