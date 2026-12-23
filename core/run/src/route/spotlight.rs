//! 主角光环只接收调用方已经揭晓的候选，不在运营层猜测抽池。
use super::{EnvironmentRoute, RouteProgress, RouteStage, RouteVersion, WrongRouteStage};
use crate::{RunState, UnitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpotlightError {
    WrongStage(WrongRouteStage),
    Unavailable,
    NoFieldedUnit,
    UnknownDefinition(u32),
    StaleSelection,
    InvalidSlot,
    NotFielded,
    InsufficientCoins,
    RefreshCountOverflow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpotlightOption {
    pub option_id: u64,
    pub definition: u32,
    pub difficulty_increase: u8,
}

/// 4.7 GridFightSpotLight 的 EnemyDiffLvAdd。缺省字段按 0 处理，未知 ID 不予发放。
fn spotlight_difficulty(definition: u32) -> Option<u8> {
    Some(match definition {
        100000..=100002
        | 100004..=100008
        | 100100..=100104
        | 100106..=100112
        | 100201..=100209
        | 100300..=100307
        | 100400..=100405
        | 100408..=100410
        | 100412..=100415
        | 100600
        | 100705
        | 100800
        | 100801
        | 100900
        | 110102
        | 110801 => 0,
        100003
        | 100200
        | 100406
        | 100407
        | 100411
        | 110001
        | 110002
        | 110101
        | 110201
        | 110202
        | 110301..=110303
        | 110901
        | 110902 => 3,
        100105 | 120101 | 120102 | 120201 | 120202 | 120401 | 120901 | 120902 | 130501 => 5,
        130101 => 8,
        _ => return None,
    })
}

impl SpotlightOption {
    fn new(option_id: u64, definition: u32) -> Result<Self, SpotlightError> {
        let difficulty_increase = spotlight_difficulty(definition)
            .ok_or(SpotlightError::UnknownDefinition(definition))?;
        Ok(Self {
            option_id,
            definition,
            difficulty_increase,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChosenSpotlight {
    pub node: &'static str,
    pub unit: UnitId,
    pub definition: u32,
    pub difficulty_increase: u8,
}

/// 两个视图共享候选和刷新次数。提交动作时使用最近一次读取的快照。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpotlightSelection {
    pub options: [SpotlightOption; 2],
    pub refresh_count: u32,
    pub free_refreshes: u8,
    pub refresh_price: u32,
    revision: RouteVersion,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Draft {
    options: [SpotlightOption; 2],
    refresh_count: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Spotlights {
    pending: Option<Draft>,
    // 151 两轮共用六次，单轮的刷新计数仍保存在 Draft。
    free_used: u8,
    history: Vec<ChosenSpotlight>,
}

impl RouteProgress {
    /// 可在指定关卡打开选择，也可以直接开战。
    pub fn spotlight_available(&self) -> bool {
        let node = self.current().id;
        let scheduled = match self.environment {
            EnvironmentRoute::EarlySpotlight { .. } => matches!(node, "1-6" | "2-4"),
            EnvironmentRoute::SpotlightPurchase => matches!(node, "1-9" | "2-7"),
            _ => false,
        };
        scheduled
            && self.stage == RouteStage::NodeEntered
            && !self
                .spotlight_history()
                .iter()
                .any(|grant| grant.node == node)
    }

    /// 按确认顺序保留难度记录，包括同一实例上已被替换的选择。
    pub fn spotlight_history(&self) -> &[ChosenSpotlight] {
        self.spotlights.as_ref().map_or(&[], |state| &state.history)
    }

    /// 151 的光环免费刷新次数独立于商店手刷。
    pub fn free_spotlight_refreshes(&self) -> u8 {
        match self.environment {
            EnvironmentRoute::SpotlightPurchase => {
                6 - self.spotlights.as_ref().map_or(0, |state| state.free_used)
            }
            _ => 0,
        }
    }

    /// 选择和备战视图共享本轮计数和报价。每次成功操作后重新读取。
    pub fn spotlight_selection(&self) -> Option<SpotlightSelection> {
        let draft = self.spotlights.as_ref()?.pending.as_ref()?;
        let free_refreshes = self.free_spotlight_refreshes();
        let refresh_price = match self.environment {
            EnvironmentRoute::EarlySpotlight { extended_discount } => {
                let limit = if extended_discount { 8 } else { 6 };
                if draft.refresh_count < limit { 1 } else { 2 }
            }
            EnvironmentRoute::SpotlightPurchase => u32::from(free_refreshes == 0),
            _ => return None,
        };
        Some(SpotlightSelection {
            options: draft.options,
            refresh_count: draft.refresh_count,
            free_refreshes,
            refresh_price,
            revision: self.version?,
        })
    }

    pub(super) fn open_spotlight(
        &mut self,
        run: &mut RunState,
        definitions: [u32; 2],
    ) -> Result<(), SpotlightError> {
        use SpotlightError::*;
        if !self.spotlight_available() {
            return Err(Unavailable);
        }
        self.require_current(run).map_err(WrongStage)?;
        if run.field().iter().all(Option::is_none) {
            return Err(NoFieldedUnit);
        }
        let options = [
            SpotlightOption::new(0, definitions[0])?,
            SpotlightOption::new(1, definitions[1])?,
        ];
        self.spotlights.get_or_insert_default().pending = Some(Draft {
            options,
            refresh_count: 0,
        });
        self.stage = RouteStage::SpotlightChoice;
        self.record_step(run);
        Ok(())
    }

    fn check_spotlight(
        &self,
        shown: &SpotlightSelection,
        expected: RouteStage,
    ) -> Result<(), SpotlightError> {
        self.require_stage(expected)
            .map_err(SpotlightError::WrongStage)?;
        if self.spotlight_selection().as_ref() != Some(shown) {
            return Err(SpotlightError::StaleSelection);
        }
        Ok(())
    }

    pub(super) fn switch_spotlight_view(
        &mut self,
        run: &mut RunState,
        shown: &SpotlightSelection,
        to_preparation: bool,
    ) -> Result<(), SpotlightError> {
        use RouteStage::{SpotlightChoice, SpotlightPreparation};
        let (from, to) = if to_preparation {
            (SpotlightChoice, SpotlightPreparation)
        } else {
            (SpotlightPreparation, SpotlightChoice)
        };
        self.check_spotlight(shown, from)?;
        self.stage = to;
        self.record_step(run);
        Ok(())
    }

    pub(super) fn refresh_spotlight(
        &mut self,
        run: &mut RunState,
        shown: &SpotlightSelection,
        slot: usize,
        replacement: u32,
    ) -> Result<(), SpotlightError> {
        use SpotlightError::*;
        self.check_spotlight(shown, RouteStage::SpotlightChoice)?;
        let state = self.spotlights.as_mut().ok_or(Unavailable)?;
        let draft = state.pending.as_mut().ok_or(Unavailable)?;
        let option = draft.options.get_mut(slot).ok_or(InvalidSlot)?;
        let next = shown
            .refresh_count
            .checked_add(1)
            .ok_or(RefreshCountOverflow)?;
        let replacement = SpotlightOption::new(1 + u64::from(next), replacement)?;
        let coins = run
            .coins()
            .checked_sub(shown.refresh_price)
            .ok_or(InsufficientCoins)?;
        *option = replacement;
        draft.refresh_count = next;
        if shown.free_refreshes > 0 {
            state.free_used += 1;
        }
        run.set_coins(coins);
        self.record_step(run);
        Ok(())
    }

    pub(super) fn choose_spotlight(
        &mut self,
        run: &mut RunState,
        shown: &SpotlightSelection,
        slot: usize,
        unit: UnitId,
    ) -> Result<ChosenSpotlight, SpotlightError> {
        use SpotlightError::*;
        self.check_spotlight(shown, RouteStage::SpotlightChoice)?;
        let option = shown.options.get(slot).ok_or(InvalidSlot)?;
        if !run.field().contains(&Some(unit)) {
            return Err(NotFielded);
        }
        let grant = ChosenSpotlight {
            node: self.current().id,
            unit,
            definition: option.definition,
            difficulty_increase: option.difficulty_increase,
        };
        let state = self.spotlights.as_mut().ok_or(Unavailable)?;
        state.history.push(grant);
        state.pending = None;
        self.stage = RouteStage::NodeEntered;
        self.record_step(run);
        Ok(grant)
    }
}
