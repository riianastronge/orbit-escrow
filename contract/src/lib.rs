//! OrbitEscrow — milestone escrow for freelancers on Stellar (Soroban).
//!
//! A client locks XLM (or any Stellar token) into the contract split across
//! milestones. Each milestone is released to the freelancer only when the
//! client approves it. If a milestone is not released before its deadline,
//! the client can refund the still-locked remainder. No custodian, no seed
//! phrases held by a platform: the contract is the escrow agent.

#![no_std]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, Env,
    String, Vec,
};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    EscrowNotFound = 1,
    InvalidMilestones = 2,
    AlreadyFunded = 3,
    NotFunded = 4,
    MilestoneAlreadyReleased = 5,
    MilestoneIndexOutOfRange = 6,
    DeadlineNotReached = 7,
    AlreadyRefunded = 8,
    InvalidDeadline = 9,
    SameParty = 10,
    AmountOverflow = 11,
    DeliveryNotSubmitted = 12,
    AlreadyDelivered = 13,
    InvalidDeliveryHash = 14,
    InvalidReviewWindow = 15,
    ReviewWindowNotElapsed = 16,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Milestone {
    pub title: String,
    pub amount: i128,
    pub released: bool,
    /// Freelancer anchored a delivery proof (hash/URI of the work) on-chain.
    pub delivered: bool,
    pub delivery_hash: String,
    pub delivered_at: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Escrow {
    pub client: Address,
    pub freelancer: Address,
    pub token: Address,
    pub milestones: Vec<Milestone>,
    pub total: i128,
    pub released_total: i128,
    pub funded: bool,
    pub refunded: bool,
    /// Unix timestamp after which unreleased funds can be refunded.
    pub deadline: u64,
    /// Seconds after a delivery proof during which the client may approve
    /// or mutually cancel; after it, the freelancer can claim payment
    /// directly (anti-ghosting auto-release).
    pub review_window: u64,
    /// Funds reserved at refund time for delivered milestones whose review
    /// window had already elapsed: still claimable by the freelancer even
    /// after the rest was refunded, so a late refund cannot claw back pay
    /// for work already delivered and left unreviewed.
    pub claim_reserve: i128,
}


/// Typed contract events (one per state change) for indexers/UIs.
#[contractevent(topics = ["created"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Created {
    #[topic]
    pub id: u64,
    pub total: i128,
}

#[contractevent(topics = ["funded"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Funded {
    #[topic]
    pub id: u64,
    pub total: i128,
}

#[contractevent(topics = ["released"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Released {
    #[topic]
    pub id: u64,
    #[topic]
    pub milestone_index: u32,
    pub amount: i128,
}

#[contractevent(topics = ["refunded"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Refunded {
    #[topic]
    pub id: u64,
    pub remaining: i128,
}

#[contractevent(topics = ["cancelled"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cancelled {
    #[topic]
    pub id: u64,
    pub remaining: i128,
}

#[contractevent(topics = ["delivered"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Delivered {
    #[topic]
    pub id: u64,
    #[topic]
    pub milestone_index: u32,
    pub delivery_hash: String,
}

#[contractevent(topics = ["claimed"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Claimed {
    #[topic]
    pub id: u64,
    #[topic]
    pub milestone_index: u32,
    pub amount: i128,
}

#[contractevent(topics = ["extended"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Extended {
    #[topic]
    pub id: u64,
    pub new_deadline: u64,
}

#[contracttype]
pub enum DataKey {
    Escrow(u64),
    NextId,
}

#[contract]
pub struct OrbitEscrow;

#[contractimpl]
impl OrbitEscrow {
    /// Create a new escrow. Returns the escrow id.
    /// `amounts` and `titles` must have the same non-zero length.
    pub fn create(
        env: Env,
        client: Address,
        freelancer: Address,
        token: Address,
        titles: Vec<String>,
        amounts: Vec<i128>,
        deadline: u64,
        review_window: u64,
    ) -> Result<u64, Error> {
        client.require_auth();
        if client == freelancer {
            return Err(Error::SameParty);
        }
        if titles.is_empty() || titles.len() != amounts.len() {
            return Err(Error::InvalidMilestones);
        }
        if deadline <= env.ledger().timestamp() {
            return Err(Error::InvalidDeadline);
        }
        // Review window: at least 1 hour (client gets a real chance to
        // review), at most 90 days (freelancer is never locked out longer).
        if review_window < 3_600 || review_window > 90 * 86_400 {
            return Err(Error::InvalidReviewWindow);
        }
        let mut milestones = Vec::new(&env);
        let mut total: i128 = 0;
        for i in 0..titles.len() {
            let amount = amounts.get(i).unwrap();
            if amount <= 0 {
                return Err(Error::InvalidMilestones);
            }
            total = total.checked_add(amount).ok_or(Error::AmountOverflow)?;
            milestones.push_back(Milestone {
                title: titles.get(i).unwrap(),
                amount,
                released: false,
                delivered: false,
                delivery_hash: String::from_str(&env, ""),
                delivered_at: 0,
            });
        }
        let id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::NextId)
            .unwrap_or(0);
        let escrow = Escrow {
            client,
            freelancer,
            token,
            milestones,
            total,
            released_total: 0,
            funded: false,
            refunded: false,
            deadline,
            review_window,
            claim_reserve: 0,
        };
        env.storage().instance().set(&DataKey::Escrow(id), &escrow);
        env.storage().instance().set(&DataKey::NextId, &(id + 1));
        env.storage().instance().extend_ttl(518_400, 1_036_800);
        Created { id, total }.publish(&env);
        Ok(id)
    }

    /// Client deposits the full escrow total into the contract.
    pub fn deposit(env: Env, id: u64) -> Result<(), Error> {
        let mut escrow = Self::load(&env, id)?;
        escrow.client.require_auth();
        if escrow.refunded {
            return Err(Error::AlreadyRefunded);
        }
        if escrow.funded {
            return Err(Error::AlreadyFunded);
        }
        let token_client = token::Client::new(&env, &escrow.token);
        token_client.transfer(
            &escrow.client,
            &env.current_contract_address(),
            &escrow.total,
        );
        escrow.funded = true;
        Self::save(&env, id, &escrow);
        Funded {
            id,
            total: escrow.total,
        }
        .publish(&env);
        Ok(())
    }

    /// Freelancer anchors a delivery proof for a milestone: a hash or URI
    /// of the delivered work (e.g. sha256 of the files, IPFS CID, commit).
    /// This is the on-chain receipt that work was handed over, timestamped
    /// by the ledger — the client cannot later claim "never delivered",
    /// and the freelancer cannot claim payment for work never submitted.
    /// Release requires this proof first.
    pub fn submit_delivery(
        env: Env,
        id: u64,
        milestone_index: u32,
        delivery_hash: String,
    ) -> Result<(), Error> {
        let mut escrow = Self::load(&env, id)?;
        escrow.freelancer.require_auth();
        if !escrow.funded || escrow.refunded {
            return Err(Error::NotFunded);
        }
        if delivery_hash.is_empty() || delivery_hash.len() > 128 {
            return Err(Error::InvalidDeliveryHash);
        }
        let mut milestone = escrow
            .milestones
            .get(milestone_index)
            .ok_or(Error::MilestoneIndexOutOfRange)?;
        if milestone.released {
            return Err(Error::MilestoneAlreadyReleased);
        }
        if milestone.delivered {
            return Err(Error::AlreadyDelivered);
        }
        milestone.delivered = true;
        milestone.delivery_hash = delivery_hash.clone();
        milestone.delivered_at = env.ledger().timestamp();
        escrow.milestones.set(milestone_index, milestone);
        Self::save(&env, id, &escrow);
        Delivered {
            id,
            milestone_index,
            delivery_hash,
        }
        .publish(&env);
        Ok(())
    }

    /// Client approves and releases one milestone to the freelancer.
    /// The milestone must carry a delivery proof first (submit_delivery).
    pub fn release(env: Env, id: u64, milestone_index: u32) -> Result<(), Error> {
        let mut escrow = Self::load(&env, id)?;
        escrow.client.require_auth();
        if !escrow.funded || escrow.refunded {
            return Err(Error::NotFunded);
        }
        let mut milestone = escrow
            .milestones
            .get(milestone_index)
            .ok_or(Error::MilestoneIndexOutOfRange)?;
        if milestone.released {
            return Err(Error::MilestoneAlreadyReleased);
        }
        if !milestone.delivered {
            return Err(Error::DeliveryNotSubmitted);
        }
        milestone.released = true;
        escrow.milestones.set(milestone_index, milestone.clone());
        escrow.released_total = escrow
            .released_total
            .checked_add(milestone.amount)
            .ok_or(Error::AmountOverflow)?;
        let token_client = token::Client::new(&env, &escrow.token);
        token_client.transfer(
            &env.current_contract_address(),
            &escrow.freelancer,
            &milestone.amount,
        );
        Self::save(&env, id, &escrow);
        Released {
            id,
            milestone_index,
            amount: milestone.amount,
        }
        .publish(&env);
        Ok(())
    }

    /// Anti-ghosting auto-release: once a milestone's delivery proof is
    /// older than the review window and the client has neither approved
    /// (release) nor mutually cancelled, the freelancer claims payment
    /// directly. The client keeps the full window to review; silence after
    /// it cannot turn delivered work into free work. Also works after a
    /// refund, but only against the reserve set aside at refund time.
    pub fn claim(env: Env, id: u64, milestone_index: u32) -> Result<i128, Error> {
        let mut escrow = Self::load(&env, id)?;
        escrow.freelancer.require_auth();
        if !escrow.funded {
            return Err(Error::NotFunded);
        }
        let mut milestone = escrow
            .milestones
            .get(milestone_index)
            .ok_or(Error::MilestoneIndexOutOfRange)?;
        if milestone.released {
            return Err(Error::MilestoneAlreadyReleased);
        }
        if !milestone.delivered {
            return Err(Error::DeliveryNotSubmitted);
        }
        let claimable_at = milestone
            .delivered_at
            .checked_add(escrow.review_window)
            .ok_or(Error::InvalidReviewWindow)?;
        if env.ledger().timestamp() < claimable_at {
            return Err(Error::ReviewWindowNotElapsed);
        }
        if escrow.refunded {
            if milestone.amount > escrow.claim_reserve {
                return Err(Error::AlreadyRefunded);
            }
            escrow.claim_reserve -= milestone.amount;
        }
        milestone.released = true;
        escrow.milestones.set(milestone_index, milestone.clone());
        escrow.released_total = escrow
            .released_total
            .checked_add(milestone.amount)
            .ok_or(Error::AmountOverflow)?;
        let token_client = token::Client::new(&env, &escrow.token);
        token_client.transfer(
            &env.current_contract_address(),
            &escrow.freelancer,
            &milestone.amount,
        );
        Self::save(&env, id, &escrow);
        Claimed {
            id,
            milestone_index,
            amount: milestone.amount,
        }
        .publish(&env);
        Ok(milestone.amount)
    }

    /// Sum of delivered, unreleased milestones whose review window elapsed.
    fn claimable(escrow: &Escrow, now: u64) -> i128 {
        let mut sum: i128 = 0;
        for m in escrow.milestones.iter() {
            if m.delivered
                && !m.released
                && m.delivered_at
                    .checked_add(escrow.review_window)
                    .map(|t| now >= t)
                    .unwrap_or(false)
            {
                sum += m.amount;
            }
        }
        sum
    }

    /// After the deadline, client refunds whatever is still locked.
    pub fn refund(env: Env, id: u64) -> Result<i128, Error> {
        let mut escrow = Self::load(&env, id)?;
        escrow.client.require_auth();
        if !escrow.funded {
            return Err(Error::NotFunded);
        }
        if escrow.refunded {
            return Err(Error::AlreadyRefunded);
        }
        if env.ledger().timestamp() < escrow.deadline {
            return Err(Error::DeadlineNotReached);
        }
        // Delivered milestones whose review window already elapsed are the
        // freelancer's money, not refundable: reserve them for claim().
        let reserve = Self::claimable(&escrow, env.ledger().timestamp());
        let remaining = escrow.total - escrow.released_total - reserve;
        escrow.claim_reserve = reserve;
        escrow.refunded = true;
        if remaining > 0 {
            let token_client = token::Client::new(&env, &escrow.token);
            token_client.transfer(
                &env.current_contract_address(),
                &escrow.client,
                &remaining,
            );
        }
        Self::save(&env, id, &escrow);
        Refunded { id, remaining }.publish(&env);
        Ok(remaining)
    }

    /// Mutual cancel: both parties authorize, unreleased remainder returns
    /// to the client immediately (no waiting for the deadline). This is the
    /// dispute window — if the job falls through, neither side is stuck
    /// until the refund deadline. Also closes an unfunded escrow.
    pub fn cancel(env: Env, id: u64) -> Result<i128, Error> {
        let mut escrow = Self::load(&env, id)?;
        escrow.client.require_auth();
        escrow.freelancer.require_auth();
        if escrow.refunded {
            return Err(Error::AlreadyRefunded);
        }
        let remaining = if escrow.funded {
            escrow.total - escrow.released_total
        } else {
            0
        };
        escrow.refunded = true;
        if remaining > 0 {
            let token_client = token::Client::new(&env, &escrow.token);
            token_client.transfer(
                &env.current_contract_address(),
                &escrow.client,
                &remaining,
            );
        }
        Self::save(&env, id, &escrow);
        Cancelled { id, remaining }.publish(&env);
        Ok(remaining)
    }

    /// Extend the refund deadline. Real projects slip: if both parties
    /// agree on more time, the deadline moves later instead of forcing a
    /// refund-and-recreate race. The new deadline must be later than the
    /// current one (never earlier — the freelancer's protection) and in
    /// the future; a refunded/cancelled escrow cannot be reopened.
    pub fn extend_deadline(env: Env, id: u64, new_deadline: u64) -> Result<u64, Error> {
        let mut escrow = Self::load(&env, id)?;
        escrow.client.require_auth();
        escrow.freelancer.require_auth();
        if escrow.refunded {
            return Err(Error::AlreadyRefunded);
        }
        if new_deadline <= escrow.deadline || new_deadline <= env.ledger().timestamp() {
            return Err(Error::InvalidDeadline);
        }
        escrow.deadline = new_deadline;
        Self::save(&env, id, &escrow);
        Extended { id, new_deadline }.publish(&env);
        Ok(new_deadline)
    }

    /// Amount still locked in the contract for this escrow (0 once
    /// refunded/cancelled or before funding).
    pub fn locked(env: Env, id: u64) -> Result<i128, Error> {
        let escrow = Self::load(&env, id)?;
        if !escrow.funded {
            return Ok(0);
        }
        if escrow.refunded {
            return Ok(escrow.claim_reserve);
        }
        Ok(escrow.total - escrow.released_total)
    }

    pub fn get_escrow(env: Env, id: u64) -> Result<Escrow, Error> {
        Self::load(&env, id)
    }

    pub fn escrow_count(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::NextId)
            .unwrap_or(0)
    }

    fn load(env: &Env, id: u64) -> Result<Escrow, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Escrow(id))
            .ok_or(Error::EscrowNotFound)
    }

    fn save(env: &Env, id: u64, escrow: &Escrow) {
        env.storage().instance().set(&DataKey::Escrow(id), escrow);
        // Keep escrow state alive well past any realistic deadline:
        // bump instance TTL to ~60 days whenever it drops below ~30 days
        // (17,280 ledgers/day at ~5s/ledger). Without this, a long
        // escrow could be archived before its refund deadline.
        env.storage().instance().extend_ttl(518_400, 1_036_800);
    }
}

#[cfg(test)]
mod test;
