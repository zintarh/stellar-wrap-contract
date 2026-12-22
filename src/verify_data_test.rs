#![cfg(test)]

use std::vec::Vec;

use ed25519_dalek::SigningKey;
use soroban_sdk::{
    symbol_short,
    testutils::{budget::ContractCostType, Address as _},
    Address, Bytes, BytesN, Env, Symbol,
};

use super::*;
use crate::test_utils::sign_payload;

#[test]
fn test_verify_data() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[5u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let data_json = Bytes::from_slice(&env, b"{\"score\":100,\"level\":\"gold\"}");
    let data_hash_raw = env.crypto().sha256(&data_json);
    let data_hash = BytesN::from_array(&env, &data_hash_raw.to_array());
    let archetype = symbol_short!("arch");
    let period = 202401u64;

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

    assert!(client.verify_data(&user, &period, &data_json));
}

#[test]
fn test_verify_data_non_matching_hash() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[6u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let data_json = Bytes::from_slice(&env, b"{\"score\":100,\"level\":\"gold\"}");
    let data_hash_raw = env.crypto().sha256(&data_json);
    let data_hash = BytesN::from_array(&env, &data_hash_raw.to_array());
    let archetype = symbol_short!("arch");
    let period = 202401u64;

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

    // Different payload should not match
    let wrong_data = Bytes::from_slice(&env, b"different data");
    assert!(!client.verify_data(&user, &period, &wrong_data));
}

/// Comprehensive unit tests for verify_data function.
/// Tests the core requirement: verify_data must return true for correct data payloads
/// that match the hash stored during minting.
mod verify_data_unit_tests {
    use std::vec;

    use super::*;

    /// Helper function to set up a standard test environment
    /// Returns: (Env, contract_id, client, signing_key, admin, user)
    fn setup_env() -> (
        Env,
        Address,
        StellarWrapContractClient<'static>,
        SigningKey,
        Address,
        Address,
    ) {
        let env = Env::default();
        let contract_id = env.register(StellarWrapContract, ());
        let client = StellarWrapContractClient::new(&env, &contract_id);

        let signing_key = SigningKey::from_bytes(&[7u8; 32]);
        let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
        let admin = Address::generate(&env);
        let user = Address::generate(&env);

        env.mock_all_auths();
        client.initialize(&admin, &admin_pubkey);

        (env, contract_id, client, signing_key, admin, user)
    }

    /// Helper to mint a wrap and return the data payload used
    fn mint_and_get_payload(
        env: &Env,
        client: &StellarWrapContractClient,
        signing_key: &SigningKey,
        contract_id: &Address,
        user: &Address,
        payload: &[u8],
    ) -> (Bytes, u64, Symbol) {
        let payload_bytes = Bytes::from_slice(env, payload);
        let data_hash_raw = env.crypto().sha256(&payload_bytes);
        let data_hash = BytesN::from_array(env, &data_hash_raw.to_array());

        let archetype = symbol_short!("arch");
        let period = 202401u64;

        let signature = sign_payload(
            env,
            signing_key,
            contract_id,
            user,
            period,
            &archetype,
            &data_hash,
        );
        client.mint_wrap(user, &period, &archetype, &data_hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &signature);

        (payload_bytes, period, archetype)
    }

    #[test]
    fn test_verify_data_returns_true_for_correct_payload() {
        let (env, _contract_id, client, signing_key, _admin, user) = setup_env();
        let payload = b"test data";
        let (payload_bytes, period, _archetype) = mint_and_get_payload(
            &env,
            &client,
            &signing_key,
            &contract_id,
            &user,
            payload,
        );
        assert!(client.verify_data(&user, &period, &payload_bytes));
    }

    #[test]
    fn test_verify_data_returns_false_for_different_payload() {
        let (env, _contract_id, client, signing_key, _admin, user) = setup_env();
        let payload = b"test data";
        let (_payload_bytes, period, _archetype) = mint_and_get_payload(
            &env,
            &client,
            &signing_key,
            &contract_id,
            &user,
            payload,
        );
        let different_payload = Bytes::from_slice(&env, b"different data");
        assert!(!client.verify_data(&user, &period, &different_payload));
    }

    #[test]
    fn test_verify_data_returns_false_for_nonexistent_wrap() {
        let (env, _contract_id, client, _signing_key, _admin, user) = setup_env();
        let nonexistent_payload = Bytes::from_slice(&env, b"anything");
        assert!(!client.verify_data(&user, &202999, &nonexistent_payload));
    }

    #[test]
    fn test_verify_data_empty_payload() {
        let (env, _contract_id, client, signing_key, _admin, user) = setup_env();
        let payload = b"";
        let (payload_bytes, period, _archetype) = mint_and_get_payload(
            &env,
            &client,
            &signing_key,
            &contract_id,
            &user,
            payload,
        );
        assert!(client.verify_data(&user, &period, &payload_bytes));
    }

    #[test]
    fn test_verify_data_unicode_payload() {
        let (env, _contract_id, client, signing_key, _admin, user) = setup_env();
        let payload = "🚀 Stellar 🌟 Test 🔥 Data".as_bytes();
        let (payload_bytes, period, _archetype) = mint_and_get_payload(
            &env,
            &client,
            &signing_key,
            &contract_id,
            &user,
            payload,
        );
        assert!(client.verify_data(&user, &period, &payload_bytes));
    }

    #[test]
    fn test_verify_data_deterministic() {
        let (env, _contract_id, client, signing_key, _admin, user) = setup_env();
        let payload = b"deterministic test data";
        let data_hash_raw = env.crypto().sha256(&Bytes::from_slice(&env, payload));
        let data_hash = BytesN::from_array(&env, &data_hash_raw.to_array());

        let archetype = symbol_short!("determ");
        let period = 202405u64;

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

        let payload_bytes = Bytes::from_slice(&env, payload);

        // Call verify_data multiple times with the same payload
        let result1 = client.verify_data(&user, &period, &payload_bytes);
        let result2 = client.verify_data(&user, &period, &payload_bytes);
        let result3 = client.verify_data(&user, &period, &payload_bytes);

        assert!(result1, "First call must succeed");
        assert!(result2, "Second call must succeed");
        assert!(result3, "Third call must succeed");
        assert_eq!(result1, result2, "verify_data must be deterministic");
        assert_eq!(result2, result3, "verify_data must be deterministic");
    }

    #[test]
    fn test_verify_data_large_payload() {
        let env = Env::default();
        let contract_id = env.register(StellarWrapContract, ());
        let client = StellarWrapContractClient::new(&env, &contract_id);

        let signing_key = SigningKey::from_bytes(&[8u8; 32]);
        let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
        let admin = Address::generate(&env);
        let user = Address::generate(&env);

        env.mock_all_auths();
        client.initialize(&admin, &admin_pubkey);

        // Generate a large payload (>100KB) with JSON-like content
        let mut large_bytes = Vec::new();
        for i in 0..150 {
            let line = format!(
                "\"field_{}\": \"value_{}_with_some_extra_data_to_make_it_longer_abcdefghijklmnopqrstuvwxyz\",\n",
                i,
                i
            );
            large_bytes.extend_from_slice(line.as_bytes());
        }
        assert!(
            large_bytes.len() > 100_000,
            "payload must be a representative large size, got {}",
            large_bytes.len()
        );
        let large_payload = Bytes::from_slice(&env, &large_bytes);

        let data_hash_raw = env.crypto().sha256(&large_payload);
        let data_hash = BytesN::from_array(&env, &data_hash_raw.to_array());

        let archetype = symbol_short!("large");
        let period = 202501u64;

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

        // Reset the cost trackers so the budget below reflects only `verify_data`.
        env.cost_estimate().budget().reset_tracker();

        assert!(
            client.verify_data(&user, &period, &large_payload),
            "verify_data must succeed for a large (>100KB) payload"
        );
    }

    #[test]
    fn test_verify_data_budget_large_payload() {
        let env = Env::default();
        let contract_id = env.register(StellarWrapContract, ());
        let client = StellarWrapContractClient::new(&env, &contract_id);

        let signing_key = SigningKey::from_bytes(&[9u8; 32]);
        let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
        let admin = Address::generate(&env);
        let user = Address::generate(&env);

        env.mock_all_auths();
        client.initialize(&admin, &admin_pubkey);

        // Generate a large payload (>100KB)
        let mut large_bytes = Vec::new();
        for i in 0..150 {
            let line = format!(
                "\"field_{}\": \"value_{}_with_some_extra_data_to_make_it_longer_abcdefghijklmnopqrstuvwxyz\",\n",
                i,
                i
            );
            large_bytes.extend_from_slice(line.as_bytes());
        }
        let large_payload = Bytes::from_slice(&env, &large_bytes);

        let data_hash_raw = env.crypto().sha256(&large_payload);
        let data_hash = BytesN::from_array(&env, &data_hash_raw.to_array());

        let archetype = symbol_short!("large");
        let period = 202502u64;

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

        // Track sha256 cost for verify_data
        env.cost_estimate().budget().reset_tracker();
        client.verify_data(&user, &period, &large_payload);

        // Verify sha256 was called at least for the payload size
        let sha_tracker = env.cost_estimate().budget().tracker(ContractCostType::ComputeSha256Hash).unwrap();
        assert!(
            sha_tracker.inputs.is_some_and(|n| n >= large_bytes.len() as u64),
            "sha256 must hash the full payload (inputs = {:?})",
            sha_tracker.inputs
        );
    }
}