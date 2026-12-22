//! OP.GG's public Mayhem pages for the champion being played: its core item paths and how often each
//! augment is picked. Read while the champion is known and no game runs, kept per patch in the local
//! cache, and only read from there during a match.
use super::{busy, database_path, opgg, selected_mode, GameMode, ProviderSelection};
use crate::engine::{self, champion, snapshot::AugmentPopularity, Engine, EngineState};
use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

const TICK: Duration = Duration::from_millis(500);
/// How long the champion must stay the same before a page is asked for: the bench is swapped quickly.
const SETTLE: Duration = Duration::from_secs(3);
const RETRY: Duration = Duration::from_secs(10 * 60);
/// How soon to look in the cache again when a page may not be requested now.
const LOOK_AGAIN: Duration = Duration::from_secs(15);

/// What is held for one champion on one patch. `None` until that page has been read.
#[derive(Debug, Clone, Default)]
pub struct OpggChampion {
    pub champion_id: Option<i64>,
    pub patch: String,
    pub cores: Option<Vec<Vec<i64>>>,
    pub popularity: Option<HashMap<i64, AugmentPopularity>>,
}
impl OpggChampion {
    pub fn cores_for(&self, champion_id: i64) -> Option<&[Vec<i64>]> {
        self.cores.as_deref().filter(|c| self.champion_id == Some(champion_id) && !c.is_empty())
    }
    pub fn popularity_for(&self, champion_id: i64) -> Option<&HashMap<i64, AugmentPopularity>> {
        self.popularity.as_ref().filter(|p| self.champion_id == Some(champion_id) && !p.is_empty())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Page {
    Augments,
    Build,
}

/// The pages the settings call for. Automatic augments need OP.GG only while ARAMKit's dataset is
/// missing or from another patch; automatic builds offer both providers' paths.
fn wanted_pages(st: &EngineState) -> Vec<Page> {
    let mut pages = Vec::new();
    let aramkit_current =
        st.dataset.manifest().is_some_and(|m| st.static_data.as_ref().is_none_or(|d| d.patch == m.patch));
    let dataset_known = st.dataset.current.is_some() || st.dataset.error.is_some();
    match st.settings.augment_source {
        ProviderSelection::Opgg => pages.push(Page::Augments),
        ProviderSelection::Auto if dataset_known && !aramkit_current => pages.push(Page::Augments),
        _ => {}
    }
    if st.settings.build_source.allows_opgg() {
        pages.push(Page::Build);
    }
    pages
}

pub fn spawn(engine: Arc<Engine>) {
    engine::spawn_task(&engine, "the OP.GG champion pages", run(engine.clone()));
}

async fn run(engine: Arc<Engine>) {
    let path = database_path(&engine);
    let mut since: Option<(i64, Instant)> = None;
    let mut not_before: HashMap<(i64, Page), Instant> = HashMap::new();
    loop {
        tokio::time::sleep(TICK).await;
        let (id, patch, slug, page, may_request) = {
            let mut st = engine.lock();
            let relevant = selected_mode(&st) == GameMode::Mayhem || st.champion_override.is_some();
            let Some(id) = champion::wanted_champion(&st).filter(|_| relevant) else { continue };
            let Ok((patch, slug)) = opgg::champion_page(&st, id) else { continue };
            if st.opgg_champion.champion_id != Some(id) || st.opgg_champion.patch != patch {
                st.opgg_champion = OpggChampion { champion_id: Some(id), patch: patch.clone(), ..Default::default() };
                not_before.clear();
            }
            if since.is_none_or(|(held, _)| held != id) {
                since = Some((id, Instant::now()));
            }
            let settled = since.is_some_and(|(_, at)| at.elapsed() >= SETTLE);
            let page = wanted_pages(&st).into_iter().find(|page| {
                let held = match page {
                    Page::Augments => st.opgg_champion.popularity.is_some(),
                    Page::Build => st.opgg_champion.cores.is_some(),
                };
                !held && not_before.get(&(id, *page)).is_none_or(|at| Instant::now() >= *at)
            });
            let Some(page) = page else { continue };
            (id, patch, slug, page, settled && !busy(&st))
        };

        let result = match page {
            Page::Augments => opgg::champion_augments(&path, id, &slug, &patch, may_request)
                .await
                .map(|rows| rows.map(|rows| Loaded::Augments(opgg::popularity(rows)))),
            Page::Build => opgg::champion_guide(&path, id, &slug, &patch, may_request)
                .await
                .map(|guide| guide.map(|g| Loaded::Build(g.cores()))),
        };
        let mut st = engine.lock();
        match result {
            Ok(Some(loaded)) => {
                // The champion may have changed while the page was read; the cache keeps it anyway.
                if st.opgg_champion.champion_id == Some(id) && st.opgg_champion.patch == patch {
                    match loaded {
                        Loaded::Augments(rows) => st.opgg_champion.popularity = Some(rows),
                        Loaded::Build(cores) => st.opgg_champion.cores = Some(cores),
                    }
                }
            }
            // Not cached, and not allowed to ask now. Before the champion has settled, look soon.
            Ok(None) => {
                let wait = if busy(&st) { LOOK_AGAIN } else { Duration::from_secs(1) };
                not_before.insert((id, page), Instant::now() + wait);
            }
            Err(e) => {
                st.log_event(format!("OP.GG {page:?} page for champion {id}: {e}"));
                not_before.insert((id, page), Instant::now() + RETRY);
            }
        }
    }
}

enum Loaded {
    Augments(HashMap<i64, AugmentPopularity>),
    Build(Vec<Vec<i64>>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_pages_the_sources_call_for_are_read() {
        let mut st = EngineState::default();
        assert_eq!(wanted_pages(&st), [Page::Build], "ARAMKit's dataset is still loading");
        st.dataset.error = Some("offline".into());
        assert_eq!(wanted_pages(&st), [Page::Augments, Page::Build]);
        st.settings.augment_source = ProviderSelection::Aramkit;
        st.settings.build_source = ProviderSelection::Aramkit;
        assert!(wanted_pages(&st).is_empty());
        st.settings.augment_source = ProviderSelection::Opgg;
        assert_eq!(wanted_pages(&st), [Page::Augments]);
    }
}
