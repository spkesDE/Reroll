//! Live Client Data loop: owns the game session.

use std::sync::Arc;
use std::time::Duration;

use league_api::lcd::{AllGameData, LiveClient};
use league_api::ApiError;
use mayhem_core::augments::OfferTracker;
use mayhem_core::clock::GameClock;

use super::{Engine, EngineState, GameSession};

const IN_GAME_POLL: Duration = Duration::from_millis(250);
const IDLE_POLL: Duration = Duration::from_secs(1);
/// A game clock that goes back by more than this is a new game.
const NEW_GAME_REWIND: f64 = 5.0;

pub async fn run(engine: Arc<Engine>) {
    let lcd = LiveClient::default();
    let mut recorded = None;
    let mut pending: std::collections::VecDeque<(u64, crate::history::MatchRecord)> = Default::default();
    let mut retry_at = std::time::Instant::now();
    loop {
        let result = lcd.all_game_data().await;
        let (in_game, record) = {
            let mut st = engine.lock();
            let now = engine.now();
            let mut record = None;
            let in_game = match result {
                Ok(data) => {
                    apply(&mut st, now, data);
                    if let Some(game) = st.game.as_ref() {
                        if recorded != Some(game.id) && game.data.events.events.iter().any(|e| e.name == "GameEnd") {
                            record = crate::history::record(&st);
                        }
                    }
                    true
                }
                // Refused: no game process. 404: loading screen, no data yet. Either way, no game.
                Err(ApiError::NotRunning) | Err(ApiError::Status { status: 404, .. }) => {
                    if st.game.as_ref().is_some_and(|g| recorded != Some(g.id)) {
                        record = crate::history::record(&st);
                    }
                    end_session(&mut st);
                    false
                }
                Err(e) => {
                    // Transient (timeout mid-game, a malformed payload): keep the session.
                    log::debug!("live client error: {e}");
                    st.game.is_some()
                }
            };
            (in_game, record)
        };
        if let Some((id, row)) = record {
            if let Some(existing) = pending.iter_mut().find(|(pending_id, _)| *pending_id == id) {
                existing.1 = row;
            } else {
                pending.push_back((id, row));
            }
        }
        if std::time::Instant::now() >= retry_at {
            if let Some((id, row)) = pending.front().cloned() {
                let path = crate::providers::database_path(&engine);
                let result = tokio::task::spawn_blocking(move || crate::history::save(&path, &row)).await;
                match result {
                    Ok(Ok(())) => {
                        recorded = Some(id);
                        pending.pop_front();
                    }
                    other => {
                        log::warn!("local history write failed: {other:?}");
                        retry_at = std::time::Instant::now() + Duration::from_secs(5);
                    }
                }
            }
        }
        if !in_game {
            engine.save_settings_if_dirty();
        }
        tokio::time::sleep(if in_game { IN_GAME_POLL } else { IDLE_POLL }).await;
    }
}

fn apply(st: &mut EngineState, now: f64, data: AllGameData) {
    let game_time = data.game_data.game_time;
    let rewound = st.game.as_ref().is_some_and(|g| game_time + NEW_GAME_REWIND < g.last_game_time);
    if rewound {
        end_session(st);
    }
    if st.game.is_none() {
        start_session(st, &data);
    }
    let is_mayhem = st.is_mayhem(&data);
    let game = st.game.as_mut().expect("session exists");
    game.clock.observe(now, game_time);
    game.last_game_time = game_time;
    game.is_mayhem = is_mayhem;
    game.data = data;
}

fn start_session(st: &mut EngineState, data: &AllGameData) {
    st.next_session_id += 1;
    st.selected_augment_ids.clear();
    st.observed_match_id = Some(format!(
        "observed-{}-{}",
        crate::providers::unix_now().saturating_sub(data.game_data.game_time.max(0.0) as u64),
        st.next_session_id
    ));
    let session = GameSession {
        id: st.next_session_id,
        clock: GameClock::default(),
        last_game_time: data.game_data.game_time,
        data: data.clone(),
        is_mayhem: st.is_mayhem(data),
        offers: OfferTracker::new(st.tuning.offer_tracker),
    };
    st.log_event(format!(
        "game started: mode {} map {} (mayhem: {})",
        data.game_data.game_mode, data.game_data.map_number, session.is_mayhem
    ));
    st.game = Some(session);
}

fn end_session(st: &mut EngineState) {
    // A hand-picked champion was for that game only.
    st.champion_override = None;
    // So was a hand-picked build path.
    st.chosen_build = None;
    // A new game may try the cache again.
    st.static_cache_miss = None;
    if let Some(game) = st.game.take() {
        st.log_event(format!("game ended at {:.0}s; highest stage {}", game.last_game_time, game.offers.stages_seen()));
    }
}
