use super::*;
use soroban_sdk::testutils::{Address as _, Ledger};
use soroban_sdk::{token, vec, String};

fn setup() -> (Env, OrbitEscrowClient<'static>, Address, Address, Address) {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(1_000);
    let contract_id = env.register(OrbitEscrow, ());
    let client = OrbitEscrowClient::new(&env, &contract_id);
    let client_addr = Address::generate(&env);
    let freelancer = Address::generate(&env);
    let token_admin = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(token_admin.clone())
        .address();
    token::StellarAssetClient::new(&env, &token_id).mint(&client_addr, &10_000);
    (env, client, client_addr, freelancer, token_id)
}

fn create_default(
    env: &Env,
    client: &OrbitEscrowClient,
    client_addr: &Address,
    freelancer: &Address,
    token_id: &Address,
) -> u64 {
    client.create(
        client_addr,
        freelancer,
        token_id,
        &vec![
            env,
            String::from_str(env, "Design"),
            String::from_str(env, "Build"),
        ],
        &vec![env, 300i128, 700i128],
        &2_000u64,
    )
}

#[test]
fn full_flow_release_all() {
    let (env, client, client_addr, freelancer, token_id) = setup();
    let id = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    assert_eq!(id, 0);
    client.deposit(&id);
    let token_client = token::Client::new(&env, &token_id);
    assert_eq!(token_client.balance(&client_addr), 9_000);

    client.release(&id, &0);
    assert_eq!(token_client.balance(&freelancer), 300);
    client.release(&id, &1);
    assert_eq!(token_client.balance(&freelancer), 1_000);

    let escrow = client.get_escrow(&id);
    assert_eq!(escrow.released_total, 1_000);
    assert!(escrow.funded);
}

#[test]
fn refund_after_deadline_returns_remainder() {
    let (env, client, client_addr, freelancer, token_id) = setup();
    let id = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    client.deposit(&id);
    client.release(&id, &0);

    // Before deadline: refund must fail.
    assert_eq!(
        client.try_refund(&id),
        Err(Ok(Error::DeadlineNotReached))
    );

    env.ledger().set_timestamp(2_001);
    let refunded = client.refund(&id);
    assert_eq!(refunded, 700);
    let token_client = token::Client::new(&env, &token_id);
    assert_eq!(token_client.balance(&client_addr), 9_700);
    assert_eq!(token_client.balance(&freelancer), 300);
}

#[test]
fn guards() {
    let (env, client, client_addr, freelancer, token_id) = setup();
    // Empty milestones rejected.
    assert_eq!(
        client.try_create(
            &client_addr,
            &freelancer,
            &token_id,
            &vec![&env],
            &vec![&env],
            &2_000u64,
        ),
        Err(Ok(Error::InvalidMilestones))
    );
    // Past deadline rejected.
    assert_eq!(
        client.try_create(
            &client_addr,
            &freelancer,
            &token_id,
            &vec![&env, String::from_str(&env, "X")],
            &vec![&env, 1i128],
            &500u64,
        ),
        Err(Ok(Error::InvalidDeadline))
    );

    let id = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    // Release before funding rejected.
    assert_eq!(client.try_release(&id, &0), Err(Ok(Error::NotFunded)));
    client.deposit(&id);
    // Double deposit rejected.
    assert_eq!(client.try_deposit(&id), Err(Ok(Error::AlreadyFunded)));
    // Double release rejected.
    client.release(&id, &0);
    assert_eq!(
        client.try_release(&id, &0),
        Err(Ok(Error::MilestoneAlreadyReleased))
    );
    // Unknown escrow.
    assert_eq!(client.try_get_escrow(&99), Err(Ok(Error::EscrowNotFound)));
}
