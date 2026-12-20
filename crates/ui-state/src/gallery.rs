//! Paginated gallery (FR-02, handover §4.4 ListWallpapers).
//!
//! Pages are fetched with one revision. The service sorts by title code points with the ID
//! breaking ties, so the client keeps the service order. A Conflict (stale revision) restarts
//! paging from offset 0 with the current revision. The previous complete list stays visible
//! until the new one is complete, and the selection is kept by ID if the entry still exists.

use ipc_contract::ids::WallpaperId;
use ipc_contract::responses::{Wallpaper, WallpaperPage};
use ipc_contract::values::{Revision, Sort};

/// Entries per page (the contract maximum).
pub const PAGE_LIMIT: u32 = 100;

/// A ListWallpapers call to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageRequest {
    /// Paging run; replies from older runs are ignored.
    pub run: u64,
    /// Revision for every page of this run.
    pub revision: Revision,
    /// Sort order.
    pub sort: Sort,
    /// Offset.
    pub offset: u32,
    /// Limit.
    pub limit: u32,
}

/// Gallery state.
#[derive(Clone, Debug)]
pub struct Gallery {
    sort: Sort,
    shown: Vec<Wallpaper>,
    complete: bool,
    building: Vec<Wallpaper>,
    run: u64,
    in_flight: Option<PageRequest>,
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            sort: Sort::TitleAsc,
            shown: Vec::new(),
            complete: false,
            building: Vec::new(),
            run: 0,
            in_flight: None,
        }
    }
}

impl Gallery {
    /// Entries of the last complete listing, in service order.
    #[must_use]
    pub fn entries(&self) -> &[Wallpaper] {
        &self.shown
    }

    /// Whether at least one complete listing has arrived.
    #[must_use]
    pub fn is_loaded(&self) -> bool {
        self.complete
    }

    /// Whether a listing is in progress.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.in_flight.is_some()
    }

    /// Current sort order.
    #[must_use]
    pub fn sort(&self) -> Sort {
        self.sort
    }

    /// Finds an entry by ID.
    #[must_use]
    pub fn get(&self, id: &WallpaperId) -> Option<&Wallpaper> {
        self.shown.iter().find(|w| &w.id == id)
    }

    /// Title of an entry, if listed.
    #[must_use]
    pub fn title(&self, id: &WallpaperId) -> Option<&str> {
        self.get(id).map(|w| w.title.as_str())
    }

    /// Starts a new listing at `revision` from offset 0.
    pub fn restart(&mut self, revision: Revision) -> PageRequest {
        self.run = self.run.wrapping_add(1);
        self.building.clear();
        let request = PageRequest {
            run: self.run,
            revision,
            sort: self.sort,
            offset: 0,
            limit: PAGE_LIMIT,
        };
        self.in_flight = Some(request.clone());
        request
    }

    /// Changes the sort order and restarts the listing.
    pub fn set_sort(&mut self, sort: Sort, revision: Revision) -> PageRequest {
        self.sort = sort;
        self.restart(revision)
    }

    /// Accepts a page. Returns the next request, or `None` when the listing is complete or
    /// the page belongs to an older run.
    pub fn on_page(&mut self, run: u64, page: WallpaperPage) -> Option<PageRequest> {
        let request = self.in_flight.as_ref().filter(|r| r.run == run)?.clone();
        // A page whose revision differs from the requested one cannot be combined with the
        // pages already received.
        if page.revision != request.revision {
            return Some(self.restart(page.revision));
        }
        self.building.extend(page.entries);
        match page.next_offset {
            Some(next) if next > request.offset => {
                let next_request = PageRequest {
                    offset: next,
                    ..request
                };
                self.in_flight = Some(next_request.clone());
                Some(next_request)
            }
            _ => {
                self.shown = std::mem::take(&mut self.building);
                self.complete = true;
                self.in_flight = None;
                None
            }
        }
    }

    /// The service rejected a page with Conflict: restart at its current revision. Returns
    /// `None` for a reply from an older run or a Conflict without a revision; the caller then
    /// refreshes the status and restarts from there.
    pub fn on_conflict(&mut self, run: u64, current: Option<Revision>) -> Option<PageRequest> {
        self.in_flight.as_ref().filter(|r| r.run == run)?;
        match current {
            Some(revision) => Some(self.restart(revision)),
            None => {
                self.in_flight = None;
                None
            }
        }
    }

    /// A page call failed for another reason: stop, keep the last complete list.
    pub fn on_failure(&mut self, run: u64) {
        if self.in_flight.as_ref().is_some_and(|r| r.run == run) {
            self.in_flight = None;
            self.building.clear();
        }
    }

    /// Drops everything, for example on a new service epoch.
    pub fn clear(&mut self) {
        let sort = self.sort;
        *self = Self {
            sort,
            run: self.run.wrapping_add(1),
            ..Self::default()
        };
    }
}

/// Keeps a selection only if the entry is still listed.
#[must_use]
pub fn keep_selection(gallery: &Gallery, selected: Option<&WallpaperId>) -> Option<WallpaperId> {
    selected.filter(|id| gallery.get(id).is_some()).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{EPOCH_A, FOREST, HARBOUR, NEON, SNOW, revision, wallpaper, wid};

    fn page(entries: Vec<Wallpaper>, next: Option<u32>, number: u64) -> WallpaperPage {
        WallpaperPage {
            entries,
            next_offset: next,
            revision: revision(EPOCH_A, number),
        }
    }

    #[test]
    fn pages_are_joined_in_service_order_including_title_ties() {
        let mut g = Gallery::default();
        let r = g.restart(revision(EPOCH_A, 1));
        assert_eq!((r.offset, r.limit, r.sort), (0, 100, Sort::TitleAsc));
        // Two entries share the title "Snow"; the service breaks the tie by ID.
        let next = g
            .on_page(
                r.run,
                page(
                    vec![wallpaper(FOREST, "Forest"), wallpaper(SNOW, "Snow")],
                    Some(2),
                    1,
                ),
            )
            .unwrap();
        assert_eq!(next.offset, 2);
        assert!(!g.is_loaded());
        assert!(
            g.on_page(next.run, page(vec![wallpaper(NEON, "Snow")], None, 1))
                .is_none()
        );
        let ids: Vec<&str> = g.entries().iter().map(|w| w.id.as_str()).collect();
        assert_eq!(ids, [FOREST, SNOW, NEON]);
        assert!(g.is_loaded() && !g.is_loading());
    }

    #[test]
    fn revision_change_mid_paging_restarts_from_zero_and_keeps_old_list() {
        let mut g = Gallery::default();
        let r = g.restart(revision(EPOCH_A, 1));
        g.on_page(r.run, page(vec![wallpaper(HARBOUR, "Harbour")], None, 1));
        let r = g.restart(revision(EPOCH_A, 1));
        let next = g
            .on_page(r.run, page(vec![wallpaper(FOREST, "Forest")], Some(1), 1))
            .unwrap();
        // The service now reports Conflict at revision 2.
        let again = g.on_conflict(next.run, Some(revision(EPOCH_A, 2))).unwrap();
        assert_eq!(again.offset, 0);
        assert_eq!(again.revision.number, 2);
        // Until the new listing completes, the old complete list stays.
        assert_eq!(g.entries().len(), 1);
        g.on_page(
            again.run,
            page(
                vec![wallpaper(FOREST, "Forest"), wallpaper(SNOW, "Snow")],
                None,
                2,
            ),
        );
        assert_eq!(g.entries().len(), 2);
    }

    #[test]
    fn stale_run_replies_are_ignored() {
        let mut g = Gallery::default();
        let old = g.restart(revision(EPOCH_A, 1));
        let new = g.restart(revision(EPOCH_A, 2));
        assert!(
            g.on_page(old.run, page(vec![wallpaper(HARBOUR, "Harbour")], None, 1))
                .is_none()
        );
        assert!(!g.is_loaded());
        assert!(g.on_page(new.run, page(vec![], None, 2)).is_none());
        assert!(g.is_loaded());
    }

    #[test]
    fn selection_is_kept_by_id_only_while_listed() {
        let mut g = Gallery::default();
        let r = g.restart(revision(EPOCH_A, 1));
        g.on_page(r.run, page(vec![wallpaper(HARBOUR, "Harbour")], None, 1));
        assert_eq!(keep_selection(&g, Some(&wid(HARBOUR))), Some(wid(HARBOUR)));
        assert_eq!(keep_selection(&g, Some(&wid(FOREST))), None);
    }

    #[test]
    fn sort_change_restarts_with_new_order() {
        let mut g = Gallery::default();
        let r = g.set_sort(Sort::TitleDesc, revision(EPOCH_A, 4));
        assert_eq!((r.sort, r.offset), (Sort::TitleDesc, 0));
    }
}
