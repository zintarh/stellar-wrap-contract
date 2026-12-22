#![cfg(test)]

use crate::mint::CURRENT_PAYLOAD_VERSION;
use crate::test_utils::sign_payload;
use crate::{StellarWrapContract, StellarWrapContractClient};
use ed25519_dalek::SigningKey;
use soroban_sdk::{symbol_short, testutils::Address as _, Address, BytesN, Env};

#[test]
fn test_total_revoked_counter() {
    let env = Env::default();
    let contract_id = env.register_contract(None, StellarWrapContract);
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[1u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);

    // total_revoked() is 0 on a fresh contract.
    assert_eq!(client.total_revoked(), 0);

    client.initialize(&admin, &admin_pubkey);
    env.mock_all_auths();

    let user1 = Address::generate(&env);
    let user2 = Address::generate(&env);
    let archetype = symbol_short!("arch");
    let reason_hash = BytesN::from_array(&env, &[0u8; 32]);

    // Setup 2 wraps for user1, 1 wrap for user2
    for period in [202401u64, 202402u64] {
        let hash = BytesN::from_array(&env, &[period as u8; 32]);
        let sig = sign_payload(
            &env,
            &signing_key,
            &contract_id,
            &user1,
            period,
            &archetype,
            &hash,
        );
        client.mint_wrap(
            &user1,
            &period,
            &archetype,
            &hash,
            &CURRENT_PAYLOAD_VERSION,
            &u64::MAX,
            &sig,
        );
    }

    let hash = BytesN::from_array(&env, &[42u8; 32]);
    let sig2 = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user2,
        202401u64,
        &archetype,
        &hash,
    );
    client.mint_wrap(
        &user2,
        &202401u64,
        &archetype,
        &hash,
        &CURRENT_PAYLOAD_VERSION,
        &u64::MAX,
        &sig2,
    );

    assert_eq!(client.total_revoked(), 0);

    // After one revocation it is 1.
    client.revoke_wrap(&user1, &202401u64, &reason_hash);
    assert_eq!(client.total_revoked(), 1);

    // Burn should not affect the counter.
    client.burn_wrap(&user1, &202402u64);
    assert_eq!(client.total_revoked(), 1);

    // Set up another wrap to revoke for user 1 to make it 3 revocations across 2 users
    let hash = BytesN::from_array(&env, &[43u8; 32]);
    let sig3 = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user1,
        202403u64,
        &archetype,
        &hash,
    );
    client.mint_wrap(
        &user1,
        &202403u64,
        &archetype,
        &hash,
        &CURRENT_PAYLOAD_VERSION,
        &u64::MAX,
        &sig3,
    );

    client.revoke_wrap(&user1, &202403u64, &reason_hash);
    assert_eq!(client.total_revoked(), 2);

    // Revoke the wrap for user 2
    client.revoke_wrap(&user2, &202401u64, &reason_hash);

    // After three revocations across two users it is 3.
    assert_eq!(client.total_revoked(), 3);
}

#[test]
fn test_revoke_latest_recomputes_next_newest_period() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[10u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash1 = BytesN::from_array(&env, &[1u8; 32]);
    let hash2 = BytesN::from_array(&env, &[2u8; 32]);
    let hash3 = BytesN::from_array(&env, &[3u8; 32]);
    let sig1 = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202401,
        &archetype,
        &hash1,
    );
    let sig2 = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202402,
        &archetype,
        &hash2,
    );
    let sig3 = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202403,
        &archetype,
        &hash3,
    );

    client.mint_wrap(&user, &202401, &archetype, &hash1, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig1);
    client.mint_wrap(&user, &202402, &archetype, &hash2, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig2);
    client.mint_wrap(&user, &202403, &archetype, &hash3, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig3);

    assert_eq!(client.balance_of(&user), 3);
    let latest_before = client.get_latest_wrap(&user).unwrap();
    assert_eq!(latest_before.period, 202403);

    let reason = BytesN::from_array(&env, &[0u8; 32]);
    client.revoke_wrap(&user, &202403, &reason);

    assert_eq!(client.balance_of(&user), 2);
    let latest_after = client.get_latest_wrap(&user).unwrap();
    assert_eq!(latest_after.period, 202402);
    assert_eq!(latest_after.data_hash, hash2);

    let wrap1 = client.get_wrap(&user, &202401).unwrap();
    assert_eq!(wrap1.period, 202401);
}

#[test]
fn test_total_revoked_zero_on_fresh_contract() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[60u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    client.initialize(&admin, &admin_pubkey);

    assert_eq!(client.total_revoked(), 0);
}

#[test]
fn test_total_revoked_increments_correctly() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[61u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[9u8; 32]);
    let reason = BytesN::from_array(&env, &[0u8; 32]);
    let periods = [202601u64, 202602u64, 202603u64];

    for &period in &periods {
        let sig = crate::test_utils::sign_payload(
            &env,
            &signing_key,
            &contract_id,
            &user,
            period,
            &archetype,
            &hash,
        );
        client.mint_wrap(&user, &period, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig);
    }

    assert_eq!(client.total_revoked(), 0);

    client.revoke_wrap(&user, &periods[0], &reason);
    assert_eq!(client.total_revoked(), 1);

    client.revoke_wrap(&user, &periods[1], &reason);
    assert_eq!(client.total_revoked(), 2);

    client.revoke_wrap(&user, &periods[2], &reason);
    assert_eq!(client.total_revoked(), 3);
}

#[test]
fn test_revoke_then_transfer_succeeds() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[70u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);
    let recipient = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let fee_recipient = Address::generate(&env);

    let token_id = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);
    client.set_transfer_fee(&token_id, &fee_recipient, &0i128);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[7u8; 32]);
    let period1 = 202601u64;
    let period2 = 202602u64;
    let reason = BytesN::from_array(&env, &[0u8; 32]);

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

    client.mint_wrap(&user, &period1, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig1);
    client.mint_wrap(&user, &period2, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig2);

    client.revoke_wrap(&user, &period1, &reason);

    assert!(client.get_wrap(&user, &period1).is_none());
    assert_eq!(client.balance_of(&user), 1);

    client.transfer_wrap(&user, &recipient, &period2);

    assert!(client.get_wrap(&user, &period2).is_none());
    assert!(client.get_wrap(&recipient, &period2).is_some());
    assert_eq!(client.balance_of(&user), 0);
    assert_eq!(client.balance_of(&recipient), 1);
}

#[test]
fn test_revoke_keeps_index_invariant() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[71u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[8u8; 32]);
    let reason = BytesN::from_array(&env, &[0u8; 32]);
    let periods = [202601u64, 202602u64, 202603u64];

    for &p in &periods {
        let sig = crate::test_utils::sign_payload(
            &env,
            &signing_key,
            &contract_id,
            &user,
            p,
            &archetype,
            &hash,
        );
        client.mint_wrap(&user, &p, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig);
    }
    assert_eq!(client.balance_of(&user), 3);

    let index_lens = |env: &Env, contract_id: &Address, user: &Address| -> (u32, u32) {
        let wp: soroban_sdk::Vec<u64> = env.as_contract(contract_id, || {
            env.storage()
                .persistent()
                .get(&DataKey::WrapPeriods(user.clone()))
                .unwrap_or(soroban_sdk::Vec::new(env))
        });
        let up: soroban_sdk::Vec<u64> = env.as_contract(contract_id, || {
            env.storage()
                .persistent()
                .get(&DataKey::UserPeriods(user.clone()))
                .unwrap_or(soroban_sdk::Vec::new(env))
        });
        (wp.len(), up.len())
    };

    client.revoke_wrap(&user, &periods[0], &reason);
    let (wp, up) = index_lens(&env, &contract_id, &user);
    assert_eq!(client.balance_of(&user), 2);
    assert_eq!(wp, 2, "WrapPeriods.len() must equal WrapCount after first revoke");
    assert_eq!(up, 2, "UserPeriods.len() must equal WrapCount after first revoke");

    client.revoke_wrap(&user, &periods[1], &reason);
    let (wp, up) = index_lens(&env, &contract_id, &user);
    assert_eq!(client.balance_of(&user), 1);
    assert_eq!(wp, 1);
    assert_eq!(up, 1);

    client.revoke_wrap(&user, &periods[2], &reason);
    let (wp, up) = index_lens(&env, &contract_id, &user);
    assert_eq!(client.balance_of(&user), 0);
    assert_eq!(wp, 0, "WrapPeriods key must be removed when empty");
    assert_eq!(up, 0, "UserPeriods key must be removed when empty");
}
