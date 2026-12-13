use super::{BotBrain, BotDifficulty, BrainWorld};
use kr_wire::kr00967::StartPlayer;

pub(crate) fn place_ai_side(
    players: &mut [StartPlayer],
    points: &[[u8; 2]],
    terrain: &crate::terrain::Terrain,
    catalog: &crate::characters::Catalog,
) {
    let (w, h, kinds, hits, barriers, ports, disabled) = terrain.bot_seed_snapshot();
    let world = BrainWorld::from_terrain_arrays(w, h, &kinds, &hits, &barriers, &ports, disabled);
    prefer_playable_starts(players, points, &world, |key| {
        catalog
            .get(key)
            .ok()
            .map(|stats| (stats.power, stats.speed))
    });
}

/// AI Battle reserves the upper four slots for bots. Keep compact rosters,
/// human starts and playable assignments intact. Try an unused bot start
/// before considering a swap that leaves both bots able to escape.
fn prefer_playable_starts(
    players: &mut [StartPlayer],
    points: &[[u8; 2]],
    world: &BrainWorld,
    stats: impl Fn(u16) -> Option<(u8, u8)>,
) {
    if points.len() != 8 || world.disable_bombs {
        return;
    }
    let playable = |bot: StartPlayer, index: u8| {
        let [col, row] = points[usize::from(index)];
        if !world.is_walkable(row, col) {
            return false;
        }
        let Some((power, speed)) = stats(bot.character) else {
            return false;
        };
        let mut brain = BotBrain::new(
            bot.slot,
            bot.team,
            BotDifficulty::Normal,
            row,
            col,
            world.clone(),
            0,
        );
        brain.stats.power = power;
        brain.stats.speed = speed;
        brain.has_safe_opening()
    };
    for slot in 4..8 {
        let Some(i) = players.iter().position(|p| p.slot == slot) else {
            continue;
        };
        let bot = players[i];
        if !(4..8).contains(&bot.spawn) || playable(bot, bot.spawn) {
            continue;
        }
        let mut swap = None;
        for candidate in 4..8 {
            if candidate == bot.spawn || !playable(bot, candidate) {
                continue;
            }
            let Some(j) = players.iter().position(|p| p.spawn == candidate) else {
                swap = Some((candidate, None));
                break;
            };
            if swap.is_none() && players[j].slot >= 4 && playable(players[j], bot.spawn) {
                swap = Some((candidate, Some(j)));
            }
        }
        if let Some((spawn, other)) = swap {
            players[i].spawn = spawn;
            if let Some(j) = other {
                players[j].spawn = bot.spawn;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bot_ai::CellKind;

    #[test]
    fn ai_spawns_avoid_trapped_corridors_without_displacing_humans_or_stranding_bots() {
        let mut world = BrainWorld::new(8, 6);
        world.cells.fill(CellKind::SoftBox { hits: 1 });
        // Two straight four-cell passages and two with a corner.
        for col in [0, 2, 4, 6] {
            for row in 0..4 {
                world.set_cell(row, col, CellKind::Empty);
            }
        }
        for col in [5, 7] {
            world.set_cell(3, col, CellKind::Empty);
        }
        let points = [
            [0, 5],
            [1, 5],
            [2, 5],
            [3, 5],
            [0, 2],
            [2, 2],
            [4, 2],
            [6, 2],
        ];
        let player = |slot, character| StartPlayer {
            slot,
            character,
            spawn: slot,
            team: if slot < 4 { 0 } else { 3 },
        };
        let power = |key| Some((if key == 3000 { 3 } else { 2 }, 6));
        let human = player(0, 3000);
        let bot = player(4, 3000);
        let mut solo = [human, bot];
        prefer_playable_starts(&mut solo, &points, &world, power);
        assert_eq!(solo, [human, StartPlayer { spawn: 6, ..bot }]);

        let mut full = [
            player(7, 1),
            player(6, 1),
            player(5, 1),
            bot,
            human,
            player(1, 1),
            player(2, 1),
            player(3, 1),
        ];
        let mut expected = full;
        expected[1].spawn = 4;
        expected[3].spawn = 6;
        prefer_playable_starts(&mut full, &points, &world, power);
        assert_eq!(full, expected);
        prefer_playable_starts(&mut full, &points, &world, power);
        assert_eq!(full, expected);

        let mut no_better = [human, bot, player(6, 3000), player(7, 3000)];
        let original = no_better;
        prefer_playable_starts(&mut no_better, &points, &world, power);
        assert_eq!(no_better, original);
        let mut mild = [human, player(4, 1)];
        prefer_playable_starts(&mut mild, &points, &world, power);
        assert_eq!(mild, [human, player(4, 1)]);
    }
}
