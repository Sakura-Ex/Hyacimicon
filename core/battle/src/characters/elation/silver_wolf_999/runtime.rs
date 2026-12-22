//! 动作权限、计分和弹幕编排均以当前绑定的实例为准。
use super::damage::Barrage;
use super::*;
#[expect(deprecated, reason = "银狼沿用旧欢愉监听接口")]
use crate::characters::elation::runtime::{
    AttackContext, Panel, Performer, SkillAttack, SkillRules, Support, UnitContext, UnitEvent,
    Values,
};
use crate::mechanics::attributes::Attribute;

impl SilverWolf999 {
    fn value_rules(&self) -> &'static [DynamicValueRule] {
        const SCORE_RULE: DynamicValueRule = DynamicValueRule {
            key: SCORE,
            limit: Some(SilverWolf999::limit_score),
            on_gain: None,
            extend_buffs_on_activation: false,
            damage_bonus: true,
        };
        const WITH_REWARDS: &[DynamicValueRule] = &[
            DynamicValueRule {
                on_gain: Some(|values, old, new| {
                    SilverWolf999::on_score(Some(values.value(TURNS)), old, new)
                }),
                ..SCORE_RULE
            },
            DynamicValueRule {
                key: REMAIN,
                limit: None,
                on_gain: None,
                extend_buffs_on_activation: true,
                damage_bonus: false,
            },
        ];
        if self.score_rewards() {
            WITH_REWARDS
        } else {
            &[SCORE_RULE]
        }
    }
}

const POINTS: usize = 0;
const ARMED: usize = 1;
const TURNS: usize = 2;
const PROBABILITY: usize = 3;
const BULLETS: usize = 4;
const REWARDS: usize = 5;
const CONTINUE: usize = 6;
const KEYS: [&str; 7] = {
    let mut keys = [""; 7];
    keys[POINTS] = SCORE;
    keys[TURNS] = REMAIN;
    keys[BULLETS] = HITS;
    keys[REWARDS] = BOXES;
    keys[CONTINUE] = RESUME;
    keys[PROBABILITY] = CHANCE;
    keys[ARMED] = rules::ARMED;
    keys
};

pub(super) fn variables() -> impl Iterator<Item = (&'static str, f64)> {
    KEYS.into_iter().enumerate().map(|(slot, key)| {
        let initial = if matches!(slot, PROBABILITY | ARMED) {
            1.
        } else {
            0.
        };
        (key, initial)
    })
}

#[expect(deprecated, reason = "银狼保留既有欢愉监听实现")]
impl Performer for SilverWolf999 {
    fn base(&self) -> &'static str {
        ELATION
    }

    fn support(&self) -> Support {
        Support {
            basic_borrow: self.borrow,
            all_weaknesses: (self.rank >= 6).then_some(Self::weakness_resistance),
            ..Support::default()
        }
    }

    fn unit_rules(&self) -> Option<UnitRules<'_>> {
        Some(UnitRules {
            skills: self,
            values: self.value_rules(),
        })
    }

    fn counters(&self) -> &'static [&'static str] {
        &KEYS
    }

    fn replacement(
        &self,
        action: &str,
        values: &dyn Values,
        _in_moment: bool,
    ) -> Option<&'static str> {
        (action == ELATION && Self::transformed(Some(values.value(TURNS))))
            .then_some(ENHANCED_ELATION)
    }

    fn affects(&self, stat: Attribute) -> bool {
        matches!(
            stat,
            Attribute::CritDamage
                | Attribute::Elation
                | Attribute::Vulnerability
                | Attribute::DamageBonus
        )
    }

    fn applies(&self, own: bool, enemy: bool, alive: bool) -> bool {
        own || (enemy && alive)
    }

    fn bonus(&self, stat: Attribute, p: Panel, values: &dyn Values) -> f64 {
        self.attribute(
            stat,
            p.own,
            p.enemy,
            || p.speed,
            || p.promoted,
            || Self::transformed(Some(values.value(TURNS))),
        )
    }
}

#[expect(deprecated, reason = "银狼保留既有变身与弹幕规则")]
impl SkillRules for SilverWolf999 {
    fn allows_action(&self, id: &str, values: &dyn Values) -> bool {
        Self::allows(id, Some(values.value(TURNS)), || Some(values.value(POINTS)))
    }

    fn damage_bonus(&self, value: f64) -> f64 {
        self.amplification(value)
    }

    fn crit(
        &self,
        stat: Attribute,
        value: f64,
        values: &dyn Values,
        raw_rate: &dyn Fn() -> Result<f64, String>,
    ) -> Result<f64, String> {
        self.crit_attribute(stat, value, values.value(POINTS), raw_rate)
    }

    fn immune(&self, kind: StatusKind, values: &dyn Values) -> bool {
        Self::immune(kind, || Self::transformed(Some(values.value(TURNS))))
    }

    fn moment_points(&self, points: f64, own_moment: bool, values: &dyn Values) -> f64 {
        (*self).moment_points(points, || {
            own_moment && Self::transformed(Some(values.value(TURNS)))
        })
    }

    fn merrymaking(&self, kind: Option<ActionKind>, values: &dyn Values) -> f64 {
        self.basic_merrymaking(kind, || Self::transformed(Some(values.value(TURNS))))
    }

    fn react(&self, event: UnitEvent, ctx: &mut dyn UnitContext) -> Result<(), String> {
        match event {
            UnitEvent::Cast(kind) => {
                if let Some(effect) = self.on_cast(kind, || ctx.points()) {
                    ctx.effects(&[effect])?;
                }
            }
            UnitEvent::Punchlines(amount) => {
                if let Some(next) = self.on_punchlines(amount, || ctx.value(POINTS)) {
                    ctx.write(POINTS, next)?;
                }
            }
            UnitEvent::Banger(amount) => {
                if let Some(effect) = self.banger_reward(amount, ctx.promoted()) {
                    ctx.effects(&[effect])?;
                }
            }
            UnitEvent::Spent(amount) => {
                let effects =
                    self.on_sp(amount, ctx.own(), Self::transformed(Some(ctx.value(TURNS))));
                ctx.effects(&effects)?;
            }
            UnitEvent::Control {
                source_ally,
                target_ally,
            } => {
                if let Some(effect) = self.firewall(source_ally, target_ally) {
                    ctx.effects(&[effect])?;
                }
            }
        }
        Ok(())
    }

    fn continuation(&self, values: &dyn Values) -> Option<(usize, f64)> {
        Barrage::queued(values.value(CONTINUE)).map(|next| (CONTINUE, next))
    }

    fn attack(
        &self,
        ctx: &mut dyn AttackContext,
        action: &str,
        attack: SkillAttack,
    ) -> Result<(), String> {
        match attack {
            SkillAttack::Area { technique } => self.open_box(ctx, action, technique),
            SkillAttack::Sequence => self.barrage(ctx, action),
        }
    }
}

impl SilverWolf999 {
    fn open_box(
        self,
        ctx: &mut dyn AttackContext,
        action: &str,
        technique: bool,
    ) -> Result<(), String> {
        let count = ctx.enemy_count()?;
        if count == 0 {
            return Ok(());
        }
        let before = ctx.damage_total();
        let hit = self.box_hit(
            count,
            technique,
            action,
            |points| ctx.multiplier(points),
            || ctx.points(),
            || ctx.value(POINTS),
        );
        ctx.elation_hit(Self::BARRAGE_ELEMENT, hit.ratio, hit.target)?;
        // 先取盲盒本次伤害增量，再削韧。抽奖读取削韧后的战技点和隐藏分。
        let total = ctx.damage_total() - before;
        if let Some(damage) = self.break_damage {
            ctx.toughness(Self::BARRAGE_ELEMENT, hit.stance, damage, hit.target)?;
        }
        let roll = Self::box_roll(technique, |min, max| ctx.draw(min, max))?;
        let kind = self.box_kind(roll, technique, ctx.skill_points(), ctx.value(POINTS));
        if let Some(amount) = Self::box_true_damage(kind, total) {
            ctx.true_damage_highest_hp(amount)?;
        }
        ctx.effects(&self.box_effects(kind))
    }

    fn fire(self, ctx: &mut dyn AttackContext, count: usize) -> Result<(), String> {
        let hit = self.bullet(count, ctx.value(POINTS));
        if let Some(base) = hit.direct_base(ctx.banger(), || ctx.attack_power())? {
            ctx.direct_hit(Self::BARRAGE_ELEMENT, base, hit.target)?;
        } else {
            ctx.elation_hit(Self::BARRAGE_ELEMENT, hit.ratio, hit.target)?;
        }
        if let Some(damage) = self.break_damage {
            ctx.toughness(Self::BARRAGE_ELEMENT, hit.stance, damage, hit.target)?;
        }
        Ok(())
    }

    fn barrage(self, ctx: &mut dyn AttackContext, action: &str) -> Result<(), String> {
        let mut barrage = Barrage::start(ctx.value(CONTINUE), ctx.extra_turn(), || {
            (ctx.value(BULLETS), ctx.value(REWARDS))
        })?;
        while ctx.alive() {
            let count = ctx.enemy_count()?;
            if count == 0 {
                if barrage.extend_buffs() {
                    ctx.extend_buffs();
                }
                let (hits, boxes, pending) = barrage.pending();
                ctx.write(BULLETS, hits)?;
                ctx.write(REWARDS, boxes)?;
                return ctx.write(CONTINUE, pending);
            }
            if barrage.open_box() {
                self.open_box(ctx, action, false)?;
            } else if barrage.fire_bullet() {
                ctx.random_segment(&mut |ctx| self.fire(ctx, 0))?;
            } else {
                self.fire(ctx, count)?;
                if barrage.resumed() {
                    for slot in [BULLETS, REWARDS, CONTINUE] {
                        ctx.write(slot, 0.)?;
                    }
                }
                return ctx.effects(&barrage.finish(self));
            }
        }
        Ok(())
    }
}
