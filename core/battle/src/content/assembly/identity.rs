//! 入场时一次确定队员、各波敌人、忆灵和变身实体的身份。
//! 转化前的编号只用于读取输入。安装回调看到的都是留场后的编号。
use super::*;
use std::collections::{BTreeMap, BTreeSet};

mod rules;

/// 角色安装和跨角色联动按主人查询首次入场的实体。
pub(super) struct Entities {
    pub(super) memosprites: BTreeMap<UnitId, UnitId>,
    pub(super) transformations: BTreeMap<UnitId, UnitId>,
}

/// 按转化前的单位表顺序记录去向。移除的队员没有后继，未参战者只保留阵容位置。
pub(super) struct Rebinding {
    input_allies: usize,
    ids: Vec<Option<UnitId>>,
}

impl Rebinding {
    pub(super) fn new(input_allies: usize, retained: &[Unit]) -> Self {
        let mut ids = vec![None; input_allies];
        for (index, unit) in retained.iter().enumerate() {
            ids[unit.id.index()] = Some(UnitId(index));
        }
        Self { input_allies, ids }
    }

    /// 调用前已按原始阵容检查配置下标和重复绑定。
    pub(super) fn rebind_build(&self, build: &mut CharacterBuild) -> bool {
        let Some(owner) = self.ids[build.owner.index()] else {
            return false;
        };
        build.owner = owner;
        true
    }

    fn lookup(&self, old: UnitId) -> Result<Option<UnitId>, String> {
        self.ids
            .get(old.index())
            .copied()
            .ok_or_else(|| format!("unknown lineup reference {old:?}"))
    }

    fn required(&self, old: UnitId) -> Result<UnitId, String> {
        self.lookup(old)?
            .ok_or_else(|| format!("unavailable lineup reference {old:?}"))
    }

    fn map<T>(&self, values: &mut BTreeMap<UnitId, T>) -> Result<(), String> {
        for (old, value) in std::mem::take(values) {
            if let Some(id) = self.lookup(old)? {
                values.insert(id, value);
            }
        }
        Ok(())
    }

    fn set(&self, values: &mut BTreeSet<UnitId>) -> Result<(), String> {
        for old in std::mem::take(values) {
            if let Some(id) = self.lookup(old)? {
                values.insert(id);
            }
        }
        Ok(())
    }

    fn list(&self, values: &mut Vec<UnitId>) -> Result<(), String> {
        *values = values
            .iter()
            .filter_map(|&old| self.lookup(old).transpose())
            .collect::<Result<_, _>>()?;
        Ok(())
    }

    fn moment(&self, moment: &mut AhaMoment) -> Result<(), String> {
        self.map(&mut moment.elation)?;
        if let Some(id) = moment.bonus_source {
            moment.bonus_source = self.lookup(id)?;
        }
        for mut performer in std::mem::take(&mut moment.performers) {
            if let Some(owner) = self.lookup(performer.owner)? {
                performer.owner = owner;
                moment.performers.push(performer);
            }
        }
        Ok(())
    }

    /// 双龙吟允许饮月留在羁绊位。其余队伍效果只绑定实际参战者。
    fn bind_allies(&mut self, scene: &mut Scenario, team: &mut TeamBuild) -> Result<(), String> {
        if let Some(pair) = &mut team.twin_dragons {
            match (self.lookup(pair.imbibitor)?, self.lookup(pair.companion)?) {
                (Some(imbibitor), Some(companion)) => {
                    pair.imbibitor = imbibitor;
                    pair.companion = companion;
                }
                _ => team.twin_dragons = None,
            }
        }
        let m = &mut scene.mechanics;
        for (index, unit) in scene.allies.iter_mut().enumerate() {
            let old = unit.id;
            unit.id = UnitId(index);
            if m.roster_only.contains(&index) {
                self.ids[old.index()] = None;
            }
        }
        if let Some(owner) = team.initiator {
            team.initiator = self.lookup(owner)?;
        }
        self.map(&mut team.scores)?;
        self.map(&mut team.member_traits)?;
        if let Some(moment) = &mut team.moment {
            self.moment(moment)?;
        }
        if let Some(mut moment) = m.aha_moment.take() {
            let had_performers = !moment.performers.is_empty();
            self.moment(&mut moment)?;
            if had_performers && moment.performers.is_empty() && m.finale.is_none() {
                // 旧参演者全部离场时，保留共享参数供新角色登记。显式队伍配置优先。
                team.moment.get_or_insert(moment);
            } else {
                // 原本就空的场景时刻仍须接受最终校验。
                m.aha_moment = Some(moment);
            }
        }
        for summon in &mut m.traditional_summons {
            summon.owner = self.required(summon.owner)?;
        }
        for sprite in &mut m.memosprites {
            sprite.owner = self.required(sprite.owner)?;
        }
        if let Some(fleet) = &mut m.starskiff {
            self.list(&mut fleet.members)?;
            if fleet.members.is_empty() {
                return Err("starskiff needs at least one fleet member after rebinding".into());
            }
        }
        if let Some(star) = &mut m.finale {
            star.owner = self.required(star.owner)?;
            if let Some(designation) = &mut star.designation {
                self.map(&mut designation.weights)?;
                self.map(&mut designation.elements)?;
            }
        }
        let characters = &mut m.characters;
        self.map(&mut characters.links)?;
        #[cfg(feature = "diagnostics")]
        self.map(&mut characters.names)?;
        if let Some((owner, _)) = &mut characters.aventurine_sp {
            *owner = self.required(*owner)?;
        }
        if let Some((owner, _)) = &mut characters.silver_wolf_999 {
            *owner = self.required(*owner)?;
        }
        if let Some((owner, _)) = &mut characters.evanescia {
            *owner = self.required(*owner)?;
        }
        if let Some(kit) = &mut characters.yao_guang {
            kit.owner = self.required(kit.owner)?;
            self.map(&mut kit.ally_elements)?;
        }
        Ok(())
    }

    /// 在首个角色回调前分配全队实体。保留手写忆灵的顺序，新增忆灵按安装顺序追加。
    /// 已有变身与新增变身一起按主人排序，因此插入忆灵也会移动手写变身及其关联规则。
    pub(super) fn bind(
        mut self,
        scene: &mut Scenario,
        team: &mut TeamBuild,
        registered: impl Iterator<Item = (UnitId, &'static CharacterRegistration)>,
    ) -> Result<Entities, String> {
        self.bind_allies(scene, team)?;
        let m = &mut scene.mechanics;
        for (old, form) in std::mem::take(&mut m.transformations) {
            m.transformations.insert(self.required(old)?, form);
        }
        let mut forms: BTreeSet<_> = m.transformations.keys().copied().collect();
        let mut next = scene.allies.len();
        for unit in scene
            .waves
            .iter_mut()
            .flatten()
            .chain(m.memosprites.iter_mut().map(|s| &mut s.unit))
        {
            unit.id = UnitId(next);
            self.ids.push(Some(unit.id));
            next += 1;
        }
        let mut memosprites = BTreeMap::new();
        for (owner, reg) in registered {
            if reg.path == Some(CharacterPath::Remembrance) {
                let id = UnitId(next);
                memosprites.insert(owner, id);
                next += 1;
            }
            if reg.installs_transformation(m.ally_row(owner.index())) && !forms.insert(owner) {
                return Err(format!("conflicting Phainon transformation for {owner:?}"));
            }
        }
        let transformations: BTreeMap<_, _> = forms
            .into_iter()
            .enumerate()
            .map(|(i, owner)| (owner, UnitId(next + i)))
            .collect();
        // 输入表中已有的变身占据原有编号。角色新增实体的预引用接在手写实体之后。
        for (&owner, form) in &mut m.transformations {
            form.entity_id = transformations[&owner];
            self.ids.push(Some(form.entity_id));
        }
        self.ids.extend(memosprites.values().copied().map(Some));
        for (&owner, &id) in &transformations {
            if !m.transformations.contains_key(&owner) {
                self.ids.push(Some(id));
            }
        }
        self.bind_rules(scene)?;
        Ok(Entities {
            memosprites,
            transformations,
        })
    }
}
