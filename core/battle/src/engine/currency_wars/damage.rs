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
        let correction =
            1.0 + panel.base_correction + f64::from(panel.eidolons) * panel.correction_per_eidolon;
        let strength = panel.strength() / 100.0;
        let bonus = 1.0 + panel.damage_bonus;
        let direct = correction * strength * bonus * panel.independent_multiplier;
        let basic = direct * (1.0 + panel.basic_bonus);
        let dot = direct * (1.0 + panel.dot_bonus);
        let break_damage = direct * (1.0 + panel.break_bonus);
        let lucky_multiplier = 1.0 + panel.lucky_hit_damage;
        if [
            correction,
            strength,
            bonus,
            1.0 + panel.basic_bonus,
            1.0 + panel.dot_bonus,
            1.0 + panel.break_bonus,
            panel.independent_multiplier,
            direct,
            basic,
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
            dot,
            break_damage,
            retention: panel.retention(),
            lucky_rate: panel.lucky_hit_rate,
            lucky_multiplier,
        })
    }
}

struct Inheritance<'a> {
    snapshot: CurrencyWarsPanel,
    owner: usize,
    owner_base: &'a CurrencyWarsPanel,
    revision: u64,
    dynamic: Vec<(Stat, f64)>,
}

struct Entry<'a> {
    base: &'a CurrencyWarsPanel,
    factors: Factors,
    inherited: Option<Box<Inheritance<'a>>>,
}

/// 按运行时下标缓存专属乘区。模板基准值在入场时复制，活动状态各自更新。
pub(in crate::engine) struct CurrencyWarsDamage<'a> {
    wolf: Option<&'a (
        usize,
        crate::characters::elation::silver_wolf_999::SilverWolf999,
    )>,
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
                Factors::new(p).map(|f| {
                    Some(Entry {
                        base: p,
                        factors: f,
                        inherited: None,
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
        Ok(Self {
            factors,
            sprites,
            wolf: input.mechanics.silver_wolf_999.as_ref(),
        })
    }
}

impl CurrencyWarsDamage<'_> {
    pub(in crate::engine) fn effective_panel(
        base: &CurrencyWarsPanel,
        book: &ModifierBook<'_>,
    ) -> Result<CurrencyWarsPanel, String> {
        Factors::effective(base, book)
    }

    fn source_factors(
        &mut self,
        actor: usize,
        units: &[CombatUnit<'_>],
    ) -> Result<Option<&Factors>, String> {
        let Some(Some(entry)) = self.factors.get_mut(actor) else {
            return Ok(None);
        };
        let book = &units[actor].modifiers;
        let changed = entry.factors.revision != book.currency_wars_revision;
        let mut panel = if let Some(link) = &entry.inherited {
            let owner = &units[link.owner].modifiers;
            let live = !link.dynamic.is_empty();
            if !changed && (!live || link.revision == owner.currency_wars_revision) {
                return Ok(Some(&entry.factors));
            }
            let mut panel = Factors::effective(&link.snapshot, book)?;
            if live {
                let source = Factors::effective(link.owner_base, owner)?;
                for &(stat, ratio) in &link.dynamic {
                    inherit(&mut panel, &source, stat, ratio)?;
                }
            }
            panel
        } else {
            if !changed {
                return Ok(Some(&entry.factors));
            }
            Factors::effective(entry.base, book)?
        };
        if let Some((_, kit)) = self.wolf.filter(|(i, _)| *i == actor) {
            let score = units[actor]
                .dynamic_values
                .get(crate::characters::elation::silver_wolf_999::SCORE)
                .copied()
                .unwrap_or_default();
            panel.damage_bonus += kit.amplification(score);
        }
        if let Some(b) = &units[actor].borrowed {
            panel.front.bonus += b.front_strength;
            panel.back.bonus += b.back_strength;
            panel.damage_bonus += b.damage_bonus;
            panel.lucky_hit_rate += b.lucky_hit_rate;
            panel.lucky_hit_damage += b.lucky_hit_damage;
        }
        entry.factors = Factors {
            revision: book.currency_wars_revision,
            retention: entry.factors.retention,
            ..Factors::new(&panel)?
        };
        if let Some(link) = &mut entry.inherited {
            link.revision = units[link.owner].modifiers.currency_wars_revision;
        }
        Ok(Some(&entry.factors))
    }
}

impl DamageFormula for CurrencyWarsDamage<'_> {
    fn register_form(&mut self, entity: usize, owner: usize) -> Result<(), String> {
        let base = self.factors[owner]
            .as_ref()
            .ok_or("missing form owner panel")?
            .base;
        self.factors.resize_with(entity, || None);
        self.factors.push(Some(Entry {
            base,
            factors: Factors::new(base)?,
            inherited: None,
        }));
        Ok(())
    }

    fn register_memosprite(
        &mut self,
        actor: usize,
        template: usize,
        owner: usize,
        units: &[CombatUnit<'_>],
        rules: &[MemospriteInheritance],
    ) -> Result<(), String> {
        let (base, factors) = self.sprites[template].clone();
        let mut entry = Entry {
            base,
            factors,
            inherited: None,
        };
        let mut rules = rules
            .iter()
            .filter_map(|r| match r.stat {
                InheritedStat::CurrencyWars(stat) if r.ratio > 0. => Some((stat, r.mode, r.ratio)),
                _ => None,
            })
            .peekable();
        if rules.peek().is_some() {
            let owner_base = self.factors[owner]
                .as_ref()
                .ok_or("missing owner currency_wars panel")?
                .base;
            let book = &units[owner].modifiers;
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
        self.factors.resize_with(actor, || None);
        self.factors.push(Some(entry));
        Ok(())
    }

    fn retention(&self, actor: usize) -> f64 {
        match self.factors.get(actor) {
            Some(Some(entry)) => entry.factors.retention,
            _ => 1.0,
        }
    }

    fn snapshot_break_factor(
        &mut self,
        actor: usize,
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
            _ => self.source_factors(hit.actor, units)?,
        };
        if let Some(panel) = source {
            if hit.crit_rate.is_some()
                && rng.roll_lucky_hit(hit.actor, hit.action, hit.victim, panel.lucky_rate)?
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
                HitKind::Break => panel.break_damage,
                HitKind::Attack(AttackType::Dot) => panel.dot,
                HitKind::Attack(AttackType::Direct) if hit.basic => panel.basic,
                _ => panel.direct,
            };
        }
        if !units[hit.victim].modifiers.reduction_disabled() {
            result.amount *= self.retention(hit.victim);
        }
        finite(result.amount, "currency wars damage")?;
        Ok(result)
    }
}
