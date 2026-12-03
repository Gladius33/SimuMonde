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
