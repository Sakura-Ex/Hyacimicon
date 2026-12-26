//! 友方和敌方沿用场景编号。角色新增忆灵时，按最终实体顺序调整变身引用。
use super::*;
use std::collections::{BTreeMap, BTreeSet};

mod rules;

/// 角色安装和跨角色联动按主人查询首次入场的实体。
pub(super) struct Entities {
    pub(super) memosprites: BTreeMap<UnitId, UnitId>,
    pub(super) transformations: BTreeMap<UnitId, UnitId>,
}

/// 仅羁绊成员保留位置但不参与战斗。新增实体可能改变手写变身在表中的下标。
struct Rebinding {
    input_allies: usize,
    ids: Vec<Option<UnitId>>,
}

impl Rebinding {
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
        if let Some(owner) = team.initiator {
            team.initiator = self.lookup(owner)?;
        }
        self.map(&mut team.scores)?;
        if let Some(master) = team.march_7th_hunt_master {
            team.march_7th_hunt_master = Some(self.required(master)?);
        }
        if let Some(target) = team.cerydra_target {
            team.cerydra_target = Some(self.required(target)?);
        }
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
        Ok(())
    }
}

impl Entities {
    /// 在首个角色回调前分配全队实体。保留手写忆灵的顺序，新增忆灵按安装顺序追加。
    /// 已有变身与新增变身一起按主人排序，因此插入忆灵也会移动手写变身及其关联规则。
    pub(super) fn bind(
        scene: &mut Scenario,
        team: &mut TeamBuild,
        registered: impl Iterator<Item = (UnitId, &'static CharacterRegistration)>,
    ) -> Result<Entities, String> {
        let input_allies = scene.allies.len();
        let mut next = input_allies
            + scene.waves.iter().map(Vec::len).sum::<usize>()
            + scene.mechanics.memosprites.len();
        let mut refs = Rebinding {
            input_allies,
            ids: (0..input_allies)
                .map(|i| scene.is_participant(i).then_some(UnitId(i)))
                .collect(),
        };
        refs.bind_allies(scene, team)?;
        let m = &mut scene.mechanics;
        let mut forms = BTreeSet::new();
        for &owner in m.transformations.keys() {
            forms.insert(refs.required(owner)?);
        }
        refs.ids
            .extend((input_allies..next).map(|i| Some(UnitId(i))));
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
            refs.ids.push(Some(form.entity_id));
        }
        refs.ids.extend(memosprites.values().copied().map(Some));
        for (&owner, &id) in &transformations {
            if !m.transformations.contains_key(&owner) {
                refs.ids.push(Some(id));
            }
        }
        refs.bind_rules(scene)?;
        Ok(Entities {
            memosprites,
            transformations,
        })
    }
}
