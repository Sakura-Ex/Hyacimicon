//! 施放保存初始中心，实际选区在第一次遍历前固定。插入请求可以共享已经冻结的名单。
use super::*;

#[derive(Clone)]
pub(in crate::engine) struct SkillSnapshot {
    pub(in crate::engine) attacker: UnitLife,
    pub(in crate::engine) trigger: UnitLife,
    pub(in crate::engine) flags: u32,
    pub(in crate::engine) attack: Option<u64>,
    pub(in crate::engine) primary: Option<UnitLife>,
    pub(in crate::engine) anchor: Option<BattlePosition>,
    pub(in crate::engine) selected: Option<Arc<[UnitLife]>>,
}

impl SkillSnapshot {
    pub(in crate::engine) fn targets(&self) -> &[UnitLife] {
        self.selected.as_deref().unwrap_or(self.primary.as_slice())
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn open_skill_snapshot(
        &mut self,
        actor: UnitId,
        insert: Option<Arc<InsertOrigin>>,
    ) {
        let primary = self.bound_target();
        let caster = self.unit_life(actor);
        let skill = SkillSnapshot {
            attacker: caster,
            trigger: insert.as_ref().map_or(caster, |origin| origin.requester),
            flags: 0,
            attack: None,
            primary: primary.map(|i| self.unit_life(i)),
            anchor: primary.and_then(|i| self.units[i].position),
            selected: None,
        };
        self.cast = CastContext {
            id: Some(self.cast_serial),
            insert,
            skill: Some(skill),
            ..Default::default()
        };
    }

    pub(in crate::engine) fn skill_snapshot(&self) -> Result<&SkillSnapshot, String> {
        self.cast
            .skill
            .as_ref()
            .ok_or_else(|| "missing skill snapshot".into())
    }

    /// 受控动作到首次读取时才提交主目标；分段重选保留原中心。
    pub(in crate::engine) fn bind_skill_primary(&mut self, primary: Option<UnitId>) {
        let Some(id) = primary else { return };
        let life = self.unit_life(id);
        if let Some(skill) = self
            .cast
            .skill
            .as_mut()
            .filter(|s| s.selected.is_none() && s.primary.is_none())
        {
            skill.primary = Some(life);
            skill.anchor = self.units[id].position;
        }
    }

    /// 在首次攻击开始通知前绑定。嵌套响应和附伤不能覆盖当前施放的身份。
    pub(in crate::engine) fn bind_skill_attack(&mut self, actor: UnitId) {
        if self.event_depth == 0 {
            let attacker = self.unit_life(actor);
            if let Some(skill) = self.cast.skill.as_mut().filter(|s| s.attack.is_none()) {
                skill.attacker = attacker;
                skill.attack = self.attack.snapshot().map(|a| a.id);
            }
        }
    }
}
