// Leaf/pair helpers are kept public for parity with the off-chain tree builder
// in `scripts/merkle.ts`; not every one is called from a contract entrypoint.

use soroban_sdk::{panic_with_error, Bytes, BytesN, Env, String, Symbol, Vec};

use crate::constants::{MAX_PROOF_DEPTH, MERKLE_LEAF_PREFIX, MERKLE_NODE_PREFIX};
use crate::{ContractError, DataKey};

pub fn compute_merkle_leaf(
    e: &Env,
    user: &soroban_sdk::Address,
    period: u64,
    archetype: &Symbol,
    data_hash: &BytesN<32>,
    metadata: &Option<String>,
) -> BytesN<32> {
    use soroban_sdk::xdr::ToXdr;
    let mut leaf_data = Bytes::new(e);
    leaf_data.append(&Bytes::from_array(e, &[MERKLE_LEAF_PREFIX]));
    leaf_data.append(&user.clone().to_xdr(e));
    leaf_data.append(&period.to_xdr(e));
    leaf_data.append(&archetype.clone().to_xdr(e));
    leaf_data.append(&data_hash.clone().to_xdr(e));
    leaf_data.append(&metadata.clone().to_xdr(e));
    let hash = e.crypto().sha256(&leaf_data);
    BytesN::from_array(e, &hash.to_array())
}

pub fn hash_pair(e: &Env, a: &BytesN<32>, b: &BytesN<32>) -> BytesN<32> {
    let a_array = a.to_array();
    let b_array = b.to_array();
    let mut combined = Bytes::new(e);
    combined.append(&Bytes::from_array(e, &[MERKLE_NODE_PREFIX]));
    if a_array <= b_array {
        combined.append(&Bytes::from_array(e, &a_array));
        combined.append(&Bytes::from_array(e, &b_array));
    } else {
        combined.append(&Bytes::from_array(e, &b_array));
        combined.append(&Bytes::from_array(e, &a_array));
    }
    let hash = e.crypto().sha256(&combined);
    BytesN::from_array(e, &hash.to_array())
}

pub fn verify_merkle_proof(
    e: &Env,
    root: &BytesN<32>,
    leaf: &BytesN<32>,
    proof: &Vec<BytesN<32>>,
) -> bool {
    if proof.len() > MAX_PROOF_DEPTH {
        panic_with_error!(e, ContractError::MerkleProofTooLong);
    }
    let mut computed = leaf.clone();
    for sibling in proof.iter() {
        computed = hash_pair(e, &computed, &sibling);
    }
    computed == *root
}
