//! 每次施放只在这里交回选招权或完成动作。费用和开始事件由首次进入负责。

use super::*;

/// 本段脚本交回的执行位置。子动作无法直接发布动作结束事件。
#[must_use]
pub(super) enum CastProgress {
    Complete,
    Waiting(Segment),
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 普通施放、分段回合和终结技共用一次授权。副本已完成时，原动作可能无需再执行。
    pub(super) fn run_cast(
        &mut self,
        cast: AuthorizedCast<'a>,
        body: impl FnOnce(&mut Self) -> Result<CastProgress, String>,
    ) -> Result<CastStart, String> {
        let (actor, action, summon) = (cast.actor, cast.definition, cast.source.summon());
        let start = self.try_begin_action(cast)?;
        if matches!(start, CastStart::Started) {
            self.run_cast_part(actor, action, summon, body)?;
        }
        Ok(start)
    }

    /// 已提交的选人或子动作输入只消费一次。继续使用起手动作的攻击帧和费用记录。
    pub(super) fn resume_cast(
        &mut self,
        body: impl FnOnce(&mut Self, Segment) -> Result<CastProgress, String>,
    ) -> Result<(), String> {
        let segment = self.segment.take().ok_or("missing action segment")?;
        let actor = segment.actor;
        let action = self
            .caster_action(actor)
            .ok_or("missing active segment owner")?
            .definition;
        self.run_cast_part(actor, action, None, |state| body(state, segment))
    }

    /// 选段和领取动作收益都要求原施放者仍在场。
    pub(super) fn cast_owner_alive(&self, actor: UnitId) -> bool {
        self.current_action.map_or_else(
            || self.units[actor].alive(),
            |active| active.actor() == actor && active.executor.living(self),
        )
    }

    /// 在首段、续段和副本进入前复查原执行者。已经进入的列表按脚本约定执行到返回点。
    /// 失去执行权时保留扣款与已确认的命中，跳过新一段并结清本次动作。
    pub(super) fn run_cast_part(
        &mut self,
        actor: UnitId,
        action: &'a Action,
        summon: Option<SummonId>,
        body: impl FnOnce(&mut Self) -> Result<CastProgress, String>,
    ) -> Result<(), String> {
        let progress = if self.cast_is_current() {
            self.cast.position = state::CastPosition::Body;
            let result = body(self);
            self.cast.position = state::CastPosition::Outside;
            result?
        } else {
            CastProgress::Complete
        };
        match progress {
            CastProgress::Waiting(segment) if self.cast_owner_alive(actor) => {
                self.segment = Some(segment);
                Ok(())
            }
            CastProgress::Waiting(_) | CastProgress::Complete => {
                self.finish_action(actor, action, summon)
            }
        }
    }

    fn finish_action(
        &mut self,
        actor: UnitId,
        action: &'a Action,
        summon: Option<SummonId>,
    ) -> Result<(), String> {
        let origin = action.lifecycle_name().into();
        self.close_cast_deaths(origin)?;
        self.finish_action_attack(actor, origin)?;
        self.resolve_action_targets(actor, origin)?;
        self.current_summon = None;
        let source = resources::ResourceOrigin::Action;
        if self.cast_owner_alive(actor) {
            self.change_points(
                actor,
                origin,
                f64::from(action.sp_gain),
                TargetSide::Friendly,
                source,
            )?;
        }
        if action.energy_gain != 0.0 && self.cast_owner_alive(actor) {
            self.change_energy(actor, actor, origin, action.energy_gain, source)?;
        }
        self.character_end(actor, action, summon.is_none())?;
        self.close_action_events(actor.into(), origin)?;
        trace!(
            self,
            "action_end",
            self.execution_source(actor, summon),
            None,
            action.id.as_str()
        );
        self.release_action_targets();
        self.resisted_controls.clear();
        self.protected_allies.clear();
        self.current_action = None;
        self.cast = Default::default();
        self.attack.clear_action();
        // 欢愉时刻先记录下一位施放者，再把转阶段交给战场边界。
        if self.independents.moment_damage.is_some() {
            return Ok(());
        }
        self.settle_enemy_phases()
    }
}
