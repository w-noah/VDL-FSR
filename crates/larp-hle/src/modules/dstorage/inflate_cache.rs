//! Short-lived working set for ordinary zlib requests. Changing the camera can
//! repeatedly request the same compressed blocks, even when the file data is
//! already in the OS cache. Probe this before decoding.
use super::{HRESULT, MEMORY_SOURCE, Request, Scratch, ZLIB};
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

const SHARDS: usize = 16;
const MIB: usize = 1 << 20;
const MAX_ENTRIES: usize = 4096;
const MAX_RECORD_BYTES: usize = 4 * MIB;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Source {
    File {
        generation: u64,
        offset: u64,
        bytes: u32,
    },
    Memory([u8; 32]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    source: Source,
    size: u32,
}

#[derive(Default)]
struct Shard {
    used: usize,
    order: VecDeque<Key>,
    data: HashMap<Key, (Arc<Vec<u8>>, bool)>,
}

impl Shard {
    fn get(&mut self, key: &Key) -> Option<Arc<Vec<u8>>> {
        let (value, used) = self.data.get_mut(key)?;
        *used = true;
        Some(value.clone())
    }

    // Second chance for frequently zoomed assets. A scan of unrelated world
    // data should evict cold entries first. One order entry per live key.
    fn insert(&mut self, key: Key, value: Arc<Vec<u8>>, budget: usize, retired: &mut Vec<Arc<Vec<u8>>>) {
        let cost = value.capacity();
        if cost > budget || self.data.contains_key(&key) {
            return;
        }
        while self.used + cost > budget || self.order.len() >= MAX_ENTRIES {
            let Some(old) = self.order.pop_front() else {
                return;
            };
            if let Some((_, referenced)) = self.data.get_mut(&old)
                && std::mem::take(referenced)
            {
                self.order.push_back(old);
                continue;
            }
            if let Some((old, _)) = self.data.remove(&old) {
                self.used -= old.capacity();
                // If reserving the retirement list failed, fall back to the
                // original eviction without growing the list under the lock.
                if retired.len() < retired.capacity() {
                    retired.push(old);
                }
            }
        }
        self.order.push_back(key);
        self.used += cost;
        self.data.insert(key, (value, false));
    }
}

thread_local! {
    static RETIRED: RefCell<Vec<Arc<Vec<u8>>>> = const { RefCell::new(Vec::new()) };
}

// Reserve before locking. At most one full shard can be retired per insert.
// The caller retains the new value even if a concurrent miss won the race.
fn insert_and_collect(
    bucket: &Mutex<Shard>,
    key: Key,
    decoded: &Arc<Vec<u8>>,
    limit: usize,
    retired: &mut Vec<Arc<Vec<u8>>>,
) {
    debug_assert!(retired.is_empty());
    let _ = retired.try_reserve_exact(MAX_ENTRIES);
    bucket.lock().unwrap_or_else(|e| e.into_inner()).insert(key, decoded.clone(), limit, retired);
}

fn allocate_output(
    request: &Request,
    mut reserve: impl FnMut(&mut Vec<u8>, usize) -> Result<(), std::collections::TryReserveError>,
    release: impl FnOnce(),
) -> Result<Vec<u8>, HRESULT> {
    let size = request.destination_size as usize;
    let mut data = Vec::new();
    if reserve(&mut data, size).is_err() {
        release();
        reserve(&mut data, size).map_err(|_| {
            super::fail(request, super::E_OUTOFMEMORY, "allocating zlib output")
        })?;
    }
    Ok(data)
}

fn inflate_uninit(source: &[u8], data: &mut Vec<u8>, size: usize) -> Result<(), HRESULT> {
    let _zone = larp_tracy::zone!("dstorage: inflate");
    super::stats::timed(super::Phase::Inflate, || {
        debug_assert!(data.is_empty());
        if super::use_libdeflate()
            && let Some(result) = super::DECOMP.with_borrow_mut(|slot| {
                let decoder = slot.as_mut()?;
                Some(decoder.zlib_uninit(source, &mut data.spare_capacity_mut()[..size]))
            })
        {
            let written = result.map_err(|_| super::INVALID_DATA)?;
            assert!(written <= size);
            // SAFETY: libdeflate verified the stream and initialized this
            // prefix of the reserved storage. Never expose the unused tail.
            unsafe { data.set_len(written) };
            return Ok(());
        }
        // zlib-rs requires initialized storage. Also use it if libdeflate
        // couldn't allocate a decompressor on this worker.
        data.resize(size, 0);
        let result = super::inflate_zlib(source, data);
        data.truncate(result.unwrap_or(0));
        result.map(|_| ()).map_err(|_| super::INVALID_DATA)
    })
}

fn budget_mb(ram: Option<u64>) -> usize {
    match ram {
        Some(48..) => 768,
        Some(24..) => 512,
        Some(15..) => 192,
        _ => 0,
    }
}

fn budget() -> usize {
    #[cfg(test)]
    if let Some(limit) = tests::LIMIT.get() {
        return limit;
    }
    static BYTES: OnceLock<usize> = OnceLock::new();
    *BYTES.get_or_init(|| {
        let mb = std::env::var("LARP_INFLATE_CACHE_MB")
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or_else(|| budget_mb(super::total_ram_gib()))
            .min(2048);
        tracing::info!(mb, "dstorage: decoded zlib working set");
        mb * MIB / SHARDS
    })
}

static CACHE: OnceLock<[Mutex<Shard>; SHARDS]> = OnceLock::new();

/// Give back disposable decoded blocks under resource pressure. In-flight
/// copies own their Arcs. Drop each shard outside its lock, before the next.
#[cold]
pub(super) fn release_decoded() {
    if let Some(shards) = CACHE.get() {
        for shard in shards {
            let mut guard = shard.lock().unwrap_or_else(|e| e.into_inner());
            let old = std::mem::take(&mut *guard);
            drop(guard);
            drop(old);
        }
    }
}

fn shard(key: &Key) -> &'static Mutex<Shard> {
    let shards = CACHE.get_or_init(|| std::array::from_fn(|_| Mutex::default()));
    let seed = match key.source {
        Source::File {
            generation, offset, ..
        } => offset ^ generation.wrapping_mul(0x9e3779b97f4a7c15),
        Source::Memory(bytes) => u64::from_le_bytes(bytes[..8].try_into().unwrap()),
    };
    &shards[(seed.wrapping_mul(0x9e3779b97f4a7c15) >> 60) as usize]
}

fn count(hit: bool, size: usize, memory: bool) {
    static REPORT: OnceLock<bool> = OnceLock::new();
    if !*REPORT.get_or_init(|| std::env::var("LARP_INFLATE_STATS").as_deref() == Ok("1")) {
        return;
    }
    static REQUESTS: AtomicU64 = AtomicU64::new(0);
    static MEMORY: AtomicU64 = AtomicU64::new(0);
    static HITS: AtomicU64 = AtomicU64::new(0);
    static BYTES: AtomicU64 = AtomicU64::new(0);
    if hit {
        HITS.fetch_add(1, Relaxed);
        BYTES.fetch_add(size as u64, Relaxed);
    }
    if memory {
        MEMORY.fetch_add(1, Relaxed);
    }
    let requests = REQUESTS.fetch_add(1, Relaxed) + 1;
    if requests % 1024 == 0 {
        tracing::info!(
            requests,
            memory = MEMORY.load(Relaxed),
            hits = HITS.load(Relaxed),
            reused_mb = BYTES.load(Relaxed) >> 20,
            "dstorage: zlib reuse"
        );
    }
}

pub(super) enum Entry {
    Decoded(Arc<Vec<u8>>),
    Uncached(Scratch),
}

impl Entry {
    pub(super) fn fill(&self, out: &mut [u8]) -> Result<usize, HRESULT> {
        let bytes: &[u8] = match self {
            Self::Decoded(bytes) => bytes,
            Self::Uncached(bytes) => bytes,
        };
        out[..bytes.len()].copy_from_slice(bytes);
        Ok(bytes.len())
    }
}

pub(super) enum Lookup {
    Hit(Arc<Vec<u8>>),
    Miss(Miss),
    Direct,
}

// None still needs private scratch for the output, but won't populate the cache.
pub(super) struct Miss(Option<(Key, usize)>);

/// File reads are stable for the life of the open, read-only, FILE_SHARE_READ
/// handle. A new open always receives a fresh generation, even at the same
/// path and object address. Memory sources can be overwritten between reads.
pub(super) fn lookup(request: &Request) -> Lookup {
    lookup_with_limit(request, budget())
}

fn lookup_with_limit(request: &Request, limit: usize) -> Lookup {
    if request.options != ZLIB && request.options != (ZLIB | MEMORY_SOURCE) {
        return Lookup::Direct;
    }
    let size = request.destination_size;
    if size as usize > MAX_RECORD_BYTES || request.source_size == 0 || request.source.is_null() {
        return Lookup::Direct;
    }
    if size < 4096 || size as usize > limit {
        return Lookup::Miss(Miss(None));
    }
    let memory = request.options & MEMORY_SOURCE != 0;
    let source = if memory {
        // SAFETY: request validation and lifetime are the same as read_source.
        let bytes = unsafe {
            std::slice::from_raw_parts(request.source.cast::<u8>(), request.source_size as usize)
        };
        Source::Memory(*blake3::hash(bytes).as_bytes())
    } else {
        // SAFETY: file reference is held by this worker until completion.
        let file = unsafe { &*request.source.cast::<super::Instance<super::File>>() };
        Source::File {
            generation: file.state.generation,
            offset: request.offset,
            bytes: request.source_size,
        }
    };
    let key = Key { source, size };
    let bucket = shard(&key);
    let hit = bucket.lock().unwrap_or_else(|e| e.into_inner()).get(&key);
    count(hit.is_some(), size as usize, memory);
    match hit {
        Some(data) => Lookup::Hit(data),
        None => Lookup::Miss(Miss(Some((key, limit)))),
    }
}

impl Miss {
    // No lock held during decoding or copying to the title. Cache only
    // successful results, and never remember uninitialised destination tails.
    pub(super) fn serve(self, request: &Request, compressed: &[u8]) -> Result<Entry, HRESULT> {
        let size = request.destination_size as usize;
        let Some((key, limit)) = self.0 else {
            // Keep the private output even with the cache disabled. A decoder
            // can write past its returned prefix on padded input.
            let mut data = Scratch::intermediate(size).map_err(|_| {
                super::fail(request, super::E_OUTOFMEMORY, "allocating zlib output")
            })?;
            let n = match super::inflate(compressed, &mut data) {
                Ok(n) => n,
                Err(hr) => recover(request, compressed, &mut data)
                    .map_err(|why| super::fail(request, hr, &format!("zlib ({why})")))?,
            };
            data.truncate(n);
            return Ok(Entry::Uncached(data));
        };
        let mut data = allocate_output(request, Vec::try_reserve_exact, release_decoded)?;
        // #820/#827: a decoder may have written part of a block when it
        // fails, with no reliable byte count. Retry the read uncached
        // first: a damaged file-cache page can fail the same decode twice.
        if let Err(hr) = inflate_uninit(compressed, &mut data, size) {
            data.resize(size, 0);
            let n = recover(request, compressed, &mut data)
                .map_err(|why| super::fail(request, hr, &format!("zlib ({why})")))?;
            data.truncate(n);
            return Ok(Entry::Decoded(Self::remember(key, limit, data)));
        }
        Ok(Entry::Decoded(Self::remember(key, limit, data)))
    }

    fn remember(key: Key, limit: usize, data: Vec<u8>) -> Arc<Vec<u8>> {
        let decoded = Arc::new(data);
        RETIRED.with_borrow_mut(|retired| {
            insert_and_collect(shard(&key), key, &decoded, limit, retired);
            retired.clear();
        });
        decoded
    }
}

#[cfg(test)]
mod tests {
    use super::super::{MEMORY_SOURCE, Request, ZLIB};
    use super::*;
    use std::cell::Cell;

    thread_local! {
        pub(super) static LIMIT: Cell<Option<usize>> = const { Cell::new(None) };
    }

    fn compressed(len: usize) -> Vec<u8> {
        let mut output = vec![0; zlib_rs::compress_bound(len)];
        let (stream, code) =
            zlib_rs::compress_slice(&mut output, &vec![0x33; len], Default::default());
        assert_eq!(code, zlib_rs::ReturnCode::Ok);
        stream.to_vec()
    }

    fn memory_request(source: &[u8], size: usize) -> Request {
        Request {
            options: ZLIB | MEMORY_SOURCE,
            destination: std::ptr::null_mut(),
            _page_offset: 0,
            destination_size: size as u32,
            source: source.as_ptr().cast(),
            offset: 0,
            source_size: source.len() as u32,
            intermediate_size: 0,
            tag: 0,
            name: std::ptr::null(),
        }
    }

    #[test]
    fn a_second_request_of_the_same_stream_is_served_from_memory() {
        let packed = compressed(8192);
        let request = memory_request(&packed, 8192);
        LIMIT.set(Some(MIB));
        release_decoded();
        let first = lookup(&request);
        let entry = match first {
            Lookup::Miss(miss) => miss.serve(&request, &packed).unwrap(),
            _ => panic!("expected a miss"),
        };
        let mut out = vec![0xa5; 8192];
        assert_eq!(entry.fill(&mut out), Ok(8192));
        assert_eq!(out, vec![0x33; 8192]);
        drop(entry);
        match lookup(&request) {
            Lookup::Hit(bytes) => {
                assert_eq!(&bytes[..], &out[..]);
                let mut again = vec![0; 8192];
                assert_eq!(Entry::Decoded(bytes).fill(&mut again), Ok(8192));
                assert_eq!(again, out);
            }
            _ => panic!("expected a hit"),
        }
        release_decoded();
        assert!(matches!(lookup(&request), Lookup::Miss(_)));
        LIMIT.set(None);
    }

    #[test]
    fn disabled_cache_uses_private_scratch_and_does_not_remember() {
        let packed = compressed(8192);
        let request = memory_request(&packed, 8192);
        LIMIT.set(Some(0));
        release_decoded();
        let miss = match lookup(&request) {
            Lookup::Miss(miss) => miss,
            _ => panic!("expected a miss"),
        };
        let entry = miss.serve(&request, &packed).unwrap();
        assert!(matches!(entry, Entry::Uncached(_)));
        let mut out = vec![0; 8192];
        assert_eq!(entry.fill(&mut out), Ok(8192));
        assert_eq!(out, vec![0x33; 8192]);
        drop(entry);
        assert!(matches!(lookup(&request), Lookup::Miss(Miss(None))));
        LIMIT.set(None);
    }

    #[test]
    fn a_bad_stream_fails_and_is_not_cached() {
        let mut packed = compressed(8192);
        *packed.last_mut().unwrap() ^= 1;
        let request = memory_request(&packed, 8192);
        LIMIT.set(Some(MIB));
        release_decoded();
        let miss = match lookup(&request) {
            Lookup::Miss(miss) => miss,
            _ => panic!("expected a miss"),
        };
        assert!(miss.serve(&request, &packed).is_err());
        assert!(matches!(lookup(&request), Lookup::Miss(_)));
        LIMIT.set(None);
    }

    #[test]
    fn requests_other_than_plain_zlib_bypass_the_cache() {
        let packed = compressed(8192);
        let mut request = memory_request(&packed, 8192);
        request.options = ZLIB | (1 << 1);
        LIMIT.set(Some(MIB));
        assert!(matches!(lookup(&request), Lookup::Direct));
        request.options = 0;
        assert!(matches!(lookup(&request), Lookup::Direct));
        LIMIT.set(None);
    }
}

// A second buffered read can see the same bad file-cache page. Reopen the
// same file object for direct I/O only after a failed decode.
#[cold]
fn reopen_uncached(file: &std::fs::File) -> Option<std::fs::File> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    use windows_sys::Win32::Foundation::{GENERIC_READ, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_NO_BUFFERING, FILE_SHARE_READ, ReOpenFile};

    // SAFETY: the request keeps the original handle live throughout the retry.
    let handle = unsafe {
        ReOpenFile(file.as_raw_handle(), GENERIC_READ, FILE_SHARE_READ, FILE_FLAG_NO_BUFFERING)
    };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return None;
    }
    // SAFETY: ReOpenFile returned a new handle owned exclusively by this File.
    Some(unsafe { std::fs::File::from_raw_handle(handle) })
}

// Align the offset, transfer length and buffer for 512-byte and 4 KiB
// sectors. Volumes that reject this alignment take the buffered fallback.
#[cold]
fn read_aligned(reader: &std::fs::File, out: &mut [u8], offset: u64) -> Option<()> {
    use std::os::windows::fs::FileExt;

    const ALIGN: usize = 4096;
    if out.is_empty() || out.len() > MAX_RECORD_BYTES {
        return None;
    }
    let skip = (offset % ALIGN as u64) as usize;
    let start = offset - skip as u64;
    let end = skip.checked_add(out.len())?;
    let span = end.checked_next_multiple_of(ALIGN)?;
    if start.checked_add(span as u64)? > i64::MAX as u64 {
        return None;
    }

    let size = span.checked_add(ALIGN - 1)?;
    let mut bytes = Vec::<u8>::new();
    bytes.try_reserve_exact(size).ok()?;
    bytes.resize(size, 0);
    let pad = bytes.as_ptr().align_offset(ALIGN);
    let aligned = bytes.get_mut(pad..pad.checked_add(span)?)?;
    // EOF may cut off padding, but never publish a partial record.
    if reader.seek_read(aligned, start).ok()? < end {
        return None;
    }
    out.copy_from_slice(&aligned[skip..end]);
    Some(())
}

#[cold]
fn read_retry(file: &std::fs::File, out: &mut [u8], offset: u64) -> Result<(), (usize, HRESULT)> {
    if let Some(reader) = reopen_uncached(file)
        && read_aligned(&reader, out, offset).is_some()
    {
        return Ok(());
    }
    use std::os::windows::fs::FileExt;
    let mut done = 0;
    while done < out.len() {
        match file.seek_read(&mut out[done..], offset + done as u64) {
            Ok(0) => return Err((done, super::END_OF_FILE)),
            Ok(n) => done += n,
            Err(e) => return Err((done, super::from_win32(&e))),
        }
    }
    Ok(())
}

/// Failed plain file reads only. Never extend a borrowed memory span.
#[cold]
pub(super) fn recover(request: &Request, source: &[u8], out: &mut [u8]) -> Result<usize, &'static str> {
    if request.options != ZLIB {
        return Err("no archive retry for a memory source");
    }
    let file = request.file_source().ok_or("no file for archive retry")?;
    // SAFETY: queued file requests keep the original file alive until completion.
    let entry = unsafe { &(*file).state };
    retry_archive(
        source,
        out,
        entry.id.as_ref().and_then(super::store::FileId::basename),
        request.offset,
        entry.file.metadata().ok().map(|m| m.len()),
        |buf, at| read_retry(&entry.file, buf, at),
    )
}

// A trailer read or size check can fail after the first decode error.
// Only a terminal decoder error can diagnose the record's contents.
#[derive(Debug, PartialEq, Eq)]
enum RetryError {
    Decode(&'static str),
    Other(&'static str),
}

impl From<&'static str> for RetryError {
    fn from(why: &'static str) -> Self {
        Self::Other(why)
    }
}

impl RetryError {
    fn reason(&self) -> &'static str {
        match *self {
            Self::Decode(why) | Self::Other(why) => why,
        }
    }
}

fn finish_record(source: &mut Vec<u8>, out: &mut [u8], tail: &[u8]) -> Result<usize, RetryError> {
    let tail = &tail[..tail.len().min(4)];
    if source.len() > MAX_RECORD_BYTES - tail.len() {
        return Err(RetryError::Other("record size outside archive retry limits"));
    }
    // A normal Vec growth here can double the buffer for just four bytes.
    source.try_reserve_exact(tail.len()).map_err(|_| "no memory for retry")?;
    source.extend_from_slice(tail);
    let n = super::inflate(source, out).map_err(|_| RetryError::Decode("zlib decode failed"))?;
    if n != out.len() {
        return Err(RetryError::Other("completed record did not fill destination"));
    }
    Ok(n)
}

// #820: distinguish transient reads from a reproducibly invalid stream.
// Bypass the pool of reopened handles. Only a complete, checksum-verified
// zlib stream can turn a failed request into a successful one.
#[cold]
fn retry_archive(
    source: &[u8],
    output: &mut [u8],
    archive: Option<&str>,
    offset: u64,
    length: Option<u64>,
    mut read: impl FnMut(&mut [u8], u64) -> Result<(), (usize, HRESULT)>,
) -> Result<usize, &'static str> {
    // Uncached requests can have much larger destinations. Bound both
    // scratch buffers before rereading, even for a tiny compressed record.
    if source.is_empty() || source.len() > MAX_RECORD_BYTES || output.len() > MAX_RECORD_BYTES {
        return Err("record size outside archive retry limits");
    }
    let mut fresh = vec![0; source.len()];
    // An I/O error can itself be ERROR_INVALID_DATA. Never interpret it as
    // a decoder failure or try adding a trailer to a partially read buffer.
    let mut read_part = |buf: &mut [u8], at, part| {
        read(buf, at).map_err(|(done, hr)| {
            tracing::warn!(
                archive, offset, part, at, requested = buf.len(), read = done,
                retry_hr = format_args!("{:#010x}", hr as u32),
                "dstorage: archive retry read failed"
            );
            "archive retry read failed"
        })
    };
    read_part(&mut fresh, offset, "record")?;
    let read_len = fresh.len();
    let digest = blake3::hash(&fresh);
    let changed = source != fresh;
    // Leave the first decoder's partial writes intact if either retry fails.
    let mut decoded = Vec::new();
    decoded.try_reserve_exact(output.len()).map_err(|_| "no memory for retry")?;
    decoded.resize(output.len(), 0);
    let mut trailer_read = 0;
    let result = super::inflate(&fresh, &mut decoded)
        .map_err(|_| RetryError::Decode("zlib decode failed"))
        .or_else(|why| {
            // #827: some 64 KiB RPF records omit the end of the four-byte
            // Adler-32 trailer from source_size. Never read beyond EOF.
            if output.len() != 65536 || !archive.is_some_and(|name| name.ends_with(".rpf")) {
                return Err(RetryError::Decode(why.reason()));
            }
            let at = offset.checked_add(source.len() as u64).ok_or("record offset overflow")?;
            let available = length.ok_or("archive length unknown")?.saturating_sub(at);
            let tail = available.min(4) as usize;
            if tail == 0 {
                return Err(RetryError::Decode(why.reason()));
            }
            let mut extra = [0; 4];
            read_part(&mut extra[..tail], at, "trailer")?;
            trailer_read = tail;
            finish_record(&mut fresh, &mut decoded, &extra[..tail])
        });
    tracing::warn!(
        archive, offset, requested = source.len(), read = read_len, trailer_read,
        digest = %digest, changed, written = result.as_ref().ok().copied(),
        recovered = result.is_ok(), reason = result.as_ref().err().map(RetryError::reason),
        "dstorage: retried archive read with zlib-rs"
    );
    let n = result.map_err(|error| match error {
        RetryError::Decode(_) if !changed && source.iter().all(|&byte| byte == 0) => {
            "archive record was all zeros on both reads"
        }
        _ => error.reason(),
    })?;
    output[..n].copy_from_slice(&decoded[..n]);
    Ok(n)
}
