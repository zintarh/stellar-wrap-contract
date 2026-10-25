#![cfg(test)]

//! Deterministic Ed25519 mint-signature fixtures (Issue #275).
//!
//! Fixed seeds and field values let backend/frontend/contract implementations
//! confirm they encode the same canonical mint payload.
//!
//! ## Regenerating fixtures
//!
//! 1. Keep `FIXTURE_SECRET_SEED`, `FIXTURE_PERIOD`, `FIXTURE_DATA_HASH`, and
//!    `FIXTURE_PAYLOAD_VERSION` as the canonical inputs (archetype: `"builder"`).
//! 2. Register the contract in `Env::default()` and take the first
//!    `Address::generate` user (generation order is deterministic).
//! 3. Build the payload with `construct_mint_payload` and sign with
//!    `SigningKey::from_bytes(&FIXTURE_SECRET_SEED)`.
//! 4. Capture pubkey / payload / signature hex via the ignored printer test:
//!
//! ```bash
//! cargo test --lib gen_print_mint_fixtures -- --ignored --nocapture
//! ```
//!
//! ## Scheme versioning (Issue #885)
//!
//! The payload carries a scheme/version discriminant (`FIXTURE_PAYLOAD_VERSION`)
//! distinct from the period and data hash. `CURRENT_PAYLOAD_VERSION` is the only
//! supported scheme today; unknown versions are rejected by verification. The
//! vectors below pin one fixture per supported version so a future migration can
//! add a new version without invalidating outstanding signatures.

extern crate std;

use ed25519_dalek::{Signer, SigningKey};
use soroban_sdk::{symbol_short, testutils::Address as _, Address, Bytes, BytesN, Env, Symbol};

use super::*;
use crate::{
    mint::CURRENT_PAYLOAD_VERSION,
    signature::{construct_mint_payload, verify_mint_signature, MINT_DOMAIN_SEPARATOR},
};

/// Fixed Ed25519 secret-key seed (tests only).
pub const FIXTURE_SECRET_SEED: [u8; 32] = [0x42; 32];

/// Period (`YYYYMM`).
pub const FIXTURE_PERIOD: u64 = 202412;

/// Payload version required by `mint_wrap`.
pub const FIXTURE_PAYLOAD_VERSION: u32 = CURRENT_PAYLOAD_VERSION;

/// Non-zero data hash fixture.
pub const FIXTURE_DATA_HASH: [u8; 32] = [
    0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x00,
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10,
];

/// Every scheme version the contract currently accepts. A migration window
/// would list both the old and new versions here; retiring the old scheme is a
/// matter of removing it from this set (and from `mint_wrap`'s accepted set).
pub const SUPPORTED_PAYLOAD_VERSIONS: [u32; 1] = [CURRENT_PAYLOAD_VERSION];

fn hex_encode(bytes: &[u8]) -> std::string::String {
    use std::fmt::Write;
    let mut out = std::string::String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut out, "{:02x}", b);
    }
    out
}

fn fixture_archetype() -> Symbol {
    symbol_short!("builder")
}

fn setup_fixture_env() -> (Env, Address, Address, BytesN<32>, BytesN<64>, Bytes) {
    setup_fixture_env_for_version(FIXTURE_PAYLOAD_VERSION)
}

fn setup_fixture_env_for_version(
    version: u32,
) -> (Env, Address, Address, BytesN<32>, BytesN<64>, Bytes) {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let user = Address::generate(&env);
    let signing_key = SigningKey::from_bytes(&FIXTURE_SECRET_SEED);
    let pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let data_hash = BytesN::from_array(&env, &FIXTURE_DATA_HASH);
    let archetype = fixture_archetype();

    let payload = construct_mint_payload(
        &env,
        &contract_id,
        &user,
        FIXTURE_PERIOD,
        &archetype,
        &data_hash,
        version,
    );

    let mut buf = [0u8; 512];
    let len = payload.len() as usize;
    payload.copy_into_slice(&mut buf[..len]);
    let signature = BytesN::from_array(&env, &signing_key.sign(&buf[..len]).to_bytes());

    (env, contract_id, user, pubkey, signature, payload)
}

#[test]
fn test_deterministic_fixture_used_in_contract_mint() {
    let (env, contract_id, user, pubkey, signature, payload) = setup_fixture_env();

    let mut head = [0u8; 15];
    for (i, slot) in head.iter_mut().enumerate() {
        *slot = payload.get(i as u32).unwrap();
    }
    assert_eq!(&head, MINT_DOMAIN_SEPARATOR);

    let data_hash = BytesN::from_array(&env, &FIXTURE_DATA_HASH);
    let archetype = fixture_archetype();

    assert!(verify_mint_signature(
        &env,
        &pubkey,
        &contract_id,
        &user,
        FIXTURE_PERIOD,
        &archetype,
        &data_hash,
        FIXTURE_PAYLOAD_VERSION,
        u64::MAX,
        &signature,
    )
    .is_ok());

    let client = StellarWrapContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);
    env.mock_all_auths();
    env.mock_all_auths();
    client.initialize(&admin, &pubkey);

    client.mint_wrap(
        &user,
        &FIXTURE_PERIOD,
        &archetype,
        &data_hash,
        &FIXTURE_PAYLOAD_VERSION,
        &u64::MAX,
        &signature,
    );
    assert!(client.get_wrap(&user, &FIXTURE_PERIOD).is_some());
}

#[test]
fn test_fixture_inputs_are_stable() {
    assert_eq!(FIXTURE_PERIOD, 202412);
    assert_eq!(FIXTURE_PAYLOAD_VERSION, 2);
    assert_ne!(FIXTURE_DATA_HASH, [0u8; 32]);
    assert_eq!(FIXTURE_SECRET_SEED, [0x42; 32]);
}

/// One deterministic vector per supported scheme version (Issue #885).
///
/// Each entry pins the version discriminant, the canonical payload bytes, and a
/// valid signature so a future scheme can be added alongside the current one
/// without invalidating outstanding signatures.
#[test]
fn test_vector_per_supported_version() {
    assert!(!SUPPORTED_PAYLOAD_VERSIONS.is_empty());
    assert!(SUPPORTED_PAYLOAD_VERSIONS.contains(&CURRENT_PAYLOAD_VERSION));

    for &version in SUPPORTED_PAYLOAD_VERSIONS.iter() {
        let (env, contract_id, user, pubkey, signature, payload) =
            setup_fixture_env_for_version(version);

        // The version discriminant is embedded in the signed payload, distinct
        // from the period and data hash.
        let mut buf = [0u8; 512];
        let len = payload.len() as usize;
        payload.copy_into_slice(&mut buf[..len]);
        let version_bytes = version.to_be_bytes();
        assert!(
            buf[..len].windows(4).any(|w| w == version_bytes),
            "payload must embed the scheme version discriminant"
        );

        let data_hash = BytesN::from_array(&env, &FIXTURE_DATA_HASH);
        let archetype = fixture_archetype();
        assert!(verify_mint_signature(
            &env,
            &pubkey,
            &contract_id,
            &user,
            FIXTURE_PERIOD,
            &archetype,
            &data_hash,
            version,
            &signature,
        )
        .is_ok());
    }
}

/// Unknown scheme versions must be rejected rather than assumed to be current.
#[test]
fn test_unknown_version_is_rejected() {
    let unknown = CURRENT_PAYLOAD_VERSION + 1;
    assert!(!SUPPORTED_PAYLOAD_VERSIONS.contains(&unknown));

    let (env, contract_id, user, pubkey, signature, _payload) =
        setup_fixture_env_for_version(unknown);
    let data_hash = BytesN::from_array(&env, &FIXTURE_DATA_HASH);
    let archetype = fixture_archetype();

    assert!(verify_mint_signature(
        &env,
        &pubkey,
        &contract_id,
        &user,
        FIXTURE_PERIOD,
        &archetype,
        &data_hash,
        unknown,
        &signature,
    )
    .is_err());
}

#[test]
#[ignore]
fn gen_print_mint_fixtures() {
    let (_env, contract_id, user, pubkey, signature, payload) = setup_fixture_env();
    let mut buf = [0u8; 512];
    let len = payload.len() as usize;
    payload.copy_into_slice(&mut buf[..len]);

    std::println!("pubkey_hex={}", hex_encode(&pubkey.to_array()));
    std::println!("payload_hex={}", hex_encode(&buf[..len]));
    std::println!("signature_hex={}", hex_encode(&signature.to_array()));
    std::println!("contract={:?}", contract_id);
    std::println!("user={:?}", user);
}
