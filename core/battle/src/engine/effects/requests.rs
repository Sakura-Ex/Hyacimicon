//! 普通请求由接收者执行，纯效果和额外战技由发起者执行。
use super::*;

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn cancel_ultimate(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
    ) -> Result<(), String> {
        for owner in self.targets(actor, action, target)? {
            if let Some(request) = self.pending.take_ultimate(owner) {
                let skill = request.action.map(|id| self.action_table(owner).get(id));
                self.abort_insert_action(owner, skill, request.primary_target)?;
            }
        }
        Ok(())
    }

    pub(super) fn request_operation(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        kind: RequestKind,
        id: Option<&str>,
        target: Target,
    ) -> Result<(), String> {
        match kind {
            RequestKind::InsertEffects => self.request_insert_effects(actor, id, target)?,
            RequestKind::ExtraSkill => self.request_extra_skill(actor, id, target)?,
            _ => {
                for recipient in self.targets(actor, action, target)? {
                    let summon = self
                        .summon_source(target)
                        .map(timeline::SummonCast::request);
                    let selected = match (id, summon) {
                        (None, _) => None,
                        (Some(name), Some(axis)) => {
                            // 传统召唤轴只持有自己的追击，槽位与主人的动作表独立。
                            if Some(self.summons[axis.id().0].action_name)
                                != self.listeners.names.lookup(name)
                            {
                                return Err(format!("unknown requested action {name}"));
                            }
                            Some(ActionId(0))
                        }
                        (Some(name), None) => {
                            let id = self.action_table(recipient).requested(name, kind)?;
                            Some(self.units[recipient].mapped_slot(id))
                        }
                    };
                    self.enqueue(Pending {
                        summon,
                        actor: recipient,
                        kind,
                        action: selected,
                        origin: Some(self.capture_insert(actor, None)),
                        primary_target: None,
                        target_policy: state::TargetPolicy::Normal,
                    })?;
                }
            }
        }
        Ok(())
    }
}
