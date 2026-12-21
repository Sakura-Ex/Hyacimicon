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
        Self::from_levels(SkillLevels::default(), Traces::default())
    }
}

impl AglaeaBuild {
    fn from_levels(l: SkillLevels, traces: Traces) -> Self {
        Self {
            eidolons: 0,
            technique: false,
            basic_level: l.basic,
            skill_level: l.skill,
            ultimate_level: l.ultimate,
            talent_level: l.talent,
            memosprite_skill_level: l.memosprite_skill,
            memosprite_talent_level: l.memosprite_talent,
            point_b1: traces.b1,
            point_b2: traces.b2,
            point_b3: traces.b3,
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
            b.validate_panel()?;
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
    pub(super) fn lineup_aglaea(
        &mut self,
        i: usize,
        input: &CharacterBuild,
        reg: &CharacterRegistration,
        _: &mut super::lineup::Team,
    ) -> Result<(), String> {
        let build = AglaeaBuild {
            eidolons: input.eidolons,
            technique: input.technique,
            break_damage: input.break_damage,
            ..AglaeaBuild::from_levels(input.levels, input.traces)
        };
        let stars = (reg.form != CharacterForm::Base).then_some(input.stars);
        self.install_aglaea(&input.owner, stars, build, Some(i))
    }

    fn install_aglaea(
        &mut self,
        owner: &str,
        stars: Option<u8>,
        build: AglaeaBuild,
        prepared: Option<usize>,
    ) -> Result<(), String> {
        build.validate()?;
        let m = &mut self.mechanics;
        let i = prepared
            .or_else(|| self.allies.iter().position(|u| u.id == owner))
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
            || m.traditional_summons.iter().any(|s| s.id == id)
            || m.opening_battle_event.as_ref().is_some_and(|s| s.id == id)
            || m.starskiff.as_ref().is_some_and(|s| s.id == id)
            || m.memosprite_inheritance.contains_key(&id)
            || m.element_profiles.contains_key(&id)
            || self
                .allies
                .iter()
                .chain(self.waves.iter().flatten())
                .any(|u| u.id == id)
            || !(unit.actions.is_empty() || super::lineup::waiting(&unit.actions))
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
                m.currency_wars = (0..self.allies.len())
                    .map(|index| CurrencyWarsPanel {
                        row: m.ally_row(index),
                        ..Default::default()
                    })
                    .collect();
            }
            let p = m.currency_wars.get_mut(i).ok_or("missing Aglaea panel")?;
            p.front.base = panel.front.base;
            p.row = BattleRow::Front;
            p.eidolons = e;
            p.base_correction = panel.base_correction;
            p.correction_per_eidolon = panel.correction_per_eidolon;
        }
        if prepared.is_none() {
            self.prepare_element(i, crate::elements::Element::Thunder);
            if stars.is_some() && self.allies[i].initial_energy == 0. {
                self.allies[i].initial_energy = 330.;
            }
        }
        let m = &mut self.mechanics;
        let sprite_profile = m.element_profiles[owner].clone();
        m.element_profiles.insert(id.clone(), sprite_profile);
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
        self.allies[i].actions = actions;
        Ok(())
    }
    pub fn add_aglaea(&mut self, owner: &str, stars: u8, build: AglaeaBuild) -> Result<(), String> {
        self.assemble_individual(|scene| {
            if !(1..=3).contains(&stars) {
                return Err("Aglaea requires 1 to 3 stars".into());
            }
            scene.install_aglaea(owner, Some(stars), build, None)
        })
    }

    pub fn add_base_aglaea(&mut self, owner: &str, build: AglaeaBuild) -> Result<(), String> {
        self.assemble_individual(|scene| scene.install_aglaea(owner, None, build, None))
    }
}
