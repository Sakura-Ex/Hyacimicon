use crate::{
    CharacterId, Health, Layout, Position, RunState, Unit, board::CharacterCatalog,
    route::RouteProgress, shop::CardPool,
};
use std::sync::Arc;

/// 由账号解锁和上一局进度共同决定的开局加成。默认两项均未确认。
#[derive(Clone, Copy, Debug, Default)]
pub struct OpeningBonuses {
    /// 账号是否已解锁开局金币祝福。
    pub coin_blessing_unlocked: bool,
    /// 上局是否已通关第一位面。两项同时成立时启用金币祝福。
    pub cleared_first_plane_last_run: bool,
}

/// 开局输入。角色与位置在确认后才写入本局牌库和阵容。
#[derive(Clone, Debug)]
pub struct StandardOpening<const N: usize = 4> {
    /// 开局场格、备战席与货架所用的布局。
    pub layout: Layout,
    /// 本局共享的角色目录，签发阵容编号并初始化牌库。
    pub catalog: Arc<CharacterCatalog>,
    /// 初始小队生命，同时用作初始上限，须大于零。
    pub starting_hp: u32,
    /// 角色定义和初始位置，位置不可重复。普通开局四名，人才储备三名。
    pub lineup: [(CharacterId, Position); N],
    /// 开局已经确认的祝福与上局通关条件。
    pub bonuses: OpeningBonuses,
}

/// 无法按给定的生命、角色或站位建立初始局面的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpeningError {
    /// 传入的初始生命为零。
    ZeroHealth,
    /// 当前环境要求的角色数与传入阵容长度不同。
    WrongLineupSize {
        /// 当前环境要求的人数。
        expected: usize,
        /// 传入的阵容长度。
        actual: usize,
    },
    /// 人才储备阵容含非三费角色。
    InvalidReserveMember(CharacterId),
    /// 普通环境开局费用排序后应为 `[1, 1, 2, 2]` 或 `[1, 1, 1, 3]`，这里返回实际费用。
    InvalidCosts([u8; 4]),
    /// 本局目录中查不到该角色编号。
    UnknownCharacter(CharacterId),
    /// 初始阵容重复指定同一个位置。
    DuplicatePosition(Position),
    /// 放置一星角色时违反场格或上阵限制。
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
    /// 创建已进入 1-1 的标准局面，使用默认开局加成。
    /// 四个一星角色使用调用方指定的场格或备战格，放置后按 `below(n)` 返回的 `0..n` 下标发牌。
    ///
    /// # 可能的 panic
    ///
    /// 初始生命为零、阵容或随机下标无效时可能触发 panic。
    /// 手动指定已解锁的加成请用 [`Self::start_standard_with_bonuses`]。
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

    /// 用四名一星角色和已确认的开局加成建立 1-1 局面。先放置阵容，再用 `below(n)` 提供的 `0..n` 下标发牌，返回配对的局面和路线。
    ///
    /// # 可能的 panic
    ///
    /// 初始生命为零、角色或站位无效、抽取下标越界时可能触发 panic。需要校验外部环境输入时使用 [`crate::environment::EnvironmentSelection::choose`]。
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
