//! 自然回合和嵌套的额外回合分别持有准备输入、续选和资源。只有当前层能恢复或收尾。
use super::NaturalTurn;
use crate::engine::*;

#[derive(Clone, Default)]
struct TurnData<'a> {
    spent: u32,
    preparations: Vec<(&'a Action, u8)>,
    tier: u8,
    // 本次动作申请续选，动作结束后才转为等待恢复的选招点。
    reselect: bool,
    resume: Option<Selection>,
}

#[derive(Clone, Copy)]
struct Selection {
    assist: bool,
}

#[derive(Clone)]
struct ExtraTurn<'a> {
    owner: UnitId,
    data: TurnData<'a>,
    credit: Option<elation::TurnCredit>,
    closing: bool,
}

#[derive(Clone, Default)]
pub(in crate::engine) struct TurnStack<'a> {
    pub(super) natural: Option<NaturalTurn>,
    base: TurnData<'a>,
    extra: Vec<ExtraTurn<'a>>,
}

impl<'a> TurnStack<'a> {
    fn current(&self) -> &TurnData<'a> {
        self.extra.last().map_or(&self.base, |turn| &turn.data)
    }

    fn current_mut(&mut self) -> &mut TurnData<'a> {
        self.extra
            .last_mut()
            .map_or(&mut self.base, |turn| &mut turn.data)
    }

    pub(super) fn start_natural(&mut self, turn: NaturalTurn) {
        self.natural = Some(turn);
        self.base = TurnData::default();
    }

    pub(in crate::engine) fn actor(&self) -> Option<UnitId> {
        self.extra
            .last()
            .map(|turn| turn.owner)
            .or_else(|| self.natural.map(NaturalTurn::actor))
    }

    pub(in crate::engine) fn spent(&self) -> Option<u32> {
        self.actor().map(|_| self.current().spent)
    }

    pub(in crate::engine) fn record_spent(&mut self, amount: u32) {
        if self.actor().is_some() {
            self.current_mut().spent += amount;
        }
    }

    pub(in crate::engine) fn preparations(&self) -> &[(&'a Action, u8)] {
        &self.current().preparations
    }

    pub(in crate::engine) fn record_preparation(&mut self, action: &'a Action) {
        let uses = &mut self.current_mut().preparations;
        // 次数上限按动作独立计，面板沿用最近一次准备输入的权限。
        let used = uses
            .iter()
            .position(|(skill, _)| std::ptr::eq(*skill, action))
            .map_or(0, |index| uses.swap_remove(index).1);
        uses.push((action, used + 1));
    }

    pub(in crate::engine) fn tier(&self, point: DecisionPoint) -> u8 {
        if point == DecisionPoint::ExtraTurn {
            self.extra.last().map_or(0, |turn| turn.data.tier)
        } else {
            self.base.tier
        }
    }

    pub(in crate::engine) fn change_tier(&mut self, enhance: bool) {
        let tier = &mut self.current_mut().tier;
        *tier = if enhance { *tier + 1 } else { 0 };
    }

    pub(in crate::engine) fn request_reselection(&mut self) {
        self.current_mut().reselect = true;
    }
    pub(in crate::engine) fn clear_reselection(&mut self) {
        self.current_mut().reselect = false;
    }

    pub(in crate::engine) fn save_selection(&mut self, assist: bool) {
        self.current_mut().resume = Some(Selection { assist });
    }

    pub(in crate::engine) fn finish_cast(&mut self, assist: bool) -> bool {
        let again = std::mem::take(&mut self.current_mut().reselect);
        if again {
            self.save_selection(assist);
        }
        again
    }

    /// 被打断的外层仍影响插队优先级。实际续选只能从当前层取出。
    pub(in crate::engine) fn has_continuation(&self) -> bool {
        self.base.resume.is_some() || self.extra.iter().any(|turn| turn.data.resume.is_some())
    }

    pub(in crate::engine) fn continuation(&self) -> Option<(DecisionPoint, UnitId, bool)> {
        let resume = self.current().resume?;
        let point = if self.extra.is_empty() {
            DecisionPoint::NormalTurn
        } else {
            DecisionPoint::ExtraTurn
        };
        Some((point, self.actor()?, resume.assist))
    }

    pub(in crate::engine) fn take_continuation(&mut self) -> Option<(DecisionPoint, UnitId, bool)> {
        let continuation = self.continuation()?;
        self.current_mut().resume = None;
        Some(continuation)
    }

    pub(in crate::engine) fn selection_owner(&self) -> Option<UnitId> {
        if self.closing() {
            return None;
        }
        if let Some(turn) = self.extra.last() {
            return Some(turn.owner);
        }
        self.natural
            .filter(|turn| turn.selecting() || self.base.resume.is_some())
            .map(NaturalTurn::actor)
    }

    pub(in crate::engine) fn closing(&self) -> bool {
        self.extra.last().is_some_and(|turn| turn.closing)
    }

    /// 最内层保存主人直到结束通知完成。等待期间允许队首终结技先行。
    pub(in crate::engine) fn request_close(&mut self) -> Result<UnitId, String> {
        let turn = self
            .extra
            .last_mut()
            .filter(|turn| !turn.closing)
            .ok_or("missing open extra turn")?;
        turn.closing = true;
        Ok(turn.owner)
    }

    pub(in crate::engine) fn interrupt(&mut self) {
        self.extra.clear();
        self.base.resume = None;
    }

    pub(in crate::engine) fn current_credit(&mut self) -> Option<&mut Option<elation::TurnCredit>> {
        self.extra.last_mut().map(|turn| &mut turn.credit)
    }

    pub(in crate::engine) fn credits(
        &self,
    ) -> impl Iterator<Item = (UnitId, &elation::TurnCredit)> {
        self.extra
            .iter()
            .filter_map(|turn| Some((turn.owner, turn.credit.as_ref()?)))
    }

    pub(in crate::engine) fn credits_mut(
        &mut self,
    ) -> impl DoubleEndedIterator<Item = (UnitId, &mut Option<elation::TurnCredit>)> + use<'_, 'a>
    {
        self.extra
            .iter_mut()
            .map(|turn| (turn.owner, &mut turn.credit))
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn open_extra_turn(
        &mut self,
        actor: UnitId,
        policy: state::TargetPolicy,
    ) -> Result<(), String> {
        self.turns.extra.push(ExtraTurn {
            owner: actor,
            data: TurnData::default(),
            credit: None,
            closing: false,
        });
        if let state::TargetPolicy::ElationTurn { source, bonus } = policy {
            self.start_elation_turn(source, actor, bonus)?;
        }
        self.dispatch(BattleEvent::ExtraTurnStart, Some(actor), None)
    }

    pub(in crate::engine) fn finish_closing_turn(&mut self) -> Result<bool, String> {
        let Some(turn) = self.turns.extra.last_mut().filter(|turn| turn.closing) else {
            return Ok(false);
        };
        let owner = turn.owner;
        turn.closing = false;
        self.dispatch(BattleEvent::ExtraTurnEnd, Some(owner), None)?;
        let turn = self.turns.extra.pop().ok_or("missing extra turn")?;
        debug_assert_eq!(turn.owner, owner);
        if let Some(credit) = turn.credit {
            self.finish_elation_turn(owner, credit)?;
        }
        Ok(true)
    }
}
