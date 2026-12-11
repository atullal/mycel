//! The carrier's durable copy of other devices' ciphertext. Admission and any
//! evictions share a redb transaction so an acknowledged handoff survives exit.
use std::path::Path;

use anyhow::{Context, Result, ensure};
use mycel_crypto::{Hash32, Sig, SignPk};
use redb::{Database, ReadableDatabase, ReadableTable, ReadableTableMetadata, TableDefinition};
use serde::{Deserialize, Serialize};

use super::dtn::Bundle;

const BUNDLES: TableDefinition<&[u8], &[u8]> = TableDefinition::new("bundles_v1");
const COPIES: TableDefinition<&[u8], u8> = TableDefinition::new("copies_v1");
const OWNER: TableDefinition<u8, &[u8]> = TableDefinition::new("owner");
/// The byte budget alone cannot bound metadata for tiny payloads.
const MAX_RECORDS: u64 = 16_384;

#[derive(Serialize, Deserialize)]
struct Record<'a> {
    id: Hash32,
    src: SignPk,
    dst: SignPk,
    created: u64,
    lifetime: u64,
    payload: &'a [u8],
    sig: Sig,
    via: SignPk,
    expires_at: u64,
}

pub(super) struct Custody(Database);

impl Custody {
    pub fn open(path: &Path, owner: SignPk) -> Result<Self> {
        let db = Database::create(path).context("open carrier custody")?;
        let tx = db.begin_write()?;
        {
            let mut table = tx.open_table(OWNER)?;
            if let Some(stored) = table.get(0)? {
                ensure!(stored.value() == &owner.0[..], "carrier custody belongs to a different identity");
            } else {
                table.insert(0, &owner.0[..])?;
            }
            tx.open_table(BUNDLES)?;
            tx.open_table(COPIES)?;
        }
        tx.commit()?;
        Ok(Self(db))
    }

    pub fn replace(&self, b: &Bundle, via: SignPk, copies: u8, expires_at: u64, victims: &[Hash32]) -> Result<()> {
        let value = postcard::to_allocvec(&Record {
            id: b.id,
            src: b.src,
            dst: b.dst,
            created: b.created,
            lifetime: b.lifetime,
            payload: &b.payload,
            sig: b.sig,
            via,
            expires_at,
        })?;
        let tx = self.0.begin_write()?;
        {
            let mut bundles = tx.open_table(BUNDLES)?;
            let mut counts = tx.open_table(COPIES)?;
            for id in victims {
                bundles.remove(&id.0[..])?;
                counts.remove(&id.0[..])?;
            }
            ensure!(bundles.len()? < MAX_RECORDS, "carrier record limit reached");
            bundles.insert(&b.id.0[..], value.as_slice())?;
            counts.insert(&b.id.0[..], copies)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn clear(&self) -> Result<()> {
        let tx = self.0.begin_write()?;
        tx.open_table(BUNDLES)?.retain(|_, _| false)?;
        tx.open_table(COPIES)?.retain(|_, _| false)?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_copies(&self, id: &Hash32, copies: u8) -> Result<()> {
        let tx = self.0.begin_write()?;
        {
            let mut counts = tx.open_table(COPIES)?;
            if copies == 0 {
                tx.open_table(BUNDLES)?.remove(&id.0[..])?;
                counts.remove(&id.0[..])?;
            } else {
                counts.insert(&id.0[..], copies)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn visit(&self, mut restore: impl FnMut(Bundle, SignPk, u8, u64) -> bool) -> Result<()> {
        let mut discard = Vec::new();
        {
            let tx = self.0.begin_read()?;
            let bundles = tx.open_table(BUNDLES)?;
            let counts = tx.open_table(COPIES)?;
            for row in bundles.iter()? {
                let (key, bytes) = row?;
                let r: Record<'_> = postcard::from_bytes(bytes.value()).context("decode custody record")?;
                ensure!(key.value() == r.id.0, "invalid custody key");
                let copies = counts.get(key.value())?.context("custody count missing")?.value();
                let b = Bundle {
                    id: r.id,
                    src: r.src,
                    dst: r.dst,
                    created: r.created,
                    lifetime: r.lifetime,
                    payload: bytes::Bytes::copy_from_slice(r.payload),
                    sig: r.sig,
                };
                ensure!(super::verify_bundle_signature(&b), "invalid stored carrier signature");
                if copies == 0 || !restore(b, r.via, copies, r.expires_at) {
                    discard.push(r.id);
                }
            }
        }
        if !discard.is_empty() {
            let tx = self.0.begin_write()?;
            {
                let mut bundles = tx.open_table(BUNDLES)?;
                let mut counts = tx.open_table(COPIES)?;
                for id in discard {
                    bundles.remove(&id.0[..])?;
                    counts.remove(&id.0[..])?;
                }
            }
            tx.commit()?;
        }
        Ok(())
    }
}
