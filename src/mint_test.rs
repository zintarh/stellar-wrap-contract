#![cfg(test)]

use ed25519_dalek::SigningKey;
use soroban_sdk::{
    symbol_short,
    testutils::{Address as _, Events},
    Address, BytesN, Env, Symbol,
};

use super::*;
use crate::test_utils::{decode_events, sign_payload, sign_payload_versioned};

#[test]
fn test_minting_flow() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[1u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let dummy_hash = BytesN::from_array(&env, &[42u8; 32]);
    let archetype = symbol_short!("arch");
    let period = 202401u64;

    let signature = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &dummy_hash,
    );

    client.mint_wrap(&user, &period, &archetype, &dummy_hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &signature);

    let wrap = client.get_wrap(&user, &period).unwrap();
    assert_eq!(wrap.data_hash, dummy_hash);
}

#[test]
fn test_mint_emits_event() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[2u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let period = 202401u64;
    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let signature = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &hash,
    );

    client.mint_wrap(&user, &period, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &signature);

    let events = crate::test_utils::decode_events(&env);
    let (topics, data) = events.last().expect("at least one event");
    assert_eq!(topics.len(), 3, "mint event should have 3 topics");
    assert_eq!(topics.get(0), Ok(Symbol::new(&env, "mint")));
}

#[test]
fn test_mint_rejects_invalid_signature() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[14u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let period = 202401u64;
    let data_hash = BytesN::from_array(&env, &[42u8; 32]);

    // Sign with a key other than the configured admin pubkey.
    let wrong_key = SigningKey::from_bytes(&[77u8; 32]);
    let signature = sign_payload(
        &env,
        &wrong_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &data_hash,
    );

    let balance_before = client.balance_of(&user);

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.mint_wrap(
            &user,
            &period,
            &archetype,
            &data_hash,
            &CURRENT_PAYLOAD_VERSION,
            &u64::MAX,
            &signature,
        );
    }));
    assert!(result.is_err(), "mint with wrong key should fail");

    // Nothing may be written by the failed mint.
    assert!(client.get_wrap(&user, &period).is_none());
    assert_eq!(client.balance_of(&user), balance_before);
}

#[test]
fn test_mint_rejects_invalid_signature_with_wrong_admin_pubkey() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[14u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let period = 202401u64;
    let data_hash = BytesN::from_array(&env, &[42u8; 32]);

    // Sign with a key other than the configured admin pubkey.
    let wrong_key = SigningKey::from_bytes(&[77u8; 32]);
    let signature = sign_payload(
        &env,
        &wrong_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &data_hash,
    );

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.mint_wrap(
            &user,
            &period,
            &archetype,
            &data_hash,
            &CURRENT_PAYLOAD_VERSION,
            &u64::MAX,
            &signature,
        );
    }));
    assert!(result.is_err(), "mint with wrong admin pubkey should fail");
    assert!(client.get_wrap(&user, &period).is_none());
}

#[test]
fn test_get_mint_timestamp_exists() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[14u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let period = 202401u64;
    let data_hash = BytesN::from_array(&env, &[42u8; 32]);

    env.ledger().with_mut(|li| li.timestamp = 1_000_000);
    let signature = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &data_hash,
    );

    client.mint_wrap(&user, &period, &archetype, &data_hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &signature);

    let mint_ts = client.get_mint_timestamp(&user, &period);
    assert_eq!(mint_ts, Some(1_000_000));
}

#[test]
fn test_get_mint_timestamp_missing() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let pubkey = BytesN::from_array(&env, &[1u8; 32]);
    env.mock_all_auths();
    client.initialize(&admin, &pubkey);

    let user = Address::generate(&env);
    let ts = client.get_mint_timestamp(&user, &202401);
    assert_eq!(ts, None);
}

#[test]
fn test_balance_of_before_initialize() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let user = Address::generate(&env);

    // Contract is NOT initialized — no admin, no signing key.
    // balance_of must still return 0 without panicking.
    assert_eq!(client.balance_of(&user), 0);
}

#[test]
#[should_panic(expected = "Error(Contract, #6)")]
fn test_mint_wrap_invalid_period_year() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[21u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let data_hash = BytesN::from_array(&env, &[42u8; 32]);
    let invalid_period = 202312u64; // year 2023 < 2024

    let sig = BytesN::from_array(&env, &[0u8; 64]);
    client.mint_wrap(&user, &invalid_period, &archetype, &data_hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig);
}

#[test]
#[should_panic(expected = "Error(Contract, #6)")]
fn test_mint_wrap_invalid_period_month() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[21u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let data_hash = BytesN::from_array(&env, &[42u8; 32]);
    let invalid_period = 202413u64; // month 13 > 12

    let sig = BytesN::from_array(&env, &[0u8; 64]);
    client.mint_wrap(&user, &invalid_period, &archetype, &data_hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig);
}