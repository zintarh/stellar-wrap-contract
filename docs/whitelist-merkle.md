# Off-chain whitelisting — decision record

## Decision (v2 architecture rewrite)

The on-chain whitelist (`set_whitelist_root`, `verify_whitelist`, and related
entrypoints) has been removed from the registry contract.

**Reason:** minting already requires a backend Ed25519 signature, and the
backend refuses to sign for users it does not authorise. The on-chain whitelist
was a redundant second gate over the same decision surface. No campaign, bridge,
or third-party minter was consuming the on-chain proof path; `require_whitelisted`
in `src/merkle.rs` was dead code (never called from `mint.rs` or any other
entrypoint). Two independent gates for the same policy double the configuration
surface and the number of ways it can silently diverge.

See [issue #665](../issues/665) and the Architecture RFC: Stellar Wrap v2 epic.

## What was removed

- Contract entrypoints: `set_whitelist_root`, `clear_whitelist_root`,
  `get_whitelist_root`, `whitelist_leaf`, `verify_whitelist`.
- `DataKey::WhitelistRoot` instance storage key.
- `TimelockAction::SetWhitelistRoot` timelock variant.
- `Event::WhitelistRoot` / `Event::WhitelistCleared` event variants.
- `ContractError::MerkleRootNotSet` (38) and `ContractError::InvalidMerkleProof` (39).
- `merkle::compute_whitelist_leaf`, `merkle::set_whitelist_root`,
  `merkle::clear_whitelist_root`, `merkle::get_whitelist_root`,
  `merkle::verify_whitelist`, `merkle::require_whitelisted`.

## What was kept

The core merkle primitives remain in `src/merkle.rs` for future use by
campaign or satellite contracts that hold the Minter role:

- `compute_merkle_leaf` — leaf hash for a full mint payload.
- `hash_pair` — sorted-pair internal node hash.
- `verify_merkle_proof` — walks a proof from leaf to root.
- `ContractError::MerkleProofTooLong` (54) — guards `verify_merkle_proof`
  against unbounded-depth proofs.

## If a whitelist gate is needed in future

Add a `wrap-campaigns` satellite contract that holds the Minter role and
calls `verify_merkle_proof` before forwarding a mint request. That keeps the
access policy in the component that owns the decision rather than adding it as
a parallel gate in the registry.
