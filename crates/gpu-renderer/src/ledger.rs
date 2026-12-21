//! The allocation ledger: prepared-asset and render-target budgets
//! (handover §3.1; G6).
//!
//! Two separate budgets:
//!
//! - **Prepared assets**: at most [`Budgets::per_scene_assets`] per scene and
//!   [`Budgets::aggregate_assets`] for all active scenes and previews together,
//!   CPU plus GPU. Retained RGBA and index textures, palettes, APNG frames and
//!   checkpoints count.
//! - **Render targets**: at most [`Budgets::render_targets`] process-wide,
//!   counting intermediate targets and output buffers by actual format and
//!   buffer count.
//!
//! A charge is reserved before any GPU resource is allocated, so an oversized
//! request fails with `ResourceLimit` before an assignment changes. The scene
//! core has already decoded the scene at that point: its CPU memory is charged
//! with the GPU estimate and freed when the refusal drops it. Disposable charges
//! (caches that can be rebuilt) are evicted first, oldest first; retained
//! charges of another scene are never evicted. Dropping a [`Reservation`]
//! releases its charge.
//!
//! The limits are proposed values, not benchmarks (handover §3.1, §8): they are
//! configuration constants, to be confirmed on target hardware.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard};

const MIB: u64 = 1024 * 1024;

/// Budget limits in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budgets {
    /// Prepared assets of one scene. Default 256 MiB.
    pub per_scene_assets: u64,
    /// Prepared assets of all active scenes and previews. Default 512 MiB.
    pub aggregate_assets: u64,
    /// Render targets, process-wide. Default 512 MiB.
    pub render_targets: u64,
}

/// The handover §3.1 budgets.
pub const DEFAULT_BUDGETS: Budgets = Budgets {
    per_scene_assets: 256 * MIB,
    aggregate_assets: 512 * MIB,
    render_targets: 512 * MIB,
};

impl Default for Budgets {
    fn default() -> Self {
        DEFAULT_BUDGETS
    }
}

/// Which budget a charge counts against.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Pool {
    /// Prepared assets.
    Assets,
    /// Render targets.
    RenderTargets,
}

/// Whether a charge may be evicted to make room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retention {
    /// Needed by an active scene or output; never evicted.
    Retained,
    /// A cache that can be rebuilt; evicted first when space is needed.
    Disposable,
}

/// The owner of a charge: a scene or an output, as the caller names it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Owner(pub String);

/// A request that does not fit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LimitExceeded {
    /// The scene alone exceeds the per-scene asset budget.
    PerScene {
        /// Bytes the scene would hold.
        requested: u64,
        /// The per-scene budget.
        budget: u64,
    },
    /// All active scenes together would exceed the aggregate asset budget.
    Aggregate {
        /// Bytes requested.
        requested: u64,
        /// Bytes still available after evicting every disposable charge.
        available: u64,
    },
    /// Render targets would exceed their budget.
    RenderTargets {
        /// Bytes requested.
        requested: u64,
        /// Bytes still available after evicting every disposable charge.
        available: u64,
    },
    /// The scene's layers need more sampled textures in one pass than the
    /// adapter allows.
    AdapterTextures {
        /// Textures needed.
        needed: u32,
        /// The adapter's `max_sampled_textures_per_shader_stage`.
        limit: u32,
    },
    /// The adapter cannot hold a resource of this size.
    AdapterLimit {
        /// The requested width.
        width: u32,
        /// The requested height.
        height: u32,
        /// The adapter's `max_texture_dimension_2d`.
        limit: u32,
    },
}

impl LimitExceeded {
    /// The diagnostic code for this failure: always `ResourceLimit`.
    pub fn code(&self) -> scene_core::Code {
        scene_core::Code::ResourceLimit
    }
}

impl fmt::Display for LimitExceeded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LimitExceeded::PerScene { requested, budget } => {
                write!(
                    f,
                    "scene needs {requested} bytes, per-scene budget is {budget}"
                )
            }
            LimitExceeded::Aggregate {
                requested,
                available,
            } => write!(
                f,
                "scene needs {requested} bytes, {available} remain in the aggregate budget"
            ),
            LimitExceeded::RenderTargets {
                requested,
                available,
            } => write!(
                f,
                "render targets need {requested} bytes, {available} remain in their budget"
            ),
            LimitExceeded::AdapterTextures { needed, limit } => write!(
                f,
                "{needed} layer textures exceed the adapter limit of {limit} per pass"
            ),
            LimitExceeded::AdapterLimit {
                width,
                height,
                limit,
            } => write!(
                f,
                "{width} × {height} exceeds the adapter texture limit {limit}"
            ),
        }
    }
}

impl std::error::Error for LimitExceeded {}

#[derive(Debug, Clone)]
struct Charge {
    owner: Owner,
    pool: Pool,
    bytes: u64,
    retention: Retention,
}

/// A snapshot of the ledger for diagnostics.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LedgerSnapshot {
    /// Prepared-asset bytes held.
    pub asset_bytes: u64,
    /// Render-target bytes held.
    pub render_target_bytes: u64,
    /// Disposable bytes held, in either pool.
    pub disposable_bytes: u64,
    /// Charges evicted since the ledger was created.
    pub evictions: u64,
    /// Requests refused with `ResourceLimit` since the ledger was created.
    pub refusals: u64,
}

#[derive(Debug)]
struct State {
    budgets: Budgets,
    next: u64,
    charges: BTreeMap<u64, Charge>,
    /// Ids of disposable charges that were evicted and not yet acknowledged.
    evicted: Vec<(u64, Owner)>,
    evictions: u64,
    refusals: u64,
}

impl State {
    fn held(&self, pool: Pool) -> u64 {
        self.charges
            .values()
            .filter(|charge| charge.pool == pool)
            .map(|charge| charge.bytes)
            .sum()
    }

    fn disposable(&self, pool: Pool) -> u64 {
        self.charges
            .values()
            .filter(|charge| charge.pool == pool && charge.retention == Retention::Disposable)
            .map(|charge| charge.bytes)
            .sum()
    }

    fn owner_held(&self, pool: Pool, owner: &Owner) -> u64 {
        self.charges
            .values()
            .filter(|charge| charge.pool == pool && &charge.owner == owner)
            .map(|charge| charge.bytes)
            .sum()
    }
}

/// The process-wide ledger. Cloning shares it.
#[derive(Debug, Clone)]
pub struct Ledger {
    state: Arc<Mutex<State>>,
}

/// A reserved charge, released on drop.
#[derive(Debug)]
pub struct Reservation {
    ledger: Ledger,
    id: u64,
    pool: Pool,
    bytes: u64,
}

impl Reservation {
    /// Reserved bytes.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    /// The pool charged.
    pub fn pool(&self) -> Pool {
        self.pool
    }

    /// Whether the ledger evicted this disposable charge to make room. Its
    /// owner must then drop the cache it describes.
    pub fn is_evicted(&self) -> bool {
        !self.ledger.lock().charges.contains_key(&self.id)
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let mut state = self.ledger.lock();
        state.charges.remove(&self.id);
        state.evicted.retain(|(id, _)| *id != self.id);
    }
}

impl Ledger {
    /// A ledger with `budgets`.
    pub fn new(budgets: Budgets) -> Ledger {
        Ledger {
            state: Arc::new(Mutex::new(State {
                budgets,
                next: 0,
                charges: BTreeMap::new(),
                evicted: Vec::new(),
                evictions: 0,
                refusals: 0,
            })),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A panic while holding the lock cannot leave a charge half-written:
        // every update is a single map operation. Keep accounting after it.
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The budgets.
    pub fn budgets(&self) -> Budgets {
        self.lock().budgets
    }

    /// Reserves `bytes` in `pool` for `owner`. For prepared assets, the
    /// owner's existing charges count toward the per-scene budget. When the
    /// pool is full, disposable charges are evicted oldest first; retained
    /// charges are never evicted. Fails with nothing changed when the request
    /// cannot fit even after evicting every disposable charge.
    pub fn reserve(
        &self,
        owner: &Owner,
        pool: Pool,
        bytes: u64,
        retention: Retention,
    ) -> Result<Reservation, LimitExceeded> {
        let mut state = self.lock();
        let budgets = state.budgets;
        let (budget, refuse): (u64, fn(u64, u64) -> LimitExceeded) = match pool {
            Pool::Assets => {
                let scene_total = state.owner_held(pool, owner).saturating_add(bytes);
                if scene_total > budgets.per_scene_assets {
                    state.refusals += 1;
                    return Err(LimitExceeded::PerScene {
                        requested: scene_total,
                        budget: budgets.per_scene_assets,
                    });
                }
                (budgets.aggregate_assets, |requested, available| {
                    LimitExceeded::Aggregate {
                        requested,
                        available,
                    }
                })
            }
            Pool::RenderTargets => (budgets.render_targets, |requested, available| {
                LimitExceeded::RenderTargets {
                    requested,
                    available,
                }
            }),
        };
        let held = state.held(pool);
        let retained = held - state.disposable(pool);
        let available = budget.saturating_sub(retained);
        if bytes > available {
            state.refusals += 1;
            return Err(refuse(bytes, available));
        }
        // Evict disposable charges, oldest first, until the request fits.
        let mut free = budget.saturating_sub(held);
        while bytes > free {
            let Some((&id, _)) = state.charges.iter().find(|(_, charge)| {
                charge.pool == pool && charge.retention == Retention::Disposable
            }) else {
                break;
            };
            let charge = state.charges.remove(&id).expect("found above");
            free += charge.bytes;
            state.evicted.push((id, charge.owner));
            state.evictions += 1;
        }
        let id = state.next;
        state.next += 1;
        state.charges.insert(
            id,
            Charge {
                owner: owner.clone(),
                pool,
                bytes,
                retention,
            },
        );
        drop(state);
        Ok(Reservation {
            ledger: self.clone(),
            id,
            pool,
            bytes,
        })
    }

    /// Owners whose disposable charges were evicted since the last call.
    pub fn take_evicted(&self) -> Vec<Owner> {
        let mut state = self.lock();
        std::mem::take(&mut state.evicted)
            .into_iter()
            .map(|(_, owner)| owner)
            .collect()
    }

    /// A snapshot for diagnostics.
    pub fn snapshot(&self) -> LedgerSnapshot {
        let state = self.lock();
        LedgerSnapshot {
            asset_bytes: state.held(Pool::Assets),
            render_target_bytes: state.held(Pool::RenderTargets),
            disposable_bytes: state.disposable(Pool::Assets)
                + state.disposable(Pool::RenderTargets),
            evictions: state.evictions,
            refusals: state.refusals,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owner(name: &str) -> Owner {
        Owner(name.to_owned())
    }

    #[test]
    fn default_budgets_are_the_handover_values() {
        assert_eq!(DEFAULT_BUDGETS.per_scene_assets, 256 * 1024 * 1024);
        assert_eq!(DEFAULT_BUDGETS.aggregate_assets, 512 * 1024 * 1024);
        assert_eq!(DEFAULT_BUDGETS.render_targets, 512 * 1024 * 1024);
    }

    #[test]
    fn per_scene_budget_counts_the_owner_charges() {
        let ledger = Ledger::new(DEFAULT_BUDGETS);
        let a = owner("a");
        let first = ledger
            .reserve(&a, Pool::Assets, 200 * MIB, Retention::Retained)
            .unwrap();
        assert!(matches!(
            ledger.reserve(&a, Pool::Assets, 57 * MIB, Retention::Retained),
            Err(LimitExceeded::PerScene { .. })
        ));
        // Another scene has its own per-scene budget.
        let _b = ledger
            .reserve(&owner("b"), Pool::Assets, 250 * MIB, Retention::Retained)
            .unwrap();
        drop(first);
        assert_eq!(ledger.snapshot().asset_bytes, 250 * MIB);
    }

    #[test]
    fn aggregate_refusal_never_evicts_another_active_scene() {
        let ledger = Ledger::new(DEFAULT_BUDGETS);
        let _a = ledger
            .reserve(&owner("a"), Pool::Assets, 256 * MIB, Retention::Retained)
            .unwrap();
        let _b = ledger
            .reserve(&owner("b"), Pool::Assets, 200 * MIB, Retention::Retained)
            .unwrap();
        let refused = ledger.reserve(&owner("c"), Pool::Assets, 100 * MIB, Retention::Retained);
        assert_eq!(
            refused.unwrap_err(),
            LimitExceeded::Aggregate {
                requested: 100 * MIB,
                available: 56 * MIB
            }
        );
        let snapshot = ledger.snapshot();
        assert_eq!(snapshot.asset_bytes, 456 * MIB);
        assert_eq!(snapshot.evictions, 0);
        assert_eq!(snapshot.refusals, 1);
    }

    #[test]
    fn disposable_charges_are_evicted_first_and_oldest_first() {
        let ledger = Ledger::new(DEFAULT_BUDGETS);
        let _active = ledger
            .reserve(&owner("a"), Pool::Assets, 256 * MIB, Retention::Retained)
            .unwrap();
        let old = ledger
            .reserve(
                &owner("cache-1"),
                Pool::Assets,
                100 * MIB,
                Retention::Disposable,
            )
            .unwrap();
        let new = ledger
            .reserve(
                &owner("cache-2"),
                Pool::Assets,
                100 * MIB,
                Retention::Disposable,
            )
            .unwrap();
        // 56 MiB free; 100 MiB needs one eviction.
        let _c = ledger
            .reserve(&owner("c"), Pool::Assets, 100 * MIB, Retention::Retained)
            .unwrap();
        assert!(old.is_evicted());
        assert!(!new.is_evicted());
        assert_eq!(ledger.take_evicted(), vec![owner("cache-1")]);
        assert!(ledger.take_evicted().is_empty());
        assert_eq!(ledger.snapshot().asset_bytes, 456 * MIB);
    }

    #[test]
    fn render_targets_have_a_separate_budget() {
        let ledger = Ledger::new(DEFAULT_BUDGETS);
        let _assets = ledger
            .reserve(&owner("a"), Pool::Assets, 256 * MIB, Retention::Retained)
            .unwrap();
        let _b = ledger
            .reserve(&owner("b"), Pool::Assets, 256 * MIB, Retention::Retained)
            .unwrap();
        let _targets = ledger
            .reserve(
                &owner("DP-1"),
                Pool::RenderTargets,
                500 * MIB,
                Retention::Retained,
            )
            .unwrap();
        assert!(matches!(
            ledger.reserve(
                &owner("DP-2"),
                Pool::RenderTargets,
                13 * MIB,
                Retention::Retained
            ),
            Err(LimitExceeded::RenderTargets { .. })
        ));
    }

    #[test]
    fn dropping_a_reservation_releases_it() {
        let ledger = Ledger::new(DEFAULT_BUDGETS);
        let reservation = ledger
            .reserve(&owner("a"), Pool::RenderTargets, MIB, Retention::Retained)
            .unwrap();
        assert_eq!(reservation.bytes(), MIB);
        drop(reservation);
        assert_eq!(ledger.snapshot(), LedgerSnapshot::default());
    }
}
