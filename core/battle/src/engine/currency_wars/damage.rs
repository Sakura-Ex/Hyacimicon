//! 开战时计算专属倍率，增幅变动后在下一次命中前重算来源角色。
use crate::engine::*;
use state::CombatUnit;
use InheritedCurrencyWarsStat as Stat;

fn inherit(
    panel: &mut CurrencyWarsPanel,
    source: &CurrencyWarsPanel,
    stat: Stat,
    ratio: f64,
) -> Result<(), String> {
    let (target, value) = match stat {
        Stat::FrontStrengthBonus => (&mut panel.front.bonus, source.front.bonus),
        Stat::BackStrengthBonus => (&mut panel.back.bonus, source.back.bonus),
        Stat::FrontStrengthBase => (&mut panel.front.base, source.front.base),
        Stat::BackStrengthBase => (&mut panel.back.base, source.back.base),
        Stat::DamageBonus => (&mut panel.damage_bonus, source.damage_bonus),
        Stat::BasicBonus => (&mut panel.basic_bonus, source.basic_bonus),
        Stat::DotBonus => (&mut panel.dot_bonus, source.dot_bonus),
        Stat::BreakBonus => (&mut panel.break_bonus, source.break_bonus),
        Stat::LuckyHitRate => (&mut panel.lucky_hit_rate, source.lucky_hit_rate),
        Stat::LuckyHitDamage => (&mut panel.lucky_hit_damage, source.lucky_hit_damage),
        Stat::Correction => (
            &mut panel.base_correction,
            source.base_correction + f64::from(source.eidolons) * source.correction_per_eidolon,
        ),
        Stat::IndependentBonus => {
            let bonus = (source.independent_multiplier - 1.0) * ratio;
            if source.independent_multiplier < 0.0 || bonus < -1.0 {
                return Err("negative inherited currency_wars independent multiplier".into());
            }
            panel.independent_multiplier += bonus;
            return Ok(());
        }
        Stat::DamageReduction => {
            panel.reductions.push(source.damage_reduction() * ratio);
            return Ok(());
        }
    };
    *target = finite(*target + value * ratio, "inherited currency_wars attribute")?;
    Ok(())
}

#[derive(Clone)]
struct Factors {
    revision: u64,
    direct: f64,
    basic: f64,
    skill: f64,
    dot: f64,
    break_damage: f64,
    retention: f64,
    lucky_rate: f64,
    lucky_multiplier: f64,
}

impl Factors {
    fn effective(
        base: &CurrencyWarsPanel,
        book: &ModifierBook<'_>,
    ) -> Result<CurrencyWarsPanel, String> {
        use crate::modifiers::CurrencyWarsProperty as CW;
        // 减伤独立结算，保留开战时的乘积，避免复制减伤列表。
        let mut panel = CurrencyWarsPanel {
            reductions: Vec::new(),
            ..*base
        };
        for instance in &book.instances {
            for &(property, value) in &instance.values {
                let Property::CurrencyWars(kind) = property else {
                    continue;
                };
                let bonus = value * f64::from(instance.state.stacks);
                match kind {
                    CW::FrontStrengthPerTenSpeed => panel.front.bonus += bonus * book.speed_steps,
                    CW::BackStrengthPerTenSpeed => panel.back.bonus += bonus * book.speed_steps,
                    CW::FrontStrengthBonus => panel.front.bonus += bonus,
                    CW::BackStrengthBonus => panel.back.bonus += bonus,
                    CW::FrontStrengthFromSource => {}
                    CW::DamageBonus => panel.damage_bonus += bonus,
                    CW::BasicBonus => panel.basic_bonus += bonus,
                    CW::DotBonus => panel.dot_bonus += bonus,
                    CW::BreakBonus => panel.break_bonus += bonus,
                    CW::LuckyHitRate => panel.lucky_hit_rate += bonus,
                    CW::LuckyHitDamage => panel.lucky_hit_damage += bonus,
                    CW::IndependentBonus => {
                        if bonus < -1.0 {
                            return Err("negative currency_wars independent multiplier".into());
                        }
                        panel.independent_multiplier += bonus;
                    }
                }
            }
        }
        Ok(panel)
    }

    fn new(panel: &CurrencyWarsPanel) -> Result<Self, String> {
        Self::with_conversion(panel, 0.)
    }

    fn with_conversion(panel: &CurrencyWarsPanel, converted: f64) -> Result<Self, String> {
        let correction =
            1.0 + panel.base_correction + f64::from(panel.eidolons) * panel.correction_per_eidolon;
        let strength = (panel.strength() + converted) / 100.0;
        let bonus = 1.0 + panel.damage_bonus;
        let direct = correction * strength * bonus * panel.independent_multiplier;
        let basic = direct * (1.0 + panel.basic_bonus);
        let skill = direct * (1.0 + panel.skill_bonus);
        let dot = direct * (1.0 + panel.dot_bonus);
        let break_damage = direct * (1.0 + panel.break_bonus);
        let lucky_multiplier = 1.0 + panel.lucky_hit_damage;
        if [
            correction,
            strength,
            bonus,
            1.0 + panel.basic_bonus,
            1.0 + panel.skill_bonus,
            1.0 + panel.dot_bonus,
            1.0 + panel.break_bonus,
            panel.independent_multiplier,
            direct,
            basic,
            skill,
            dot,
            break_damage,
            panel.lucky_hit_damage,
            panel.lucky_hit_rate,
        ]
        .into_iter()
        .any(|v| !v.is_finite() || v < 0.0)
            || panel.reductions.iter().any(|r| !(0.0..=1.0).contains(r))
        {
            return Err("invalid currency_wars multiplier, lucky hit or reduction".into());
        }
        Ok(Self {
            revision: 0,
            direct,
            basic,
            skill,
            dot,
            break_damage,
            retention: panel.retention(),
            lucky_rate: panel.lucky_hit_rate,
            lucky_multiplier,
        })
    }
}

#[derive(Clone)]
struct Inheritance<'a> {
    snapshot: CurrencyWarsPanel,
    owner: UnitId,
    owner_base: &'a CurrencyWarsPanel,
    revision: u64,
    dynamic: Vec<(Stat, f64)>,
}

#[derive(Clone)]
struct Entry<'a> {
    base: &'a CurrencyWarsPanel,
    factors: Factors,
    inherited: Option<Box<Inheritance<'a>>>,
    /// 上次结算时的转化来源及其面板版本。任一来源变化都要重算持有者的乘区。
    conversion_revisions: Vec<(UnitId, u64)>,
}

/// 按运行时下标缓存专属乘区。模板基准值在入场时复制，活动状态各自更新。
#[derive(Clone)]
pub(in crate::engine) struct CurrencyWarsDamage<'a> {
    factors: Vec<Option<Entry<'a>>>,
    sprites: Vec<(&'a CurrencyWarsPanel, Factors)>,
}

impl<'a> CurrencyWarsDamage<'a> {
    pub(in crate::engine) fn new(input: &'a Scenario) -> Result<Self, String> {
        let panels = &input.mechanics.currency_wars;
        if panels.len() != input.allies.len() {
            return Err("currency_wars must be empty or match allies".into());
        }
        let factors = panels
            .iter()
            .map(|p| {
                Factors::new(p).map(|factors| {
                    Some(Entry {
                        base: p,
                        factors,
                        inherited: None,
                        conversion_revisions: Vec::new(),
                    })
                })
            })
            .collect::<Result<_, _>>()?;
        let sprites = input
            .mechanics
            .memosprites
            .iter()
            .map(|s| {
                let p = s
                    .currency_wars
                    .as_ref()
                    .ok_or("missing memosprite currency_wars panel")?;
                Ok::<_, String>((p, Factors::new(p)?))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { factors, sprites })
    }
}

impl CurrencyWarsDamage<'_> {
    pub(in crate::engine) fn effective_panel(
        base: &CurrencyWarsPanel,
        book: &ModifierBook<'_>,
    ) -> Result<CurrencyWarsPanel, String> {
        Factors::effective(base, book)
    }

    fn unconverted_panel(
        entry: &Entry<'_>,
        actor: UnitId,
        units: &[CombatUnit<'_>],
    ) -> Result<CurrencyWarsPanel, String> {
        let book = &units[actor.index()].modifiers;
        let mut panel = if let Some(link) = &entry.inherited {
            let owner = &units[link.owner.index()].modifiers;
            let mut panel = Factors::effective(&link.snapshot, book)?;
            if !link.dynamic.is_empty() {
                let source = Factors::effective(link.owner_base, owner)?;
                for &(stat, ratio) in &link.dynamic {
                    inherit(&mut panel, &source, stat, ratio)?;
                }
            }
            panel
        } else {
            Factors::effective(entry.base, book)?
        };
        if let Some(rule_bonus) = units[actor.index()].amplification {
            for rule in units[actor.index()]
                .value_rules
                .iter()
                .filter(|r| r.damage_bonus)
            {
                let value = units[actor.index()].dynamic_values[rule.id];
                panel.damage_bonus += rule_bonus.damage_bonus(value);
            }
        }
        if let Some(b) = &units[actor.index()].borrowed {
            panel.front.bonus += b.front_strength;
            panel.back.bonus += b.back_strength;
            panel.damage_bonus += b.damage_bonus;
            panel.lucky_hit_rate += b.lucky_hit_rate;
            panel.lucky_hit_damage += b.lucky_hit_damage;
        }
        Ok(panel)
    }

    fn source_factors(
        &mut self,
        actor: UnitId,
        units: &[CombatUnit<'_>],
    ) -> Result<Option<&Factors>, String> {
        use crate::modifiers::CurrencyWarsProperty::FrontStrengthFromSource;
        let Some(Some(entry)) = self.factors.get(actor.index()) else {
            return Ok(None);
        };
        let revision = |id: UnitId| units[id.index()].modifiers.currency_wars_revision;
        let current = entry.factors.revision == revision(actor)
            && entry.inherited.as_ref().is_none_or(|link| {
                link.dynamic.is_empty() || link.revision == revision(link.owner)
            })
            && entry
                .conversion_revisions
                .iter()
                .all(|&(id, old)| revision(id) == old);
        if current {
            return Ok(self.factors[actor.index()].as_ref().map(|e| &e.factors));
        }
        let panel = Self::unconverted_panel(entry, actor, units)?;
        let mut converted = 0.;
        let mut sources = Vec::new();
        if panel.row == BattleRow::Front {
            for instance in &units[actor.index()].modifiers.instances {
                for &(property, ratio) in &instance.values {
                    if property != Property::CurrencyWars(FrontStrengthFromSource) {
                        continue;
                    }
                    let id = instance.state.source;
                    let source = self
                        .factors
                        .get(id.index())
                        .and_then(Option::as_ref)
                        .ok_or("missing strength conversion source panel")?;
                    let strength = Self::unconverted_panel(source, id, units)?.strength();
                    converted += strength * ratio * f64::from(instance.state.stacks);
                    sources.push((id, revision(id)));
                    if let Some(link) = &source.inherited {
                        if !link.dynamic.is_empty() {
                            sources.push((link.owner, revision(link.owner)));
                        }
                    }
                }
            }
        }
        let entry = self.factors[actor.index()]
            .as_mut()
            .ok_or("missing damage panel")?;
        entry.factors = Factors {
            revision: revision(actor),
            retention: entry.factors.retention,
            ..Factors::with_conversion(&panel, converted)?
        };
        entry.conversion_revisions = sources;
        if let Some(link) = &mut entry.inherited {
            link.revision = units[link.owner.index()].modifiers.currency_wars_revision;
        }
        Ok(Some(&entry.factors))
    }
}

impl DamageFormula for CurrencyWarsDamage<'_> {
    fn unconverted_strength(
        &self,
        actor: UnitId,
        units: &[CombatUnit<'_>],
    ) -> Result<Option<f64>, String> {
        let Some(Some(entry)) = self.factors.get(actor.index()) else {
            return Ok(None);
        };
        let panel = Self::unconverted_panel(entry, actor, units)?;
        finite(panel.strength(), "unconverted currency wars strength").map(Some)
    }

    fn register_form(&mut self, entity: UnitId, owner: UnitId) -> Result<(), String> {
        let base = self.factors[owner.index()]
            .as_ref()
            .ok_or("missing form owner panel")?
            .base;
        self.factors
            .resize_with(self.factors.len().max(entity.index() + 1), || None);
        self.factors[entity.index()] = Some(Entry {
            base,
            factors: Factors::new(base)?,
            inherited: None,
            conversion_revisions: Vec::new(),
        });
        Ok(())
    }

    fn register_memosprite(
        &mut self,
        actor: UnitId,
        template: usize,
        owner: UnitId,
        units: &[CombatUnit<'_>],
        rules: &[MemospriteInheritance],
    ) -> Result<(), String> {
        let (base, factors) = self.sprites[template].clone();
        let mut entry = Entry {
            base,
            factors,
            inherited: None,
            conversion_revisions: Vec::new(),
        };
        let mut rules = rules
            .iter()
            .filter_map(|r| match r.stat {
                InheritedStat::CurrencyWars(stat) if r.ratio > 0. => Some((stat, r.mode, r.ratio)),
                _ => None,
            })
            .peekable();
        if rules.peek().is_some() {
            let owner_base = self.factors[owner.index()]
                .as_ref()
                .ok_or("missing owner currency_wars panel")?
                .base;
            let book = &units[owner.index()].modifiers;
            let source = Factors::effective(owner_base, book)?;
            let mut snapshot = base.clone();
            let mut dynamic = Vec::new();
            for (stat, mode, ratio) in rules {
                // 专属减伤只来自固定面板，战斗中的减伤状态由常规属性计算。
                if stat == Stat::DamageReduction {
                    inherit(&mut snapshot, owner_base, stat, ratio)?;
                } else if mode == InheritanceMode::Snapshot {
                    inherit(&mut snapshot, &source, stat, ratio)?;
                } else {
                    dynamic.push((stat, ratio));
                }
            }
            let mut initial = snapshot.clone();
            for &(stat, ratio) in &dynamic {
                inherit(&mut initial, &source, stat, ratio)?;
            }
            entry.factors = Factors::new(&initial)?;
            entry.inherited = Some(Box::new(Inheritance {
                snapshot,
                owner,
                owner_base,
                revision: book.currency_wars_revision,
                dynamic,
            }));
        }
        self.factors
            .resize_with(self.factors.len().max(actor.index() + 1), || None);
        self.factors[actor.index()] = Some(entry);
        Ok(())
    }

    fn retention(&self, actor: UnitId) -> f64 {
        match self.factors.get(actor.index()) {
            Some(Some(entry)) => entry.factors.retention,
            _ => 1.0,
        }
    }

    fn snapshot_break_factor(
        &mut self,
        actor: UnitId,
        units: &[CombatUnit<'_>],
    ) -> Result<f64, String> {
        Ok(self
            .source_factors(actor, units)?
            .map_or(1., |p| p.break_damage))
    }

    fn calculate(
        &mut self,
        hit: &HitContext<'_>,
        rng: &mut rng::HitRng<'_>,
        units: &[CombatUnit<'_>],
    ) -> Result<DamageResult, String> {
        // 严格回放依次消费暴击和幸运判定，两条随机流相互独立。
        let mut result = StandardDamage.calculate(hit, rng, units)?;
        // 超击破的来源倍率已在本段开始时写入 hit.factor，目标减伤仍逐次计算。
        let source = match hit.kind {
            HitKind::SuperBreak => None,
            _ => self.source_factors(hit.source.panel, units)?,
        };
        if let Some(panel) = source {
            if hit.crit_rate.is_some()
                && rng.roll_lucky_hit(hit.source.actor, hit.action, hit.victim, panel.lucky_rate)?
            {
                result.amount = finite(result.amount * panel.lucky_multiplier, "mode damage")?;
                result.lucky_multiplier = Some(panel.lucky_multiplier);
            }
        }
        if matches!(hit.kind, HitKind::Attack(AttackType::TrueDamage)) {
            return Ok(result);
        }
        if let Some(panel) = source {
            result.amount *= match hit.kind {
                HitKind::Break | HitKind::BreakDot => panel.break_damage,
                HitKind::Attack(AttackType::Dot) => panel.dot,
                HitKind::Attack(AttackType::Direct) => match hit.direct_action {
                    Some(ActionKind::Basic) => panel.basic,
                    Some(ActionKind::Skill) => panel.skill,
                    _ => panel.direct,
                },
                _ => panel.direct,
            };
        }
        if !units[hit.victim.index()].modifiers.reduction_disabled() {
            result.amount *= self.retention(hit.victim);
        }
        finite(result.amount, "currency wars damage")?;
        Ok(result)
    }
}
