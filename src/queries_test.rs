#![cfg(test)]

use std::string::ToString;

use ed25519_dalek::SigningKey;
use soroban_sdk::{symbol_short, testutils::Address as _, Address, BytesN, Env};
use std::string::ToString;

use crate::{test_utils::sign_payload, StellarWrapContract, StellarWrapContractClient};

#[test]
fn test_has_wrap_agrees_with_get_wrap() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[1u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let period = 202401u64;
    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[42u8; 32]);

    // Before mint: unknown user
    assert!(!client.has_wrap(&user, &period));
    assert_eq!(
        client.has_wrap(&user, &period),
        client.get_wrap(&user, &period).is_some()
    );

    // After mint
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

    assert!(client.has_wrap(&user, &period));
    assert_eq!(
        client.has_wrap(&user, &period),
        client.get_wrap(&user, &period).is_some()
    );
    let view = client
        .get_wrap_v2(&user, &period)
        .expect("v2 query should return the minted wrap");
    assert_eq!(view.record, client.get_wrap(&user, &period).unwrap());
    assert!(!view.is_expired);
    assert_eq!(
        view.live_until_ledger,
        env.ledger().sequence().saturating_add(17_280 * 365)
    );
    let views = client.get_wraps_v2(&user, &0, &10);
    assert_eq!(views.len(), 1);
    assert_eq!(views.get(0).unwrap(), view);

    env.ledger().with_mut(|li| {
        li.timestamp += 7 * 24 * 60 * 60 + 1;
    });
    assert!(
        client.get_wrap_v2(&user, &period).unwrap().is_expired,
        "active wraps should report expiration after the configured timeout"
    );

    // After burn
    client.burn_wrap(&user, &period);

    assert!(!client.has_wrap(&user, &period));
    assert_eq!(
        client.has_wrap(&user, &period),
        client.get_wrap(&user, &period).is_some()
    );
    assert!(client.get_wrap_v2(&user, &period).is_none());
}

#[test]
fn test_version_format() {
    extern crate std;
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    // Get the version returned by the contract
    let version_str: std::string::String = client.version().to_string();

    // Check if it matches major.minor.patch
    let parts: std::vec::Vec<&str> = version_str.split('.').collect();
    assert_eq!(
        parts.len(),
        3,
        "Version should have 3 parts separated by dots"
    );

    assert!(
        parts[0].parse::<u32>().is_ok(),
        "Major version must be an integer"
    );
    assert!(
        parts[1].parse::<u32>().is_ok(),
        "Minor version must be an integer"
    );
    assert!(
        parts[2].parse::<u32>().is_ok(),
        "Patch version must be an integer"
    );

    // Make sure it matches Cargo.toml package version (compile-time derived)
    assert_eq!(version_str, env!("CARGO_PKG_VERSION"));
}

#[test]
fn test_get_admin_pubkey() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    // Before initialization
    assert!(client.get_admin_pubkey().is_none());

    // After initialization
    let signing_key = SigningKey::from_bytes(&[1u8; 32]);
    let pubkey_bytes = signing_key.verifying_key().to_bytes();
    let admin_pubkey = BytesN::from_array(&env, &pubkey_bytes);
    let admin = Address::generate(&env);

    client.initialize(&admin, &admin_pubkey);

    let returned_pubkey = client.get_admin_pubkey().expect("pubkey should be present");
    assert_eq!(returned_pubkey, admin_pubkey);
}

#[test]
fn test_contract_version() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    // Before any upgrade
    assert_eq!(client.contract_version(), 0);
}

#[test]
fn test_health() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    // Before initialize
    let health_before = client.health();
    assert!(!health_before.initialized);
    assert!(!health_before.has_admin);
    assert!(!health_before.has_signing_key);

    // After initialize
    let signing_key = SigningKey::from_bytes(&[1u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);

    client.initialize(&admin, &admin_pubkey);

    let health_after = client.health();
    assert!(health_after.initialized);
    assert!(health_after.has_admin);
    assert!(health_after.has_signing_key);
}

// ── get_wrap_summary tests ─────────────────────────────────────────

#[test]
fn test_get_wrap_summary_after_one_mint() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[1u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let period = 202401u64;
    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[42u8; 32]);

    // No wraps yet → None
    assert!(client.get_wrap_summary(&user).is_none());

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

    let summary = client
        .get_wrap_summary(&user)
        .expect("summary should exist");
    assert_eq!(summary.total_wraps, 1);
    assert_eq!(summary.periods.len(), 1);
    assert_eq!(summary.periods.get(0), Some(&period));
    assert_eq!(summary.archetypes.len(), 1);
    assert_eq!(summary.archetypes.get(0), Some(&archetype));
    assert_eq!(summary.first_period, period);
    assert_eq!(summary.latest_period, period);
}

#[test]
fn test_get_wrap_summary_after_three_mints() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[1u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let hash = BytesN::from_array(&env, &[42u8; 32]);

    let periods = [202401u64, 202402u64, 202403u64];
    let archetypes = [symbol_short!("a"), symbol_short!("b"), symbol_short!("c")];

    for i in 0..3 {
        let signature = sign_payload(
            &env,
            &signing_key,
            &contract_id,
            &user,
            periods[i],
            &archetypes[i],
            &hash,
        );
        client.mint_wrap(&user, &periods[i], &archetypes[i], &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &signature);
    }

    let summary = client
        .get_wrap_summary(&user)
        .expect("summary should exist");
    assert_eq!(summary.total_wraps, 3);
    assert_eq!(summary.periods.len(), 3);
    assert_eq!(summary.first_period, 202401);
    assert_eq!(summary.latest_period, 202403);
    assert_eq!(summary.archetypes.len(), 3);
}

#[test]
fn test_get_wrap_summary_after_revoke() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[1u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let hash = BytesN::from_array(&env, &[42u8; 32]);

    // Mint three wraps
    let periods = [202401u64, 202402u64, 202403u64];
    let archetypes = [symbol_short!("a"), symbol_short!("b"), symbol_short!("c")];

    for i in 0..3 {
        let signature = sign_payload(
            &env,
            &signing_key,
            &contract_id,
            &user,
            periods[i],
            &archetypes[i],
            &hash,
        );
        client.mint_wrap(&user, &periods[i], &archetypes[i], &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &signature);
    }

    // Revoke the middle period
    client.revoke_wrap(&user, &202402u64, &BytesN::from_array(&env, &[0u8; 32]));

    let summary = client
        .get_wrap_summary(&user)
        .expect("summary should exist");
    assert_eq!(summary.total_wraps, 2);
    assert_eq!(summary.periods.len(), 2);
    assert_eq!(summary.first_period, 202401);
    assert_eq!(summary.latest_period, 202403);
    assert_eq!(summary.archetypes.len(), 2);
    // archetypes should not contain the revoked one
    assert!(!summary.archetypes.iter().any(|a| *a == symbol_short!("b")));

    // Revoke all remaining wraps → None
    client.revoke_wrap(&user, &202401u64, &BytesN::from_array(&env, &[0u8; 32]));
    client.revoke_wrap(&user, &202403u64, &BytesN::from_array(&env, &[0u8; 32]));

    assert!(client.get_wrap_summary(&user).is_none());
}

#[test]
fn test_get_wrap_returns_none_for_nonexistent_user() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let pubkey = BytesN::from_array(&env, &[1u8; 32]);
    env.mock_all_auths();
    client.initialize(&admin, &pubkey);

    let user = Address::generate(&env);
    assert!(client.get_wrap(&user, &202401).is_none());
}

#[test]
fn test_get_wrap_returns_none_for_nonexistent_period() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[1u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[42u8; 32]);
    let period = 202401u64;
    let signature = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &hash,
    );
    client.mint_wrap(&user, &period, &archetype, &hash, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &signature);

    // get_wrap should return None for a different, non-existent period.
    let nonexistent_period = 202402u64;
    assert!(client.get_wrap(&user, &nonexistent_period).is_none());
}

#[test]
fn test_get_wrap_returns_some_for_existing_wrap() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[1u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[42u8; 32]);
    let period = 202401u64;
    let signature = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &hash,
    );

    client.mint_wrap(&user, &period, &archetype, &hash, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &signature);

    let wrap = client.get_wrap(&user, &period).unwrap();
    assert_eq!(wrap.period, period);
    assert_eq!(wrap.data_hash, hash);
}

#[test]
fn test_get_latest_wrap_single_mint() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[8u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let hash = BytesN::from_array(&env, &[55u8; 32]);
    let archetype = symbol_short!("arch");
    let period = 202501u64;

    let sig = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &hash,
    );
    client.mint_wrap(&user, &period, &archetype, &hash, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig);

    let latest = client.get_latest_wrap(&user).unwrap();
    assert_eq!(latest.period, 202501);
    assert_eq!(latest.data_hash, hash);
}

#[test]
fn test_get_latest_wrap_returns_most_recent() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[9u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let hash1 = BytesN::from_array(&env, &[1u8; 32]);
    let hash2 = BytesN::from_array(&env, &[2u8; 32]);
    let archetype = symbol_short!("arch");

    let sig1 = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202401,
        &archetype,
        &hash1,
    );
    let sig2 = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202402,
        &archetype,
        &hash2,
    );

    client.mint_wrap(&user, &202401, &archetype, &hash1, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig1);
    client.mint_wrap(&user, &202402, &archetype, &hash2, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig2);

    let latest = client.get_latest_wrap(&user).unwrap();
    assert_eq!(latest.period, 202402);
    assert_eq!(latest.data_hash, hash2);
}

#[test]
fn test_get_latest_wrap_multiple_wraps() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[40u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash1 = BytesN::from_array(&env, &[1u8; 32]);
    let hash2 = BytesN::from_array(&env, &[2u8; 32]);
    let hash3 = BytesN::from_array(&env, &[3u8; 32]);

    let sig1 = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202401,
        &archetype,
        &hash1,
    );
    let sig2 = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202402,
        &archetype,
        &hash2,
    );
    let sig3 = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202403,
        &archetype,
        &hash3,
    );

    client.mint_wrap(&user, &202401, &archetype, &hash1, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig1);
    client.mint_wrap(&user, &202402, &archetype, &hash2, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig2);
    client.mint_wrap(&user, &202403, &archetype, &hash3, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig3);

    let latest = client.get_latest_wrap(&user).unwrap();
    assert_eq!(latest.period, 202403);
    assert_eq!(latest.data_hash, hash3);
}

#[test]
fn test_get_wrap_nonexistent_user_returns_none() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[1u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let nonexistent_user = Address::generate(&env);
    assert!(client.get_wrap(&nonexistent_user, &202401).is_none());
    assert!(client.get_latest_wrap(&nonexistent_user).is_none());
}

#[test]
fn test_get_all_wraps_for_user_returns_all_wraps() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[31u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let period1 = 202401u64;
    let period2 = 202402u64;

    let sig1 = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period1,
        &archetype,
        &hash,
    );
    let sig2 = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period2,
        &archetype,
        &hash,
    );

    client.mint_wrap(&user, &period1, &archetype, &hash, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig1);
    client.mint_wrap(&user, &period2, &archetype, &hash, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig2);

    let wraps = client.get_all_wraps_for_user(&user);
    assert_eq!(wraps.len(), 2);
    assert_eq!(wraps.get(0).unwrap().period, period1);
    assert_eq!(wraps.get(1).unwrap().period, period2);
}

#[test]
fn test_get_all_wraps_for_user_empty_for_no_wraps() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let pubkey = BytesN::from_array(&env, &[1u8; 32]);
    env.mock_all_auths();
    client.initialize(&admin, &pubkey);

    let user = Address::generate(&env);
    let wraps = client.get_all_wraps_for_user(&user);
    assert_eq!(wraps.len(), 0);
}

#[test]
fn test_get_all_wraps_for_user_single_wrap() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[32u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let period = 202401u64;
    let sig = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &hash,
    );
    client.mint_wrap(&user, &period, &archetype, &hash, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig);

    let wraps = client.get_all_wraps_for_user(&user);
    assert_eq!(wraps.len(), 1);
    assert_eq!(wraps.get(0).unwrap().period, period);
}

#[test]
fn test_get_all_wraps_for_user_independent_per_user() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[33u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user_a = Address::generate(&env);
    let user_b = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[1u8; 32]);

    let sig_a1 = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user_a,
        202401,
        &archetype,
        &hash,
    );
    let sig_a2 = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user_a,
        202402,
        &archetype,
        &hash,
    );
    let sig_b1 = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user_b,
        202401,
        &archetype,
        &hash,
    );

    client.mint_wrap(&user_a, &202401, &archetype, &hash, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig_a1);
    client.mint_wrap(&user_a, &202402, &archetype, &hash, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig_a2);
    client.mint_wrap(&user_b, &202401, &archetype, &hash, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig_b1);

    let wraps_a = client.get_all_wraps_for_user(&user_a);
    let wraps_b = client.get_all_wraps_for_user(&user_b);

    assert_eq!(wraps_a.len(), 2);
    assert_eq!(wraps_b.len(), 1);
}
