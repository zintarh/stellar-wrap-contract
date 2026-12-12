//! # Stellar Wrap Registry
//!
//! commitments on-chain. Each wrap binds a user address, a period
//! (represented as a `u64` in `YYYYMM` format), an archetype label, and a SHA-256
//! data hash into an immutable record.
//!
//! ### Period Format Contract
//! - **Type**: Unsigned 64-bit integer (`u64`).
//! - **Canonical Format**: `YYYYMM` (e.g. `202512` for December 2025).
//! - **Validation**: Enforced on-chain to have year between `2024` and `2100`, and month between `01` and `12`.
//! - **Non-Monthly Periods**: Not natively supported by the validation rules. Integrations must map non-monthly periods (weekly, daily, quarterly) to a valid `YYYYMM` value.
//! - **Production Use**: Although `u64::MAX` is representable and serializable, it is not a valid period: its implied year is outside the permitted range, so minting rejects it with `ContractError::InvalidPeriod`. Extreme `u64` values must not be used as production periods.
//!
//! ## Security
//!
//! Minting requires an Ed25519 signature from the configured admin key
//! over the full payload (contract ID, user, period, archetype, data hash).
//! This prevents unauthorized wraps even if the caller contract is
//! compromised. The admin address controls the public-key rotation.

#![no_std]
#![allow(clippy::too_many_arguments)]

extern crate alloc;

#[cfg(any(test, feature = "testutils"))]
extern crate std;

use soroban_sdk::{contract, contractimpl, Address, Bytes, BytesN, Env, String, Symbol, Vec};

// Embedded in the WASM `contractmetav0` section. `GIT_SHA` and `BUILD_PROFILE`
// are injected by build.rs.
soroban_sdk::contractmeta!(key = "source_repo", val = "github:zintarh/stellar-wrap-contract");
soroban_sdk::contractmeta!(key = "commit", val = env!("GIT_SHA"));
soroban_sdk::contractmeta!(key = "build_profile", val = env!("BUILD_PROFILE"));

mod admin;
mod alias;
mod bridge;
mod burn;
mod constants;
mod errors;
#[cfg(test)]
mod error_messages;
mod events;
mod governance;
pub mod guard;
mod merkle;
mod mint;
mod optout;
mod oracle;
mod queries;
mod remove_wrap;
mod revoke;
pub mod signature;
mod stake;
mod storage_accounting;
mod storage_types;
mod timelock;
mod token;
mod transfer;
mod ttl;
mod wrap_record_helpers;

pub use errors::ContractError;
pub use guard::{ensure, require_some};
pub use mint::{validate_period, CURRENT_PAYLOAD_VERSION, MAX_PERIOD_YEAR, MIN_PERIOD_YEAR};
pub use oracle::DataHashOracle;
pub use storage_types::{
    AdminProposal, BatchWrapItem, ContractHealth, DataKey, InboundBridgeRecord, InvariantReport,
    OutboundBridgeRequest, ProposalStatus, StakeConfig, StakeRecord, TimelockAction,
    TimelockOperation, TransferFeeConfig, WrapLifecycleFSM, WrapRecord, WrapState, WrapSummary,
    WrapView,
};
pub use token::TokenInterface;

const MAX_WRAP_DESCRIPTION_LEN: u32 = 256;
const MAX_WRAP_IMAGE_URL_LEN: u32 = 2048;

#[contract]
pub struct StellarWrapContract;

#[contractimpl]
#[allow(clippy::too_many_arguments)]
impl StellarWrapContract {
    /// Initializes the contract with the controlling admin address and the
    /// Ed25519 public key used to verify mint signatures.
    ///
    /// Stores `admin`, `admin_pubkey`, and storage schema version `1`, and
    /// emits an `("v1", "admin", "init")` event carrying `admin`. This
    /// entrypoint does not require authorization and can be called only once.
    ///
    /// # Panics
    /// - [`ContractError::AlreadyInitialized`] if the contract was already
    ///   initialized.
    /// - [`ContractError::InvalidAdminPubKey`] if `admin_pubkey` is the
    ///   all-zero key.
    ///
    /// # Examples
    ///
    /// ```
    /// use soroban_sdk::{testutils::Address as _, Address, BytesN, Env};
    /// use stellar_wrap_contract::StellarWrapContract;
    ///
    /// let env = Env::default();
    /// let admin = Address::generate(&env);
    /// // Any non-zero key. The all-zero public key is rejected.
    /// let admin_pubkey = BytesN::from_array(&env, &[1u8; 32]);
    ///
    /// StellarWrapContract::initialize(env.clone(), admin.clone(), admin_pubkey.clone());
    ///
    /// assert_eq!(StellarWrapContract::get_admin(env.clone()), Some(admin));
    /// assert_eq!(
    ///     StellarWrapContract::get_admin_pubkey(env),
    ///     Some(admin_pubkey)
    /// );
    /// ```
    pub fn initialize(e: Env, admin: Address, admin_pubkey: BytesN<32>) {
        // Reject the all-zero key explicitly at the public boundary. Any other
        // 32-byte value is accepted; on-chain Ed25519 verification enforces
        // point validity at signature-check time.
        if admin_pubkey.to_array() == [0u8; 32] {
            soroban_sdk::panic_with_error!(&e, ContractError::InvalidAdminPubKey);
        }
        admin::initialize(e, admin, admin_pubkey);
    }

    pub fn update_admin(e: Env, new_admin: Address) {
        admin::update_admin(e, new_admin);
    }

    /// Configures the token-denominated fee charged by `transfer_wrap`.
    ///
    /// Only the current admin may update the configuration. An amount of zero
    /// enables fee-free transfers without removing the configured token and
    /// recipient.
    pub fn set_transfer_fee(e: Env, token: Address, recipient: Address, amount: i128) {
        admin::set_transfer_fee(e, token, recipient, amount);
    }

    /// Admin-only: remove the configured transfer fee, returning the contract
    /// to the unconfigured state where transfers are free by default.
    pub fn clear_transfer_fee(e: Env) {
        admin::clear_transfer_fee(e);
    }

    pub fn update_admin_pubkey(e: Env, new_pubkey: BytesN<32>) {
        admin::update_admin_pubkey(e, new_pubkey);
    }

    pub fn pause(e: Env) {
        admin::set_pause(e, true);
    }

    pub fn unpause(e: Env) {
        admin::set_pause(e, false);
    }

    pub fn is_paused(e: Env) -> bool {
        admin::is_paused(&e)
    }

    /// Records that the storage migration `version` has been applied.
    /// Admin-only, and each version can only be applied once.
    pub fn migrate(e: Env, version: u32) {
        admin::migrate(e, version);
    }

    pub fn migration_version(e: Env) -> u32 {
        admin::migration_version(&e)
    }

    pub fn upgrade(e: Env, new_wasm_hash: BytesN<32>) {
        admin::upgrade(e, new_wasm_hash);
    }

    pub fn propose_admin(e: Env, new_admin: Address) {
        admin::propose_admin(e, new_admin);
    }

    pub fn accept_admin(e: Env) {
        admin::accept_admin(e);
    }

    pub fn cancel_proposed_admin(e: Env) {
        admin::cancel_proposed_admin(e);
    }

    pub fn get_pending_admin(e: Env) -> Option<Address> {
        admin::get_pending_admin(e)
    }

    pub fn set_name(e: Env, name: String) {
        admin::set_name(e, name);
    }

    pub fn set_symbol(e: Env, symbol: String) {
        admin::set_symbol(e, symbol);
    }

    /// Records an immutable wrap binding `user`, `period`, `archetype`, and `data_hash`.
    ///
    /// `user` must authorize the call. The configured admin key must sign the
    /// canonical payload (contract ID, user, period, archetype, data hash, and
    /// payload version).
    ///
    /// # Errors
    /// - [`ContractError::Paused`] if the contract is paused.
    /// - [`ContractError::InvalidPeriod`] if `period` is not a valid `YYYYMM`
    ///   value (year 2024-2100, month 01-12).
    /// - [`ContractError::InvalidSignature`] if `payload_version` is not the
    ///   current version, or the admin signature does not verify.
    /// - [`ContractError::SignatureExpired`] if the current ledger timestamp
    ///   is past `valid_until`.
    /// - [`ContractError::NotInitialized`] if the admin public key has not been set.
    /// - [`ContractError::UserOptedOut`] if `user` has opted out of wraps.
    /// - [`ContractError::WrapAlreadyExists`] if a wrap already exists for
    ///   `(user, period)`.
    /// - [`ContractError::ArithmeticOverflow`] if a wrap counter or the accounted
    ///   storage-byte counter would overflow.
    /// - [`ContractError::StorageInvariantViolation`] if `user` already has wraps
    ///   but is missing the `WrapPeriods` index.
    pub fn mint_wrap(
        e: Env,
        user: Address,
        period: u64,
        archetype: Symbol,
        data_hash: BytesN<32>,
        payload_version: u32,
        valid_until: u64,
        signature: BytesN<64>,
    ) {
        mint::mint_wrap(
            e,
            user,
            period,
            archetype,
            data_hash,
            payload_version,
            valid_until,
            signature,
        );
    }

    pub fn mint_wrap_batch(
        e: Env,
        items: soroban_sdk::Vec<storage_types::BatchWrapItem>,
        aggregated_signature: Option<BytesN<64>>,
    ) {
        mint::mint_wrap_batch(e, items, aggregated_signature);
    }
    /// Updates the optional display metadata for an existing wrap.
    ///
    /// Only the wrap owner (`user`) may update the metadata. Both fields are
    /// optional: pass `None` to clear, or `Some(...)` to set. The description
    /// is limited to 256 bytes and the image URL to 2048 bytes.
    ///
    /// Emits a `set_wrap_metadata` event with the resulting metadata.
    pub fn set_wrap_metadata(
        e: Env,
        user: Address,
        period: u64,
        description: Option<String>,
        image_url: Option<String>,
    ) {
        wrap_record_helpers::set_wrap_metadata(e, user, period, description, image_url);
    }

    /// Transfers one wrap record and atomically charges the configured fee.
    ///
    /// The current owner (`from`) must authorize the invocation. The record is
    /// moved only if fee payment succeeds; any token-contract failure rolls the
    /// entire invocation back.
    pub fn transfer_wrap(e: Env, from: Address, to: Address, period: u64) {
        transfer::transfer_wrap(e, from, to, period);
    }

    /// Backfills the ownership-period index for records minted before transfer
    /// support was deployed. Admin-only and callable once per user.
    pub fn backfill_wrap_periods(e: Env, user: Address, periods: Vec<u64>) {
        transfer::backfill_wrap_periods(e, user, periods);
    }

    pub fn transition_wrap_state(e: Env, user: Address, period: u64, next_state: WrapState) {
        mint::transition_wrap_state(e, user, period, next_state);
    }

    /// Return the configured expiration duration (seconds) for unverified wraps.
    /// Defaults to 7 days when unset.
    pub fn expiration_duration(e: Env) -> u64 {
        mint::get_expiration_duration(&e)
    }

    /// Admin-only: set the expiration duration (seconds) for unverified wraps.
    pub fn set_expiration_duration(e: Env, duration: u64) {
        mint::set_expiration_duration(&e, duration);
    }

    /// Expire an unverified wrap whose deadline has passed. Callable by anyone.
    pub fn expire_wrap(e: Env, user: Address, period: u64) {
        mint::expire_wrap(e, user, period);
    }

    pub fn get_wrap(e: Env, user: Address, period: u64) -> Option<WrapRecord> {
        queries::get_wrap(e, user, period)
    }

    /// Returns a wrap record with ledger-derived expiration and lifetime data.
    pub fn get_wrap_v2(e: Env, user: Address, period: u64) -> Option<WrapView> {
        queries::get_wrap_v2(e, user, period)
    }

    /// Returns the mint timestamp for a known user-period.
    /// The timestamp reflects ledger time, not wall-clock time.
    /// Returns `None` if no mint has occurred for the given user-period.
    pub fn get_mint_timestamp(e: Env, user: Address, period: u64) -> Option<u64> {
        queries::get_mint_timestamp(e, user, period)
    }

    /// Returns the ledger timestamp of the user's most recent state change via
    /// a successful mint or revoke, or `None` if the user has never minted or
    /// had a wrap revoked. The value is monotonic (non-decreasing) per user.
    pub fn get_last_updated(e: Env, user: Address) -> Option<u64> {
        queries::get_last_updated(e, user)
    }

    /// Returns the number of wraps currently live on this contract.
    ///
    /// This counter is incremented by `mint_wrap`, `mint_wrap_batch`, and
    /// `bridge_wrap_in`, and decremented by `revoke_wrap` and `burn_wrap`.
    pub fn total_wrap_count(e: Env) -> u32 {
        queries::total_wrap_count(e)
    }

    /// Verifies that `data` matches the SHA-256 hash committed during minting for
    /// the given `(user, period)` pair.
    ///
    /// Fetches the [`WrapRecord`] stored at `DataKey::Wrap(user, period)` and
    /// computes `SHA-256(data)`. Returns `true` only when both conditions hold:
    ///
    /// 1. A wrap record exists for the `(user, period)` pair.
    /// 2. The computed hash equals `WrapRecord::data_hash`.
    ///
    /// This is a read-only, permissionless entrypoint. It never mutates state,
    /// never panics, and requires no authorization.
    ///
    /// # Parameters
    /// - `user`: The address whose wrap record is being checked.
    /// - `period`: The period (`YYYYMM` `u64`, e.g. `202401`) that identifies the record.
    /// - `data`: The raw byte payload to verify against the stored hash.
    ///
    /// # Returns
    /// - `true` — a wrap exists for `(user, period)` and `SHA-256(data)` matches
    ///   the stored `data_hash`.
    /// - `false` — either no wrap exists for `(user, period)`, or the hash of
    ///   `data` does not match the stored hash (tampered or wrong payload).
    ///
    /// # Examples
    ///
    /// ```
    /// // After minting a wrap whose data_hash = SHA-256(payload):
    /// assert!(client.verify_data(&user, &202401u64, &payload));
    ///
    /// // A tampered payload returns false:
    /// assert!(!client.verify_data(&user, &202401u64, &tampered_payload));
    ///
    /// // A non-existent user/period pair also returns false:
    /// assert!(!client.verify_data(&unknown_user, &202401u64, &payload));
    /// ```
    pub fn verify_data(e: Env, user: Address, period: u64, data: Bytes) -> bool {
        queries::verify_data(e, user, period, data)
    }

    /// Asks an external oracle contract whether `data_hash` is recognized.
    ///
    /// The oracle must expose `verify_data_hash(BytesN<32>) -> bool`.
    /// Oracle invocation and ABI errors propagate to the caller.
    pub fn verify_with_oracle(e: Env, oracle: Address, data_hash: BytesN<32>) -> bool {
        oracle::verify_data_hash(&e, &oracle, &data_hash)
    }

    pub fn get_latest_wrap(e: Env, user: Address) -> Option<WrapRecord> {
        queries::get_latest_wrap(e, user)
    }

    pub fn get_wraps(
        e: Env,
        user: Address,
        start: u32,
        limit: u32,
    ) -> soroban_sdk::Vec<WrapRecord> {
        queries::get_wraps(e, user, start, limit)
    }

    /// Returns paginated wrap views with ledger-derived expiration and lifetime data.
    pub fn get_wraps_v2(
        e: Env,
        user: Address,
        start: u32,
        limit: u32,
    ) -> soroban_sdk::Vec<WrapView> {
        queries::get_wraps_v2(e, user, start, limit)
    }

    /// Read-only check to verify the internal consistency of a user's wrap state.
    /// Returns an `InvariantReport` containing boolean flags for each invariant and observed values.
    pub fn check_user_invariants(e: Env, user: Address) -> InvariantReport {
        queries::check_user_invariants(e, user)
    }

    /// Returns every wrap record owned by `user` in a single call.
    ///
    /// This is a convenience wrapper around [`Self::get_wraps`] that fetches all
    /// records without pagination. It is intended for bounded queries of at most
    /// 200 records. For users with more wraps, prefer the paginated
    /// [`Self::get_wraps`] to stay within Soroban resource limits.
    ///
    /// **Note:** The 200-record bound is not yet enforced at runtime; this
    /// function currently still requests all records in one call.
    pub fn get_all_wraps_for_user(e: Env, user: Address) -> soroban_sdk::Vec<WrapRecord> {
        queries::get_all_wraps_for_user(e, user)
    }

    /// Returns an aggregate summary of a user's active wraps across all periods.
    ///
    /// Returns `None` if the user has no active wraps.
    ///
    /// The summary includes:
    /// - `total_wraps`: count of active wrap records
    /// - `periods`: all period IDs (YYYYMM) for active wraps
    /// - `archetypes`: unique archetype symbols across all active wraps
    /// - `first_period`: the earliest period with an active wrap
    /// - `latest_period`: the latest period with an active wrap
    pub fn get_wrap_summary(e: Env, user: Address) -> Option<WrapSummary> {
        queries::get_wrap_summary(e, user)
    }

    /// Extend the TTL (time-to-live) for all persistent storage entries belonging to a user.
    ///
    /// Soroban persistent storage entries expire after their TTL lapses. This function lets
    /// anyone renew a user's wrap records so they remain accessible indefinitely.
    ///
    /// # TTL Lifecycle
    ///
    /// All persistent storage entries (wraps, balance, latest-period marker) are stored with
    /// a TTL of ~1 year (17280 × 365 ledgers) at creation time.
    ///
    /// **Automatic renewal (metadata only):** When `mint_wrap` is called, the `WrapCount`
    /// and `LatestPeriod` metadata keys are automatically extended by another ~1 year.
    /// This keeps the user's balance-of and latest-wrap lookup alive for active users
    /// without any manual intervention.
    ///
    /// **Manual renewal (individual wraps):** Historical wrap records for specific
    /// `(user, period)` pairs are **not** automatically extended on new mints.
    /// Anyone can call this `extend_ttl` function to renew a specific wrap record.
    ///
    /// **Batch renewal (permissionless):** Because a user accumulates one wrap record
    /// per period, renewing N historical periods individually costs N transactions.
    /// [`Self::extend_ttl_batch`] renews a bounded set of a user's periods in a single
    /// call so a renewal bot can cover a user in one transaction.
    ///
    /// **Bulk renewal (admin):** The `renew_all_ttls` function allows the admin to
    /// extend the TTL of all metadata keys for a user. Full wrap-enumeration renewal
    /// requires period tracking (see Issue #90).
    ///
    /// **Expiry risk:** Without periodic renewal, the first wraps of an active multi-year
    /// user could expire after ~1 year, even though the user is still participating.
    /// Off-chain bots or the admin should call `extend_ttl` for historical periods
    /// of active users to prevent data loss.
    ///
    /// **No-op calls:** A call for a `(user, period)` pair with no stored record renews
    /// nothing, so it returns before touching the per-user metadata or the contract
    /// instance TTL; a permissionless caller cannot drive instance-rent writes with a
    /// call that accomplishes nothing else (Issue #678).
    ///
    /// # Parameters
    /// - `user`: The address whose storage entries will be extended.
    /// - `period`: The specific wrap period whose record TTL will be extended.
    ///
    /// # Security (Issue #124)
    /// This function is intentionally callable by anyone with no `require_auth`,
    /// so off-chain renewal bots can keep active users' data alive without
    /// needing a signing key. To stop that openness from being abused to keep
    /// logically-dead records around forever (defeating the expiry mechanism
    /// in #95), the individual wrap record's TTL is only extended while it is
    /// in a non-terminal `WrapState` (`Draft`, `Pending`, `Active`, `Bridged`).
    /// Wraps that have transitioned to `Cancelled`, `Expired`, or `Archived`
    /// are skipped so their ledger entries can be naturally archived instead
    /// of being kept alive indefinitely at no cost to the caller beyond the
    /// call's own resource fee.
    pub fn extend_ttl(e: Env, user: Address, period: u64) {
        ttl::extend_ttl(e, user, period);
    }

    /// Extend the TTL (time-to-live) for several of a user's wrap records in one call.
    ///
    /// This is the batch form of [`Self::extend_ttl`], intended for off-chain renewal
    /// bots. Keeping N historical periods alive individually costs N transactions,
    /// which is the "expiry risk" described in the TTL lifecycle; this entrypoint
    /// covers a user's history in a single transaction.
    ///
    /// # TTL Lifecycle
    ///
    /// Follows the lifecycle documented on [`Self::extend_ttl`]: persistent entries
    /// are stored with a ~1 year TTL, `mint_wrap` refreshes only the per-user metadata,
    /// and historical records must be renewed explicitly. Each matching record in the
    /// batch receives the same ~1 year window. The per-user metadata keys
    /// (`WrapCount`, `LatestPeriod`) and the contract instance TTL are renewed once per
    /// call rather than once per period.
    ///
    /// # Parameters
    /// - `user`: The address whose wrap record TTLs will be extended.
    /// - `periods`: The `YYYYMM` periods to renew, in any order. Periods with no stored
    ///   record are skipped, so one stale period does not fail the whole batch.
    ///
    /// # Errors
    /// - [`ContractError::BatchEmpty`] if `periods` is empty.
    /// - [`ContractError::BatchTooLarge`] if more than `MAX_BATCH_SIZE` periods are
    ///   supplied.
    ///
    /// # Security
    /// Permissionless like [`Self::extend_ttl`] — no `require_auth`, so renewal bots
    /// need no signing key. A batch that matches no records is a no-op and does not
    /// extend the instance TTL (Issue #678).
    pub fn extend_ttl_batch(e: Env, user: Address, periods: Vec<u64>) {
        ttl::extend_ttl_batch(e, user, periods);
    }

    /// Admin-only function to extend TTL for all metadata keys associated with a user.
    ///
    /// This extends the TTL (time-to-live) for `WrapCount` and `LatestPeriod` storage
    /// entries, keeping the user's balance and latest-period data alive. It also extends
    /// the contract instance TTL. Individual historical wrap records are **not** extended
    /// — full per-wrap renewal requires period enumeration, tracked as Issue #90.
    ///
    /// # Motivation
    ///
    /// Active users who mint new wraps periodically will have their metadata keys
    /// automatically renewed by `mint_wrap`. However, if there is a long gap between
    /// mints, the metadata keys could expire. This function lets the admin proactively
    /// renew a user's metadata without requiring a new mint.
    ///
    /// # Parameters
    /// - `user`: The address whose metadata storage TTLs will be extended.
    ///
    /// # Authorization
    /// Requires authorization from the **admin**.
    ///
    /// # Panics
    /// - [`ContractError::NotInitialized`] if the contract has not been initialized.
    pub fn renew_all_ttls(e: Env, user: Address) {
        ttl::renew_all_ttls(e, user);
    }

    /// Return the current admin address, or `None` if the contract is not yet initialized.
    pub fn get_admin(e: Env) -> Option<Address> {
        queries::get_admin(e)
    }

    /// Return the Ed25519 admin public key, or `None` before initialization.
    ///
    /// # Privacy / ops
    /// Exposes only the public verification key used for mint signatures. Useful
    /// for operators and clients to confirm key rotation without reading raw
    /// storage. Does not expose private key material.
    pub fn get_admin_pubkey(e: Env) -> Option<BytesN<32>> {
        queries::get_admin_pubkey(e)
    }

    /// Return the contract semantic version (`MAJOR.MINOR.PATCH`).
    ///
    /// Derived from `Cargo.toml` package version at compile time. Bump the
    /// version in `Cargo.toml` whenever a WASM upgrade changes the public
    /// interface or storage semantics so clients can detect the live contract revision.
    pub fn version(e: Env) -> String {
        queries::version(e)
    }

    /// Return whether a wrap exists for `(user, period)` without fetching the record.
    ///
    /// Prefer this over `Self::get_wrap` when only a boolean check is needed.
    pub fn has_wrap(e: Env, user: Address, period: u64) -> bool {
        queries::has_wrap(e, user, period)
    }

    pub fn get_transfer_fee(e: Env) -> Option<TransferFeeConfig> {
        queries::get_transfer_fee(e)
    }

    pub fn health(e: Env) -> ContractHealth {
        queries::health(e)
    }

    /// Set or update the caller's alias hash.
    ///
    /// Only the `user` themselves can call this — `require_auth` is enforced
    /// inside the alias module. The hash is stored as opaque 32-byte data so
    /// no raw personal information ever touches the chain.
    /// Does not require the contract to be initialized.
    pub fn set_alias_hash(e: Env, user: Address, alias_hash: BytesN<32>) {
        alias::set_alias_hash(e, user, alias_hash);
    }

    /// Return the alias hash for `user`, or `None` if one has not been set.
    pub fn get_alias_hash(e: Env, user: Address) -> Option<BytesN<32>> {
        alias::get_alias_hash(e, user)
    }

    /// Set the caller's opt-out flag, preventing any future wraps from being
    /// minted for them. Only the user themselves can call this.
    pub fn opt_out(e: Env, user: Address) {
        optout::opt_out(e, user);
    }

    /// Clear the caller's opt-out flag, allowing future wraps to be minted for
    /// them again. Only the user themselves can call this.
    pub fn opt_in(e: Env, user: Address) {
        optout::opt_in(e, user);
    }

    /// Returns `true` if the user has opted out of future mints.
    pub fn is_opted_out(e: Env, user: Address) -> bool {
        optout::is_opted_out(e, user)
    }

    /// Return the current contract version number.
    ///
    /// The version starts at `0` and is incremented automatically each time
    /// the admin calls `upgrade` to replace the contract WASM. This provides
    /// an on-chain audit trail of upgrade events.
    pub fn contract_version(e: Env) -> u32 {
        queries::contract_version(e)
    }

    /// Return the storage schema version.
    ///
    /// The schema version is set at contract initialization and indicates which
    /// storage layout/schema is active. It starts at `1` for the initial schema.
    /// Future upgrades that change the storage layout should increment this version
    /// as part of their migration logic (see `migrate`).
    pub fn schema_version(e: Env) -> u32 {
        queries::schema_version(e)
    }

    pub fn revoke_wrap(e: Env, user: Address, period: u64, reason_hash: BytesN<32>) {
        revoke::revoke_wrap(e, user, period, reason_hash);
    }

    pub fn burn_wrap(e: Env, user: Address, period: u64) {
        burn::burn_wrap(e, user, period);
    }

    /// Returns the total number of wraps that have been revoked globally.
    ///
    /// Note: This counter only tracks revocations (via `revoke_wrap`).
    /// It is unaffected by wrap burns (via `burn_wrap`).
    pub fn total_revoked(e: Env) -> u64 {
        queries::total_revoked(e)
    }

    /// Returns estimated current persistent storage bytes used by the contract.
    pub fn storage_bytes(e: Env) -> u64 {
        storage_accounting::get_storage_bytes(&e)
    }

    /// Returns the computed current fee according to the on-chain params.
    pub fn current_fee(e: Env) -> i128 {
        storage_accounting::compute_current_fee(&e)
    }

    /// Admin: set fee params.
    pub fn set_fee_params(e: Env, params: storage_types::FeeParams) {
        storage_accounting::set_fee_params(&e, params);
    }

    /// View: fee params
    pub fn fee_params(e: Env) -> storage_types::FeeParams {
        storage_accounting::get_fee_params(&e)
    }

    // ---------------------------------------------------------------------
    // Off-chain whitelisting (merkle)
    // ---------------------------------------------------------------------

    /// Admin: publish the merkle root of the off-chain whitelist.
    ///
    /// Only the 32-byte root is stored; the member list stays off-chain. See
    /// `docs/whitelist-merkle.md` for the leaf encoding and tree layout.
    pub fn set_whitelist_root(e: Env, root: BytesN<32>) {
        merkle::set_whitelist_root(e, root);
    }

    /// Admin: remove the whitelist root, disabling whitelist checks.
    pub fn clear_whitelist_root(e: Env) {
        merkle::clear_whitelist_root(e);
    }

    /// Return the published whitelist root, or `None` if none is set.
    pub fn get_whitelist_root(e: Env) -> Option<BytesN<32>> {
        merkle::get_whitelist_root(&e)
    }

    /// Return the whitelist leaf hash for `user`, so off-chain tooling can
    /// verify it builds identical leaves.
    pub fn whitelist_leaf(e: Env, user: Address) -> BytesN<32> {
        merkle::compute_whitelist_leaf(&e, &user)
    }

    /// Verify that `user` belongs to the published whitelist.
    ///
    /// `proof` is the list of sibling hashes ordered from the leaf's sibling up
    /// to the root. Returns `false` for a non-matching proof.
    ///
    /// # Panics
    /// - [`ContractError::MerkleRootNotSet`] if no root has been published.
    pub fn verify_whitelist(e: Env, user: Address, proof: soroban_sdk::Vec<BytesN<32>>) -> bool {
        merkle::verify_whitelist(e, user, proof)
    }

    // ---------------------------------------------------------------------
    // Timelock controller
    // ---------------------------------------------------------------------

    /// Admin: enable the timelock with `delay_seconds` (1 hour – 30 days).
    ///
    /// One-way switch. Afterwards, admin handover, key rotation, WASM upgrades
    /// and whitelist-root changes must go through `timelock_schedule` +
    /// `timelock_execute`. See `docs/timelock.md`.
    pub fn enable_timelock(e: Env, delay_seconds: u64) {
        timelock::enable(e, delay_seconds);
    }

    /// Return the configured timelock delay in seconds, or `None` if disabled.
    pub fn timelock_delay(e: Env) -> Option<u64> {
        timelock::delay(&e)
    }

    /// Admin: queue `action` for execution after the timelock delay.
    /// Returns the operation id.
    pub fn timelock_schedule(e: Env, action: TimelockAction) -> BytesN<32> {
        timelock::schedule(e, action)
    }

    /// Admin: apply a queued operation whose ETA has been reached.
    pub fn timelock_execute(e: Env, id: BytesN<32>) {
        timelock::execute(e, id);
    }

    /// Admin: discard a queued operation before it executes.
    pub fn timelock_cancel(e: Env, id: BytesN<32>) {
        timelock::cancel(e, id);
    }

    /// Permissionless: remove a timelock operation that has passed its grace period.
    pub fn timelock_sweep_expired(e: Env, id: BytesN<32>) {
        timelock::sweep_expired(e, id);
    }

    /// Return a queued operation by id, or `None` if it is not queued.
    pub fn timelock_operation(e: Env, id: BytesN<32>) -> Option<TimelockOperation> {
        timelock::get_operation(&e, id)
    }

    /// Return the ids of all queued operations.
    pub fn timelock_pending(e: Env) -> soroban_sdk::Vec<BytesN<32>> {
        timelock::pending_operations(&e)
    }

    /// Compute the deterministic operation id for `action` without scheduling
    /// it, so callers can pre-compute the id they will need to execute.
    pub fn timelock_operation_id(e: Env, action: TimelockAction) -> BytesN<32> {
        timelock::operation_id(&e, &action)
    }

    /// Admin: Set the sole bridge relayer address used to authorize bridge refunds.
    pub fn set_bridge_relayer(e: Env, relayer: Address) {
        bridge::set_bridge_relayer(&e, relayer);
    }

    /// Admin: Set the cross-chain token bridge relayers for a given chain.
    pub fn set_bridge_relayers(
        e: Env,
        chain_id: u32,
        relayers: soroban_sdk::Vec<BytesN<32>>,
        threshold: u32,
    ) {
        bridge::set_bridge_relayers(&e, chain_id, relayers, threshold);
    }

    /// Returns the configured cross-chain token bridge relayers for a given chain.
    pub fn get_bridge_relayers(e: Env, chain_id: u32) -> Option<storage_types::BridgeRelayerSet> {
        bridge::get_bridge_relayers(&e, chain_id)
    }

    /// Admin: Set enabled status for a destination/source cross-chain network chain ID.
    pub fn set_chain_status(e: Env, chain_id: u32, enabled: bool) {
        bridge::set_chain_status(&e, chain_id, enabled);
    }

    /// View: Check if a cross-chain network chain ID is enabled.
    pub fn is_chain_supported(e: Env, chain_id: u32) -> bool {
        bridge::is_chain_supported(&e, chain_id)
    }

    /// Initiate an outbound cross-chain wrap bridge transfer.
    pub fn bridge_wrap_out(
        e: Env,
        user: Address,
        destination_chain: u32,
        recipient_address: Bytes,
        period: u64,
    ) -> u64 {
        bridge::bridge_wrap_out(e, user, destination_chain, recipient_address, period)
    }

    /// Relayer-authorized refund for an outbound bridge request rejected by
    /// the destination chain. Restores the locked wrap to `Active`.
    pub fn bridge_wrap_refund(e: Env, outbound_nonce: u64) {
        bridge::bridge_wrap_refund(e, outbound_nonce);
    }

    /// Fulfill an inbound cross-chain wrap bridge transfer from external chain.
    #[allow(clippy::too_many_arguments)]
    pub fn bridge_wrap_in(
        e: Env,
        source_chain: u32,
        source_nonce: u64,
        recipient: Address,
        period: u64,
        archetype: Symbol,
        data_hash: BytesN<32>,
        signatures: soroban_sdk::Vec<BytesN<64>>,
    ) {
        bridge::bridge_wrap_in(
            e,
            source_chain,
            source_nonce,
            recipient,
            period,
            archetype,
            data_hash,
            signatures,
        );
    }

    /// View: Fetch an outbound bridge request record by nonce.
    pub fn get_outbound_bridge_request(e: Env, nonce: u64) -> Option<OutboundBridgeRequest> {
        bridge::get_outbound_bridge_request(&e, nonce)
    }

    /// View: Fetch an inbound bridge record by source chain and source nonce.
    pub fn get_inbound_bridge_record(
        e: Env,
        source_chain: u32,
        source_nonce: u64,
    ) -> Option<InboundBridgeRecord> {
        bridge::get_inbound_bridge_record(&e, source_chain, source_nonce)
    }

    /// View: Check if an inbound cross-chain nonce was already processed.
    pub fn is_inbound_nonce_processed(e: Env, source_chain: u32, source_nonce: u64) -> bool {
        bridge::is_inbound_nonce_processed(&e, source_chain, source_nonce)
    }

    /// View: Get current total outbound bridge nonce count.
    pub fn get_outbound_nonce(e: Env) -> u64 {
        bridge::get_outbound_nonce(&e)
    }

    /// DAO Governance: Create a proposal to update the contract admin.
    pub fn create_admin_proposal(
        e: Env,
        proposer: Address,
        proposed_admin: Address,
        duration_seconds: u64,
    ) -> u64 {
        governance::create_admin_proposal(e, proposer, proposed_admin, duration_seconds)
    }

    /// DAO Governance: Cast a vote on an active admin proposal.
    pub fn vote_admin_proposal(e: Env, voter: Address, proposal_id: u64, support: bool) {
        governance::vote_admin_proposal(e, voter, proposal_id, support);
    }

    /// DAO Governance: Execute a proposal after voting period has ended.
    pub fn execute_admin_proposal(e: Env, proposal_id: u64) {
        governance::execute_admin_proposal(e, proposal_id);
    }

    /// DAO Governance: Cancel an active proposal. Proposer or current admin can cancel.
    pub fn cancel_admin_proposal(e: Env, caller: Address, proposal_id: u64) {
        governance::cancel_admin_proposal(e, caller, proposal_id);
    }

    /// DAO Governance: Query proposal details by ID.
    pub fn get_admin_proposal(e: Env, proposal_id: u64) -> Option<AdminProposal> {
        governance::get_admin_proposal(&e, proposal_id)
    }

    /// DAO Governance: Query vote cast by a specific voter on a proposal.
    pub fn get_admin_proposal_vote(e: Env, proposal_id: u64, voter: Address) -> Option<bool> {
        governance::get_admin_proposal_vote(&e, proposal_id, voter)
    }

    /// DAO Governance: Query total proposal count.
    pub fn get_admin_proposal_count(e: Env) -> u64 {
        governance::get_admin_proposal_count(&e)
    }

    // ── Staking ──────────────────────────────────────────────────────────

    /// Stake tokens to earn wrap fee priority.
    ///
    /// The amount must be at least the configured `min_stake`. Staking more
    /// tokens increases the user's priority, which translates to a fee
    /// discount (in basis points) when minting wraps.
    ///
    /// # Authorization
    /// `user` must authorize the call.
    pub fn stake(e: Env, user: Address, amount: i128) {
        stake::stake(e, user, amount);
    }

    /// Initiate the unstaking process.
    ///
    /// After calling this, the user must wait for the cooldown period
    /// (configured in `StakeConfig`) before they can withdraw their stake
    /// via `withdraw_stake`.
    ///
    /// While unstaking is in progress, the user receives no fee priority.
    ///
    /// # Authorization
    /// `user` must authorize the call.
    pub fn unstake(e: Env, user: Address) {
        stake::unstake(e, user);
    }

    /// Complete the unstaking process and withdraw staked funds.
    ///
    /// Can only be called after the cooldown period has elapsed since
    /// `unstake` was called.
    ///
    /// # Authorization
    /// `user` must authorize the call.
    pub fn withdraw_stake(e: Env, user: Address) {
        stake::withdraw_stake(e, user);
    }

    /// Return the staking record for `user`, or `None` if they have not staked.
    pub fn get_stake(e: Env, user: Address) -> Option<StakeRecord> {
        stake::get_stake(&e, user)
    }

    /// Return the fee-discount priority (in basis points) for `user`.
    ///
    /// Returns 0 if the user has no active stake.
    pub fn get_stake_priority(e: Env, user: Address) -> u32 {
        stake::get_stake_priority(&e, user)
    }

    /// Return the total amount staked across all users.
    pub fn total_staked(e: Env) -> i128 {
        stake::get_total_staked(&e)
    }

    /// Admin: set the staking configuration.
    ///
    /// # Panics
    /// - If `min_stake == 0` or `cooldown_seconds == 0`
    /// - If `max_priority_bps > 10_000`
    pub fn set_stake_config(e: Env, config: StakeConfig) {
        stake::set_stake_config(&e, config);
    }

    /// Return the current staking configuration.
    pub fn get_stake_config(e: Env) -> StakeConfig {
        stake::get_stake_config(&e)
    }

    /// Return the discounted fee for `user`, taking their stake priority
    /// into account.
    ///
    /// Users with active stakes receive a percentage discount based on
    /// their priority score. Users without stakes see the raw fee.
    pub fn get_discounted_fee(e: Env, user: Address) -> i128 {
        stake::get_discounted_fee(&e, user)
    }
}

/// Token interface implementation — generated as contract functions via
/// `#[contractimpl]` so clients can call `name`, `symbol`, `decimals`,
/// and `balance_of` directly.
#[contractimpl]
impl token::TokenInterface for StellarWrapContract {
    /// Returns the display name stored for the wrap registry.
    ///
    /// If the administrator has not configured a name, this query returns
    /// `"Stellar Wrap Registry"` as the contract's default display name.
    fn name(e: Env) -> String {
        queries::name(e)
    }

    fn symbol(e: Env) -> String {
        queries::symbol(e)
    }

    fn decimals(e: Env) -> u32 {
        queries::decimals(e)
    }

    fn balance_of(e: Env, user: Address) -> i128 {
        queries::balance_of(e, user)
    }
}

#[cfg(test)]
mod admin_test;
#[cfg(test)]
mod balance_of_test;
#[cfg(test)]
mod batch_test;
#[cfg(test)]
mod bridge_test;
#[cfg(test)]
mod events_test;
#[cfg(test)]
mod expiration_test;
#[cfg(test)]
mod governance_exec_test;
#[cfg(test)]
mod governance_test;
#[cfg(test)]
mod invariants_test;
#[cfg(test)]
mod last_updated_test;
#[cfg(test)]
mod merkle_test;
#[cfg(test)]
mod oracle_test;
#[cfg(test)]
mod pause_coverage_test;
#[cfg(test)]
mod prop_test;
#[cfg(test)]
mod queries_test;
#[cfg(test)]
mod revoke_test;
#[cfg(test)]
mod security_test;
#[cfg(test)]
mod stake_test;
#[cfg(test)]
mod storage_invariants_test;
#[cfg(test)]
mod storage_cost_test;
#[cfg(test)]
mod test;
#[cfg(test)]
mod test_utils;
#[cfg(test)]
mod test_vectors;
#[cfg(test)]
mod timelock_cancel_test;
#[cfg(test)]
mod timelock_test;
#[cfg(test)]
mod transfer_test;
#[cfg(test)]
mod ttl_test;
#[cfg(test)]
mod ttl_events_test;
#[cfg(test)]
mod signature_expiry_test;

#[cfg(test)]
mod invalid_signature_test {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use soroban_sdk::testutils::Address as _;

    fn sign_payload(
        env: &Env,
        signer: &SigningKey,
        contract: &Address,
        user: &Address,
        period: u64,
        archetype: &Symbol,
        data_hash: &BytesN<32>,
        payload_version: u32,
        valid_until: u64,
    ) -> BytesN<64> {
        let payload = crate::signature::construct_mint_payload(
            env,
            contract,
            user,
            period,
            archetype,
            data_hash,
            payload_version,
            valid_until,
        );

        let len = payload.len() as usize;
        let mut out = std::vec![0u8; len];
        payload.copy_into_slice(&mut out);

        let signature = signer.sign(&out);
        BytesN::from_array(env, &signature.to_bytes())
    }

    #[test]
    fn test_invalid_signature_with_wrong_admin_pubkey() {
        let e = Env::default();
        e.mock_all_auths();

        let contract_id = e.register(StellarWrapContract, ());
        let client = StellarWrapContractClient::new(&e, &contract_id);

        let admin_a = Address::generate(&e);

        let signer_a = SigningKey::from_bytes(&[0u8; 32]);
        let signer_b = SigningKey::from_bytes(&[1u8; 32]);
        let pubkey_a: BytesN<32> = BytesN::from_array(&e, &signer_a.verifying_key().to_bytes());
        let pubkey_b: BytesN<32> = BytesN::from_array(&e, &signer_b.verifying_key().to_bytes());

        client.initialize(&admin_a, &pubkey_a);

        let user = Address::generate(&e);
        let period = 202501u64;
        let archetype = Symbol::new(&e, "TEST");
        let data_hash: BytesN<32> = BytesN::from_array(&e, &[2u8; 32]);
        let payload_version = 1u32;
        let valid_until = u64::MAX; // effectively infinite for test

        // Sign with signer_b, but contract is initialized with pubkey_a
        let signature = sign_payload(
            &e,
            &signer_b,
            &contract_id,
            &user,
            period,
            &archetype,
            &data_hash,
            payload_version,
            valid_until,
        );

        let result = client.try_mint_wrap(
            &user,
            &period,
            &archetype,
            &data_hash,
            &payload_version,
            &valid_until,
            &signature,
        );

        assert!(result.is_err());
        assert_eq!(StellarWrapContract::balance_of(&e, user.clone()), 0i128);
        assert_eq!(StellarWrapContract::get_latest_wrap(&e, user), None);
    }
}
