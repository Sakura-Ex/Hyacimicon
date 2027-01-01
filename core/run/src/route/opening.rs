use crate::{
    CharacterId, Health, Layout, Position, RunState, Unit, board::CharacterCatalog,
    route::RouteProgress, shop::CardPool,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default)]
pub struct OpeningBonuses {
    pub coin_blessing_unlocked: bool,
    pub cleared_first_plane_last_run: bool,
}

/// 开局输入。角色与位置在确认后才写入本局牌库和阵容。
#[derive(Clone, Debug)]
pub struct StandardOpening<const N: usize = 4> {
    pub layout: Layout,
    pub catalog: Arc<CharacterCatalog>,
    pub starting_hp: u32,
    pub lineup: [(CharacterId, Position); N],
    pub bonuses: OpeningBonuses,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpeningError {
    ZeroHealth,
    WrongLineupSize { expected: usize, actual: usize },
    InvalidReserveMember(CharacterId),
    InvalidCosts([u8; 4]),
    UnknownCharacter(CharacterId),
    DuplicatePosition(Position),
    Position(crate::board::PositionError),
}

impl<const N: usize> StandardOpening<N> {
    pub(crate) fn prepare(&self) -> Result<RunState, OpeningError> {
        if self.starting_hp == 0 {
            return Err(OpeningError::ZeroHealth);
        }
        let pool = CardPool::new(Arc::clone(&self.catalog));
        let mut run = RunState::with_card_pool(self.layout, pool);
        run.set_health(Health {
            current: self.starting_hp,
            maximum: self.starting_hp,
        });
        run.set_coins(3);
        run.set_shop_progress(crate::generated_run_catalog::economy::START_LEVEL, 0);
        let mut summoner = None;
        for (index, &(character, position)) in self.lineup.iter().enumerate() {
            if character.index() >= self.catalog.tier_range(4).end {
                return Err(OpeningError::UnknownCharacter(character));
            }
            if self.lineup[..index].iter().any(|&(_, pos)| pos == position) {
                return Err(OpeningError::DuplicatePosition(position));
            }
            let unit = run.insert_unit(Unit {
                character,
                stars: 1,
            });
            if matches!(position, Position::Field(_)) && run.is_imbibitor(unit) {
                if summoner.replace((position, unit)).is_some() {
                    return Err(OpeningError::Position(
                        crate::board::PositionError::CharacterAlreadyFielded,
                    ));
                }
                continue;
            }
            run.set_position(position, Some(unit))
                .map_err(OpeningError::Position)?;
        }
        if let Some((position, unit)) = summoner {
            run.set_position(position, Some(unit))
                .map_err(OpeningError::Position)?;
        }
        Ok(run)
    }
}

impl RunState {
    /// 创建已进入 1-1 的标准局面。四个一星角色使用调用方给定的空场格或备战格。
    pub fn start_standard(
        layout: Layout,
        catalog: Arc<CharacterCatalog>,
        starting_hp: u32,
        lineup: [(CharacterId, Position); 4],
        below: impl FnMut(usize) -> usize,
    ) -> (Self, RouteProgress) {
        Self::start_standard_with_bonuses(
            layout,
            catalog,
            starting_hp,
            lineup,
            OpeningBonuses::default(),
            below,
        )
    }

    pub fn start_standard_with_bonuses(
        layout: Layout,
        catalog: Arc<CharacterCatalog>,
        starting_hp: u32,
        lineup: [(CharacterId, Position); 4],
        bonuses: OpeningBonuses,
        below: impl FnMut(usize) -> usize,
    ) -> (Self, RouteProgress) {
        let opening = StandardOpening {
            layout,
            catalog,
            starting_hp,
            lineup,
            bonuses,
        };
        let mut run = match opening.prepare() {
            Ok(run) => run,
            Err(OpeningError::ZeroHealth) => panic!("starting HP must be positive"),
            Err(error) => panic!("invalid starting lineup: {error:?}"),
        };
        let route = RouteProgress::opening(&mut run, bonuses, below);
        (run, route)
    }
}

#[cfg(test)]
mod tests;
