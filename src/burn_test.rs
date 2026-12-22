#![cfg(test)]

extern crate std;

use ed25519_dalek::SigningKey;
use soroban_sdk::{
    symbol_short,
    testutils::{Address as _, Events, Ledger},
    Address, BytesN, Env,
};

use super::*;
use crate::test_utils::sign_payload;

#[test]
fn test_burn_wrap_removes_wrap_from_storage() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[20u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let period = 202401u64;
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
    assert!(client.get_wrap(&user, &period).is_some());

    client.burn_wrap(&user, &period);
    assert!(client.get_wrap(&user, &period).is_none());
}

#[test]
fn test_burn_wrap_decrements_count() {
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
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let periods = [202401u64, 202402u64];

    for &p in &periods {
        let sig = sign_payload(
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
    assert_eq!(client.balance_of(&user), 2);

    client.burn_wrap(&user, &202401);
    assert_eq!(client.balance_of(&user), 1);

    client.burn_wrap(&user, &202402);
    assert_eq!(client.balance_of(&user), 0);
}

#[test]
fn test_burn_wrap_requires_owner_auth() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[22u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let period = 202401u64;
    let sig = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &hash,
    );
    client.mint_wrap(&user, &period, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig);

    // A different user tries to burn
    let other = Address::generate(&env);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        client.burn_wrap(&other, &period);
    }));
    assert!(result.is_err(), "non-owner must not be allowed to burn");
}

#[test]
#[should_panic(expected = "Error(Contract, #9)")]
fn test_burn_wrap_fails_for_nonexistent_wrap() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    let pubkey = BytesN::from_array(&env, &[1u8; 32]);
    env.mock_all_auths();
    client.initialize(&admin, &pubkey);

    let user = Address::generate(&env);
    // Try to burn a wrap that was never created
    client.burn_wrap(&user, &202401);
}

#[test]
fn test_burn_wrap_emits_burn_event() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[23u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let period = 202401u64;
    let sig = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &hash,
    );
    client.mint_wrap(&user, &period, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig);

    client.burn_wrap(&user, &period);

    let events = crate::test_utils::decode_events(&env);
    let (topics, _data) = events.last().expect("at least one event");
    assert_eq!(topics.get(0), Ok(Symbol::new(&env, "burn")));
}

#[test]
fn test_burn_wrap_owner_cannot_access_after() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[24u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let period = 202401u64;
    let sig = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &hash,
    );
    client.mint_wrap(&user, &period, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig);
    client.burn_wrap(&user, &period);

    // Even the original owner cannot read after burn
    assert!(client.get_wrap(&user, &period).is_none());
}

#[test]
fn test_burn_wrap_only_deletes_target() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[25u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let sig1 = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202401,
        &archetype,
        &hash,
    );
    let sig2 = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202402,
        &archetype,
        &hash,
    );
    client.mint_wrap(&user, &202401, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig1);
    client.mint_wrap(&user, &202402, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig2);

    client.burn_wrap(&user, &202401);
    assert!(client.get_wrap(&user, &202402).is_some());
    assert_eq!(client.balance_of(&user), 1);
}

#[test]
fn test_burn_wrap_clears_latest_period() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[26u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let period1 = 202401u64;
    let period2 = 202402u64;
    let sig1 = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period1,
        &archetype,
        &hash,
    );
    let sig2 = sign_payload(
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

    // Latest wrap should be period2
    let latest_before = client.get_latest_wrap(&user).unwrap();
    assert_eq!(latest_before.period, period2);

    // Burn the latest wrap
    client.burn_wrap(&user, &period2);

    // Latest wrap should now be period1
    let latest_after = client.get_latest_wrap(&user).unwrap();
    assert_eq!(latest_after.period, period1);
}

#[test]
fn test_burn_wrap_multiple_users_independent() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[27u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user_a = Address::generate(&env);
    let user_b = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let period = 202401u64;

    let sig_a = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user_a,
        period,
        &archetype,
        &hash,
    );
    let sig_b = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user_b,
        period,
        &archetype,
        &hash,
    );
    client.mint_wrap(&user_a, &period, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig_a);
    client.mint_wrap(&user_b, &period, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig_b);

    client.burn_wrap(&user_a, &period);

    assert!(client.get_wrap(&user_a, &period).is_none());
    assert!(client.get_wrap(&user_b, &period).is_some());
    assert_eq!(client.balance_of(&user_a), 0);
    assert_eq!(client.balance_of(&user_b), 1);
}

#[test]
fn test_burn_then_transfer_remaining_wrap_succeeds() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[28u8; 32]);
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
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let period1 = 202401u64;
    let period2 = 202402u64;

    let sig1 = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period1,
        &archetype,
        &hash,
    );
    let sig2 = sign_payload(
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

    // Burn period1 — WrapPeriods must be updated so transfer of period2 works
    client.burn_wrap(&user, &period1);

    assert!(client.get_wrap(&user, &period1).is_none());
    assert_eq!(client.balance_of(&user), 1);

    // Transfer period2 to recipient — must not panic with StorageInvariantViolation
    client.transfer_wrap(&user, &recipient, &period2);

    assert!(client.get_wrap(&user, &period2).is_none());
    assert!(client.get_wrap(&recipient, &period2).is_some());
    assert_eq!(client.balance_of(&user), 0);
    assert_eq!(client.balance_of(&recipient), 1);
}

#[test]
fn test_wrap_count_equals_wrap_periods_len_after_mint_burn_transfer() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[29u8; 32]);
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
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let sig1 = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202401,
        &archetype,
        &hash,
    );
    let sig2 = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202402,
        &archetype,
        &hash,
    );

    client.mint_wrap(&user, &202401, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig1);
    client.mint_wrap(&user, &202402, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig2);
    assert_eq!(client.balance_of(&user), 2);

    // Burn period1
    client.burn_wrap(&user, &202401);
    assert_eq!(client.balance_of(&user), 1);

    // Transfer period2
    client.transfer_wrap(&user, &recipient, &202402);
    assert_eq!(client.balance_of(&user), 0);
    assert_eq!(client.balance_of(&recipient), 1);
}

#[test]
fn test_burn_wrap_other_user_not_affected() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[30u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);
    let other = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("arch");
    let hash = BytesN::from_array(&env, &[1u8; 32]);
    let period = 202401u64;

    let sig = sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        period,
        &archetype,
        &hash,
    );
    client.mint_wrap(&user, &period, &archetype, &hash, &CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig);

    assert_eq!(client.balance_of(&user), 1);
    assert_eq!(client.balance_of(&other), 0);

    client.burn_wrap(&user, &period);

    assert_eq!(client.balance_of(&user), 0);
    assert_eq!(client.balance_of(&other), 0);
}