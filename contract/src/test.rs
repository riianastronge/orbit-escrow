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

fn deliver(env: &Env, client: &OrbitEscrowClient, id: u64, idx: u32) {
    client.submit_delivery(&id, &idx, &String::from_str(env, "sha256:demo-delivery"));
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
        &3_600u64,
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

    deliver(&env, &client, id, 0);
    client.release(&id, &0);
    assert_eq!(token_client.balance(&freelancer), 300);
    deliver(&env, &client, id, 1);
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
    deliver(&env, &client, id, 0);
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
            &3_600u64,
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
            &3_600u64,
        ),
        Err(Ok(Error::InvalidDeadline))
    );

    let id = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    // Release before funding rejected.
    assert_eq!(client.try_release(&id, &0), Err(Ok(Error::NotFunded)));
    client.deposit(&id);
    // Double deposit rejected.
    assert_eq!(client.try_deposit(&id), Err(Ok(Error::AlreadyFunded)));
    // Release without delivery proof rejected.
    assert_eq!(
        client.try_release(&id, &0),
        Err(Ok(Error::DeliveryNotSubmitted))
    );
    // Double release rejected.
    deliver(&env, &client, id, 0);
    client.release(&id, &0);
    assert_eq!(
        client.try_release(&id, &0),
        Err(Ok(Error::MilestoneAlreadyReleased))
    );
    // Unknown escrow.
    assert_eq!(client.try_get_escrow(&99), Err(Ok(Error::EscrowNotFound)));
}

#[test]
fn mutual_cancel_returns_remainder_immediately() {
    let (env, client, client_addr, freelancer, token_id) = setup();
    let id = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    client.deposit(&id);
    deliver(&env, &client, id, 0);
    client.release(&id, &0);
    assert_eq!(client.locked(&id), 700);
    // Before the deadline, mutual cancel still returns the remainder.
    let returned = client.cancel(&id);
    assert_eq!(returned, 700);
    let token_client = token::Client::new(&env, &token_id);
    assert_eq!(token_client.balance(&client_addr), 9_700);
    assert_eq!(token_client.balance(&freelancer), 300);
    assert_eq!(client.locked(&id), 0);
    // Closed for good: no release, refund, deposit or second cancel.
    assert_eq!(client.try_release(&id, &1), Err(Ok(Error::NotFunded)));
    assert_eq!(client.try_refund(&id), Err(Ok(Error::AlreadyRefunded)));
    assert_eq!(client.try_deposit(&id), Err(Ok(Error::AlreadyRefunded)));
    assert_eq!(client.try_cancel(&id), Err(Ok(Error::AlreadyRefunded)));
}

#[test]
fn cancel_unfunded_closes_escrow() {
    let (env, client, client_addr, freelancer, token_id) = setup();
    let id = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    assert_eq!(client.locked(&id), 0);
    assert_eq!(client.cancel(&id), 0);
    assert_eq!(client.try_deposit(&id), Err(Ok(Error::AlreadyRefunded)));
}

#[test]
fn guards_extended() {
    let (env, client, client_addr, freelancer, token_id) = setup();
    // Same party on both sides rejected.
    assert_eq!(
        client.try_create(
            &client_addr,
            &client_addr,
            &token_id,
            &vec![&env, String::from_str(&env, "X")],
            &vec![&env, 1i128],
            &2_000u64,
            &3_600u64,
        ),
        Err(Ok(Error::SameParty))
    );
    // Mismatched titles/amounts rejected.
    assert_eq!(
        client.try_create(
            &client_addr,
            &freelancer,
            &token_id,
            &vec![&env, String::from_str(&env, "A"), String::from_str(&env, "B")],
            &vec![&env, 1i128],
            &2_000u64,
            &3_600u64,
        ),
        Err(Ok(Error::InvalidMilestones))
    );
    // Zero and negative amounts rejected.
    for bad in [0i128, -5i128] {
        assert_eq!(
            client.try_create(
                &client_addr,
                &freelancer,
                &token_id,
                &vec![&env, String::from_str(&env, "X")],
                &vec![&env, bad],
                &2_000u64,
            &3_600u64,
            ),
            Err(Ok(Error::InvalidMilestones))
        );
    }
    // Total overflow rejected instead of panicking.
    assert_eq!(
        client.try_create(
            &client_addr,
            &freelancer,
            &token_id,
            &vec![&env, String::from_str(&env, "A"), String::from_str(&env, "B")],
            &vec![&env, i128::MAX, 1i128],
            &2_000u64,
            &3_600u64,
        ),
        Err(Ok(Error::AmountOverflow))
    );

    let id = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    // Refund before funding rejected.
    assert_eq!(client.try_refund(&id), Err(Ok(Error::NotFunded)));
    client.deposit(&id);
    // Milestone index out of range rejected.
    assert_eq!(
        client.try_release(&id, &9),
        Err(Ok(Error::MilestoneIndexOutOfRange))
    );
    // Double refund rejected; release after refund rejected.
    env.ledger().set_timestamp(2_001);
    assert_eq!(client.refund(&id), 1_000);
    assert_eq!(client.try_refund(&id), Err(Ok(Error::AlreadyRefunded)));
    assert_eq!(client.try_release(&id, &0), Err(Ok(Error::NotFunded)));
    assert_eq!(client.locked(&id), 0);
}

#[test]
fn multiple_escrows_are_isolated() {
    let (env, client, client_addr, freelancer, token_id) = setup();
    let a = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    let b = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    assert_eq!((a, b), (0, 1));
    assert_eq!(client.escrow_count(), 2);
    client.deposit(&a);
    client.deposit(&b);
    deliver(&env, &client, a, 0);
    client.release(&a, &0);
    deliver(&env, &client, a, 1);
    client.release(&a, &1);
    assert_eq!(client.locked(&a), 0);
    assert_eq!(client.locked(&b), 1_000);
    let token_client = token::Client::new(&env, &token_id);
    assert_eq!(token_client.balance(&freelancer), 1_000);
    assert_eq!(token_client.balance(&client_addr), 8_000);
}

#[test]
fn extend_deadline_moves_refund_window() {
    let (env, client, client_addr, freelancer, token_id) = setup();
    let id = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    client.deposit(&id);
    // Earlier or equal deadline rejected (freelancer protection).
    assert_eq!(
        client.try_extend_deadline(&id, &1_500u64),
        Err(Ok(Error::InvalidDeadline))
    );
    assert_eq!(
        client.try_extend_deadline(&id, &2_000u64),
        Err(Ok(Error::InvalidDeadline))
    );
    // Both parties agree: deadline 2_000 -> 5_000.
    assert_eq!(client.extend_deadline(&id, &5_000u64), 5_000);
    assert_eq!(client.get_escrow(&id).deadline, 5_000);
    // Past the old deadline, refund is still blocked.
    env.ledger().set_timestamp(2_001);
    assert_eq!(client.try_refund(&id), Err(Ok(Error::DeadlineNotReached)));
    // Release still works inside the extended window.
    deliver(&env, &client, id, 0);
    client.release(&id, &0);
    // Past the new deadline, remainder refunds.
    env.ledger().set_timestamp(5_001);
    assert_eq!(client.refund(&id), 700);
    // A closed escrow cannot be extended/reopened.
    assert_eq!(
        client.try_extend_deadline(&id, &9_000u64),
        Err(Ok(Error::AlreadyRefunded))
    );
}

#[test]
fn delivery_proof_guards() {
    let (env, client, client_addr, freelancer, token_id) = setup();
    let id = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    // Delivery before funding rejected.
    assert_eq!(
        client.try_submit_delivery(&id, &0, &String::from_str(&env, "sha256:x")),
        Err(Ok(Error::NotFunded))
    );
    client.deposit(&id);
    // Empty proof rejected; out-of-range rejected.
    assert_eq!(
        client.try_submit_delivery(&id, &0, &String::from_str(&env, "")),
        Err(Ok(Error::InvalidDeliveryHash))
    );
    assert_eq!(
        client.try_submit_delivery(&id, &9, &String::from_str(&env, "sha256:x")),
        Err(Ok(Error::MilestoneIndexOutOfRange))
    );
    deliver(&env, &client, id, 0);
    let m = client.get_escrow(&id).milestones.get(0).unwrap();
    assert!(m.delivered);
    assert_eq!(m.delivered_at, 1_000);
    // Second proof for same milestone rejected (proof is immutable).
    assert_eq!(
        client.try_submit_delivery(&id, &0, &String::from_str(&env, "sha256:y")),
        Err(Ok(Error::AlreadyDelivered))
    );
    client.release(&id, &0);
    // Proof after release rejected.
    assert_eq!(
        client.try_submit_delivery(&id, &0, &String::from_str(&env, "sha256:z")),
        Err(Ok(Error::MilestoneAlreadyReleased))
    );
}

#[test]
fn auto_release_claim_after_review_window() {
    let (env, client, client_addr, freelancer, token_id) = setup();
    // Review window below the 1-hour floor is rejected.
    assert_eq!(
        client.try_create(
            &client_addr,
            &freelancer,
            &token_id,
            &vec![&env, String::from_str(&env, "X")],
            &vec![&env, 1i128],
            &2_000u64,
            &60u64,
        ),
        Err(Ok(Error::InvalidReviewWindow))
    );

    let id = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    client.deposit(&id);
    // Claim without delivery proof is rejected.
    assert_eq!(client.try_claim(&id, &0), Err(Ok(Error::DeliveryNotSubmitted)));
    deliver(&env, &client, id, 0); // delivered_at = 1_000, window 3_600
    // Inside the review window the client still owns the decision.
    assert_eq!(
        client.try_claim(&id, &0),
        Err(Ok(Error::ReviewWindowNotElapsed))
    );
    env.ledger().set_timestamp(4_599);
    assert_eq!(
        client.try_claim(&id, &0),
        Err(Ok(Error::ReviewWindowNotElapsed))
    );
    // Window elapsed, client silent: freelancer claims directly.
    env.ledger().set_timestamp(4_600);
    assert_eq!(client.claim(&id, &0), 300);
    let token_client = token::Client::new(&env, &token_id);
    assert_eq!(token_client.balance(&freelancer), 300);
    // Double claim rejected.
    assert_eq!(
        client.try_claim(&id, &0),
        Err(Ok(Error::MilestoneAlreadyReleased))
    );
}

#[test]
fn refund_reserves_claimable_delivered_milestone() {
    let (env, client, client_addr, freelancer, token_id) = setup();
    let id = create_default(&env, &client, &client_addr, &freelancer, &token_id);
    client.deposit(&id);
    deliver(&env, &client, id, 0); // 300 delivered at 1_000, claimable 4_600
    // Past both deadline (2_000) and review window: a refund must not claw
    // back the delivered milestone, only the undelivered 700 returns.
    env.ledger().set_timestamp(4_600);
    assert_eq!(client.refund(&id), 700);
    assert_eq!(client.locked(&id), 300); // reserve still locked for claim
    assert_eq!(client.claim(&id, &0), 300);
    assert_eq!(client.locked(&id), 0);
    let token_client = token::Client::new(&env, &token_id);
    assert_eq!(token_client.balance(&client_addr), 9_700);
    assert_eq!(token_client.balance(&freelancer), 300);
}
