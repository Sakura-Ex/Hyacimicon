//! 动作权限、计分和弹幕编排均以当前绑定的实例为准。
use super::damage::Barrage;
use super::rules::Transformation;
use super::*;
use crate::characters::elation::runtime::{
    registration::*, AttackContext, Panel, SkillAttack, UnitContext, Values,
};
use crate::characters::elation::runtime::{Counters, Flag, ResourceId};
use crate::mechanics::attributes::Attribute;

/// 隐藏分始终参与终结技余额和增伤。二魂的延长与跨档奖励由变身登记。
const SCORE_RULE: DynamicValueRule = DynamicValueRule {
    id: POINTS,
    ultimate_balance: true,
    on_gain: None,
    extend_buffs: None,
    damage_bonus: true,
};

impl Transformation {
    /// 每次查询都读取本人的实际剩余回合。初值、刷新、提前清除和续打共用同一判断。
    fn active(values: &dyn Values) -> bool {
        values.value(TURNS) > 0.
    }

    /// 二魂只在从零进入变身时延长增益。刷新、倒计时和结束均保留原有增益时长。
    fn entering(old: f64, new: f64) -> bool {
        old == 0. && new > 0.
    }

    /// 隐藏分可在任意形态增长，只有变身期间的跨档增长才追加回合。
    fn score_gain(values: &dyn Values, old: f64, new: f64) -> Vec<Effect> {
        if Self::active(values) {
            Self::on_score(old, new)
        } else {
            Vec::new()
        }
    }

    /// 强化普攻与普通动作互斥，其他动作保留原权限。
    fn allows(id: &str, values: &dyn Values) -> bool {
        match id {
            ULT | SKILL | BASIC => !Self::active(values),
            ENHANCED_BASIC => Self::active(values),
            _ => true,
        }
    }

    /// 登记形态期间的换招、免控、耗点响应和星魂效果。刷新只改变剩余回合。
    fn register(kit: &SilverWolf999, rules: &mut Vec<Rule<'_>>) {
        rules.extend([
            Rule::Replace(&Transformation),
            Rule::Allows(Self::allows),
            Rule::Immune(|kind, v| kind == StatusKind::Control && Self::active(v)),
            Rule::Spent(&Transformation),
        ]);
        if kit.rank >= 1 {
            rules.push(Rule::Attribute(
                Attribute::Vulnerability,
                Scope::Enemies,
                &Transformation,
            ));
        }
        if kit.rank >= 4 {
            rules.push(Rule::MomentPoints(&Transformation));
        }
        if kit.rank >= 6 {
            rules.push(Rule::Merrymaking(&Transformation));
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
    /// 隐藏分的余额与增伤始终生效。二魂额外监听得分与变身回合写入。
    fn value_rules(&self) -> &'static [DynamicValueRule] {
        if !self.score_rewards() {
            return &[SCORE_RULE];
        }
        &[
            DynamicValueRule {
                on_gain: Some(Transformation::score_gain),
                ..SCORE_RULE
            },
            DynamicValueRule {
                id: TURNS,
                ultimate_balance: false,
                on_gain: None,
                extend_buffs: Some(Transformation::entering),
                damage_bonus: false,
            },
        ]
    }

    /// 分开登记本人形态、敌方减益和资源事件。控制响应需读取战斗中写入的防火墙状态。
    pub(crate) fn register(&self) -> Registration<'_> {
        let mut rules = vec![
            Rule::Values(self.value_rules()),
            Rule::Attribute(Attribute::CritDamage, Scope::Personal, self),
            Rule::Attribute(Attribute::Elation, Scope::Personal, self),
            Rule::Attribute(Attribute::Vulnerability, Scope::Enemies, self),
            Rule::Attribute(Attribute::DamageBonus, Scope::Enemies, self),
            Rule::Critical(self),
            Rule::Amplification(self),
            Rule::Punchlines(self),
            Rule::Banger(self),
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
        if self.rank >= 6 {
            rules.push(Rule::Weakness(Self::weakness_resistance));
        }
        Transformation::register(self, &mut rules);
        Registration {
            base: ELATION,
            counters: Some(Counters::Wolf(WolfState::default())),
            rules,
        }
    }
}
impl Replacement for Transformation {
    fn replacement(
        &self,
        action: &str,
        values: &dyn Values,
        _in_moment: bool,
    ) -> Option<&'static str> {
        (action == ELATION && Self::active(values)).then_some(ENHANCED_ELATION)
    }
}
/// 一魂只追加变身期间的易伤，基础易伤由角色常驻提供。
impl Bonus for Transformation {
    fn bonus(&self, _: Attribute, _: Panel, values: &dyn Values) -> f64 {
        if Self::active(values) {
            0.2
        } else {
            0.
        }
    }
}

impl Bonus for SilverWolf999 {
    fn bonus(&self, stat: Attribute, p: Panel, _values: &dyn Values) -> f64 {
        self.attribute(stat, p.own, p.enemy, || p.speed, || p.promoted)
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
impl MomentPoints for Transformation {
    fn points(&self, points: f64, own_moment: bool, values: &dyn Values) -> f64 {
        if own_moment && Self::active(values) {
            points * 6.
        } else {
            points
        }
    }
}
impl Merrymaking for Transformation {
    fn merrymaking(&self, kind: Option<ActionKind>, values: &dyn Values) -> f64 {
        if kind == Some(ActionKind::Basic) && Self::active(values) {
            0.5
        } else {
            0.
        }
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
impl OnUnit<Spent> for Transformation {
    fn handle(&self, ctx: &mut dyn UnitContext, Spent(amount): Spent) -> Result<(), String> {
        if Self::active(ctx) {
            ctx.effects(&Self::on_sp(amount, ctx.own()))?;
        }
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
