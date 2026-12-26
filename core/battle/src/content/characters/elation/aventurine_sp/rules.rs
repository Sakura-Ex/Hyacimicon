//! 砂金·戏浪按施放、攻击结束和行动结束分别结算消耗、队友奖励与自身热意。
//! 计数器按持有者隔离，热意在阿哈时刻外跨档时可以排队多次。
use super::*;
use crate::model::performers::{registration::*, Context, Panel, Values};
use crate::model::performers::{Counters, ResourceId};

#[derive(Default)]
struct Reward {
    points: f64,
    banger: f64,
    speed: f64,
    crit: bool,
}
impl Reward {
    fn apply(self, ctx: &mut dyn Context) -> Result<(), String> {
        if self.banger > 0. {
            ctx.gain_banger(self.banger)?;
        }
        if self.speed > 0. {
            ctx.boost_moment_speed(self.speed)?;
        }
        if self.points > 0. {
            ctx.gain_punchlines(self.points)?;
        }
        if self.crit {
            ctx.add_team_modifier()?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Promotion {
    active: bool,
    enhanced: bool,
}
impl Promotion {
    fn new(active: bool, enhanced: bool) -> Self {
        Self { active, enhanced }
    }

    fn values(self) -> (f64, f64) {
        if !self.active {
            (0., 0.)
        } else if self.enhanced {
            (0.25, 2.)
        } else {
            (0.15, 1.)
        }
    }
}
const HEAT: ResourceId = ResourceId::new(0);
const SPENT: ResourceId = ResourceId::new(1);
const CASTS: ResourceId = ResourceId::new(2);
const USED: ResourceId = ResourceId::new(3);
const PENDING: ResourceId = ResourceId::new(4);
const READY: ResourceId = ResourceId::new(5);

/// 资源槽与观测名的对应关系。回调按槽读写，场景与战果沿用相同的名称。
pub(super) const KEYS: [VariableKey; 6] = [
    VariableKey::new(HEAT.index() as u16, "aventurine_sp/heat"),
    VariableKey::new(SPENT.index() as u16, "aventurine_sp/spent"),
    VariableKey::new(CASTS.index() as u16, "aventurine_sp/casts"),
    VariableKey::new(USED.index() as u16, "aventurine_sp/old_dream"),
    VariableKey::new(PENDING.index() as u16, "aventurine_sp/pending"),
    VariableKey::new(READY.index() as u16, "aventurine_sp/ready"),
];
pub(super) const SPENT_KEY: VariableKey = KEYS[SPENT.index()];
const COUNTER_NAMES: [&str; KEYS.len()] = {
    let mut names = [""; KEYS.len()];
    let mut i = 0;
    while i < KEYS.len() {
        names[KEYS[i].index()] = KEYS[i].name();
        i += 1;
    }
    names
};

impl AventurineSp {
    fn gain_heat(self, state: &mut Counters, amount: f64) {
        let before = state[HEAT];
        let after = (before + amount).min(self.cap());
        state[HEAT] = after;
        state[PENDING] = state[PENDING] + self.thresholds(after) - self.thresholds(before);
    }

    fn all_in(state: &mut Counters, consume: bool) {
        state[SPENT] = state[HEAT];
        if consume {
            state[HEAT] = 0.;
            state[READY] = 0.;
        }
    }

    fn dream(self, c: &mut dyn Context, reward: &mut Reward) {
        let state = c.counters_mut();
        if self.dream && state[USED] < 6. {
            state[USED] += 1.;
            self.gain_heat(state, 2.);
            reward.crit = true;
        }
    }

    pub(crate) fn elation_rules(self, borrow: f64) -> ElationSkillRules {
        ElationSkillRules {
            extra_banger_turns: 1,
            borrow,
            fixed_punchlines: 20.,
            merrymaking: if self.rank >= 6 { 0.25 } else { 0. },
            aha_speed_bonus: self.axis_speed,
        }
    }
}

impl AventurineSp {
    /// 登记热度、梦境奖励和待施放次数。升格随战斗变化，速度规则始终保留。
    pub(crate) fn register(&self) -> Registration<'_> {
        static DREAM: std::sync::LazyLock<Effect> =
            std::sync::LazyLock::new(|| apply(CRIT, Target::AllAllies));
        let mut rules = vec![
            Rule::TeamModifier(&DREAM),
            Rule::Attribute(Attribute::Speed, Scope::Allies, self),
            Rule::Attribute(Attribute::Elation, Scope::Allies, self),
            Rule::Cast(self),
            Rule::AttackEnd(self),
            Rule::ActionEnd(self),
            Rule::Pending(|v| v.value(PENDING) > 0.),
            Rule::Replace(self),
        ];
        if self.dream {
            rules.push(Rule::Attribute(Attribute::CritDamage, Scope::Allies, self));
        }
        if self.rank >= 1 {
            rules.push(Rule::Attribute(
                Attribute::ResistancePenetration,
                Scope::Allies,
                self,
            ));
        }
        Registration {
            base: ELATION.name(),
            counters: Some(Counters::new(&COUNTER_NAMES)),
            rules,
        }
    }
}
impl Bonus for AventurineSp {
    fn bonus(&self, stat: Attribute, p: Panel, _values: &dyn Values) -> f64 {
        match stat {
            Attribute::Elation => {
                let team = if self.reactions.include_back || p.front {
                    self.team_elation
                } else {
                    0.
                };
                team + if p.own {
                    self.own_elation + self.speed_elation(p.speed)
                } else {
                    0.
                }
            }
            Attribute::CritDamage if p.own && self.dream => 0.48,
            Attribute::ResistancePenetration if p.own && self.rank >= 1 => 0.24,
            Attribute::Speed if p.front && self.promotion(p.promoted) => {
                p.base_speed * Promotion::new(p.promoted, p.enhanced).values().0
            }
            _ => 0.,
        }
    }
}
impl OnAction<Cast> for AventurineSp {
    fn handle(
        &self,
        ctx: &mut dyn Context,
        action: Option<&str>,
        Cast(kind): Cast,
    ) -> Result<(), String> {
        let Some(action) = action else { return Ok(()) };
        match kind {
            ActionKind::Skill if action == SKILL.name() => ctx.counters_mut()[USED] = 0.,
            ActionKind::Elation => self.cast(ctx, action == ALL_IN.name()),
            _ => {}
        }
        Ok(())
    }
}
impl OnAction<AttackEnd> for AventurineSp {
    fn handle(
        &self,
        ctx: &mut dyn Context,
        _: Option<&str>,
        AttackEnd(insert_hit): AttackEnd,
    ) -> Result<(), String> {
        let (own, front) = (ctx.own(), ctx.front());
        let promotion = Promotion::new(ctx.promoted(), ctx.enhanced());
        self.attack(ctx, own, front, promotion, insert_hit)
            .apply(ctx)
    }
}
impl OnAction<ActionEnd> for AventurineSp {
    fn handle(
        &self,
        ctx: &mut dyn Context,
        action: Option<&str>,
        ActionEnd(kind): ActionEnd,
    ) -> Result<(), String> {
        let Some(action) = action else { return Ok(()) };
        let mut reward = Reward::default();
        if ctx.own() {
            match kind {
                ActionKind::Skill if action == SKILL.name() => {
                    self.gain_heat(ctx.counters_mut(), 4.);
                    reward.points = 4.;
                }
                ActionKind::Ultimate if action == ULT.name() => {
                    self.gain_heat(ctx.counters_mut(), 8.);
                    reward.points = 6.;
                }
                ActionKind::FollowUp if action == TECH.name() => {
                    self.gain_heat(ctx.counters_mut(), 2.);
                    reward.banger = 20.;
                }
                ActionKind::Elation if action == ELATION.name() || action == ALL_IN.name() => {
                    self.finish(ctx);
                }
                _ => {}
            }
        } else if ctx.front()
            && matches!(
                kind,
                ActionKind::Basic | ActionKind::Skill | ActionKind::Ultimate
            )
        {
            self.dream(ctx, &mut reward);
        }
        reward.apply(ctx)
    }
}
impl Replacement for AventurineSp {
    fn replacement(&self, action: &str, c: &dyn Values, in_moment: bool) -> Option<&'static str> {
        (action == ELATION.name()
            && ((self.rank >= 6 && c.value(CASTS) >= 2.) || (in_moment && c.value(READY) > 0.)))
            .then_some(ALL_IN.name())
    }
}

impl AventurineSp {
    fn attack(
        self,
        c: &mut dyn Context,
        own: bool,
        front: bool,
        p: Promotion,
        insert_hit: bool,
    ) -> Reward {
        let mut r = Reward {
            points: self.punchlines,
            banger: self.banger,
            ..Default::default()
        };
        if !own && front {
            let promoted = self.promotion(p.active);
            let amount = 1. + if promoted { p.values().1 } else { 0. };
            self.gain_heat(c.counters_mut(), amount);
            r.points += amount;
            if self.reactions.ally_reward.active(p.active) {
                r.banger += 2.;
                r.speed = 25.;
                r.points += 1.;
            }
            if insert_hit {
                self.dream(c, &mut r);
            }
        }
        r
    }
    fn cast(self, c: &mut dyn Context, enhanced: bool) {
        let in_moment = c.in_moment();
        let state = c.counters_mut();
        if !in_moment {
            // 场景效果可写入小数，扣次后最低为零。
            state[PENDING] = (state[PENDING] - 1.).max(0.);
        }
        if enhanced {
            Self::all_in(state, in_moment || self.rank < 6);
        }
    }
    fn finish(self, c: &mut dyn Context) {
        let in_moment = c.in_moment();
        let state = c.counters_mut();
        state[CASTS] += 1.;
        state[SPENT] = 0.;
        if !in_moment {
            state[READY] = 1.;
        }
        if self.rank >= 2 {
            self.gain_heat(state, 4.);
        }
    }
}
