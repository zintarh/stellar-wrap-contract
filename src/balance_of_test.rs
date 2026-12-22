#![cfg(test)]

use soroban_sdk::{testutils::Address as _, Address, Env};

use super::{StellarWrapContract, StellarWrapContractClient};

#[test]
fn test_balance_of_starts_at_zero() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let user = Address::generate(&env);
    let balance: i128 = client.balance_of(&user);
    assert_eq!(balance, 0);
}

#[test]
fn test_balance_of_and_count() {
    let env = Env::default();
    let contract_id = env.register(StellarWrapContract, ());
    let client = StellarWrapContractClient::new(&env, &contract_id);

    let signing_key = SigningKey::from_bytes(&[3u8; 32]);
    let admin_pubkey = BytesN::from_array(&env, &signing_key.verifying_key().to_bytes());
    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    env.mock_all_auths();
    client.initialize(&admin, &admin_pubkey);

    let archetype = symbol_short!("soroban");
    let hash = BytesN::from_array(&env, &[0u8; 32]);

    let sig1 = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202401,
        &archetype,
        &hash,
    );
    let sig2 = crate::test_utils::sign_payload(
        &env,
        &signing_key,
        &contract_id,
        &user,
        202402,
        &archetype,
        &hash,
    );

    client.mint_wrap(&user, &202401, &archetype, &hash, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig1);
    assert_eq!(client.balance_of(&user), 1);

    client.mint_wrap(&user, &202402, &archetype, &hash, &crate::mint::CURRENT_PAYLOAD_VERSION, &u64::MAX, &sig2);
    assert_eq!(client.balance_of(&user), 2);
}
