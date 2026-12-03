//! Bounded idempotency receipts for authoritative simulation commands.
//! The caller computes the digest and records only successful commands. A
//! transport must persist the state mutation and receipt together.

use std::collections::{BTreeMap, VecDeque};

pub const RECEIPT_LIMIT: usize = 1_024;
pub type CommandDigest = [u8; 32];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptError {
    InvalidKey,
    ConflictingPayload,
    InvalidSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt<R> {
    pub key: String,
    pub digest: CommandDigest,
    pub response: R,
}

#[derive(Clone)]
pub struct CommandReceipts<R> {
    ordered_keys: VecDeque<String>,
    entries: BTreeMap<String, (CommandDigest, R)>,
}

impl<R> Default for CommandReceipts<R> {
    fn default() -> Self {
        Self {
            ordered_keys: VecDeque::new(),
            entries: BTreeMap::new(),
        }
    }
}

fn valid_key(key: &str) -> bool {
    (16..=128).contains(&key.len())
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

impl<R> CommandReceipts<R> {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the original result, or rejects reuse with a different digest.
    pub fn lookup(&self, key: &str, digest: CommandDigest) -> Result<Option<&R>, ReceiptError> {
        if !valid_key(key) {
            return Err(ReceiptError::InvalidKey);
        }
        match self.entries.get(key) {
            Some((saved, response)) if *saved == digest => Ok(Some(response)),
            Some(_) => Err(ReceiptError::ConflictingPayload),
            None => Ok(None),
        }
    }

    /// Record a successful command. A repeated receipt is not overwritten or
    /// promoted in the eviction order. Returns false if already recorded.
    pub fn record_success(
        &mut self,
        key: &str,
        digest: CommandDigest,
        response: R,
    ) -> Result<bool, ReceiptError> {
        if self.lookup(key, digest)?.is_some() {
            return Ok(false);
        }
        self.ordered_keys.push_back(key.to_owned());
        self.entries.insert(key.to_owned(), (digest, response));
        if self.entries.len() > RECEIPT_LIMIT {
            let oldest = self
                .ordered_keys
                .pop_front()
                .expect("nonempty receipt store");
            self.entries.remove(&oldest);
        }
        Ok(true)
    }

    /// Stable insertion order, oldest receipt first.
    pub fn snapshot(&self) -> Vec<Receipt<R>>
    where
        R: Clone,
    {
        self.ordered_keys
            .iter()
            .map(|key| {
                let (digest, response) = &self.entries[key];
                Receipt {
                    key: key.clone(),
                    digest: *digest,
                    response: response.clone(),
                }
            })
            .collect()
    }

    /// Validate the complete typed snapshot before replacing any live receipt.
    pub fn restore(&mut self, snapshot: Vec<Receipt<R>>) -> Result<(), ReceiptError> {
        if snapshot.len() > RECEIPT_LIMIT {
            return Err(ReceiptError::InvalidSnapshot);
        }
        let mut candidate = Self::default();
        for row in snapshot {
            if !valid_key(&row.key) || candidate.entries.contains_key(&row.key) {
                return Err(ReceiptError::InvalidSnapshot);
            }
            candidate.ordered_keys.push_back(row.key.clone());
            candidate
                .entries
                .insert(row.key, (row.digest, row.response));
        }
        *self = candidate;
        Ok(())
    }
}

/// Maximum encoded response length and maximum total size of a V1 snapshot.
pub const RECEIPT_RESPONSE_LIMIT: usize = 64 * 1024;
pub const RECEIPT_SNAPSHOT_LIMIT: usize = 4 * 1024 * 1024;
const SNAPSHOT_V1: &[u8; 8] = b"SMRCPT01";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptSnapshotError {
    UnsupportedFormat,
    TooLarge,
    Malformed,
}

impl CommandReceipts<Vec<u8>> {
    /// Encode FIFO order in a bounded native format, with opaque response bytes.
    /// This format is neither legacy JSON nor an atomic disk commit.
    ///
    /// V1 is an eight-byte magic, a little-endian u16 entry count, then
    /// entries: u8 key length, ASCII key, 32-byte digest, little-endian u32
    /// response length, and response bytes. No trailing data is permitted.
    pub fn encode_v1(&self) -> Result<Vec<u8>, ReceiptSnapshotError> {
        let mut size = SNAPSHOT_V1.len() + 2;
        for key in &self.ordered_keys {
            let response = &self.entries[key].1;
            if response.len() > RECEIPT_RESPONSE_LIMIT {
                return Err(ReceiptSnapshotError::TooLarge);
            }
            size += 1 + key.len() + 32 + 4 + response.len();
            if size > RECEIPT_SNAPSHOT_LIMIT {
                return Err(ReceiptSnapshotError::TooLarge);
            }
        }
        let mut bytes = Vec::with_capacity(size);
        bytes.extend_from_slice(SNAPSHOT_V1);
        bytes.extend_from_slice(&(self.len() as u16).to_le_bytes());
        for key in &self.ordered_keys {
            let (digest, response) = &self.entries[key];
            bytes.push(key.len() as u8);
            bytes.extend_from_slice(key.as_bytes());
            bytes.extend_from_slice(digest);
            bytes.extend_from_slice(&(response.len() as u32).to_le_bytes());
            bytes.extend_from_slice(response);
        }
        Ok(bytes)
    }

    /// Reject malformed or oversized snapshots before changing live receipts.
    /// Response bytes are opaque: the application validates their own format.
    pub fn restore_v1(&mut self, input: &[u8]) -> Result<(), ReceiptSnapshotError> {
        use ReceiptSnapshotError::{Malformed, TooLarge, UnsupportedFormat};
        if input.len() > RECEIPT_SNAPSHOT_LIMIT {
            return Err(TooLarge);
        }
        let mut input = input.strip_prefix(SNAPSHOT_V1).ok_or(UnsupportedFormat)?;
        let count = usize::from(u16::from_le_bytes(read_array(&mut input)?));
        if count > RECEIPT_LIMIT {
            return Err(TooLarge);
        }
        let mut rows = Vec::new();
        for _ in 0..count {
            let [key_len] = read_array(&mut input)?;
            let (key_bytes, rest) = input.split_at_checked(key_len.into()).ok_or(Malformed)?;
            input = rest;
            let key = std::str::from_utf8(key_bytes).map_err(|_| Malformed)?;
            if !valid_key(key) {
                return Err(Malformed);
            }
            let digest = read_array(&mut input)?;
            let response_len = u32::from_le_bytes(read_array(&mut input)?);
            if response_len > RECEIPT_RESPONSE_LIMIT as u32 {
                return Err(TooLarge);
            }
            let (response, rest) = input
                .split_at_checked(response_len as usize)
                .ok_or(Malformed)?;
            input = rest;
            rows.push(Receipt {
                key: key.to_owned(),
                digest,
                response: response.to_vec(),
            });
        }
        if !input.is_empty() {
            return Err(Malformed);
        }
        self.restore(rows).map_err(|_| Malformed)
    }
}

fn read_array<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], ReceiptSnapshotError> {
    let (first, rest) = input
        .split_first_chunk::<N>()
        .ok_or(ReceiptSnapshotError::Malformed)?;
    *input = rest;
    Ok(*first)
}
