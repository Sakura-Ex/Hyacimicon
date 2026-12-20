use super::*;

/// 技能填写星魂加级前的账号等级。默认采用 4.7 试用等级。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(default)
)]
pub struct AglaeaBuild {
    pub eidolons: u8,
    pub technique: bool,
    pub basic_level: u8,
    pub skill_level: u8,
    pub ultimate_level: u8,
    pub talent_level: u8,
    pub memosprite_skill_level: u8,
    pub memosprite_talent_level: u8,
    /// 至高之姿期间按双方速度提高攻击力。
    pub point_b1: bool,
    /// 衣匠消失时保留至多一层速度提高。
    pub point_b2: bool,
    /// 入战时能量补至上限的一半。
    pub point_b3: bool,
    /// 启用削韧时提供击破面板，阿格莱雅与衣匠共用。
    pub break_damage: Option<BreakDamage>,
}

impl Default for AglaeaBuild {
    fn default() -> Self {
        Self {
            eidolons: 0,
            technique: false,
            basic_level: 5,
            skill_level: 8,
            ultimate_level: 8,
            talent_level: 8,
            memosprite_skill_level: 5,
            memosprite_talent_level: 5,
            point_b1: true,
            point_b2: true,
            point_b3: true,
            break_damage: None,
        }
    }
}

impl AglaeaBuild {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.eidolons > 6
            || [
                self.basic_level,
                self.memosprite_skill_level,
                self.memosprite_talent_level,
            ]
            .iter()
            .any(|level| !(1..=6).contains(level))
            || [self.skill_level, self.ultimate_level, self.talent_level]
                .iter()
                .any(|level| !(1..=10).contains(level))
        {
            return Err("invalid Aglaea eidolon or skill level".into());
        }
        if let Some(b) = self.break_damage {
            if !b.level_multiplier.is_finite()
                || b.level_multiplier <= 0.
                || !b.stance_unit.is_finite()
                || b.stance_unit <= 0.
                || !b.break_effect.is_finite()
                || b.break_effect < 0.
            {
                return Err("invalid Aglaea break damage".into());
            }
        }
        Ok(())
    }
}

pub const AGLAEA_BASIC: &str = "aglaea.basic";
pub const AGLAEA_SKILL: &str = "aglaea.skill";
pub const AGLAEA_ULTIMATE: &str = "aglaea.ultimate";
pub const AGLAEA_ENHANCED_BASIC: &str = "aglaea.enhanced_basic";
pub const GARMENTMAKER_SKILL: &str = "garmentmaker.skill";

impl Scenario {
    fn install_aglaea(
        &mut self,
        owner: &str,
        stars: Option<u8>,
        build: AglaeaBuild,
    ) -> Result<(), String> {
        build.validate()?;
        let m = &mut self.mechanics;
        let i = self
            .allies
            .iter()
            .position(|u| u.id == owner)
            .ok_or("missing Aglaea")?;
        let unit = &self.allies[i];
        let e = build.eidolons;
        let id = format!("{owner}/garmentmaker");
        if owner.is_empty()
            || m.line_row(i) != Some(BattleRow::Front)
            || unit.max_energy != 350.
            || m.ultimate_resources.contains_key(owner)
            || m.aglaea.contains_key(owner)
            || m.memosprites
                .iter()
                .any(|s| s.owner == owner || s.unit.id == id)
            || m.memosprite_inheritance.contains_key(&id)
            || m.element_profiles.contains_key(&id)
            || self
                .allies
                .iter()
                .chain(self.waves.iter().flatten())
                .any(|u| u.id == id)
            || !(unit.actions.is_empty()
                || matches!(unit.actions.as_slice(),[a] if a.id=="wait" && (a.effects.is_empty() || matches!(a.effects.as_slice(),[Effect::Energy{amount:0.,target:Target::SelfUnit}]))))
        {
            return Err(format!("incompatible Aglaea configuration for {owner}"));
        }
        let panel = stars
            .map(|s| crate::currency_wars::characters::remembrance::aglaea::panel(s, e))
            .transpose()?;
        let (actions, skill) =
            crate::characters::remembrance::aglaea::actions(build, &id, unit.max_energy);
        let (hp_ratio, flat_hp) = build.sprite_hp();
        let mut stats = unit.stats.clone();
        stats.speed *= 0.35;
        stats.taunt = 125.;
        stats.max_hp = flat_hp;
        stats.attack = 0.;
        stats.defense = 0.;
        stats.crit_rate = 0.;
        stats.crit_damage = 0.;
        stats.damage_bonus = 0.;
        stats.defense_ignore = 0.;
        stats.resistance_penetration = 0.;
        let mut rules: Vec<_> = [
            InheritedStat::Attack,
            InheritedStat::Defense,
            InheritedStat::CritRate,
            InheritedStat::CritDamage,
            InheritedStat::DamageBonus,
            InheritedStat::DefenseIgnore,
            InheritedStat::ResistancePenetration,
            InheritedStat::BreakEffect,
        ]
        .into_iter()
        .map(|stat| MemospriteInheritance {
            stat,
            mode: InheritanceMode::Dynamic,
            ratio: 1.,
        })
        .collect();
        rules.push(MemospriteInheritance {
            stat: InheritedStat::MaxHp,
            mode: InheritanceMode::Dynamic,
            ratio: hp_ratio,
        });
        let slot = m
            .ally_positions
            .iter()
            .chain(m.memosprites.iter().map(|s| &s.position))
            .filter_map(|p| match p {
                BattlePosition::Line { slot, .. } => Some(*slot),
                _ => None,
            })
            .max()
            .map_or(self.allies.len().max(8), |n| {
                self.allies.len().max(n.saturating_add(1))
            });
        if let Some(panel) = panel {
            if m.currency_wars.is_empty() {
                m.currency_wars
                    .resize(self.allies.len(), CurrencyWarsPanel::default());
            }
            let p = m.currency_wars.get_mut(i).ok_or("missing Aglaea panel")?;
            p.front.base = panel.front.base;
            p.row = BattleRow::Front;
            p.eidolons = e;
            p.base_correction = panel.base_correction;
            p.correction_per_eidolon = panel.correction_per_eidolon;
        }
        use crate::elements::{Element, ElementProfile};
        let blank = || ElementProfile {
            damage_bonus: Default::default(),
            resistance: Default::default(),
        };
        let profile = m.element_profiles.entry(owner.into()).or_insert_with(blank);
        profile.damage_bonus.entry(Element::Thunder).or_insert(0.);
        let sprite_profile = profile.clone();
        m.element_profiles.insert(id.clone(), sprite_profile);
        for foe in self.waves.iter().flatten() {
            m.element_profiles
                .entry(foe.id.clone())
                .or_insert_with(blank)
                .resistance
                .entry(Element::Thunder)
                .or_insert(foe.stats.resistance);
        }
        m.memosprite_inheritance.insert(id.clone(), rules);
        m.automatic_allies.insert(id.clone());
        m.memosprites.push(Memosprite {
            owner: owner.into(),
            unit: Unit {
                id,
                initial_hp: stats.max_hp,
                stats,
                initial_energy: 0.,
                max_energy: 0.,
                revival: None,
                actions: vec![skill],
            },
            position: BattlePosition::Line {
                row: BattleRow::Front,
                slot,
            },
            dismiss_on_owner_death: true,
            currency_wars: m.currency_wars.get(i).cloned(),
        });
        m.aglaea.insert(owner.into(), (build, stars));
        if stars.is_some() && self.allies[i].initial_energy == 0. {
            self.allies[i].initial_energy = 330.;
        }
        self.allies[i].actions = actions;
        Ok(())
    }
    pub fn add_aglaea(&mut self, owner: &str, stars: u8, build: AglaeaBuild) -> Result<(), String> {
        if !(1..=3).contains(&stars) {
            return Err("Aglaea requires 1 to 3 stars".into());
        }
        self.install_aglaea(owner, Some(stars), build)
    }

    pub fn add_base_aglaea(&mut self, owner: &str, build: AglaeaBuild) -> Result<(), String> {
        self.install_aglaea(owner, None, build)
    }
}
