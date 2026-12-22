//! 动作权限、计分和弹幕编排均以当前绑定的实例为准。
use super::damage::Barrage;
use super::*;
use crate::characters::elation::runtime::{
    registration::*, AttackContext, Panel, SkillAttack, UnitContext, Values,
};
use crate::characters::elation::runtime::{Counters, Flag, ResourceId};
use crate::mechanics::attributes::Attribute;

impl SilverWolf999 {
    fn value_rules(&self) -> &'static [DynamicValueRule] {
        const SCORE_RULE: DynamicValueRule = DynamicValueRule {
            id: POINTS,
            ultimate_balance: true,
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
                id: TURNS,
                ultimate_balance: false,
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

const POINTS: ResourceId = ResourceId::new(0);
const TURNS: ResourceId = ResourceId::new(1);
const PROBABILITY: ResourceId = ResourceId::new(2);
const BULLETS: ResourceId = ResourceId::new(3);
const REWARDS: ResourceId = ResourceId::new(4);
const ARMED: ResourceId = ResourceId::new(5);
const CONTINUE: ResourceId = ResourceId::new(6);

/// 续打保留原回合类型。外部写入非法编号时保留原值，在排队或施放时报告错误。
#[derive(Clone, Copy, Default)]
enum Resume {
    #[default]
    Fresh,
    Queued {
        extra: bool,
    },
    Waiting {
        extra: bool,
    },
    Invalid(f64),
}

impl Resume {
    fn decode(value: f64) -> Self {
        match value {
            0. => Self::Fresh,
            1. | 2. => Self::Queued { extra: value == 2. },
            3. | 4. => Self::Waiting { extra: value == 4. },
            _ => Self::Invalid(value),
        }
    }

    fn value(&self) -> &f64 {
        match self {
            Self::Fresh => &0.,
            Self::Queued { extra: false } => &1.,
            Self::Queued { extra: true } => &2.,
            Self::Waiting { extra: false } => &3.,
            Self::Waiting { extra: true } => &4.,
            Self::Invalid(value) => value,
        }
    }
}

/// 隐藏分、变身回合、概率、余弹和余盒连续存放。防火墙与续打阶段按各自规则转换。
#[derive(Clone, Default)]
pub(crate) struct WolfState {
    resources: [f64; 5],
    firewall: Flag,
    resume: Resume,
}

impl WolfState {
    pub(in crate::characters::elation) const KEYS: &'static [&'static str] = &KEYS;

    pub(in crate::characters::elation) fn get(&self, id: ResourceId) -> &f64 {
        match id {
            ARMED => self.firewall.value(),
            CONTINUE => self.resume.value(),
            _ => &self.resources[id.index()],
        }
    }

    pub(in crate::characters::elation) fn set(&mut self, id: ResourceId, value: f64) {
        match id {
            ARMED => self.firewall = Flag::from_value(value),
            CONTINUE => self.resume = Resume::decode(value),
            _ => self.resources[id.index()] = value,
        }
    }

    fn read(values: &dyn Values) -> &Self {
        let Some(Counters::Wolf(state)) = values.counters() else {
            unreachable!("bound wolf state")
        };
        state
    }

    fn barrage(&self, extra: bool) -> Result<Barrage, String> {
        match self.resume {
            Resume::Fresh => Barrage::start(extra, None),
            Resume::Invalid(_) => Err("invalid remaining Silver Wolf barrage".into()),
            Resume::Queued { extra } | Resume::Waiting { extra } => Barrage::start(
                extra,
                Some((
                    self.resources[BULLETS.index()],
                    self.resources[REWARDS.index()],
                )),
            ),
        }
    }
}

const KEYS: [&str; 7] = {
    let mut keys = [""; 7];
    keys[POINTS.index()] = SCORE;
    keys[TURNS.index()] = REMAIN;
    keys[BULLETS.index()] = HITS;
    keys[REWARDS.index()] = BOXES;
    keys[CONTINUE.index()] = RESUME;
    keys[PROBABILITY.index()] = CHANCE;
    keys[ARMED.index()] = rules::ARMED;
    keys
};

pub(super) fn variables() -> impl Iterator<Item = (&'static str, f64)> {
    KEYS.into_iter().enumerate().map(|(slot, key)| {
        let initial = if slot == PROBABILITY.index() || slot == ARMED.index() {
            1.
        } else {
            0.
        };
        (key, initial)
    })
}

impl SilverWolf999 {
    /// 分开登记本人形态、敌方减益和资源事件。控制响应需读取战斗中写入的防火墙状态。
    pub(crate) fn register(&self) -> Registration<'_> {
        let mut rules = vec![
            Rule::Values(self.value_rules()),
            Rule::Replace(self),
            Rule::Attribute(Attribute::CritDamage, Scope::Personal, self),
            Rule::Attribute(Attribute::Elation, Scope::Personal, self),
            Rule::Attribute(Attribute::Vulnerability, Scope::Enemies, self),
            Rule::Attribute(Attribute::DamageBonus, Scope::Enemies, self),
            Rule::Allows(|id, v| Self::allows(id, Some(v.value(TURNS)))),
            Rule::Immune(|kind, v| Self::immune(kind, || Self::transformed(Some(v.value(TURNS))))),
            Rule::Critical(self),
            Rule::Amplification(self),
            Rule::Punchlines(self),
            Rule::Banger(self),
            Rule::Spent(self),
            Rule::Control(self),
            Rule::Continue(Self::continuation),
            Rule::Attack(self),
        ];
        if self.borrow != 0. {
            rules.push(Rule::BasicBorrow(self.borrow));
        }
        if self.b2 {
            rules.push(Rule::UnitCast(self));
        }
        if self.rank >= 4 {
            rules.push(Rule::MomentPoints(self));
        }
        if self.rank >= 6 {
            rules.extend([
                Rule::Weakness(Self::weakness_resistance),
                Rule::Merrymaking(self),
            ]);
        }
        Registration {
            base: ELATION,
            counters: Some(Counters::Wolf(WolfState::default())),
            rules,
        }
    }
}
impl Replacement for SilverWolf999 {
    fn replacement(
        &self,
        action: &str,
        values: &dyn Values,
        _in_moment: bool,
    ) -> Option<&'static str> {
        (action == ELATION && Self::transformed(Some(values.value(TURNS))))
            .then_some(ENHANCED_ELATION)
    }
}
impl Bonus for SilverWolf999 {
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

impl Amplification for SilverWolf999 {
    fn damage_bonus(&self, value: f64) -> f64 {
        self.amplification(value)
    }
}
impl Critical for SilverWolf999 {
    fn adjust(
        &self,
        stat: Attribute,
        value: f64,
        values: &dyn Values,
        raw_rate: &dyn Fn() -> Result<f64, String>,
    ) -> Result<f64, String> {
        self.crit_attribute(stat, value, values.value(POINTS), raw_rate)
    }
}
impl MomentPoints for SilverWolf999 {
    fn points(&self, points: f64, own_moment: bool, values: &dyn Values) -> f64 {
        (*self).moment_points(points, || {
            own_moment && Self::transformed(Some(values.value(TURNS)))
        })
    }
}
impl Merrymaking for SilverWolf999 {
    fn merrymaking(&self, kind: Option<ActionKind>, values: &dyn Values) -> f64 {
        self.basic_merrymaking(kind, || Self::transformed(Some(values.value(TURNS))))
    }
}
impl OnUnit<Cast> for SilverWolf999 {
    fn handle(&self, ctx: &mut dyn UnitContext, Cast(kind): Cast) -> Result<(), String> {
        if let Some(effect) = self.on_cast(kind, || ctx.points()) {
            ctx.effects(&[effect])?;
        }
        Ok(())
    }
}
impl OnUnit<Punchlines> for SilverWolf999 {
    fn handle(
        &self,
        ctx: &mut dyn UnitContext,
        Punchlines(amount): Punchlines,
    ) -> Result<(), String> {
        if let Some(next) = self.on_punchlines(amount, || ctx.value(POINTS)) {
            ctx.write(POINTS, next)?;
        }
        Ok(())
    }
}
impl OnUnit<Banger> for SilverWolf999 {
    fn handle(&self, ctx: &mut dyn UnitContext, Banger(amount): Banger) -> Result<(), String> {
        if let Some(effect) = self.banger_reward(amount, ctx.promoted()) {
            ctx.effects(&[effect])?;
        }
        Ok(())
    }
}
impl OnUnit<Spent> for SilverWolf999 {
    fn handle(&self, ctx: &mut dyn UnitContext, Spent(amount): Spent) -> Result<(), String> {
        let effects = self.on_sp(amount, ctx.own(), Self::transformed(Some(ctx.value(TURNS))));
        ctx.effects(&effects)?;
        Ok(())
    }
}
impl OnUnit<Control> for SilverWolf999 {
    fn handle(
        &self,
        ctx: &mut dyn UnitContext,
        Control {
            source_ally,
            target_ally,
        }: Control,
    ) -> Result<(), String> {
        if let Some(effect) = self.firewall(source_ally, target_ally) {
            ctx.effects(&[effect])?;
        }
        Ok(())
    }
}
impl SilverWolf999 {
    /// 先校验剩余进度，引擎确认有目标后才写入排队标记。
    fn continuation(values: &dyn Values) -> Result<Option<(ResourceId, f64)>, String> {
        let state = WolfState::read(values);
        match state.resume {
            Resume::Waiting { extra } => {
                state.barrage(extra)?;
                Ok(Some((CONTINUE, *Resume::Queued { extra }.value())))
            }
            Resume::Invalid(_) => Err("invalid remaining Silver Wolf barrage".into()),
            _ => Ok(None),
        }
    }
}
impl SpecialAttack for SilverWolf999 {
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
        let mut barrage = WolfState::read(ctx).barrage(ctx.extra_turn())?;
        while ctx.alive() {
            let count = ctx.enemy_count()?;
            if count == 0 {
                if barrage.extend_buffs() {
                    ctx.extend_buffs();
                }
                let (hits, boxes, extra) = barrage.pending();
                ctx.write(BULLETS, hits)?;
                ctx.write(REWARDS, boxes)?;
                return ctx.write(CONTINUE, *Resume::Waiting { extra }.value());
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
