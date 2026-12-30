//! 按当前战斗实例查询归属。形态沿用原主的阵容身份，忆灵保留自己的规则编号。
//! 联合攻击和追击在发起时查询搭档，治疗按直接目标判断来源，再向生命池写入。
//! 查询结果只供当前步骤使用，重召或转交控制权后由新的实例和轴重新解析。
use super::*;

/// 只有临时形态和忆灵能代表原主治疗。敌方召唤关系与共享生命分别查询。
#[derive(Clone, Copy)]
enum UnitOrigin {
    Independent,
    Form(UnitId),
    Memosprite(UnitId),
}

/// 追击可在搭档缺席时按声明检查动作，实际出手必须使用场上实例。
pub(in crate::engine) struct LinkedPartner {
    pub(in crate::engine) template: UnitId,
    pub(in crate::engine) active: Option<UnitId>,
}

/// 受疗属性取自直接目标，损益和生命变化事件归入共享池主体。
#[derive(Clone, Copy)]
pub(in crate::engine) struct HealthTarget {
    pub(in crate::engine) direct: UnitId,
    pub(in crate::engine) pool: UnitId,
}

impl HealthTarget {
    /// 直接受疗者和主体都要允许治疗。同一单位仅检查一次。
    pub(in crate::engine) fn accepts_healing<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        let accepts = |id: UnitId| {
            !state.units[id]
                .modifiers
                .restricted(Permission::ReceiveHealing)
        };
        accepts(self.direct) && (self.direct == self.pool || accepts(self.pool))
    }

    /// 归零等待救援时仍保留主从关系。共用血条的其他部位仍算他人。
    pub(in crate::engine) fn healed_by_other<F: DamageFormula>(
        self,
        state: &State<'_, F>,
        healer: UnitId,
    ) -> bool {
        healer != self.direct && state.declared_ally_owner(healer) != Some(self.direct)
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn health_target(&self, direct: UnitId) -> HealthTarget {
        HealthTarget {
            direct,
            pool: self.units[direct].hp_owner().unwrap_or(direct),
        }
    }

    pub(in crate::engine) fn hp_recipient(&self, id: UnitId) -> UnitId {
        self.health_target(id).pool
    }

    /// 预留表按声明编号索引。退场和重召的实例可指向同一份声明。
    fn sprite_owner_by_template(&self, template: UnitId) -> Option<UnitId> {
        memosprites::template(self.rules(), template).map(|(_, sprite)| sprite.owner)
    }

    fn unit_origin(&self, actor: UnitId) -> UnitOrigin {
        if let Some(owner) = self.units[actor].form_owner {
            UnitOrigin::Form(owner)
        } else if let Some(owner) = self.sprite_owner_by_template(self.rule_id(actor)) {
            UnitOrigin::Memosprite(owner)
        } else {
            UnitOrigin::Independent
        }
    }

    /// 光环和治疗都按形态、忆灵的声明原主判断，包括正在等待救援的主人。
    pub(in crate::engine) fn declared_ally_owner(&self, actor: UnitId) -> Option<UnitId> {
        match self.unit_origin(actor) {
            UnitOrigin::Independent => None,
            UnitOrigin::Form(owner) | UnitOrigin::Memosprite(owner) => Some(owner),
        }
    }

    /// 阵容和队伍配置按原主查找。独立单位与忆灵沿用自己的规则编号。
    pub(in crate::engine) fn owner_id(&self, actor: UnitId) -> UnitId {
        match self.unit_origin(actor) {
            UnitOrigin::Form(owner) => owner,
            _ => self.rule_id(actor),
        }
    }

    /// 声明关系在主人归零后仍然可查。
    pub(in crate::engine) fn declared_memosprite_owner(&self, actor: UnitId) -> Option<UnitId> {
        match self.unit_origin(actor) {
            UnitOrigin::Memosprite(owner) => Some(owner),
            _ => None,
        }
    }

    /// 普通选人和面板继承要求主人当前存活。
    pub(in crate::engine) fn memosprite_owner(&self, actor: UnitId) -> Option<UnitId> {
        self.declared_memosprite_owner(actor)
            .filter(|owner| self.units[*owner].alive())
    }

    /// 行动提前和状态归属按存活的忆灵主人合并，其余情况保留当前实例。
    pub(in crate::engine) fn memosprite_owner_or_self(&self, actor: UnitId) -> UnitId {
        self.memosprite_owner(actor).unwrap_or(actor)
    }

    /// 按该侧在场顺序找存活实例，避免把预留模板的编号当作运行时编号。
    fn living_by_template(&self, ally: bool, template: UnitId) -> Option<UnitId> {
        self.living_side(ally)
            .find(|&id| self.rule_id(id) == template)
    }

    /// 敌方预留表声明召唤者。共用生命由部位另行登记，治疗归属仍然独立。
    pub(in crate::engine) fn enemy_summoner(&self, child: UnitId) -> Option<UnitId> {
        let owner = *self.rules().enemy_reserves.get(&self.rule_id(child))?;
        self.living_by_template(false, owner)
    }

    /// 按声明确认双向搭档，按在场实例决定本次能否联动。无效的请求者和未知声明报错。
    pub(in crate::engine) fn linked_partner(
        &self,
        actor: UnitId,
        memosprite: UnitId,
        operation: &str,
    ) -> Result<LinkedPartner, String> {
        let owner = self
            .sprite_owner_by_template(memosprite)
            .ok_or_else(|| format!("unknown memosprite {memosprite:?} for {operation}"))?;
        let requester = &self.units[actor];
        let template = if actor.index() < self.input.allies.len() && requester.spec.rule_id == owner
        {
            memosprite
        } else if requester.ally && requester.spec.rule_id == memosprite {
            owner
        } else {
            return Err(format!(
                "invalid {operation} requester {:?} for memosprite {memosprite:?}",
                requester.spec.rule_id
            ));
        };
        let active = if requester.alive() && requester.position.is_some() {
            self.living_by_template(true, template)
        } else {
            None
        };
        Ok(LinkedPartner { template, active })
    }
}
